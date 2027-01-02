//! Server processes: start the jar with Java, stream the console live and
//! stop by sending `stop` on standard input. Forcing the close
//! (`kill`) is only done when whoever requests it confirms it in the interface.
//! Each one is held by its own [`keeper`], so it outlives Fogat.

use crate::keeper::{self, Order, Record, Said, Shut, Snapshot, Visit, Wish};
use crate::startup::Startup;
use crate::{altay, bds, chorus, CoreError};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const HISTORY_LINES: usize = 2000;
/// Times a server that does not answer is looked for before giving it up.
const SILENCES: u32 = 12;

/// One console line. `seq` grows by one per line and server, so whoever joins
/// late can merge the history with the live events without repeating any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsoleLine {
    pub seq: u64,
    /// Which start of the server printed it: a new start begins a new console.
    pub run: u64,
    pub text: String,
    /// The same text with the colours the server gave it, as terminal codes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub styled: Option<String>,
}

type LineSink = Arc<dyn Fn(i64, ConsoleLine) + Send + Sync>;
/// Starts the keeper of a server and waits until the server is on.
type Launcher = Arc<dyn Fn(&Order) -> Result<(), CoreError> + Send + Sync>;

struct Running {
    info: ProcessInfo,
    keeper: TcpStream,
}

/// How the last start of a server ended.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct End {
    pub at: i64,
    /// Someone wanted it closed: it was not a crash.
    pub asked: bool,
    pub clean: bool,
    /// The system closed it at once with this.
    #[serde(default)]
    pub signal: Option<i32>,
}

/// What is known of a server that was left on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    On,
    /// Its keeper is there, too busy to answer.
    Silent,
    Off,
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

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Console {
    next_seq: u64,
    run: u64,
    lines: VecDeque<ConsoleLine>,
    ready: bool,
    players: BTreeSet<String>,
    /// It said so itself; many versions still end as if all had gone well.
    broke: bool,
    pub asked: bool,
    pub end: Option<End>,
    #[serde(skip)]
    crash_seen: bool,
}

impl Console {
    pub fn beginning(run: u64, next_seq: u64) -> Self {
        Self {
            run,
            next_seq,
            ..Self::default()
        }
    }

    fn crashed_at(&self) -> Option<i64> {
        self.end
            .as_ref()
            .filter(|end| !end.asked && (!end.clean || self.broke))
            .map(|end| end.at)
    }

    /// What the server has just printed.
    pub fn print(&mut self, text: String, styled: Option<String>) -> ConsoleLine {
        let line = ConsoleLine {
            seq: self.next_seq,
            run: self.run,
            text,
            styled,
        };
        self.add(line.clone());
        line
    }

    fn add(&mut self, line: ConsoleLine) {
        self.next_seq = line.seq + 1;
        match server_event(&line.text) {
            Some(ServerEvent::Ready) => self.ready = true,
            Some(ServerEvent::Broke) => self.broke = true,
            Some(ServerEvent::Joined(name)) => {
                self.players.insert(name.to_string());
            }
            Some(ServerEvent::Left(name)) => {
                self.players.remove(name);
            }
            None => {}
        }
        self.lines.push_back(line);
        if self.lines.len() > HISTORY_LINES {
            self.lines.pop_front();
        }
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

/// A server that was on and is not, with nobody left to say why: the system
/// closed it, or the PC was turned off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lost {
    pub id: i64,
    /// Seconds since 1970, if it is known.
    pub started_at: Option<i64>,
    /// Its own process, which may have been left alone.
    pub pid: Option<u32>,
}

#[derive(Clone)]
pub struct ProcessManager {
    processes: Arc<Mutex<HashMap<i64, Running>>>,
    consoles: Arc<Mutex<HashMap<i64, Console>>>,
    starting: Arc<Mutex<HashSet<i64>>>,
    /// Bedrock servers that hold their saves: two at once would undo each other.
    holding: Arc<Mutex<HashSet<i64>>>,
    /// The ones that did not answer, and how many times.
    silent: Arc<Mutex<HashMap<i64, u32>>>,
    /// The ones that vanished together with their keeper.
    lost: Arc<Mutex<Vec<Lost>>>,
    on_line: LineSink,
    /// Where the keepers leave the way to reach them.
    records: PathBuf,
    launcher: Launcher,
}

/// While it exists nobody else has this server hold its saves.
struct Holding<'a>(&'a ProcessManager, i64);

