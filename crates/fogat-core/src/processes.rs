//! Server processes: start the jar with Java, stream the console live and
//! stop by sending `stop` on standard input. Forcing the close
//! (`kill`) is only done when whoever requests it confirms it in the interface.

use crate::startup::Startup;
use crate::{bds, CoreError};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const HISTORY_LINES: usize = 2000;

/// One console line. `seq` grows by one per line and server, so whoever joins
/// late can merge the history with the live events without repeating any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleLine {
    pub seq: u64,
    /// Which start of the server printed it: a new start begins a new console.
    pub run: u64,
    pub text: String,
}

type LineSink = Arc<dyn Fn(i64, ConsoleLine) + Send + Sync>;

struct Running {
    child: Child,
    stdin: Option<ChildStdin>,
    started_at: i64,
    /// Someone wants it closed: ending is not a crash.
    asked_to_stop: bool,
    memory_limit_mb: Option<u64>,
    cores: Option<u16>,
}

/// How the last start of a server ended.
struct End {
    at: i64,
    asked: bool,
    clean: bool,
}

/// Process of a running server, for measuring it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessInfo {
    pub pid: u32,
    pub started_at: i64,
    pub memory_limit_mb: Option<u64>,
    /// How many cores it was given; none is all of them.
    pub cores: Option<u16>,
}

#[derive(Default)]
struct Console {
    next_seq: u64,
    run: u64,
    lines: VecDeque<ConsoleLine>,
    ready: bool,
    players: BTreeSet<String>,
    /// It said so itself; many versions still end as if all had gone well.
    broke: bool,
    end: Option<End>,
    crash_seen: bool,
    /// Only for Bedrock, whose files do not say who has joined.
    bedrock_dir: Option<PathBuf>,
}

impl Console {
    fn crashed_at(&self) -> Option<i64> {
        self.end
            .as_ref()
            .filter(|end| !end.asked && (!end.clean || self.broke))
            .map(|end| end.at)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveStatus {
    pub running: bool,
    /// The world has finished loading and players can join.
    pub ready: bool,
    pub players: Vec<String>,
    /// Seconds since 1970, while it is running.
    pub started_at: Option<i64>,
    /// When it closed by itself, until it is started again.
    pub crashed_at: Option<i64>,
}

#[derive(Clone)]
pub struct ProcessManager {
    processes: Arc<Mutex<HashMap<i64, Running>>>,
    consoles: Arc<Mutex<HashMap<i64, Console>>>,
    on_line: LineSink,
}

impl ProcessManager {
    pub fn new(on_line: LineSink) -> Self {
        Self {
            processes: Arc::new(Mutex::new(HashMap::new())),
            consoles: Arc::new(Mutex::new(HashMap::new())),
            on_line,
        }
    }

    fn lock(&self) -> Result<MutexGuard<'_, HashMap<i64, Running>>, CoreError> {
        self.processes
            .lock()
            .map_err(|_| CoreError::message("The process manager is locked.".to_string()))
    }

    fn consoles(&self) -> Result<MutexGuard<'_, HashMap<i64, Console>>, CoreError> {
        self.consoles
            .lock()
            .map_err(|_| CoreError::message("The process manager is locked.".to_string()))
    }

    /// If the process has already finished, removes it from the map. Returns true if still running.
    fn is_still_alive(&self, map: &mut HashMap<i64, Running>, id: i64) -> bool {
        let Some(running) = map.get_mut(&id) else {
            return false;
        };
        let clean = match running.child.try_wait() {
            Ok(None) => return true,
            Ok(Some(status)) => status.success(),
            Err(_) => false,
        };
        let asked = running.asked_to_stop;
        map.remove(&id);
        if let Ok(mut consoles) = self.consoles() {
            consoles.entry(id).or_default().end = Some(End {
                at: crate::backups::epoch_now(),
                asked,
                clean,
            });
        }
        false
    }

