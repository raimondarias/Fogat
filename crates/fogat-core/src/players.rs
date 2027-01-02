//! Server player lists: `whitelist.json`, `ops.json`,
//! `banned-players.json` and `banned-ips.json`. Every write makes a
//! backup copy first and writes via a temporary file that is renamed.

use crate::properties::{read_properties, write_with_backup};
use crate::{altay, bds, chorus, CoreError};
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

pub(crate) fn is_uuid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// Validates a player name (or IP, for the IP ban list).
pub fn check_name(list: PlayerList, name: &str) -> Result<&str, CoreError> {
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
            // Floodgate puts a dot before the names of Bedrock players.
            let (plain, shortest) = name.strip_prefix('.').map_or((name, 3), |n| (n, 1));
            let valid = (shortest..=16).contains(&plain.len())
                && plain.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            if !valid {
                return Err(CoreError::message(format!(
                    "\"{name}\" is not a valid player name (3-16 characters: letters, numbers or _)."
                )));
            }
        }
    }
    Ok(name)
}

/// Console command that makes a running server apply the change itself. Its
/// files must not be edited meanwhile: the server would overwrite them.
pub fn live_command(
    list: PlayerList,
    adding: bool,
    name: &str,
    reason: Option<&str>,
) -> Result<String, CoreError> {
    let name = check_name(list, name)?;
    // Minecraft does not know Bedrock names: Floodgate has its own command.
    if let (PlayerList::Whitelist, Some(gamertag)) = (list, name.strip_prefix('.')) {
        let verb = if adding { "add" } else { "remove" };
        return Ok(format!("fwhitelist {verb} {gamertag}"));
    }
    let verb = match (list, adding) {
        (PlayerList::Whitelist, true) => "whitelist add",
        (PlayerList::Whitelist, false) => "whitelist remove",
        (PlayerList::Ops, true) => "op",
        (PlayerList::Ops, false) => "deop",
        (PlayerList::BannedPlayers, true) => "ban",
        (PlayerList::BannedPlayers, false) => "pardon",
        (PlayerList::BannedIps, true) => "ban-ip",
        (PlayerList::BannedIps, false) => "pardon-ip",
    };
    let is_ban = adding && matches!(list, PlayerList::BannedPlayers | PlayerList::BannedIps);
    let reason: String = reason
        .filter(|_| is_ban)
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    Ok(format!("{verb} {name} {reason}").trim().to_string())
}

/// Someone who has joined this server or is on one of its lists.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownPlayer {
    pub name: String,
    pub uuid: Option<String>,
    pub online: bool,
    pub op: bool,
    pub whitelisted: bool,
    pub banned: bool,
    pub ban_reason: Option<String>,
    /// Seconds since 1970; nothing if it is for good.
    pub banned_until: Option<i64>,
    /// Milliseconds since 1970.
    pub last_seen: Option<u64>,
    pub played_minutes: Option<u64>,
}

