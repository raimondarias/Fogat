//! Mojang's official Bedrock server: its download, its players and the few
//! things it does differently. It only exists for Windows and Linux; a Mac and a
//! phone run the one of Linux (see `small_linux` and `box64`).

use crate::bedrock_builds::{offers, Piece};
use crate::content::{move_into, Staging};
use crate::downloads::{download_file, http_client_with_timeout, unzip_to};
use crate::mcjars::ProgressCallback;
use crate::players::{self, KnownPlayer, PlayerEntry, PlayerList};
use crate::{own, properties, CoreError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

pub const KIND: &str = "Bedrock";
pub const DEFAULT_PORT: u16 = 19132;
pub const DEFAULT_WORLD: &str = "Bedrock level";
/// Same names as in the official zip.
const PROGRAMS: [&str; 2] = ["bedrock_server.exe", "bedrock_server"];
const LINKS: &str = "https://net-secondary.web.minecraft-services.net/api/v1.0/download/links";
/// What belongs to the person: an update never touches it.
const KEPT: &[&str] = &[
    "server.properties",
    "allowlist.json",
    "permissions.json",
    "eula.txt",
    "worlds",
    "config",
    "backups",
];
/// Folders where the game's packs and the person's live together.
pub(crate) const PACK_FOLDERS: [&str; 2] = ["behavior_packs", "resource_packs"];

/// Whether this folder has the official Bedrock server.
/// Whether its players and worlds are Bedrock's, whoever made the server.
pub fn is_bedrock(server_dir: &Path) -> bool {
    program(server_dir).is_some()
        || crate::chorus::is_here(server_dir)
        || crate::altay::is_here(server_dir)
}

/// The same, by the name of its software.
pub fn is_bedrock_kind(kind: &str) -> bool {
    is_mojangs(kind) || kind == crate::chorus::KIND || kind == crate::altay::KIND
}

/// The ones with Mojang's own server inside, whose terms come before the download.
pub fn is_mojangs(kind: &str) -> bool {
    kind == KIND || kind == crate::endstone::KIND
}

pub(crate) fn require_terms(server_dir: &Path) -> Result<(), CoreError> {
    if let Some(problem) = problem() {
        return Err(CoreError::message(problem.to_string()));
    }
    if properties::eula_accepted(server_dir) != Some(true) {
        return Err(CoreError::message(
            "Accept the Minecraft licence before downloading the Bedrock server.".to_string(),
        ));
    }
    Ok(())
}

pub fn program(server_dir: &Path) -> Option<&'static str> {
    PROGRAMS
        .into_iter()
        .find(|name| server_dir.join(name).is_file())
}

/// Why this PC cannot run it, if it cannot.
pub fn problem() -> Option<&'static str> {
    #[cfg(target_os = "macos")]
    let problem = (!fogat_linux::is_possible()).then_some("The official Bedrock server needs macOS 13 or later. On this Mac, create a Paper server and turn on Bedrock players in Friends.");
    #[cfg(not(target_os = "macos"))]
    let problem = (!cfg!(any(
        all(target_arch = "x86_64", any(windows, target_os = "linux")),
        all(target_arch = "aarch64", target_os = "android")
    )))
    .then_some("The official Bedrock server does not work on the processor of this PC.");
    problem
}

#[derive(Deserialize)]
struct Links {
    result: LinkList,
}