    /// Servers that closed by themselves since the last time this was asked.
    pub fn new_crashes(&self) -> Vec<i64> {
        // Notices the ones that have just ended.
        self.running_ids();
        let Ok(mut consoles) = self.consoles() else {
            return Vec::new();
        };
        consoles
            .iter_mut()
            .filter(|(_, console)| !console.crash_seen && console.crashed_at().is_some())
            .map(|(id, console)| {
                console.crash_seen = true;
                *id
            })
            .collect()
    }

    pub fn process_info(&self, id: i64) -> Option<ProcessInfo> {
        let mut map = self.lock().ok()?;
        if !self.is_still_alive(&mut map, id) {
            return None;
        }
        map.get(&id).map(|running| ProcessInfo {
            pid: running.child.id(),
            started_at: running.started_at,
            memory_limit_mb: running.memory_limit_mb,
            cores: running.cores,
        })
    }

    pub fn is_running(&self, id: i64) -> bool {
        match self.lock() {
            Ok(mut map) => self.is_still_alive(&mut map, id),
            Err(_) => false,
        }
    }

    pub fn status(&self, id: i64) -> LiveStatus {
        let Some(process) = self.process_info(id) else {
            return LiveStatus {
                crashed_at: self
                    .consoles()
                    .ok()
                    .and_then(|map| map.get(&id).and_then(Console::crashed_at)),
                ..LiveStatus::default()
            };
        };
        let (ready, players) = self
            .consoles()
            .ok()
            .and_then(|map| {
                map.get(&id)
                    .map(|c| (c.ready, c.players.iter().cloned().collect()))
            })
            .unwrap_or_default();
        LiveStatus {
            running: true,
            ready,
            players,
            started_at: Some(process.started_at),
            crashed_at: None,
        }
    }

    /// Console lines still in memory, oldest first.
    pub fn history(&self, id: i64) -> Vec<ConsoleLine> {
        self.consoles()
            .ok()
            .and_then(|map| map.get(&id).map(|c| c.lines.iter().cloned().collect()))
            .unwrap_or_default()
    }

    fn record(&self, id: i64, text: String) {
        let mut seen = None;
        let line = match self.consoles() {
            Ok(mut map) => {
                let console = map.entry(id).or_default();
                let line = ConsoleLine {
                    seq: console.next_seq,
                    run: console.run,
                    text,
                };
                console.next_seq += 1;
                console.lines.push_back(line.clone());
                if console.lines.len() > HISTORY_LINES {
                    console.lines.pop_front();
                }
                if let Some(dir) = &console.bedrock_dir {
                    seen = bds::player_in(message_of(&line.text))
                        .map(|(name, xuid, _)| (dir.clone(), name.to_string(), xuid.to_string()));
                }
                match server_event(&line.text) {
                    Some(ServerEvent::Ready) => console.ready = true,
                    Some(ServerEvent::Broke) => console.broke = true,
                    Some(ServerEvent::Joined(name)) => {
                        console.players.insert(name.to_string());
                    }
                    Some(ServerEvent::Left(name)) => {
                        console.players.remove(name);
                    }
                    None => {}
                }
                line
            }
            Err(_) => return,
        };
        if let Some((dir, name, xuid)) = seen {
            bds::remember(&dir, &name, &xuid);
        }
        (self.on_line)(id, line);
    }

    pub fn start(
        &self,
        id: i64,
        dir: &Path,
        jar: &Path,
        java: &Path,
        ram_mb: i64,
    ) -> Result<(), CoreError> {
        let arguments = Startup::default().arguments(ram_mb, 21, &jar.to_string_lossy())?;
        self.start_with(id, dir, jar, java, &arguments)
    }

