use crate::{relay, usage_file, Machine, KERNEL, START};
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{define_class, msg_send, AnyThread, DefinedClass};
use objc2_foundation::{NSArray, NSError, NSObject, NSObjectProtocol, NSString, NSURL};
use objc2_virtualization::*;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::os::fd::{BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime};

// The same numbers as in crates/fogat-guest.
const PLAYERS_TCP: u32 = 1;
const PLAYERS_UDP: u32 = 2;
const OUTSIDE: u32 = 10;
const CONSOLE: u32 = 11;
const CONTROL: u32 = 12;
const QUIET: Duration = Duration::from_secs(120);

/// How the server ended, once it has.
static ENDED: AtomicI32 = AtomicI32::new(-1);
static WAS_TOLD: AtomicBool = AtomicBool::new(false);
/// Where its commands are written.
static TYPED: OnceLock<UnixStream> = OnceLock::new();
/// The end of who saves everything after being told to by the system.
const TOLD: i32 = 128 + libc::SIGTERM;

pub fn is_possible() -> bool {
    // First the version: before it, there is nothing to ask to.
    if !objc2::available!(macos = 13.0) {
        return false;
    }
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: only asks.
        let translator = unsafe { VZLinuxRosettaDirectoryShare::availability() };
        if translator == VZLinuxRosettaAvailability::NotSupported {
            return false;
        }
    }
    // SAFETY: only asks.
    unsafe { VZVirtualMachine::isSupported() }
}

/// The only end of this program.
fn finish(code: i32) -> ! {
    let _ = std::fs::remove_file(usage_file(std::process::id()));
    let told = WAS_TOLD.load(Ordering::SeqCst);
    std::process::exit(if told { TOLD } else { code })
}

fn fail(what: &str) -> ! {
    // The console of the server, which is what the person sees.
    println!("Fogat: {what}");
    finish(1)
}

fn said(error: *mut NSError) -> String {
    // SAFETY: either nothing or an error that lives during the call.
    unsafe { error.as_ref() }.map_or_else(String::new, |e| e.localizedDescription().to_string())
}

// ---- The channel ----

/// Only ever used in the main queue, where the machine lives.
struct InQueue<T>(T);
// SAFETY: see above; every use is inside a block of that queue.
unsafe impl<T> Send for InQueue<T> {}
// SAFETY: the same.
unsafe impl<T> Sync for InQueue<T> {}

static DEVICE: OnceLock<InQueue<Retained<VZVirtioSocketDevice>>> = OnceLock::new();

/// A descriptor of our own: the one of the connection closes with it.
fn stream_of(connection: &VZVirtioSocketConnection) -> Option<UnixStream> {
    // SAFETY: the connection is open while there is a reference to it.
    let descriptor = unsafe { connection.fileDescriptor() };
    if descriptor < 0 {
        return None;
    }
    // SAFETY: the same.
    let own: OwnedFd = unsafe { BorrowedFd::borrow_raw(descriptor) }
        .try_clone_to_owned()
        .ok()?;
    let stream = UnixStream::from(own);
    stream.set_nonblocking(false).ok()?;
    Some(stream)
}

fn to_linux(port: u32) -> Option<UnixStream> {
    let (tell, told) = channel();
    DispatchQueue::main().exec_async(move || {
        let Some(device) = DEVICE.get() else {
            return;
        };
        let done = RcBlock::new(
            move |connection: *mut VZVirtioSocketConnection, _: *mut NSError| {
                // SAFETY: either nothing or a connection that lives during the call.
                let _ = tell.send(unsafe { connection.as_ref() }.and_then(stream_of));
            },
        );
        // SAFETY: in the queue of the machine.
        unsafe { device.0.connectToPort_completionHandler(port, &done) };
    });
    told.recv_timeout(Duration::from_secs(10)).ok().flatten()
}

struct Door {
    port: u32,
    visitors: Sender<(u32, UnixStream)>,
}

define_class!(
    // SAFETY: NSObject asks for nothing, and it has no Drop.
    #[unsafe(super(NSObject))]
    #[ivars = Door]
    struct Doorman;

    unsafe impl NSObjectProtocol for Doorman {}

    unsafe impl VZVirtioSocketListenerDelegate for Doorman {
        #[unsafe(method(listener:shouldAcceptNewConnection:fromSocketDevice:))]
        fn accept(
            &self,
            _: &VZVirtioSocketListener,
            connection: &VZVirtioSocketConnection,
            _: &VZVirtioSocketDevice,
        ) -> bool {
            let door = self.ivars();
            stream_of(connection).is_some_and(|s| door.visitors.send((door.port, s)).is_ok())
        }
    }
);

struct Nothing;

