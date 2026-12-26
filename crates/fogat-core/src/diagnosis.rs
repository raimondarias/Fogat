//! Why a server is slow, from a profile that spark leaves in its folder.
//! Nothing is sent anywhere: the file is read here and then deleted.

use crate::CoreError;
use serde::Serialize;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

/// spark on Modrinth, for the servers with mods.
pub const SPARK: &str = "l6YH9Als";
const MAX_PROFILE: u64 = 64 * 1024 * 1024;
const MAX_CLASS: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Support {
    Ready,
    /// spark can be installed as one more mod.
    Install,
    /// The spark it has can only send its results to a web page.
    Outdated,
    Unavailable,
}

/// Whether the server has a spark that can keep its results in a file. One
/// that cannot would publish them, so it is not used.
pub fn support(dir: &Path, kind: &str) -> Support {
    let mut jars = Vec::new();
    for folder in ["mods", "plugins"] {
        jars.extend(files_ending_in(&dir.join(folder), ".jar"));
    }
    if let Ok(versions) = std::fs::read_dir(dir.join("libraries/me/lucko/spark-paper")) {
        for version in versions.flatten() {
            jars.extend(files_ending_in(&version.path(), ".jar"));
        }
    }
    let found: Vec<bool> = jars.iter().filter_map(|jar| keeps_files(jar)).collect();
    if found.contains(&false) {
        Support::Outdated
    } else if !found.is_empty() {
        Support::Ready
    } else if matches!(kind, "Fabric" | "Forge" | "NeoForge" | "Quilt") {
        Support::Install
    } else {
        Support::Unavailable
    }
}

fn files_ending_in(dir: &Path, ending: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.to_string_lossy().ends_with(ending))
        .collect()
}

/// `None` when the file is not spark.
fn keeps_files(jar: &Path) -> Option<bool> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(jar).ok()?).ok()?;
    let name = zip
        .file_names()
        .flatten()
        .find(|name| {
            name.starts_with("me/lucko/spark/")
                && name.ends_with("/command/modules/SamplerModule.class")
        })?
        .to_string();
    let mut class = Vec::new();
    zip.by_name(&name)
        .ok()?
        .take(MAX_CLASS)
        .read_to_end(&mut class)
        .ok()?;
    let wanted = b"save-to-file";
    Some(class.windows(wanted.len()).any(|part| part == wanted))
}

/// The profiles there are now in the folders where spark leaves them.
pub fn profiles(dir: &Path) -> Vec<PathBuf> {
    ["plugins/spark", "config/spark", "mods/spark", "spark"]
        .iter()
        .flat_map(|folder| files_ending_in(&dir.join(folder), ".sparkprofile"))
        .collect()
}

pub fn read_profile(path: &Path) -> Result<Report, CoreError> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MAX_PROFILE + 1).read_to_end(&mut bytes))
        .map_err(|_| unreadable())?;
    if bytes.len() as u64 > MAX_PROFILE {
        return Err(unreadable());
    }
    analyse(&bytes)
}

