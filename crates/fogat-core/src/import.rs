//! Import an existing server by copying its folder, without touching the original.

use crate::CoreError;
use std::path::{Path, PathBuf};

fn slug(name: &str) -> String {
    let mut slug: String = name
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    while slug.contains("--") {
        slug = slug.replace("--", "-");
    }
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        "server".to_string()
    } else {
        slug
    }
}

/// Copies `source` into `base` under a unique name derived from
/// `base_name`. Does not modify the original. Must be called from a
/// blocking thread (the disk copy can take a while).
pub fn import_folder(source: &Path, base: &Path, base_name: &str) -> Result<PathBuf, CoreError> {
    if !source.is_dir() {
        return Err(CoreError::message(format!(
            "The server folder does not exist or is not a folder: {}",
            source.display()
        )));
    }
    std::fs::create_dir_all(base)
        .map_err(|err| CoreError::message(format!("Failed to create the servers folder: {err}")))?;
    let canonical_source = source
        .canonicalize()
        .map_err(|err| CoreError::message(format!("Failed to read the specified folder: {err}")))?;
    let mut destination = base.join(slug(base_name));
    let mut suffix = 2;
    while destination.exists() {
        destination = base.join(format!("{}-{suffix}", slug(base_name)));
        suffix += 1;
    }
    let canonical_base = base
        .canonicalize()
        .map_err(|err| CoreError::message(format!("Failed to create the servers folder: {err}")))?;
    if canonical_base.starts_with(&canonical_source) {
        return Err(CoreError::message(
            "The destination folder ends up inside the folder you want to import.".to_string(),
        ));
    }
    if let Err(err) = copy_recursively(&canonical_source, &destination, true) {
        // Fogat just created this folder: do not leave half a copy behind.
        let _ = std::fs::remove_dir_all(&destination);
        return Err(err);
    }
    Ok(destination)
}

fn copy_recursively(source: &Path, destination: &Path, is_root: bool) -> Result<(), CoreError> {
    std::fs::create_dir_all(destination).map_err(|err| {
        CoreError::message(format!("Failed to create the destination folder: {err}"))
    })?;
    let entries = std::fs::read_dir(source)
        .map_err(|err| CoreError::message(format!("Failed to read a server folder: {err}")))?;
    for entry in entries {
        let entry = entry
            .map_err(|err| CoreError::message(format!("Failed to read a server folder: {err}")))?;
        let path = entry.path();
        let name = entry.file_name();
        // Logs add nothing to the imported server and are usually large.
        if is_root && name == "logs" {
            continue;
        }
        let entry_destination = destination.join(&name);
        let file_type = entry
            .file_type()
            .map_err(|err| CoreError::message(format!("Failed to read a server file: {err}")))?;
        if file_type.is_dir() {
            copy_recursively(&path, &entry_destination, false)?;
        } else if file_type.is_file() {
            std::fs::copy(&path, &entry_destination).map_err(|err| {
                CoreError::message(format!("Failed to copy {}: {err}", path.display()))
            })?;
        }
        // Symbolic links and other special types are deliberately skipped.
    }
    Ok(())
}

/// Server jar to use in an already installed/imported folder.
pub fn detect_jar(dir: &Path) -> Option<String> {
    if let Some(program) = crate::bds::program(dir) {
        return Some(program.to_string());
    }
    if let Some(program) = crate::soulshale::program(dir) {
        return Some(program.to_string());
    }
    let preferred = dir.join("server.jar");
    if preferred.is_file() {
        return Some("server.jar".to_string());
    }
    let mut candidates: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_file()
                && name.to_lowercase().ends_with(".jar")
                && !name.to_lowercase().contains("installer")
            {
                candidates.push(name);
            }
        }
    }
    candidates.sort();
    candidates.into_iter().next()
}

/// What an existing server folder looks like, to fill in the import form.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderInfo {
    pub name: String,
    pub looks_like_server: bool,
    pub kind: Option<String>,
    pub version: Option<String>,
}

pub fn inspect_folder(dir: &Path) -> Result<FolderInfo, CoreError> {
    if !dir.is_dir() {
        return Err(CoreError::message(format!(
            "The server folder does not exist or is not a folder: {}",
            dir.display()
        )));
    }
    let jar = detect_jar(dir);
    let has = |path: &str| dir.join(path).exists();
    let kind = if crate::bds::is_bedrock(dir) {
        Some(crate::bds::KIND)
    } else if crate::soulshale::program(dir).is_some() {
        Some(crate::soulshale::KIND)
    } else if has("purpur.yml") {
        Some("Purpur")
    } else if has("config/paper-global.yml") || has("paper.yml") {
        Some("Paper")
    } else if has("libraries/net/neoforged") {
        Some("NeoForge")
    } else if has("libraries/net/minecraftforge") {
        Some("Forge")
    } else if has("quilt-server-launch.jar") || has("libraries/org/quiltmc") {
        Some("Quilt")
    } else if has("fabric-server-launch.jar") || has(".fabric") || has("libraries/net/fabricmc") {
        Some("Fabric")
    } else if jar.is_some() && !has("plugins") && !has("mods") {
        Some("Vanilla")
    } else {
        None
    };
    let version = version_from_folder(dir)
        .or_else(|| jar.as_ref().and_then(|j| version_from_jar(&dir.join(j))));
    Ok(FolderInfo {
        name: dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default(),
        looks_like_server: jar.is_some() || has("server.properties"),
        kind: kind.map(|k| k.to_string()),
        version,
    })
}

fn is_version(text: &str) -> bool {
    text.contains('.') && text.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// Paper, Vanilla and Fabric unpack the game into `versions/<version>/`. Only
/// trusted when there is a single one: after an update the old ones remain.
fn version_from_folder(dir: &Path) -> Option<String> {
    let mut found: Vec<String> = std::fs::read_dir(dir.join("versions"))
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|name| is_version(name))
        .collect();
    if found.len() == 1 {
        found.pop()
    } else {
        None
    }
}

fn version_from_jar(jar: &Path) -> Option<String> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(jar).ok()?).ok()?;
    let entry = zip.by_name("version.json").ok()?;
    let data: serde_json::Value = serde_json::from_reader(entry).ok()?;
    let id = data.get("id")?.as_str()?;
    is_version(id).then(|| id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_a_paper_folder() {
        let dir = std::env::temp_dir().join(format!("fogat-inspect-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("versions/1.21.4")).unwrap();
        std::fs::create_dir_all(dir.join("config")).unwrap();
        std::fs::write(dir.join("config/paper-global.yml"), "").unwrap();
        std::fs::write(dir.join("server.jar"), "").unwrap();
        let info = inspect_folder(&dir).unwrap();
        assert_eq!(info.kind.as_deref(), Some("Paper"));
        assert_eq!(info.version.as_deref(), Some("1.21.4"));
        assert!(info.looks_like_server);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn slug_basic() {
        assert_eq!(slug("My Server 1"), "my-server-1");
        assert_eq!(slug("  "), "server");
        assert_eq!(slug("Hello!"), "hello");
    }
}
