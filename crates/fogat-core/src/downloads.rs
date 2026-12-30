//! HTTPS downloads with verification (size and, when the official URL
//! includes it, the hash) and execution of the mcjars.app installation steps.
//! Every important file is written to a temporary file and renamed at the end.

use crate::mcjars::{InstallationStep, ProgressCallback};
use crate::CoreError;
use sha1::Digest as _;
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const USER_AGENT: &str = concat!("Fogat/", env!("CARGO_PKG_VERSION"));

pub fn http_client() -> Result<reqwest::blocking::Client, CoreError> {
    http_client_with_timeout(600)
}

/// Every Fogat request goes through this client: plain HTTP is refused, also
/// when a server redirects to it. There is one per timeout and it is reused,
/// so that requests in a row share their connection.
pub fn http_client_with_timeout(seconds: u64) -> Result<reqwest::blocking::Client, CoreError> {
    static CLIENTS: Mutex<Option<HashMap<u64, reqwest::blocking::Client>>> = Mutex::new(None);
    let mut slot = CLIENTS
        .lock()
        .map_err(|_| CoreError::message("Data is locked; try again.".to_string()))?;
    let clients = slot.get_or_insert_with(HashMap::new);
    if let Some(client) = clients.get(&seconds) {
        return Ok(client.clone());
    }
    let client = new_client(seconds)?;
    clients.insert(seconds, client.clone());
    Ok(client)
}

fn new_client(seconds: u64) -> Result<reqwest::blocking::Client, CoreError> {
    reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .https_only(true)
        .timeout(std::time::Duration::from_secs(seconds))
        .build()
        .map_err(|err| CoreError::message(format!("Failed to prepare the connection: {err}")))
}

thread_local! {
    static STOP: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

/// Does `work` with downloads that end as soon as `stop` becomes true. It
/// only reaches the ones made on this thread.
pub fn stoppable<T>(stop: &Arc<AtomicBool>, work: impl FnOnce() -> T) -> T {
    struct Back(Option<Arc<AtomicBool>>);
    impl Drop for Back {
        fn drop(&mut self) {
            STOP.set(self.0.take());
        }
    }
    let _back = Back(STOP.replace(Some(Arc::clone(stop))));
    work()
}

pub(crate) fn stopped() -> bool {
    STOP.with_borrow(|stop| {
        stop.as_ref()
            .is_some_and(|stop| stop.load(Ordering::SeqCst))
    })
}

pub(crate) fn cancelled() -> CoreError {
    CoreError::message("The download was cancelled.".to_string())
}

/// Joins a relative path to a base, rejecting paths that escape the destination folder.
pub fn safe_path(base: &Path, relative: &str) -> Result<PathBuf, CoreError> {
    let rel = Path::new(relative);
    if rel.is_absolute() {
        return Err(CoreError::message(format!(
            "Invalid path in the installation: {relative}"
        )));
    }
    for component in rel.components() {
        if matches!(
            component,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        ) {
            return Err(CoreError::message(format!(
                "Invalid path in the installation: {relative}"
            )));
        }
    }
    Ok(base.join(rel))
}

fn hash_in_url(url: &str) -> Option<(bool, String)> {
    // Official object URLs: .../objects/<sha1-or-sha256>/<name>
    let pos = url.find("/objects/")? + "/objects/".len();
    let rest = &url[pos..];
    let hex: String = rest.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
    match hex.len() {
        40 => Some((false, hex)),
        64 => Some((true, hex)),
        _ => None,
    }
}

/// Downloads `url` to `dest` (temporary + rename), verifying the declared
/// size and the expected hash or the one embedded in the official URL.
pub fn download_file(
    url: &str,
    dest: &Path,
    expected_size: u64,
    expected_sha256: Option<&str>,
    expected_sha1: Option<&str>,
    expected_sha512: Option<&str>,
    progress: ProgressCallback<'_>,
) -> Result<(), CoreError> {
    if !url.to_ascii_lowercase().starts_with("https://") {
        return Err(CoreError::message(format!(
            "Only HTTPS downloads are allowed: {url}"
        )));
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|err| {
            CoreError::message(format!("Failed to create the destination folder: {err}"))
        })?;
    }
    let temp_path = dest.with_extension("part");
    let result = download_to_temp(
        url,
        &temp_path,
        expected_size,
        expected_sha256,
        expected_sha1,
        expected_sha512,
        progress,
    );
    match result {
        Ok(()) => {
            std::fs::rename(&temp_path, dest).map_err(|err| {
                let _ = std::fs::remove_file(&temp_path);
                CoreError::message(format!("Failed to save the downloaded file: {err}"))
            })?;
            Ok(())
        }
        Err(err) => {
            let _ = std::fs::remove_file(&temp_path);
            Err(err)
        }
    }
}