    /// `arguments` is everything after `java`; see [`Startup::arguments`].
    pub fn start_with(
        &self,
        id: i64,
        dir: &Path,
        jar: &Path,
        java: &Path,
        arguments: &[String],
    ) -> Result<(), CoreError> {
        // Held until the process is registered: two quick starts must never
        // open the same world twice.
        let mut map = self.lock()?;
        if self.is_still_alive(&mut map, id) {
            return Err(CoreError::message(
                "This server is already running.".to_string(),
            ));
        }
        if !jar.is_file() {
            return Err(CoreError::message(format!(
                "The server file was not found at {}. Please install it again.",
                jar.display()
            )));
        }
        let mut command = Command::new(java);
        command
            .args(arguments)
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Forge and NeoForge start a second Java by themselves: it has to be
        // this same one, not whatever the PC has (or does not have) installed.
        if let Some(bin) = java.parent() {
            if let Some(home) = bin.parent() {
                command.env("JAVA_HOME", home);
            }
            let mut paths = vec![bin.to_path_buf()];
            if let Some(current) = std::env::var_os("PATH") {
                paths.extend(std::env::split_paths(&current));
            }
            if let Ok(joined) = std::env::join_paths(paths) {
                command.env("PATH", joined);
            }
        }
        if bds::is_bedrock(dir) {
            // Mojang's own instructions for Linux: its libraries are here.
            command.env("LD_LIBRARY_PATH", dir);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        #[cfg(unix)]
        {
            // Its own group: a Ctrl+C or signal meant for Fogat must not reach
            // the server, which is always stopped with `stop`.
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command
            .spawn()
            .map_err(|err| CoreError::message(format!("Failed to start the server: {err}")))?;
        if let Ok(mut consoles) = self.consoles() {
            let console = consoles.entry(id).or_default();
            console.lines.clear();
            console.run += 1;
            console.ready = false;
            console.players.clear();
            console.broke = false;
            console.end = None;
            console.crash_seen = false;
            console.bedrock_dir = bds::is_bedrock(dir).then(|| dir.to_path_buf());
        }
        let stdin = child.stdin.take();
        if let Some(stdout) = child.stdout.take() {
            let manager = self.clone();
            std::thread::spawn(move || manager.read_lines(stdout, id));
        }
        if let Some(stderr) = child.stderr.take() {
            let manager = self.clone();
            std::thread::spawn(move || manager.read_lines(stderr, id));
        }
        let memory_limit_mb = arguments
            .iter()
            .find_map(|a| a.strip_prefix("-Xmx")?.strip_suffix('M')?.parse().ok());
        let cores = arguments
            .iter()
            .rev()
            .find_map(|a| a.strip_prefix("-XX:ActiveProcessorCount=")?.parse().ok());
        map.insert(
            id,
            Running {
                child,
                stdin,
                started_at: crate::backups::epoch_now(),
                asked_to_stop: false,
                memory_limit_mb,
                cores,
            },
        );
        Ok(())
    }

    fn read_lines(&self, source: impl std::io::Read, id: i64) {
        let mut reader = BufReader::new(source);
        let mut raw = Vec::new();
        loop {
            raw.clear();
            // Bytes, not `lines()`: one invalid character must not end the console.
            match reader.read_until(b'\n', &mut raw) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let text = String::from_utf8_lossy(&raw);
                    self.record(id, strip_ansi(text.trim_end_matches(['\r', '\n'])));
                }
            }
        }
    }

    pub fn send_command(&self, id: i64, command: &str) -> Result<(), CoreError> {
        let command = command.trim();
        if command.is_empty() || command.contains('\n') || command.contains('\r') {
            return Err(CoreError::message(
                "Enter a single-line command.".to_string(),
            ));
        }
        let mut map = self.lock()?;
        if !self.is_still_alive(&mut map, id) {
            return Err(CoreError::message(
                "This server is not running.".to_string(),
            ));
        }
        let running = map
            .get_mut(&id)
            .ok_or_else(|| CoreError::message("This server is not running.".to_string()))?;
        let stdin = running.stdin.as_mut().ok_or_else(|| {
            CoreError::message("This server's console is not responding.".to_string())
        })?;
        writeln!(stdin, "{command}")
            .and_then(|_| stdin.flush())
            .map_err(|err| CoreError::message(format!("Failed to send the command: {err}")))?;
        if matches!(command.trim_start_matches('/'), "stop" | "restart") {
            running.asked_to_stop = true;
        }
        Ok(())
    }

