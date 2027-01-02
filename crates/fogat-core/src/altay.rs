//! Altay: a server for Bedrock Edition written in PHP by its own project (LGPL),
//! a fork of PocketMine-MP with its plugins. It runs by itself on every PC, with
//! the PHP that the same project builds for it. Its worlds are in Bedrock's own
//! format, its settings are almost those of Java and its lists are plain text.

use crate::bedrock_builds::offers;
use crate::content::Staging;
use crate::downloads::{download_file, http_client_with_timeout, unzip_to};
use crate::mcjars::ProgressCallback;
use crate::players::{PlayerEntry, PlayerList};
use crate::{bds, horizon, own, properties, CoreError};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const KIND: &str = "Altay";
pub const PROGRAM: &str = "Altay.phar";
pub const DEFAULT_WORLD: &str = "world";
const FROM: &str = "https://github.com/altayofficial/Altay/releases/download/";
const PHP_RELEASES: &str =
    "https://api.github.com/repos/altayofficial/PHP-Binaries/releases/tags/pm5-php-";
const PHP_FROM: &str = "https://github.com/altayofficial/PHP-Binaries/releases/download/";
/// Inside the folder of its PHP.
const PHP: &str = if cfg!(windows) {
    "bin/php/php.exe"
} else {
    "bin/php7/bin/php"
};
const PHP_SETTINGS: &str = if cfg!(windows) {
    "bin/php/php.ini"
} else {
    "bin/php7/bin/php.ini"
};
/// Of which version the PHP that a server has is.
const PHP_VERSION: &str = "version.txt";

pub fn is_here(server_dir: &Path) -> bool {
    server_dir.join(PROGRAM).is_file()
}

fn platform() -> Option<&'static str> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "Windows-x64-PM5.zip",
        ("macos", "x86_64") => "MacOS-x86_64-PM5.tar.gz",
        ("macos", "aarch64") => "MacOS-arm64-PM5.tar.gz",
        ("linux", "x86_64") => "Linux-x86_64-PM5.tar.gz",
        _ => return None,
    })
}

/// Why this PC cannot run it, if it cannot.
pub fn problem() -> Option<&'static str> {
    platform()
        .is_none()
        .then_some("This server does not work on this device yet.")
}

fn prepared<T>(result: std::io::Result<T>) -> Result<T, CoreError> {
    result.map_err(|err| CoreError::message(format!("Could not prepare the server: {err}")))
}

pub fn versions() -> Result<Vec<String>, CoreError> {
    if let Some(problem) = problem() {
        return Err(CoreError::message(problem.to_string()));
    }
    let all = offers("altay", &[FROM])?;
    Ok(all.into_iter().map(|offer| offer.id).collect())
}

#[derive(Deserialize)]
struct Release {
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
    /// `sha256:…`, computed by GitHub.
    digest: Option<String>,
}

fn php_folder(server_dir: &Path) -> PathBuf {
    server_dir.join(own::PHP)
}

