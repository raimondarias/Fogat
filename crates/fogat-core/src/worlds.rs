//! Worlds of a server and their datapacks. A world is any folder of the server
//! with a `level.dat`; `level-name` says which one is used.

use crate::content::{move_into, Staging};
use crate::downloads::unzip_to;
use crate::files::{check_new_name, copy_all};
use crate::{bds, properties, CoreError};
use serde::Serialize;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Bukkit-based servers keep the other dimensions in folders of their own.
const DIMENSIONS: &[(&str, &str)] = &[("_nether", "DIM-1"), ("_the_end", "DIM1")];

/// Names the server or Fogat use for something else.
const RESERVED: &[&str] = &[
    "backups",
    "cache",
    "config",
    "crash-reports",
    "libraries",
    "logs",
    "mods",
    "plugins",
    "versions",
];

/// How deep inside a .zip a world is looked for.
const MAX_DEPTH: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldInfo {
    /// Folder name, which is what `level-name` uses.
    pub name: String,
    pub active: bool,
    pub size_bytes: u64,
    /// Last time it was played, in milliseconds since 1970.
    pub modified: Option<u64>,
    /// Minecraft version that saved it last.
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatapackInfo {
    pub file_name: String,
    pub size_bytes: u64,
    /// Whether it has the `pack.mcmeta` Minecraft asks for.
    pub valid: bool,
}

fn fail(what: &str, err: impl std::fmt::Display) -> CoreError {
    CoreError::message(what.replace("{}", &err.to_string()))
}

/// Where the worlds are: Bedrock has a folder only for them.
fn home(server_dir: &Path) -> PathBuf {
    if bds::is_bedrock(server_dir) {
        server_dir.join("worlds")
    } else {
        server_dir.to_path_buf()
    }
}

fn is_world(dir: &Path) -> bool {
    dir.join("level.dat").is_file()
}

fn size_of(path: &Path) -> u64 {
    let Ok(meta) = path.symlink_metadata() else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| size_of(&entry.path()))
        .sum()
}

/// Folders of the other dimensions of a world, if it has them.
fn dimensions_of(parent: &Path, name: &str) -> Vec<PathBuf> {
    DIMENSIONS
        .iter()
        .map(|(suffix, _)| parent.join(format!("{name}{suffix}")))
        .filter(|dir| dir.is_dir())
        .collect()
}

/// Whether this folder is only a dimension of another world next to it.
fn is_dimension(dir: &Path) -> bool {
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    DIMENSIONS.iter().any(|(suffix, _)| {
        name.strip_suffix(suffix)
            .is_some_and(|main| is_world(&dir.with_file_name(main)))
    })
}

/// The world in use first, then by name.
pub fn list_worlds(server_dir: &Path) -> Result<Vec<WorldInfo>, CoreError> {
    let home = home(server_dir);
    let entries = match std::fs::read_dir(&home) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(fail("Could not read the worlds: {}", err)),
    };
    let active = properties::level_name(server_dir);
    let mut worlds = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        if !is_world(&dir) || is_dimension(&dir) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let dimensions = dimensions_of(&home, &name);
        worlds.push(WorldInfo {
            active: name == active,
            size_bytes: size_of(&dir) + dimensions.iter().map(|d| size_of(d)).sum::<u64>(),
            modified: dir
                .join("level.dat")
                .metadata()
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|time| time.as_millis() as u64),
            version: saved_version(&dir.join("level.dat")),
            name,
        });
    }
    worlds.sort_by_key(|world| (!world.active, world.name.to_lowercase()));
    Ok(worlds)
}

/// Folder of a world of this server, checked: the name comes from outside.
pub fn world_dir(server_dir: &Path, name: &str) -> Result<PathBuf, CoreError> {
    let dir = home(server_dir).join(check_new_name(name)?);
    if name != name.trim() || !is_world(&dir) {
        return Err(CoreError::message(format!(
            "There is no world called {name} in this server."
        )));
    }
    Ok(dir)
}

/// Every folder a world takes, to delete it whole.
pub fn world_folders(server_dir: &Path, name: &str) -> Result<Vec<PathBuf>, CoreError> {
    let mut folders = vec![world_dir(server_dir, name)?];
    folders.extend(dimensions_of(&home(server_dir), name));
    Ok(folders)
}

pub fn set_active(server_dir: &Path, name: &str) -> Result<(), CoreError> {
    world_dir(server_dir, name)?;
    let mut map = properties::read_properties(server_dir)?;
    map.insert("level-name".to_string(), name.to_string());
    properties::write_properties(server_dir, &map)
}

