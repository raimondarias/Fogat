//! Box64, with which a phone runs Mojang's Bedrock server: it is only made for
//! Intel processors. It is downloaded once, only by who makes a Bedrock server.
//! `scripts/box64/build.sh` makes it.

use crate::downloads::{download_file, unzip_to};
use crate::mcjars::ProgressCallback;
use crate::CoreError;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const VERSION: &str = "1";
const SHA256: &str = "7ec67e362de3f1139178d7b6cff5700dd50cf8cd897ef067fa32c8f0ee0aee98";
const PROGRAM: &str = "box64";
/// The only library of Linux that Box64 does not do by itself.
const LIBRARY: &str = "libgcc_s.so.1";
const CERTIFICATES: &str = "certificates.pem";
/// Where Android keeps whom it trusts: since Android 14, and before.
const TRUSTED: [&str; 2] = [
    "/apex/com.android.conscrypt/cacerts",
    "/system/etc/security/cacerts",
];
/// Where it looks for the servers of names, which Android does not have, and
/// where our loader leaves them open. It does this change by itself in other
/// programs, but this one keeps it among its code, which cannot be changed
/// once in memory.
const LOOKED: &[u8] = b"/etc/resolv.conf\0";
const GIVEN: &[u8] = b"/proc/self/fd/99\0";
const _: () = assert!(LOOKED.len() == GIVEN.len());
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn failed(err: impl std::fmt::Display) -> CoreError {
    CoreError::message(format!("Could not prepare the server: {err}"))
}

#[cfg(target_os = "android")]
pub(crate) fn is_program(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == PROGRAM)
}

fn is_whole(folder: &Path) -> bool {
    [PROGRAM, LIBRARY]
        .iter()
        .all(|name| folder.join(name).is_file())
}

/// `shared` is for all the servers.
pub fn program(shared: &Path) -> PathBuf {
    shared.join(VERSION).join(PROGRAM)
}

/// Downloads it if it is not there, and leaves it ready.
pub fn ensure(shared: &Path, progress: ProgressCallback<'_>) -> Result<(), CoreError> {
    let _guard = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let folder = shared.join(VERSION);
    if !is_whole(&folder) {
        progress("Downloading what Bedrock needs on this phone…".to_string());
        // Those of other versions stay: a server could be using them.
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(shared).map_err(failed)?;
        let url = format!("https://github.com/raimondarias/Fogat/releases/download/bedrock-phone-{VERSION}/fogat-box64-arm64.zip");
        let zip = shared.join("box64.zip");
        download_file(&url, &zip, 0, Some(SHA256), None, None, progress)?;
        let draft = shared.join("draft");
        let _ = std::fs::remove_dir_all(&draft);
        unzip_to(&zip, &draft)?;
        let _ = std::fs::remove_file(&zip);
        if !is_whole(&draft) {
            return Err(failed("-"));
        }
        std::fs::rename(&draft, &folder).map_err(failed)?;
    }
    // Each time: it could be from a Fogat that did not do it.
    give_names(&folder.join(PROGRAM))?;
    // Each time: the phone changes them with its updates.
    let trusted = TRUSTED
        .iter()
        .find_map(|from| certificates(Path::new(from)));
    if let Some(trusted) = trusted {
        let draft = folder.join("certificates.new");
        std::fs::write(&draft, trusted).map_err(failed)?;
        std::fs::rename(&draft, folder.join(CERTIFICATES)).map_err(failed)?;
    }
    Ok(())
}

/// Without this a server finds no site, and Mojang's does not start.
fn give_names(program: &Path) -> Result<(), CoreError> {
    let mut all = std::fs::read(program).map_err(failed)?;
    let places: Vec<usize> = all
        .windows(LOOKED.len())
        .enumerate()
        .filter(|(_, text)| *text == LOOKED)
        .map(|(at, _)| at)
        .collect();
    if places.is_empty() {
        return Ok(());
    }
    for at in places {
        all[at..at + GIVEN.len()].copy_from_slice(GIVEN);
    }
    // In another file: a server could be using this one.
    let draft = program.with_extension("new");
    std::fs::write(&draft, all).map_err(failed)?;
    let permissions = std::fs::metadata(program).map_err(failed)?.permissions();
    std::fs::set_permissions(&draft, permissions).map_err(failed)?;
    std::fs::rename(&draft, program).map_err(failed)
}

/// All those of a folder in one file, as programs of Linux want them. Each one
/// also explains itself in words there, which are left out.
fn certificates(folder: &Path) -> Option<String> {
    const END: &str = "-----END CERTIFICATE-----";
    let mut all = String::new();
    for file in std::fs::read_dir(folder).ok()?.flatten() {
        let Ok(bytes) = std::fs::read(file.path()) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let from = text.find("-----BEGIN CERTIFICATE-----");
        if let Some(block) = from.and_then(|from| text[from..].split_once(END)) {
            all.push_str(block.0);
            all.push_str(END);
            all.push('\n');
        }
    }
    (!all.is_empty()).then_some(all)
}

/// What it has to know to run the server of `server_dir`.
pub(crate) fn environment(program: &Path, server_dir: &Path) -> Vec<(&'static str, OsString)> {
    let folder = program.parent().unwrap_or(program);
    let mut libraries = folder.as_os_str().to_owned();
    libraries.push(":");
    libraries.push(server_dir);
    vec![
        ("BOX64_LD_LIBRARY_PATH", libraries),
        // Otherwise it presents itself in the console.
        ("BOX64_LOG", "0".into()),
        ("BOX64_NOBANNER", "1".into()),
        ("SSL_CERT_FILE", folder.join(CERTIFICATES).into()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_the_certificates_without_their_words() {
        let dir = std::env::temp_dir().join(format!("fogat-box64-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let one = |body: &str| {
            format!("-----BEGIN CERTIFICATE-----\n{body}\n-----END CERTIFICATE-----\n")
        };
        std::fs::write(
            dir.join("a.0"),
            format!("{}Certificate:\n  Data", one("AA")),
        )
        .unwrap();
        std::fs::write(dir.join("b.0"), one("BB")).unwrap();
        std::fs::write(dir.join("c.0"), "nothing").unwrap();
        let all = certificates(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(all.len(), one("AA").len() + one("BB").len());
        assert!(all.contains(&one("AA")) && all.contains(&one("BB")));
        assert!(certificates(&dir).is_none());
    }

    #[test]
    fn looks_for_names_where_the_loader_leaves_them() {
        let dir = std::env::temp_dir().join(format!("fogat-box64-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join(PROGRAM);
        std::fs::write(&program, b"a\0/etc/resolv.conf\0b").unwrap();
        for _ in 0..2 {
            give_names(&program).unwrap();
            let now = std::fs::read(&program).unwrap();
            assert_eq!(now, b"a\0/proc/self/fd/99\0b");
        }
        let left = std::fs::read_dir(&dir).unwrap().count();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(left, 1);
    }

    #[test]
    fn looks_for_libraries_in_its_folder_and_in_the_one_of_the_server() {
        let all = environment(Path::new("/shared/1/box64"), Path::new("/servers/one"));
        let of = |name| all.iter().find(|(key, _)| *key == name).unwrap().1.clone();
        assert_eq!(of("BOX64_LD_LIBRARY_PATH"), "/shared/1:/servers/one");
        assert_eq!(of("SSL_CERT_FILE"), "/shared/1/certificates.pem");
    }
}
