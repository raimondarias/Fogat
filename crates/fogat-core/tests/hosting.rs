//! Moving a server to a panel that is only a folder and a few answers.

use fogat_core::hosting::{Existing, Move, Moved, Panel};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const KEY: &str = "ptlc_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

struct Fake {
    root: PathBuf,
    base: String,
    asked: Mutex<Vec<String>>,
    on: AtomicBool,
    fail_unpacking: AtomicBool,
    /// Uploads that are cut before the next one arrives.
    cuts: AtomicUsize,
    breaks_on_start: AtomicBool,
    /// It was asked to start and has not been looked at yet.
    started: AtomicBool,
    disk: u64,
}

fn fake(disk: u64) -> (tempfile::TempDir, Arc<Fake>) {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let fake = Arc::new(Fake {
        root: dir.path().to_path_buf(),
        base: format!("http://{}", listener.local_addr().unwrap()),
        asked: Mutex::default(),
        on: AtomicBool::new(true),
        fail_unpacking: AtomicBool::new(false),
        cuts: AtomicUsize::new(0),
        breaks_on_start: AtomicBool::new(false),
        started: AtomicBool::new(false),
        disk,
    });
    let shared = Arc::clone(&fake);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let fake = Arc::clone(&shared);
            std::thread::spawn(move || serve(&fake, stream));
        }
    });
    (dir, fake)
}

fn serve(fake: &Fake, mut stream: TcpStream) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut first = String::new();
    if reader.read_line(&mut first).unwrap_or(0) == 0 {
        return;
    }
    let (mut length, mut allowed) = (0, false);
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        let (name, value) = line.split_once(':').unwrap();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.trim().parse().unwrap(),
            "authorization" => allowed = value.trim() == format!("Bearer {KEY}"),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let mut parts = first.split(' ');
    let asked = format!("{} {}", parts.next().unwrap(), parts.next().unwrap());
    // The node knows its own signed address and must not see the key.
    let (code, answer) = if asked.starts_with("POST /node") {
        assert!(!allowed, "the key went to the node");
        let cut = |n: usize| n.checked_sub(1);
        if fake
            .cuts
            .try_update(Ordering::SeqCst, Ordering::SeqCst, cut)
            .is_ok()
        {
            return;
        }
        store(fake, &body);
        (200, Value::Null)
    } else if !allowed {
        (401, json!({}))
    } else {
        answer(
            fake,
            &asked,
            &serde_json::from_slice(&body).unwrap_or_default(),
        )
    };
    fake.asked.lock().unwrap().push(asked);
    let text = if answer.is_null() {
        String::new()
    } else {
        answer.to_string()
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
        text.len()
    );
}

