//! Mojang only makes its Bedrock server for Windows and Linux. On a Mac, this
//! starts a small Linux with that server as its only program, with the virtual
//! machines that macOS already has.
//!
//! That Linux has no network. Everything goes through a direct channel, so no
//! VPN or firewall of the Mac gets in the way: who joins comes in through this
//! program, and what the server looks for outside is looked for from here.
//!
//! The files of the server stay in their folder of the Mac. This program is,
//! for whoever starts it, the server: its console is the usual input and
//! output, and it ends with the code of the server.

// Only a Mac starts that Linux, but its tests run everywhere.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod relay;

#[cfg(target_os = "macos")]
mod mac;

use std::path::{Path, PathBuf};

/// First argument when Fogat's own program has to be that Linux.
pub const ARGUMENT: &str = "--fogat-linux";
/// What the folder of the image has.
pub const KERNEL: &str = "kernel";
pub const START: &str = "start.gz";

/// The number of the processors for which there is an image.
pub const ARCHITECTURE: &str = if cfg!(target_arch = "aarch64") {
    "arm64"
} else {
    "x64"
};

pub struct Machine<'a> {
    pub image: &'a Path,
    pub server: &'a Path,
    pub port: u16,
    pub memory_mb: u64,
    pub cores: usize,
}

/// How to start it, with a program that calls [`run_if_asked`].
pub fn command_arguments(machine: &Machine<'_>) -> Vec<String> {
    vec![
        ARGUMENT.to_string(),
        machine.image.to_string_lossy().into_owned(),
        machine.server.to_string_lossy().into_owned(),
        machine.port.to_string(),
        machine.memory_mb.to_string(),
        machine.cores.to_string(),
    ]
}

fn usage_file(process: u32) -> PathBuf {
    std::env::temp_dir().join(format!("fogat-linux-{process}"))
}

/// What the one with this process number uses: memory in MB and processor
/// time in ms. It runs in a process of macOS, where it cannot be measured.
pub fn usage_of(process: u32) -> Option<(u64, u64)> {
    let file = usage_file(process);
    // It is written every second: an old one is of somebody who is gone.
    let age = std::fs::metadata(&file).ok()?.modified().ok()?.elapsed();
    if age.is_ok_and(|age| age.as_secs() > 10) {
        return None;
    }
    let text = std::fs::read_to_string(file).ok()?;
    let (memory, processor) = text.trim().split_once(' ')?;
    Some((memory.parse().ok()?, processor.parse().ok()?))
}

/// Whether this Mac can: from macOS 13.
#[cfg(target_os = "macos")]
pub fn is_possible() -> bool {
    mac::is_possible()
}

/// To be called before anything else. Does not return if it was asked for.
pub fn run_if_asked() {
    let mut arguments = std::env::args_os().skip(1);
    if arguments.next().is_none_or(|first| first != ARGUMENT) {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        let given: Vec<_> = arguments.collect();
        let number = |at: usize| given.get(at)?.to_str()?.parse::<u64>().ok();
        if let (Some(image), Some(server), Some(port), Some(memory_mb), Some(cores)) = (
            given.first(),
            given.get(1),
            number(2).and_then(|port| u16::try_from(port).ok()),
            number(3),
            number(4).and_then(|cores| usize::try_from(cores).ok()),
        ) {
            mac::run(&Machine {
                image: Path::new(image),
                server: Path::new(server),
                port,
                memory_mb,
                cores,
            });
        }
    }
    std::process::exit(2);
}