fn find_worlds(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    if is_world(dir) {
        if !is_dimension(dir) {
            found.push(dir.to_path_buf());
        }
        return;
    }
    if depth == MAX_DEPTH {
        return;
    }
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) && entry.file_name() != "__MACOSX" {
            find_worlds(&entry.path(), depth + 1, found);
        }
    }
}

/// A folder name that works everywhere and is not taken, based on `wanted`.
fn free_name(server_dir: &Path, wanted: &str) -> String {
    let clean: String = wanted
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .take(60)
        .collect();
    let clean = clean.trim().trim_matches('.').trim();
    let base = if clean.is_empty() { "world" } else { clean };
    let taken = |name: &str| {
        RESERVED.contains(&name.to_lowercase().as_str())
            || std::iter::once("")
                .chain(DIMENSIONS.iter().map(|(suffix, _)| *suffix))
                .any(|suffix| {
                    server_dir
                        .join(format!("{name}{suffix}"))
                        .symlink_metadata()
                        .is_ok()
                })
    };
    let mut name = base.to_string();
    let mut number = 2;
    while taken(&name) {
        name = format!("{base} {number}");
        number += 1;
    }
    name
}

/// Adds a world from a `.zip` or a folder of the PC. Nothing is replaced: if
/// its name is taken it gets another. Returns the name it ended up with.
pub fn install_world(
    server_dir: &Path,
    kind: &str,
    source: &Path,
    progress: &mut dyn FnMut(String),
) -> Result<String, CoreError> {
    let staging = Staging::new(server_dir)?;
    let unpacked = staging.path.join("world");
    progress("Copying the world…".to_string());
    if source.is_dir() {
        let real = |path: &Path| {
            path.canonicalize()
                .map_err(|err| fail("Could not open the file: {}", err))
        };
        if real(server_dir)?.starts_with(real(source)?) {
            return Err(CoreError::message(
                "A folder cannot be copied inside itself.".to_string(),
            ));
        }
        copy_all(source, &unpacked).map_err(|err| fail("Could not copy the world: {}", err))?;
    } else {
        unzip_to(source, &unpacked)?;
    }

    let mut found = Vec::new();
    find_worlds(&unpacked, 0, &mut found);
    let world = match found.as_slice() {
        [world] => world,
        [] if bds::is_bedrock(server_dir) => {
            return Err(CoreError::message(
                "There is no Minecraft world in there: no level.dat was found.".to_string(),
            ))
        }
        [] => {
            return Err(CoreError::message(
                "There is no Minecraft Java world in there: no level.dat was found.".to_string(),
            ))
        }
        _ => {
            return Err(CoreError::message(
                "There are several worlds in there. Choose one with only the world you want."
                    .to_string(),
            ))
        }
    };
    if bds::is_bedrock(server_dir) {
        if !world.join("db").is_dir() {
            return Err(CoreError::message(
                "This is a Java world. A Bedrock server cannot open it.".to_string(),
            ));
        }
        // The folder has a random name; this is the one the person gave it.
        let title = std::fs::read_to_string(world.join("levelname.txt")).unwrap_or_default();
        let title = match title.trim() {
            "" => source.file_stem().unwrap_or_default().to_string_lossy(),
            title => title.into(),
        };
        let home = home(server_dir);
        let name = free_name(&home, &title);
        move_into(world, &home.join(&name))?;
        return Ok(name);
    }
    if world.join("db").is_dir() {
        return Err(CoreError::message(
            "This is a Bedrock world. A Java server cannot open it.".to_string(),
        ));
    }

    let own_name = if world == &unpacked {
        source.file_stem()
    } else {
        world.file_name()
    };
    // A folder may have dots that are not an extension.
    let own_name = if world == &unpacked && source.is_dir() {
        source.file_name()
    } else {
        own_name
    };
    let name = free_name(server_dir, &own_name.unwrap_or_default().to_string_lossy());
    let _ = std::fs::remove_file(world.join("session.lock"));

    let original = world.file_name().unwrap_or_default().to_string_lossy();
    for (suffix, inner) in DIMENSIONS {
        let dimension = world.with_file_name(format!("{original}{suffix}"));
        if world == &unpacked || !dimension.is_dir() {
            continue;
        }
        if matches!(kind, "Paper" | "Purpur") {
            let _ = std::fs::remove_file(dimension.join("session.lock"));
            move_into(&dimension, &server_dir.join(format!("{name}{suffix}")))?;
        } else if dimension.join(inner).is_dir() && !world.join(inner).exists() {
            // The other servers keep them inside the world.
            move_into(&dimension.join(inner), &world.join(inner))?;
        }
    }
    move_into(world, &server_dir.join(&name))?;
    Ok(name)
}