fn store(fake: &Fake, body: &[u8]) {
    let find = |what: &[u8]| body.windows(what.len()).position(|w| w == what).unwrap();
    let head = String::from_utf8_lossy(&body[..find(b"\r\n\r\n")]).into_owned();
    let boundary = head.lines().next().unwrap().to_string();
    let name = head
        .split("filename=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let end = body.len() - format!("\r\n{boundary}--\r\n").len();
    let start = find(b"\r\n\r\n") + 4;
    std::fs::write(fake.root.join("fogat-upload").join(name), &body[start..end]).unwrap();
}

fn answer(fake: &Fake, asked: &str, body: &Value) -> (u16, Value) {
    let rest = asked
        .replace("/api/client", "")
        .replace("/servers/abc123", "~");
    let at = |name: &str| fake.root.join(name.trim_start_matches('/'));
    let texts = |v: &Value| -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().into())
            .collect()
    };
    let server = json!({ "attributes": {
        "identifier": "abc123", "name": "Mine", "egg_name": "Paper", "docker_image": "java:17",
        "limits": { "memory": 4096, "disk": fake.disk },
        "relationships": { "allocations": { "data": [
            { "attributes": { "ip": "10.0.0.1", "ip_alias": "play.example.com", "port": 25570, "is_default": true } }
        ] } }
    } });
    let done = (204, Value::Null);
    match rest.as_str() {
        "GET ?per_page=50&page=1" | "GET /?per_page=50&page=1" => {
            (200, json!({ "data": [server] }))
        }
        "GET ~" => (200, server),
        "GET ~/resources" => {
            let state = if fake.on.load(Ordering::SeqCst) {
                "running"
            } else if fake.started.swap(false, Ordering::SeqCst) {
                "starting"
            } else {
                "offline"
            };
            (
                200,
                json!({ "attributes": { "current_state": state, "resources": { "disk_bytes": 0 } } }),
            )
        }
        "POST ~/power" => {
            let on = body["signal"] == "start" && !fake.breaks_on_start.load(Ordering::SeqCst);
            fake.on.store(on, Ordering::SeqCst);
            fake.started
                .store(body["signal"] == "start", Ordering::SeqCst);
            done
        }
        "GET ~/minecraft-versions/builds?fork=paper&minecraftVersion=1.21.4" => (
            200,
            json!({ "builds": [
            { "id": 9, "experimental": true, "javaVersion": 21 }, { "id": 8, "javaVersion": 21 }
        ] }),
        ),
        "POST ~/minecraft-versions/install" => {
            assert_eq!(body["accept_eula"], false);
            assert_eq!(body["delete_files"], false);
            assert_eq!(body["build"], 8);
            std::fs::write(at("server.jar"), "new").unwrap();
            std::fs::write(at("eula.txt"), "eula=false").unwrap();
            (202, Value::Null)
        }
        "GET ~/minecraft-versions/status" => (
            200,
            json!({ "detected": { "fork": "PAPER", "buildId": "8" } }),
        ),
        "GET ~/startup" => (
            200,
            json!({
                "data": [{ "attributes": {
                    "env_variable": "SERVER_JARFILE", "server_value": "libraries/forge.jar"
                } }],
                "meta": {
                    "raw_startup_command": "./run.sh",
                    "egg_startup_command": "java -jar {{SERVER_JARFILE}}",
                    "docker_images": ["Java 21 Graal", "Java 21 Temurin", "Java 17", "Java 25"]
                }
            }),
        ),
        "GET ~/egg/available" => (
            200,
            json!({ "data": { "eggs": [{ "name": "Minecraft Java", "docker_images": {
                "Java 21 Graal": "java:21g", "Java 21 Temurin": "java:21",
                "Java 17": "java:17", "Java 25": "java:25"
            } }] } }),
        ),
        "PUT ~/startup" => {
            assert_eq!(body["startup"], "java -jar {{SERVER_JARFILE}}");
            done
        }
        "PUT ~/startup/variable" => {
            assert_eq!(body["key"], "SERVER_JARFILE");
            assert_eq!(body["value"], "server.jar");
            done
        }
        "PUT ~/settings/docker-image" => {
            let image = body["docker_image"].as_str().unwrap();
            assert!(["java:21", "java:25"].contains(&image), "{image}");
            done
        }
        "GET ~/files/upload" => (
            200,
            json!({ "attributes": { "url": format!("{}/node?token=t", fake.base) } }),
        ),
        "POST ~/files/create-folder" => {
            std::fs::create_dir(at(body["name"].as_str().unwrap())).unwrap();
            done
        }
        "POST ~/files/delete" => {
            for name in texts(&body["files"]) {
                let path = at(&name);
                let _ = std::fs::remove_dir_all(&path);
                let _ = std::fs::remove_file(&path);
            }
            done
        }
        "POST ~/files/decompress" => {
            if fake.fail_unpacking.load(Ordering::SeqCst) {
                return (500, json!({ "errors": [{ "detail": "disk broke" }] }));
            }
            let root = at(body["root"].as_str().unwrap());
            let file = std::fs::File::open(root.join(body["file"].as_str().unwrap())).unwrap();
            zip::ZipArchive::new(file).unwrap().extract(root).unwrap();
            done
        }
        "PUT ~/files/rename" => {
            for one in body["files"].as_array().unwrap() {
                let (from, to) = (
                    at(one["from"].as_str().unwrap()),
                    at(one["to"].as_str().unwrap()),
                );
                assert!(!to.exists(), "{to:?} is there");
                std::fs::rename(from, to).unwrap();
            }
            done
        }
        list if list.starts_with("GET ~/files/list?directory=") => {
            let folder = list.split('=').nth(1).unwrap().replace("%2F", "/");
            let names: Vec<Value> = std::fs::read_dir(at(&folder))
                .unwrap()
                .map(|e| json!({ "attributes": { "name": e.unwrap().file_name().to_string_lossy() } }))
                .collect();
            (200, json!({ "data": names }))
        }
        other => panic!("not expected: {other}"),
    }
}