define_class!(
    // SAFETY: NSObject asks for nothing, and it has no Drop.
    #[unsafe(super(NSObject))]
    #[ivars = Nothing]
    struct Watcher;

    unsafe impl NSObjectProtocol for Watcher {}

    unsafe impl VZVirtualMachineDelegate for Watcher {
        #[unsafe(method(guestDidStopVirtualMachine:))]
        fn stopped(&self, _: &VZVirtualMachine) {
            finish(match ENDED.load(Ordering::SeqCst) {
                -1 => 1,
                code => code,
            });
        }

        #[unsafe(method(virtualMachine:didStopWithError:))]
        fn failed(&self, _: &VZVirtualMachine, error: &NSError) {
            fail(&error.localizedDescription().to_string());
        }
    }
);

impl Doorman {
    fn new(port: u32, visitors: Sender<(u32, UnixStream)>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Door { port, visitors });
        // SAFETY: the usual beginning of an NSObject.
        unsafe { msg_send![super(this), init] }
    }
}

impl Watcher {
    fn new() -> Retained<Self> {
        let this = Self::alloc().set_ivars(Nothing);
        // SAFETY: the usual beginning of an NSObject.
        unsafe { msg_send![super(this), init] }
    }
}

// ---- What comes from the server ----

fn answer(port: u32, stream: UnixStream) {
    match port {
        OUTSIDE => outside(stream),
        CONSOLE => console(stream),
        _ => control(&stream),
    }
}

/// The server wants to talk to somebody on the Internet.
fn outside(linux: UnixStream) {
    let Ok(reader) = linux.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(reader);
    let mut target = String::new();
    if reader.by_ref().take(300).read_line(&mut target).is_err() {
        return;
    }
    let Ok(there) = TcpStream::connect(target.trim()) else {
        return;
    };
    let _ = there.set_nodelay(true);
    let (Ok(mut to_there), mut from_there) = (there.try_clone(), there) else {
        return;
    };
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut reader, &mut to_there);
        let _ = to_there.shutdown(Shutdown::Write);
    });
    let mut linux = linux;
    let _ = std::io::copy(&mut from_there, &mut linux);
    let _ = linux.shutdown(Shutdown::Write);
}

fn console(linux: UnixStream) {
    if let Ok(mut typed) = linux.try_clone() {
        if let Ok(also) = typed.try_clone() {
            let _ = TYPED.set(also);
        }
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut std::io::stdin().lock(), &mut typed);
        });
    }
    let mut linux = linux;
    let mut buffer = [0u8; 8192];
    while let Ok(length) = linux.read(&mut buffer) {
        let mut out = std::io::stdout().lock();
        if length == 0 || out.write_all(&buffer[..length]).is_err() || out.flush().is_err() {
            break;
        }
    }
}

fn control(linux: &UnixStream) {
    if let Ok(mut clock) = linux.try_clone() {
        std::thread::spawn(move || loop {
            let now = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis());
            if writeln!(clock, "time {now}").is_err() {
                break;
            }
            std::thread::sleep(Duration::from_secs(5));
        });
    }
    let file = usage_file(std::process::id());
    for line in BufReader::new(linux).lines().map_while(Result::ok) {
        if let Some(used) = line.strip_prefix("used ") {
            let _ = std::fs::write(&file, used);
        } else if let Some(code) = line.strip_prefix("ended ").and_then(|c| c.parse().ok()) {
            ENDED.store(code, Ordering::SeqCst);
            std::thread::spawn(move || {
                // It turns itself off right after; this is in case it cannot.
                std::thread::sleep(Duration::from_secs(10));
                finish(code);
            });
        }
    }
}

// ---- The players ----

/// The same door for both versions of the protocol, when the Mac has both.
fn everywhere(port: u16) -> [SocketAddr; 2] {
    [
        (Ipv6Addr::UNSPECIFIED, port).into(),
        (Ipv4Addr::UNSPECIFIED, port).into(),
    ]
}

fn players(port: u16) -> std::io::Result<()> {
    let doors = TcpListener::bind(&everywhere(port)[..])?;
    let packets = UdpSocket::bind(&everywhere(port)[..])?;
    std::thread::spawn(move || {
        for player in doors.incoming().flatten() {
            std::thread::spawn(move || joining(player));
        }
    });
    std::thread::spawn(move || playing(&Arc::new(packets)));
    Ok(())
}

fn joining(player: TcpStream) -> Option<()> {
    let _ = player.set_nodelay(true);
    let at = player.local_addr().ok()?;
    let at = SocketAddr::new(at.ip().to_canonical(), at.port());
    let linux = to_linux(PLAYERS_TCP)?;
    let (mut asks, mut to_linux) = (player.try_clone().ok()?, linux.try_clone().ok()?);
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut asks, &mut to_linux);
        let _ = to_linux.shutdown(Shutdown::Write);
    });
    let mut player = player;
    let _ = relay::replies(&mut BufReader::new(linux), &mut player, at);
    let _ = player.shutdown(Shutdown::Both);
    Some(())
}