/// The world may not exist yet: Minecraft reads the folder when creating it.
pub fn datapacks_dir(server_dir: &Path, world: &str) -> Result<PathBuf, CoreError> {
    let name = check_new_name(world)?;
    if RESERVED.contains(&name.to_lowercase().as_str()) || name.starts_with('.') {
        return Err(CoreError::message(format!("Invalid file name: {name}")));
    }
    Ok(server_dir.join(name).join("datapacks"))
}

fn has_pack_info(path: &Path) -> bool {
    if path.is_dir() {
        return path.join("pack.mcmeta").is_file();
    }
    std::fs::File::open(path)
        .ok()
        .and_then(|file| zip::ZipArchive::new(file).ok())
        .is_some_and(|zip| zip.index_for_name("pack.mcmeta").is_some())
}

pub fn list_datapacks(server_dir: &Path, world: &str) -> Result<Vec<DatapackInfo>, CoreError> {
    let mut packs = Vec::new();
    let entries = std::fs::read_dir(datapacks_dir(server_dir, world)?);
    for entry in entries.into_iter().flatten().flatten() {
        let path = entry.path();
        let file_name = entry.file_name().to_string_lossy().to_string();
        let is_pack = path.is_dir() || file_name.to_ascii_lowercase().ends_with(".zip");
        if file_name.starts_with('.') || !is_pack {
            continue;
        }
        packs.push(DatapackInfo {
            size_bytes: size_of(&path),
            valid: has_pack_info(&path),
            file_name,
        });
    }
    packs.sort_by_key(|pack| pack.file_name.to_lowercase());
    Ok(packs)
}

/// Adds datapacks from the PC. All are checked before any is put in place;
/// one with the same name is replaced.
pub fn add_datapacks(
    server_dir: &Path,
    world: &str,
    sources: &[PathBuf],
) -> Result<usize, CoreError> {
    let dest = datapacks_dir(server_dir, world)?;
    let staging = Staging::new(server_dir)?;
    let mut names = Vec::new();
    for source in sources {
        let name = source
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if !source.is_file()
            || !name.to_ascii_lowercase().ends_with(".zip")
            || !has_pack_info(source)
        {
            return Err(CoreError::message(format!(
                "{name} is not a datapack: it has no pack.mcmeta inside."
            )));
        }
        std::fs::copy(source, staging.path.join(&name))
            .map_err(|err| CoreError::message(format!("Could not save {name}: {err}")))?;
        names.push(name);
    }
    for name in &names {
        move_into(&staging.path.join(name), &dest.join(name))?;
    }
    Ok(names.len())
}

pub fn datapack_path(server_dir: &Path, world: &str, file: &str) -> Result<PathBuf, CoreError> {
    let path = datapacks_dir(server_dir, world)?.join(check_new_name(file)?);
    if path.symlink_metadata().is_err() {
        return Err(CoreError::message(format!(
            "That file is not installed: {file}"
        )));
    }
    Ok(path)
}

/// `Data.Version.Name` of a `level.dat`. Worlds older than 1.9 do not have it.
fn saved_version(level_dat: &Path) -> Option<String> {
    let file = std::fs::File::open(level_dat).ok()?;
    let mut data = Vec::new();
    flate2::read::GzDecoder::new(file)
        .take(16 * 1024 * 1024)
        .read_to_end(&mut data)
        .ok()?;
    let mut nbt = Nbt { data: &data };
    let root = nbt.u8()?;
    nbt.text()?;
    let mut texts = HashMap::new();
    nbt.skip(root, &mut Vec::new(), &mut texts, 0)?;
    texts
        .remove("Data/Version/Name")
        .filter(|name| !name.is_empty() && name.len() <= 40)
}

/// Just enough of Minecraft's binary format to walk it and pick its texts.
struct Nbt<'a> {
    data: &'a [u8],
}