pub fn known_players(dir: &Path, online: &[String]) -> Vec<KnownPlayer> {
    if bds::is_bedrock(dir) {
        return bds::known_players(dir, online);
    }
    fn entry<'a>(
        all: &'a mut Vec<KnownPlayer>,
        name: &str,
        uuid: Option<&str>,
    ) -> &'a mut KnownPlayer {
        let index = all
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(name))
            .unwrap_or_else(|| {
                all.push(KnownPlayer {
                    name: name.to_string(),
                    ..KnownPlayer::default()
                });
                all.len() - 1
            });
        let player = &mut all[index];
        if player.uuid.is_none() {
            player.uuid = uuid.map(str::to_string);
        }
        player
    }

    let mut all = Vec::new();
    let cache: Vec<RawEntry> = std::fs::read_to_string(dir.join("usercache.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    for cached in &cache {
        if let Some(name) = &cached.name {
            entry(&mut all, name, cached.uuid.as_deref());
        }
    }
    for name in online {
        entry(&mut all, name, None).online = true;
    }
    for list in [
        PlayerList::Whitelist,
        PlayerList::Ops,
        PlayerList::BannedPlayers,
    ] {
        for listed in read_list(dir, list).unwrap_or_default() {
            let player = entry(&mut all, &listed.name, listed.uuid.as_deref());
            match list {
                PlayerList::Whitelist => player.whitelisted = true,
                PlayerList::Ops => player.op = true,
                _ => {
                    player.banned = true;
                    player.ban_reason = listed.reason;
                }
            }
        }
    }

    for ban in crate::moderation::temporary(dir) {
        if let Some(player) = all
            .iter_mut()
            .find(|p| p.banned && p.name.eq_ignore_ascii_case(&ban.player))
        {
            player.banned_until = ban.until;
        }
    }

    let world = dir.join(
        read_properties(dir)
            .ok()
            .and_then(|map| map.get("level-name").cloned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "world".to_string()),
    );
    for player in &mut all {
        // The id becomes part of a path: only what a UUID can contain.
        let Some(uuid) = player
            .uuid
            .as_deref()
            .filter(|id| id.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
        else {
            continue;
        };
        // Newer Minecraft versions keep them inside `players`.
        player.last_seen = ["playerdata", "players/data"].iter().find_map(|folder| {
            world
                .join(folder)
                .join(format!("{uuid}.dat"))
                .metadata()
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .and_then(|time| u64::try_from(time.as_millis()).ok())
        });
        player.played_minutes = ["stats", "players/stats"].iter().find_map(|folder| {
            let text =
                std::fs::read_to_string(world.join(folder).join(format!("{uuid}.json"))).ok()?;
            let stats: Value = serde_json::from_str(&text).ok()?;
            let custom = stats.get("stats")?.get("minecraft:custom")?;
            let ticks = custom
                .get("minecraft:play_time")
                .or_else(|| custom.get("minecraft:play_one_minute"))?
                .as_u64()?;
            Some(ticks / 20 / 60)
        });
    }
    all.sort_by_key(|p| {
        (
            !p.online,
            std::cmp::Reverse(p.last_seen),
            p.name.to_lowercase(),
        )
    });
    all
}

/// Something done to a player who is connected right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlayerAction {
    Kick,
    Message,
    GameMode,
    /// Their address too, with everyone who shares it. Not in Bedrock.
    BanIp,
    /// To where another player is.
    Teleport,
    Heal,
    Feed,
    Clear,
    Kill,
    /// An item and how many: `minecraft:stone 64`.
    Give,
    /// Levels, also fewer.
    Levels,
}

impl PlayerAction {
    /// How it is noted in the history.
    pub fn name(self) -> &'static str {
        match self {
            PlayerAction::Kick => "kick",
            PlayerAction::Message => "message",
            PlayerAction::GameMode => "gameMode",
            PlayerAction::BanIp => "banIp",
            PlayerAction::Teleport => "teleport",
            PlayerAction::Heal => "heal",
            PlayerAction::Feed => "feed",
            PlayerAction::Clear => "clear",
            PlayerAction::Kill => "kill",
            PlayerAction::Give => "give",
            PlayerAction::Levels => "levels",
        }
    }
}

