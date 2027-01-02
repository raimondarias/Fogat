//! Chorus: a Bedrock Edition server written in Rust by its own project
//! (Apache 2.0). It needs neither Java nor Mojang's server, keeps its worlds in
//! Bedrock's own format and is still unfinished. Its project publishes only the
//! code, so Fogat builds it: see `.github/workflows/ci.yml`.

use crate::content::Staging;
use crate::downloads::{download_file, http_client_with_timeout};
use crate::mcjars::ProgressCallback;
use crate::players::{PlayerEntry, PlayerList};
use crate::{bds, properties, CoreError};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;
use toml_edit::{DocumentMut, Item, Table};

pub const KIND: &str = "Chorus";
const PROGRAM: &str = if cfg!(windows) {
    "chorus.exe"
} else {
    "chorus"
};
pub(crate) const SETTINGS: &str = "chorus.toml";
pub const DEFAULT_WORLD: &str = "world";
/// Where Fogat leaves what it builds: each build has its own folder.
const FILES: &str = "https://catalog.xero.lol/files/";
/// Who may use the commands that change the game, or more.
const ABOVE_MEMBER: [&str; 5] = ["operator", "admin", "host", "owner", "op"];

/// The program of a server that has it.
pub fn program(server_dir: &Path) -> Option<&'static str> {
    server_dir.join(PROGRAM).is_file().then_some(PROGRAM)
}

pub fn is_here(server_dir: &Path) -> bool {
    program(server_dir).is_some() || server_dir.join(SETTINGS).is_file()
}

/// How its files for this PC are called.
fn platform() -> Option<&'static str> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "windows-x86_64.exe",
        ("macos", "x86_64") => "macos-x86_64",
        ("macos", "aarch64") => "macos-aarch64",
        ("linux", "x86_64") => "linux-x86_64",
        _ => return None,
    })
}

/// Why this PC cannot run it, if it cannot.
pub fn problem() -> Option<&'static str> {
    platform()
        .is_none()
        .then_some("This server does not work on this device yet.")
}

// ---- Its builds ----

#[derive(Deserialize)]
struct List {
    builds: Vec<Build>,
}

/// One state of its code, for one version of Minecraft.
#[derive(Deserialize, Clone)]
struct Build {
    minecraft: String,
    /// The start of the commit it is made from.
    commit: String,
    files: BTreeMap<String, File>,
}

#[derive(Deserialize, Clone)]
struct File {
    size: u64,
    sha256: String,
}

fn no_answer(err: impl std::fmt::Display) -> CoreError {
    CoreError::message(format!("Could not find {KIND}: {err}"))
}

/// Only what is safe to become part of an address, and with its hash.
fn usable(builds: Vec<Build>, platform: &str) -> Vec<Build> {
    let hex = |text: &str| text.bytes().all(|b| b.is_ascii_hexdigit());
    let mut good: Vec<Build> = Vec::new();
    for build in builds {
        let version = &build.minecraft;
        let fine = (1..=20).contains(&version.len())
            && version.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            && (7..=40).contains(&build.commit.len())
            && hex(&build.commit)
            && build
                .files
                .get(platform)
                .is_some_and(|file| file.sha256.len() == 64 && hex(&file.sha256));
        // The newest of each version comes first.
        if fine && !good.iter().any(|one| one.minecraft == *version) {
            good.push(build);
        }
    }
    good
}

fn builds() -> Result<(Vec<Build>, &'static str), CoreError> {
    let platform =
        platform().ok_or_else(|| CoreError::message(problem().unwrap_or_default().to_string()))?;
    let list: List = http_client_with_timeout(30)?
        .get(format!("{FILES}chorus.json"))
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(no_answer)?;
    let builds = usable(list.builds, platform);
    if builds.is_empty() {
        return Err(no_answer("-"));
    }
    Ok((builds, platform))
}

pub fn versions() -> Result<Vec<String>, CoreError> {
    let (builds, _) = builds()?;
    Ok(builds.into_iter().map(|build| build.minecraft).collect())
}

/// Downloads the program, or puts a newer build in its place.
pub fn install(
    server_dir: &Path,
    minecraft: &str,
    progress: ProgressCallback<'_>,
) -> Result<String, CoreError> {
    progress(format!("Looking for {KIND}…"));
    let (builds, platform) = builds()?;
    let build = builds
        .into_iter()
        .find(|build| build.minecraft == minecraft)
        .ok_or_else(|| CoreError::message(format!("{KIND} has no version {minecraft}.")))?;
    let file = build.files.get(platform).ok_or_else(|| no_answer("-"))?;
    let staging = Staging::new(server_dir)?;
    let new = staging.path.join(PROGRAM);
    progress(format!("Downloading {KIND}…"));
    download_file(
        &format!("{FILES}chorus-{}/chorus-{platform}", build.commit),
        &new,
        file.size,
        Some(&file.sha256.to_ascii_lowercase()),
        None,
        None,
        progress,
    )?;
    let not_ready =
        |err: std::io::Error| CoreError::message(format!("Could not prepare the server: {err}"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755))
            .map_err(not_ready)?;
    }
    if properties::eula_accepted(server_dir).is_none() {
        properties::write_eula(server_dir, false)?;
    }
    std::fs::rename(&new, server_dir.join(PROGRAM)).map_err(not_ready)?;
    Ok(PROGRAM.to_string())
}