#[derive(Default)]
struct Players {
    last: u32,
    numbers: HashMap<SocketAddr, (u32, Instant)>,
    addresses: HashMap<u32, SocketAddr>,
}

impl Players {
    fn number_of(&mut self, address: SocketAddr) -> u32 {
        let now = Instant::now();
        if let Some((number, seen)) = self.numbers.get_mut(&address) {
            *seen = now;
            return *number;
        }
        let gone = |seen: &Instant| now.duration_since(*seen) > QUIET;
        self.numbers.retain(|_, (_, seen)| !gone(seen));
        let numbers: Vec<u32> = self.numbers.values().map(|(number, _)| *number).collect();
        self.addresses.retain(|number, _| numbers.contains(number));
        self.last = self.last.wrapping_add(1);
        self.numbers.insert(address, (self.last, now));
        self.addresses.insert(self.last, address);
        self.last
    }
}

/// The packets of the game. The channel is opened again if it breaks.
fn playing(socket: &Arc<UdpSocket>) {
    let known: Arc<Mutex<Players>> = Arc::default();
    let mut buffer = vec![0u8; 6 + (1 << 16)];
    let mut linux: Option<UnixStream> = None;
    loop {
        let Ok((length, from)) = socket.recv_from(&mut buffer[6..]) else {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        let Ok(size) = u16::try_from(length) else {
            continue;
        };
        if linux.is_none() {
            linux = to_linux(PLAYERS_UDP);
            if let Some(reads) = linux.as_ref().and_then(|l| l.try_clone().ok()) {
                let (socket, known) = (Arc::clone(socket), Arc::clone(&known));
                std::thread::spawn(move || packets_back(reads, &socket, &known));
            }
        }
        let Some(stream) = linux.as_mut() else {
            continue;
        };
        let number = known
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .number_of(from);
        buffer[..4].copy_from_slice(&number.to_be_bytes());
        buffer[4..6].copy_from_slice(&size.to_be_bytes());
        if stream.write_all(&buffer[..6 + length]).is_err() {
            linux = None;
        }
    }
}

fn packets_back(linux: UnixStream, socket: &UdpSocket, known: &Mutex<Players>) {
    let mut linux = BufReader::with_capacity(1 << 16, linux);
    let mut buffer = vec![0u8; 1 << 16];
    let mut head = [0u8; 6];
    while linux.read_exact(&mut head).is_ok() {
        let number = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        let length = usize::from(u16::from_be_bytes([head[4], head[5]]));
        if linux.read_exact(&mut buffer[..length]).is_err() {
            break;
        }
        let to = known
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .addresses
            .get(&number)
            .copied();
        if let Some(to) = to {
            let _ = socket.send_to(&buffer[..length], to);
        }
    }
}

// ---- The machine ----

/// The time zone, as the C library of Linux reads it: with the sign changed.
fn time_zone() -> String {
    // SAFETY: a plain structure that is filled in here, and the time of now.
    let seconds = unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut local: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut local).is_null() {
            0
        } else {
            local.tm_gmtoff
        }
    };
    let sign = if seconds > 0 { "-" } else { "" };
    let minutes = seconds.abs() / 60;
    format!("LOC{sign}{}:{:02}", minutes / 60, minutes % 60)
}

fn url(path: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
}

fn shared(tag: &str, share: &VZDirectoryShare) -> Retained<VZDirectorySharingDeviceConfiguration> {
    // SAFETY: a new configuration, of nobody else yet.
    unsafe {
        let device = VZVirtioFileSystemDeviceConfiguration::initWithTag(
            VZVirtioFileSystemDeviceConfiguration::alloc(),
            &NSString::from_str(tag),
        );
        device.setShare(Some(share));
        Retained::into_super(device)
    }
}

/// The translator of Apple, which macOS downloads the first time.
#[cfg(target_arch = "aarch64")]
fn translator() -> Retained<VZDirectorySharingDeviceConfiguration> {
    // SAFETY: only asks, and waits for the answer.
    unsafe {
        if VZLinuxRosettaDirectoryShare::availability() == VZLinuxRosettaAvailability::NotInstalled
        {
            let (tell, told) = channel();
            let done = RcBlock::new(move |error: *mut NSError| {
                let _ = tell.send(said(error));
            });
            VZLinuxRosettaDirectoryShare::installRosettaWithCompletionHandler(&done);
            match told.recv() {
                Ok(error) if error.is_empty() => {}
                Ok(error) => fail(&error),
                Err(err) => fail(&err.to_string()),
            }
        }
        match VZLinuxRosettaDirectoryShare::initWithError(VZLinuxRosettaDirectoryShare::alloc()) {
            Ok(share) => shared("rosetta", &share),
            Err(error) => fail(&error.localizedDescription().to_string()),
        }
    }
}

