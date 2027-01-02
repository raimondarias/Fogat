//! Endstone (Apache 2.0): Mojang's own Bedrock server with plugins in Python
//! and C++ added to it. Everything that is true of that server is true here;
//! it also needs a Python, which each server has for itself.

use crate::bedrock_builds::offers;
use crate::content::Staging;
use crate::downloads::download_file;
use crate::mcjars::ProgressCallback;
use crate::{bds, horizon, own, CoreError};
use std::path::{Path, PathBuf};

pub const KIND: &str = "Endstone";
const FROM: [&str; 2] = [bds::FROM, "https://files.mcjars.app/endstone/"];
/// Its own part, with everything from Python that it uses.
const PART: &str = ".python/endstone";

/// The Python that it is made for, from python-build-standalone.
const PYTHON: &str = "3.13";
const PYTHON_BUILD: &str = "3.13.18+20261215";
const PYTHON_FROM: &str =
    "https://github.com/astral-sh/python-build-standalone/releases/download/20261215/";
const PYTHON_FILE: (&str, &str) = if cfg!(windows) {
    (
        "x86_64-pc-windows-msvc",
        "8eeb270d51cc9cd544cb6c314719f170b251859b61016ec7915494d016ef5932",
    )
} else {
    // Also on a Mac, where it runs inside the small Linux.
    (
        "x86_64-unknown-linux-gnu",
        "ff74eb4cbfedf13968cb04545b4626bbcd1c05bf976f7dbaa625cb5143ef44b7",
    )
};
const PYTHON_PROGRAM: &str = if cfg!(windows) {
    "python.exe"
} else {
    "bin/python3.13"
};
const PYTHON_VERSION: &str = "fogat-version.txt";

pub fn is_here(server_dir: &Path) -> bool {
    server_dir.join(PART).is_dir()
}

/// Why this PC cannot run it, if it cannot.
pub fn problem() -> Option<&'static str> {
    if cfg!(target_os = "android") {
        return Some("This server does not work on this device yet.");
    }
    bds::problem()
}

/// By the version of Mojang's server that each one brings.
fn published() -> Result<Vec<(String, Vec<crate::bedrock_builds::Piece>)>, CoreError> {
    if let Some(problem) = problem() {
        return Err(CoreError::message(problem.to_string()));
    }
    Ok(offers("endstone", &FROM)?
        .into_iter()
        .filter(|offer| offer.runtime.as_deref() == Some(PYTHON) && offer.pieces.len() == 2)
        .filter_map(|offer| {
            let version = offer
                .pieces
                .iter()
                .find_map(|piece| bds::version_in(&piece.url))?;
            Some((version, offer.pieces))
        })
        .collect())
}

pub fn versions() -> Result<Vec<String>, CoreError> {
    Ok(published()?
        .into_iter()
        .map(|(version, _)| version)
        .collect())
}

/// Downloads both parts, or puts another version in their place. The person
/// must have accepted Mojang's terms before.
pub fn install(
    server_dir: &Path,
    version: &str,
    progress: ProgressCallback<'_>,
) -> Result<String, CoreError> {
    bds::require_terms(server_dir)?;
    progress(format!("Looking for {KIND}…"));
    let (_, pieces) = published()?
        .into_iter()
        .find(|(one, _)| one == version)
        .ok_or_else(|| CoreError::message(format!("{KIND} has no version {version}.")))?;
    let staging = Staging::new(server_dir)?;
    ensure_python(server_dir, &staging.path, progress)?;
    let mut zips = Vec::new();
    for (at, piece) in pieces.iter().enumerate() {
        progress(if bds::version_in(&piece.url).is_some() {
            format!("Downloading Bedrock {version}…")
        } else {
            format!("Downloading {KIND}…")
        });
        let zip = staging.path.join(format!("{at}.zip"));
        let hash = Some(piece.sha256.as_str());
        download_file(&piece.url, &zip, piece.size, hash, None, None, progress)?;
        zips.push(zip);
    }
    bds::unpack(&zips, &staging.path, server_dir, progress)
}

fn python_folder(server_dir: &Path) -> PathBuf {
    server_dir.join(own::PYTHON)
}

fn ensure_python(
    server_dir: &Path,
    staging: &Path,
    progress: ProgressCallback<'_>,
) -> Result<(), CoreError> {
    let not_ready =
        |err: std::io::Error| CoreError::message(format!("Could not prepare the server: {err}"));
    let folder = python_folder(server_dir);
    let has = std::fs::read_to_string(folder.join(PYTHON_VERSION)).unwrap_or_default();
    if has == PYTHON_BUILD {
        return Ok(());
    }
    let (system, hash) = PYTHON_FILE;
    let name = format!("cpython-{PYTHON_BUILD}-{system}-install_only_stripped.tar.gz");
    progress(format!("Downloading {}…", format_args!("Python {PYTHON}")));
    let archive = staging.join("python.tar.gz");
    let url = format!("{PYTHON_FROM}{}", name.replace('+', "%2B"));
    download_file(&url, &archive, 0, Some(hash), None, None, progress)?;
    let unpacked = staging.join("unpacked");
    horizon::untar(&archive, &unpacked)?;
    let new = unpacked.join("python");
    std::fs::write(new.join(PYTHON_VERSION), PYTHON_BUILD).map_err(not_ready)?;
    if folder.exists() {
        std::fs::remove_dir_all(&folder).map_err(not_ready)?;
    }
    own::dir(server_dir).map_err(not_ready)?;
    std::fs::rename(&new, &folder).map_err(not_ready)
}

/// The program that runs the server, and what it is told. On a Mac it is the
/// small Linux who starts it, in the same way.
pub fn launch(server_dir: &Path) -> Result<(PathBuf, Vec<String>), CoreError> {
    let python = python_folder(server_dir).join(PYTHON_PROGRAM);
    if !python.is_file() || !is_here(server_dir) || bds::program(server_dir).is_none() {
        return Err(CoreError::message(
            "The server's program is missing; install it again.".to_string(),
        ));
    }
    #[cfg(not(windows))]
    say_where_it_is(server_dir)?;
    let arguments = ["-m", "endstone", "-s", ".", "-y", "--no-interactive"];
    Ok((python, arguments.map(str::to_string).to_vec()))
}

/// Its Python was built in another folder, and Endstone asks it where its
/// library is. The folder of the server may have moved since the last time.
#[cfg(not(windows))]
fn say_where_it_is(server_dir: &Path) -> Result<(), CoreError> {
    const ABOUT: &str = "lib/python3.13/_sysconfigdata__linux_x86_64-linux-gnu.py";
    let not_ready =
        |err: std::io::Error| CoreError::message(format!("Could not prepare the server: {err}"));
    let file = python_folder(server_dir).join(ABOUT);
    let here = if cfg!(target_os = "macos") {
        // What the small Linux calls it.
        Path::new("/server").join(own::PYTHON)
    } else {
        python_folder(server_dir)
    };
    let line = format!("    \"LIBDIR\": {:?},", here.join("lib").to_string_lossy());
    let text = std::fs::read_to_string(&file).map_err(not_ready)?;
    let text: Vec<&str> = text
        .lines()
        .map(|old| {
            if old.trim_start().starts_with("\"LIBDIR\":") {
                &line
            } else {
                old
            }
        })
        .collect();
    std::fs::write(&file, text.join("\n") + "\n").map_err(not_ready)
}

/// Where its Python finds it.
pub(crate) fn environment(server_dir: &Path) -> [(&'static str, PathBuf); 1] {
    [("PYTHONPATH", server_dir.join(".python"))]
}