#[derive(Deserialize)]
struct LinkList {
    links: Vec<Link>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Link {
    download_type: String,
    download_url: String,
}

fn no_answer(err: impl std::fmt::Display) -> CoreError {
    CoreError::message(format!(
        "Could not find the Bedrock server on minecraft.net: {err}"
    ))
}

/// Version and address of the only one Mojang itself offers: the newest.
fn latest() -> Result<(String, String), CoreError> {
    let wanted = if cfg!(windows) {
        "serverBedrockWindows"
    } else {
        "serverBedrockLinux"
    };
    let links: Links = http_client_with_timeout(30)?
        .get(LINKS)
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(no_answer)?;
    let url = links
        .result
        .links
        .into_iter()
        .find(|l| l.download_type == wanted)
        .map(|l| l.download_url)
        .filter(|url| url.starts_with("https://www.minecraft.net/"))
        .ok_or_else(|| no_answer("-"))?;
    let version = version_in(&url).ok_or_else(|| no_answer("-"))?;
    Ok((version, url))
}

pub(crate) fn version_in(url: &str) -> Option<String> {
    let name = url.rsplit('/').next()?;
    let version = name.strip_prefix("bedrock-server-")?.strip_suffix(".zip")?;
    let valid = version.contains('.') && version.chars().all(|c| c.is_ascii_digit() || c == '.');
    valid.then(|| version.to_string())
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for part in bytes.chunks(3) {
        let n = part
            .iter()
            .chain([0, 0].iter())
            .take(3)
            .fold(0u32, |n, b| (n << 8) | u32::from(*b));
        for i in 0..4 {
            out.push(if i <= part.len() {
                char::from(LETTERS[(n >> (18 - 6 * i)) as usize & 63])
            } else {
                '='
            });
        }
    }
    out
}

fn md5_of(path: &Path) -> std::io::Result<String> {
    let mut context = md5::Context::new();
    std::io::copy(&mut std::fs::File::open(path)?, &mut context)?;
    Ok(base64(&context.compute().0))
}

pub(crate) const FROM: &str = "https://www.minecraft.net/bedrockdedicatedserver/";

/// The published ones, by the version in the name of their file: `1.26.71.1`.
fn published() -> Result<Vec<(String, Piece)>, CoreError> {
    let all = offers("bedrock", &[FROM])?;
    Ok(all
        .into_iter()
        .filter_map(|offer| {
            let piece = offer.pieces.into_iter().next()?;
            Some((version_in(&piece.url)?, piece))
        })
        .collect())
}

/// Every version that works here, newest first. The very newest may be at
/// Mojang a while before it is in the list, and players are updated to it.
pub fn versions() -> Result<Vec<String>, CoreError> {
    let (newest, published) = (latest(), published());
    let mut all: Vec<String> = match published {
        Ok(published) => published.into_iter().map(|(version, _)| version).collect(),
        // Without the list there is still the newest.
        Err(err) => return newest.map(|(version, _)| vec![version]).map_err(|_| err),
    };
    if let Ok((newest, _)) = newest {
        if !all.contains(&newest) {
            all.insert(0, newest);
        }
    }
    Ok(all)
}

/// Installs the server, or puts another version in its place. Returns its
/// program. The person must have accepted Mojang's terms before: they cover the
/// download.
pub fn install(
    server_dir: &Path,
    version: &str,
    progress: ProgressCallback<'_>,
) -> Result<String, CoreError> {
    require_terms(server_dir)?;
    progress("Looking for the Bedrock server…".to_string());
    let published = published().unwrap_or_default();
    let found = published.into_iter().find(|(one, _)| one == version);
    let staging = Staging::new(server_dir)?;
    let zip = staging.path.join("server.zip");
    progress(format!("Downloading Bedrock {version}…"));
    if let Some((_, piece)) = found {
        let hash = Some(piece.sha256.as_str());
        download_file(&piece.url, &zip, piece.size, hash, None, None, progress)?;
    } else {
        let (_, url) = latest()?;
        if version_in(&url).as_deref() != Some(version) {
            return Err(CoreError::message(format!(
                "{KIND} has no version {version}."
            )));
        }
        download_newest(&url, &zip, progress)?;
    }
    unpack(&[zip], &staging.path, server_dir, progress)
}

/// Puts what there is in some `.zip` files in the server. Returns its program.
pub(crate) fn unpack(
    zips: &[std::path::PathBuf],
    staging: &Path,
    server_dir: &Path,
    progress: ProgressCallback<'_>,
) -> Result<String, CoreError> {
    progress("Unzipping the server…".to_string());
    let unpacked = staging.join("server");
    for zip in zips {
        unzip_to(zip, &unpacked)?;
    }
    let program = program(&unpacked).ok_or_else(|| {
        CoreError::message("The download has no Bedrock server inside.".to_string())
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            unpacked.join(program),
            std::fs::Permissions::from_mode(0o755),
        )
        .map_err(|err| CoreError::message(format!("Could not prepare the server: {err}")))?;
    }
    put_in_place(&unpacked, server_dir)?;
    Ok(program.to_string())
}

/// From Mojang itself, which only says the MD5 of its file.
fn download_newest(url: &str, zip: &Path, progress: ProgressCallback<'_>) -> Result<(), CoreError> {
    let head = http_client_with_timeout(30)?
        .head(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(no_answer)?;
    let published = head
        .headers()
        .get("content-md5")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    download_file(url, zip, 0, None, None, None, progress)?;
    let Some(published) = published else {
        return Ok(());
    };
    let found = md5_of(zip)
        .map_err(|err| CoreError::message(format!("Could not read a server file: {err}")))?;
    if found == published {
        return Ok(());
    }
    Err(CoreError::message(
        "The download does not match the published MD5 checksum; it has been discarded."
            .to_string(),
    ))
}

fn write_own(server_dir: &Path, name: &str, text: &str) -> Result<(), CoreError> {
    let dir = own::dir(server_dir)
        .map_err(|err| CoreError::message(format!("Could not create the data folder: {err}")))?;
    properties::write_atomically(&dir, name, text)
}

fn names_in(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect()
}

fn replace(source: &Path, dest: &Path) -> Result<(), CoreError> {
    let removed = if dest.is_dir() {
        std::fs::remove_dir_all(dest)
    } else if dest.exists() {
        std::fs::remove_file(dest)
    } else {
        Ok(())
    };
    removed.map_err(|err| {
        CoreError::message(format!(
            "Could not replace {}: {err}",
            dest.file_name().unwrap_or_default().to_string_lossy()
        ))
    })?;
    move_into(source, dest)
}

/// Puts the new files over the old ones, except those of the person.
fn put_in_place(new: &Path, server_dir: &Path) -> Result<(), CoreError> {
    let before = game_packs(server_dir);
    let mut packs = BTreeMap::new();
    for name in names_in(new) {
        let dest = server_dir.join(&name);
        if PACK_FOLDERS.contains(&name.as_str()) {
            let own = names_in(&new.join(&name));
            for gone in before.get(&name).into_iter().flatten() {
                let old = dest.join(gone);
                if !own.contains(gone) && !gone.contains(['/', '\\']) && old.is_dir() {
                    let _ = std::fs::remove_dir_all(old);
                }
            }
            for pack in &own {
                replace(&new.join(&name).join(pack), &dest.join(pack))?;
            }
            packs.insert(name, own);
        } else if !(KEPT.contains(&name.as_str()) && dest.exists()) {
            replace(&new.join(&name), &dest)?;
        }
    }
    write_own(server_dir, own::GAME_PACKS, &json!(packs).to_string())
}

/// The packs that came with the server, by folder.
pub(crate) fn game_packs(server_dir: &Path) -> BTreeMap<String, Vec<String>> {
    std::fs::read_to_string(server_dir.join(own::DIR).join(own::GAME_PACKS))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Settings of a new server. Anyone with the address can join, as in Java;
/// everybody is still checked against Xbox.
pub fn first_settings(server_dir: &Path, name: &str, port: u16) -> Result<(), CoreError> {
    let mut map = properties::read_properties(server_dir)?;
    // The game shows this name; it cannot have semicolons.
    map.insert("server-name".into(), name.replace(';', ","));
    map.insert("server-port".into(), port.to_string());
    map.insert("allow-list".into(), "false".into());
    // Without it, the game shows neither its name nor its players.
    map.insert("enable-lan-visibility".into(), "true".into());
    properties::write_properties(server_dir, &map)
}

// ---- Players ----

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Seen {
    name: String,
    /// Milliseconds since 1970.
    last: u64,
}

fn seen(server_dir: &Path) -> BTreeMap<String, Seen> {
    std::fs::read_to_string(server_dir.join(own::DIR).join(own::PLAYERS))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Before the name of whoever joined without the server saying their number.
pub(crate) const UNKNOWN: &str = "name:";

/// Remembers who has just joined or left.
pub(crate) fn remember(server_dir: &Path, name: &str, xuid: &str) {
    let mut all = seen(server_dir);
    let last = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default();
    all.insert(
        xuid.to_string(),
        Seen {
            name: name.to_string(),
            last,
        },
    );
    let _ = write_own(server_dir, own::PLAYERS, &json!(all).to_string());
}

/// Name and Xbox number in `Player connected: Name, xuid: 123`.
pub(crate) fn player_in(message: &str) -> Option<(&str, &str, bool)> {
    let (rest, joined) = message
        .strip_prefix("Player connected: ")
        .map(|rest| (rest, true))
        .or_else(|| Some((message.strip_prefix("Player disconnected: ")?, false)))?;
    let (name, xuid) = rest.split_once(", xuid: ")?;
    let xuid = xuid.split(',').next()?.trim();
    let valid = check_name(name).is_ok() && xuid.bytes().all(|b| b.is_ascii_digit());
    valid.then_some((name, xuid, joined))
}

/// Gamertags may have spaces. Nothing that could break out of the quotes.
pub(crate) fn check_name(name: &str) -> Result<&str, CoreError> {
    let name = name.trim();
    let valid = (1..=32).contains(&name.chars().count())
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '"' | '\\' | '@'));
    if valid {
        Ok(name)
    } else {
        Err(CoreError::message(format!(
            "\"{name}\" is not a valid Xbox name."
        )))
    }
}

fn file_of(list: PlayerList) -> Option<&'static str> {
    match list {
        PlayerList::Whitelist => Some("allowlist.json"),
        PlayerList::Ops => Some("permissions.json"),
        _ => None,
    }
}

/// What makes a running server read the list again.
pub fn reload_command(list: PlayerList) -> Option<&'static str> {
    match list {
        PlayerList::Whitelist => Some("allowlist reload"),
        PlayerList::Ops => Some("permission reload"),
        _ => None,
    }
}

