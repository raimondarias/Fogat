//! What can be done about a problem that the console tells of. Nothing changes
//! here: it says which repair fits, looking at the server's own files, so that
//! the person sees exactly what will happen before accepting it.

use crate::{content, modrinth, properties, CoreError};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A problem as the interface found it. `text` is the whole message.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Problem {
    pub id: String,
    pub subject: String,
    /// The Java it asks for, or 0.
    pub java: i64,
    pub text: String,
}

/// Something that a mod or plugin needs and Modrinth has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Missing {
    /// How the one that needs it calls it.
    pub id: String,
    pub project_id: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum Repair {
    Port {
        port: u16,
    },
    Java {
        major: i64,
    },
    #[serde(rename_all = "camelCase")]
    Memory {
        ram_mb: i64,
    },
    /// Turns these files off, without deleting them.
    Disable {
        files: Vec<String>,
    },
    /// The same, for older copies of something that is there twice.
    Repeated {
        files: Vec<String>,
    },
    Enable {
        files: Vec<String>,
    },
    Install {
        missing: Vec<Missing>,
    },
    /// The one in place is not for this Minecraft and there is one that is.
    #[serde(rename_all = "camelCase")]
    Update {
        file: String,
        project_id: String,
        title: String,
    },
    /// Java options that Java does not understand.
    PlainStartup,
    View {
        distance: u32,
    },
}

/// What is known about the server besides its files.
#[derive(Debug, Clone, Default)]
pub struct Situation {
    pub kind: String,
    pub version: String,
    pub ram_mb: i64,
    /// Memory that the server could take, with what it already has.
    pub free_mb: i64,
    pub java: i64,
    pub recommended_java: i64,
    /// The person wrote Java options.
    pub own_options: bool,
    pub ports_of_others: Vec<u16>,
}

/// The repair for a problem, if there is one that is worth offering. It may
/// ask Modrinth.
pub fn find(dir: &Path, now: &Situation, problem: &Problem) -> Option<Repair> {
    let text = problem.text.as_str();
    match problem.id.as_str() {
        "port" => free_port(&now.ports_of_others, properties::server_port(dir))
            .map(|port| Repair::Port { port }),
        "java" => {
            let major = if problem.java > 0 {
                problem.java
            } else {
                now.recommended_java
            };
            (major > 0 && major != now.java).then_some(Repair::Java { major })
        }
        "memory" => memory(now, text).map(|ram_mb| Repair::Memory { ram_mb }),
        "javaOptions" => now.own_options.then_some(Repair::PlainStartup),
        "overloaded" | "frozen" => shorter_view(dir).map(|distance| Repair::View { distance }),
        "missingMod" => supply(dir, now, text),
        "duplicateMod" => {
            let files = repeated(&contents(dir));
            (!files.is_empty()).then_some(Repair::Repeated { files })
        }
        "modConflict" => supply(dir, now, text)
            .or_else(|| update(dir, now, &all(text, OTHER_VERSION)))
            .or_else(|| turn_off(dir, &all(text, OTHER_VERSION)))
            .or_else(|| turn_off(dir, &all(text, CONFLICTS)))
            .or_else(|| turn_off(dir, &all(text, PROVIDERS))),
        "pluginFailed" | "pluginJava" => {
            let name = std::slice::from_ref(&problem.subject);
            update(dir, now, name).or_else(|| turn_off(dir, name))
        }
        "clientMod" => turn_off(dir, &all(text, PROVIDERS))
            .or_else(|| turn_off(dir, std::slice::from_ref(&problem.subject)))
            .or_else(|| turn_off(dir, &suspects(dir, text))),
        "crash" => turn_off(dir, &suspects(dir, text)),
        _ => None,
    }
}

// ---- Port, memory and distance ----

fn free_port(taken: &[u16], own: u16) -> Option<u16> {
    (25565..=25665).find(|port| {
        *port != own
            && !taken.contains(port)
            && std::net::TcpListener::bind(("0.0.0.0", *port)).is_ok()
    })
}