fn unreadable() -> CoreError {
    CoreError::message("The measurement could not be read. Try again.".to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    Good,
    /// Fine on average, with stutters.
    Uneven,
    Slow,
}

/// Parts of the game that can be told apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Area {
    Entities,
    BlockEntities,
    Chunks,
    /// Redstone, water and the like.
    BlockTicks,
    /// Datapacks and command blocks.
    Commands,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceShare {
    pub name: String,
    pub ms: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaShare {
    pub area: Area,
    pub ms: f64,
}

/// A chunk with many entities; `x` and `z` are blocks, at its centre.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Crowd {
    pub world: String,
    pub x: i64,
    pub z: i64,
    pub count: u64,
    /// The most common ones, such as `minecraft:cow`.
    pub most: Vec<(String, u64)>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Cause {
    /// A plugin or a mod.
    Source {
        name: String,
        ms: f64,
    },
    Area {
        area: Area,
        ms: f64,
    },
    /// Java stops everything too often to make room. Percentage of the time.
    Memory {
        percent: f64,
    },
    /// Other programs of the PC are using the processor.
    Computer {
        others: f64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub verdict: Verdict,
    /// The most important first.
    pub causes: Vec<Cause>,
    pub tps: f64,
    pub target_tps: f64,
    /// Milliseconds each tick may take.
    pub budget: f64,
    pub median: f64,
    pub p95: f64,
    pub max: f64,
    pub sources: Vec<SourceShare>,
    pub areas: Vec<AreaShare>,
    pub entities: u64,
    pub crowds: Vec<Crowd>,
    pub players: u64,
}

// ---- The format: protocol buffers, only what is needed. ----

enum Value<'a> {
    Number(u64),
    Double(f64),
    Bytes(&'a [u8]),
}

impl<'a> Value<'a> {
    fn bytes(&self) -> &'a [u8] {
        match self {
            Value::Bytes(bytes) => bytes,
            _ => &[],
        }
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(self.bytes()).into_owned()
    }
    fn number(&self) -> u64 {
        match self {
            Value::Number(number) => *number,
            _ => 0,
        }
    }
    /// An `int32` or `int64`, which travels as its 64 bits.
    fn signed(&self) -> i64 {
        self.number() as i64
    }
    fn double(&self) -> f64 {
        match self {
            Value::Double(number) if number.is_finite() => *number,
            _ => 0.0,
        }
    }
}

fn varint(bytes: &mut &[u8]) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = bytes.split_first()?;
        *bytes = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

/// Calls `each` with every field. `None` when the message is damaged.
fn fields<'a>(mut bytes: &'a [u8], mut each: impl FnMut(u64, Value<'a>)) -> Option<()> {
    while !bytes.is_empty() {
        let key = varint(&mut bytes)?;
        let value = match key & 7 {
            0 => Value::Number(varint(&mut bytes)?),
            1 => {
                let (head, rest) = bytes.split_first_chunk::<8>()?;
                bytes = rest;
                Value::Double(f64::from_le_bytes(*head))
            }
            2 => {
                let length = usize::try_from(varint(&mut bytes)?).ok()?;
                let (head, rest) = bytes.split_at_checked(length)?;
                bytes = rest;
                Value::Bytes(head)
            }
            5 => {
                bytes = bytes.get(4..)?;
                continue;
            }
            _ => return None,
        };
        each(key >> 3, value);
    }
    Some(())
}

/// The doubles of a list, which come together or one by one.
fn add_doubles(value: &Value, total: &mut f64) {
    *total += value.double();
    for part in value.bytes().as_chunks::<8>().0 {
        let number = f64::from_le_bytes(*part);
        if number.is_finite() {
            *total += number;
        }
    }
}

fn add_numbers(value: &Value, list: &mut Vec<usize>) {
    if let Value::Number(number) = value {
        list.push(usize::try_from(*number).unwrap_or(usize::MAX));
    }
    let mut bytes = value.bytes();
    while let Some(number) = varint(&mut bytes) {
        list.push(usize::try_from(number).unwrap_or(usize::MAX));
    }
}

fn pair<'a>(entry: &Value<'a>) -> Option<(String, Value<'a>)> {
    let (mut key, mut value) = (String::new(), None);
    fields(entry.bytes(), |field, found| match field {
        1 => key = found.text(),
        2 => value = Some(found),
        _ => {}
    })?;
    Some((key, value?))
}

#[derive(Default)]
struct Node {
    class: String,
    method: String,
    description: String,
    time: f64,
    children: Vec<usize>,
}

#[derive(Default)]
struct Thread {
    name: String,
    nodes: Vec<Node>,
    roots: Vec<usize>,
}

fn thread(bytes: &[u8]) -> Option<Thread> {
    let mut found = Thread::default();
    let mut sound = true;
    fields(bytes, |field, value| match field {
        1 => found.name = value.text(),
        3 => {
            let mut node = Node::default();
            sound &= fields(value.bytes(), |field, value| match field {
                3 => node.class = value.text(),
                4 => node.method = value.text(),
                7 => node.description = value.text(),
                8 => add_doubles(&value, &mut node.time),
                9 => add_numbers(&value, &mut node.children),
                _ => {}
            })
            .is_some();
            found.nodes.push(node);
        }
        5 => add_numbers(&value, &mut found.roots),
        _ => {}
    })?;
    sound.then_some(found)
}

#[derive(Default)]
struct Average {
    max: f64,
    median: f64,
    p95: f64,
}

#[derive(Default)]
struct Numbers {
    ticks: u64,
    tps: f64,
    target_tps: f64,
    budget: f64,
    tick: Average,
    /// Share of the time that Java stops everything, from 0 to 1.
    collecting: f64,
    process: f64,
    system: f64,
    players: u64,
    entities: u64,
    crowds: Vec<Crowd>,
}

fn metadata(bytes: &[u8], numbers: &mut Numbers) -> Option<()> {
    let (mut platform, mut system): (&[u8], &[u8]) = (&[], &[]);
    fields(bytes, |field, value| match field {
        8 => platform = value.bytes(),
        9 => system = value.bytes(),
        12 => numbers.ticks = value.number(),
        _ => {}
    })?;
    let (mut tps, mut tick, mut world): (&[u8], &[u8], &[u8]) = (&[], &[], &[]);
    let mut collections = Vec::new();
    fields(platform, |field, value| match field {
        2 => collections.push(value),
        4 => tps = value.bytes(),
        5 => tick = value.bytes(),
        7 => numbers.players = value.number(),
        8 => world = value.bytes(),
        _ => {}
    })?;
    for collection in &collections {
        let (name, value) = pair(collection)?;
        // These work while the server goes on.
        if name.contains("Concurrent") || name.contains("Cycles") {
            continue;
        }
        let (mut time, mut every) = (0.0, 0.0);
        fields(value.bytes(), |field, value| match field {
            2 => time = value.double(),
            3 => every = value.double(),
            _ => {}
        })?;
        if every > 0.0 {
            numbers.collecting += time / every;
        }
    }
    fields(tps, |field, value| match field {
        1 => numbers.tps = value.double(),
        4 => numbers.target_tps = value.number() as f64,
        _ => {}
    })?;
    let mut last: &[u8] = &[];
    fields(tick, |field, value| match field {
        1 => last = value.bytes(),
        3 => numbers.budget = value.number() as f64,
        _ => {}
    })?;
    fields(last, |field, value| match field {
        2 => numbers.tick.max = value.double(),
        4 => numbers.tick.median = value.double(),
        5 => numbers.tick.p95 = value.double(),
        _ => {}
    })?;
    let mut processor: &[u8] = &[];
    fields(system, |field, value| {
        if field == 1 {
            processor = value.bytes();
        }
    })?;
    let usage = |bytes: &[u8]| {
        let mut last = 0.0;
        fields(bytes, |field, value| {
            if field == 1 {
                last = value.double();
            }
        })
        .map(|()| last)
    };
    let (mut process, mut whole): (&[u8], &[u8]) = (&[], &[]);
    fields(processor, |field, value| match field {
        2 => process = value.bytes(),
        3 => whole = value.bytes(),
        _ => {}
    })?;
    numbers.process = usage(process)?;
    numbers.system = usage(whole)?;
    crowds(world, numbers)
}

/// Fewer than this in a chunk is nothing to look at.
const CROWD: u64 = 50;

fn crowds(bytes: &[u8], numbers: &mut Numbers) -> Option<()> {
    let mut worlds = Vec::new();
    fields(bytes, |field, value| match field {
        1 => numbers.entities = value.number(),
        3 => worlds.push(value.bytes()),
        _ => {}
    })?;
    for world in worlds {
        let mut name = String::new();
        let mut regions = Vec::new();
        fields(world, |field, value| match field {
            1 => name = value.text(),
            3 => regions.push(value.bytes()),
            _ => {}
        })?;
        for region in regions {
            let mut chunks = Vec::new();
            fields(region, |field, value| {
                if field == 2 {
                    chunks.push(value.bytes());
                }
            })?;
            for chunk in chunks {
                let (mut x, mut z, mut count) = (0i64, 0i64, 0);
                let mut most = Vec::new();
                fields(chunk, |field, value| match field {
                    1 => x = value.signed(),
                    2 => z = value.signed(),
                    3 => count = value.number(),
                    4 => most.extend(pair(&value).map(|(name, count)| (name, count.number()))),
                    _ => {}
                })?;
                if count < CROWD {
                    continue;
                }
                most.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                most.truncate(3);
                numbers.crowds.push(Crowd {
                    world: name.clone(),
                    x: x.saturating_mul(16).saturating_add(8),
                    z: z.saturating_mul(16).saturating_add(8),
                    count,
                    most,
                });
            }
        }
    }
    numbers
        .crowds
        .sort_by_key(|crowd| std::cmp::Reverse(crowd.count));
    numbers.crowds.truncate(5);
    Some(())
}

/// Names that are the game or its loader, or that replace parts of the game
/// to make them faster: the time in them is the game's.
fn is_the_game(source: &str) -> bool {
    let source = source.to_lowercase();
    [
        "minecraft",
        "java",
        "forge",
        "neoforge",
        "fabricloader",
        "quilt_loader",
        "mixinextras",
        "spark",
        "lithium",
        "krypton",
        "ferritecore",
        "noisium",
        "scalablelux",
        "canary",
        "radium",
        "modernfix",
        "paper",
        "purpur",
    ]
    .contains(&source.as_str())
        || ["fabric-", "quilt_", "quilted_", "c2me"]
            .iter()
            .any(|start| source.starts_with(start))
}

fn area_of(class: &str, method: &str) -> Option<Area> {
    let name = class.rsplit('.').next().unwrap_or(class);
    // What a lambda is inside of.
    let name = name.split('$').next().unwrap_or(name);
    match (name, method) {
        ("ServerFunctionManager" | "BaseCommandBlock", _) => Some(Area::Commands),
        ("ServerChunkCache" | "ChunkMap" | "ChunkHolderManager" | "ChunkTaskScheduler", _) => {
            Some(Area::Chunks)
        }
        ("LevelTicks", _) => Some(Area::BlockTicks),
        (_, "tickNonPassenger" | "tickPassenger" | "guardEntityTick") => Some(Area::Entities),
        (_, "tickBlockEntities") => Some(Area::BlockEntities),
        _ => None,
    }
}

fn waits(node: &Node) -> bool {
    matches!(
        (node.class.as_str(), node.method.as_str()),
        ("java.util.concurrent.locks.LockSupport", _)
            | (
                "java.lang.Thread",
                "sleep" | "sleep0" | "yield" | "yield0" | "onSpinWait"
            )
            | ("java.lang.Object", "wait" | "wait0")
            | (_, "park" | "parkNanos")
    )
}

/// Whoever the time under a node belongs to.
#[derive(Clone, Copy, PartialEq)]
enum Owner<'a> {
    Nobody,
    Source(&'a str),
    Area(Area),
}

#[derive(Default)]
struct Shares<'a> {
    sources: HashMap<&'a str, f64>,
    areas: HashMap<Area, f64>,
}

