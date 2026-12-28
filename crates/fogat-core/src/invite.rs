//! What a friend needs to join a server, read from the server itself.

use crate::{content, InstalledModRecord};
use fogat_protocol::invite::{is_mod_id, Invitation, PAGE};
use fogat_protocol::names::DOMAIN;
use std::io::Read;
use std::path::Path;

/// Kinds whose players need the mods too.
const MODDED: &[&str] = &["Fabric", "Quilt", "Forge", "NeoForge"];
/// Only the server uses these, and nobody would find them for their game.
const OF_THE_SERVER: &[&str] = &["geyser", "floodgate"];

fn inside(jar: &Path, name: &str) -> Option<String> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(jar).ok()?).ok()?;
    let mut text = String::new();
    let file = zip.by_name(name).ok()?;
    file.take(1024 * 1024).read_to_string(&mut text).ok()?;
    Some(text)
}

/// The newest of the folders that are named after a version.
fn newest_folder(dir: &Path) -> Option<String> {
    let numbers = |name: &str| -> Vec<u64> {
        name.split(|c: char| !c.is_ascii_digit())
            .filter_map(|n| n.parse().ok())
            .collect()
    };
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .max_by_key(|name| numbers(name))
}

/// The exact loader that a server runs, as launchers call it.
pub fn loader_version(dir: &Path, kind: &str, game_version: &str, jar: &str) -> Option<String> {
    let libraries = dir.join("libraries");
    match kind {
        "Fabric" => inside(&dir.join(jar), "install.properties")
            .and_then(|text| {
                text.lines()
                    .find_map(|line| line.strip_prefix("fabric-loader-version="))
                    .map(|v| v.trim().to_string())
            })
            .or_else(|| newest_folder(&libraries.join("net/fabricmc/fabric-loader"))),
        "Quilt" => newest_folder(&libraries.join("org/quiltmc/quilt-loader")),
        "NeoForge" => newest_folder(&libraries.join("net/neoforged/neoforge")),
        // `1.20.1-47.3.0`, and very old ones repeat the game behind.
        "Forge" => {
            let whole = newest_folder(&libraries.join("net/minecraftforge/forge"))?;
            let own = whole.strip_prefix(&format!("{game_version}-"))?;
            let own = own.strip_suffix(&format!("-{game_version}")).unwrap_or(own);
            Some(own.to_string())
        }
        _ => None,
    }
}

/// A mod that says of itself that it is only for servers.
fn is_for_servers(path: &Path) -> bool {
    let said = inside(path, "fabric.mod.json")
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    said.is_some_and(|json| json["environment"] == "server")
}

pub struct About<'a> {
    pub name: &'a str,
    pub kind: &'a str,
    pub version: &'a str,
    pub jar: &'a str,
}

/// The addresses are left for whoever knows them.
pub fn invitation(dir: &Path, about: &About<'_>, rows: &[InstalledModRecord]) -> Invitation {
    let mut invitation = Invitation {
        name: about.name.to_string(),
        kind: about.kind.to_string(),
        version: about.version.to_string(),
        ..Invitation::default()
    };
    if !MODDED.contains(&about.kind) {
        return invitation;
    }
    invitation.loader = loader_version(dir, about.kind, about.version, about.jar);
    let mut files: Vec<String> = std::fs::read_dir(dir.join("mods"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| content::is_content(name) && content::is_enabled(name))
        .collect();
    files.sort();
    for file in files {
        let row = rows.iter().find(|row| row.file_name == file);
        let lower = file.to_lowercase();
        let skipped = OF_THE_SERVER.iter().any(|name| lower.starts_with(name))
            || is_for_servers(&dir.join("mods").join(&file));
        if skipped {
            continue;
        }
        let version = row.and_then(|row| row.version_id.clone());
        if let Some(id) = version.filter(|id| is_mod_id(id)) {
            invitation.mods.push(id);
            continue;
        }
        let title = row.and_then(|row| row.title.clone());
        let name = file.strip_suffix(".jar").unwrap_or(&file).to_string();
        invitation.others.push(title.unwrap_or(name));
    }
    invitation
}

/// The link of a server with a name of its own: always up to date.
pub fn live_link(name: &str) -> String {
    format!("https://{name}.{DOMAIN}")
}

/// A link that carries the whole invitation. What follows `#` never leaves the
/// browser of whoever opens it.
pub fn whole_link(invitation: &Invitation) -> Option<String> {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    let json = serde_json::to_vec(invitation).ok()?;
    Some(format!(
        "https://{PAGE}.{DOMAIN}/#={}",
        URL_SAFE_NO_PAD.encode(json)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn jar(path: &Path, inside: &str, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        zip.start_file(inside, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(text.as_bytes()).unwrap();
        zip.finish().unwrap();
    }

    #[test]
    fn says_what_a_player_needs() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        jar(
            &dir.join("server.jar"),
            "install.properties",
            "fabric-loader-version=0.16.9\ngame-version=1.21.1",
        );
        for name in [
            "known.jar",
            "mine.jar",
            "off.jar.disabled",
            "Geyser-Fabric-2.jar",
        ] {
            jar(&dir.join("mods").join(name), "fabric.mod.json", "{}");
        }
        jar(
            &dir.join("mods/only.jar"),
            "fabric.mod.json",
            r#"{"environment":"server"}"#,
        );
        let rows = [InstalledModRecord {
            file_name: "known.jar".into(),
            project_id: Some("p".into()),
            version_id: Some("AANobbMI".into()),
            title: None,
        }];
        let about = About {
            name: "Mine",
            kind: "Fabric",
            version: "1.21.1",
            jar: "server.jar",
        };
        let found = invitation(dir, &about, &rows);
        assert_eq!(found.loader.as_deref(), Some("0.16.9"));
        assert_eq!(found.mods, ["AANobbMI"]);
        assert_eq!(found.others, ["mine"]);
        assert!(whole_link(&found)
            .unwrap()
            .starts_with("https://join.xero.lol/#=ey"));

        let paper = About {
            kind: "Paper",
            ..about
        };
        let found = invitation(dir, &paper, &rows);
        assert!(found.mods.is_empty() && found.others.is_empty() && found.loader.is_none());
    }

    #[test]
    fn finds_the_loader_of_each_kind() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        for path in [
            "net/neoforged/neoforge/21.1.9",
            "net/neoforged/neoforge/21.1.77",
            "net/minecraftforge/forge/1.20.1-47.3.0",
            "org/quiltmc/quilt-loader/0.27.1",
        ] {
            std::fs::create_dir_all(dir.join("libraries").join(path)).unwrap();
        }
        let of = |kind| loader_version(dir, kind, "1.20.1", "server.jar");
        assert_eq!(of("NeoForge").as_deref(), Some("21.1.77"));
        assert_eq!(of("Forge").as_deref(), Some("47.3.0"));
        assert_eq!(of("Quilt").as_deref(), Some("0.27.1"));
        assert_eq!(of("Fabric"), None);
    }
}
