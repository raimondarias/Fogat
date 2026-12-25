//! Servers that rest while nobody plays. Fogat takes their port, answers like
//! Minecraft would and says when someone wants to come in.
//!
//! Only the first messages of the game are understood, the ones that have not
//! changed since 1.7: what the server list asks and the name of who joins.

use crate::players::{self, PlayerList};
use crate::{message_text, properties, CoreError};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// Longest text that the game sends in these messages, and some room.
const MAX_PACKET: usize = 4096;
/// An answer of the server list carries the icon of the server.
const MAX_ANSWER: usize = 256 * 1024;
const PATIENCE: Duration = Duration::from_secs(5);
/// At the same time. The rest are dropped: nobody needs more to wake it up.
const MAX_VISITORS: usize = 24;

/// What players read, in the language of the person who set it up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SleepTexts {
    /// In the server list.
    pub list: String,
    /// To whoever wakes it up.
    pub waking: String,
    /// To whoever is not allowed in.
    pub denied: String,
}

impl Default for SleepTexts {
    fn default() -> Self {
        Self {
            list: "Asleep. Join to wake it up.".into(),
            waking: "The server is waking up. Join again in a minute.".into(),
            denied: "You are not allowed on this server.".into(),
        }
    }
}

type OnWake = Arc<dyn Fn(i64) + Send + Sync>;

struct Sleeper {
    port: u16,
    leave: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

/// The servers that are asleep now.
pub struct Sleepers {
    all: Mutex<HashMap<i64, Sleeper>>,
    on_wake: OnWake,
}

impl Sleepers {
    /// `on_wake` is called once per sleep, from a thread of its own.
    pub fn new(on_wake: OnWake) -> Self {
        Self {
            all: Mutex::default(),
            on_wake,
        }
    }

    /// Takes the port of a stopped server until `rouse`.
    pub fn lay_down(&self, id: i64, dir: &Path, texts: SleepTexts) -> Result<(), CoreError> {
        self.rouse(id);
        let port = properties::server_port(dir);
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))
            .and_then(|l| l.set_nonblocking(true).map(|()| l))
            .map_err(|err| {
                CoreError::message(format!("The server could not be put to sleep: {err}"))
            })?;
        let leave = Arc::new(AtomicBool::new(false));
        let room = Arc::new(Room {
            id,
            dir: dir.to_path_buf(),
            texts,
            on_wake: Arc::clone(&self.on_wake),
            woken: AtomicBool::new(false),
            visitors: AtomicUsize::new(0),
        });
        let gone = Arc::clone(&leave);
        let thread = std::thread::spawn(move || keep_door(&listener, &room, &gone));
        if let Ok(mut all) = self.all.lock() {
            all.insert(
                id,
                Sleeper {
                    port,
                    leave,
                    thread,
                },
            );
        }
        Ok(())
    }

    /// Gives the port back. Returns whether it was asleep.
    pub fn rouse(&self, id: i64) -> bool {
        let sleeper = self.all.lock().ok().and_then(|mut all| all.remove(&id));
        let Some(sleeper) = sleeper else {
            return false;
        };
        sleeper.leave.store(true, Ordering::SeqCst);
        // Until it ends, the port is not free.
        let _ = sleeper.thread.join();
        true
    }

    pub fn ids(&self) -> Vec<i64> {
        self.all
            .lock()
            .map(|all| all.keys().copied().collect())
            .unwrap_or_default()
    }

    pub fn is_asleep(&self, id: i64) -> bool {
        self.port(id).is_some()
    }

    pub fn port(&self, id: i64) -> Option<u16> {
        self.all.lock().ok()?.get(&id).map(|s| s.port)
    }
}

struct Room {
    id: i64,
    dir: PathBuf,
    texts: SleepTexts,
    on_wake: OnWake,
    woken: AtomicBool,
    visitors: AtomicUsize,
}