/// Shares out the time of the server's thread. Waiting for the next tick is
/// left out, but not a plugin or the game waiting in the middle of one.
fn share<'a>(
    thread: &'a Thread,
    classes: &'a HashMap<String, String>,
    methods: &'a HashMap<String, String>,
) -> Shares<'a> {
    let mut shares = Shares::default();
    // Each node has one parent; a damaged file could say otherwise.
    let mut seen = vec![false; thread.nodes.len()];
    let mut pending: Vec<(usize, Owner)> = thread
        .roots
        .iter()
        .map(|&root| (root, Owner::Nobody))
        .collect();
    while let Some((index, above)) = pending.pop() {
        let Some(node) = thread.nodes.get(index) else {
            continue;
        };
        if std::mem::replace(&mut seen[index], true) {
            continue;
        }
        let method = format!("{};{};{}", node.class, node.method, node.description);
        let source = methods
            .get(&method)
            .or_else(|| classes.get(&node.class))
            .filter(|source| !is_the_game(source));
        let owner = match (source, area_of(&node.class, &node.method)) {
            (Some(source), _) => Owner::Source(source),
            // A mod that wraps the whole tick does not own what is inside.
            (None, _) if node.class == "net.minecraft.server.MinecraftServer" => Owner::Nobody,
            (None, Some(area)) if !matches!(above, Owner::Source(_)) => Owner::Area(area),
            _ => above,
        };
        if owner == Owner::Nobody && waits(node) {
            continue;
        }
        let inside: f64 = node
            .children
            .iter()
            .filter_map(|&child| thread.nodes.get(child))
            .map(|child| child.time)
            .sum();
        let own = (node.time - inside).max(0.0);
        match owner {
            Owner::Source(name) => *shares.sources.entry(name).or_default() += own,
            Owner::Area(area) => *shares.areas.entry(area).or_default() += own,
            Owner::Nobody => *shares.areas.entry(Area::Other).or_default() += own,
        }
        pending.extend(node.children.iter().map(|&child| (child, owner)));
    }
    shares
}