    /// Runs `action` with the world saved to disk and saving paused, so the
    /// files do not change while they are copied. Saving is always resumed.
    pub fn with_saving_paused<T>(
        &self,
        id: i64,
        timeout: Duration,
        action: impl FnOnce() -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        if !self.status(id).ready {
            return Err(CoreError::message(
                "The server is still starting. Wait until it is ready and try again.".to_string(),
            ));
        }
        let from = self
            .consoles()?
            .get(&id)
            .map(|c| c.next_seq)
            .unwrap_or_default();
        self.send_command(id, "save-off")?;
        let result = self
            .send_command(id, "save-all flush")
            .and_then(|_| self.wait_until_saved(id, from, timeout))
            .and_then(|_| action());
        let resumed = self.send_command(id, "save-on");
        let value = result?;
        if self.is_running(id) {
            resumed?;
        }
        Ok(value)
    }

    /// Has the server write what it has in memory, such as what each player
    /// carries, without stopping its own saves.
    pub fn save_now(&self, id: i64, timeout: Duration) -> Result<(), CoreError> {
        if !self.status(id).ready {
            return Err(CoreError::message(
                "The server is still starting. Wait until it is ready and try again.".to_string(),
            ));
        }
        let from = self
            .consoles()?
            .get(&id)
            .map(|c| c.next_seq)
            .unwrap_or_default();
        self.send_command(id, "save-all")?;
        self.wait_until_saved(id, from, timeout).map_err(|_| {
            CoreError::message(
                "Minecraft did not save what the player carries. Try again.".to_string(),
            )
        })
    }

    /// Like `with_saving_paused` for Bedrock, which says how much of each file is good.
    pub fn with_bedrock_saving_paused<T>(
        &self,
        id: i64,
        timeout: Duration,
        action: impl FnOnce(BTreeMap<String, u64>) -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        if !self.status(id).ready {
            return Err(CoreError::message(
                "The server is still starting. Wait until it is ready and try again.".to_string(),
            ));
        }
        let from = self
            .consoles()?
            .get(&id)
            .map(|c| c.next_seq)
            .unwrap_or_default();
        self.send_command(id, "save hold")?;
        let result = self.wait_for_sizes(id, from, timeout).and_then(action);
        let resumed = self.send_command(id, "save resume");
        let value = result?;
        if self.is_running(id) {
            resumed?;
        }
        Ok(value)
    }

    fn wait_for_sizes(
        &self,
        id: i64,
        from: u64,
        timeout: Duration,
    ) -> Result<BTreeMap<String, u64>, CoreError> {
        let started_at = Instant::now();
        while started_at.elapsed() < timeout {
            std::thread::sleep(Duration::from_millis(500));
            if !self.is_running(id) {
                return Err(CoreError::message(
                    "The server stopped while the backup was being made. Try again.".to_string(),
                ));
            }
            // The list comes in the line after the confirmation.
            let sizes = self.consoles()?.get(&id).and_then(|c| {
                let mut lines = c.lines.iter().filter(|l| l.seq >= from);
                lines.find(|l| message_of(&l.text).starts_with("Data saved."))?;
                lines
                    .map(|l| bds::sizes_in(&l.text))
                    .find(|sizes| !sizes.is_empty())
            });
            if let Some(sizes) = sizes {
                return Ok(sizes);
            }
            self.send_command(id, "save query")?;
        }
        Err(CoreError::message(
            "The server did not confirm that the world was saved, so no backup was made. Stop it and try again."
                .to_string(),
        ))
    }