// ---- Its settings, under the names that the rest of Fogat knows ----

enum Shape {
    Text,
    Number(std::ops::RangeInclusive<i64>),
    Switch,
    /// A number if it looks like one, and text if not.
    Seed,
    /// `auto`, which is 0 for Fogat as for Mojang's server.
    Threads,
}

/// Name for Fogat, section, name there, what it is and its usual value.
const KNOWN: &[(&str, &str, &str, Shape, &str)] = &[
    ("server-name", "server", "name", Shape::Text, "Chorus"),
    (
        "motd",
        "server",
        "description",
        Shape::Text,
        "bedrock-crustaceans.org",
    ),
    (
        "max-players",
        "server",
        "max_players",
        Shape::Number(1..=100_000),
        "20",
    ),
    (
        "online-mode",
        "server",
        "authentication",
        Shape::Switch,
        "true",
    ),
    ("max-threads", "server", "threads", Shape::Threads, "0"),
    (
        "server-port",
        "network",
        "port",
        Shape::Number(1024..=65_535),
        "19132",
    ),
    ("level-name", "level", "name", Shape::Text, DEFAULT_WORLD),
    ("level-seed", "level", "seed", Shape::Seed, "0"),
    (
        "view-distance",
        "level",
        "view_distance",
        Shape::Number(5..=512),
        "32",
    ),
    (
        "tick-distance",
        "level",
        "tick_distance",
        Shape::Number(1..=12),
        "4",
    ),
];

fn unreadable(err: impl std::fmt::Display) -> CoreError {
    CoreError::message(format!("Failed to read {SETTINGS}: {err}"))
}

fn settings(server_dir: &Path) -> Result<DocumentMut, CoreError> {
    match std::fs::read_to_string(server_dir.join(SETTINGS)) {
        Ok(text) => text.parse().map_err(unreadable),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(DocumentMut::new()),
        Err(err) => Err(unreadable(err)),
    }
}

fn shown(item: &Item) -> Option<String> {
    item.as_str()
        .map(|text| if text == "auto" { "0" } else { text }.to_string())
        .or_else(|| item.as_integer().map(|number| number.to_string()))
        .or_else(|| item.as_bool().map(|on| on.to_string()))
}

/// What can be changed from Fogat, with the usual value of what is not there.
pub(crate) fn read_settings(server_dir: &Path) -> Result<BTreeMap<String, String>, CoreError> {
    let settings = settings(server_dir)?;
    Ok(KNOWN
        .iter()
        .map(|(name, section, key, _, usual)| {
            let value = settings
                .get(section)
                .and_then(|section| section.get(key))
                .and_then(shown);
            (name.to_string(), value.unwrap_or_else(|| usual.to_string()))
        })
        .collect())
}

/// The section of that name, made if it was not there.
fn section<'a>(settings: &'a mut DocumentMut, name: &str) -> Result<&'a mut Table, CoreError> {
    settings
        .entry(name)
        .or_insert_with(|| Item::Table(Table::new()))
        .as_table_mut()
        .ok_or_else(|| unreadable(name))
}

/// Only touches what is different: the rest of the file stays as it is.
pub(crate) fn write_settings(
    server_dir: &Path,
    wanted: &BTreeMap<String, String>,
) -> Result<(), CoreError> {
    let before = read_settings(server_dir)?;
    let mut settings = settings(server_dir)?;
    for (name, part, key, shape, _) in KNOWN {
        let Some(value) = wanted.get(*name).map(|value| value.trim()) else {
            continue;
        };
        if before.get(*name).is_some_and(|before| before == value) {
            continue;
        }
        let wrong = || CoreError::message(format!("That value is not valid for {name}."));
        let number = || value.parse::<i64>().ok();
        let value = match shape {
            Shape::Text if value.is_empty() && *name == "level-name" => return Err(wrong()),
            Shape::Text => toml_edit::value(value),
            Shape::Number(limits) => {
                toml_edit::value(number().filter(|n| limits.contains(n)).ok_or_else(wrong)?)
            }
            Shape::Switch => toml_edit::value(value.parse::<bool>().map_err(|_| wrong())?),
            Shape::Seed => number().map_or_else(|| toml_edit::value(value), toml_edit::value),
            Shape::Threads => match number().filter(|n| (0..=1024).contains(n)) {
                Some(0) => toml_edit::value("auto"),
                Some(count) => toml_edit::value(count),
                None => return Err(wrong()),
            },
        };
        section(&mut settings, part)?.insert(key, value);
    }
    properties::write_with_backup(server_dir, SETTINGS, &settings.to_string())
}