fn entries(server_dir: &Path, file: &str) -> Result<Vec<Value>, CoreError> {
    let text = match std::fs::read_to_string(server_dir.join(file)) {
        Ok(text) if !text.trim().is_empty() => text,
        Ok(_) => return Ok(Vec::new()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(CoreError::message(format!("Failed to read {file}: {err}"))),
    };
    serde_json::from_str(&text)
        .map_err(|err| CoreError::message(format!("{file} is not a valid list: {err}")))
}

fn text_of<'a>(entry: &'a Value, key: &str) -> Option<&'a str> {
    entry.get(key)?.as_str()
}

pub(crate) fn list_players(
    server_dir: &Path,
    list: PlayerList,
) -> Result<Vec<PlayerEntry>, CoreError> {
    let Some(file) = file_of(list) else {
        return Ok(Vec::new());
    };
    let known = seen(server_dir);
    Ok(entries(server_dir, file)?
        .iter()
        .filter(|e| list != PlayerList::Ops || text_of(e, "permission") == Some("operator"))
        .filter_map(|e| {
            let xuid = text_of(e, "xuid");
            let name = text_of(e, "name")
                .or_else(|| known.get(xuid?).map(|s| s.name.as_str()))
                .or(xuid)?;
            Some(PlayerEntry {
                name: name.to_string(),
                uuid: xuid.map(str::to_string),
                level: None,
                reason: None,
            })
        })
        .collect())
}

