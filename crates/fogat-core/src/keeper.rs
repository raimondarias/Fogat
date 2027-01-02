//! Keeps a server on while Fogat is closed or being updated. Each server has a
//! small process of its own (Fogat's program with [`ARGUMENT`]) that starts it,
//! holds its console and lasts exactly as long as it does. Fogat talks to it
//! through a connection inside this PC and can leave and come back: what was
//! said meanwhile is waiting there.
//!
//! The way in is a file only this user can read, with the port and a secret
//! that changes on every start. Without the secret, nothing is said nor heard.

use crate::processes::{Console, ConsoleLine, End};
use crate::{bds, endstone, horizon, soulshale, CoreError};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// First argument of Fogat's program when it has to be a keeper.
pub const ARGUMENT: &str = "--keep-server";

/// Messages that may wait for a Fogat that is not reading. Past that it is let
/// go: it can come back and get everything at once.
const WAITING: usize = 5000;
const PATIENCE: Duration = Duration::from_secs(5);

/// What has to be started.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Order {
    pub dir: PathBuf,
    pub java: PathBuf,
    pub arguments: Vec<String>,
    /// Where the way in is written.
    pub record: PathBuf,
    pub run: u64,
    pub next_seq: u64,
}

/// A server as it is right now.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Snapshot {
    pub pid: u32,
    pub started_at: i64,
    pub arguments: Vec<String>,
    pub console: Console,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum Record {
    On {
        port: u16,
        secret: String,
    },
    /// It stopped, with its last words for when Fogat is back.
    Ended(Box<Snapshot>),
}

/// From the keeper to Fogat. The first one is always `Now`.
#[derive(Serialize, Deserialize)]
pub(crate) enum Said {
    Now(Box<Snapshot>),
    Line(ConsoleLine),
    Ended(End),
}

/// From Fogat to the keeper.
#[derive(Serialize, Deserialize)]
pub(crate) enum Wish {
    Command(String),
    Kill,
}

fn plain(err: impl std::fmt::Display) -> CoreError {
    CoreError::message(format!("Failed to start the server: {err}"))
}

/// Nothing here leaves the data half changed, so a panic elsewhere is no reason
/// to abandon the server.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn read_record(path: &Path) -> Option<Record> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn write_record(path: &Path, record: &Record) -> std::io::Result<()> {
    let folder = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(folder)?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))?;
        options.mode(0o600);
    }
    let draft = path.with_extension("tmp");
    let _ = std::fs::remove_file(&draft);
    let mut file = options.open(&draft)?;
    file.write_all(&serde_json::to_vec(record)?)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&draft, path)
}

fn new_secret() -> Result<String, CoreError> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(plain)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Takes the same time however much of it is right.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// One message per line.
pub(crate) fn say(stream: &mut impl Write, what: &impl Serialize) -> std::io::Result<()> {
    let mut text = serde_json::to_vec(what)?;
    text.push(b'\n');
    stream.write_all(&text)
}

fn hear<T: serde::de::DeserializeOwned>(source: &mut impl BufRead) -> Option<T> {
    let mut text = Vec::new();
    source.read_until(b'\n', &mut text).ok()?;
    serde_json::from_slice(&text).ok()
}

/// Why a keeper did not open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shut {
    /// Nobody is there any more.
    Gone,
    /// It is there, but did not answer in time: a phone with too much to do.
    Silent,
}

impl From<std::io::Error> for Shut {
    fn from(err: std::io::Error) -> Self {
        use std::io::ErrorKind::{TimedOut, WouldBlock};
        match err.kind() {
            TimedOut | WouldBlock => Self::Silent,
            _ => Self::Gone,
        }
    }
}

/// Fogat's end of the connection.
pub(crate) struct Visit {
    pub stream: TcpStream,
    source: BufReader<TcpStream>,
}

impl Visit {
    pub fn begin(port: u16, secret: &str) -> Result<(Self, Snapshot), Shut> {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let mut stream = TcpStream::connect_timeout(&address, PATIENCE)?;
        let _ = stream.set_nodelay(true);
        stream.set_write_timeout(Some(PATIENCE))?;
        stream.set_read_timeout(Some(PATIENCE))?;
        say(&mut stream, &secret)?;
        let mut source = BufReader::new(stream.try_clone()?);
        let mut text = Vec::new();
        source.read_until(b'\n', &mut text)?;
        let Ok(Said::Now(now)) = serde_json::from_slice(&text) else {
            return Err(Shut::Gone);
        };
        stream.set_read_timeout(None)?;
        Ok((Self { stream, source }, *now))
    }

