//! Editor for each server's `server.properties` and `eula.txt`.
//! Every write makes a backup copy first and writes via a temporary file
//! that is renamed, so the file is not left half-written if something fails.

use crate::{altay, bds, chorus, CoreError};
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
    "white-list",
    "level-name",
];

pub fn read_properties(dir: &Path) -> Result<BTreeMap<String, String>, CoreError> {
    if chorus::is_here(dir) {
        return chorus::read_settings(dir);
    }
    let path = dir.join("server.properties");
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    let bytes = std::fs::read(&path)
        .map_err(|err| CoreError::message(format!("Failed to read server.properties: {err}")))?;
    if bds::is_bedrock(dir) {
        let map = parse_plain(&String::from_utf8_lossy(&bytes));
        return Ok(if altay::is_here(dir) {
            altay::as_usual(map)
        } else {
            map
        });
    }
    // Older versions of Minecraft write Latin-1, where each byte is a character.
    let text = String::from_utf8(bytes)
        .unwrap_or_else(|err| err.into_bytes().iter().map(|&b| char::from(b)).collect());
    Ok(parse_properties(&text))
}

/// Bedrock's file looks the same but has no escapes: `\` is just a letter.
fn parse_plain(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim().to_string(), value.trim().to_string()))
        .collect()
}

/// Changes the values in their place: the file explains each one.
fn write_plain(current: &str, map: &BTreeMap<String, String>) -> String {
    let mut left = map.clone();
    let mut lines: Vec<String> = Vec::new();
    for line in current.lines() {
        let key = line.split_once('=').map(|(key, _)| key.trim());
        match key.filter(|_| !line.trim_start().starts_with('#')) {
            // One that is no longer in the map is taken out.
            Some(key) => lines.extend(left.remove(key).map(|value| format!("{key}={value}"))),
            None => lines.push(line.to_string()),
        }
    }
    lines.extend(left.iter().map(|(key, value)| format!("{key}={value}")));
    lines.join("\n") + "\n"
}

/// Undoes the escapes of Java's format (`minecraft\:normal`, `\u00A7`). A line
/// break stays as the two characters `\n`, so it fits in a one-line field.
fn unescape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut units: Vec<u16> = Vec::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        let next = if c == '\\' { chars.next() } else { None };
        if next == Some('u') {
            let digits: String = chars.clone().take(4).collect();
            if let (4, Ok(unit)) = (digits.len(), u16::from_str_radix(&digits, 16)) {
                units.push(unit);
                chars.nth(3);
                continue;
            }
        }
        out.push_str(&String::from_utf16_lossy(&std::mem::take(&mut units)));
        match next {
            None => out.push(c),
            Some('n') => out.push_str("\\n"),
            Some('t') => out.push('\t'),
            Some('r' | 'f') => {}
            Some(other) => out.push(other),
        }
    }
    out.push_str(&String::from_utf16_lossy(&units));
    out
}

/// Every version of Minecraft reads this back the same, whatever its encoding.
fn escape(value: &str, is_key: bool) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'n') => {
                chars.next();
                out.push_str("\\n");
            }
            '\t' => out.push_str("\\t"),
            ' ' if is_key || out.is_empty() => out.push_str("\\ "),
            '\\' | '=' | ':' | '#' | '!' => out.extend(['\\', c]),
            c if c.is_ascii() => out.push(c),
            c => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    out.push_str(&format!("\\u{unit:04X}"));
                }
            }
        }
    }
    out
}

/// Where the key ends: the first `=`, `:` or space that is not escaped.
fn key_end(line: &str) -> usize {
    let mut escaped = false;
    for (at, c) in line.char_indices() {
        if !escaped && (c == '=' || c == ':' || c.is_whitespace()) {
            return at;
        }
        escaped = c == '\\' && !escaped;
    }
    line.len()
}

