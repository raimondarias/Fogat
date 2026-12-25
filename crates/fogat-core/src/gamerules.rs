//! The rules of the world in use. Up to 1.21.10 they are texts in
//! `Data.GameRules` of `level.dat`; later on they have a kind and moved, first
//! inside that file and then to one of their own. Paper keeps a set for each
//! dimension, so a change is made in all of them. Bedrock writes them loose
//! among everything else in its `level.dat`.

use crate::nbt::{Entry, Nbt, BYTE, INT, TEXT};
use crate::processes::ProcessManager;
use crate::{bds, own, properties, worlds, CoreError};
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// No real one comes near; a file made to fill the memory would.
const MAX_BYTES: u64 = 64 * 1024 * 1024;
const RULES_FILE: &str = "data/minecraft/game_rules.dat";
/// Version of the format and length, before Bedrock's data.
const BEDROCK_HEADER: usize = 8;
const ANSWER_TIME: Duration = Duration::from_secs(60);
const BEDROCK_RULES: &[&str] = &[
    "commandblockoutput",
    "commandblocksenabled",
    "dodaylightcycle",
    "doentitydrops",
    "dofiretick",
    "doimmediaterespawn",
    "doinsomnia",
    "dolimitedcrafting",
    "domobloot",
    "domobspawning",
    "dotiledrops",
    "doweathercycle",
    "drowningdamage",
    "falldamage",
    "firedamage",
    "freezedamage",
    "functioncommandlimit",
    "keepinventory",
    "locatorbar",
    "maxcommandchainlength",
    "mobgriefing",
    "naturalregeneration",
    "playerssleepingpercentage",
    "projectilescanbreakblocks",
    "pvp",
    "randomtickspeed",
    "recipesunlock",
    "respawnblocksexplode",
    "sendcommandfeedback",
    "showbordereffect",
    "showcoordinates",
    "showdaysplayed",
    "showdeathmessages",
    "showrecipemessages",
    "showtags",
    "spawnradius",
    "tntexplodes",
    "tntexplosiondropdecay",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRules {
    pub world: String,
    /// False until the server has started once and made its world.
    pub created: bool,
    pub rules: Vec<GameRule>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRule {
    /// As the world writes it, which changes from one version to another.
    pub id: String,
    pub value: RuleValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum RuleValue {
    Switch(bool),
    Number(i32),
}

impl std::fmt::Display for RuleValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Switch(on) => write!(f, "{on}"),
            Self::Number(number) => write!(f, "{number}"),
        }
    }
}

/// A file with rules, open.
struct Holder {
    path: PathBuf,
    /// Which one it is for, if the server keeps them apart.
    dimension: Option<String>,
    data: Vec<u8>,
    /// Of the format, which only Bedrock writes.
    version: Option<[u8; 4]>,
    rules: Vec<(Entry, RuleValue)>,
}

pub fn read(server_dir: &Path) -> Result<GameRules, CoreError> {
    let holders = open(server_dir)?;
    Ok(GameRules {
        world: properties::level_name(server_dir),
        created: level_dat(server_dir).is_file(),
        rules: holders
            .first()
            .map(|holder| {
                let mut rules: Vec<GameRule> = holder
                    .rules
                    .iter()
                    .map(|(entry, value)| GameRule {
                        id: entry.name.clone(),
                        value: *value,
                    })
                    .collect();
                rules.sort_by(|a, b| a.id.cmp(&b.id));
                rules
            })
            .unwrap_or_default(),
    })
}

/// Changes them in the files. The server must be stopped: it would write its
/// own over these.
pub fn save(
    server_dir: &Path,
    changes: &BTreeMap<String, RuleValue>,
) -> Result<GameRules, CoreError> {
    let holders = open(server_dir)?;
    check(&holders, changes)?;
    let mut ready = Vec::new();
    for holder in &holders {
        let changed = holder.with(changes)?;
        if changed != holder.data {
            ready.push((holder, pack(&changed, holder.version)?));
        }
    }
    let failed =
        |err: std::io::Error| CoreError::message(format!("Could not save the game rules: {err}"));
    let copies = server_dir.join(own::EDITS);
    std::fs::create_dir_all(&copies).map_err(failed)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    // Everything is written before the first one takes its place.
    let mut written = Vec::new();
    for (holder, bytes) in &ready {
        let name = holder
            .path
            .strip_prefix(server_dir)
            .unwrap_or(&holder.path)
            .to_string_lossy()
            .replace(['/', '\\'], "_");
        std::fs::copy(&holder.path, copies.join(format!("{name}.{now}.bak"))).map_err(failed)?;
        let part = holder.path.with_extension("dat.tmp-fogat");
        let done = std::fs::File::create(&part)
            .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()));
        written.push((part, &holder.path));
        if let Err(err) = done {
            discard(&written);
            return Err(failed(err));
        }
    }
    for (index, (part, path)) in written.iter().enumerate() {
        if let Err(err) = std::fs::rename(part, path) {
            discard(&written[index..]);
            return Err(failed(err));
        }
    }
    read(server_dir)
}

