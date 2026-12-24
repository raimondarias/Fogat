//! Editor for each server's `server.properties` and `eula.txt`.
//! Every write makes a backup copy first and writes via a temporary file
//! that is renamed, so the file is not left half-written if something fails.

use crate::CoreError;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

/// Keys shown by the editor (the rest are kept as-is when saving).
pub const PROPERTY_KEYS: &[&str] = &[
    "server-port",
    "motd",
    "gamemode",
    "difficulty",
    "max-players",
    "online-mode",
    "pvp",
    "spawn-protection",
    "view-distance",
    "simulation-distance",
    "enable-whitelist",
    "level-name",
];

pub fn read_properties(dir: &Path) -> Result<BTreeMap<String, String>, CoreError> {
    let path = dir.join("server.properties");
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|err| CoreError::message(format!("Failed to read server.properties: {err}")))?;
    Ok(parse_properties(&text))
}

pub fn parse_properties(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
            continue;
        }
        if let Some((key, value)) = trimmed.split_once('=') {
            map.insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    map
}

pub fn write_properties(dir: &Path, map: &BTreeMap<String, String>) -> Result<(), CoreError> {
    let mut lines: Vec<String> = Vec::new();
    for key in PROPERTY_KEYS {
        if let Some(value) = map.get(*key) {
            lines.push(format!("{key}={value}"));
        }
    }
    for (key, value) in map {
        if !PROPERTY_KEYS.contains(&key.as_str()) {
            lines.push(format!("{key}={value}"));
        }
    }
    let content = format!("{}\n", lines.join("\n"));
    write_with_backup(dir, "server.properties", &content)
}

pub fn write_with_backup(dir: &Path, name: &str, content: &str) -> Result<(), CoreError> {
    let destination = dir.join(name);
    if destination.exists() {
        make_backup(dir, name)?;
    }
    let temp_path = dir.join(format!("{name}.tmp-fogat"));
    {
        let mut file = std::fs::File::create(&temp_path).map_err(|err| {
            CoreError::message(format!("Failed to write the temporary file: {err}"))
        })?;
        file.write_all(content.as_bytes())
            .map_err(|err| CoreError::message(format!("Failed to write the file: {err}")))?;
        file.flush().map_err(|err| {
            CoreError::message(format!("Failed to finish writing the file: {err}"))
        })?;
    }
    std::fs::rename(&temp_path, &destination).map_err(|err| {
        let _ = std::fs::remove_file(&temp_path);
        CoreError::message(format!("Failed to save {name}: {err}"))
    })
}

pub fn make_backup(dir: &Path, name: &str) -> Result<(), CoreError> {
    let source = dir.join(name);
    if !source.exists() {
        return Ok(());
    }
    let folder = dir.join(".fogat-backups");
    std::fs::create_dir_all(&folder)
        .map_err(|err| CoreError::message(format!("Failed to create the backups folder: {err}")))?;
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let backup = folder.join(format!("{name}.{timestamp}.bak"));
    std::fs::copy(&source, &backup)
        .map_err(|err| CoreError::message(format!("Failed to make the backup copy: {err}")))?;
    Ok(())
}

/// `Some(true)` if the EULA is accepted, `Some(false)` if it is recorded as not
/// accepted, `None` if there is no file yet (the server has never been started).
pub fn eula_accepted(dir: &Path) -> Option<bool> {
    let text = std::fs::read_to_string(dir.join("eula.txt")).ok()?;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(value) = trimmed.strip_prefix("eula=") {
            return Some(value.trim().eq_ignore_ascii_case("true"));
        }
    }
    None
}

/// Writes the `eula.txt`. Should only be called after the person explicitly
/// accepted it in the interface.
pub fn write_eula(dir: &Path, accepted: bool) -> Result<(), CoreError> {
    let value = if accepted { "true" } else { "false" };
    let content = format!(
        "#By changing the setting below to TRUE you are indicating your agreement to our EULA (https://aka.ms/MinecraftEULA).\n#{} accepted the EULA in Fogat.\neula={value}\n",
        if accepted { "You have" } else { "You have not" }
    );
    write_with_backup(dir, "eula.txt", &content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_preserves_keys() {
        let text = "# comment\nserver-port=25565\nmotd=Hello = world\nonline-mode=false\n";
        let map = parse_properties(text);
        assert_eq!(map.get("server-port").map(|s| s.as_str()), Some("25565"));
        assert_eq!(map.get("motd").map(|s| s.as_str()), Some("Hello = world"));
        assert_eq!(map.get("online-mode").map(|s| s.as_str()), Some("false"));
    }
}
