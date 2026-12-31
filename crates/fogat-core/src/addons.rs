//! Bedrock add-ons (`.mcpack` and `.mcaddon`): behavior and resource packs.
//! They live in the server's folder and each world says which ones it uses.

use crate::bds::{game_packs, PACK_FOLDERS};
use crate::content::{move_into, Staging};
use crate::downloads::unzip_to;
use crate::{properties, worlds, CoreError};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const MAX_DEPTH: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Addon {
    pub id: String,
    pub name: String,
    pub version: String,
    /// `behavior` or `resource`.
    pub kind: &'static str,
    /// Whether the world uses it.
    pub active: bool,
    #[serde(skip)]
    folder: PathBuf,
    #[serde(skip)]
    raw_version: Value,
}

/// Bedrock accepts comments and commas that JSON does not.
fn tolerant(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    let mut in_text = false;
    while let Some(c) = chars.next() {
        if in_text {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            }
            in_text = c != '"';
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                in_text = true;
                out.push(c);
            }
            ('/', Some('/')) => {
                while chars.peek().is_some_and(|c| *c != '\n') {
                    chars.next();
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
            }
            (']' | '}', _) => {
                let kept = out.trim_end();
                if let Some(kept) = kept.strip_suffix(',') {
                    out.truncate(kept.len());
                }
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

fn read_pack(folder: &Path) -> Option<Addon> {
    let text = std::fs::read_to_string(folder.join("manifest.json")).ok()?;
    let manifest: Value = serde_json::from_str(&tolerant(&text)).ok()?;
    let header = manifest.get("header")?;
    let id = header.get("uuid")?.as_str()?.to_ascii_lowercase();
    if id.len() != 36 || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return None;
    }
    let kind = manifest.get("modules")?.as_array()?.iter().find_map(|m| {
        match m.get("type")?.as_str()? {
            "data" | "script" | "javascript" => Some("behavior"),
            "resources" => Some("resource"),
            _ => None,
        }
    })?;
    let raw_version = header.get("version")?.clone();
    let version = match &raw_version {
        Value::Array(parts) => parts
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("."),
        Value::String(text) => text.clone(),
        _ => return None,
    };
    let name = header.get("name").and_then(Value::as_str).unwrap_or("");
    Some(Addon {
        name: translated(folder, name).unwrap_or_else(|| id.clone()),
        id,
        version,
        kind,
        active: false,
        folder: folder.to_path_buf(),
        raw_version,
    })
}

/// The name may be a key of the pack's own texts, such as `pack.name`.
fn translated(folder: &Path, name: &str) -> Option<String> {
    let found = std::fs::read_to_string(folder.join("texts/en_US.lang"))
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|l| Some(l.strip_prefix(name)?.strip_prefix('=')?.trim().to_string()))
        });
    let plain: String = found
        .unwrap_or_else(|| name.to_string())
        .split('§')
        .enumerate()
        // `§a` is a colour
        .map(|(i, part)| {
            if i == 0 {
                part
            } else {
                part.get(1..).unwrap_or("")
            }
        })
        .collect::<String>()
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    Some(plain.trim().to_string()).filter(|n| !n.is_empty())
}

/// Packs inside a folder. An `.mcaddon` may have others zipped inside.
fn find_packs(dir: &Path, depth: usize, found: &mut Vec<Addon>) -> Result<(), CoreError> {
    if dir.join("manifest.json").is_file() {
        found.extend(read_pack(dir));
        return Ok(());
    }
    if depth == MAX_DEPTH {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if path.is_dir() && name != "__macosx" {
            find_packs(&path, depth + 1, found)?;
        } else if path.is_file() && (name.ends_with(".mcpack") || name.ends_with(".zip")) {
            let inner = path.with_extension("unpacked");
            unzip_to(&path, &inner)?;
            find_packs(&inner, depth + 1, found)?;
        }
    }
    Ok(())
}

fn folder_of(kind: &str) -> &'static str {
    PACK_FOLDERS[usize::from(kind == "resource")]
}