fn put(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join(name)).unwrap_or_else(|_| panic!("{name} is missing"))
}

/// A server on this PC and what the hosting had.
fn both(fake: &Fake) -> tempfile::TempDir {
    let here = tempfile::tempdir().unwrap();
    let dir = here.path();
    put(dir, "world/level.dat", "my world");
    put(dir, "world/session.lock", "x");
    put(
        dir,
        "plugins/Geyser-Spigot/config.yml",
        "bedrock:\n  port: 19132\n  clone-remote-port: true\n",
    );
    put(
        dir,
        "server.properties",
        "server-port=25565\nserver-ip=192.168.1.2\nmotd=Hello\n",
    );
    put(dir, "eula.txt", "eula=true");
    put(dir, "server.jar", "old jar");
    put(dir, "backups/a.zip", "backup");
    put(dir, "logs/latest.log", "log");
    put(&fake.root, "world/level.dat", "their world");
    put(&fake.root, "server.jar", "their jar");
    put(&fake.root, "before-fogat-1/world/level.dat", "older");
    here
}

type Sent = (Result<Moved, String>, Vec<String>);

fn send(fake: &Fake, dir: &Path, cancel: bool) -> Sent {
    send_and(fake, dir, cancel, Existing::Keep)
}

fn send_and(fake: &Fake, dir: &Path, cancel: bool, existing: Existing) -> Sent {
    send_what(
        fake,
        cancel,
        &Move {
            dir,
            kind: "Paper",
            version: "1.21.4",
            now: 1_735_000_000,
            existing,
        },
    )
}

fn send_what(fake: &Fake, cancel: bool, what: &Move<'_>) -> Sent {
    let mut told = Vec::new();
    let result = Panel::at(&fake.base, KEY)
        .unwrap()
        .receive(
            "abc123",
            what,
            &Arc::new(AtomicBool::new(cancel)),
            &mut |m| told.push(m),
        )
        .map_err(|e| e.to_string());
    (result, told)
}

fn untouched(fake: &Fake) {
    assert_eq!(read(&fake.root, "world/level.dat"), "their world");
    assert_eq!(read(&fake.root, "server.jar"), "their jar");
    assert!(!fake.root.join("fogat-upload").exists());
}

