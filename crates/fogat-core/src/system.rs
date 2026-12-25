//! PC memory for suggesting the server RAM.

/// Prudent suggestion based on the total available memory.
pub fn suggested_ram_mb(total_mb: u64) -> u64 {
    match total_mb {
        0..=3071 => 1024,
        3072..=6143 => 2048,
        6144..=12287 => 4096,
        _ => 8192,
    }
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
    #[cfg(target_os = "linux")]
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
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_by_ranges() {
        assert_eq!(suggested_ram_mb(2048), 1024);
        assert_eq!(suggested_ram_mb(8192), 4096);
        assert_eq!(suggested_ram_mb(16384), 8192);
        assert_eq!(suggested_ram_mb(u64::MAX), 8192);
    }

    #[test]
    fn memory_is_read_and_judged() {
        let (free, total) = free_memory_mb().unwrap();
        assert!(free <= total && total > 100, "{free} {total}");
        assert!(is_memory_low(200, 4096) && !is_memory_low(2000, 65536));
        assert!(is_memory_low(1000, 65536) && !is_memory_low(500, 8192));
    }
}
