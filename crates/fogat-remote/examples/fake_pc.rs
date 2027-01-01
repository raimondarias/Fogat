//! A PC with invented servers, to try the phone app without Fogat.
//! `cargo run -p fogat-remote --example fake_pc -- http://127.0.0.1:7490`
//! `FAKE_NO_BEDROCK=1` is a PC that cannot run it; `FAKE_EMPTY=1`, one with
//! no servers yet. A new server called `mal` fails until it is retried.
//! On its input: `invite`, `accept view|moderate|admin`, `refuse`, `remove`,
//! `role <role>`, `notice`, `visit <link>`, `far [request]`, `quit`. With the public key of an auth service as
//! the second argument it also has guests: `guest <Discord id> 1:power,console
//! 2:` gives them two servers, and without servers takes them all away.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use fogat_remote::far::{Far, Heard, Place, Talk};
use fogat_remote::invite::Invite;
use fogat_remote::messages::{
    read_key, write_key, Down, Grant, Kind, Notice, NoticeKind, Power, Request, Role, Up,
};
use fogat_remote::noise;
use fogat_remote::pc::{
    Asking, AskingGuest, By, Device, Doing, Guest, GuestDevice, Host, Keys, Remote,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::BufRead;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::runtime::Handle;

#[derive(Default)]
struct Pc {
    off: AtomicBool,
    phone: Mutex<Option<Device>>,
    seq: AtomicU64,
    push: Mutex<Option<Value>>,
    kept: Mutex<Option<Kept>>,
    guest_devices: Mutex<Vec<GuestDevice>>,
    /// An invitation link: its end, what it gives and who to tell.
    link: Mutex<Option<(String, String, Remote)>>,
}

/// What the pages of the last tab change.
#[derive(Clone)]
struct Kept {
    properties: Value,
    rules: Value,
    startup: Value,
    tasks: Vec<Value>,
    content: Vec<Value>,
    worlds: Vec<Value>,
    /// Each one with the world it is in.
    packs: Vec<(String, Value)>,
    /// By their path: folders have no text.
    files: BTreeMap<String, Option<String>>,
    /// What those who have joined carry, by name.
    carried: BTreeMap<String, Value>,
    /// The servers made from the phone.
    made: Vec<Made>,
}

#[derive(Clone)]
struct Made {
    id: i64,
    name: String,
    kind: String,
    version: String,
    since: Instant,
    eula: bool,
    running: bool,
    retried: bool,
}

/// How long one takes to install.
const INSTALLING: Duration = Duration::from_secs(3);

impl Made {
    fn summary(&self) -> Value {
        let busy = self.since.elapsed() < INSTALLING;
        let failed = !busy && self.name == "mal" && !self.retried;
        let installed = !busy && !failed;
        let running = installed && self.running;
        let progress = format!(
            "Downloading… {}%",
            self.since.elapsed().as_millis() * 100 / INSTALLING.as_millis()
        );
        json!({ "id": self.id, "name": self.name, "kind": self.kind, "version": self.version,
            "installed": installed, "eula": self.eula, "running": running, "ready": running,
            "busy": busy, "progress": busy.then_some(progress),
            "problem": failed.then_some("Failed to save the downloaded file: the disk is full"),
            "players": [], "maxPlayers": 20,
            "startedAt": running.then(fogat_protocol::keys::now), "crashedAt": null,
            "address": null, "cpu": null, "memoryMb": null, "memoryLimitMb": null })
    }
}

const SWORD: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAYAAADED76LAAAAK0lEQVR42mNgwAEC7tz5D8J4JbEqIF2yIkDjP0GdIEV4HQVSADOJoCS6QgB54T36kIBiLwAAAABJRU5ErkJggg==";
const STONE: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAYAAADED76LAAAAMklEQVR42mNoamr6D8NRUVH/kfkgzIBLAibGgEsCxQRcGKSYAV0HSSagKEDWicwmaAIAiDCdCTZTCzoAAAAASUVORK5CYII=";

/// A diamond sword, used and enchanted, a box with things and some stone.
fn carried() -> Value {
    let item = |slot: u8, id: &str, count: u8| json!({ "slot": slot, "id": format!("minecraft:{id}"), "count": count });
    let mut sword = item(0, "diamond_sword", 1);
    sword["name"] = json!("Aguja");
    sword["enchantments"] = json!([{ "id": "minecraft:sharpness", "level": 5 }, { "id": "minecraft:unbreaking", "level": 3 }]);
    sword["damage"] = json!(1200);
    sword["maxDamage"] = json!(1561);
    let mut boxed = item(10, "shulker_box", 1);
    boxed["contents"] = json!([item(0, "stone", 64), item(1, "golden_apple", 3)]);
    let mut helmet = item(0, "iron_helmet", 1);
    helmet["damage"] = json!(150);
    helmet["maxDamage"] = json!(165);
    json!({ "savedAt": 1_798_000_000_000u64, "firstSeen": null, "health": 17.5, "food": 14, "level": 23,
        "levelProgress": 0.4, "gameMode": "survival", "dimension": "minecraft:the_nether",
        "position": [1.0, 64.0, 2.0], "selectedSlot": 0,
        "inventory": [sword, item(1, "stone", 64), item(8, "torch", 33), boxed, item(35, "oak_log", 12)],
        "equipment": { "head": helmet, "chest": item(0, "elytra", 1), "legs": null,
            "feet": item(0, "diamond_boots", 1), "offhand": item(0, "shield", 1) },
        "enderChest": [item(0, "netherite_ingot", 5), item(26, "stone", 2)], "deeds": null })
}

fn files() -> BTreeMap<String, Option<String>> {
    let folders = [
        "libraries",
        "logs",
        "plugins",
        "plugins/Essentials",
        "world",
    ];
    let texts = [
        ("server.properties", "motd=A Minecraft Server\n"),
        ("eula.txt", "eula=true\n"),
        ("server.jar", "x"),
        ("spigot.yml", "settings:\n  restart-on-crash: true\n"),
        ("bukkit.yml", "settings:\n  allow-end: true\n"),
        ("windows.yml", "first: 1\r\nsecond: 2\r\n"),
        ("logs/latest.log", "[10:15:01 INFO]: Done\n"),
        ("plugins/Essentials/config.yml", "nickname-prefix: '~'\nteleport-cooldown: 0\n"),
        ("plugins/A-plugin-added-by-hand-with-a-name-that-is-far-too-long-for-any-phone-screen.jar", "x"),
    ];
    let folders = folders.iter().map(|path| (path.to_string(), None));
    let texts = texts
        .iter()
        .map(|(path, text)| (path.to_string(), Some(text.to_string())));
    folders.chain(texts).collect()
}

fn reach(path: &str) -> &'static str {
    match path {
        "server.properties" | "eula.txt" => "name",
        "spigot.yml" => "read",
        _ if path.starts_with("logs/") => "read",
        _ if path.ends_with(".yml") || path.ends_with(".txt") => "write",
        _ => "name",
    }
}

