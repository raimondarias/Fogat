//! What this PC is like: memory, cores, name and home address.

use std::net::{IpAddr, Ipv4Addr};

/// Prudent suggestion based on the total available memory.
pub fn suggested_ram_mb(total_mb: u64) -> u64 {
    if cfg!(target_os = "android") {
        return phone_ram_mb(total_mb);
    }
    match total_mb {
        0..=3071 => 1024,
        3072..=6143 => 2048,
        6144..=12287 => 4096,
        _ => 8192,
    }
}

/// Android keeps about half for itself, and closes whatever takes too much.
fn phone_ram_mb(total_mb: u64) -> u64 {
    (total_mb / 4 / 256 * 256).clamp(768, 3072)
}

/// Processor cores of this computer.
pub fn cpu_cores() -> usize {
    std::thread::available_parallelism().map_or(1, |cores| cores.get())
}

pub fn total_memory_mb() -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("sysctl")
            .args(["-n", "hw.memsize"])
            .output()
            .ok()?;
        let bytes: u64 = String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse()
            .ok()?;
        Some(bytes / 1024 / 1024)
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        let text = std::fs::read_to_string("/proc/meminfo").ok()?;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
                return Some(kb / 1024);
            }
        }
        None
    }
    #[cfg(target_os = "windows")]
    {
        let output = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory",
            ])
            .output()
            .ok()?;
        let bytes: u64 = String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse()
            .ok()?;
        Some(bytes / 1024 / 1024)
    }
    #[cfg(not(any(
        target_os = "macos",
        target_os = "linux",
        target_os = "android",
        target_os = "windows"
    )))]
    {
        None
    }
}

/// What this PC is called in its own settings.
pub fn pc_name() -> String {
    sysinfo::System::host_name()
        .ok()
        .map(|name| name.trim_end_matches(".local").trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "PC".to_string())
}

/// Memory that programs can still take, and the total, in MB.
pub fn free_memory_mb() -> Option<(u64, u64)> {
    let mut system = sysinfo::System::new().ok()?;
    system.refresh_memory();
    let (free, total) = (system.available_memory(), system.total_memory());
    (total > 0).then_some((free / 1024 / 1024, total / 1024 / 1024))
}

/// So little that the PC starts to crawl and servers may be closed.
pub fn is_memory_low(free_mb: u64, total_mb: u64) -> bool {
    free_mb < (total_mb / 20).clamp(300, 1024)
}

/// An address that a home router gives out.
struct Candidate {
    interface: String,
    ip: Ipv4Addr,
}

/// Networks that only exist inside this PC, for virtual machines.
fn is_virtual(interface: &str) -> bool {
    let name = interface.to_ascii_lowercase();
    [
        "docker",
        "br-",
        "bridge",
        "veth",
        "virbr",
        "vmnet",
        "vboxnet",
        "vethernet",
        "vmware",
        "virtualbox",
        "tailscale",
        "zerotier",
        "zt",
        "feth",
    ]
    .iter()
    .any(|start| name.starts_with(start))
}

/// The way out may be a VPN, whose address is of no use to the people at home.
fn home_address(route: Option<Ipv4Addr>, candidates: &[Candidate]) -> Option<Ipv4Addr> {
    let real = || candidates.iter().filter(|c| !is_virtual(&c.interface));
    real()
        .find(|c| Some(c.ip) == route)
        .or_else(|| real().min_by_key(|c| (c.ip.octets()[0] != 192, c.interface.clone())))
        .map(|c| c.ip)
        .or(route)
}

/// Address of this PC inside the home network. Nothing is sent.
pub fn local_address() -> Option<Ipv4Addr> {
    let route = || {
        let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
        socket.connect("192.0.2.1:9").ok()?;
        match socket.local_addr().ok()?.ip() {
            IpAddr::V4(ip) => Some(ip),
            IpAddr::V6(_) => None,
        }
    };
    let mut candidates = Vec::new();
    if let Ok(networks) = sysinfo::Networks::new_with_refreshed_list() {
        for (interface, data) in &networks {
            // VPN tunnels are not network cards and have no hardware address.
            if data.mac_address().is_unspecified() {
                continue;
            }
            for network in data.ip_networks() {
                if let IpAddr::V4(ip) = network.addr {
                    if ip.is_private() {
                        candidates.push(Candidate {
                            interface: interface.to_string_lossy().into_owned(),
                            ip,
                        });
                    }
                }
            }
        }
    }
    home_address(route(), &candidates)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vpn_does_not_hide_the_home_address() {
        let at = |interface: &str, ip: [u8; 4]| Candidate {
            interface: interface.into(),
            ip: ip.into(),
        };
        let all = [
            at("docker0", [172, 17, 0, 1]),
            at("en5", [10, 0, 0, 4]),
            at("en0", [192, 168, 1, 5]),
        ];
        let vpn = Some(Ipv4Addr::new(100, 100, 1, 2));
        assert_eq!(home_address(vpn, &all), Some([192, 168, 1, 5].into()));
        // The card in use wins when there are several.
        let wired = Some(Ipv4Addr::new(10, 0, 0, 4));
        assert_eq!(home_address(wired, &all), wired);
        assert_eq!(home_address(vpn, &all[..1]), vpn);
        assert_eq!(home_address(None, &[]), None);
    }

    #[test]
    fn suggestions_by_ranges() {
        assert_eq!(suggested_ram_mb(2048), 1024);
        assert_eq!(suggested_ram_mb(8192), 4096);
        assert_eq!(suggested_ram_mb(16384), 8192);
        assert_eq!(suggested_ram_mb(u64::MAX), 8192);
    }

    #[test]
    #[ignore]
    fn shows_the_address_of_this_pc() {
        let ip = local_address().unwrap();
        assert!(ip.is_private(), "not a home address");
    }

    #[test]
    fn memory_is_read_and_judged() {
        let (free, total) = free_memory_mb().unwrap();
        assert!(free <= total && total > 100, "{free} {total}");
        assert!(is_memory_low(200, 4096) && !is_memory_low(2000, 65536));
        assert!(is_memory_low(1000, 65536) && !is_memory_low(500, 8192));
    }
}
