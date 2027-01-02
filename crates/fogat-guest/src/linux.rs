use crate::dns::Dns;
use std::collections::HashMap;
use std::ffi::CString;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, TcpListener, TcpStream, UdpSocket};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// The same numbers as in crates/fogat-linux.
const PLAYERS_TCP: u32 = 1;
const PLAYERS_UDP: u32 = 2;
const OUTSIDE: u32 = 10;
const CONSOLE: u32 = 11;
const CONTROL: u32 = 12;

/// The game must have an address that is not the one of this same machine, or
/// it announces none. Nobody outside sees it.
const OWN: Ipv4Addr = Ipv4Addr::new(10, 0, 0, 2);
const QUIET: Duration = Duration::from_secs(120);

type Failure = std::io::Error;

fn text(value: &str) -> CString {
    CString::new(value).unwrap_or_default()
}

fn checked(result: libc::c_int) -> Result<libc::c_int, Failure> {
    if result < 0 {
        Err(Failure::last_os_error())
    } else {
        Ok(result)
    }
}

fn mount(what: &str, at: &str, kind: &str) -> Result<(), Failure> {
    let (what, at, kind) = (text(what), text(at), text(kind));
    // SAFETY: the three texts live until it returns, and there is no data.
    checked(unsafe {
        libc::mount(
            what.as_ptr(),
            at.as_ptr(),
            kind.as_ptr(),
            0,
            std::ptr::null(),
        )
    })
    .map(|_| ())
}

fn load_modules() -> Result<(), Failure> {
    // In the order in which they need each other.
    let list = std::fs::read_to_string("/modules/list")?;
    for name in list.split_whitespace() {
        let file = std::fs::File::open(format!("/modules/{name}"))?;
        let none = text("");
        // SAFETY: an open file and an empty text that live until it returns.
        let done =
            unsafe { libc::syscall(libc::SYS_finit_module, file.as_raw_fd(), none.as_ptr(), 0) };
        if done != 0 {
            println!("{name}: {}", Failure::last_os_error());
        }
    }
    Ok(())
}

/// Turns on a network interface, with an address if it needs one.
fn turn_on(name: &str, address: Option<Ipv4Addr>) -> Result<(), Failure> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    // SAFETY: all zeros is a valid value of this structure of plain numbers.
    let mut request: libc::ifreq = unsafe { std::mem::zeroed() };
    for (to, from) in request.ifr_name.iter_mut().zip(name.bytes().take(15)) {
        *to = from as libc::c_char;
    }
    if let Some(address) = address {
        // SAFETY: the same.
        let mut inet: libc::sockaddr_in = unsafe { std::mem::zeroed() };
        inet.sin_family = libc::AF_INET as libc::sa_family_t;
        inet.sin_addr.s_addr = u32::from(address).to_be();
        // SAFETY: the union has room for any of these addresses, and the
        // request lives until each call returns.
        unsafe {
            request.ifr_ifru.ifru_addr =
                std::mem::transmute::<libc::sockaddr_in, libc::sockaddr>(inet);
            checked(libc::ioctl(
                socket.as_raw_fd(),
                libc::SIOCSIFADDR as _,
                &request,
            ))?;
        }
    }
    request.ifr_ifru.ifru_flags = libc::IFF_UP as libc::c_short;
    // SAFETY: the same.
    checked(unsafe { libc::ioctl(socket.as_raw_fd(), libc::SIOCSIFFLAGS as _, &request) })?;
    Ok(())
}

// ---- The channel with the Mac. What std has for local sockets fits it. ----

fn vsock(cid: u32, port: u32) -> Result<(OwnedFd, libc::sockaddr_vm), Failure> {
    // SAFETY: makes a new descriptor, which is of nobody else.
    let socket = unsafe {
        OwnedFd::from_raw_fd(checked(libc::socket(
            libc::AF_VSOCK,
            libc::SOCK_STREAM | libc::SOCK_CLOEXEC,
            0,
        ))?)
    };
    // SAFETY: all zeros is a valid value of this structure of plain numbers.
    let mut address: libc::sockaddr_vm = unsafe { std::mem::zeroed() };
    address.svm_family = libc::AF_VSOCK as libc::sa_family_t;
    address.svm_cid = cid;
    address.svm_port = port;
    Ok((socket, address))
}