fn revision(text: &str) -> String {
    let mut hash = std::hash::DefaultHasher::new();
    std::hash::Hash::hash(text, &mut hash);
    format!("{:x}", std::hash::Hasher::finish(&hash))
}

fn within(folder: &str, name: &str) -> String {
    format!("{folder}/{name}")
        .trim_start_matches('/')
        .to_string()
}

const NO_VERSION: &str = "No compatible version was found on Modrinth.";
const GAME: &str = "26.4.1";

fn installed(file: &str, project: Option<&str>, title: Option<&str>, size: u64) -> Value {
    json!({ "fileName": file, "projectId": project, "versionId": project.map(|_| "v1"),
        "title": title, "sizeBytes": size, "enabled": true })
}

/// 45 results, to try the pages. The first one fails to install and the
/// second one has no version for this server.
fn found(kind: Kind, query: &str, offset: u32) -> Value {
    let what = if kind == Kind::Datapack {
        "Datapack"
    } else {
        "Plugin"
    };
    let query = query.to_lowercase();
    let all: Vec<Value> = (1..=45)
        .map(|i| {
            let (id, title) = match i {
                1 => ("mal".to_string(), format!("Broken {what} (fails)")),
                2 => ("old".to_string(), format!("Old {what} without a version")),
                3 => (format!("{what}-3"), format!("{what}WithAVeryLongNameAndNoSpacesAtAllToSeeThatNothingOverflows")),
                _ => (format!("{what}-{i}"), format!("{what} number {i}")),
            };
            json!({ "projectId": id, "slug": id, "title": title,
                "description": "Does something useful on the server, with a description long enough to need more than two lines on a narrow phone screen, and then a little more.",
                "iconUrl": (i % 3 == 0).then_some("/icon-192.png"), "downloads": 9_000_000 / i,
                "follows": 10, "author": "someone", "updated": null, "categories": [] })
        })
        .filter(|hit| hit["title"].as_str().is_some_and(|title| title.to_lowercase().contains(&query)))
        .collect();
    let page: Vec<&Value> = all.iter().skip(offset as usize).take(20).collect();
    json!({ "hits": page, "total": all.len() })
}

fn versions(project: &str) -> Value {
    let one = |id: &str, number: &str, kind: &str, games: &[&str]| {
        json!({ "id": id, "versionNumber": number, "versionType": kind, "gameVersions": games,
            "loaders": ["paper"], "datePublished": "2026-11-02T10:00:00Z", "downloads": 1200, "size": 900000 })
    };
    let older = one(
        "v1",
        "1.0.0",
        "release",
        &["1.20.1", "1.20.2", "1.20.4", "1.21"],
    );
    let all = if project == "old" {
        vec![older]
    } else {
        vec![
            one("v3", "3.0.0-beta.1", "beta", &["26.5"]),
            one("v2", "2.0.0", "release", &[GAME]),
            older,
        ]
    };
    json!({ "game": GAME, "versions": all })
}