fn list_file(kind: &str) -> &'static str {
    if kind == "resource" {
        "world_resource_packs.json"
    } else {
        "world_behavior_packs.json"
    }
}

/// The world may not exist yet: the server creates it around these files.
fn world_folder(server_dir: &Path, world: &str) -> Result<PathBuf, CoreError> {
    Ok(server_dir
        .join("worlds")
        .join(crate::files::check_new_name(world)?))
}

fn used(world: &Path, kind: &str) -> Vec<Value> {
    std::fs::read_to_string(world.join(list_file(kind)))
        .ok()
        .and_then(|text| serde_json::from_str(&tolerant(&text)).ok())
        .unwrap_or_default()
}

fn is(entry: &Value, id: &str) -> bool {
    entry
        .get("pack_id")
        .and_then(Value::as_str)
        .is_some_and(|other| other.eq_ignore_ascii_case(id))
}

fn use_pack(world: &Path, pack: &Addon, on: bool) -> Result<(), CoreError> {
    let mut all = used(world, pack.kind);
    all.retain(|entry| !is(entry, &pack.id));
    if on {
        all.push(json!({ "pack_id": pack.id, "version": pack.raw_version }));
    }
    std::fs::create_dir_all(world)
        .map_err(|err| CoreError::message(format!("Could not create the content folder: {err}")))?;
    let text = serde_json::to_string_pretty(&all)
        .map_err(|err| CoreError::message(format!("Failed to write the file: {err}")))?;
    properties::write_atomically(world, list_file(pack.kind), &text)
}

/// Every add-on of the server that is not part of the game.
pub fn list(server_dir: &Path, world: &str) -> Result<Vec<Addon>, CoreError> {
    let world = world_folder(server_dir, world)?;
    let own = game_packs(server_dir);
    let mut packs = Vec::new();
    for folder in PACK_FOLDERS {
        let own = own.get(folder);
        for entry in std::fs::read_dir(server_dir.join(folder))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name().to_string_lossy().to_string();
            if own.is_some_and(|own| own.contains(&name)) {
                continue;
            }
            let Some(mut pack) = read_pack(&entry.path()) else {
                continue;
            };
            pack.active = used(&world, pack.kind).iter().any(|e| is(e, &pack.id));
            // An imported server does not say which ones are the game's.
            if own.is_some() || pack.active {
                packs.push(pack);
            }
        }
    }
    packs.sort_by_key(|p| (p.name.to_lowercase(), p.kind));
    Ok(packs)
}

/// Adds the packs of a file and uses them in the world. One that was already
/// there is replaced. All are checked before any is put in place.
pub fn add(server_dir: &Path, world: &str, source: &Path) -> Result<Vec<Addon>, CoreError> {
    let world = world_folder(server_dir, world)?;
    let staging = Staging::new(server_dir)?;
    let unpacked = staging.path.join("addon");
    unzip_to(source, &unpacked)?;
    let mut found = Vec::new();
    find_packs(&unpacked, 0, &mut found)?;
    if found.is_empty() {
        return Err(CoreError::message(format!(
            "{} is not a Bedrock add-on: it has no valid manifest.json inside.",
            source.file_name().unwrap_or_default().to_string_lossy()
        )));
    }
    for pack in &found {
        let folder = server_dir.join(folder_of(pack.kind));
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let same = read_pack(&entry.path()).is_some_and(|p| p.id == pack.id);
            if same {
                std::fs::remove_dir_all(entry.path()).map_err(|err| {
                    CoreError::message(format!(
                        "Could not remove the old version {}: {err}",
                        pack.name
                    ))
                })?;
            }
        }
        let short: String = pack
            .name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(24)
            .collect();
        move_into(
            &pack.folder,
            &folder.join(format!("{short}-{}", &pack.id[..8])),
        )?;
        use_pack(&world, pack, true)?;
    }
    Ok(found)
}

/// Whether a file of Bedrock brings a world, and not packs.
pub fn has_world(source: &Path) -> bool {
    std::fs::File::open(source)
        .ok()
        .and_then(|file| zip::ZipArchive::new(file).ok())
        .is_some_and(|zip| {
            zip.file_names()
                .flatten()
                .any(|name| name.ends_with("level.dat") || name.ends_with(".mcworld"))
        })
}