/// Settings of a new server. Without a seed of its own, every world is the same.
pub fn first_settings(server_dir: &Path, name: &str, port: u16) -> Result<(), CoreError> {
    let mut seed = [0u8; 4];
    getrandom::fill(&mut seed)
        .map_err(|err| CoreError::message(format!("Could not prepare the server: {err}")))?;
    let map = BTreeMap::from([
        ("server-name".to_string(), name.replace(';', ",")),
        ("motd".to_string(), "Fogat".to_string()),
        ("server-port".to_string(), port.to_string()),
        (
            "level-seed".to_string(),
            i32::from_le_bytes(seed).to_string(),
        ),
    ]);
    write_settings(server_dir, &map)
}

// ---- Players: for now it only knows who its operators are ----

fn no_list() -> CoreError {
    CoreError::message(format!("{KIND} does not have that list."))
}

fn level_of(entry: &Item) -> Option<&str> {
    entry.as_str().or_else(|| entry.get("level")?.as_str())
}

pub(crate) fn list_players(
    server_dir: &Path,
    list: PlayerList,
) -> Result<Vec<PlayerEntry>, CoreError> {
    if list != PlayerList::Ops {
        return Ok(Vec::new());
    }
    let settings = settings(server_dir)?;
    let players = settings
        .get("permissions")
        .and_then(|permissions| permissions.get("players"))
        .and_then(Item::as_table_like);
    Ok(players
        .into_iter()
        .flat_map(|players| players.iter())
        .filter(|(_, entry)| level_of(entry).is_some_and(|level| ABOVE_MEMBER.contains(&level)))
        .map(|(name, _)| PlayerEntry {
            name: name.to_string(),
            uuid: None,
            level: None,
            reason: None,
        })
        .collect())
}

/// It reads them when it starts.
pub(crate) fn change_player(
    server_dir: &Path,
    list: PlayerList,
    name: &str,
    adding: bool,
) -> Result<Vec<PlayerEntry>, CoreError> {
    if list != PlayerList::Ops {
        return Err(no_list());
    }
    let name = bds::check_name(name)?;
    let mut settings = settings(server_dir)?;
    let players = section(&mut settings, "permissions")?
        .entry("players")
        .or_insert_with(|| Item::Table(Table::new()))
        .as_table_like_mut()
        .ok_or_else(|| unreadable("players"))?;
    let same: Vec<String> = players
        .iter()
        .filter(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(key, _)| key.to_string())
        .collect();
    for key in &same {
        // One with groups or rules of its own only changes its level.
        let detailed = players.get_mut(key).and_then(Item::as_table_like_mut);
        match detailed {
            Some(entry) if adding => {
                entry.insert("level", toml_edit::value("operator"));
            }
            Some(entry) => {
                entry.remove("level");
            }
            None => {
                players.remove(key);
            }
        }
    }
    if adding && !same.iter().any(|key| players.contains_key(key)) {
        players.insert(name, toml_edit::value("operator"));
    }
    properties::write_with_backup(server_dir, SETTINGS, &settings.to_string())?;
    list_players(server_dir, list)
}

pub(crate) fn no_allowlist() -> CoreError {
    no_list()
}

// ---- Its console ----

/// What a line says after `18:22:07 INFO `, if it is one of its lines.
pub(crate) fn message_of(line: &str) -> Option<&str> {
    let (time, rest) = line.split_once(' ')?;
    let digits = time.as_bytes();
    let is_time = digits.len() == 8
        && digits.iter().enumerate().all(|(at, b)| match at {
            2 | 5 => *b == b':',
            _ => b.is_ascii_digit(),
        });
    let (level, message) = rest.trim_start().split_once(' ')?;
    (is_time && matches!(level, "INFO" | "WARN" | "ERROR")).then_some(message.trim_start())
}