#[test]
fn the_server_moves_and_nothing_is_lost() {
    let (_keep, fake) = fake(0);
    let here = both(&fake);
    let (moved, told) = send(&fake, here.path(), false);
    let moved = moved.unwrap();
    assert_eq!(moved.server.address, "play.example.com:25570");
    assert!(moved.open);
    let there = &fake.root;
    assert_eq!(read(there, "world/level.dat"), "my world");
    assert_eq!(read(there, "server.jar"), "new");
    assert_eq!(read(there, "eula.txt"), "eula=true");
    let settings = read(there, "server.properties");
    assert!(settings.contains("server-port=25570") && settings.contains("motd=Hello"));
    assert!(!settings.contains("192.168"));
    let geyser = read(there, "plugins/Geyser-Spigot/config.yml");
    assert!(geyser.contains("port: 25570") && geyser.contains("clone-remote-port: false"));
    for left in ["fogat-upload", "logs", "backups", "world/session.lock"] {
        assert!(!there.join(left).exists(), "{left}");
    }
    let kept = moved.kept.unwrap();
    assert_eq!(
        read(there, &format!("{kept}/world/level.dat")),
        "their world"
    );
    assert_eq!(read(there, "before-fogat-1/world/level.dat"), "older");
    assert!(fake.on.load(Ordering::SeqCst));
    assert!(told.iter().any(|m| m.ends_with("100%")));
    // And the one here is as it was.
    assert_eq!(read(here.path(), "world/level.dat"), "my world");
    assert_eq!(read(here.path(), "server.jar"), "old jar");
    assert!(read(here.path(), "server.properties").contains("server-port=25565"));
    assert!(!here.path().join(".fogat").exists());
}

#[test]
fn what_it_had_is_deleted_only_when_asked() {
    let (_keep, fake) = fake(0);
    let here = both(&fake);
    let panel = Panel::at(&fake.base, KEY).unwrap();
    let there = panel.contents("abc123").unwrap();
    assert_eq!(there.names, ["server.jar", "world"]);
    assert!(there.on);
    // Not before the new one is in its place.
    fake.fail_unpacking.store(true, Ordering::SeqCst);
    assert!(send_and(&fake, here.path(), false, Existing::Erase)
        .0
        .is_err());
    untouched(&fake);
    fake.fail_unpacking.store(false, Ordering::SeqCst);
    let (moved, _) = send_and(&fake, here.path(), false, Existing::Erase);
    assert_eq!(moved.unwrap().kept, None);
    assert_eq!(read(&fake.root, "world/level.dat"), "my world");
    let aside: Vec<_> = std::fs::read_dir(&fake.root)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("before-fogat-"))
        .collect();
    // What an earlier move put aside is not part of it.
    assert_eq!(aside, ["before-fogat-1"]);
}

#[test]
fn replacing_changes_the_same_names_and_whole_worlds() {
    let (_keep, fake) = fake(0);
    let here = both(&fake);
    let there = &fake.root;
    put(there, "world/region/r.9.9.mca", "their land");
    put(there, "plugins/Other/config.yml", "theirs");
    put(there, "server.properties", "motd=Theirs");
    put(there, "notes.txt", "stays");
    let (moved, _) = send_and(&fake, here.path(), false, Existing::Replace);
    assert_eq!(moved.unwrap().kept, None);
    assert_eq!(read(there, "world/level.dat"), "my world");
    assert!(!there.join("world/region/r.9.9.mca").exists());
    assert!(read(there, "server.properties").contains("motd=Hello"));
    assert_eq!(read(there, "plugins/Other/config.yml"), "theirs");
    assert_eq!(read(there, "notes.txt"), "stays");
    assert_eq!(read(there, "eula.txt"), "eula=true");
    assert!(read(there, "plugins/Geyser-Spigot/config.yml").contains("port: 25570"));
    assert!(!there.join("fogat-upload").exists());
}

#[test]
fn a_failure_or_a_cancel_leaves_the_hosting_as_it_was() {
    let (_keep, fake) = fake(0);
    let here = both(&fake);
    fake.fail_unpacking.store(true, Ordering::SeqCst);
    let (result, _) = send(&fake, here.path(), false);
    assert!(result.unwrap_err().contains("disk broke"));
    untouched(&fake);
    let (result, _) = send(&fake, here.path(), true);
    assert!(result.unwrap_err().starts_with("Cancelled"));
    untouched(&fake);
}

#[test]
fn a_cut_upload_is_sent_again() {
    let (_keep, fake) = fake(0);
    let here = both(&fake);
    fake.cuts.store(1, Ordering::SeqCst);
    let (moved, _) = send(&fake, here.path(), false);
    assert!(moved.unwrap().open);
    assert_eq!(read(&fake.root, "world/level.dat"), "my world");
}