fn discard(written: &[(PathBuf, &PathBuf)]) {
    for (part, _) in written {
        let _ = std::fs::remove_file(part);
    }
}

/// With the server on: it is asked to save first, so they are the ones in use.
pub fn read_live(
    processes: &ProcessManager,
    id: i64,
    server_dir: &Path,
) -> Result<GameRules, CoreError> {
    if !processes.status(id).ready {
        return Err(CoreError::message(
            "The server is still starting. Wait until it is ready and try again.".to_string(),
        ));
    }
    let read_now = || read(server_dir);
    if bds::is_bedrock(server_dir) {
        processes.with_bedrock_saving_paused(id, ANSWER_TIME, |_| read_now())
    } else {
        processes.with_saving_paused(id, ANSWER_TIME, read_now)
    }
    .map_err(|_| {
        CoreError::message(
            "The server did not answer in time. Try again, or stop it to change the game rules."
                .to_string(),
        )
    })
}

/// Changes them with the server on, through its console, and checks that it did.
pub fn save_live(
    processes: &ProcessManager,
    id: i64,
    server_dir: &Path,
    changes: &BTreeMap<String, RuleValue>,
) -> Result<GameRules, CoreError> {
    let holders = open(server_dir)?;
    check(&holders, changes)?;
    let Some((_, others)) = holders.split_first() else {
        return read(server_dir);
    };
    for (rule, value) in changes {
        let command = format!("gamerule {rule} {value}");
        let everywhere_else = || {
            others
                .iter()
                .filter_map(|h| h.dimension.as_deref())
                .try_for_each(|dimension| {
                    processes.send_command(id, &format!("execute in {dimension} run {command}"))
                })
        };
        everywhere_else()?;
        // The console is in the main one. Without `execute`, which a very low
        // limit of commands stops: so that limit can always be raised again.
        processes.send_command(id, &command)?;
        if rule
            .to_ascii_lowercase()
            .replace('_', "")
            .contains("maxcommand")
        {
            everywhere_else()?;
        }
    }
    let now = read_live(processes, id, server_dir)?;
    let after = open(server_dir)?;
    let refused = changes.iter().find(|(rule, value)| {
        let mut rules = after.iter().flat_map(|holder| &holder.rules);
        // The limits only count in the main one.
        rules.any(|(entry, is)| entry.name == **rule && is != *value)
            && !(now
                .rules
                .iter()
                .any(|r| r.id == **rule && r.value == **value)
                && rule.contains("max_command"))
    });
    match refused {
        Some((rule, _)) => Err(CoreError::message(format!(
            "The server did not accept the value of {rule}."
        ))),
        None => Ok(now),
    }
}

/// What Minecraft takes; it ignores a file with anything else.
fn limits(rule: &str) -> std::ops::RangeInclusive<i32> {
    match rule.strip_prefix("minecraft:").unwrap_or(rule) {
        // -1 means everywhere.
        "fire_spread_radius_around_player" => -1..=i32::MAX,
        "max_snow_accumulation_height" => 0..=8,
        "max_minecart_speed" => 1..=1000,
        // Bedrock's.
        "functioncommandlimit" => 0..=10_000,
        "max_command_forks" | "max_block_modifications" => 1..=i32::MAX,
        _ => 0..=i32::MAX,
    }
}

/// Only rules the world has, with a value of the same kind. It also keeps
/// anything else out of the server's console.
fn check(holders: &[Holder], changes: &BTreeMap<String, RuleValue>) -> Result<(), CoreError> {
    for (rule, value) in changes {
        let known = holders.first().and_then(|holder| {
            let mut rules = holder.rules.iter();
            rules.find(|(entry, _)| entry.name == *rule)
        });
        let plain = rule
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_:.-/".contains(c));
        let Some((_, before)) = known.filter(|_| plain) else {
            return Err(CoreError::message(format!(
                "This world does not have the rule {rule}."
            )));
        };
        let fits = match (before, value) {
            (RuleValue::Switch(_), RuleValue::Switch(_)) => true,
            (RuleValue::Number(_), RuleValue::Number(number)) => limits(rule).contains(number),
            _ => false,
        };
        if !fits {
            return Err(CoreError::message(format!(
                "That value is not valid for {rule}."
            )));
        }
    }
    Ok(())
}