pub fn action_command(
    action: PlayerAction,
    name: &str,
    value: &str,
    bedrock: bool,
) -> Result<String, CoreError> {
    let in_console = |name: &str| -> Result<String, CoreError> {
        Ok(if bedrock {
            format!("\"{}\"", bds::check_name(name)?)
        } else {
            check_name(PlayerList::Ops, name)?.to_string()
        })
    };
    let name = in_console(name)?;
    // One line only: a line break would be a second command.
    let value: String = value
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(200)
        .collect();
    let value = value.trim();
    match action {
        PlayerAction::Kick => Ok(format!("kick {name} {value}").trim().to_string()),
        PlayerAction::Message if !value.is_empty() => Ok(format!("tell {name} {value}")),
        PlayerAction::GameMode
            if ["survival", "creative", "adventure", "spectator"].contains(&value) =>
        {
            Ok(format!("gamemode {value} {name}"))
        }
        PlayerAction::BanIp if !bedrock => Ok(format!("ban-ip {name} {value}").trim().to_string()),
        PlayerAction::Teleport => Ok(format!("tp {name} {}", in_console(value)?)),
        PlayerAction::Heal => Ok(effect(&name, "instant_health", bedrock)),
        PlayerAction::Feed => Ok(effect(&name, "saturation", bedrock)),
        PlayerAction::Clear => Ok(format!("clear {name}")),
        PlayerAction::Kill => Ok(format!("kill {name}")),
        PlayerAction::Give => {
            let given = value.split_once(' ').filter(|(item, count)| {
                let named = !item.is_empty()
                    && item.bytes().all(|b| {
                        b.is_ascii_lowercase() || b.is_ascii_digit() || b"_:./-".contains(&b)
                    });
                named && count.parse().is_ok_and(|count| (1..=6400).contains(&count))
            });
            match given {
                Some((item, count)) => Ok(format!("give {name} {item} {count}")),
                None => Err(CoreError::message(
                    "That item or amount is not valid.".to_string(),
                )),
            }
        }
        PlayerAction::Levels => match value.parse::<i32>() {
            Ok(levels) if levels != 0 && levels.abs() <= 10_000 => Ok(if bedrock {
                format!("xp {levels}L {name}")
            } else {
                format!("experience add {name} {levels} levels")
            }),
            _ => Err(CoreError::message(
                "That amount of levels is not valid.".to_string(),
            )),
        },
        _ => Err(CoreError::message(
            "That action is not complete.".to_string(),
        )),
    }
}

/// For an instant, enough to fill it, and without bubbles around.
fn effect(name: &str, effect: &str, bedrock: bool) -> String {
    let verb = if bedrock { "effect" } else { "effect give" };
    format!("{verb} {name} {effect} 1 20 true")
}

/// Takes away what is in one place. `slot` comes from `playerdata::slot_name`.
pub fn empty_slot_command(name: &str, slot: &str, version: &str) -> Result<String, CoreError> {
    let name = check_name(PlayerList::Ops, name)?;
    Ok(if crate::version_at_least(version, 1, 17) {
        format!("item replace entity {name} {slot} with air")
    } else {
        format!("replaceitem entity {name} {slot} air")
    })
}

/// The same for Bedrock, with `slot` from `playerdata::bedrock_slot_name`.
pub fn empty_bedrock_slot_command(name: &str, slot: &str) -> Result<String, CoreError> {
    let name = bds::check_name(name)?;
    Ok(format!("replaceitem entity \"{name}\" {slot} air"))
}

pub fn contains(entries: &[PlayerEntry], name: &str) -> bool {
    entries.iter().any(|e| e.name.eq_ignore_ascii_case(name))
}

pub fn read_list(dir: &Path, list: PlayerList) -> Result<Vec<PlayerEntry>, CoreError> {
    if altay::is_here(dir) {
        return altay::list_players(dir, list);
    }
    if chorus::is_here(dir) {
        return chorus::list_players(dir, list);
    }
    if bds::is_bedrock(dir) {
        return bds::list_players(dir, list);
    }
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
    add_until(dir, list, name, reason, None)
}