const ADDRESS_SIZE: libc::socklen_t = size_of::<libc::sockaddr_vm>() as libc::socklen_t;

fn to_mac(port: u32) -> Result<UnixStream, Failure> {
    let (socket, address) = vsock(libc::VMADDR_CID_HOST, port)?;
    // SAFETY: the address and its size are the ones of this kind of socket.
    checked(unsafe {
        libc::connect(
            socket.as_raw_fd(),
            (&raw const address).cast(),
            ADDRESS_SIZE,
        )
    })?;
    Ok(socket.into())
}

fn from_mac(port: u32, serve: impl Fn(UnixStream) + Send + Sync + 'static) -> Result<(), Failure> {
    let (socket, address) = vsock(libc::VMADDR_CID_ANY, port)?;
    // SAFETY: the address and its size are the ones of this kind of socket.
    unsafe {
        checked(libc::bind(
            socket.as_raw_fd(),
            (&raw const address).cast(),
            ADDRESS_SIZE,
        ))?;
        checked(libc::listen(socket.as_raw_fd(), 64))?;
    }
    let serve = Arc::new(serve);
    std::thread::spawn(move || loop {
        // SAFETY: who comes is not asked for; the descriptor is new.
        let one = unsafe {
            libc::accept4(
                socket.as_raw_fd(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                libc::SOCK_CLOEXEC,
            )
        };
        if one < 0 {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        // SAFETY: just made, and of nobody else.
        let stream = UnixStream::from(unsafe { OwnedFd::from_raw_fd(one) });
        let serve = Arc::clone(&serve);
        std::thread::spawn(move || serve(stream));
    });
    Ok(())
}

/// Plain copies: the shortcut of the kernel that `std::io::copy` takes loses
/// what comes through this kind of channel.
fn pass(from: &mut impl Read, to: &mut impl Write) {
    let mut buffer = vec![0u8; 1 << 16];
    loop {
        match from.read(&mut buffer) {
            Ok(0) => break,
            Ok(length) => {
                if to.write_all(&buffer[..length]).is_err() {
                    break;
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
}

/// Joins both until the two directions are over.
fn join(mac: UnixStream, here: TcpStream) -> Result<(), Failure> {
    let _ = here.set_nodelay(true);
    let (mut mac_reads, mut here_writes) = (mac.try_clone()?, here.try_clone()?);
    let other = std::thread::spawn(move || {
        pass(&mut mac_reads, &mut here_writes);
        let _ = here_writes.shutdown(Shutdown::Write);
    });
    let (mut mac, mut here) = (mac, here);
    pass(&mut here, &mut mac);
    let _ = mac.shutdown(Shutdown::Write);
    let _ = other.join();
    Ok(())
}

// ---- Each part ----

/// What the server connects to: Fogat hears the name and goes there.
fn outside(dns: &Arc<Dns>, port: u16) -> Result<(), Failure> {
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))?;
    let dns = Arc::clone(dns);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let dns = Arc::clone(&dns);
            std::thread::spawn(move || {
                let Ok(IpAddr::V4(at)) = stream.local_addr().map(|a| a.ip()) else {
                    return;
                };
                let Some(name) = dns.name_of(at) else {
                    return;
                };
                if let Ok(mut mac) = to_mac(OUTSIDE) {
                    if writeln!(mac, "{name}:{port}").is_ok() {
                        let _ = join(mac, stream);
                    }
                }
            });
        }
    });
    Ok(())
}

type Flows = Arc<Mutex<HashMap<u32, (Arc<UdpSocket>, Instant)>>>;

/// The packets of all the players, in one stream: who (4 bytes), length (2)
/// and the packet.
fn packets(mac: UnixStream, port: u16) -> Result<(), Failure> {
    let back = Arc::new(Mutex::new(mac.try_clone()?));
    let mut from = BufReader::with_capacity(1 << 16, mac);
    let flows: Flows = Arc::default();
    let mut buffer = vec![0u8; 1 << 16];
    loop {
        let mut head = [0u8; 6];
        from.read_exact(&mut head)?;
        let who = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
        let length = usize::from(u16::from_be_bytes([head[4], head[5]]));
        from.read_exact(&mut buffer[..length])?;
        let Ok(mut all) = flows.lock() else {
            return Ok(());
        };
        let socket = if let Some((socket, seen)) = all.get_mut(&who) {
            *seen = Instant::now();
            Arc::clone(socket)
        } else {
            let socket = Arc::new(UdpSocket::bind((OWN, 0))?);
            socket.connect((OWN, port))?;
            socket.set_read_timeout(Some(QUIET))?;
            all.insert(who, (Arc::clone(&socket), Instant::now()));
            let (back, flows, reads) = (back.clone(), flows.clone(), socket.clone());
            std::thread::spawn(move || answers(who, &reads, &back, &flows));
            socket
        };
        drop(all);
        let _ = socket.send(&buffer[..length]);
    }
}

fn answers(who: u32, socket: &UdpSocket, back: &Mutex<UnixStream>, flows: &Flows) {
    let mut buffer = vec![0u8; 6 + (1 << 16)];
    buffer[..4].copy_from_slice(&who.to_be_bytes());
    loop {
        match socket.recv(&mut buffer[6..]) {
            Ok(length) => {
                let Ok(size) = u16::try_from(length) else {
                    continue;
                };
                buffer[4..6].copy_from_slice(&size.to_be_bytes());
                let sent = back
                    .lock()
                    .is_ok_and(|mut back| back.write_all(&buffer[..6 + length]).is_ok());
                if !sent {
                    break;
                }
            }
            // Nobody listens there yet.
            Err(err) if err.kind() == std::io::ErrorKind::ConnectionRefused => {}
            Err(_) => {
                let used = |(_, seen): &(_, Instant)| seen.elapsed() < QUIET;
                if !flows
                    .lock()
                    .is_ok_and(|all| all.get(&who).is_some_and(used))
                {
                    break;
                }
            }
        }
    }
    if let Ok(mut all) = flows.lock() {
        all.remove(&who);
    }
}

/// The clock stops while the Mac sleeps, and Microsoft does not accept who
/// comes with an old time.
fn set_clock(milliseconds: i64) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0));
    if (now - milliseconds).abs() > 1500 {
        let time = libc::timespec {
            tv_sec: milliseconds / 1000,
            tv_nsec: (milliseconds % 1000) * 1_000_000,
        };
        // SAFETY: a time that lives until it returns.
        unsafe { libc::clock_settime(libc::CLOCK_REALTIME, &time) };
    }
}

