//! The small Linux where a Mac runs Mojang's Bedrock server (see the crate
//! fogat-linux). It is downloaded once, only by who makes a Bedrock server.
//! `scripts/build-guest.mjs` makes it.

use crate::downloads::{download_file, unzip_to};
use crate::mcjars::ProgressCallback;
use crate::CoreError;
use fogat_linux::{command_arguments, Machine, ARCHITECTURE, KERNEL, START};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const VERSION: &str = "1";
const SHA256: &str = if cfg!(target_arch = "aarch64") {
    "24b937e13d1e5e2076cba873cfa004ae78d8001e03f46f13250fd63d67d003a0"
} else {
    "c5a6c5d96e084df34224131e97c5a5077c3b7008894dc1fd2b72e396646a9065"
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
    let url = format!("https://github.com/raimondarias/Fogat/releases/download/bedrock-linux-{VERSION}/fogat-linux-{ARCHITECTURE}.zip");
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