/// A ban with an end (seconds since 1970) also says it in Minecraft's list.
pub fn add_until(
    dir: &Path,
    list: PlayerList,
    name: &str,
    reason: Option<&str>,
    until: Option<i64>,
) -> Result<Vec<PlayerEntry>, CoreError> {
    if altay::is_here(dir) {
        return altay::change_player(dir, list, name, reason, true);
    }
    if chorus::is_here(dir) {
        return chorus::change_player(dir, list, name, true);
    }
    if bds::is_bedrock(dir) {
        return bds::change_player(dir, list, name, true);
    }
    let name = check_name(list, name)?;
    let mut entries = read_list(dir, list)?;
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
                "expires": until.map_or_else(|| "forever".to_string(), format_date_utc),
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
    if altay::is_here(dir) {
        return altay::change_player(dir, list, name, None, false);
    }
    if chorus::is_here(dir) {
        return chorus::change_player(dir, list, name, false);
    }
    if bds::is_bedrock(dir) {
        return bds::change_player(dir, list, name, false);
    }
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
    read_list(dir, list)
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
    // Bedrock players have their own ids, also without online mode.
    if let Some(gamertag) = name.strip_prefix('.') {
        return bedrock_uuid(gamertag);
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
    // 3) Official Mojang lookup, for players who have never joined.
    mojang_uuid(name)
}

/// The id Floodgate gives to a Bedrock player: their Xbox number.
fn bedrock_uuid(gamertag: &str) -> Result<String, CoreError> {
    // Floodgate writes the spaces of a gamertag as `_`, which it cannot have.
    xbox_number(&gamertag.replace('_', " ")).map(xuid_to_uuid)
}

/// Asks GeyserMC, which remembers who has joined servers with Geyser.
pub(crate) fn xbox_number(gamertag: &str) -> Result<u64, CoreError> {
    #[derive(Deserialize)]
    struct Found {
        xuid: u64,
    }
    let mut url = reqwest::Url::parse("https://api.geysermc.org/v2/xbox/xuid")
        .map_err(|err| CoreError::message(format!("Could not look up the player: {err}")))?;
    if let Ok(mut path) = url.path_segments_mut() {
        path.push(gamertag);
    }
    let resp = crate::downloads::http_client_with_timeout(15)?
        .get(url)
        .send()
        .map_err(|err| CoreError::message(format!("Could not look up the player: {err}")))?;
    let found: Option<Found> = resp.json().ok();
    found.map(|f| f.xuid).ok_or_else(|| {
        CoreError::message(format!(
            "The Bedrock player \"{gamertag}\" was not found. They must have joined some server with Geyser before."
        ))
    })
}

fn xuid_to_uuid(xuid: u64) -> String {
    let hex = format!("{xuid:016x}");
    format!("00000000-0000-0000-{}-{}", &hex[..4], &hex[4..])
}

fn mojang_uuid(name: &str) -> Result<String, CoreError> {
    #[derive(Deserialize)]
    struct Profile {
        id: String,
    }
    let resp = crate::downloads::http_client_with_timeout(15)?
        .get(format!(
            "https://api.mojang.com/users/profiles/minecraft/{name}"
        ))
        .send()
        .map_err(|err| CoreError::message(format!("Could not look up the player: {err}")))?;
    if matches!(resp.status().as_u16(), 204 | 404) {
        return Err(CoreError::message(format!(
            "There is no Minecraft account called \"{name}\"."
        )));
    }
    let profile: Profile = resp
        .error_for_status()
        .and_then(|r| r.json())
        .map_err(|err| CoreError::message(format!("Could not look up the player: {err}")))?;
    hyphenated(&profile.id)
        .ok_or_else(|| CoreError::message("Mojang returned an unexpected player ID.".to_string()))
}

fn hyphenated(hex: &str) -> Option<String> {
    if hex.len() != 32 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    ))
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

pub(crate) fn current_date() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    format_date_utc(secs)
}

