//! A PC with invented servers, to try the phone app without Fogat.
//! `cargo run -p fogat-remote --example fake_pc -- http://127.0.0.1:7490`
//! On its input: `invite`, `accept view|moderate|admin`, `refuse`, `remove`,
//! `role <role>`, `notice`, `quit`.

use fogat_remote::messages::{Down, Notice, NoticeKind, Power, Request, Role};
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

/// What the settings pages change.
#[derive(Clone)]
struct Kept {
    properties: Value,
    rules: Value,
    startup: Value,
    tasks: Vec<Value>,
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
        }
    }
    fn rules(&self) -> Value {
        let all = self.rules.as_object().unwrap().iter();
        let rules: Vec<_> = all
            .map(|(id, value)| json!({ "id": id, "value": value }))
            .collect();
        json!({ "world": "world", "created": true, "rules": rules })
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
        let mut kept = pc.kept.lock().unwrap();
        if let Some(done) = kept.get_or_insert_with(Kept::new).act(&request) {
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