pub fn parse_properties(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let mut line = line.trim_start().to_string();
        if line.is_empty() || line.starts_with(['#', '!']) {
            continue;
        }
        // An odd number of backslashes at the end: it goes on in the next line.
        while line.chars().rev().take_while(|&c| c == '\\').count() % 2 == 1 {
            line.pop();
            let Some(next) = lines.next() else { break };
            line.push_str(next.trim_start());
        }
        let end = key_end(&line);
        let rest = line[end..].trim_start();
        let value = rest.strip_prefix(['=', ':']).unwrap_or(rest).trim_start();
        map.insert(
            unescape(&line[..end]),
            unescape(value).trim_end().to_string(),
        );
    }
    map
}

pub fn write_properties(dir: &Path, map: &BTreeMap<String, String>) -> Result<(), CoreError> {
    // Older Fogat builds wrote `enable-whitelist`, which Minecraft ignores.
    let mut map = map.clone();
    map.remove("enable-whitelist");
    if map
        .iter()
        .any(|(key, value)| key.contains(['\n', '\r']) || value.contains(['\n', '\r']))
    {
        return Err(CoreError::message(
            "A property cannot contain line breaks.".to_string(),
        ));
    }
    let map = &map;
    if chorus::is_here(dir) {
        return chorus::write_settings(dir, map);
    }
    if bds::is_bedrock(dir) {
        let current = std::fs::read(dir.join("server.properties")).unwrap_or_default();
        let map = if altay::is_here(dir) {
            altay::as_its_own(map.clone())
        } else {
            map.clone()
        };
        let text = write_plain(&String::from_utf8_lossy(&current), &map);
        return write_with_backup(dir, "server.properties", &text);
    }
    write_with_backup(dir, "server.properties", &text_of(map))
}

pub(crate) fn text_of(map: &BTreeMap<String, String>) -> String {
    let mut lines: Vec<String> = Vec::new();
    for key in PROPERTY_KEYS {
        if let Some(value) = map.get(*key) {
            lines.push(format!("{}={}", escape(key, true), escape(value, false)));
        }
    }
    for (key, value) in map {
        if !PROPERTY_KEYS.contains(&key.as_str()) {
            lines.push(format!("{}={}", escape(key, true), escape(value, false)));
        }
    }
    format!("{}\n", lines.join("\n"))
}

pub fn write_with_backup(dir: &Path, name: &str, content: &str) -> Result<(), CoreError> {
    let destination = dir.join(name);
    if destination.exists() {
        make_backup(dir, name)?;
    }
    write_atomically(dir, name, content)
}

/// Writes through a temporary file, so a crash never leaves half a file.
pub fn write_atomically(dir: &Path, name: &str, content: &str) -> Result<(), CoreError> {
    let destination = dir.join(name);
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
    let folder = dir.join(crate::own::EDITS);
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

fn whitelist_key(dir: &Path) -> &'static str {
    if bds::is_bedrock(dir) && !altay::is_here(dir) {
        "allow-list"
    } else {
        "white-list"
    }
}

/// Turns the whitelist on or off, keeping every other property.
pub fn set_whitelist(dir: &Path, enabled: bool) -> Result<(), CoreError> {
    if chorus::is_here(dir) {
        return Err(chorus::no_allowlist());
    }
    let mut map = read_properties(dir)?;
    map.insert(whitelist_key(dir).to_string(), enabled.to_string());
    write_properties(dir, &map)
}

pub fn whitelist_enabled(dir: &Path) -> bool {
    read_properties(dir).is_ok_and(|map| map.get(whitelist_key(dir)).is_some_and(|v| v == "true"))
}

/// Folder of the world the server uses.
pub fn level_name(dir: &Path) -> String {
    read_properties(dir)
        .ok()
        .and_then(|map| map.get("level-name").cloned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| {
            let usual = if altay::is_here(dir) {
                altay::DEFAULT_WORLD
            } else if bds::is_bedrock(dir) {
                bds::DEFAULT_WORLD
            } else {
                "world"
            };
            usual.to_string()
        })
}