    /// `None` when the connection is over.
    pub fn next(&mut self) -> Option<Said> {
        hear(&mut self.source)
    }
}

/// Starts a keeper with Fogat's own program and waits until its server is on.
pub fn launch(program: &Path, order: &Order) -> Result<(), CoreError> {
    let mut command = Command::new(program);
    command
        .arg(ARGUMENT)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // Not inside the installed app, which an update replaces.
    if let Some(folder) = order.record.parent() {
        std::fs::create_dir_all(folder).map_err(plain)?;
        command.current_dir(folder);
    }
    apart(&mut command);
    let mut child = command.spawn().map_err(plain)?;
    let sent = match child.stdin.take() {
        Some(mut stdin) => say(&mut stdin, order),
        None => Ok(()),
    };
    let answer = child
        .stdout
        .take()
        .and_then(|stdout| hear::<Result<(), String>>(&mut BufReader::new(stdout)));
    // So that it does not stay as a zombie when it ends.
    std::thread::spawn(move || child.wait());
    sent.map_err(plain)?;
    match answer {
        Some(Ok(())) => Ok(()),
        Some(Err(text)) => Err(CoreError::message(text)),
        None => Err(plain("the process that keeps it on did not answer")),
    }
}

/// No window, and its own group: a Ctrl+C or signal meant for whoever starts it
/// must not reach it.
fn apart(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
}

/// The whole life of a keeper process. Returns its exit code.
pub fn run() -> i32 {
    let order = hear::<Order>(&mut std::io::stdin().lock());
    let begun = match order {
        Some(order) => Keeper::begin(order),
        None => Err(plain("there is nothing to start")),
    };
    let answer = begun.as_ref().map(|_| ()).map_err(ToString::to_string);
    let mut stdout = std::io::stdout().lock();
    let _ = say(&mut stdout, &answer).and_then(|()| stdout.flush());
    drop(stdout);
    match begun {
        Ok(keeper) => {
            keeper.tend();
            0
        }
        Err(_) => 1,
    }
}

struct State {
    now: Snapshot,
    visitors: Vec<SyncSender<Arc<[u8]>>>,
}

impl State {
    fn tell(&mut self, what: &Said) {
        let Ok(mut text) = serde_json::to_vec(what) else {
            return;
        };
        text.push(b'\n');
        let text: Arc<[u8]> = text.into();
        self.visitors
            .retain(|visitor| visitor.try_send(Arc::clone(&text)).is_ok());
    }
}

struct Shared {
    state: Mutex<State>,
    /// Apart: a server that does not read must not stop its console.
    stdin: Mutex<Option<ChildStdin>>,
    child: Mutex<Child>,
    writers: Mutex<Vec<JoinHandle<()>>>,
    bedrock_dir: Option<PathBuf>,
}

pub(crate) struct Keeper {
    shared: Arc<Shared>,
    readers: Vec<JoinHandle<()>>,
    record: PathBuf,
}

