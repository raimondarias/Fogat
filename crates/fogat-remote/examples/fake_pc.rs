//! A PC with invented servers, to try the phone app without Fogat.
//! `cargo run -p fogat-remote --example fake_pc -- http://127.0.0.1:7490`
//! On its input: `invite`, `accept view|moderate|admin`, `refuse`, `remove`,
//! `role <role>`, `notice`, `quit`.

use fogat_remote::messages::{Down, Kind, Notice, NoticeKind, Power, Request, Role};
use fogat_remote::pc::{Asking, Device, Doing, Host, Keys, Remote};
use serde_json::{json, Value};
use std::io::BufRead;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
struct Pc {
    off: AtomicBool,
    phone: Mutex<Option<Device>>,
    seq: AtomicU64,
    push: Mutex<Option<Value>>,
    kept: Mutex<Option<Kept>>,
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
        }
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

fn servers(running: bool) -> Value {
    let on = |a: Value, b: Value| if running { a } else { b };
    json!([{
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
    }])
}

impl Pc {
    fn line(&self, text: &str) -> Value {
        json!({ "seq": self.seq.fetch_add(1, SeqCst), "run": 1, "text": text })
    }
}

struct Shared(Arc<Pc>);

impl Host for Shared {
    fn pc_name(&self) -> String {
        std::env::args().nth(2).unwrap_or("PC de pruebas".into())
    }
    fn run(&self, _: Device, request: Request) -> Doing<Result<Value, String>> {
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
        if let Some(done) = state.act(&request) {
            return Box::pin(async move { Ok(done) });
        }
        drop(kept);
        Box::pin(async move {
            Ok(match request {
                Request::Servers => servers(!pc.off.load(SeqCst)),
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
}

fn answer(remote: &Remote, role: Option<Role>) -> bool {
    let last = remote.asking().pop();
    last.is_some_and(|who| remote.decide(who.id, role))
}

#[tokio::main]
async fn main() {
    let site = std::env::args().nth(1).expect("which relay?");
    let pc = Arc::new(Pc::default());
    let remote = Remote::new(Arc::new(Shared(pc.clone())), &site);
    remote.set_keys(Keys::from_text(&Keys::generate().unwrap()).unwrap());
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
                servers: servers(!talking.1.off.load(SeqCst)),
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
            "notice" => {
                let notice = Notice {
                    kind: NoticeKind::Crashed,
                    server: "Supervivencia".into(),
                };
                remote.notify(&notice).await;
            }
            _ => break,
        }
    }
    remote.shut_down();
}