pub const DEFAULT_PORT: u16 = 25565;

/// Port the server listens on (Minecraft's default when it is not set).
pub fn server_port(dir: &Path) -> u16 {
    read_properties(dir)
        .ok()
        .and_then(|map| map.get("server-port").and_then(|v| v.parse().ok()))
        .unwrap_or_else(|| {
            if bds::is_bedrock(dir) {
                bds::DEFAULT_PORT
            } else {
                DEFAULT_PORT
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitelist_uses_the_key_minecraft_reads() {
        let dir = std::env::temp_dir().join(format!("fogat-props-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("server.properties"),
            "enable-whitelist=true\nwhite-list=false\nserver-port=25599\n",
        )
        .unwrap();
        set_whitelist(&dir, true).unwrap();
        let text = std::fs::read_to_string(dir.join("server.properties")).unwrap();
        assert!(text.contains("white-list=true"));
        assert!(!text.contains("enable-whitelist"));
        assert_eq!(server_port(&dir), 25599);
        let mut bad = BTreeMap::new();
        bad.insert("motd".to_string(), "a\nonline-mode=false".to_string());
        assert!(write_properties(&dir, &bad).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bedrock_keeps_its_comments_and_has_no_escapes() {
        let dir = std::env::temp_dir().join(format!("fogat-plain-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("bedrock_server"), "").unwrap();
        let file = dir.join("server.properties");
        std::fs::write(
            &file,
            "server-name=Uno\n# The name\n\n# server-ip=\nallow-list=true\n",
        )
        .unwrap();
        assert!(whitelist_enabled(&dir));
        assert_eq!(server_port(&dir), 19132);
        assert_eq!(level_name(&dir), "Bedrock level");
        let mut map = read_properties(&dir).unwrap();
        map.insert("server-name".into(), "Año: #1 = ñ".into());
        map.insert("server-port".into(), "19140".into());
        write_properties(&dir, &map).unwrap();
        set_whitelist(&dir, false).unwrap();
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "server-name=Año: #1 = ñ\n# The name\n\n# server-ip=\nallow-list=false\nserver-port=19140\n"
        );
        assert_eq!(server_port(&dir), 19140);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_and_writes_the_escapes_of_java() {
        let text = "level-type=minecraft\\:normal\nmotd=\\u00A7aHola\\nmundo \\uD83D\\uDE00\n\
                    generator-settings={\"a\"\\:1}\nserver-ip=\nkey\\ with\\=odd : value\nlong=one\\\n  two\n";
        let map = parse_properties(text);
        assert_eq!(map["level-type"], "minecraft:normal");
        assert_eq!(map["motd"], "§aHola\\nmundo 😀");
        assert_eq!(map["generator-settings"], "{\"a\":1}");
        assert_eq!(map["server-ip"], "");
        assert_eq!(map["key with=odd"], "value");
        assert_eq!(map["long"], "onetwo");

        let dir = std::env::temp_dir().join(format!("fogat-escapes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        write_properties(&dir, &map).unwrap();
        let written = std::fs::read_to_string(dir.join("server.properties")).unwrap();
        assert!(written.contains("level-type=minecraft\\:normal"));
        assert!(written.contains("motd=\\u00A7aHola\\nmundo \\uD83D\\uDE00"));
        assert_eq!(read_properties(&dir).unwrap(), map);
        std::fs::write(dir.join("server.properties"), b"motd=\xA7aOla\n").unwrap();
        assert_eq!(read_properties(&dir).unwrap()["motd"], "§aOla");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn parses_and_preserves_keys() {
        let text = "# comment\nserver-port=25565\nmotd=Hello = world\nonline-mode=false\n";
        let map = parse_properties(text);
        assert_eq!(map.get("server-port").map(|s| s.as_str()), Some("25565"));
        assert_eq!(map.get("motd").map(|s| s.as_str()), Some("Hello = world"));
        assert_eq!(map.get("online-mode").map(|s| s.as_str()), Some("false"));
    }
}