fn configuration(machine: &Machine<'_>) -> Retained<VZVirtualMachineConfiguration> {
    let told = format!(
        "quiet loglevel=0 panic=-1 fogat.port={} fogat.tz={}",
        machine.port,
        time_zone()
    );
    // SAFETY: objects made here, each used as its documentation says.
    unsafe {
        let start = VZLinuxBootLoader::initWithKernelURL(
            VZLinuxBootLoader::alloc(),
            &url(&machine.image.join(KERNEL)),
        );
        start.setInitialRamdiskURL(Some(&url(&machine.image.join(START))));
        start.setCommandLine(&NSString::from_str(&told));
        let all = VZVirtualMachineConfiguration::new();
        all.setBootLoader(Some(&start));
        all.setMemorySize(machine.memory_mb << 20);
        all.setCPUCount(machine.cores.max(1));
        all.setEntropyDevices(&NSArray::from_retained_slice(&[Retained::into_super(
            VZVirtioEntropyDeviceConfiguration::new(),
        )]));
        all.setSocketDevices(&NSArray::from_retained_slice(&[Retained::into_super(
            VZVirtioSocketDeviceConfiguration::new(),
        )]));
        let folder = VZSharedDirectory::initWithURL_readOnly(
            VZSharedDirectory::alloc(),
            &url(machine.server),
            false,
        );
        let folder =
            VZSingleDirectoryShare::initWithDirectory(VZSingleDirectoryShare::alloc(), &folder);
        let folders = [
            shared("server", &folder),
            #[cfg(target_arch = "aarch64")]
            translator(),
        ];
        all.setDirectorySharingDevices(&NSArray::from_retained_slice(&folders));
        if let Err(error) = all.validateWithError() {
            fail(&error.localizedDescription().to_string());
        }
        all
    }
}

/// When the Mac is turned off everybody is asked to end. Doing it at once would
/// be like pulling the plug of that Linux: first the server saves its world.
fn end_well_when_told() {
    // SAFETY: before any other thread, so all of them leave the signal to this.
    let signals = unsafe {
        let mut signals: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut signals);
        libc::sigaddset(&mut signals, libc::SIGTERM);
        libc::pthread_sigmask(libc::SIG_BLOCK, &signals, std::ptr::null_mut());
        signals
    };
    std::thread::spawn(move || {
        let mut which = 0;
        // SAFETY: both live until it returns.
        unsafe { libc::sigwait(&signals, &mut which) };
        let Some(mut typed) = TYPED.get() else {
            finish(TOLD);
        };
        if typed.write_all(b"stop\n").is_err() {
            finish(TOLD);
        }
        WAS_TOLD.store(true, Ordering::SeqCst);
        std::thread::sleep(Duration::from_secs(20));
        finish(TOLD);
    });
}

pub fn run(machine: &Machine<'_>) -> ! {
    end_well_when_told();
    if let Err(err) = players(machine.port) {
        fail(&format!("port {}: {err}", machine.port));
    }
    let all = configuration(machine);
    let (visitors, visits) = channel();
    std::thread::spawn(move || {
        for (port, stream) in visits {
            std::thread::spawn(move || answer(port, stream));
        }
    });
    // SAFETY: made and started before its queue runs anything, which begins
    // below. Nothing made here is ever freed: this program ends with it.
    unsafe {
        let linux = VZVirtualMachine::initWithConfiguration(VZVirtualMachine::alloc(), &all);
        let watcher = Watcher::new();
        linux.setDelegate(Some(ProtocolObject::from_ref(&*watcher)));
        let device = linux
            .socketDevices()
            .firstObject()
            .and_then(|device| device.downcast::<VZVirtioSocketDevice>().ok());
        let Some(device) = device else {
            fail("no channel");
        };
        for port in [OUTSIDE, CONSOLE, CONTROL] {
            let doorman = Doorman::new(port, visitors.clone());
            let listener = VZVirtioSocketListener::new();
            listener.setDelegate(Some(ProtocolObject::from_ref(&*doorman)));
            device.setSocketListener_forPort(&listener, port);
            std::mem::forget((doorman, listener));
        }
        let _ = DEVICE.set(InQueue(device));
        let started = RcBlock::new(|error: *mut NSError| {
            if !error.is_null() {
                fail(&said(error));
            }
        });
        linux.startWithCompletionHandler(&started);
        std::mem::forget((linux, watcher));
    }
    dispatch2::dispatch_main()
}