fn download_to_temp(
    url: &str,
    temp_path: &Path,
    expected_size: u64,
    expected_sha256: Option<&str>,
    expected_sha1: Option<&str>,
    expected_sha512: Option<&str>,
    progress: ProgressCallback<'_>,
) -> Result<(), CoreError> {
    let mut resp = http_client()?
        .get(url)
        // The file as it is: its size and progress are those of the download.
        .header(reqwest::header::ACCEPT_ENCODING, "identity")
        .send()
        .map_err(|err| CoreError::message(format!("Failed to download {url}: {err}")))?;
    if !resp.status().is_success() {
        return Err(CoreError::message(format!(
            "The download of {url} failed (HTTP {}).",
            resp.status()
        )));
    }
    let total = resp.content_length().unwrap_or(expected_size);
    let mut file = std::fs::File::create(temp_path)
        .map_err(|err| CoreError::message(format!("Failed to write the temporary file: {err}")))?;
    // Only what there is to compare with: hashing three times is slow.
    let in_url = match (expected_sha256, expected_sha1, expected_sha512) {
        (None, None, None) => hash_in_url(url),
        _ => None,
    };
    let from_url = |wanted: bool| {
        in_url
            .as_ref()
            .filter(|(is_sha256, _)| *is_sha256 == wanted)
            .map(|(_, hash)| hash.as_str())
    };
    let expected_sha256 = expected_sha256.or(from_url(true));
    let expected_sha1 = expected_sha1.or(from_url(false));
    let mut sha256 = expected_sha256.map(|_| sha2::Sha256::new());
    let mut sha512 = expected_sha512.map(|_| sha2::Sha512::new());
    let mut sha1 = expected_sha1.map(|_| sha1::Sha1::new());
    let mut buffer = [0u8; 64 * 1024];
    let mut read_bytes: u64 = 0;
    let mut last_percentage = 0u64;
    loop {
        // Closing the connection, not only ignoring what comes.
        if stopped() {
            return Err(cancelled());
        }
        let n = resp.read(&mut buffer).map_err(|err| {
            CoreError::message(format!("The download of {url} was interrupted: {err}"))
        })?;
        if n == 0 {
            break;
        }
        let chunk = &buffer[..n];
        file.write_all(chunk)
            .map_err(|err| CoreError::message(format!("Failed to write the download: {err}")))?;
        if let Some(hash) = &mut sha256 {
            hash.update(chunk);
        }
        if let Some(hash) = &mut sha512 {
            hash.update(chunk);
        }
        if let Some(hash) = &mut sha1 {
            hash.update(chunk);
        }
        read_bytes += n as u64;
        if let Some(percentage) = read_bytes
            .checked_mul(100)
            .and_then(|scaled| scaled.checked_div(total))
        {
            if percentage > last_percentage {
                last_percentage = percentage;
                progress(format!("Downloading… {percentage}%"));
            }
        }
    }
    file.flush().map_err(|err| {
        CoreError::message(format!("Failed to finish writing the download: {err}"))
    })?;

    if expected_size > 0 && read_bytes != expected_size {
        return Err(CoreError::message(format!(
            "The download of {url} is incomplete ({read_bytes} of {expected_size} bytes)."
        )));
    }
    let checks = [
        (
            "SHA-256",
            expected_sha256,
            sha256.map(|h| format!("{:x}", h.finalize())),
        ),
        (
            "SHA-1",
            expected_sha1,
            sha1.map(|h| format!("{:x}", h.finalize())),
        ),
        (
            "SHA-512",
            expected_sha512,
            sha512.map(|h| format!("{:x}", h.finalize())),
        ),
    ];
    for (algorithm, expected, computed) in checks {
        if let (Some(expected), Some(computed)) = (expected, computed) {
            if !computed.eq_ignore_ascii_case(expected) {
                return Err(CoreError::message(format!(
                    "The download does not match the published {algorithm} checksum; it has been discarded."
                )));
            }
        }
    }
    Ok(())
}