/// Changes that the real PC only accepts with the server stopped.
fn needs_stop(request: &Request) -> bool {
    matches!(
        request,
        Request::Install { server: 1, .. }
            | Request::UpdateContent { server: 1, .. }
            | Request::EnableContent { server: 1, .. }
            | Request::RemoveContent { server: 1, .. }
            | Request::UseWorld { server: 1, .. }
            | Request::DeleteWorld { server: 1, .. }
            | Request::InstallDatapack { server: 1, .. }
            | Request::RemoveDatapack { server: 1, .. }
            | Request::RenameFile { server: 1, .. }
            | Request::DeleteFile { server: 1, .. }
    )
}

impl Kept {
    fn new() -> Self {
        Self {
            properties: json!({ "motd": "A Minecraft Server", "gamemode": "survival", "difficulty": "easy",
                "pvp": "true", "max-players": "20", "white-list": "false", "level-name": "world",
                "view-distance": "10", "server-port": "25565", "some-new-setting": "true" }),
            rules: json!({ "keep_inventory": false, "advance_time": true, "random_tick_speed": 3, "mod:rule": 5 }),
            startup: json!({ "ramMb": 2048, "preset": "none", "cpuCores": null, "reserveRam": false,
                "autoStart": false, "restartOnCrash": true, "sleepAfter": 0, "hasCustom": false,
                "totalMb": 16384, "cores": 8 }),
            tasks: vec![],
            content: vec![
                installed("EssentialsX-2.21.jar", Some("Plugin-4"), Some("EssentialsX"), 3_400_000),
                installed("Geyser-Spigot.jar", Some("Plugin-3"), Some("Geyser"), 21_000_000),
                installed("LuckPerms-Bukkit-5.4.jar", Some("Plugin-6"), Some("LuckPerms"), 1_500_000),
                installed("A-plugin-added-by-hand-with-a-name-that-is-far-too-long-for-any-phone-screen-1.0.0-SNAPSHOT-all.jar", None, None, 800_000),
            ],
            worlds: vec![
                json!({ "name": "world", "active": true, "sizeBytes": 734_003_200u64, "modified": 1_798_000_000_000u64, "version": GAME }),
                json!({ "name": "creative", "active": false, "sizeBytes": 52_000_000, "modified": 1_790_000_000_000u64, "version": "1.21.4" }),
                json!({ "name": "An_imported_adventure_map_with_an_extremely_long_folder_name_and_no_spaces", "active": false, "sizeBytes": 9_000_000, "modified": null, "version": null }),
            ],
            packs: vec![
                ("world".to_string(), json!({ "fileName": "terralith.zip", "sizeBytes": 2_100_000, "valid": true, "title": "Terralith", "projectId": "Datapack-4" })),
                ("world".to_string(), json!({ "fileName": "broken-pack.zip", "sizeBytes": 12_000, "valid": false, "title": null, "projectId": null })),
            ],
            files: files(),
            carried: ["Lucía_07", "Troll"]
                .iter()
                .map(|name| (name.to_string(), carried()))
                .collect(),
            made: vec![],
        }
    }
    fn files(&mut self, request: &Request) -> Option<Result<Value, String>> {
        Some(Ok(match request {
            Request::Files { folder, .. } => {
                let mut entries: Vec<(bool, String, Value)> = self
                    .files
                    .iter()
                    .filter_map(|(path, text)| {
                        let (of, name) = path.rsplit_once('/').unwrap_or(("", path));
                        let size = text.as_ref().map_or(0, String::len);
                        let reach = if text.is_some() { reach(path) } else { "name" };
                        let removable = !path.starts_with("libraries")
                            && path != "server.properties"
                            && path != "eula.txt";
                        (of == folder).then(|| {
                            let entry = json!({ "name": name, "isDir": text.is_none(), "sizeBytes": size,
                                "modified": 1_798_000_000_000u64, "reach": reach, "removable": removable });
                            (text.is_some(), name.to_lowercase(), entry)
                        })
                    })
                    .collect();
                entries.sort_by_key(|(file, name, _)| (*file, name.clone()));
                // The world has more than what is sent.
                let total = if folder == "world" {
                    1500
                } else {
                    entries.len()
                };
                let entries: Vec<Value> = entries.into_iter().map(|(.., entry)| entry).collect();
                json!({ "entries": entries, "total": total })
            }
            Request::ReadFile { path, .. } => {
                let text = self.files.get(path).cloned().flatten().unwrap_or_default();
                json!({ "text": text, "revision": revision(&text), "editable": reach(path) == "write" })
            }
            Request::WriteFile {
                path,
                text,
                revision: seen,
                ..
            } => {
                let now = self.files.get(path).cloned().flatten().unwrap_or_default();
                if *seen != revision(&now) {
                    return Some(Err(
                        "This file changed after you opened it. Open it again before saving."
                            .into(),
                    ));
                }
                self.files.insert(path.clone(), Some(text.clone()));
                json!(revision(text))
            }
            Request::CreateFile {
                folder,
                name,
                is_folder,
                ..
            } => {
                let path = within(folder, name);
                if !is_folder && reach(&path) != "write" {
                    return Some(Err("This file can only be changed on the PC.".into()));
                }
                self.files.insert(path, (!is_folder).then(String::new));
                json!(true)
            }
            Request::RenameFile { path, name, .. } => {
                let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
                let new = within(folder, name);
                if reach(&new) != "write" {
                    return Some(Err("This file can only be changed on the PC.".into()));
                }
                let text = self.files.remove(path).flatten();
                self.files.insert(new, text);
                json!(true)
            }
            Request::DeleteFile { path, .. } => {
                let inside = format!("{path}/");
                self.files
                    .retain(|one, _| one != path && !one.starts_with(&inside));
                json!(true)
            }
            _ => return None,
        }))
    }
    fn people(&mut self, request: &Request, connected: bool) -> Option<Result<Value, String>> {
        Some(Ok(match request {
            Request::Inventory { name, .. } => json!(self.carried.get(name)),
            Request::Looks {
                items,
                enchantments,
                ..
            } => {
                let names = [
                    ("minecraft:diamond_sword", "Espada de diamante"),
                    ("minecraft:stone", "Piedra"),
                    ("minecraft:shulker_box", "Caja de shulker"),
                ];
                let icons = [
                    ("minecraft:diamond_sword", SWORD),
                    ("minecraft:stone", STONE),
                ];
                let magic = [
                    ("minecraft:sharpness", "Filo"),
                    ("minecraft:unbreaking", "Irrompibilidad"),
                ];
                let pick = |all: &[(&str, &str)], wanted: &[String]| -> BTreeMap<String, String> {
                    all.iter()
                        .filter(|(id, _)| wanted.iter().any(|one| one == id))
                        .map(|(id, value)| (id.to_string(), value.to_string()))
                        .collect()
                };
                json!({ "names": pick(&names, items), "icons": pick(&icons, items),
                    "enchantments": pick(&magic, enchantments) })
            }
            Request::TakeItem {
                name, place, slot, ..
            } => {
                if !connected || name != "Lucía_07" {
                    return Some(Err(
                        "The player has to be connected to change what they carry.".into(),
                    ));
                }
                let state = self.carried.get_mut(name)?;
                let list = match place.as_str() {
                    "inventory" => &mut state["inventory"],
                    "ender" => &mut state["enderChest"],
                    worn => {
                        state["equipment"][worn] = Value::Null;
                        return Some(Ok(state.clone()));
                    }
                };
                list.as_array_mut()?.retain(|one| one["slot"] != *slot);
                state.clone()
            }
            _ => return None,
        }))
    }
    fn creation(&mut self, request: &Request) -> Option<Result<Value, String>> {
        Some(Ok(match request {
            Request::Creating => {
                let problem = std::env::var_os("FAKE_NO_BEDROCK").map(|_| {
                    "The official Bedrock server needs macOS 13 or later. On this Mac, create a Paper server and turn on Bedrock players in Friends."
                });
                json!({ "kinds": ["Vanilla", "Paper", "Purpur", "Fabric", "Forge", "NeoForge", "Quilt", "Bedrock"],
                    "bedrockProblem": problem, "totalMb": 16384, "suggestedMb": 4096 })
            }
            Request::GameVersions { kind } if kind == "Bedrock" => json!(["1.26.71.1"]),
            Request::GameVersions { .. } => json!([GAME, "1.21.4", "1.20.1", "not a version"]),
            Request::CreateServer {
                name,
                kind,
                version,
                eula,
                ..
            } => {
                let id = 3 + self.made.len() as i64;
                self.made.push(Made {
                    id,
                    name: name.clone(),
                    kind: kind.clone(),
                    version: version.clone(),
                    since: Instant::now(),
                    eula: *eula,
                    running: *eula,
                    retried: false,
                });
                json!(id)
            }
            Request::InstallServer { server, eula } => {
                let one = self.made.iter_mut().find(|one| one.id == *server)?;
                (one.since, one.retried) = (Instant::now(), true);
                one.eula |= eula;
                one.running = one.eula;
                json!(true)
            }
            Request::Manage { room, key } => {
                let mine = handle(room, read_key(key)?)?;
                json!({ "key": mine, "name": "PC de pruebas" })
            }
            // `FAKE_PACK=<file>`, with its hash beside it in `<file>.sha256`.
            Request::GameFiles { at, .. } => {
                let pack = std::env::var("FAKE_PACK").ok()?;
                let sha256 = std::fs::read_to_string(format!("{pack}.sha256")).ok()?;
                let all = std::fs::read(pack).ok()?;
                let from = all.get(*at as usize..)?;
                let data = STANDARD.encode(&from[..from.len().min(192 * 1024)]);
                json!({ "size": all.len(), "sha256": sha256, "data": data })
            }
            Request::AcceptEula { server } => {
                self.made.iter_mut().find(|one| one.id == *server)?.eula = true;
                json!(true)
            }
            Request::Power { server, action } if *server > 2 => {
                let one = self.made.iter_mut().find(|one| one.id == *server)?;
                one.running = matches!(action, Power::Start | Power::Restart);
                json!(true)
            }
            _ => return None,
        }))
    }
    fn rules(&self) -> Value {
        let all = self.rules.as_object().unwrap().iter();
        let rules: Vec<_> = all
            .map(|(id, value)| json!({ "id": id, "value": value }))
            .collect();
        json!({ "world": "world", "created": true, "rules": rules })
    }
    fn content(&mut self, request: &Request) -> Option<Result<Value, String>> {
        let file = |one: &Value| one["fileName"].as_str().unwrap_or_default().to_string();
        Some(Ok(match request {
            Request::Content { .. } => {
                json!({ "installed": self.content, "icons": {
                    "Plugin-3": "/icon-192.png",
                    "Plugin-4": "https://cdn.modrinth.com/data/none/icon.png"
                } })
            }
            Request::ContentUpdates { .. } => self
                .content
                .iter()
                .filter(|one| one["versionId"] == "v1")
                .take(2)
                .map(|one| json!({ "fileName": one["fileName"], "versionNumber": "2.0.0" }))
                .collect(),
            Request::Search {
                kind,
                query,
                offset,
                ..
            } => found(*kind, query, *offset),
            Request::Versions { project, .. } => versions(project),
            Request::Install {
                project, version, ..
            } => {
                if project == "mal" {
                    return Some(Err(NO_VERSION.into()));
                }
                let name = format!("{project}.jar");
                self.content.retain(|one| one["projectId"] != **project);
                let mut one = installed(&name, Some(project), Some(project), 1_000_000);
                one["versionId"] = json!(version.as_deref().unwrap_or("v2"));
                self.content.push(one);
                json!([name])
            }
            Request::UpdateContent { files, .. } => {
                for one in &mut self.content {
                    if files.contains(&file(one)) {
                        one["versionId"] = json!("v2");
                    }
                }
                json!(files.len())
            }
            Request::EnableContent { file: name, on, .. } => {
                if let Some(one) = self.content.iter_mut().find(|one| file(one) == *name) {
                    let base = name.trim_end_matches(".disabled");
                    one["fileName"] = json!(if *on {
                        base.to_string()
                    } else {
                        format!("{base}.disabled")
                    });
                    one["enabled"] = json!(on);
                }
                json!(true)
            }
            Request::RemoveContent { file: name, .. } => {
                self.content.retain(|one| file(one) != *name);
                json!(true)
            }
            Request::Worlds { .. } => json!(self.worlds),
            Request::UseWorld { world, .. } => {
                for one in &mut self.worlds {
                    one["active"] = json!(one["name"] == **world);
                }
                json!(true)
            }
            Request::DeleteWorld { world, .. } => {
                self.worlds.retain(|one| one["name"] != **world);
                self.packs.retain(|(of, _)| of != world);
                json!(true)
            }
            Request::Datapacks { world, .. } => self
                .packs
                .iter()
                .filter(|(of, _)| of == world)
                .map(|(_, pack)| pack.clone())
                .collect(),
            Request::InstallDatapack { world, project, .. } => {
                if project == "mal" {
                    return Some(Err(NO_VERSION.into()));
                }
                let pack = json!({ "fileName": format!("{project}.zip"), "sizeBytes": 500_000,
                    "valid": true, "title": project, "projectId": project });
                self.packs
                    .retain(|(of, one)| of != world || one["projectId"] != **project);
                self.packs.push((world.clone(), pack));
                json!(true)
            }
            Request::RemoveDatapack {
                world, file: name, ..
            } => {
                self.packs
                    .retain(|(of, one)| of != world || file(one) != *name);
                json!(true)
            }
            _ => return None,
        }))
    }
    fn act(&mut self, request: &Request) -> Option<Value> {
        let put = |into: &mut Value, changes: Value| {
            for (key, value) in changes.as_object().unwrap() {
                if key != "sleepTexts" {
                    into[key] = value.clone();
                }
            }
        };
        Some(match request {
            Request::Properties { .. } => self.properties.clone(),
            Request::SaveProperties { changes, .. } => {
                put(&mut self.properties, json!(changes));
                json!(true)
            }
            Request::Gamerules { .. } => self.rules(),
            Request::SaveGamerules { changes, .. } => {
                put(&mut self.rules, json!(changes));
                self.rules()
            }
            Request::Startup { .. } => self.startup.clone(),
            Request::SaveStartup { startup, .. } => {
                put(&mut self.startup, json!(startup));
                json!(true)
            }
            Request::Tasks { .. } => json!(self.tasks),
            Request::SaveTask { id, plan, .. } => {
                match id {
                    Some(id) => {
                        self.tasks.iter_mut().find(|t| t["id"] == *id)?["plan"] = plan.clone()
                    }
                    None => self.tasks.push(
                        json!({ "id": self.tasks.len() + 1, "serverId": 1, "plan": plan,
                        "since": 1798000000, "lastRun": null, "lastError": null }),
                    ),
                }
                json!(true)
            }
            Request::DeleteTask { id, .. } => {
                self.tasks.retain(|t| t["id"] != *id);
                json!(true)
            }
            _ => return None,
        })
    }
}