/// The PHP of this server, downloaded if it is not there.
fn ensure_php(
    server_dir: &Path,
    version: &str,
    staging: &Path,
    progress: ProgressCallback<'_>,
) -> Result<(), CoreError> {
    let folder = php_folder(server_dir);
    let has = std::fs::read_to_string(folder.join(PHP_VERSION)).unwrap_or_default();
    if has.trim() == version && folder.join(PHP).is_file() {
        return Ok(());
    }
    let no_answer = |err: String| {
        CoreError::message(format!(
            "Could not find {}: {err}",
            format_args!("PHP {version}")
        ))
    };
    let plain = version.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let (Some(platform), true) = (platform(), plain) else {
        return Err(no_answer("-".to_string()));
    };
    let release: Release = http_client_with_timeout(30)?
        .get(format!("{PHP_RELEASES}{version}-latest"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(|err| no_answer(err.to_string()))?;
    let wanted = format!("PHP-{version}-{platform}");
    let (asset, hash) = release
        .assets
        .iter()
        .find(|asset| asset.name == wanted && asset.browser_download_url.starts_with(PHP_FROM))
        // Without its hash it is not downloaded.
        .and_then(|asset| Some((asset, asset.digest.as_deref()?.strip_prefix("sha256:")?)))
        .ok_or_else(|| no_answer("-".to_string()))?;
    progress(format!("Downloading {}…", format_args!("PHP {version}")));
    let archive = staging.join(&wanted);
    download_file(
        &asset.browser_download_url,
        &archive,
        asset.size,
        Some(hash),
        None,
        None,
        progress,
    )?;
    let unpacked = staging.join("php");
    if wanted.ends_with(".zip") {
        unzip_to(&archive, &unpacked)?;
    } else {
        horizon::untar(&archive, &unpacked)?;
    }
    if !unpacked.join(PHP).is_file() {
        return Err(no_answer("-".to_string()));
    }
    prepared(std::fs::write(unpacked.join(PHP_VERSION), version))?;
    if folder.exists() {
        prepared(std::fs::remove_dir_all(&folder))?;
    }
    prepared(own::dir(server_dir))?;
    prepared(std::fs::rename(&unpacked, &folder))
}

/// Downloads it, or puts another version in its place.
pub fn install(
    server_dir: &Path,
    version: &str,
    progress: ProgressCallback<'_>,
) -> Result<String, CoreError> {
    progress(format!("Looking for {KIND}…"));
    let offer = offers("altay", &[FROM])?
        .into_iter()
        .find(|offer| offer.id == version)
        .ok_or_else(|| CoreError::message(format!("{KIND} has no version {version}.")))?;
    let (Some(piece), Some(php)) = (offer.pieces.first(), offer.runtime.as_deref()) else {
        return Err(CoreError::message(format!(
            "{KIND} has no version {version}."
        )));
    };
    let staging = Staging::new(server_dir)?;
    ensure_php(server_dir, php, &staging.path, progress)?;
    progress(format!("Downloading {}…", format_args!("{KIND} {version}")));
    let new = staging.path.join(PROGRAM);
    let hash = Some(piece.sha256.as_str());
    download_file(&piece.url, &new, piece.size, hash, None, None, progress)?;
    if properties::eula_accepted(server_dir).is_none() {
        properties::write_eula(server_dir, false)?;
    }
    prepared(std::fs::rename(&new, server_dir.join(PROGRAM)))?;
    Ok(PROGRAM.to_string())
}

/// The program that runs the server and what it is told. Its PHP was built in
/// another folder, so each time it is told where its own parts are.
pub fn launch(server_dir: &Path) -> Result<(PathBuf, Vec<String>), CoreError> {
    let missing =
        || CoreError::message("The server's program is missing; install it again.".to_string());
    let folder = php_folder(server_dir);
    let php = folder.join(PHP);
    if !php.is_file() || !is_here(server_dir) {
        return Err(missing());
    }
    let parts = if cfg!(windows) {
        folder.join("bin/php/ext")
    } else {
        prepared(std::fs::read_dir(
            folder.join("bin/php7/lib/php/extensions"),
        ))?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.is_dir())
        .ok_or_else(missing)?
    };
    let file = folder.join(PHP_SETTINGS);
    let text = prepared(std::fs::read_to_string(&file))?;
    let others = text
        .lines()
        // Without one there, the server looks for the time zone of the PC.
        .filter(|line| {
            let line = line.trim_start();
            !line.starts_with("extension_dir") && !line.starts_with("date.timezone")
        });
    let first = format!("extension_dir=\"{}\"", parts.display());
    let zone = time_zone().map(|zone| format!("date.timezone={zone}"));
    let text: Vec<&str> = std::iter::once(first.as_str())
        .chain(zone.as_deref())
        .chain(others)
        .collect();
    prepared(std::fs::write(&file, text.join("\n") + "\n"))?;
    let arguments = [
        PROGRAM,
        "--no-wizard",
        "--enable-ansi",
        "--console.title-tick=0",
    ];
    Ok((php, arguments.map(str::to_string).to_vec()))
}

/// The name of the time zone of this PC, such as `America/Santo_Domingo`. By
/// itself the server only knows its difference with UTC, and with that it may
/// choose one that changes the hour in another date.
fn time_zone() -> Option<String> {
    let file = std::fs::read_link("/etc/localtime").ok()?;
    let file = file.to_string_lossy();
    let (_, name) = file.split_once("zoneinfo/")?;
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"/_+-".contains(&b);
    (!name.is_empty() && name.bytes().all(plain)).then(|| name.to_string())
}

// ---- Its settings ----

/// The ones that are yes or no, which it writes in several ways.
const SWITCHES: &[&str] = &[
    "enable-ipv6",
    "white-list",
    "force-gamemode",
    "hardcore",
    "pvp",
    "enable-query",
    "auto-save",
    XBOX,
];
const XBOX: &str = "xbox-auth";
const DIFFICULTIES: [&str; 4] = ["peaceful", "easy", "normal", "hard"];

/// Its settings, with the names and values of the other servers.
pub(crate) fn as_usual(mut map: BTreeMap<String, String>) -> BTreeMap<String, String> {
    for name in SWITCHES {
        if let Some(value) = map.get_mut(*name) {
            let on = ["on", "true", "1", "yes"].contains(&value.to_lowercase().as_str());
            *value = on.to_string();
        }
    }
    if let Some(value) = map.remove(XBOX) {
        map.insert("online-mode".to_string(), value);
    }
    if let Some(mode) = map.get_mut("gamemode") {
        *mode = mode.to_lowercase();
    }
    if let Some(level) = map.get_mut("difficulty") {
        let name = level
            .parse::<usize>()
            .ok()
            .and_then(|n| DIFFICULTIES.get(n));
        if let Some(name) = name {
            *level = (*name).to_string();
        }
    }
    map
}

/// The other way round.
pub(crate) fn as_its_own(mut map: BTreeMap<String, String>) -> BTreeMap<String, String> {
    if let Some(value) = map.remove("online-mode") {
        map.insert(XBOX.to_string(), value);
    }
    if let Some(level) = map.get_mut("difficulty") {
        if let Some(number) = DIFFICULTIES.iter().position(|name| name == level) {
            *level = number.to_string();
        }
    }
    map
}

pub fn first_settings(server_dir: &Path, name: &str, port: u16) -> Result<(), CoreError> {
    let mut map = properties::read_properties(server_dir)?;
    map.insert("motd".to_string(), name.to_string());
    map.insert("server-port".to_string(), port.to_string());
    // Its other port would be the one of the next server.
    map.insert("enable-ipv6".to_string(), "false".to_string());
    map.insert("level-name".to_string(), DEFAULT_WORLD.to_string());
    properties::write_properties(server_dir, &map)
}

// ---- Players ----

fn file_of(list: PlayerList) -> Option<&'static str> {
    match list {
        PlayerList::Whitelist => Some("white-list.txt"),
        PlayerList::Ops => Some("ops.txt"),
        PlayerList::BannedPlayers => Some("banned-players.txt"),
        PlayerList::BannedIps => None,
    }
}