fn keep_door(listener: &TcpListener, room: &Arc<Room>, leave: &AtomicBool) {
    while !leave.load(Ordering::SeqCst) {
        let Ok((visitor, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        if room.visitors.fetch_add(1, Ordering::SeqCst) >= MAX_VISITORS {
            room.visitors.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let room = Arc::clone(room);
        std::thread::spawn(move || {
            let _ = attend(visitor, &room);
            room.visitors.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

fn attend(mut visitor: TcpStream, room: &Room) -> std::io::Result<()> {
    visitor.set_nonblocking(false)?;
    visitor.set_read_timeout(Some(PATIENCE))?;
    visitor.set_write_timeout(Some(PATIENCE))?;
    let hello = read_packet(&mut visitor, MAX_PACKET)?;
    let mut rest = hello.as_slice();
    if take_number(&mut rest)? != 0 {
        return Err(strange());
    }
    let protocol = take_number(&mut rest)?;
    take_text(&mut rest, 1024)?;
    take_bytes(&mut rest, 2)?;
    match take_number(&mut rest)? {
        1 => {
            // The question and, after the answer, a number that is sent back.
            read_packet(&mut visitor, MAX_PACKET)?;
            send(&mut visitor, 0, &text_bytes(&listing(room, protocol)))?;
            let ping = read_packet(&mut visitor, 64)?;
            let mut rest = ping.as_slice();
            if take_number(&mut rest)? == 1 {
                send(&mut visitor, 1, rest)?;
            }
            Ok(())
        }
        // 3 is someone that another server sends here.
        2 | 3 => {
            let login = read_packet(&mut visitor, MAX_PACKET)?;
            let mut rest = login.as_slice();
            if take_number(&mut rest)? != 0 {
                return Err(strange());
            }
            let name = take_text(&mut rest, 64)?;
            let welcome = is_welcome(&room.dir, &name);
            let text = if welcome {
                &room.texts.waking
            } else {
                &room.texts.denied
            };
            let reason = serde_json::json!({ "text": text }).to_string();
            let said = send(&mut visitor, 0, &text_bytes(&reason));
            if welcome && !room.woken.swap(true, Ordering::SeqCst) {
                (room.on_wake)(room.id);
            }
            said
        }
        _ => Err(strange()),
    }
}

/// The same lists that the server itself looks at. The name is not proven here,
/// so this only avoids starting it for nothing; Minecraft checks it for real.
fn is_welcome(dir: &Path, name: &str) -> bool {
    let valid = (1..=32).contains(&name.len()) && !name.contains(char::is_whitespace);
    let is_in = |list| players::read_list(dir, list).is_ok_and(|l| players::contains(&l, name));
    valid
        && !is_in(PlayerList::BannedPlayers)
        && (!properties::whitelist_enabled(dir)
            || is_in(PlayerList::Whitelist)
            || is_in(PlayerList::Ops))
}

fn listing(room: &Room, protocol: i32) -> String {
    let max = properties::read_properties(&room.dir)
        .ok()
        .and_then(|p| p.get("max-players")?.parse::<u32>().ok())
        .unwrap_or(20);
    let mut answer = serde_json::json!({
        // The visitor's own version: another one would show up as incompatible.
        "version": { "name": "Fogat", "protocol": protocol },
        "players": { "max": max, "online": 0 },
        "description": { "text": room.texts.list },
    });
    let icon = room.dir.join("server-icon.png");
    let small = std::fs::metadata(&icon).is_ok_and(|m| m.len() < 100_000);
    if let Some(bytes) = small.then(|| std::fs::read(&icon).ok()).flatten() {
        use base64::Engine;
        let text = base64::engine::general_purpose::STANDARD.encode(bytes);
        answer["favicon"] = format!("data:image/png;base64,{text}").into();
    }
    answer.to_string()
}

/// How many are playing, asked to the server itself: some plugins hide from the
/// console who comes and goes.
pub fn players_online(dir: &Path) -> Result<u32, CoreError> {
    let port = properties::server_port(dir);
    let ip = properties::read_properties(dir)
        .ok()
        .and_then(|p| p.get("server-ip")?.parse::<IpAddr>().ok())
        .filter(|ip| !ip.is_unspecified())
        .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
    let ask = || -> std::io::Result<u32> {
        let address = SocketAddr::new(ip, port);
        let mut server = TcpStream::connect_timeout(&address, PATIENCE)?;
        server.set_read_timeout(Some(PATIENCE))?;
        server.set_write_timeout(Some(PATIENCE))?;
        let mut hello = Vec::new();
        put_number(&mut hello, -1);
        hello.extend(text_bytes("localhost"));
        hello.extend(port.to_be_bytes());
        hello.push(1);
        send(&mut server, 0, &hello)?;
        send(&mut server, 0, &[])?;
        let answer = read_packet(&mut server, MAX_ANSWER)?;
        let mut rest = answer.as_slice();
        if take_number(&mut rest)? != 0 {
            return Err(strange());
        }
        let text = take_text(&mut rest, MAX_ANSWER)?;
        serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| v["players"]["online"].as_u64())
            .map(|n| u32::try_from(n).unwrap_or(u32::MAX))
            .ok_or_else(strange)
    };
    ask().map_err(|_| message_text("The server did not say how many are playing."))
}

// ---- The game's messages: length, number of the message and what it carries ----

fn strange() -> std::io::Error {
    std::io::Error::from(std::io::ErrorKind::InvalidData)
}

fn read_packet(from: &mut impl Read, max: usize) -> std::io::Result<Vec<u8>> {
    let size = usize::try_from(take_number(from)?).map_err(|_| strange())?;
    if size == 0 || size > max {
        return Err(strange());
    }
    let mut packet = vec![0; size];
    from.read_exact(&mut packet)?;
    Ok(packet)
}

/// Seven bits per byte; the eighth says that there are more.
fn take_number(from: &mut impl Read) -> std::io::Result<i32> {
    let mut number = 0_u32;
    for place in 0..5 {
        let mut byte = [0];
        from.read_exact(&mut byte)?;
        number |= u32::from(byte[0] & 0x7f) << (7 * place);
        if byte[0] & 0x80 == 0 {
            return Ok(number as i32);
        }
    }
    Err(strange())
}

fn take_bytes<'a>(from: &mut &'a [u8], count: usize) -> std::io::Result<&'a [u8]> {
    if from.len() < count {
        return Err(strange());
    }
    let (taken, rest) = from.split_at(count);
    *from = rest;
    Ok(taken)
}

fn take_text(from: &mut &[u8], max: usize) -> std::io::Result<String> {
    let size = usize::try_from(take_number(from)?).map_err(|_| strange())?;
    if size > max {
        return Err(strange());
    }
    String::from_utf8(take_bytes(from, size)?.to_vec()).map_err(|_| strange())
}

fn put_number(to: &mut Vec<u8>, number: i32) {
    let mut left = number as u32;
    while left >= 0x80 {
        to.push(left as u8 | 0x80);
        left >>= 7;
    }
    to.push(left as u8);
}

fn text_bytes(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len() + 3);
    put_number(&mut bytes, text.len() as i32);
    bytes.extend(text.as_bytes());
    bytes
}

fn send(to: &mut impl Write, number: i32, content: &[u8]) -> std::io::Result<()> {
    let mut body = Vec::with_capacity(content.len() + 1);
    put_number(&mut body, number);
    body.extend(content);
    let mut packet = Vec::with_capacity(body.len() + 3);
    put_number(&mut packet, body.len() as i32);
    packet.extend(body);
    to.write_all(&packet)?;
    to.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asleep(name: &str, extra: &str) -> (PathBuf, u16, Sleepers, Arc<AtomicUsize>) {
        let dir = std::env::temp_dir().join(format!("fogat-sleep-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        std::fs::write(
            dir.join("server.properties"),
            format!("server-port={port}\nmax-players=7\n{extra}"),
        )
        .unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&calls);
        let sleepers = Sleepers::new(Arc::new(move |id| {
            assert_eq!(id, 5);
            count.fetch_add(1, Ordering::SeqCst);
        }));
        sleepers.lay_down(5, &dir, SleepTexts::default()).unwrap();
        (dir, port, sleepers, calls)
    }

    fn join(port: u16, name: &str) -> String {
        let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut hello = Vec::new();
        put_number(&mut hello, 767);
        hello.extend(text_bytes("localhost"));
        hello.extend(port.to_be_bytes());
        hello.push(2);
        send(&mut client, 0, &hello).unwrap();
        let mut login = text_bytes(name);
        login.extend([0; 16]);
        send(&mut client, 0, &login).unwrap();
        let answer = read_packet(&mut client, MAX_PACKET).unwrap();
        String::from_utf8_lossy(&answer).to_string()
    }

    #[test]
    fn numbers_go_and_come_back() {
        for number in [0, 1, 127, 128, 25565, i32::MAX, -1] {
            let mut bytes = Vec::new();
            put_number(&mut bytes, number);
            assert_eq!(take_number(&mut bytes.as_slice()).unwrap(), number);
        }
        assert!(take_number(&mut [0xff_u8; 6].as_slice()).is_err());
    }

    #[test]
    fn looking_does_not_wake_it_up_and_joining_does_once() {
        let (dir, port, sleepers, calls) = asleep("wakes", "");
        assert_eq!(players_online(&dir).unwrap(), 0);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert!(join(port, "Alex").contains("waking up"));
        assert!(join(port, "Steve").contains("waking up"));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(sleepers.port(5), Some(port));
        assert!(sleepers.rouse(5));
        assert!(!sleepers.is_asleep(5) && !sleepers.rouse(5));
        // The server can have its port again.
        TcpListener::bind(("0.0.0.0", port)).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn whoever_is_not_on_the_list_does_not_wake_it_up() {
        let (dir, port, sleepers, calls) = asleep("list", "white-list=true\n");
        std::fs::write(
            dir.join("whitelist.json"),
            r#"[{"uuid":"00000000-0000-0000-0000-000000000001","name":"Alex"}]"#,
        )
        .unwrap();
        assert!(join(port, "Mallory").contains("not allowed"));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert!(join(port, "alex").contains("waking up"));
        sleepers.rouse(5);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nonsense_is_ignored() {
        let (dir, port, sleepers, calls) = asleep("nonsense", "");
        for bytes in [&b"GET / HTTP/1.1\r\n\r\n"[..], &[0xfe, 1], &[0xff; 40], &[]] {
            let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
            client.write_all(bytes).unwrap();
        }
        assert_eq!(players_online(&dir).unwrap(), 0);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        sleepers.rouse(5);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
