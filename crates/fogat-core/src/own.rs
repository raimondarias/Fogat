//! Fogat's own data inside a server: everything in one `.fogat` folder.

use std::path::{Path, PathBuf};

pub const DIR: &str = ".fogat";
/// Previous text of the files edited from Fogat.
pub const EDITS: &str = ".fogat/edits";
pub const STAGING: &str = ".fogat/staging";
pub const TRASH: &str = ".fogat/trash";
/// What there was before an update that is being tried.
pub const UPDATE: &str = ".fogat/update";
/// The program of a Horizon server, which is big and can be installed again.
pub(crate) const HORIZON: &str = ".fogat/horizon";
/// What runs an Altay server and an Endstone one: the same for each version.
pub(crate) const PHP: &str = ".fogat/php";
pub(crate) const PYTHON: &str = ".fogat/python";
/// What a backup leaves out, and a restore carries over.
pub(crate) const NOT_IN_BACKUPS: &[&str] = &[EDITS, STAGING, TRASH, UPDATE, HORIZON, PHP, PYTHON];

pub(crate) const MANIFEST: &str = "manifest.json";
/// Packs that came with a Bedrock server.
pub(crate) const GAME_PACKS: &str = "game-packs.json";
/// Who has joined a Bedrock server: its files only keep numbers.
pub(crate) const PLAYERS: &str = "players.json";

/// Where older versions kept each file, loose in the server folder.
const OLD_FILES: &[(&str, &str)] = &[
    (".fogat-manifest.json", MANIFEST),
    (".fogat-game-packs.json", GAME_PACKS),
    (".fogat-players.json", PLAYERS),
];
const OLD_EDITS: &str = ".fogat-backups";
const OLD_STAGING: &str = ".fogat-staging";
pub(crate) const OLD_FOLDERS: &[&str] = &[OLD_EDITS, OLD_STAGING];

/// The `.fogat` folder, created if it was not there.
pub(crate) fn dir(server_dir: &Path) -> std::io::Result<PathBuf> {
    let dir = server_dir.join(DIR);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Brings what an older version left loose. What cannot be moved stays where
/// it was; nothing is overwritten with something older.
pub fn tidy(server_dir: &Path) -> std::io::Result<()> {
    for (old, new) in OLD_FILES {
        let old = server_dir.join(old);
        if !old.is_file() {
            continue;
        }
        let new = dir(server_dir)?.join(new);
        if new.exists() {
            std::fs::remove_file(old)?;
        } else {
            std::fs::rename(old, new)?;
        }
    }
    let old = server_dir.join(OLD_EDITS);
    if old.is_dir() {
        let edits = server_dir.join(EDITS);
        std::fs::create_dir_all(&edits)?;
        for entry in std::fs::read_dir(&old)? {
            let entry = entry?;
            let to = edits.join(entry.file_name());
            if !to.exists() {
                std::fs::rename(entry.path(), to)?;
            }
        }
        // Only when nothing is left in it.
        let _ = std::fs::remove_dir(old);
    }
    let _ = std::fs::remove_dir_all(server_dir.join(OLD_STAGING));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loose_files_move_into_the_folder_once() {
        let root = tempfile::tempdir().unwrap();
        let server = root.path();
        std::fs::write(server.join(".fogat-manifest.json"), "old").unwrap();
        std::fs::write(server.join(".fogat-players.json"), "{}").unwrap();
        std::fs::create_dir(server.join(".fogat-backups")).unwrap();
        std::fs::write(server.join(".fogat-backups/a.1.bak"), "a").unwrap();
        std::fs::create_dir(server.join(".fogat-staging")).unwrap();
        tidy(server).unwrap();
        let read = |name: &str| std::fs::read_to_string(server.join(name)).unwrap();
        assert_eq!(read(".fogat/manifest.json"), "old");
        assert_eq!(read(".fogat/edits/a.1.bak"), "a");
        let left: Vec<_> = std::fs::read_dir(server).unwrap().flatten().collect();
        assert_eq!(left.len(), 1, "{left:?}");

        // From an old backup, next to what is already known.
        std::fs::write(server.join(".fogat/manifest.json"), "new").unwrap();
        std::fs::write(server.join(".fogat-manifest.json"), "old").unwrap();
        tidy(server).unwrap();
        assert_eq!(read(".fogat/manifest.json"), "new");
        assert!(!server.join(".fogat-manifest.json").exists());
    }
}