fn servers(running: bool, made: &[Made]) -> Value {
    let on = |a: Value, b: Value| if running { a } else { b };
    let mut all = json!([{
        "id": 1, "name": "Supervivencia", "kind": "Paper", "version": "26.4.1",
        "installed": true, "eula": true, "running": running, "ready": running, "busy": false,
        "players": on(json!(["Lucía_07", ".Bedrock Marc"]), json!([])), "maxPlayers": 20,
        "startedAt": on(json!(fogat_protocol::keys::now() - 7300), Value::Null), "crashedAt": null,
        "address": "survival.xero.lol", "cpu": on(json!(12), Value::Null),
        "memoryMb": on(json!(2310), Value::Null), "memoryLimitMb": on(json!(4096), Value::Null)
    }, {
        "id": 2, "name": "A server with a name that is quite long for the screen", "kind": "Bedrock",
        "version": "1.26.71.1", "installed": true, "eula": true, "running": false, "ready": false,
        "busy": false, "players": [], "maxPlayers": 10, "startedAt": null, "crashedAt": 1798000000,
        "address": null, "cpu": null, "memoryMb": null, "memoryLimitMb": null
    }]);
    if let Some(all) = all.as_array_mut() {
        if std::env::var_os("FAKE_EMPTY").is_some() {
            all.clear();
        }
        all.extend(made.iter().map(Made::summary));
    }
    all
}