/// Memory in MB that this Linux has taken from the Mac, and processor time of
/// the server in ms.
fn used_by(pid: u32) -> Option<(u64, u64)> {
    // Hundredths of a second, in this kernel and in all of them.
    let ticks_of = |pid: u32| -> Option<u64> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
        Some(fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?)
    };
    // With Endstone, the server is a child of it.
    let children = std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children"));
    let children: u64 = children
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|child| ticks_of(child.parse().ok()?))
        .sum();
    let ticks = ticks_of(pid)? + children;
    let memory = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kilobytes = |name: &str| -> Option<u64> {
        let line = memory.lines().find_map(|line| line.strip_prefix(name))?;
        line.split_whitespace().next()?.parse().ok()
    };
    let taken = kilobytes("MemTotal:")?.saturating_sub(kilobytes("MemFree:")?);
    Some((taken / 1024, ticks * 10))
}

/// Endstone's own part, if the server has it.
const ENDSTONE: &str = "/server/.python/endstone";

/// Mojang's server, or the Python that starts it with its plugins.
fn server_command() -> Command {
    if !std::path::Path::new(ENDSTONE).is_dir() {
        return Command::new("/server/bedrock_server");
    }
    let mut command = Command::new("/server/.fogat/python/bin/python3.13");
    command.args(["-m", "endstone", "-s", "/server", "-y", "--no-interactive"]);
    command
}