fn xuid_of(server_dir: &Path, name: &str) -> Option<String> {
    let same = |other: &str| other.eq_ignore_ascii_case(name);
    seen(server_dir)
        .into_iter()
        .find(|(xuid, s)| same(&s.name) || xuid == name)
        .map(|(xuid, _)| xuid)
        .or_else(|| {
            entries(server_dir, "allowlist.json")
                .ok()?
                .iter()
                .find(|e| text_of(e, "name").is_some_and(same))
                .and_then(|e| text_of(e, "xuid").map(str::to_string))
        })
}

pub(crate) fn change_player(
    server_dir: &Path,
    list: PlayerList,
    name: &str,
    adding: bool,
) -> Result<Vec<PlayerEntry>, CoreError> {
    let file = file_of(list)
        .ok_or_else(|| CoreError::message("Bedrock has no list of banned players.".to_string()))?;
    let name = check_name(name)?;
    let present = players::contains(&list_players(server_dir, list)?, name);
    if present && adding {
        return Err(CoreError::message(format!(
            "\"{name}\" is already on the list."
        )));
    }
    if !present && !adding {
        return Err(CoreError::message(format!(
            "\"{name}\" is not on the list."
        )));
    }
    let known = xuid_of(server_dir, name);
    let mut all = entries(server_dir, file)?;
    match (list, adding) {
        (PlayerList::Ops, true) => {
            let xuid = match known {
                Some(xuid) => xuid,
                None => players::xbox_number(name)?.to_string(),
            };
            all.retain(|e| text_of(e, "xuid") != Some(&xuid));
            all.push(json!({ "permission": "operator", "xuid": xuid }));
            if !seen(server_dir).contains_key(&xuid) {
                let mut names = seen(server_dir);
                names.insert(
                    xuid,
                    Seen {
                        name: name.to_string(),
                        last: 0,
                    },
                );
                write_own(server_dir, own::PLAYERS, &json!(names).to_string())?;
            }
        }
        (PlayerList::Ops, false) => {
            all.retain(|e| {
                let xuid = text_of(e, "xuid");
                xuid != known.as_deref() && xuid != Some(name)
            });
        }
        (_, true) => {
            let mut entry = json!({ "ignoresPlayerLimit": false, "name": name });
            if let Some(xuid) = known {
                entry["xuid"] = json!(xuid);
            }
            all.push(entry);
        }
        (_, false) => {
            all.retain(|e| !text_of(e, "name").is_some_and(|n| n.eq_ignore_ascii_case(name)));
        }
    }
    let text = serde_json::to_string_pretty(&all)
        .map_err(|err| CoreError::message(format!("Failed to write the file: {err}")))?;
    properties::write_with_backup(server_dir, file, &text)?;
    list_players(server_dir, list)
}