fn memory(now: &Situation, text: &str) -> Option<i64> {
    if text.contains("native thread") {
        // Too many threads: memory for the game would not help.
        return None;
    }
    let room = (now.free_mb - 1024) / 512 * 512;
    let too_much = [
        "Could not reserve enough space",
        "insufficient memory for the Java",
        "Invalid maximum heap size",
    ];
    if too_much.iter().any(|sign| text.contains(sign)) {
        let less = room.max(1024);
        return (less < now.ram_mb).then_some(less);
    }
    let more = (now.ram_mb * 3 / 2 + 1023) / 1024 * 1024;
    let more = more.min(room);
    (more > now.ram_mb).then_some(more)
}

fn shorter_view(dir: &Path) -> Option<u32> {
    let map = properties::read_properties(dir).ok()?;
    let current: u32 = map
        .get("view-distance")
        .and_then(|v| v.parse().ok())
        .unwrap_or(10);
    let next = (current * 2 / 3).max(5);
    (next < current).then_some(next)
}

/// Lowers how far players see and how far things happen.
pub fn set_view(dir: &Path, distance: u32) -> Result<(), CoreError> {
    let distance = distance.clamp(3, 32);
    let mut map = properties::read_properties(dir)?;
    let far = |map: &std::collections::BTreeMap<String, String>, key: &str| {
        map.get(key).and_then(|v| v.parse().ok()).unwrap_or(10_u32)
    };
    let near = far(&map, "simulation-distance").min(distance);
    map.insert("view-distance".into(), distance.to_string());
    map.insert("simulation-distance".into(), near.to_string());
    properties::write_properties(dir, &map)
}

// ---- Mods and plugins ----

struct Content {
    file: String,
    ids: Vec<String>,
    changed: SystemTime,
}

fn contents(dir: &Path) -> Vec<Content> {
    ["mods", "plugins"]
        .iter()
        .flat_map(|folder| std::fs::read_dir(dir.join(folder)).into_iter().flatten())
        .flatten()
        .filter_map(|entry| {
            let file = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            (content::is_content(&file) && path.is_file()).then(|| Content {
                file,
                ids: identity(&path),
                changed: entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH),
            })
        })
        .collect()
}

/// How a mod or plugin calls itself, from its own file.
pub fn identity(path: &Path) -> Vec<String> {
    let Some(mut zip) = std::fs::File::open(path)
        .ok()
        .and_then(|file| zip::ZipArchive::new(file).ok())
    else {
        return Vec::new();
    };
    let mut read = |name: &str| {
        let mut text = String::new();
        let file = zip.by_name(name).ok()?;
        file.take(1024 * 1024).read_to_string(&mut text).ok()?;
        Some(text)
    };
    let mut ids = Vec::new();
    if let Some(json) = read("fabric.mod.json")
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&loose(&text)).ok())
    {
        ids.extend(json["id"].as_str().map(String::from));
        for other in json["provides"].as_array().into_iter().flatten() {
            ids.extend(other.as_str().map(String::from));
        }
    }
    if let Some(json) = read("quilt.mod.json")
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&loose(&text)).ok())
    {
        ids.extend(json["quilt_loader"]["id"].as_str().map(String::from));
    }
    for name in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        ids.extend(read(name).iter().flat_map(|text| toml_ids(text)));
    }
    for name in ["paper-plugin.yml", "plugin.yml"] {
        let own = read(name).and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("name:"))
                .map(unquoted)
        });
        ids.extend(own);
    }
    ids.retain(|id| !id.is_empty());
    ids.dedup();
    ids
}

/// Some mods break lines inside their texts, which JSON does not allow.
fn loose(text: &str) -> String {
    text.replace(['\n', '\r', '\t'], " ")
}

fn unquoted(text: &str) -> String {
    let text = text.split(" #").next().unwrap_or(text);
    text.trim().trim_matches(['"', '\'']).trim().to_string()
}