impl Pc {
    fn made(&self) -> Vec<Made> {
        let kept = self.kept.lock().unwrap();
        kept.as_ref()
            .map_or_else(Vec::new, |kept| kept.made.clone())
    }
    fn line(&self, text: &str) -> Value {
        json!({ "seq": self.seq.fetch_add(1, SeqCst), "run": 1, "text": text })
    }
}

struct Shared(Arc<Pc>);

impl Host for Shared {
    fn pc_name(&self) -> String {
        std::env::args().nth(2).unwrap_or("PC de pruebas".into())
    }
    fn run(&self, _: By, request: Request) -> Doing<Result<Value, String>> {
        println!("ran {}", serde_json::to_string(&request).unwrap());
        let pc = self.0.clone();
        if needs_stop(&request) && !pc.off.load(SeqCst) {
            return Box::pin(async { Err("Stop the server before making this change.".into()) });
        }
        let mut kept = pc.kept.lock().unwrap();
        let state = kept.get_or_insert_with(Kept::new);
        if let Some(done) = state.content(&request) {
            // Modrinth takes a while: long enough to see it waiting.
            let wait = match request {
                Request::ContentUpdates { .. }
                | Request::Install { .. }
                | Request::UpdateContent { .. }
                | Request::InstallDatapack { .. } => 1500,
                _ => 250,
            };
            return Box::pin(async move {
                tokio::time::sleep(Duration::from_millis(wait)).await;
                done
            });
        }
        let connected = !pc.off.load(SeqCst);
        let more = state
            .files(&request)
            .or_else(|| state.people(&request, connected))
            .or_else(|| state.creation(&request));
        if let Some(done) = more {
            // Pictures take longer: what is carried is seen before them.
            let wait = match request {
                Request::Looks { .. } => 1500,
                _ => 250,
            };
            return Box::pin(async move {
                tokio::time::sleep(Duration::from_millis(wait)).await;
                done
            });
        }
        if let Some(done) = state.act(&request) {
            return Box::pin(async move { Ok(done) });
        }
        drop(kept);
        Box::pin(async move {
            Ok(match request {
                Request::Servers => servers(!pc.off.load(SeqCst), &pc.made()),
                Request::Usage { .. } => (0..60)
                    .map(|i| json!({ "at": i, "cpu": 10 + (i * 7) % 23, "memoryMb": 2000 + i * 9 }))
                    .collect(),
                Request::Players { .. } => json!({ "whitelist": true, "bedrock": false, "players": [
                    { "name": "Lucía_07", "online": true, "op": true, "whitelisted": true, "banned": false, "lastSeen": null, "playedMinutes": 754 },
                    { "name": ".Marc", "online": true, "op": false, "whitelisted": false, "banned": false, "lastSeen": null, "playedMinutes": 12 },
                    { "name": "Troll", "online": false, "op": false, "whitelisted": false, "banned": true, "lastSeen": 1798000000000u64, "playedMinutes": 3 }
                ] }),
                Request::Backups { .. } => json!([
                    { "fileName": "backup-20261225-101500-manual.zip", "kind": "manual", "sizeBytes": 734003200u64, "createdAt": "2026-12-25T10:15:00Z", "locked": true },
                    { "fileName": "backup-20261224-101500-scheduled.zip", "kind": "scheduled", "sizeBytes": 700000000u64, "createdAt": "2026-12-24T10:15:00Z" }
                ]),
                Request::Console { .. } => [
                    "[10:15:01 INFO]: Starting minecraft server version 26.4.1",
                    "[10:15:03 WARN]: Can't keep up! Is the server overloaded? Running 2091ms or 41 ticks behind",
                    "[10:15:04 INFO]: [Geyser-Spigot] Started Geyser on UDP port 19132",
                    "[10:15:05 ERROR]: Could not load 'plugins/Old.jar'",
                    "java.lang.IllegalStateException: too old",
                    "\tat org.bukkit.Something.load(Something.java:12)",
                    "[10:15:06 INFO]: Done (8.123s)! For help, type \"help\"",
                    "[10:16:10 INFO]: Lucia_07 joined the game",
                    "[10:16:20 INFO]: <Lucia_07> hi everyone",
                ]
                .iter()
                .map(|t| pc.line(t))
                .collect(),
                Request::Power { action, .. } => {
                    tokio::time::sleep(Duration::from_millis(600)).await;
                    pc.off.store(matches!(action, Power::Stop | Power::Kill), SeqCst);
                    json!(true)
                }
                Request::Player { name, .. } if name == "mal" => {
                    return Err("\"mal\" is not a valid player name (3-16 characters: letters, numbers or _).".into())
                }
                Request::Notices { to } => {
                    *pc.push.lock().unwrap() = Some(json!(to));
                    json!(true)
                }
                _ => json!(true),
            })
        })
    }
    fn asking(&self, who: Vec<Asking>) {
        if let Some(who) = who.last() {
            println!("asking {} {}", who.number.replace(' ', ""), who.name);
        }
    }
    fn add(&self, name: String, key: String, role: Role) -> Result<Device, String> {
        let device = Device {
            id: 1,
            name,
            key,
            role,
            notices: None,
        };
        *self.0.phone.lock().unwrap() = Some(device.clone());
        Ok(device)
    }
    fn seen(&self, _: i64) {
        println!("seen");
    }
    fn add_guest_device(
        &self,
        guest: &AskingGuest,
        label: String,
        key: String,
    ) -> Result<GuestDevice, String> {
        println!("added {} on {label}", guest.name);
        let mut all = self.0.guest_devices.lock().unwrap();
        let device = GuestDevice {
            id: all.len() as i64 + 1,
            person: guest.person.clone(),
            name: guest.name.clone(),
            key,
        };
        all.push(device.clone());
        Ok(device)
    }
    fn guest_seen(&self, _: i64) {}
    fn use_link(&self, who: &AskingGuest, link: &str) -> Result<bool, String> {
        let taken = self.0.link.lock().unwrap().take_if(|l| l.0 == link);
        let Some((_, grants, remote)) = taken else {
            println!("link refused");
            return Ok(false);
        };
        println!("link used by {}", who.name);
        let devices = self.0.guest_devices.lock().unwrap().clone();
        remote.set_guests(vec![guest(&format!("{} {grants}", who.person))], devices);
        Ok(true)
    }
}