fn level_dat(server_dir: &Path) -> PathBuf {
    world_dir(server_dir).join("level.dat")
}

fn world_dir(server_dir: &Path) -> PathBuf {
    let name = properties::level_name(server_dir);
    if bds::is_bedrock(server_dir) {
        server_dir.join("worlds").join(name)
    } else {
        server_dir.join(name)
    }
}

/// The files with the rules of the world in use; the main dimension's first.
fn open(server_dir: &Path) -> Result<Vec<Holder>, CoreError> {
    let level = level_dat(server_dir);
    if !level.is_file() {
        return Ok(Vec::new());
    }
    if bds::is_bedrock(server_dir) {
        return Ok(vec![Holder::open(level, None, true)?]);
    }
    let world = world_dir(server_dir);
    let mut found = Vec::new();
    let own_file = world.join(RULES_FILE);
    if own_file.is_file() {
        found.push((own_file, None));
    }
    let mut dimensions = Vec::new();
    for space in folders(&world.join("dimensions")) {
        for dimension in folders(&space) {
            let file = dimension.join(RULES_FILE);
            if file.is_file() {
                dimensions.push((file, Some(format!("{}:{}", name(&space), name(&dimension)))));
            }
        }
    }
    dimensions.sort_by_key(|(_, id)| (id.as_deref() != Some("minecraft:overworld"), id.clone()));
    found.extend(dimensions);
    if found.is_empty() {
        // Older Paper has a folder, with its own level.dat, for each one.
        let base = properties::level_name(server_dir);
        for folder in worlds::world_folders(server_dir, &base)? {
            let file = folder.join("level.dat");
            let folder = name(&folder);
            let id = match folder.strip_prefix(&base) {
                Some("_nether") => "minecraft:the_nether",
                Some("_the_end") => "minecraft:the_end",
                _ => "minecraft:overworld",
            };
            if file.is_file() {
                found.push((file, Some(id.to_string())));
            }
        }
        found.sort_by_key(|(path, _)| *path != level);
    }
    if found.len() == 1 {
        found[0].1 = None;
    }
    found
        .into_iter()
        .map(|(path, dimension)| Holder::open(path, dimension, false))
        .collect()
}

fn folders(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|entries| {
            let paths = entries.flatten().map(|entry| entry.path());
            paths.filter(|path| path.is_dir()).collect()
        })
        .unwrap_or_default()
}

fn name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl Holder {
    fn open(path: PathBuf, dimension: Option<String>, bedrock: bool) -> Result<Self, CoreError> {
        let raw = std::fs::read(&path)
            .map_err(|err| CoreError::message(format!("Could not read the world: {err}")))?;
        let data = unpack(&raw, bedrock).ok_or_else(damaged)?;
        let rules = rules_in(&data, bedrock).ok_or_else(damaged)?;
        Ok(Self {
            path,
            dimension,
            data,
            version: raw.first_chunk().copied().filter(|_| bedrock),
            rules,
        })
    }

    /// The same data with only those values changed.
    fn with(&self, changes: &BTreeMap<String, RuleValue>) -> Result<Vec<u8>, CoreError> {
        let mut wanted: Vec<(&Entry, RuleValue)> = self
            .rules
            .iter()
            .filter_map(|(entry, before)| {
                let value = changes.get(&entry.name)?;
                (value != before).then_some((entry, *value))
            })
            .collect();
        // From the end, so that the places of the others are still good.
        wanted.sort_by_key(|(entry, _)| std::cmp::Reverse(entry.span.start));
        let mut data = self.data.clone();
        for (entry, value) in &wanted {
            let bytes = match (entry.kind, value) {
                (BYTE, RuleValue::Switch(on)) => vec![u8::from(*on)],
                (INT, RuleValue::Number(number)) if self.version.is_some() => {
                    number.to_le_bytes().to_vec()
                }
                (INT, RuleValue::Number(number)) => number.to_be_bytes().to_vec(),
                (TEXT, value) => {
                    let text = value.to_string();
                    // A number or true/false: never longer than a few letters.
                    let mut bytes = (text.len() as u16).to_be_bytes().to_vec();
                    bytes.extend(text.as_bytes());
                    bytes
                }
                _ => return Err(damaged()),
            };
            data.splice(entry.span.clone(), bytes);
        }
        // Read back before trusting it with somebody's world.
        let after = rules_in(&data, self.version.is_some()).ok_or_else(damaged)?;
        let right = after.len() == self.rules.len()
            && after.iter().zip(&self.rules).all(|(now, before)| {
                let expected = wanted
                    .iter()
                    .find(|(entry, _)| entry.name == before.0.name)
                    .map_or(before.1, |(_, value)| *value);
                now.0.name == before.0.name && now.1 == expected
            });
        right.then_some(data).ok_or_else(damaged)
    }
}