fn run() -> Result<i32, Failure> {
    mount("proc", "/proc", "proc")?;
    mount("sys", "/sys", "sysfs")?;
    let _ = mount("dev", "/dev", "devtmpfs");
    mount("tmp", "/tmp", "tmpfs")?;
    load_modules()?;
    let told = std::fs::read_to_string("/proc/cmdline")?;
    let option = |name: &str| {
        told.split_whitespace()
            .find_map(|word| word.strip_prefix(name)?.strip_prefix('='))
    };
    let port: u16 = option("fogat.port")
        .and_then(|port| port.parse().ok())
        .ok_or_else(|| Failure::other("no port"))?;
    turn_on("lo", None)?;
    turn_on("dummy0", Some(OWN))?;
    mount("server", "/server", "virtiofs")?;
    if mount("rosetta", "/rosetta", "virtiofs").is_ok() {
        translate()?;
    }

    let dns = Arc::new(Dns::new());
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 53))?;
    let serving = Arc::clone(&dns);
    std::thread::spawn(move || serving.serve(&socket));
    outside(&dns, 443)?;
    outside(&dns, 80)?;
    from_mac(PLAYERS_TCP, move |mac| {
        if let Ok(here) = TcpStream::connect((OWN, port)) {
            let _ = join(mac, here);
        }
    })?;
    from_mac(PLAYERS_UDP, move |mac| {
        let _ = packets(mac, port);
    })?;

    let mut control = to_mac(CONTROL)?;
    let console = to_mac(CONSOLE)?;
    let mut server = server_command()
        .current_dir("/server")
        .env_clear()
        .envs(
            std::path::Path::new(ENDSTONE)
                .is_dir()
                .then_some(("PYTHONPATH", "/server/.python")),
        )
        .env("PATH", "/")
        .env("HOME", "/tmp")
        .env("TZ", option("fogat.tz").unwrap_or("UTC0"))
        .env("SSL_CERT_FILE", "/etc/ssl/certs/ca-certificates.crt")
        .stdin(Stdio::piped())
        .stdout(Stdio::from(OwnedFd::from(console.try_clone()?)))
        .stderr(Stdio::from(OwnedFd::from(console.try_clone()?)))
        .spawn()?;
    if let Some(mut stdin) = server.stdin.take() {
        let mut typed = console;
        std::thread::spawn(move || pass(&mut typed, &mut stdin));
    }
    let clock = BufReader::new(control.try_clone()?);
    std::thread::spawn(move || {
        for line in clock.lines().map_while(Result::ok) {
            if let Some(time) = line.strip_prefix("time ").and_then(|t| t.parse().ok()) {
                set_clock(time);
            }
        }
    });
    let code = loop {
        if let Some(status) = server.try_wait()? {
            break status.code().unwrap_or(1);
        }
        if let Some((memory, processor)) = used_by(server.id()) {
            let _ = writeln!(control, "used {memory} {processor}");
        }
        std::thread::sleep(Duration::from_secs(1));
    };
    let _ = writeln!(control, "ended {code}");
    // Until Fogat has read it, and what is left of the console.
    std::thread::sleep(Duration::from_millis(200));
    Ok(code)
}

/// On a Mac with an Apple chip, its own translator runs the server.
fn translate() -> Result<(), Failure> {
    mount("binfmt_misc", "/proc/sys/fs/binfmt_misc", "binfmt_misc")?;
    std::fs::write(
        "/proc/sys/fs/binfmt_misc/register",
        concat!(
            r":rosetta:M::\x7fELF\x02\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x00\x3e\x00",
            r":\xff\xff\xff\xff\xff\xfe\xfe\x00\xff\xff\xff\xff\xff\xff\xff\xff\xfe\xff\xff\xff",
            ":/rosetta/rosetta:OCF"
        ),
    )
}

pub fn main() {
    if std::process::id() != 1 {
        eprintln!("This is only for the Linux that Fogat starts.");
        std::process::exit(1);
    }
    if let Err(err) = run() {
        println!("Fogat: {err}");
        // Time to be read.
        std::thread::sleep(Duration::from_millis(300));
    }
    // SAFETY: nothing else is running that could lose anything.
    unsafe {
        libc::sync();
        libc::reboot(libc::RB_POWER_OFF);
    }
}
