//! Server player lists: `whitelist.json`, `ops.json`,
//! `banned-players.json` and `banned-ips.json`. Every write makes a
//! backup copy first and writes via a temporary file that is renamed.

use crate::properties::{read_properties, write_with_backup};
use crate::CoreError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerList {
    Whitelist,
    Ops,
    BannedPlayers,
    BannedIps,
}

impl PlayerList {
    pub fn archive_file(self) -> &'static str {
        match self {
            PlayerList::Whitelist => "whitelist.json",
            PlayerList::Ops => "ops.json",
            PlayerList::BannedPlayers => "banned-players.json",
            PlayerList::BannedIps => "banned-ips.json",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerEntry {
    pub name: String,
    pub uuid: Option<String>,
    pub level: Option<i64>,
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawEntry {
    name: Option<String>,
    ip: Option<String>,
    uuid: Option<String>,
    level: Option<i64>,
    reason: Option<String>,
}

pub fn leer(dir: &Path, list: PlayerList) -> Result<Vec<PlayerEntry>, CoreError> {
    let path = dir.join(list.archive_file());
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(&path).map_err(|err| {
        CoreError::message(format!("Failed to read {}: {err}", list.archive_file()))
    })?;
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let raw_entries: Vec<RawEntry> = serde_json::from_str(&text).map_err(|err| {
        CoreError::message(format!(
            "{} is not a valid list: {err}",
            list.archive_file()
        ))
    })?;
    Ok(raw_entries
        .into_iter()
        .map(|e| PlayerEntry {
            name: e.name.or(e.ip).unwrap_or_default(),
            uuid: e.uuid,
            level: e.level,
            reason: e.reason,
        })
        .collect())
}

pub fn add(
    dir: &Path,
    list: PlayerList,
    name: &str,
    reason: Option<&str>,
) -> Result<Vec<PlayerEntry>, CoreError> {
    let name = name.trim();
    match list {
        PlayerList::BannedIps => {
            if name.parse::<std::net::IpAddr>().is_err() {
                return Err(CoreError::message(format!(
                    "\"{name}\" is not a valid IP address."
                )));
            }
        }
        _ => {
            let valid = name.len() >= 3
                && name.len() <= 16
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            if !valid {
                return Err(CoreError::message(format!(
                    "\"{name}\" is not a valid player name (3-16 characters: letters, numbers or _)."
                )));
            }
        }
    }
    let mut entries = leer(dir, list)?;
    if entries.iter().any(|e| e.name.eq_ignore_ascii_case(name)) {
        return Err(CoreError::message(format!(
            "\"{name}\" is already on the list."
        )));
    }

    let new_entry: Value = match list {
        PlayerList::BannedIps => json!({
            "ip": name,
            "created": current_date(),
            "source": "Fogat",
            "expires": "forever",
            "reason": reason.unwrap_or("No reason given"),
        }),
        PlayerList::BannedPlayers => {
            let uuid = resolve_uuid(dir, name)?;
            json!({
                "uuid": uuid,
                "name": name,
                "created": current_date(),
                "source": "Fogat",
                "expires": "forever",
                "reason": reason.unwrap_or("No reason given"),
            })
        }
        PlayerList::Whitelist => {
            let uuid = resolve_uuid(dir, name)?;
            json!({ "uuid": uuid, "name": name })
        }
        PlayerList::Ops => {
            let uuid = resolve_uuid(dir, name)?;
            json!({ "uuid": uuid, "name": name, "level": 4, "bypassesPlayerLimit": false })
        }
    };
    entries.push(PlayerEntry {
        name: name.to_string(),
        uuid: new_entry
            .get("uuid")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        level: new_entry.get("level").and_then(|v| v.as_i64()),
        reason: new_entry
            .get("reason")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
    });

    // Rewrites the whole file, keeping the rest of the fields exactly as they
    // were (the original JSON is read and the new entry is appended to it).
    let path = dir.join(list.archive_file());
    let mut document: Value = if path.exists() {
        let text = std::fs::read_to_string(&path).unwrap_or_else(|_| "[]".to_string());
        serde_json::from_str(&text).unwrap_or_else(|_| json!([]))
    } else {
        json!([])
    };
    if let Value::Array(items) = &mut document {
        items.push(new_entry);
    } else {
        document = json!([new_entry]);
    }
    let content = serde_json::to_string_pretty(&document)
        .map_err(|err| CoreError::message(format!("Failed to prepare the list: {err}")))?;
    write_with_backup(dir, list.archive_file(), &content)?;
    Ok(entries)
}

pub fn remove(dir: &Path, list: PlayerList, name: &str) -> Result<Vec<PlayerEntry>, CoreError> {
    let path = dir.join(list.archive_file());
    let text = std::fs::read_to_string(&path).map_err(|err| {
        CoreError::message(format!("Failed to read {}: {err}", list.archive_file()))
    })?;
    let mut document: Value = serde_json::from_str(&text).map_err(|err| {
        CoreError::message(format!(
            "{} is not a valid list: {err}",
            list.archive_file()
        ))
    })?;
    let key = if list == PlayerList::BannedIps {
        "ip"
    } else {
        "name"
    };
    let mut found = false;
    if let Value::Array(items) = &mut document {
        let before = items.len();
        items.retain(|e| {
            let matches = e
                .get(key)
                .and_then(|v| v.as_str())
                .map(|v| v.eq_ignore_ascii_case(name))
                .unwrap_or(false);
            if matches {
                found = true;
            }
            !matches
        });
        let _ = before;
    }
    if !found {
        return Err(CoreError::message(format!(
            "\"{name}\" is not on the list."
        )));
    }
    let content = serde_json::to_string_pretty(&document)
        .map_err(|err| CoreError::message(format!("Failed to prepare the list: {err}")))?;
    write_with_backup(dir, list.archive_file(), &content)?;
    leer(dir, list)
}

fn resolve_uuid(dir: &Path, name: &str) -> Result<String, CoreError> {
    // 1) Cache of players who have already joined this server.
    if let Ok(text) = std::fs::read_to_string(dir.join("usercache.json")) {
        if let Ok(cache) = serde_json::from_str::<Vec<Value>>(&text) {
            for entry in &cache {
                let matches = entry
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(|n| n.eq_ignore_ascii_case(name))
                    .unwrap_or(false);
                if matches {
                    if let Some(uuid) = entry.get("uuid").and_then(|v| v.as_str()) {
                        return Ok(uuid.to_string());
                    }
                }
            }
        }
    }
    // 2) Server without online mode: deterministic Minecraft offline UUID.
    let properties = read_properties(dir)?;
    let online = properties
        .get("online-mode")
        .map(|v| !v.eq_ignore_ascii_case("false"))
        .unwrap_or(true);
    if !online {
        return Ok(uuid_offline(name));
    }
    Err(CoreError::message(format!(
        "\"{name}\" has not joined this server yet, so their UUID is not known. Join once with that player and try again."
    )))
}

/// Minecraft offline UUID: MD5 of "OfflinePlayer:<name>" with the version 3
/// and variant bits fixed, in 8-4-4-4-12 format.
pub fn uuid_offline(name: &str) -> String {
    let digest = md5::compute(format!("OfflinePlayer:{name}").as_bytes());
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest.0);
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

fn current_date() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    format_date_utc(secs)
}

/// Epoch to "YYYY-MM-DD HH:MM:SS +0000" (UTC), with no date dependencies.
fn format_date_utc(epoch: i64) -> String {
    let days = epoch.div_euclid(86_400);
    let remainder = epoch.rem_euclid(86_400);
    let (hours, minutes, seconds) = (remainder / 3600, (remainder % 3600) / 60, remainder % 60);
    // Howard Hinnant's civil-from-days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!("{year:04}-{month:02}-{day:02} {hours:02}:{minutes:02}:{seconds:02} +0000")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_offline_format_and_value() {
        // Known value: "OfflinePlayer:Steve" (Steve's offline UUID).
        let uuid = uuid_offline("Steve");
        assert_eq!(uuid, "5627dd98-e6be-3c21-b8a8-e92344183641");
    }

    #[test]
    fn known_dates() {
        assert_eq!(format_date_utc(0), "1970-01-01 00:00:00 +0000");
        assert_eq!(format_date_utc(1_700_000_000), "2023-11-14 22:13:20 +0000");
    }
}