    fn wait_until_saved(&self, id: i64, from: u64, timeout: Duration) -> Result<(), CoreError> {
        let started_at = Instant::now();
        while started_at.elapsed() < timeout {
            let saved = self.consoles()?.get(&id).is_some_and(|c| {
                c.lines
                    .iter()
                    .filter(|l| l.seq >= from)
                    .any(|l| is_saved_message(&l.text))
            });
            if saved {
                return Ok(());
            }
            if !self.is_running(id) {
                return Err(CoreError::message(
                    "The server stopped while the backup was being made. Try again.".to_string(),
                ));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err(CoreError::message(
            "The server did not confirm that the world was saved, so no backup was made. Stop it and try again."
                .to_string(),
        ))
    }

    fn ask_to_stop(&self, id: i64) {
        if let Ok(mut map) = self.lock() {
            if let Some(running) = map.get_mut(&id) {
                running.asked_to_stop = true;
                if let Some(stdin) = running.stdin.as_mut() {
                    let _ = writeln!(stdin, "stop");
                    let _ = stdin.flush();
                }
            }
        }
    }

    /// Polite stop: sends `stop` and waits up to `timeout` without blocking the
    /// other processes. Returns whether the server is stopped.
    pub fn stop(&self, id: i64, timeout: Duration) -> Result<bool, CoreError> {
        if self.is_running(id) {
            self.ask_to_stop(id);
        }
        Ok(self.wait_until_stopped(&[id], timeout))
    }

    fn wait_until_stopped(&self, ids: &[i64], timeout: Duration) -> bool {
        let started_at = Instant::now();
        loop {
            if ids.iter().all(|id| !self.is_running(*id)) {
                return true;
            }
            if started_at.elapsed() >= timeout {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Forced close. Should only be called after warning the user.
    pub fn kill(&self, id: i64) -> Result<bool, CoreError> {
        let mut map = self.lock()?;
        if !self.is_still_alive(&mut map, id) {
            return Ok(false);
        }
        if let Some(mut running) = map.remove(&id) {
            kill_tree(running.child.id());
            let _ = running.child.kill();
            let _ = running.child.wait();
        }
        Ok(true)
    }

    pub fn running_ids(&self) -> Vec<i64> {
        match self.lock() {
            Ok(mut map) => {
                let ids: Vec<i64> = map.keys().copied().collect();
                ids.into_iter()
                    .filter(|id| self.is_still_alive(&mut map, *id))
                    .collect()
            }
            Err(_) => Vec::new(),
        }
    }

    /// Asks every server to stop at once and waits. Never kills: returns
    /// whether all of them are stopped, and the person decides about the rest.
    pub fn stop_all(&self, timeout: Duration) -> bool {
        let ids = self.running_ids();
        for id in &ids {
            self.ask_to_stop(*id);
        }
        self.wait_until_stopped(&ids, timeout)
    }
}

/// Also ends the second Java that Forge and NeoForge start; otherwise it would
/// keep the world open after a forced close.
fn kill_tree(pid: u32) {
    #[cfg(unix)]
    let mut command = {
        // The server leads its own process group (see `start`).
        let mut command = Command::new("kill");
        command.args(["-9", "--", &format!("-{pid}")]);
        command
    };
    #[cfg(windows)]
    let mut command = {
        let mut command = Command::new("taskkill");
        command.args(["/PID", &pid.to_string(), "/T", "/F"]);
        command
    };
    let _ = command.stdout(Stdio::null()).stderr(Stdio::null()).status();
}

enum ServerEvent<'a> {
    Ready,
    Broke,
    Joined(&'a str),
    Left(&'a str),
}

/// The message without the `[12:00:00 INFO]: ` or
/// `[12:00:00] [Server thread/INFO] [minecraft/X]: ` prefix.
fn message_of(line: &str) -> &str {
    if !line.starts_with('[') {
        return line;
    }
    // Bedrock: `[2026-12-25 07:37:41:454 INFO] text`.
    if let Some((head, rest)) = line.split_once("] ") {
        let dated = head
            .as_bytes()
            .get(1..6)
            .is_some_and(|d| d[..4].iter().all(u8::is_ascii_digit) && d[4] == b'-');
        if dated
            && [" INFO", " WARN", " ERROR"]
                .iter()
                .any(|l| head.ends_with(l))
        {
            return rest;
        }
    }
    let message = line.split_once("]: ").map_or(line, |(_, rest)| rest);
    // Paper adds it to what the game itself says since Minecraft 26.
    message.strip_prefix("System chat: ").unwrap_or(message)
}

fn is_saved_message(line: &str) -> bool {
    let message = message_of(line);
    message.starts_with("Saved the game") || message.starts_with("Saved the world")
}

/// What Minecraft prints when it closes because of an error.
const BROKE: &[&str] = &[
    "This crash report has been saved to",
    "Encountered an unexpected exception",
    "Failed to start the minecraft server",
];

fn server_event(line: &str) -> Option<ServerEvent<'_>> {
    let message = message_of(line);
    if let Some((name, _, joined)) = bds::player_in(message) {
        return Some(if joined {
            ServerEvent::Joined(name)
        } else {
            ServerEvent::Left(name)
        });
    }
    if message.starts_with("Done (") || message == "Server started." {
        return Some(ServerEvent::Ready);
    }
    if BROKE.iter().any(|start| message.starts_with(start)) {
        return Some(ServerEvent::Broke);
    }
    // Chat is `<name> text`, so it never passes for a bare player name.
    let is_name = |name: &str| {
        !name.is_empty()
            && name.len() <= 32
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '*'))
    };
    if let Some(name) = message.strip_suffix(" joined the game") {
        return is_name(name).then_some(ServerEvent::Joined(name));
    }
    if let Some(name) = message.strip_suffix(" left the game") {
        return is_name(name).then_some(ServerEvent::Left(name));
    }
    None
}

/// Removes ANSI escape sequences (colors from the server console) so the
/// UI never shows raw `[33m`-style codes.
pub fn strip_ansi(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // CSI sequence: ESC [ params... final byte (@..~)
            if chars.next() == Some('[') {
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            // Any other ESC sequence: drop the ESC and one following char.
            continue;
        }
        output.push(c);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_bedrock() {
        let event = |line: &str| match server_event(line) {
            Some(ServerEvent::Ready) => "ready".to_string(),
            Some(ServerEvent::Joined(name)) => format!("+{name}"),
            Some(ServerEvent::Left(name)) => format!("-{name}"),
            _ => String::new(),
        };
        let at = "[2026-12-25 07:37:41:454 INFO] ";
        assert_eq!(event(&format!("{at}Server started.")), "ready");
        let joined = format!("{at}Player connected: My Name, xuid: 253");
        assert_eq!(event(&joined), "+My Name");
        let left = format!("{at}Player disconnected: My Name, xuid: 253, pfid: 1");
        assert_eq!(event(&left), "-My Name");
        assert_eq!(event("[12:00:00 INFO]: [x] Server started."), "");
    }

    #[test]
    fn strips_color_codes() {
        assert_eq!(
            strip_ansi("\u{1b}[33m/title: \u{1b}[97mA Mojang command.\u{1b}[0m"),
            "/title: A Mojang command."
        );
        assert_eq!(strip_ansi("plain text"), "plain text");
        assert_eq!(
            strip_ansi("\u{1b}[1;31mERROR\u{1b}[0m: boom"),
            "ERROR: boom"
        );
    }
    #[test]
    fn reads_events_and_ignores_chat() {
        assert!(matches!(
            server_event("[12:00:00 INFO]: Done (12.3s)! For help, type \"help\""),
            Some(ServerEvent::Ready)
        ));
        assert!(matches!(
            server_event(
                "[12:00:00] [Server thread/INFO] [minecraft/MinecraftServer]: Alex joined the game"
            ),
            Some(ServerEvent::Joined("Alex"))
        ));
        assert!(server_event("[12:00:00 INFO]: <Alex> Steve left the game").is_none());
        assert!(is_saved_message("[12:00:00 INFO]: Saved the game"));
        assert!(is_saved_message(
            "[12:00:00 INFO]: System chat: Saved the game"
        ));
        assert!(matches!(
            server_event("[12:00:00 INFO]: System chat: Alex left the game"),
            Some(ServerEvent::Left("Alex"))
        ));
        assert!(server_event("[12:00:00 INFO]: System chat: <Alex> Bo left the game").is_none());
        assert!(!is_saved_message("[12:00:00 INFO]: <Alex> Saved the game"));
    }

    /// Stand-in for a server: a script that answers the console like one.
    #[cfg(unix)]
    mod fake_server {
        use super::*;
        use std::os::unix::fs::PermissionsExt;
        use std::path::PathBuf;

        fn setup(label: &str, on_stop: &str) -> (PathBuf, ProcessManager) {
            let dir =
                std::env::temp_dir().join(format!("fogat-proc-{}-{label}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("server.jar"), "").unwrap();
            let script = format!(
                r#"#!/bin/sh
echo '[00:00:00 INFO]: Done (1.0s)! For help, type "help"'
echo '[00:00:00 INFO]: Alex joined the game'
while read -r line; do
  echo "$line" >> commands.txt
  case "$line" in
    'save-all flush') echo '[00:00:00 INFO]: Saved the game' ;;
    stop) {on_stop} ;;
  esac
done
"#
            );
            let java = dir.join("java");
            std::fs::write(&java, script).unwrap();
            std::fs::set_permissions(&java, std::fs::Permissions::from_mode(0o755)).unwrap();
            let manager = ProcessManager::new(Arc::new(|_, _| {}));
            // Another test thread forking at the wrong moment can briefly hold
            // the script open for writing (ETXTBSY); retry.
            let mut result = manager.start(1, &dir, &dir.join("server.jar"), &java, 512);
            for _ in 0..20 {
                if result.is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
                result = manager.start(1, &dir, &dir.join("server.jar"), &java, 512);
            }
            result.unwrap();
            let started_at = Instant::now();
            while manager.status(1).players.is_empty() {
                assert!(started_at.elapsed() < Duration::from_secs(5), "never ready");
                std::thread::sleep(Duration::from_millis(20));
            }
            (dir, manager)
        }

        #[test]
        fn pauses_saving_during_a_backup_and_resumes_it() {
            let (dir, manager) = setup("save", "exit 0");
            let ran = manager
                .with_saving_paused(1, Duration::from_secs(5), || Ok(7))
                .unwrap();
            assert_eq!(ran, 7);
            let failed: Result<(), _> =
                manager.with_saving_paused(1, Duration::from_secs(5), || {
                    Err(CoreError::message("disk full".to_string()))
                });
            assert!(failed.is_err());
            assert!(manager.stop(1, Duration::from_secs(5)).unwrap());
            let commands = std::fs::read_to_string(dir.join("commands.txt")).unwrap();
            assert_eq!(
                commands.lines().collect::<Vec<_>>(),
                [
                    "save-off",
                    "save-all flush",
                    "save-on",
                    "save-off",
                    "save-all flush",
                    "save-on",
                    "stop"
                ]
            );
            assert!(!manager.status(1).running);
            assert!(
                manager.history(1).len() >= 4,
                "the console outlives the server"
            );
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn closing_never_kills_a_slow_server() {
            let (dir, manager) = setup("slow", "sleep 1; exit 0");
            assert!(!manager.stop_all(Duration::from_millis(200)));
            assert!(manager.is_running(1), "still saving: it must stay alive");
            assert!(manager.stop_all(Duration::from_secs(10)));
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn tells_a_crash_from_a_stop() {
            let (dir, manager) = setup("crash", "exit 1");
            manager.stop(1, Duration::from_secs(10)).unwrap();
            assert!(manager.new_crashes().is_empty(), "it was asked to stop");
            assert_eq!(manager.status(1).crashed_at, None);

            let script = "#!/bin/sh\necho '[00:00:00 INFO]: This crash report has been saved to: x'\nexit 0\n";
            let java = dir.join("java");
            for body in [script, "#!/bin/sh\nexit 1\n"] {
                std::fs::write(&java, body).unwrap();
                let arguments = vec!["-Xmx512M".to_string()];
                let mut result =
                    manager.start_with(1, &dir, &dir.join("server.jar"), &java, &arguments);
                for _ in 0..20 {
                    if result.is_ok() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                    result =
                        manager.start_with(1, &dir, &dir.join("server.jar"), &java, &arguments);
                }
                result.unwrap();
                let from = Instant::now();
                while manager.status(1).crashed_at.is_none() && from.elapsed().as_secs() < 10 {
                    std::thread::sleep(Duration::from_millis(50));
                }
                assert!(manager.status(1).crashed_at.is_some(), "{body}");
                assert_eq!(manager.new_crashes(), [1]);
                assert!(manager.new_crashes().is_empty(), "told only once");
            }
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn never_starts_twice() {
            let (dir, manager) = setup("twice", "exit 0");
            let again = manager.start(1, &dir, &dir.join("server.jar"), &dir.join("java"), 512);
            assert!(again.is_err());
            assert!(manager.kill(1).unwrap());
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