/// `modId` of each `[[mods]]`, not the ones of what they depend on.
fn toml_ids(text: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line.replace(' ', "").starts_with("[[mods]]");
        } else if let Some((key, value)) = line.split_once('=') {
            if inside && key.trim() == "modId" {
                ids.push(unquoted(value.split('#').next().unwrap_or(value)));
            }
        }
    }
    ids
}

/// Older copies of what is on more than once.
fn repeated(all: &[Content]) -> Vec<String> {
    let mut older = Vec::new();
    let on: Vec<&Content> = all
        .iter()
        .filter(|c| content::is_enabled(&c.file))
        .collect();
    for one in &on {
        let newer = on.iter().any(|other| {
            other.file != one.file
                && !one.ids.is_empty()
                && one.ids.first() == other.ids.first()
                && (other.changed, &other.file) > (one.changed, &one.file)
        });
        if newer {
            older.push(one.file.clone());
        }
    }
    older.sort();
    older
}

fn is_called(one: &Content, name: &str) -> bool {
    one.file.eq_ignore_ascii_case(name) || one.ids.iter().any(|id| id.eq_ignore_ascii_case(name))
}

/// Libraries that half of the mods need: they are named, but not to blame.
fn is_library(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["minecraft", "java", "forge", "neoforge", "mixinextras"].contains(&name.as_str())
        || name.starts_with("fabric")
        || name.starts_with("quilt")
}

fn turn_off(dir: &Path, names: &[String]) -> Option<Repair> {
    let all = contents(dir);
    let mut files: Vec<String> = Vec::new();
    for name in names.iter().filter(|n| !n.is_empty() && !is_library(n)) {
        let found = all
            .iter()
            .find(|c| content::is_enabled(&c.file) && is_called(c, name));
        files.extend(found.map(|c| c.file.clone()));
    }
    files.sort();
    files.dedup();
    (!files.is_empty()).then_some(Repair::Disable { files })
}

/// What Fabric's loader writes in the language of the PC, it also writes in
/// two lines that never change: `Reason: […]` and `Fix: add […], remove […]`.
const OTHER_VERSION: &[&str] = &[
    r"HARD_DEP\w* ([\w-]+) \S+ \{depends minecraft @",
    r"Mod '[^']*' \(([\w-]+)\) \S+ requires (?:any )?(?:version|\S+ or later)[^\n]* of 'Minecraft'",
];
const CONFLICTS: &[&str] = &[
    r"NEG_HARD_DEP\w* ([\w-]+) \S+ \{",
    r"- (?:Replace|Remove) (?:mod )?'[^']*' \(([\w-]+)\)",
    r"Mixin apply for mod ([\w-]+) failed",
    r"Mod '[^']*' \(([\w-]+)\) [^\n]*? is incompatible with",
];
/// Who was being loaded when it failed.
const PROVIDERS: &[&str] = &[
    r"provided by '([\w-]+)'",
    r"ModID: ([\w-]+)",
    r"Failed to create mod instance\. ModID: ([\w-]+)",
    r"from mod ([\w-]+)",
];
/// Who asks for something that is not there.
const NEEDING: &[&str] = &[
    r"HARD_DEP\w* ([\w-]+) \S+ \{depends",
    r"Mod '[^']*' \(([\w-]+)\) \S+ requires",
    r"Requested by: '([\w-]+)'",
    r"Mod (\S+) requires \S+ \S+ or above",
];
const NEEDED: &[&str] = &[
    r"requires (?:any version|version [^\n]*?) of (?:mod )?'?([\w-]+)'?, which is missing",
    r"- Install ([\w-]+), ",
    r"requires (?:any version|version [^\n]*?) of (?:mod )?'[^']*' \(([\w-]+)\), which is missing",
    r"Mod ID: '([\w-]+)', Requested by: [^\n]*?Actual version: '\[MISSING\]'",
    r"Mod \S+ requires ([\w-]+) \S+ or above\s*\n[^\n]*Currently, \S+ is not installed",
    r"Unknown dependency ([\w-]+)",
];