fn damaged() -> CoreError {
    CoreError::message("The game rules of this world could not be read.".to_string())
}

fn rules_in(data: &[u8], bedrock: bool) -> Option<Vec<(Entry, RuleValue)>> {
    let nbt = Nbt::new(data, bedrock);
    if !nbt.is_whole() {
        return None;
    }
    let entries = if bedrock {
        let mut entries = nbt.entries(&[])?;
        entries.retain(|entry| BEDROCK_RULES.contains(&entry.name.as_str()));
        entries
    } else {
        [
            &["data"][..],
            &["Data", "game_rules"],
            &["Data", "GameRules"],
        ]
        .iter()
        .find_map(|path| nbt.entries(path))?
    };
    Some(
        entries
            .into_iter()
            .filter_map(|entry| {
                let value = match entry.kind {
                    BYTE => RuleValue::Switch(nbt.int_at(&entry)? != 0),
                    INT => RuleValue::Number(nbt.int_at(&entry)?),
                    TEXT => match nbt.text_at(&entry)?.as_str() {
                        "true" => RuleValue::Switch(true),
                        "false" => RuleValue::Switch(false),
                        text => RuleValue::Number(text.parse().ok()?),
                    },
                    // Of a mod, with a kind of its own.
                    _ => return None,
                };
                Some((entry, value))
            })
            .collect(),
    )
}

fn unpack(raw: &[u8], bedrock: bool) -> Option<Vec<u8>> {
    if bedrock {
        let length: [u8; 4] = raw.get(4..BEDROCK_HEADER)?.try_into().ok()?;
        let length = usize::try_from(u32::from_le_bytes(length)).ok()?;
        return raw
            .get(BEDROCK_HEADER..BEDROCK_HEADER.checked_add(length)?)
            .map(<[u8]>::to_vec);
    }
    let mut data = Vec::new();
    flate2::read::GzDecoder::new(raw)
        .take(MAX_BYTES)
        .read_to_end(&mut data)
        .ok()?;
    Some(data)
}

