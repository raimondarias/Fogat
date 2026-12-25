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
}