impl<'a> Nbt<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.data.split_at_checked(count)?;
        self.data = rest;
        Some(taken)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    fn length(&mut self) -> Option<usize> {
        let bytes: [u8; 4] = self.take(4)?.try_into().ok()?;
        usize::try_from(i32::from_be_bytes(bytes)).ok()
    }

    fn text(&mut self) -> Option<String> {
        let bytes: [u8; 2] = self.take(2)?.try_into().ok()?;
        let text = self.take(usize::from(u16::from_be_bytes(bytes)))?;
        Some(String::from_utf8_lossy(text).into_owned())
    }

    fn skip(
        &mut self,
        kind: u8,
        path: &mut Vec<String>,
        texts: &mut HashMap<String, String>,
        depth: usize,
    ) -> Option<()> {
        // Minecraft's own limit; a file made to break us could go deeper.
        if depth > 512 {
            return None;
        }
        match kind {
            1 => self.take(1).map(drop),
            2 => self.take(2).map(drop),
            3 | 5 => self.take(4).map(drop),
            4 | 6 => self.take(8).map(drop),
            7 | 11 | 12 => {
                let each = [1, 4, 8][usize::from(kind.saturating_sub(10))];
                let count = self.length()?;
                self.take(count.checked_mul(each)?).map(drop)
            }
            8 => {
                let text = self.text()?;
                if depth == 3 {
                    texts.insert(path.join("/"), text);
                }
                Some(())
            }
            9 => {
                let inner = self.u8()?;
                let count = self.length()?;
                if inner == 0 {
                    return Some(());
                }
                path.push(String::new());
                for _ in 0..count {
                    self.skip(inner, path, texts, depth + 1)?;
                }
                path.pop();
                Some(())
            }
            10 => loop {
                let inner = self.u8()?;
                if inner == 0 {
                    return Some(());
                }
                path.push(self.text()?);
                self.skip(inner, path, texts, depth + 1)?;
                path.pop();
            },
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bedrock_worlds_have_their_own_folder() {
        let dir = std::env::temp_dir().join(format!("fogat-mcworld-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let source = dir.join("from/x8Fa=");
        std::fs::create_dir_all(source.join("db")).unwrap();
        std::fs::write(dir.join("bedrock_server"), "").unwrap();
        std::fs::write(source.join("level.dat"), "").unwrap();
        std::fs::write(source.join("levelname.txt"), "Mi isla: 2").unwrap();
        let name = install_world(&dir, "Bedrock", &source, &mut |_| {}).unwrap();
        assert_eq!(name, "Mi isla_ 2");
        set_active(&dir, &name).unwrap();
        let worlds = list_worlds(&dir).unwrap();
        assert!(worlds.len() == 1 && worlds[0].active);
        assert!(dir.join("worlds").join(&name).join("db").is_dir());
        std::fs::remove_dir(source.join("db")).unwrap();
        assert!(install_world(&dir, "Bedrock", &source, &mut |_| {}).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
    use std::io::Write;

    fn server(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fogat-worlds-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("server")).unwrap();
        dir
    }

    fn zip_with(path: &Path, names: &[&str]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for name in names {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"x").unwrap();
        }
        zip.finish().unwrap();
    }

    fn install(base: &Path, kind: &str, source: &Path) -> Result<String, CoreError> {
        install_world(&base.join("server"), kind, source, &mut |_| {})
    }

    #[test]
    fn a_zip_is_installed_wherever_the_world_is_inside() {
        let base = server("zip");
        let server_dir = base.join("server");
        zip_with(
            &base.join("Sky: Block.zip"),
            &["level.dat", "region/r.0.0.mca"],
        );
        zip_with(
            &base.join("map.zip"),
            &[
                "readme.txt",
                "saves/City/level.dat",
                "saves/City/session.lock",
                "__MACOSX/x/level.dat",
            ],
        );
        assert_eq!(
            install(&base, "Vanilla", &base.join("Sky: Block.zip")).unwrap(),
            "Sky_ Block"
        );
        let map = base.join("map.zip");
        assert_eq!(install(&base, "Vanilla", &map).unwrap(), "City");
        // The same one again never replaces the first.
        assert_eq!(install(&base, "Vanilla", &map).unwrap(), "City 2");
        assert!(!server_dir.join("City/session.lock").exists());
        assert!(!server_dir.join(crate::content::STAGING_DIR).exists());

        set_active(&server_dir, "City").unwrap();
        let worlds = list_worlds(&server_dir).unwrap();
        assert_eq!(worlds[0].name, "City");
        assert_eq!(worlds.iter().filter(|w| w.active).count(), 1);
        assert_eq!(worlds.len(), 3);
        for bad in ["..", "../server", "", "nope", " City"] {
            assert!(set_active(&server_dir, bad).is_err(), "{bad}");
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn dimensions_follow_their_world() {
        let base = server("dims");
        let server_dir = base.join("server");
        let names = [
            "w/level.dat",
            "w_nether/level.dat",
            "w_nether/DIM-1/region/a.mca",
            "w_the_end/DIM1/region/a.mca",
        ];
        zip_with(&base.join("w.zip"), &names);
        assert_eq!(install(&base, "Paper", &base.join("w.zip")).unwrap(), "w");
        assert!(server_dir.join("w_nether/DIM-1/region/a.mca").is_file());
        assert_eq!(list_worlds(&server_dir).unwrap().len(), 1);
        assert_eq!(world_folders(&server_dir, "w").unwrap().len(), 3);
        assert_eq!(
            install(&base, "Fabric", &base.join("w.zip")).unwrap(),
            "w 2"
        );
        assert!(server_dir.join("w 2/DIM-1/region/a.mca").is_file());
        assert!(!server_dir.join("w 2_nether").exists());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn what_is_not_a_java_world_is_refused() {
        let base = server("bad");
        let server_dir = base.join("server");
        for (name, files) in [
            ("none.zip", &["a.txt"][..]),
            ("two.zip", &["a/level.dat", "b/level.dat"]),
            ("bedrock.zip", &["level.dat", "db/CURRENT"]),
            ("escape.zip", &["../../evil", "level.dat"]),
        ] {
            zip_with(&base.join(name), files);
            assert!(
                install(&base, "Vanilla", &base.join(name)).is_err(),
                "{name}"
            );
        }
        assert!(install(&base, "Vanilla", &base).is_err());
        assert_eq!(std::fs::read_dir(&server_dir).unwrap().count(), 0);
        // A folder of the PC is copied, never moved, and `plugins` is not a world.
        std::fs::create_dir_all(base.join("plugins")).unwrap();
        std::fs::write(base.join("plugins/level.dat"), "x").unwrap();
        let installed = install(&base, "Vanilla", &base.join("plugins")).unwrap();
        assert_eq!(installed, "plugins 2");
        assert!(base.join("plugins/level.dat").is_file());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn datapacks_are_checked_before_adding_any() {
        let base = server("packs");
        let server_dir = base.join("server");
        let (good, bad) = (base.join("good.zip"), base.join("bad.zip"));
        zip_with(&good, &["pack.mcmeta", "data/a.json"]);
        zip_with(&bad, &["inner/pack.mcmeta"]);
        assert!(add_datapacks(&server_dir, "world", &[good.clone(), bad]).is_err());
        assert!(list_datapacks(&server_dir, "world").unwrap().is_empty());
        assert_eq!(add_datapacks(&server_dir, "world", &[good]).unwrap(), 1);
        let packs = list_datapacks(&server_dir, "world").unwrap();
        assert!(packs[0].valid && packs[0].file_name == "good.zip");
        assert!(datapack_path(&server_dir, "world", "good.zip").is_ok());
        assert!(datapack_path(&server_dir, "world", "../../x").is_err());
        assert!(datapacks_dir(&server_dir, "../x").is_err());
        assert!(datapacks_dir(&server_dir, "backups").is_err());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn reads_the_version_that_saved_a_world() {
        let text = |t: &str| {
            let mut out = (t.len() as u16).to_be_bytes().to_vec();
            out.extend(t.as_bytes());
            out
        };
        let mut data = vec![10];
        data.extend(text(""));
        data.push(10);
        data.extend(text("Data"));
        // A list and an array before it, which have to be skipped.
        data.push(9);
        data.extend(text("Brands"));
        data.extend([8, 0, 0, 0, 1]);
        data.extend(text("paper"));
        data.push(11);
        data.extend(text("Ids"));
        data.extend([0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 2]);
        data.push(10);
        data.extend(text("Version"));
        data.push(8);
        data.extend(text("Name"));
        data.extend(text("1.21.4"));
        data.extend([0, 0, 0]);
        let dir = server("nbt");
        let write = |bytes: &[u8]| {
            let file = std::fs::File::create(dir.join("level.dat")).unwrap();
            let mut gz = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
            gz.write_all(bytes).unwrap();
            gz.finish().unwrap();
            saved_version(&dir.join("level.dat"))
        };
        assert_eq!(write(&data).as_deref(), Some("1.21.4"));
        assert_eq!(write(&data[..30]), None);
        assert_eq!(write(&[10, 0, 0, 7, 0, 0, 255, 255, 255, 255]), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