fn one(server_dir: &Path, world: &str, id: &str) -> Result<Addon, CoreError> {
    list(server_dir, world)?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| CoreError::message(format!("That file is not installed: {id}")))
}

pub fn set_active(server_dir: &Path, world: &str, id: &str, on: bool) -> Result<(), CoreError> {
    let pack = one(server_dir, world, id)?;
    use_pack(&world_folder(server_dir, world)?, &pack, on)
}

/// Stops using it in every world. Returns its folder, to be deleted.
pub fn forget(server_dir: &Path, world: &str, id: &str) -> Result<PathBuf, CoreError> {
    let pack = one(server_dir, world, id)?;
    for world in worlds::list_worlds(server_dir)? {
        let folder = world_folder(server_dir, &world.name)?;
        if used(&folder, pack.kind).iter().any(|e| is(e, id)) {
            use_pack(&folder, &pack, false)?;
        }
    }
    use_pack(&world_folder(server_dir, world)?, &pack, false)?;
    Ok(pack.folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, data) in files {
            out.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            out.write_all(data).unwrap();
        }
        out.finish().unwrap().into_inner()
    }

    fn manifest(id: &str, kind: &str, version: u8) -> String {
        format!(
            r#"{{ // comment
  "format_version": 2, "header": {{ "name": "pack.name", "uuid": "{id}", "version": [1, 0, {version}], }},
  /* more */ "modules": [ {{ "type": "{kind}", "uuid": "x", "version": [1,0,0] }}, ] }}"#
        )
    }

    const A: &str = "11111111-2222-3333-4444-555555555555";
    const B: &str = "aaaaaaaa-2222-3333-4444-555555555555";

    #[test]
    fn an_addon_with_two_packs_is_added_updated_turned_off_and_removed() {
        let dir = std::env::temp_dir().join(format!("fogat-addons-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("behavior_packs/vanilla")).unwrap();
        std::fs::write(dir.join("bedrock_server"), "").unwrap();
        std::fs::create_dir_all(dir.join(".fogat")).unwrap();
        std::fs::write(
            dir.join(".fogat/game-packs.json"),
            r#"{"behavior_packs":["vanilla"],"resource_packs":[]}"#,
        )
        .unwrap();
        let source = dir.join("mine.mcaddon");
        let make = |version| {
            let behavior = manifest(A, "data", version);
            let resource = manifest(B, "resources", version);
            let inner = zip(&[
                ("manifest.json", resource.as_bytes()),
                ("texts/en_US.lang", "pack.name=§aMy textures\n".as_bytes()),
            ]);
            let outer = zip(&[
                ("BP/manifest.json", behavior.as_bytes()),
                ("BP/texts/en_US.lang", b"pack.name=My rules"),
                ("RP.mcpack", &inner),
            ]);
            std::fs::write(&source, outer).unwrap();
        };
        for version in [1, 2] {
            make(version);
            assert_eq!(add(&dir, "Mundo", &source).unwrap().len(), 2);
        }
        let packs = list(&dir, "Mundo").unwrap();
        assert_eq!(packs.len(), 2);
        assert_eq!(packs[0].name, "My rules");
        assert_eq!(packs[1].name, "My textures");
        assert!(packs.iter().all(|p| p.active && p.version == "1.0.2"));
        assert!(list(&dir, "Otro").unwrap().iter().all(|p| !p.active));

        set_active(&dir, "Mundo", A, false).unwrap();
        assert!(!list(&dir, "Mundo").unwrap()[0].active);
        let folder = forget(&dir, "Mundo", B).unwrap();
        assert!(folder.starts_with(dir.join("resource_packs")));
        assert!(used(&dir.join("worlds/Mundo"), "resource").is_empty());

        std::fs::write(&source, zip(&[("readme.txt", b"no")])).unwrap();
        assert!(add(&dir, "Mundo", &source).is_err());
        assert!(add(&dir, "../outside", &source).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