fn analyse(bytes: &[u8]) -> Result<Report, CoreError> {
    parse(bytes).ok_or_else(unreadable)
}

fn parse(bytes: &[u8]) -> Option<Report> {
    let mut numbers = Numbers::default();
    let mut about: &[u8] = &[];
    let mut threads = Vec::new();
    let (mut classes, mut methods) = (HashMap::new(), HashMap::new());
    fields(bytes, |field, value| match field {
        1 => about = value.bytes(),
        2 => threads.push(value.bytes()),
        3 => classes.extend(pair(&value).map(|(class, source)| (class, source.text()))),
        4 => methods.extend(pair(&value).map(|(method, source)| (method, source.text()))),
        _ => {}
    })?;
    metadata(about, &mut numbers)?;
    let threads = threads
        .into_iter()
        .map(thread)
        .collect::<Option<Vec<Thread>>>()?;
    let main = threads
        .iter()
        .find(|thread| thread.name.eq_ignore_ascii_case("server thread"))
        .or(threads.first())?;
    if numbers.ticks == 0 {
        return None;
    }
    if numbers.budget <= 0.0 {
        numbers.budget = 50.0;
    }
    if numbers.target_tps <= 0.0 {
        numbers.target_tps = 20.0;
    }
    let shares = share(main, &classes, &methods);
    let ticks = numbers.ticks as f64;
    let mut sources: Vec<SourceShare> = shares
        .sources
        .into_iter()
        .map(|(name, time)| SourceShare {
            name: name.to_string(),
            ms: time / ticks,
        })
        .collect();
    sources.sort_by(|a, b| b.ms.total_cmp(&a.ms).then_with(|| a.name.cmp(&b.name)));
    let mut areas: Vec<AreaShare> = shares
        .areas
        .into_iter()
        .map(|(area, time)| AreaShare {
            area,
            ms: time / ticks,
        })
        .collect();
    areas.sort_by(|a, b| b.ms.total_cmp(&a.ms));
    let verdict = verdict(&numbers);
    let causes = match verdict {
        Verdict::Good => Vec::new(),
        _ => causes(&numbers, &sources, &areas),
    };
    sources.retain(|source| source.ms >= 0.05);
    sources.truncate(8);
    Some(Report {
        verdict,
        causes,
        tps: numbers.tps.min(numbers.target_tps),
        target_tps: numbers.target_tps,
        budget: numbers.budget,
        median: numbers.tick.median,
        p95: numbers.tick.p95,
        max: numbers.tick.max,
        sources,
        areas,
        entities: numbers.entities,
        crowds: numbers.crowds,
        players: numbers.players,
    })
}