/// `<person> <server>:<permission>,<permission> …`
fn guest(text: &str) -> Guest {
    let mut words = text.split_whitespace();
    let person = words.next().unwrap().to_string();
    let grant = |word: &str| {
        let (server, may) = word.split_once(':').unwrap();
        let may = may.split(',').filter(|m| !m.is_empty());
        Grant {
            server: server.parse().unwrap(),
            may: may
                .map(|m| serde_json::from_value(json!(m)).unwrap())
                .collect(),
            until: None,
        }
    };
    let grants = words.map(grant).collect();
    Guest { person, grants }
}

fn answer(remote: &Remote, role: Option<Role>) -> bool {
    let last = remote.asking().pop();
    last.is_some_and(|who| remote.decide(who.id, role))
}

/// The servers of the phone that lets this one in are handled from here.
struct Seen;

impl Heard for Seen {
    fn changed(&self) {
        println!("far changed");
    }
    fn console(&self, _: i64, server: i64, lines: Vec<Value>) {
        println!(
            "far console of {server}: {} lines {}",
            lines.len(),
            json!(lines)
        );
    }
    fn welcome(&self, _: i64) {
        println!("far welcome");
    }
    fn removed(&self, _: i64) -> bool {
        println!("far removed");
        true
    }
    fn is_looking(&self) -> bool {
        true
    }
}