/// Epoch to "YYYY-MM-DD HH:MM:SS +0000" (UTC), with no date dependencies.
pub(crate) fn format_date_utc(epoch: i64) -> String {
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
    fn bedrock_players_have_a_dot_and_their_own_id() {
        assert!(check_name(PlayerList::Ops, ".Jo").is_ok());
        assert!(check_name(PlayerList::Ops, "Jo").is_err());
        assert!(check_name(PlayerList::Ops, "..Jo").is_err());
        let live = |list| live_command(list, true, ".Jo", None).unwrap();
        assert_eq!(live(PlayerList::Whitelist), "fwhitelist add Jo");
        assert_eq!(live(PlayerList::Ops), "op .Jo");
        assert_eq!(
            xuid_to_uuid(2535453759792258),
            "00000000-0000-0000-0009-01fb54b26482"
        );
    }

    #[test]
    fn uuid_offline_format_and_value() {
        // Known value: "OfflinePlayer:Steve" (Steve's offline UUID).
        let uuid = uuid_offline("Steve");
        assert_eq!(uuid, "5627dd98-e6be-3c21-b8a8-e92344183641");
    }

    #[test]
    fn live_commands_cannot_be_injected() {
        let ban = live_command(PlayerList::BannedPlayers, true, "Steve", Some("a\nop Eve"));
        assert_eq!(ban.unwrap(), "ban Steve a op Eve");
        assert!(live_command(PlayerList::Ops, true, "Steve\nop Eve", None).is_err());
        assert_eq!(
            live_command(PlayerList::Whitelist, false, "Steve", Some("x")).unwrap(),
            "whitelist remove Steve"
        );
        assert_eq!(
            hyphenated("069a79f444e94726a5befca90e38aaf5").unwrap(),
            "069a79f4-44e9-4726-a5be-fca90e38aaf5"
        );
    }

    #[test]
    fn known_dates() {
        assert_eq!(format_date_utc(0), "1970-01-01 00:00:00 +0000");
        assert_eq!(format_date_utc(1_700_000_000), "2023-11-14 22:13:20 +0000");
    }

    #[test]
    fn known_players_join_every_source() {
        let dir = std::env::temp_dir().join(format!("fogat-known-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let id = "069a79f4-44e9-4726-a5be-fca90e38aaf5";
        std::fs::create_dir_all(dir.join("world/stats")).unwrap();
        std::fs::create_dir_all(dir.join("world/playerdata")).unwrap();
        std::fs::write(
            dir.join("usercache.json"),
            format!(r#"[{{"name":"Alex","uuid":"{id}"}},{{"name":"Evil","uuid":"../../x"}}]"#),
        )
        .unwrap();
        std::fs::write(
            dir.join("ops.json"),
            format!(r#"[{{"name":"alex","uuid":"{id}","level":4}}]"#),
        )
        .unwrap();
        std::fs::write(dir.join(format!("world/playerdata/{id}.dat")), "").unwrap();
        std::fs::write(
            dir.join(format!("world/stats/{id}.json")),
            r#"{"stats":{"minecraft:custom":{"minecraft:play_time":144000}}}"#,
        )
        .unwrap();
        let all = known_players(&dir, &["Steve".to_string()]);
        assert_eq!(all.len(), 3);
        assert!(all[0].name == "Steve" && all[0].online);
        assert!(all[1].name == "Alex" && all[1].op && all[1].last_seen.is_some());
        assert_eq!(all[1].played_minutes, Some(120));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn actions_are_always_a_single_command() {
        assert_eq!(
            action_command(PlayerAction::Kick, "Alex", "bye\nstop", false).unwrap(),
            "kick Alex bye stop"
        );
        assert!(action_command(PlayerAction::Kick, "@a", "", false).is_err());
        assert!(action_command(PlayerAction::GameMode, "Alex", "god", false).is_err());
        assert!(action_command(PlayerAction::Message, "Alex", " ", false).is_err());
        assert_eq!(
            action_command(PlayerAction::GameMode, "My Name", "creative", true).unwrap(),
            "gamemode creative \"My Name\""
        );
        assert!(action_command(PlayerAction::Kick, "a\" b", "", true).is_err());
        assert!(action_command(PlayerAction::Kick, "@a", "", true).is_err());
        let java = |action, value| action_command(action, "Alex", value, false);
        assert!(java(PlayerAction::Teleport, "@a").is_err());
        assert!(java(PlayerAction::Give, "stone[a=b] 1").is_err());
        assert!(java(PlayerAction::Give, "minecraft:stone 0").is_err());
        assert_eq!(
            java(PlayerAction::Give, "minecraft:stone 64").unwrap(),
            "give Alex minecraft:stone 64"
        );
        assert_eq!(
            java(PlayerAction::Levels, "-3").unwrap(),
            "experience add Alex -3 levels"
        );
        assert!(action_command(PlayerAction::BanIp, "Alex", "", true).is_err());
    }
}