/// Every capture of these patterns, in order and without repeating any.
fn all(text: &str, patterns: &[&str]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for pattern in patterns {
        let Ok(pattern) = Regex::new(pattern) else {
            continue;
        };
        for part in pattern.captures_iter(text) {
            let name = part.get(1).map(|m| m.as_str().to_string());
            found.extend(name.filter(|n| !found.contains(n)));
        }
    }
    found
}

fn needed(text: &str) -> Vec<String> {
    let mut names = all(text, NEEDED);
    let to_add = text
        .split_once("Fix: add [")
        .and_then(|(_, rest)| rest.split_once("], remove ["));
    if let Some((list, _)) = to_add {
        for name in all(list, &[r"add:([\w-]+) "]) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    if let Some(list) = all(text, &[r"dependency plugins: \[([^\]]+)\]"]).first() {
        for name in list.split(',').map(str::trim) {
            if !names.iter().any(|n| n == name) {
                names.push(name.to_string());
            }
        }
    }
    let loader = ["minecraft", "java", "fabricloader", "forge", "neoforge"];
    names.retain(|n| !loader.contains(&n.to_ascii_lowercase().as_str()));
    names
}

/// Turns on or finds what is missing. Nothing when a part cannot be found:
/// installing the rest would not make it start.
fn supply(dir: &Path, now: &Situation, text: &str) -> Option<Repair> {
    let wanted = needed(text);
    if wanted.is_empty() {
        return None;
    }
    let here = contents(dir);
    let off: Vec<String> = wanted
        .iter()
        .filter_map(|name| {
            here.iter()
                .find(|c| !content::is_enabled(&c.file) && is_called(c, name))
        })
        .map(|c| c.file.clone())
        .collect();
    if off.len() == wanted.len() {
        return Some(Repair::Enable { files: off });
    }
    let missing: Option<Vec<Missing>> = wanted
        .iter()
        .filter(|name| !here.iter().any(|c| is_called(c, name)))
        .map(|name| on_modrinth(name, now))
        .collect();
    let missing = missing.filter(|m| !m.is_empty())?;
    Some(Repair::Install { missing })
}

/// The same mod or plugin for this Minecraft, recognized by its content.
fn update(dir: &Path, now: &Situation, names: &[String]) -> Option<Repair> {
    let all = contents(dir);
    let one = names.iter().filter(|n| !is_library(n)).find_map(|name| {
        all.iter()
            .find(|c| content::is_enabled(&c.file) && is_called(c, name))
    })?;
    let path = ["mods", "plugins"]
        .iter()
        .map(|folder| dir.join(folder).join(&one.file))
        .find(|path| path.is_file())?;
    let hash = content::sha1_of(&path).ok()?;
    let known = modrinth::versions_by_sha1(std::slice::from_ref(&hash)).ok()?;
    let current = known.get(&hash)?;
    let (_, loaders) = modrinth::loaders_for_kind(&now.kind).ok()?;
    let newest = modrinth::project_versions(&current.project_id, &now.version, &loaders)
        .ok()?
        .into_iter()
        .next()?;
    (newest.id != current.id).then(|| Repair::Update {
        file: one.file.clone(),
        title: modrinth::project_title(&current.project_id).unwrap_or_else(|| one.file.clone()),
        project_id: current.project_id.clone(),
    })
}

/// Names that differ from the ones of their page.
const PAGES: &[(&str, &str)] = &[
    ("fabric", "fabric-api"),
    ("cloth-config2", "cloth-config"),
    ("architectury", "architectury-api"),
    ("kotlinforforge", "kotlin-for-forge"),
    ("yet_another_config_lib_v3", "yacl"),
];

fn on_modrinth(name: &str, now: &Situation) -> Option<Missing> {
    let (_, loaders) = modrinth::loaders_for_kind(&now.kind).ok()?;
    let lower = name.to_ascii_lowercase();
    let known = PAGES.iter().find(|(id, _)| *id == lower).map(|(_, p)| *p);
    let pages = match known {
        Some(page) => vec![page.to_string()],
        None => vec![lower.replace('_', "-"), lower.clone()],
    };
    pages.into_iter().find_map(|page| {
        let versions = modrinth::project_versions(&page, &now.version, &loaders).ok()?;
        let project_id = versions.first()?.project_id.clone();
        Some(Missing {
            id: name.to_string(),
            title: modrinth::project_title(&project_id)?,
            project_id,
        })
    })
}

/// Whether a file is what was missing: a page with the same name could be
/// something else.
pub fn is_the_missing_one(path: &Path, missing: &Missing) -> bool {
    identity(path)
        .iter()
        .any(|id| id.eq_ignore_ascii_case(&missing.id))
}

/// Plugins that could not load, in a server that opens all the same.
const NOT_LOADED: &[&str] = &[
    r"Could not load (?:plugin )?'?(?:plugins[\\/])?([^'\\/\n]+?\.jar)",
    r"Error occurred while enabling (\S+)",
    r"Error initializing plugin '?([^'\s]+)",
];

/// Files that are on and that the console of a server says did not load.
pub fn not_loaded(dir: &Path, console: &str) -> Vec<String> {
    files_called(dir, &all(console, NOT_LOADED))
}

/// Files that are on and that a server that did not open points to. Some may
/// only have been passing by.
pub fn pointed_at(dir: &Path, console: &str) -> Vec<String> {
    let mut names = all(console, NOT_LOADED);
    for patterns in [OTHER_VERSION, CONFLICTS, PROVIDERS, NEEDING] {
        names.extend(all(console, patterns));
    }
    names.extend(suspects(dir, console));
    files_called(dir, &names)
}

fn files_called(dir: &Path, names: &[String]) -> Vec<String> {
    let mut files: Vec<String> = contents(dir)
        .into_iter()
        .filter(|one| content::is_enabled(&one.file))
        .filter(|one| names.iter().any(|name| is_called(one, name)))
        .map(|one| one.file)
        .collect();
    files.sort();
    files
}

// ---- The report that Minecraft leaves when it breaks ----

fn newest_report(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir.join("crash-reports"))
        .ok()?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "txt"))
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
        .map(|e| e.path())
}