/// Bedrock's data goes after the version it had, and its length.
fn pack(data: &[u8], version: Option<[u8; 4]>) -> Result<Vec<u8>, CoreError> {
    if let Some(version) = version {
        let length = u32::try_from(data.len()).map_err(|_| damaged())?;
        return Ok([&version[..], &length.to_le_bytes(), data].concat());
    }
    let failed =
        |err: std::io::Error| CoreError::message(format!("Could not save the game rules: {err}"));
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(data).map_err(failed)?;
    gz.finish().map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str, little: bool) -> Vec<u8> {
        let length = value.len() as u16;
        let length = if little {
            length.to_le_bytes()
        } else {
            length.to_be_bytes()
        };
        [&length[..], value.as_bytes()].concat()
    }

    fn named(kind: u8, name: &str, value: &[u8], little: bool) -> Vec<u8> {
        [&[kind][..], &text(name, little), value].concat()
    }

    fn compound(parts: &[Vec<u8>]) -> Vec<u8> {
        [parts.concat(), vec![0]].concat()
    }

    fn write_gz(path: &Path, inside: &[Vec<u8>]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let data = named(10, "", &compound(inside), false);
        std::fs::write(path, pack(&data, None).unwrap()).unwrap();
    }

    /// Everything but the rules, to see that nothing else changes.
    fn old_level(rules: &[(&str, &str)]) -> Vec<Vec<u8>> {
        let rules: Vec<_> = rules
            .iter()
            .map(|(name, value)| named(8, name, &text(value, false), false))
            .collect();
        vec![named(
            10,
            "Data",
            &compound(&[
                named(4, "Time", &77i64.to_be_bytes(), false),
                named(10, "GameRules", &compound(&rules), false),
                named(9, "List", &[3, 0, 0, 0, 1, 0, 0, 0, 9], false),
            ]),
            false,
        )]
    }

    fn changes(list: &[(&str, RuleValue)]) -> BTreeMap<String, RuleValue> {
        list.iter().map(|(id, v)| (id.to_string(), *v)).collect()
    }

    fn data_of(path: &Path) -> Vec<u8> {
        unpack(&std::fs::read(path).unwrap(), false).unwrap()
    }

    #[test]
    fn old_worlds_keep_everything_else() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        assert!(!read(dir).unwrap().created);
        let before = [("keepInventory", "false"), ("randomTickSpeed", "3")];
        let after = [("keepInventory", "true"), ("randomTickSpeed", "1000")];
        for folder in ["world", "world_nether"] {
            write_gz(&dir.join(folder).join("level.dat"), &old_level(&before));
        }
        let wanted = changes(&[
            ("keepInventory", RuleValue::Switch(true)),
            ("randomTickSpeed", RuleValue::Number(1000)),
        ]);
        let now = save(dir, &wanted).unwrap();
        assert_eq!(now.rules[1].value, RuleValue::Number(1000));
        let expected = named(10, "", &compound(&old_level(&after)), false);
        // Also where older Paper keeps the ones of the Nether.
        assert_eq!(data_of(&dir.join("world/level.dat")), expected);
        assert_eq!(data_of(&dir.join("world_nether/level.dat")), expected);
        assert_eq!(std::fs::read_dir(dir.join(own::EDITS)).unwrap().count(), 2);
    }

    #[test]
    fn new_worlds_have_a_set_for_each_dimension() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        write_gz(&dir.join("world/level.dat"), &[]);
        let rules = named(
            10,
            "data",
            &compound(&[
                named(1, "minecraft:pvp", &[1], false),
                named(3, "minecraft:random_tick_speed", &3i32.to_be_bytes(), false),
            ]),
            false,
        );
        let place = |name: &str| dir.join("world/dimensions/minecraft").join(name);
        for name in ["the_nether", "overworld"] {
            write_gz(&place(name).join(RULES_FILE), std::slice::from_ref(&rules));
        }
        let holders = open(dir).unwrap();
        let ids: Vec<_> = holders.iter().map(|h| h.dimension.as_deref()).collect();
        let expected = [Some("minecraft:overworld"), Some("minecraft:the_nether")];
        assert_eq!(ids, expected);
        save(
            dir,
            &changes(&[("minecraft:pvp", RuleValue::Switch(false))]),
        )
        .unwrap();
        for holder in open(dir).unwrap() {
            assert_eq!(holder.rules[0].1, RuleValue::Switch(false));
            assert_eq!(holder.rules[1].1, RuleValue::Number(3));
        }
    }

    #[test]
    fn bedrock_changes_only_its_rules() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        std::fs::write(dir.join("bedrock_server"), "").unwrap();
        std::fs::write(dir.join("server.properties"), "level-name=My world\n").unwrap();
        let world = dir.join("worlds/My world");
        std::fs::create_dir_all(&world).unwrap();
        let level = |pvp: u8, speed: i32| {
            let data = compound(&[
                named(3, "Difficulty", &2i32.to_le_bytes(), true),
                named(1, "pvp", &[pvp], true),
                named(3, "randomtickspeed", &speed.to_le_bytes(), true),
            ]);
            pack(&named(10, "", &data, true), Some([10, 0, 0, 0])).unwrap()
        };
        std::fs::write(world.join("level.dat"), level(1, 1)).unwrap();
        assert_eq!(read(dir).unwrap().rules.len(), 2);
        let wanted = changes(&[
            ("pvp", RuleValue::Switch(false)),
            ("randomtickspeed", RuleValue::Number(300)),
        ]);
        save(dir, &wanted).unwrap();
        assert_eq!(
            std::fs::read(world.join("level.dat")).unwrap(),
            level(0, 300)
        );
    }

    #[test]
    fn what_does_not_fit_is_refused_and_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let path = dir.join("world/level.dat");
        write_gz(
            &path,
            &old_level(&[("pvp", "true"), ("randomTickSpeed", "3")]),
        );
        let before = std::fs::read(&path).unwrap();
        for (id, value) in [
            ("nothing", RuleValue::Switch(true)),
            ("pvp", RuleValue::Number(1)),
            ("randomTickSpeed", RuleValue::Number(-1)),
        ] {
            assert!(save(dir, &changes(&[(id, value)])).is_err(), "{id}");
        }
        assert_eq!(std::fs::read(&path).unwrap(), before);
        // Half a file is not a world.
        let whole = data_of(&path);
        std::fs::write(&path, pack(&whole[..whole.len() - 3], None).unwrap()).unwrap();
        assert!(read(dir).is_err());
    }
}