impl Drop for Holding<'_> {
    fn drop(&mut self) {
        if let Ok(mut holding) = self.0.holding.lock() {
            holding.remove(&self.1);
        }
    }
}

/// Two quick starts must never open the same world twice.
struct Starting<'a>(&'a ProcessManager, i64);

impl Drop for Starting<'_> {
    fn drop(&mut self) {
        if let Ok(mut starting) = self.0.starting.lock() {
            starting.remove(&self.1);
        }
    }
}

fn locked<T>(_: T) -> CoreError {
    CoreError::message("The process manager is locked.".to_string())
}

impl ProcessManager {
    pub fn new(records: PathBuf, launcher: Launcher, on_line: LineSink) -> Self {
        Self {
            processes: Arc::default(),
            consoles: Arc::default(),
            starting: Arc::default(),
            holding: Arc::default(),
            silent: Arc::default(),
            lost: Arc::default(),
            on_line,
            records,
            launcher,
        }
    }

    /// With the keepers inside this process instead of outliving it. For tests.
    pub fn within(records: PathBuf, on_line: LineSink) -> Self {
        let launcher = |order: &Order| {
            let keeper = keeper::Keeper::begin(order.clone())?;
            std::thread::spawn(move || keeper.tend());
            Ok(())
        };
        Self::new(records, Arc::new(launcher), on_line)
    }