/// Who the message or its report point to, the most likely first. Only one:
/// turning off everything that is named would be guessing.
fn suspects(dir: &Path, text: &str) -> Vec<String> {
    let mut whole = text.to_string();
    if text.contains("crash report") || text.contains("crash-reports") {
        let report = newest_report(dir)
            .and_then(|path| std::fs::File::open(path).ok())
            .map(|file| {
                let mut bytes = Vec::new();
                let _ = file.take(4 * 1024 * 1024).read_to_end(&mut bytes);
                String::from_utf8_lossy(&bytes).into_owned()
            });
        // What comes after lists every mod, guilty or not.
        whole.extend(
            report
                .iter()
                .flat_map(|r| r.split("-- System Details --").next()),
        );
        if let Some(line) = report
            .iter()
            .flat_map(|r| r.lines())
            .find(|l| l.trim_start().starts_with("Suspected Mod"))
        {
            whole = format!("{line}\n{whole}");
        }
    }
    let here = contents(dir);
    all(
        &whole,
        &[
            r"Suspected Mods?(?:\(s\))?: [^\n(]*\(([\w-]+)\)",
            r"Mod [Ff]ile: [^\n]*?([^/\\\n]+\.jar)",
            r"ModID: ([\w-]+)",
            r"\[([^\[\]/\\\s:]+\.jar)[:%\]]",
            r"\$[a-z]{3}\d{3}\$([\w-]+)\$",
        ],
    )
    .into_iter()
    .find(|name| {
        !is_library(name)
            && here
                .iter()
                .any(|c| content::is_enabled(&c.file) && is_called(c, name))
    })
    .into_iter()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn jar(dir: &Path, file: &str, inside: &str, text: &str) {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        zip.start_file(inside, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(text.as_bytes()).unwrap();
        zip.finish().unwrap();
    }

    fn about(id: &str, subject: &str, text: &str) -> Problem {
        Problem {
            id: id.into(),
            subject: subject.into(),
            java: 0,
            text: text.into(),
        }
    }

    fn off(file: &str) -> Option<Repair> {
        Some(Repair::Disable {
            files: vec![file.into()],
        })
    }

    #[test]
    fn says_what_did_not_load_and_who_is_named() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        jar(dir, "plugins/Shop-2.jar", "plugin.yml", "name: Shop\n");
        jar(dir, "plugins/Homes.jar", "plugin.yml", "name: Homes\n");
        jar(dir, "mods/a.jar", "fabric.mod.json", r#"{"id":"alpha"}"#);
        jar(dir, "mods/b.jar", "fabric.mod.json", r#"{"id":"beta"}"#);
        let console =
            "[Server thread/ERROR]: Error occurred while enabling Shop v2 (Is it up to date?)\n\
            [ERROR]: Could not load 'plugins/Homes.jar' in folder 'plugins'\n<Alex> Shop";
        assert_eq!(not_loaded(dir, console), ["Homes.jar", "Shop-2.jar"]);
        assert!(not_loaded(dir, "Enabling Shop v2").is_empty());
        let console = "Mod 'Beta' (beta) 2.0.0 requires any version of other, which is missing!";
        assert_eq!(pointed_at(dir, console), ["b.jar"]);
        assert!(pointed_at(dir, "Loading alpha").is_empty());
    }

    #[test]
    fn finds_who_is_to_blame_by_its_own_name() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let now = Situation::default();
        jar(
            dir,
            "plugins/ess-2.jar",
            "plugin.yml",
            "name: Essentials\nversion: 1\n",
        );
        jar(
            dir,
            "mods/map.jar",
            "fabric.mod.json",
            "{\"id\":\"xaeromap\",\"description\":\"two\nlines\"}",
        );
        jar(
            dir,
            "mods/big-1.jar",
            "META-INF/mods.toml",
            "[[mods]]\nmodId = \"bigmod\" # name\n[[dependencies.bigmod]]\nmodId=\"forge\"\n",
        );
        jar(
            dir,
            "mods/fabric-api.jar",
            "fabric.mod.json",
            "{\"id\":\"fabric-api\"}",
        );
        let find = |p: Problem| find(dir, &now, &p);
        assert_eq!(
            find(about("pluginFailed", "essentials", "")),
            off("ess-2.jar")
        );
        assert_eq!(
            find(about("pluginFailed", "ess-2.jar", "")),
            off("ess-2.jar")
        );
        assert_eq!(find(about("pluginFailed", "Nobody", "")), None);
        assert_eq!(
            find(about(
                "clientMod",
                "",
                "Could not execute entrypoint stage 'main' due to errors, provided by 'xaeromap' at 'x.Main'!"
            )),
            off("map.jar")
        );
        assert_eq!(
            find(about(
                "modConflict",
                "",
                "Mixin apply for mod bigmod failed bigmod.json"
            )),
            off("big-1.jar")
        );
        assert_eq!(
            find(about(
                "modConflict",
                "",
                "Mixin apply for mod fabric-api failed"
            )),
            None
        );
        std::fs::create_dir(dir.join("crash-reports")).unwrap();
        std::fs::write(
            dir.join("crash-reports/crash-1.txt"),
            "java.lang.NullPointerException\n\tat x.Tick.run(Tick.java:1) ~[big-1.jar%2310!/:?]\n-- System Details --\n\tFabric Mods: map.jar [map.jar:1]\n",
        )
        .unwrap();
        let said = "This crash report has been saved to: /x/crash-reports/crash-1.txt";
        assert_eq!(find(about("crash", "", said)), off("big-1.jar"));
        content::set_enabled(&dir.join("mods/big-1.jar"), false).unwrap();
        assert_eq!(find(about("crash", "", said)), None);
    }

    #[test]
    fn keeps_the_newest_of_what_is_repeated() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        jar(dir, "plugins/A-1.jar", "plugin.yml", "name: 'A'\n");
        jar(dir, "plugins/B.jar", "plugin.yml", "name: B\n");
        std::thread::sleep(std::time::Duration::from_millis(20));
        jar(dir, "plugins/A-0.jar", "plugin.yml", "name: \"A\"\n");
        assert_eq!(
            find(dir, &Situation::default(), &about("duplicateMod", "A", "")),
            Some(Repair::Repeated {
                files: vec!["A-1.jar".into()]
            })
        );
    }

    #[test]
    fn reads_what_each_loader_says_is_missing() {
        let fabric = "Some of your mods are incompatible with the game or each other!\n\t - Install fabric-api, any version.\nMore details:\n\t - Mod 'Lithostitched' (lithostitched) 1.4 requires any version of fabric-api, which is missing!\n\t - Mod 'X' (x) 1 requires version 5 or later of cloth-config2, which is missing!";
        assert_eq!(needed(fabric), ["fabric-api", "cloth-config2"]);
        assert_eq!(
            needed("Unknown/missing dependency plugins: [Vault, ProtocolLib]. Please"),
            ["Vault", "ProtocolLib"]
        );
        assert_eq!(
            needed("\tMod ID: 'curios', Requested by: 'art', Expected range: '[5,)', Actual version: '[MISSING]'\n\tMod ID: 'forge', Requested by: 'x', Expected range: '[1,)', Actual version: '[MISSING]'"),
            ["curios"]
        );
        assert_eq!(
            needed("Fix: add [add:fabric-api 1 ([(-∞,∞)])], remove [], replace []\n - Instala fabric-api"),
            ["fabric-api"]
        );
        assert!(needed("Fix: add [], remove [], replace [[minecraft 1.21.1] -> add:minecraft 1.20.1 ([[1.20.1,1.20.1]])]").is_empty());
        assert_eq!(
            all(
                "Reason: [HARD_DEP lithium 0.11.4 {depends minecraft @ [1.20.1]}]",
                OTHER_VERSION
            ),
            ["lithium"]
        );
        // Something that was only turned off comes back without downloading it.
        let temp = tempfile::tempdir().unwrap();
        jar(
            temp.path(),
            "plugins/Vault.jar.disabled",
            "plugin.yml",
            "name: Vault\n",
        );
        assert_eq!(
            find(
                temp.path(),
                &Situation::default(),
                &about("missingMod", "Vault", "dependency plugins: [Vault]")
            ),
            Some(Repair::Enable {
                files: vec!["Vault.jar.disabled".into()]
            })
        );
    }

    #[test]
    fn memory_goes_up_or_down_within_what_the_pc_has() {
        let now = |ram_mb, free_mb| Situation {
            ram_mb,
            free_mb,
            ..Situation::default()
        };
        let heap = "java.lang.OutOfMemoryError: Java heap space";
        assert_eq!(memory(&now(4096, 16000), heap), Some(6144));
        assert_eq!(memory(&now(4096, 6200), heap), Some(5120));
        assert_eq!(memory(&now(4096, 4500), heap), None);
        let much = "Could not reserve enough space for 8388608KB object heap";
        assert_eq!(memory(&now(8192, 6000), much), Some(4608));
        assert_eq!(memory(&now(1024, 1000), much), None);
        assert_eq!(
            memory(
                &now(4096, 16000),
                "OutOfMemoryError: unable to create native thread"
            ),
            None
        );
    }

    #[test]
    fn sees_a_shorter_distance_and_another_port() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::write(
            dir.join("server.properties"),
            "view-distance=16\nsimulation-distance=12\n",
        )
        .unwrap();
        assert_eq!(shorter_view(dir), Some(10));
        set_view(dir, 10).unwrap();
        let map = properties::read_properties(dir).unwrap();
        assert_eq!(
            (
                map["view-distance"].as_str(),
                map["simulation-distance"].as_str()
            ),
            ("10", "10")
        );
        set_view(dir, 5).unwrap();
        assert_eq!(shorter_view(dir), None);
        let port = free_port(&[25566], 25565).unwrap();
        assert!(port > 25566);
        assert_eq!(
            serde_json::to_string(&Repair::Memory { ram_mb: 5 }).unwrap(),
            r#"{"action":"memory","ramMb":5}"#
        );
    }
}