impl Keeper {
    pub fn begin(order: Order) -> Result<Self, CoreError> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(plain)?;
        let port = listener.local_addr().map_err(plain)?.port();
        let secret = new_secret()?;
        // Before the server: one that is on without a way in could not be stopped.
        let on = Record::On {
            port,
            secret: secret.clone(),
        };
        write_record(&order.record, &on).map_err(plain)?;
        let mut child = match command_for(&order).spawn() {
            Ok(child) => child,
            Err(err) => {
                let _ = std::fs::remove_file(&order.record);
                return Err(plain(err));
            }
        };
        let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                now: Snapshot {
                    pid: child.id(),
                    started_at: crate::backups::epoch_now(),
                    arguments: order.arguments,
                    console: Console::beginning(order.run, order.next_seq),
                },
                visitors: Vec::new(),
            }),
            stdin: Mutex::new(child.stdin.take()),
            child: Mutex::new(child),
            writers: Mutex::default(),
            bedrock_dir: bds::is_bedrock(&order.dir).then_some(order.dir),
        });
        let mut readers = Vec::new();
        if let Some(stdout) = stdout {
            let shared = Arc::clone(&shared);
            readers.push(std::thread::spawn(move || shared.read_console(stdout)));
        }
        if let Some(stderr) = stderr {
            let shared = Arc::clone(&shared);
            readers.push(std::thread::spawn(move || shared.read_console(stderr)));
        }
        let door = Arc::clone(&shared);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else {
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                };
                let (shared, secret) = (Arc::clone(&door), secret.clone());
                std::thread::spawn(move || shared.attend(stream, &secret));
            }
        });
        Ok(Self {
            shared,
            readers,
            record: order.record,
        })
    }

    /// Until the server ends.
    pub fn tend(self) {
        let (clean, told, signal) = loop {
            match lock(&self.shared.child).try_wait() {
                Ok(None) => {}
                Ok(Some(status)) => break (status.success(), was_told(status), signal_of(status)),
                Err(_) => break (false, false, None),
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        // Its last lines may still be on the way.
        wait_for(&self.readers, Duration::from_secs(2));
        let mut state = lock(&self.shared.state);
        let end = End {
            at: crate::backups::epoch_now(),
            asked: state.now.console.asked || told,
            clean,
            signal,
        };
        state.now.console.end = Some(end.clone());
        // First the file: whoever hears it may delete it at once.
        let ended = Record::Ended(Box::new(state.now.clone()));
        if write_record(&self.record, &ended).is_err() {
            let _ = std::fs::remove_file(&self.record);
        }
        state.tell(&Said::Ended(end));
        state.visitors.clear();
        drop(state);
        let writers = std::mem::take(&mut *lock(&self.shared.writers));
        wait_for(&writers, PATIENCE);
    }
}

/// The system asked it to end, as when the PC is turned off: not a crash.
fn was_told(status: std::process::ExitStatus) -> bool {
    const TERMINATE: i32 = 15;
    // Java saves the world first and ends with the other one.
    signal_of(status) == Some(TERMINATE) || status.code() == Some(128 + TERMINATE)
}

/// What the system closed it with, without letting it say anything.
fn signal_of(status: std::process::ExitStatus) -> Option<i32> {
    #[cfg(unix)]
    return std::os::unix::process::ExitStatusExt::signal(&status);
    #[cfg(not(unix))]
    {
        let _ = status;
        None
    }
}

fn wait_for(threads: &[JoinHandle<()>], limit: Duration) {
    let from = Instant::now();
    while from.elapsed() < limit && !threads.iter().all(JoinHandle::is_finished) {
        std::thread::sleep(Duration::from_millis(10));
    }
}

impl Shared {
    fn read_console(&self, source: impl Read) {
        let mut reader = BufReader::new(source);
        let mut raw = Vec::new();
        let mut style = String::new();
        loop {
            raw.clear();
            // Bytes, not `lines()`: one invalid character must not end the console.
            match reader.read_until(b'\n', &mut raw) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            let text = String::from_utf8_lossy(&raw);
            let text = text.trim_end_matches(['\r', '\n']);
            let (text, styled) = crate::processes::read_colours(text, &mut style);
            if let Some(dir) = &self.bedrock_dir {
                // Its files do not say who has joined.
                if let Some((name, xuid)) = crate::processes::bedrock_player(&text) {
                    bds::remember(dir, name, xuid);
                } else if let Some(name) = crate::processes::mover(&text) {
                    let key = format!("{}{}", bds::UNKNOWN, name.to_lowercase());
                    bds::remember(dir, name, &key);
                }
            }
            let mut state = lock(&self.state);
            let line = state.now.console.print(text, styled);
            state.tell(&Said::Line(line));
        }
    }

    fn attend(&self, mut stream: TcpStream, secret: &str) {
        let _ = stream.set_nodelay(true);
        if stream.set_read_timeout(Some(PATIENCE)).is_err()
            || stream.set_write_timeout(Some(PATIENCE)).is_err()
        {
            return;
        }
        let Ok(copy) = stream.try_clone() else {
            return;
        };
        let mut source = BufReader::new(copy);
        let given = hear::<String>(&mut (&mut source).take(200));
        if !given.is_some_and(|given| same(&given, secret)) {
            return;
        }
        if stream.set_read_timeout(None).is_err() {
            return;
        }
        let (visitor, messages): (_, Receiver<Arc<[u8]>>) = sync_channel(WAITING);
        {
            // Together, so that no line is missing nor comes twice.
            let mut state = lock(&self.state);
            // Too late: how it ended is already in the file.
            if state.now.console.end.is_some() {
                return;
            }
            let Ok(mut now) = serde_json::to_vec(&Said::Now(Box::new(state.now.clone()))) else {
                return;
            };
            now.push(b'\n');
            if visitor.try_send(now.into()).is_err() {
                return;
            }
            state.visitors.push(visitor);
        }
        let writer = std::thread::spawn(move || {
            for message in messages {
                if stream.write_all(&message).is_err() {
                    break;
                }
            }
            let _ = stream.shutdown(Shutdown::Both);
        });
        lock(&self.writers).retain(|w| !w.is_finished());
        lock(&self.writers).push(writer);
        while let Some(wish) = hear::<Wish>(&mut source) {
            self.grant(wish);
        }
    }

    fn grant(&self, wish: Wish) {
        match wish {
            Wish::Command(command) => {
                if matches!(command.trim_start_matches('/'), "stop" | "restart") {
                    lock(&self.state).now.console.asked = true;
                }
                if let Some(stdin) = lock(&self.stdin).as_mut() {
                    let _ = writeln!(stdin, "{command}").and_then(|()| stdin.flush());
                }
            }
            Wish::Kill => {
                lock(&self.state).now.console.asked = true;
                let mut child = lock(&self.child);
                // Only while it is not over: its number could be someone else's.
                if matches!(child.try_wait(), Ok(None)) {
                    kill_tree(child.id());
                    let _ = child.kill();
                }
            }
        }
    }
}

/// Paper and its family, Forge and NeoForge only colour their console when they
/// see a terminal. These ask for it anyway; the rest ignore them.
const COLOURS: [&str; 3] = [
    "-Dterminal.ansi=true",
    "-Dterminal.jline=false",
    "-Dnet.kyori.ansi.colorLevel=truecolor",
];

fn command_for(order: &Order) -> Command {
    let bedrock = bds::is_bedrock(&order.dir);
    let mut command = crate::java::command(&order.java);
    if soulshale::is_program(&order.java) {
        // The same question, asked its way.
        command.env("SOULSHALE_COLOR", "always");
        command.envs(soulshale::environment(&order.dir));
    } else if horizon::is_program(&order.java) {
        command.envs(horizon::ENVIRONMENT);
        #[cfg(target_os = "android")]
        command.env(horizon::ENGINE, horizon::engine(&order.java));
    } else if !bedrock {
        // First: whoever sets them in their own options has the last word.
        command.args(COLOURS);
    }
    command
        .args(&order.arguments)
        .current_dir(&order.dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Forge and NeoForge start a second Java by themselves: it has to be
    // this same one, not whatever the PC has (or does not have) installed.
    if let Some(bin) = order.java.parent() {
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
    if endstone::is_here(&order.dir) {
        command.envs(endstone::environment(&order.dir));
    }
    #[cfg(target_os = "android")]
    if bedrock {
        command.envs(crate::box64::environment(&order.java, &order.dir));
    }
    #[cfg(not(target_os = "android"))]
    if bedrock {
        // Mojang's own instructions for Linux: its libraries are here.
        command.env("LD_LIBRARY_PATH", &order.dir);
    }
    // The server is always stopped with `stop`, never with a signal.
    apart(&mut command);
    command
}

/// Also ends the second Java that Forge and NeoForge start; otherwise it would
/// keep the world open after a forced close.
fn kill_tree(pid: u32) {
    #[cfg(unix)]
    let mut command = {
        // The server leads its own process group (see `apart`).
        let mut command = Command::new("kill");
        command.args(["-9", "--", &format!("-{pid}")]);
        command
    };
    #[cfg(windows)]
    let mut command = {
        let mut command = Command::new("taskkill");
        command.args(["/PID", &pid.to_string(), "/T", "/F"]);
        apart(&mut command);
        command
    };
    let _ = command.stdout(Stdio::null()).stderr(Stdio::null()).status();
}