/// Runs the mcjars.app step groups in order, inside `dir`.
pub fn execute_steps(
    installation: &[Vec<InstallationStep>],
    dir: &Path,
    mut progress: ProgressCallback<'_>,
) -> Result<(), CoreError> {
    std::fs::create_dir_all(dir)
        .map_err(|err| CoreError::message(format!("Failed to create the server folder: {err}")))?;
    for group in installation {
        for step in group {
            match step {
                InstallationStep::Download { url, file, size } => {
                    let dest = safe_path(dir, file)?;
                    progress(format!("Downloading {file}…"));
                    download_file(url, &dest, *size, None, None, None, &mut progress)?;
                }
                InstallationStep::Unzip { file, location } => {
                    let zip_path = safe_path(dir, file)?;
                    let destination = safe_path(dir, location)?;
                    progress(format!("Unzipping {file}…"));
                    unzip_to(&zip_path, &destination)?;
                }
                InstallationStep::Remove { location } => {
                    let destination = safe_path(dir, location)?;
                    if destination.is_dir() {
                        std::fs::remove_dir_all(&destination).map_err(|err| {
                            CoreError::message(format!(
                                "Failed to delete {}: {err}",
                                destination.display()
                            ))
                        })?;
                    } else if destination.exists() {
                        std::fs::remove_file(&destination).map_err(|err| {
                            CoreError::message(format!(
                                "Failed to delete {}: {err}",
                                destination.display()
                            ))
                        })?;
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn unzip_to(zip_path: &Path, destination: &Path) -> Result<(), CoreError> {
    let file = std::fs::File::open(zip_path)
        .map_err(|err| CoreError::message(format!("Failed to open the downloaded zip: {err}")))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|err| {
        CoreError::message(format!("The downloaded file is not a valid zip: {err}"))
    })?;
    std::fs::create_dir_all(destination).map_err(|err| {
        CoreError::message(format!("Failed to create the destination folder: {err}"))
    })?;
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|err| CoreError::message(format!("Unreadable zip entry: {err}")))?;
        // enclosed_name rejects paths that escape the destination folder.
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            return Err(CoreError::message(format!(
                "The zip contains a path outside the server folder: {}",
                entry.name().unwrap_or_default()
            )));
        };
        let output_path = destination.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&output_path).map_err(|err| {
                CoreError::message(format!("Failed to create a folder from the zip: {err}"))
            })?;
            continue;
        }
        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent).map_err(|err| {
                CoreError::message(format!("Failed to create a folder from the zip: {err}"))
            })?;
        }
        let mut file_destination = std::fs::File::create(&output_path).map_err(|err| {
            CoreError::message(format!("Failed to write a file from the zip: {err}"))
        })?;
        std::io::copy(&mut entry, &mut file_destination).map_err(|err| {
            CoreError::message(format!("Failed to unzip a file from the zip: {err}"))
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Some(mode) = entry.unix_mode() {
                let _ = std::fs::set_permissions(
                    &output_path,
                    std::fs::Permissions::from_mode(mode & 0o777),
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_plain_http() {
        let dest = std::env::temp_dir().join(format!("fogat-http-{}", std::process::id()));
        let result = download_file(
            "http://example.com/mod.jar",
            &dest,
            0,
            None,
            None,
            None,
            &mut |_| {},
        );
        assert!(result.is_err());
        assert!(!dest.exists());
    }

    #[test]
    fn refuses_paths_outside_the_folder() {
        let base = Path::new("/srv/one");
        assert!(safe_path(base, "../two/a.jar").is_err());
        assert!(safe_path(base, "/etc/passwd").is_err());
        assert!(safe_path(base, "mods/a.jar").is_ok());
    }
}