    fn lock(&self) -> Result<MutexGuard<'_, HashMap<i64, Running>>, CoreError> {
        self.processes.lock().map_err(locked)
    }

    fn consoles(&self) -> Result<MutexGuard<'_, HashMap<i64, Console>>, CoreError> {
        self.consoles.lock().map_err(locked)
    }

    fn record_path(&self, id: i64) -> PathBuf {
        self.records.join(format!("{id}.json"))
    }

    /// Finds the servers that stayed on while Fogat was away, and how the ones
    /// that did not ended. Returns the ones that are on.
    pub fn find_running(&self) -> Vec<i64> {
        let Ok(entries) = std::fs::read_dir(&self.records) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                if path.extension()? != "json" {
                    return None;
                }
                let id = path.file_stem()?.to_str()?.parse().ok()?;
                (self.reach(id) == Found::On).then_some(id)
            })
            .collect()
    }

    /// Looks again for the ones that did not answer. Returns the ones found.
    pub fn find_silent(&self) -> Vec<i64> {
        let ids: Vec<i64> = match self.silent.lock() {
            Ok(silent) => silent.keys().copied().collect(),
            Err(_) => return Vec::new(),
        };
        let found = |id: &i64| {
            // One that is being started already looks by itself.
            if !self.starting.lock().is_ok_and(|mut all| all.insert(*id)) {
                return false;
            }
            let _starting = Starting(self, *id);
            self.reach(*id) == Found::On
        };
        ids.into_iter().filter(found).collect()
    }

    /// The servers that vanished since the last time this was asked.
    pub fn take_lost(&self) -> Vec<Lost> {
        self.lost
            .lock()
            .map(|mut lost| std::mem::take(&mut *lost))
            .unwrap_or_default()
    }

    fn lose(&self, id: i64, started_at: Option<i64>, pid: Option<u32>) {
        if let Ok(mut lost) = self.lost.lock() {
            lost.push(Lost {
                id,
                started_at,
                pid,
            });
        }
    }

    /// Joins the server if its keeper answers.
    fn reach(&self, id: i64) -> Found {
        let found = self.look_for(id);
        let Ok(mut silent) = self.silent.lock() else {
            return found;
        };
        if found != Found::Silent {
            silent.remove(&id);
            return found;
        }
        let times = silent.entry(id).or_default();
        *times += 1;
        if *times < SILENCES {
            return found;
        }
        // Another program may have its port by now.
        silent.remove(&id);
        drop(silent);
        self.forget(id);
        Found::Off
    }

    fn look_for(&self, id: i64) -> Found {
        if self.is_running(id) {
            return Found::On;
        }
        let path = self.record_path(id);
        match keeper::read_record(&path) {
            Some(Record::On { port, secret }) => match Visit::begin(port, &secret) {
                Ok((visit, now)) => {
                    return match self.join(id, visit, now) {
                        Ok(()) => Found::On,
                        Err(_) => Found::Silent,
                    }
                }
                Err(Shut::Silent) => return Found::Silent,
                Err(Shut::Gone) => {
                    // It may have ended right now.
                    if let Some(Record::Ended(last)) = keeper::read_record(&path) {
                        self.keep_last(id, *last);
                    } else {
                        self.forget(id);
                    }
                }
            },
            Some(Record::Ended(last)) => self.keep_last(id, *last),
            None => {}
        }
        let _ = std::fs::remove_file(path);
        Found::Off
    }

    /// Nobody there: the PC was turned off, for example.
    fn forget(&self, id: i64) {
        let path = self.record_path(id);
        // Written once, just before the server is started.
        let written = std::fs::metadata(&path).and_then(|file| file.modified());
        let since = written
            .ok()
            .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
        let since = since.and_then(|d| i64::try_from(d.as_secs()).ok());
        self.lose(id, since, None);
        let _ = std::fs::remove_file(path);
    }

    fn keep_last(&self, id: i64, last: Snapshot) {
        if let Ok(mut consoles) = self.consoles() {
            consoles.insert(id, last.console);
        }
    }

    fn join(&self, id: i64, visit: Visit, now: Snapshot) -> Result<(), CoreError> {
        let memory_limit_mb = now
            .arguments
            .iter()
            .find_map(|a| a.strip_prefix("-Xmx")?.strip_suffix('M')?.parse().ok());
        let cores = now
            .arguments
            .iter()
            .rev()
            .find_map(|a| a.strip_prefix("-XX:ActiveProcessorCount=")?.parse().ok());
        let keeper = visit
            .stream
            .try_clone()
            .map_err(|err| CoreError::message(format!("Failed to start the server: {err}")))?;
        let running = Running {
            info: ProcessInfo {
                pid: now.pid,
                started_at: now.started_at,
                memory_limit_mb,
                cores,
            },
            keeper,
        };
        self.catch_up(id, now.console)?;
        self.lock()?.insert(id, running);
        let manager = self.clone();
        std::thread::spawn(move || manager.listen(id, visit));
        Ok(())
    }

    /// Takes the console as the keeper has it and tells the lines that were
    /// missing, unless Fogat has just opened and has told none.
    fn catch_up(&self, id: i64, console: Console) -> Result<(), CoreError> {
        let missing: Vec<ConsoleLine> = {
            let mut consoles = self.consoles()?;
            let missing = consoles.get(&id).map_or_else(Vec::new, |before| {
                let new = |line: &&ConsoleLine| line.seq >= before.next_seq;
                console.lines.iter().filter(new).cloned().collect()
            });
            consoles.insert(id, console);
            missing
        };
        for line in missing {
            (self.on_line)(id, line);
        }
        Ok(())
    }

    /// Hears a server until it ends.
    fn listen(&self, id: i64, mut visit: Visit) {
        let end = loop {
            match visit.next() {
                Some(Said::Line(line)) => self.record(id, line),
                Some(Said::Ended(end)) => break Some(end),
                Some(Said::Now(_)) => {}
                None => match self.come_back(id) {
                    Ok(again) => visit = again,
                    Err(end) => break end,
                },
            }
        };
        let vanished = end.is_none();
        if let Ok(mut consoles) = self.consoles() {
            // Without news of its end, its keeper was closed by someone else.
            consoles.entry(id).or_default().end = end.or(Some(End {
                at: crate::backups::epoch_now(),
                asked: true,
                clean: false,
                signal: None,
            }));
        }
        if vanished {
            let process = self.process_info(id);
            self.lose(id, process.map(|p| p.started_at), process.map(|p| p.pid));
        }
        let _ = std::fs::remove_file(self.record_path(id));
        if let Ok(mut map) = self.lock() {
            map.remove(&id);
        }
    }

    /// The connection was cut: the server may well still be there.
    fn come_back(&self, id: i64) -> Result<Visit, Option<End>> {
        let (mut refused, mut silent) = (0, 0);
        while refused < 5 && silent < SILENCES {
            match keeper::read_record(&self.record_path(id)) {
                Some(Record::On { port, secret }) => {
                    let (visit, now) = match Visit::begin(port, &secret) {
                        Ok(answer) => answer,
                        Err(shut) => {
                            match shut {
                                Shut::Gone => refused += 1,
                                Shut::Silent => silent += 1,
                            }
                            std::thread::sleep(Duration::from_millis(300));
                            continue;
                        }
                    };
                    if let (Ok(keeper), Ok(mut map)) = (visit.stream.try_clone(), self.lock()) {
                        if let Some(running) = map.get_mut(&id) {
                            running.keeper = keeper;
                        }
                    }
                    let _ = self.catch_up(id, now.console);
                    return Ok(visit);
                }
                Some(Record::Ended(last)) => {
                    let end = last.console.end.clone();
                    let _ = self.catch_up(id, last.console);
                    return Err(end);
                }
                None => return Err(None),
            }
        }
        Err(None)
    }

    /// Servers that closed by themselves since the last time this was asked.
    pub fn new_crashes(&self) -> Vec<i64> {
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

    /// Whether what ended it was the system, with a signal nobody can refuse:
    /// it takes the memory back that way.
    pub fn was_closed_by_system(&self, id: i64) -> bool {
        const KILL: i32 = 9;
        self.consoles().is_ok_and(|consoles| {
            let end = consoles.get(&id).and_then(|console| console.end.as_ref());
            end.is_some_and(|end| !end.asked && end.signal == Some(KILL))
        })
    }

    pub fn process_info(&self, id: i64) -> Option<ProcessInfo> {
        self.lock().ok()?.get(&id).map(|running| running.info)
    }

    pub fn is_running(&self, id: i64) -> bool {
        self.lock().is_ok_and(|map| map.contains_key(&id))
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

    fn record(&self, id: i64, line: ConsoleLine) {
        match self.consoles() {
            Ok(mut consoles) => consoles.entry(id).or_default().add(line.clone()),
            Err(_) => return,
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
        let already = || CoreError::message("This server is already running.".to_string());
        if !self.starting.lock().map_err(locked)?.insert(id) {
            return Err(already());
        }
        let _starting = Starting(self, id);
        // Also if it was left on by a Fogat that did not close well.
        if self.reach(id) != Found::Off {
            return Err(already());
        }
        if !jar.is_file() {
            return Err(CoreError::message(format!(
                "The server file was not found at {}. Please install it again.",
                jar.display()
            )));
        }
        let (run, next_seq) = {
            let mut consoles = self.consoles()?;
            let console = consoles.entry(id).or_default();
            (console.run + 1, console.next_seq)
        };
        let record = self.record_path(id);
        (self.launcher)(&Order {
            dir: dir.to_path_buf(),
            java: java.to_path_buf(),
            arguments: arguments.to_vec(),
            record,
            run,
            next_seq,
        })?;
        // One that ends at once has its end written, and is told as such.
        match keeper::read_record(&self.record_path(id)) {
            Some(Record::On { port, secret }) => match Visit::begin(port, &secret) {
                Ok((visit, now)) => return self.join(id, visit, now),
                Err(_) => self.reach(id),
            },
            _ => self.reach(id),
        };
        Ok(())
    }

    pub fn send_command(&self, id: i64, command: &str) -> Result<(), CoreError> {
        let command = command.trim();
        if command.is_empty() || command.contains('\n') || command.contains('\r') {
            return Err(CoreError::message(
                "Enter a single-line command.".to_string(),
            ));
        }
        self.wish(id, &Wish::Command(command.to_string()))
    }

    fn wish(&self, id: i64, wish: &Wish) -> Result<(), CoreError> {
        let mut map = self.lock()?;
        let running = map
            .get_mut(&id)
            .ok_or_else(|| CoreError::message("This server is not running.".to_string()))?;
        keeper::say(&mut running.keeper, wish)
            .map_err(|err| CoreError::message(format!("Failed to send the command: {err}")))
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
        let _only = self.hold(id, timeout)?;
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

    /// Waits for whoever has it holding its saves now, such as a backup.
    fn hold(&self, id: i64, timeout: Duration) -> Result<Holding<'_>, CoreError> {
        let started_at = Instant::now();
        loop {
            if self.holding.lock().map_err(locked)?.insert(id) {
                return Ok(Holding(self, id));
            }
            if started_at.elapsed() >= timeout {
                return Err(CoreError::message(
                    "The world is being saved or copied. Wait until it finishes and try again."
                        .to_string(),
                ));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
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
        let _ = self.send_command(id, "stop");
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
        if !self.is_running(id) {
            return Ok(false);
        }
        self.wish(id, &Wish::Kill)?;
        if !self.wait_until_stopped(&[id], Duration::from_secs(15)) {
            return Err(CoreError::message(
                "The server could not be forced to stop.".to_string(),
            ));
        }
        Ok(true)
    }

    pub fn running_ids(&self) -> Vec<i64> {
        self.lock()
            .map(|map| map.keys().copied().collect())
            .unwrap_or_default()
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

/// Name and number of a Bedrock player that joins or leaves.
pub(crate) fn bedrock_player(line: &str) -> Option<(&str, &str)> {
    bds::player_in(message_of(line)).map(|(name, xuid, _)| (name, xuid))
}

/// Who joins or leaves, for the servers that do not say their number.
pub(crate) fn mover(line: &str) -> Option<&str> {
    match server_event(line)? {
        ServerEvent::Joined(name) | ServerEvent::Left(name) => Some(name),
        _ => None,
    }
}

fn is_saved_message(line: &str) -> bool {
    let message = message_of(line);
    message.starts_with("Saved the game")
        || message.starts_with("Saved the world")
        // Altay's.
        || message.starts_with("[CONSOLE: Save completed")
}

/// What Minecraft prints when it closes because of an error.
const BROKE: &[&str] = &[
    "This crash report has been saved to",
    "Encountered an unexpected exception",
    "Failed to start the minecraft server",
];

fn server_event(line: &str) -> Option<ServerEvent<'_>> {
    let message = message_of(line);
    if let Some(said) = chorus::message_of(line) {
        return match chorus::player_in(line) {
            Some((name, true)) => Some(ServerEvent::Joined(name)),
            Some((name, false)) => Some(ServerEvent::Left(name)),
            None => said
                .starts_with("started on ")
                .then_some(ServerEvent::Ready),
        };
    }
    if let Some((name, _, joined)) = bds::player_in(message) {
        return Some(if joined {
            ServerEvent::Joined(name)
        } else {
            ServerEvent::Left(name)
        });
    }
    if let Some((name, joined)) = altay::player_in(message) {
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

/// Longest set of colours that is carried from one line to the next.
const LONGEST_STYLE: usize = 256;

/// A code that sets the colour of the letters and nothing else.
fn is_ink(code: &str) -> bool {
    let count = code.split(';').count();
    match code.split(';').next() {
        Some("38") => count == if code.starts_with("38;5;") { 3 } else { 5 },
        Some(one) if count == 1 => {
            matches!(one.parse::<u8>(), Ok(30..=37 | 39 | 90..=97))
        }
        _ => false,
    }
}

/// Separates the text of a line from its colours. A colour lasts until it is
/// changed, even on the following lines: `style` carries it from one to the next.
/// Of all the terminal codes only colours survive; the ones that move the cursor
/// or clear the screen do not.
pub(crate) fn read_colours(input: &str, style: &mut String) -> (String, Option<String>) {
    let mut text = String::with_capacity(input.len());
    let mut styled = String::new();
    let mut coloured = false;
    // What the text written so far ends with.
    let mut written = String::new();
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            if *style != written {
                if !written.is_empty() {
                    styled.push_str("\u{1b}[0m");
                }
                styled.push_str(style);
                written.clone_from(style);
                coloured = true;
            }
            text.push(c);
            styled.push(c);
            continue;
        }
        // CSI sequence: ESC [ params... final byte (@..~).
        // Any other ESC sequence: drop the ESC and one following char.
        if chars.next() != Some('[') {
            continue;
        }
        let mut values = String::new();
        for next in chars.by_ref() {
            if !('@'..='~').contains(&next) {
                values.push(next);
                continue;
            }
            if next == 'm' && values.bytes().all(|b| b.is_ascii_digit() || b == b';') {
                // Nothing before a reset matters any more.
                let resets = values.is_empty() || values == "0" || values.starts_with("0;");
                if resets || style.len() + values.len() > LONGEST_STYLE {
                    style.clear();
                }
                if is_ink(&values) {
                    // It takes the place of the one before.
                    *style = style
                        .split_inclusive('m')
                        .filter(|code| {
                            !is_ink(code.trim_start_matches("\u{1b}[").trim_end_matches('m'))
                        })
                        .collect();
                }
                if !matches!(values.as_str(), "" | "0") && values.len() < LONGEST_STYLE / 2 {
                    style.push_str("\u{1b}[");
                    style.push_str(&values);
                    style.push('m');
                }
            }
            break;
        }
    }
    (text, coloured.then_some(styled))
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
    fn separates_text_and_colours() {
        let mut style = String::new();
        let mut read = |line: &str| read_colours(line, &mut style);
        assert_eq!(read("plain text"), ("plain text".to_string(), None));
        // The colour lasts until the next line says otherwise, as Paper does.
        let (text, styled) = read("\u{1b}[33;1m[12:00:00 WARN]: careful");
        assert_eq!(text, "[12:00:00 WARN]: careful");
        assert_eq!(
            styled.as_deref(),
            Some("\u{1b}[33;1m[12:00:00 WARN]: careful")
        );
        let (_, styled) = read("second half");
        assert_eq!(styled.as_deref(), Some("\u{1b}[33;1msecond half"));
        assert_eq!(
            read("\u{1b}[m[12:00:01 INFO]: calm"),
            ("[12:00:01 INFO]: calm".to_string(), None)
        );
        let (text, styled) = read("a \u{1b}[38;2;1;2;3mb\u{1b}[0m c");
        assert_eq!(text, "a b c");
        assert_eq!(styled.as_deref(), Some("a \u{1b}[38;2;1;2;3mb\u{1b}[0m c"));
        // Nothing that moves the cursor, clears the screen or changes the title.
        assert_eq!(
            read("\u{1b}[2J\u{1b}[1;1H\u{1b}[?25l> ok\u{1b}[K"),
            ("> ok".to_string(), None)
        );
        // Only the last of several colours in a row stays, with what goes with it.
        let (_, styled) = read("\u{1b}[31m\u{1b}[1m\u{1b}[38;2;9;9;9m\u{1b}[38;5;40mx\u{1b}[m");
        assert_eq!(styled.as_deref(), Some("\u{1b}[1m\u{1b}[38;5;40mx"));
        // An endless pile of colours does not grow without limit.
        for _ in 0..500 {
            read("\u{1b}[1m\u{1b}[31mx");
        }
        assert!(style.len() <= LONGEST_STYLE + 8);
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

        fn manager(dir: &Path) -> ProcessManager {
            ProcessManager::within(dir.join("running"), Arc::new(|_, _| {}))
        }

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
            let manager = manager(&dir);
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

            // Turning off the PC is not a crash either.
            let (off, turned_off) = setup("off", "exit 143");
            let pid = turned_off.process_info(1).unwrap().pid;
            let mut told = std::process::Command::new("kill");
            assert!(told.arg(pid.to_string()).status().unwrap().success());
            until("it ends", || !turned_off.is_running(1));
            assert!(turned_off.new_crashes().is_empty());
            let _ = std::fs::remove_dir_all(&off);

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

        fn until(what: &str, check: impl Fn() -> bool) {
            let from = Instant::now();
            while !check() {
                assert!(from.elapsed() < Duration::from_secs(10), "{what}");
                std::thread::sleep(Duration::from_millis(20));
            }
        }

        #[test]
        fn another_fogat_takes_over() {
            let (dir, before) = setup("over", "exit 1");
            before.send_command(1, "one").unwrap();
            let after = manager(&dir);
            assert_eq!(after.find_running(), [1]);
            let (old, new) = (before.status(1), after.status(1));
            assert_eq!(old, new);
            assert!(new.ready && new.players == ["Alex"]);
            assert_eq!(after.history(1), before.history(1));
            assert_eq!(after.process_info(1), before.process_info(1));
            let world = |m: &ProcessManager| {
                m.start(1, &dir, &dir.join("server.jar"), &dir.join("java"), 512)
            };
            assert!(world(&manager(&dir)).is_err(), "it is already on");
            after
                .with_saving_paused(1, Duration::from_secs(5), || Ok(()))
                .unwrap();
            assert!(after.stop(1, Duration::from_secs(10)).unwrap());
            until("the other one hears it too", || !before.is_running(1));
            assert!(after.new_crashes().is_empty(), "it was asked to stop");
            assert!(!dir.join("running/1.json").exists());
            // A new start goes on counting.
            let last = after.history(1).last().map(|l| (l.seq, l.run)).unwrap();
            world(&after).unwrap();
            until("ready again", || after.status(1).ready);
            let first = after.history(1).first().map(|l| (l.seq, l.run)).unwrap();
            assert_eq!(first, (last.0 + 1, last.1 + 1));
            after.kill(1).unwrap();
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn tells_what_happened_while_away() {
            let (dir, first) = setup("away", "echo bye; exit 0");
            // The keeper with nobody listening.
            let path = dir.join("running/1.json");
            let Some(Record::On { port, secret }) = keeper::read_record(&path) else {
                panic!("no way in");
            };
            assert!(Visit::begin(port, "wrong").is_err(), "needs the secret");
            assert!(Visit::begin(port, &secret).is_ok());
            #[cfg(unix)]
            {
                let mode = std::fs::metadata(&path).unwrap().permissions().mode();
                assert_eq!(mode & 0o777, 0o600);
            }
            let ended = std::fs::read(&path).unwrap();
            first.kill(1).unwrap();
            // What it leaves: here a crash, which must be told once.
            let mut last = Console::beginning(4, 10);
            last.print("bye".to_string(), None);
            last.end = Some(End {
                at: 5,
                asked: false,
                clean: false,
                signal: None,
            });
            let last = Record::Ended(Box::new(Snapshot {
                pid: 1,
                started_at: 1,
                arguments: Vec::new(),
                console: last,
            }));
            std::fs::write(&path, serde_json::to_vec(&last).unwrap()).unwrap();
            let after = manager(&dir);
            assert!(after.find_running().is_empty());
            assert_eq!(after.new_crashes(), [1]);
            assert_eq!(after.history(1)[0].text, "bye");
            assert!(!path.exists());
            // Nobody at that port any more, as after turning the PC off.
            std::fs::write(&path, ended).unwrap();
            let later = manager(&dir);
            assert!(later.find_running().is_empty() && later.new_crashes().is_empty());
            assert!(!path.exists());
            let lost = later.take_lost();
            assert!(lost.len() == 1 && lost[0].id == 1 && lost[0].started_at.is_some());
            assert!(later.take_lost().is_empty(), "told once");
            let _ = std::fs::remove_dir_all(&dir);
        }

        /// A phone with too much to do: what is on must not be taken for off.
        #[test]
        fn one_that_does_not_answer_is_not_off() {
            let (dir, first) = setup("silent", "exit 0");
            let path = dir.join("running/1.json");
            let real = std::fs::read(&path).unwrap();
            // It takes the connection, and says nothing.
            let busy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let on = Record::On {
                port: busy.local_addr().unwrap().port(),
                secret: "x".to_string(),
            };
            std::fs::write(&path, serde_json::to_vec(&on).unwrap()).unwrap();
            let after = manager(&dir);
            assert!(after.find_running().is_empty() && path.exists());
            assert!(after.take_lost().is_empty());
            std::fs::write(&path, real).unwrap();
            assert_eq!(after.find_silent(), [1]);
            assert!(after.is_running(1) && after.find_silent().is_empty());
            first.kill(1).unwrap();
            until("the end is heard", || !after.is_running(1));
            assert!(!after.was_closed_by_system(1), "it was asked for");
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn knows_what_the_system_closed() {
            let (dir, server) = setup("system", "exit 0");
            let pid = server.process_info(1).unwrap().pid;
            let group = format!("-{pid}");
            let kill = std::process::Command::new("kill")
                .args(["-9", "--", &group])
                .status();
            assert!(kill.unwrap().success());
            until("the end is heard", || !server.is_running(1));
            assert!(server.was_closed_by_system(1) && server.new_crashes() == [1]);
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