pub(crate) fn known_players(server_dir: &Path, online: &[String]) -> Vec<KnownPlayer> {
    let mut all: Vec<KnownPlayer> = seen(server_dir)
        .into_iter()
        .map(|(xuid, s)| KnownPlayer {
            name: s.name,
            uuid: Some(xuid).filter(|xuid| !xuid.starts_with(UNKNOWN)),
            last_seen: Some(s.last).filter(|at| *at > 0),
            ..KnownPlayer::default()
        })
        .collect();
    let mut mark = |name: &str, change: &dyn Fn(&mut KnownPlayer)| {
        let at = all
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(name))
            .unwrap_or_else(|| {
                all.push(KnownPlayer {
                    name: name.to_string(),
                    ..KnownPlayer::default()
                });
                all.len() - 1
            });
        change(&mut all[at]);
    };
    for name in online {
        mark(name, &|p| p.online = true);
    }
    for entry in players::read_list(server_dir, PlayerList::Whitelist).unwrap_or_default() {
        mark(&entry.name, &|p| p.whitelisted = true);
    }
    for entry in players::read_list(server_dir, PlayerList::BannedPlayers).unwrap_or_default() {
        mark(&entry.name, &|p| {
            p.banned = true;
            p.ban_reason.clone_from(&entry.reason);
        });
    }
    for entry in players::read_list(server_dir, PlayerList::Ops).unwrap_or_default() {
        mark(&entry.name, &|p| p.op = true);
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

/// `Bedrock level/db/CURRENT:16, …`: what a copy made while the server runs
/// has to take of each file.
pub(crate) fn sizes_in(line: &str) -> BTreeMap<String, u64> {
    let mut sizes = BTreeMap::new();
    let mut name = String::new();
    for piece in line.split(", ") {
        if !name.is_empty() {
            name += ", ";
        }
        name += piece;
        if let Some((path, size)) = name.rsplit_once(':') {
            if let Ok(size) = size.trim().parse() {
                sizes.insert(path.to_string(), size);
                name.clear();
            }
        }
    }
    sizes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("fogat-bds-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("bedrock_server"), "").unwrap();
        dir
    }

    #[test]
    fn small_readers() {
        assert_eq!(
            version_in("https://www.minecraft.net/a/bin-linux/bedrock-server-1.26.71.1.zip")
                .as_deref(),
            Some("1.26.71.1")
        );
        assert_eq!(version_in("https://www.minecraft.net/a/other.zip"), None);
        for (text, coded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v")] {
            assert_eq!(base64(text.as_bytes()), coded);
        }
        let sizes = sizes_in("A, b/db/CURRENT:16, A, b/level.dat:3074");
        assert_eq!(sizes["A, b/db/CURRENT"], 16);
        assert_eq!(sizes["A, b/level.dat"], 3074);
        assert_eq!(
            player_in("Player connected: My Name, xuid: 253"),
            Some(("My Name", "253", true))
        );
        assert_eq!(
            player_in("Player disconnected: My Name, xuid: 253, pfid: a"),
            Some(("My Name", "253", false))
        );
        assert_eq!(player_in("Player connected: a\", xuid: 1"), None);
    }

    #[test]
    fn an_update_keeps_what_is_not_the_games() {
        let dir = folder("update");
        let new = dir.join("new");
        let write = |path: std::path::PathBuf, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(dir.join("server.properties"), "mine");
        write(dir.join("behavior_packs/my_pack/a"), "mine");
        write(dir.join("behavior_packs/vanilla_old/a"), "old");
        write(
            dir.join(own::DIR).join(own::GAME_PACKS),
            r#"{"behavior_packs":["vanilla_old"]}"#,
        );
        write(new.join("bedrock_server"), "new");
        write(new.join("server.properties"), "new");
        write(new.join("behavior_packs/vanilla/a"), "new");
        put_in_place(&new, &dir).unwrap();
        let read = |path: &str| std::fs::read_to_string(dir.join(path)).unwrap();
        assert_eq!(read("bedrock_server"), "new");
        assert_eq!(read("server.properties"), "mine");
        assert_eq!(read("behavior_packs/my_pack/a"), "mine");
        assert_eq!(read("behavior_packs/vanilla/a"), "new");
        assert!(!dir.join("behavior_packs/vanilla_old").exists());
        assert_eq!(game_packs(&dir)["behavior_packs"], ["vanilla"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn lists_use_names_although_bedrock_keeps_numbers() {
        let dir = folder("players");
        remember(&dir, "My Name", "253");
        let ops = change_player(&dir, PlayerList::Ops, "my name", true).unwrap();
        assert_eq!(ops[0].name, "My Name");
        let written = std::fs::read_to_string(dir.join("permissions.json")).unwrap();
        assert!(written.contains("operator") && written.contains("\"253\""));
        change_player(&dir, PlayerList::Whitelist, "Someone", true).unwrap();
        assert!(change_player(&dir, PlayerList::Whitelist, "someone", true).is_err());
        assert!(change_player(&dir, PlayerList::BannedPlayers, "Someone", true).is_err());
        let known = known_players(&dir, &["My Name".to_string()]);
        assert_eq!(known.len(), 2);
        assert!(known[0].online && known[0].op && !known[0].whitelisted);
        assert!(known[1].whitelisted);
        assert!(change_player(&dir, PlayerList::Ops, "My Name", false)
            .unwrap()
            .is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    #[ignore = "asks the real servers"]
    fn the_real_versions() {
        let all = versions().unwrap();
        println!("{} {all:?}", all.len());
        assert!(all.len() > 10);
    }
}