fn lines_of(server_dir: &Path, file: &str) -> Result<Vec<String>, CoreError> {
    match std::fs::read_to_string(server_dir.join(file)) {
        Ok(text) => Ok(text.lines().map(str::to_string).collect()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(err) => Err(CoreError::message(format!("Failed to read {file}: {err}"))),
    }
}

/// The name in a line: a ban has more behind, `name|when|by|until|reason`.
fn name_in(line: &str) -> Option<&str> {
    let name = line.split('|').next()?.trim();
    (!name.is_empty() && !name.starts_with('#')).then_some(name)
}

pub(crate) fn list_players(
    server_dir: &Path,
    list: PlayerList,
) -> Result<Vec<PlayerEntry>, CoreError> {
    let Some(file) = file_of(list) else {
        return Ok(Vec::new());
    };
    Ok(lines_of(server_dir, file)?
        .iter()
        .filter_map(|line| {
            Some(PlayerEntry {
                name: name_in(line)?.to_string(),
                uuid: None,
                level: None,
                reason: line
                    .split('|')
                    .nth(4)
                    .map(str::trim)
                    .filter(|reason| !reason.is_empty())
                    .map(str::to_string),
            })
        })
        .collect())
}

/// With the server off. It keeps every name in lower case.
pub(crate) fn change_player(
    server_dir: &Path,
    list: PlayerList,
    name: &str,
    reason: Option<&str>,
    adding: bool,
) -> Result<Vec<PlayerEntry>, CoreError> {
    let Some(file) = file_of(list) else {
        return Err(CoreError::message(format!(
            "{KIND} does not have that list."
        )));
    };
    let name = valid(name)?.to_lowercase();
    let mut lines = lines_of(server_dir, file)?;
    lines.retain(|line| name_in(line).map(str::to_lowercase).as_deref() != Some(&name));
    if adding {
        lines.push(if list == PlayerList::BannedPlayers {
            let now = crate::backups::epoch_now();
            let reason: String = reason
                .unwrap_or_default()
                .chars()
                .map(|c| if c == '|' || c.is_control() { ' ' } else { c })
                .collect();
            let date = crate::players::format_date_utc(now);
            format!("{name}|{date}|Fogat|Forever|{}", reason.trim())
        } else {
            name
        });
    }
    let text = lines.join("\n") + "\n";
    properties::write_with_backup(server_dir, file, &text)?;
    list_players(server_dir, list)
}

/// What separates the parts of a ban cannot be in a name.
fn valid(name: &str) -> Result<&str, CoreError> {
    let name = bds::check_name(name)?;
    if name.contains(['|', '#']) {
        return Err(CoreError::message(format!(
            "\"{name}\" is not a valid Xbox name."
        )));
    }
    Ok(name)
}

/// The same with the server on, as it is told in its console.
pub fn live_command(
    list: PlayerList,
    adding: bool,
    name: &str,
    reason: Option<&str>,
) -> Result<String, CoreError> {
    let name = valid(name)?;
    let verb = match (list, adding) {
        (PlayerList::Whitelist, true) => "whitelist add",
        (PlayerList::Whitelist, false) => "whitelist remove",
        (PlayerList::Ops, true) => "op",
        (PlayerList::Ops, false) => "deop",
        (PlayerList::BannedPlayers, true) => "ban",
        (PlayerList::BannedPlayers, false) => "pardon",
        (PlayerList::BannedIps, _) => {
            return Err(CoreError::message(format!(
                "{KIND} does not have that list."
            )))
        }
    };
    let reason: String = reason
        .filter(|_| verb == "ban")
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(200)
        .collect();
    Ok(format!("{verb} \"{name}\" {}", reason.trim())
        .trim_end()
        .to_string())
}

/// Who joins or leaves, when their name has spaces: those without are said like
/// in Java. `Un Nombre[/192.168.1.5:50000] logged in with entity id 1 at (…)`.
pub(crate) fn player_in(message: &str) -> Option<(&str, bool)> {
    let (name, rest) = message.split_once("[/")?;
    let (_, what) = rest.split_once("] ")?;
    let joined = what.starts_with("logged in with entity id ");
    let moves = joined || what.starts_with("logged out due to ");
    (moves && name.contains(' ') && !name.contains(['<', '[', ':']) && valid(name).is_ok())
        .then_some((name, joined))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_settings_have_the_usual_names() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        std::fs::write(dir.join(PROGRAM), "").unwrap();
        first_settings(dir, "Mine", 19140).unwrap();
        assert!(bds::is_bedrock(dir));
        let text = "#Properties\nserver-port=19140\nwhite-list=on\nxbox-auth=1\npvp=off\ngamemode=SURVIVAL\ndifficulty=2\n";
        std::fs::write(dir.join("server.properties"), text).unwrap();
        let mut map = properties::read_properties(dir).unwrap();
        assert_eq!(map["online-mode"], "true");
        assert_eq!(map["pvp"], "false");
        assert_eq!(map["gamemode"], "survival");
        assert_eq!(map["difficulty"], "normal");
        assert!(properties::whitelist_enabled(dir));
        map.insert("difficulty".into(), "hard".into());
        properties::write_properties(dir, &map).unwrap();
        properties::set_whitelist(dir, false).unwrap();
        let text = std::fs::read_to_string(dir.join("server.properties")).unwrap();
        assert!(text.contains("xbox-auth=true") && text.contains("difficulty=3"));
        assert!(text.contains("white-list=false") && !text.contains("online-mode"));
        assert_eq!(properties::level_name(dir), "world");
    }

    #[test]
    fn its_lists_are_plain_text() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        std::fs::write(dir.join(PROGRAM), "").unwrap();
        use crate::players::{add, read_list, remove};
        add(dir, PlayerList::Ops, "Un Nombre", None).unwrap();
        add(dir, PlayerList::Ops, "Ana", None).unwrap();
        let left = remove(dir, PlayerList::Ops, "ANA").unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].name, "un nombre");
        let bans = PlayerList::BannedPlayers;
        std::fs::write(
            dir.join("banned-players.txt"),
            "# victim name | ban date\n\n",
        )
        .unwrap();
        add(dir, bans, "Luis", Some("a|b")).unwrap();
        let all = read_list(dir, bans).unwrap();
        assert_eq!((all.len(), all[0].reason.as_deref()), (1, Some("a b")));
        assert!(add(dir, bans, "a|b", None).is_err());
        assert!(add(dir, PlayerList::BannedIps, "1.2.3.4", None).is_err());
        let said = live_command(bans, true, "Un Nombre", Some("x\nstop")).unwrap();
        assert_eq!(said, "ban \"Un Nombre\" x stop");
        assert!(live_command(bans, true, "a\" b", None).is_err());
    }

    #[test]
    fn names_with_spaces_are_seen_to_join() {
        let of = |text: &'static str| player_in(text);
        assert_eq!(
            of("Un Nombre[/1.2.3.4:50000] logged in with entity id 1 at (world, 0, 64, 0)"),
            Some(("Un Nombre", true))
        );
        assert_eq!(
            of("Un Nombre[/1.2.3.4:50000] logged out due to client disconnect"),
            Some(("Un Nombre", false))
        );
        assert_eq!(
            of("Ana[/1.2.3.4:1] logged in with entity id 1 at (x)"),
            None
        );
        assert_eq!(of("<a b> c[/1.2.3.4:1] logged in with entity id 1"), None);
    }
}