/// Who joins or leaves. What is said in the chat begins with `<name>` or `[name]`.
pub(crate) fn player_in(line: &str) -> Option<(&str, bool)> {
    let message = message_of(line)?;
    let (name, joined) = message
        .strip_suffix(" joined the game")
        .map(|name| (name, true))
        .or_else(|| Some((message.strip_suffix(" left the game")?, false)))?;
    let plain = !name.contains(['<', '>', '[', ']', ':']);
    (plain && bds::check_name(name).is_ok_and(|valid| valid == name)).then_some((name, joined))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_settings_are_read_and_changed_in_their_place() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        first_settings(dir, "My; server", 19140).unwrap();
        assert!(bds::is_bedrock(dir));
        assert_eq!(properties::server_port(dir), 19140);
        assert_eq!(properties::level_name(dir), "world");
        let mut map = properties::read_properties(dir).unwrap();
        assert_eq!(map["server-name"], "My, server");
        assert_ne!(map["level-seed"], "0");

        let text = std::fs::read_to_string(dir.join(SETTINGS)).unwrap();
        let text = format!("# mine\n{text}\n[query]\nenabled = true\n");
        std::fs::write(dir.join(SETTINGS), text).unwrap();
        map.insert("max-players".into(), "7".into());
        map.insert("max-threads".into(), "0".into());
        map.insert("level-seed".into(), "a word".into());
        map.insert("unknown".into(), "x".into());
        properties::write_properties(dir, &map).unwrap();
        let text = std::fs::read_to_string(dir.join(SETTINGS)).unwrap();
        assert!(text.starts_with("# mine") && text.contains("[query]"));
        assert!(text.contains("max_players = 7") && text.contains("seed = \"a word\""));
        assert!(!text.contains("unknown") && !text.contains("threads"));
        assert_eq!(
            properties::read_properties(dir).unwrap()["max-players"],
            "7"
        );

        map.insert("server-port".into(), "80".into());
        assert!(properties::write_properties(dir, &map).is_err());
        assert!(!dir.join("server.properties").exists());
    }

    #[test]
    fn operators_are_in_its_settings() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let text = "[permissions.players]\nAna = \"admin\"\nLuis = \"member\"\n\n[permissions.players.Eva]\nlevel = \"operator\"\nnodes = [\"a.b\"]\n";
        std::fs::write(dir.join(SETTINGS), text).unwrap();
        let names = |all: Vec<PlayerEntry>| -> Vec<String> {
            all.into_iter().map(|one| one.name).collect()
        };
        let ops = PlayerList::Ops;
        assert_eq!(names(list_players(dir, ops).unwrap()), ["Ana", "Eva"]);
        let all = crate::players::add(dir, ops, "Un Nombre", None).unwrap();
        assert!(names(all).contains(&"Un Nombre".to_string()));
        change_player(dir, ops, "eva", false).unwrap();
        change_player(dir, ops, "ana", false).unwrap();
        let left = names(change_player(dir, ops, "luis", true).unwrap());
        assert_eq!(left, ["Un Nombre", "luis"]);
        let text = std::fs::read_to_string(dir.join(SETTINGS)).unwrap();
        assert!(text.contains("a.b") && !text.contains("Ana"), "{text}");
        assert!(change_player(dir, ops, "a\"b", true).is_err());
        assert!(change_player(dir, PlayerList::Whitelist, "Ana", true).is_err());
        assert!(list_players(dir, PlayerList::Whitelist).unwrap().is_empty());
    }

    #[test]
    fn its_console_says_who_comes_and_goes() {
        let of = |text: &'static str| player_in(text);
        assert_eq!(
            of("18:22:07 INFO Un Nombre joined the game"),
            Some(("Un Nombre", true))
        );
        assert_eq!(of("18:22:07 INFO Ana left the game"), Some(("Ana", false)));
        for other in [
            "18:22:07 INFO <Ana> Luis joined the game",
            "18:22:07 INFO [Ana] Luis joined the game",
            "Ana joined the game",
            "18:22:07 INFO started on 0.0.0.0:19132",
        ] {
            assert_eq!(of(other), None, "{other}");
        }
    }

    #[test]
    fn only_builds_with_everything_right_are_used() {
        let build = |minecraft: &str, commit: &str, hash: &str| Build {
            minecraft: minecraft.into(),
            commit: commit.into(),
            files: BTreeMap::from([(
                "macos-x86_64".into(),
                File {
                    size: 1,
                    sha256: hash.into(),
                },
            )]),
        };
        let good = "a".repeat(64);
        let all = vec![
            build("26.70", "../../x", &good),
            build("26/70", "74dd3d9", &good),
            build("26.70", "74dd3d9", "short"),
            build("26.70", "74dd3d9", &good),
            build("26.70", "1111111", &good),
            build("26.60", "2222222", &good),
        ];
        let used: Vec<String> = usable(all.clone(), "macos-x86_64")
            .into_iter()
            .map(|one| one.commit)
            .collect();
        assert_eq!(used, ["74dd3d9", "2222222"]);
        assert!(usable(all, "linux-x86_64").is_empty());
    }
}