fn verdict(numbers: &Numbers) -> Verdict {
    if numbers.tps < numbers.target_tps * 0.95 || numbers.tick.median > numbers.budget * 0.9 {
        Verdict::Slow
    } else if numbers.tick.p95 > numbers.budget {
        Verdict::Uneven
    } else {
        Verdict::Good
    }
}

fn causes(numbers: &Numbers, sources: &[SourceShare], areas: &[AreaShare]) -> Vec<Cause> {
    let mut found = Vec::new();
    // Less than a tenth of a tick does not explain anything.
    let least = numbers.budget * 0.1;
    let mut timed: Vec<(f64, Cause)> = Vec::new();
    for source in sources.iter().filter(|source| source.ms >= least) {
        let name = source.name.clone();
        timed.push((
            source.ms,
            Cause::Source {
                name,
                ms: source.ms,
            },
        ));
    }
    for &AreaShare { area, ms } in areas {
        if area != Area::Other && ms >= least {
            timed.push((ms, Cause::Area { area, ms }));
        }
    }
    timed.sort_by(|a, b| b.0.total_cmp(&a.0));
    if numbers.collecting >= 0.1 {
        found.push(Cause::Memory {
            percent: (numbers.collecting * 100.0).min(100.0),
        });
    }
    let others = numbers.system - numbers.process;
    if numbers.system >= 0.9 && others >= 0.4 {
        found.push(Cause::Computer {
            others: others * 100.0,
        });
    }
    found.extend(timed.into_iter().map(|(_, cause)| cause).take(4));
    found
}

#[cfg(test)]
#[path = "diagnosis_tests.rs"]
mod tests;