#[test]
fn what_it_had_stays_if_the_new_one_does_not_open() {
    let (_keep, fake) = fake(0);
    let here = both(&fake);
    fake.breaks_on_start.store(true, Ordering::SeqCst);
    let (moved, _) = send_and(&fake, here.path(), false, Existing::Erase);
    let moved = moved.unwrap();
    assert!(!moved.open);
    let kept = moved.kept.unwrap();
    let theirs = read(&fake.root, &format!("{kept}/world/level.dat"));
    assert_eq!(theirs, "their world");
}

#[test]
fn without_room_nothing_is_asked_to_change() {
    let (_keep, fake) = fake(100);
    let here = both(&fake);
    let (result, _) = send(&fake, here.path(), false);
    assert!(result.unwrap_err().contains("does not fit"));
    assert!(fake
        .asked
        .lock()
        .unwrap()
        .iter()
        .all(|a| a.starts_with("GET")));
    untouched(&fake);
}

#[test]
fn keys_and_servers() {
    let (_keep, fake) = fake(0);
    let list = Panel::at(&fake.base, KEY).unwrap().servers().unwrap();
    assert_eq!((list[0].id.as_str(), list[0].memory_mb), ("abc123", 4096));
    let other = Panel::at(&fake.base, &KEY.replace('a', "b")).unwrap();
    assert!(other
        .servers()
        .unwrap_err()
        .to_string()
        .contains("does not accept"));
    assert!(Panel::new("short").is_err());
    assert!(Panel::new("ptlc_with a space in the middle").is_err());
}

/// Downloads the real one twice: for this PC and for the hosting.
#[test]
#[ignore = "uses the network"]
fn soulshale_takes_its_own_program() {
    use fogat_core::soulshale;
    let here = tempfile::tempdir().unwrap();
    let dir = here.path();
    let version = soulshale::versions().unwrap().remove(0);
    let program = soulshale::install(dir, &version, &mut |_| {}).unwrap();
    put(dir, "world/level.dat", "my world");
    put(dir, "plugins/wasm/plugin.toml", "of this PC");
    put(dir, "plugins/wasm/libsoulshale_wasm.dylib", "of this PC");
    put(dir, "plugins/wasm/permissions.toml", "mine");
    put(dir, "plugins/soulshale-voice/config.toml", "port = 27957\n");
    for existing in [Existing::Keep, Existing::Replace] {
        let (_keep, fake) = fake(0);
        put(&fake.root, "world/level.dat", "their world");
        put(&fake.root, "server.jar", "their jar");
        let what = Move {
            dir,
            kind: soulshale::KIND,
            version: &version,
            now: 1_735_000_000,
            existing,
        };
        let moved = send_what(&fake, false, &what).0.unwrap();
        assert!(moved.open);
        let there = &fake.root;
        let jar = std::fs::read(there.join("server.jar")).unwrap();
        assert!(jar.starts_with(b"PK") && jar.len() > 10_000_000);
        assert_eq!(read(there, "world/level.dat"), "my world");
        assert_eq!(read(there, "plugins/wasm/permissions.toml"), "mine");
        assert_eq!(
            read(there, "plugins/soulshale-voice/config.toml"),
            "port = -1\n"
        );
        assert!(there.join("soulshale.toml").exists());
        for left in [
            program.as_str(),
            "plugins/wasm/plugin.toml",
            "plugins/wasm/libsoulshale_wasm.dylib",
            "fogat-upload",
        ] {
            assert!(!there.join(left).exists(), "{left}");
        }
        let asked = fake.asked.lock().unwrap().join("\n");
        assert!(asked.contains("/startup/variable") && !asked.contains("minecraft-versions"));
    }
    assert!(dir.join(program).is_file() && !dir.join("server.jar").exists());
}
