//! The small Linux where a Mac runs Mojang's Bedrock server (see the crate
//! fogat-linux). It is downloaded once, only by who makes a Bedrock server.
//! `scripts/build-guest.mjs` makes it.

use crate::downloads::{download_file, unzip_to};
use crate::mcjars::ProgressCallback;
use crate::CoreError;
use fogat_linux::{command_arguments, Machine, ARCHITECTURE, KERNEL, START};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const VERSION: &str = "2";
const SHA256: &str = if cfg!(target_arch = "aarch64") {
    "4f3c761b489016209ea233bdb22336cd6676f9c49ebd84773c832dbbef117606"
} else {
    "2371b1fe1236bb96150ea134a4bda090bfb1ccab5940653345b35611c4a2e439"
};
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn failed(err: impl std::fmt::Display) -> CoreError {
    CoreError::message(format!("Could not prepare the server: {err}"))
}

fn is_whole(folder: &Path) -> bool {
    [KERNEL, START]
        .iter()
        .all(|name| folder.join(name).is_file())
}

/// Its folder, after downloading it if it is not there. `shared` is for all
/// the servers.
pub fn ensure(shared: &Path, progress: ProgressCallback<'_>) -> Result<PathBuf, CoreError> {
    let _guard = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let folder = shared.join(VERSION);
    if is_whole(&folder) {
        return Ok(folder);
    }
    progress("Downloading the Linux system that Bedrock needs…".to_string());
    // Those of other versions too: the ones in use are already in memory.
    let _ = std::fs::remove_dir_all(shared);
    std::fs::create_dir_all(shared).map_err(failed)?;
    let url = format!(
        "https://catalog.xero.lol/files/bedrock-linux-{VERSION}/fogat-linux-{ARCHITECTURE}.zip"
    );
    let zip = shared.join("linux.zip");
    download_file(&url, &zip, 0, Some(SHA256), None, None, progress)?;
    let draft = shared.join("draft");
    unzip_to(&zip, &draft)?;
    let _ = std::fs::remove_file(&zip);
    if !is_whole(&draft) {
        return Err(failed("-"));
    }
    std::fs::rename(&draft, &folder).map_err(failed)?;
    Ok(folder)
}

/// What Fogat's own program is told to be the server of this folder. Linux
/// only takes from the Mac the memory it needs, up to this.
pub fn arguments(shared: &Path, server_dir: &Path, port: u16) -> Vec<String> {
    let all = crate::system::total_memory_mb().unwrap_or(0);
    command_arguments(&Machine {
        image: &shared.join(VERSION),
        server: server_dir,
        port,
        memory_mb: (all / 4).clamp(1536, 4096),
        cores: std::thread::available_parallelism().map_or(2, |n| n.get().min(4)),
    })
}