static FAR: OnceLock<Far> = OnceLock::new();

/// Its own public key, with which it will show up at the other one.
fn handle(room: &str, key: [u8; 32]) -> Option<String> {
    let pair = noise::new_pair().ok()?;
    let room = room.to_string();
    let on = Handle::current();
    std::thread::spawn(move || {
        // The other one has to write down the key first.
        std::thread::sleep(Duration::from_secs(2));
        let site = std::env::args().nth(1).unwrap_or_default();
        let far = FAR.get_or_init(|| Far::new(Arc::new(Seen), &site));
        far.set_places(&on, &pair.private, vec![Place { id: 1, room, key }]);
    });
    Some(write_key(&pair.public))
}

async fn visit(
    site: &str,
    link: &str,
    remote: &Remote,
    pc: &Pc,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let invite = Invite::read(link).ok_or("not a link")?;
    let mine = noise::new_pair().map_err(|_| "no key")?.private;
    let place = Place {
        id: 0,
        room: invite.room,
        key: invite.pc,
    };
    let mut talk = Talk::dial(site, &mine, &place, Some(&invite.code), "Pretend phone").await?;
    println!("number {}", talk.number());
    let (room, key) = remote.address().ok_or("no keys")?;
    loop {
        match talk.next().await? {
            Down::Welcome { .. } => {
                let (room, key) = (room.clone(), key.clone());
                let request = Request::Manage { room, key };
                talk.tell(&Up::Ask { id: 1, request }).await?;
            }
            Down::Answer { id: 1, ok, value } => {
                let key = value["key"].as_str().ok_or(format!("{ok} {value}"))?;
                let device = Device {
                    id: 1,
                    name: value["name"].to_string(),
                    key: key.to_string(),
                    role: Role::Admin,
                    notices: None,
                };
                *pc.phone.lock().unwrap() = Some(device.clone());
                remote.set_devices(vec![device]);
                return Ok(());
            }
            Down::Refused | Down::Removed => return Err("refused".into()),
            _ => {}
        }
    }
}

