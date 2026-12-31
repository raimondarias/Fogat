//! How much of the disk a server takes, and the limit the person may give it.

use crate::{CoreError, Database};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const MAX_LIMIT_GB: u64 = 100_000;
const GB: u64 = 1024 * 1024 * 1024;

/// Size of the files of a folder. Symbolic links inside it are not followed.
/// With `gently` it pauses now and then, to leave the disk to others.
pub fn folder_size(dir: &Path, gently: bool) -> u64 {
    let mut total = 0;
    let mut seen = 0u32;
    let mut pending = vec![dir.to_path_buf()];
    while let Some(folder) = pending.pop() {
        // What vanishes while it is read just does not count.
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.flatten() {
            seen = seen.wrapping_add(1);
            if gently && seen.is_multiple_of(256) {
                std::thread::sleep(Duration::from_millis(5));
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                pending.push(entry.path());
            } else if meta.is_file() {
                total += meta.len();
            }
        }
    }
    total
}

/// What copying these files and folders would add.
pub fn size_of_sources(sources: &[PathBuf]) -> u64 {
    sources
        .iter()
        .map(|source| match std::fs::metadata(source) {
            Ok(meta) if meta.is_dir() => folder_size(source, false),
            Ok(meta) => meta.len(),
            Err(_) => 0,
        })
        .sum()
}

/// Whether something of `extra` bytes, when known, still fits.
pub fn check(used: u64, extra: u64, limit_gb: u64) -> Result<(), CoreError> {
    let limit = limit_gb.saturating_mul(GB);
    if used >= limit || used.saturating_add(extra) > limit {
        return Err(CoreError::message(format!(
            "This server has reached its storage limit of {limit_gb} GB. Free some space, or raise the limit in its configuration."
        )));
    }
    Ok(())
}

pub fn percent(used: u64, limit_gb: u64) -> u64 {
    let limit = limit_gb.saturating_mul(GB).max(1);
    u64::try_from(u128::from(used) * 100 / u128::from(limit)).unwrap_or(u64::MAX)
}

/// Whether the person has been warned after this measure: from 90 % on, and
/// until it goes under 85 %. Going from no to yes is when to say it.
pub fn warned(used: u64, limit_gb: Option<u64>, before: bool) -> bool {
    let Some(limit) = limit_gb else { return false };
    match percent(used, limit) {
        90.. => true,
        85..=89 => before,
        _ => false,
    }
}

/// The last measure of a server's folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Measured {
    pub bytes: u64,
    /// Seconds since 1970.
    pub at: i64,
}

impl Database {
    /// In GB; `None` for no limit.
    pub fn storage_limit(&self, server_id: i64) -> Result<Option<u64>, CoreError> {
        Ok(self
            .get_meta(&format!("storage_limit_{server_id}"))?
            .and_then(|text| text.parse().ok())
            .filter(|gb| (1..=MAX_LIMIT_GB).contains(gb)))
    }

    pub fn set_storage_limit(&self, server_id: i64, limit: Option<u64>) -> Result<(), CoreError> {
        if limit.is_some_and(|gb| !(1..=MAX_LIMIT_GB).contains(&gb)) {
            return Err(CoreError::message(format!(
                "The storage limit must be between 1 and {MAX_LIMIT_GB} GB."
            )));
        }
        let text = limit.map(|gb| gb.to_string()).unwrap_or_default();
        self.set_meta(&format!("storage_limit_{server_id}"), &text)
    }

    pub fn storage_measured(&self, server_id: i64) -> Result<Option<Measured>, CoreError> {
        Ok(self
            .get_meta(&format!("storage_size_{server_id}"))?
            .and_then(|text| {
                let (bytes, at) = text.split_once(',')?;
                Some(Measured {
                    bytes: bytes.parse().ok()?,
                    at: at.parse().ok()?,
                })
            }))
    }

    pub fn save_storage_measured(
        &self,
        server_id: i64,
        measured: Measured,
    ) -> Result<(), CoreError> {
        let text = format!("{},{}", measured.bytes, measured.at);
        self.set_meta(&format!("storage_size_{server_id}"), &text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_at_the_limit() {
        assert!(check(GB - 1, 0, 1).is_ok(), "just under");
        assert!(check(GB - 10, 10, 1).is_ok(), "fills it exactly");
        assert!(check(GB - 10, 11, 1).is_err(), "would go over");
        assert!(check(GB, 0, 1).is_err(), "full");
        assert!(check(2 * GB, 0, 1).is_err(), "over");
    }

    #[test]
    fn warns_once_until_it_goes_well_down() {
        let at = |percent: u64| GB / 100 * percent + GB / 200;
        assert!(!warned(at(89), Some(1), false));
        assert!(warned(at(90), Some(1), false));
        assert!(warned(at(86), Some(1), true), "not rearmed yet");
        assert!(!warned(at(86), Some(1), false));
        assert!(!warned(at(84), Some(1), true));
        assert!(!warned(u64::MAX, None, true), "no limit");
    }

    #[test]
    fn measures_without_following_links() {
        let root = tempfile::tempdir().unwrap();
        let (server, outside) = (root.path().join("server"), root.path().join("outside"));
        std::fs::create_dir_all(server.join("backups")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(server.join("a"), [0; 10]).unwrap();
        std::fs::write(server.join("backups/b"), [0; 20]).unwrap();
        std::fs::write(outside.join("big"), [0; 1000]).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, server.join("linked")).unwrap();
            std::os::unix::fs::symlink(outside.join("big"), server.join("file")).unwrap();
        }
        assert_eq!(folder_size(&server, true), 30);
        assert_eq!(size_of_sources(&[server, outside.join("big")]), 1030);
    }

    #[test]
    fn the_limit_is_kept_per_server() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("fogat.db"), String::new()).unwrap();
        assert_eq!(db.storage_limit(1).unwrap(), None);
        db.set_storage_limit(1, Some(5)).unwrap();
        assert_eq!(db.storage_limit(1).unwrap(), Some(5));
        assert!(db.set_storage_limit(1, Some(0)).is_err());
        db.set_storage_limit(1, None).unwrap();
        assert_eq!(db.storage_limit(1).unwrap(), None);
    }
}