#[tokio::main]
async fn main() {
    let site = std::env::args().nth(1).expect("which relay?");
    let pc = Arc::new(Pc::default());
    let issuer = std::env::args().nth(2).unwrap_or_default();
    let remote = Remote::new(Arc::new(Shared(pc.clone())), &site, &issuer);
    remote.set_keys(Keys::from_text(&Keys::generate().unwrap()).unwrap());
    if let Some((room, key)) = remote.address() {
        println!("address {room} {key}");
    }
    let running = remote.clone();
    tokio::spawn(async move { running.run().await });
    let talking = (remote.clone(), pc.clone());
    tokio::spawn(async move {
        let mut i = 0;
        loop {
            i += 1;
            tokio::time::sleep(Duration::from_millis(500)).await;
            talking
                .0
                .console(1, &[talking.1.line(&format!("[10:17:00 INFO]: Line {i}"))]);
            talking.0.tell_all(&Down::Servers {
                servers: servers(!talking.1.off.load(SeqCst), &talking.1.made()),
            });
        }
    });
    let (tell, mut orders) = tokio::sync::mpsc::unbounded_channel();
    std::thread::spawn(move || {
        for order in std::io::stdin().lock().lines().map_while(Result::ok) {
            let _ = tell.send(order);
        }
    });
    while let Some(order) = orders.recv().await {
        let (what, rest) = order.split_once(' ').unwrap_or((&order, ""));
        match what {
            "invite" => println!("link {}", remote.invite().unwrap()),
            "accept" => println!("decided {}", answer(&remote, Role::from_text(rest))),
            "refuse" => println!("decided {}", answer(&remote, None)),
            "remove" => remote.set_devices(vec![]),
            "role" => {
                let mut device = pc.phone.lock().unwrap().clone().unwrap();
                device.role = Role::from_text(rest).unwrap();
                remote.set_devices(vec![device]);
            }
            "guest" => {
                let devices = pc.guest_devices.lock().unwrap().clone();
                remote.set_guests(vec![guest(rest)], devices);
                println!("guests set");
            }
            "link" => {
                let (secret, grants) = rest.split_once(' ').unwrap();
                let link = (secret.to_string(), grants.to_string(), remote.clone());
                *pc.link.lock().unwrap() = Some(link);
                remote.expect_links(u64::MAX);
                println!("link set");
            }
            "notice" => {
                let notice = Notice {
                    kind: NoticeKind::Crashed,
                    server: "Supervivencia".into(),
                };
                remote.notify(&notice).await;
            }
            // It is a phone with servers: with the link of a real Fogat, it
            // pairs there and lets it handle these.
            "visit" => {
                let (site, remote, pc) = (site.clone(), remote.clone(), pc.clone());
                let link = rest.to_string();
                tokio::spawn(async move {
                    let done = visit(&site, &link, &remote, &pc).await;
                    println!("visited {done:?}");
                });
            }
            // What it knows of the phone that let it in, or something for it.
            "far" => {
                let Some(far) = FAR.get().cloned() else {
                    println!("far nobody");
                    continue;
                };
                let request = serde_json::from_str::<Request>(rest);
                if let (false, Err(why)) = (rest.is_empty(), &request) {
                    println!("far answer {}", json!([false, format!("{why}: {rest}")]));
                    continue;
                }
                tokio::spawn(async move {
                    if let Ok(request) = request {
                        let (ok, value) = match far.ask(1, request).await {
                            Ok(value) => (true, value),
                            Err(why) => (false, why.into()),
                        };
                        println!("far answer {}", json!([ok, value]));
                    } else if let Some(state) = far.state(1) {
                        let count = state.servers.as_array().map_or(0, Vec::len);
                        println!("far {:?} {:?} {count} servers", state.phase, state.role);
                        println!("far state {}", json!(state));
                    }
                });
            }
            _ => break,
        }
    }
    remote.shut_down();
}
