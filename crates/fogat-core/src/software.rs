//! Starting a server's folder again for another software, without losing
//! anything until the new one is in its place.

use crate::{backups, own, CoreError};
use std::path::{Path, PathBuf};

/// Stays in the server when it starts from nothing.
const KEPT: &[&str] = &[backups::BACKUPS_DIR, own::EDITS, own::TRASH];

/// Whether the files of one kind of server are of any use to the other:
/// Java's and Bedrock's worlds and settings have nothing in common, and the
/// servers of Bedrock that are not Mojang's have their settings each in its own way.
pub fn can_share_files(from: &str, to: &str) -> bool {
    use crate::bds::{is_bedrock_kind, is_mojangs};
    from == to
        || is_mojangs(from) && is_mojangs(to)
        || !is_bedrock_kind(from) && !is_bedrock_kind(to)
}

fn move_kept(from: &Path, to: &Path) -> std::io::Result<()> {
    for name in KEPT {
        let (source, dest) = (from.join(name), to.join(name));
        if source.is_dir() {
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::rename(source, dest)?;
        }
    }
    Ok(())
}

/// Leaves the server empty, except for its backups and trash. What it had is
/// next to it, in the folder returned.
pub fn set_aside(server_dir: &Path) -> Result<PathBuf, CoreError> {
    let problem =
        |err: std::io::Error| CoreError::message(format!("Could not empty the server: {err}"));
    let name = server_dir
        .file_name()
        .ok_or_else(|| CoreError::message("The server folder is not valid.".to_string()))?
        .to_string_lossy();
    let aside = server_dir.with_file_name(format!(".{name}-before-{}", backups::epoch_now()));
    if aside.exists() {
        return Err(CoreError::message(
            "Could not empty the server: try again.".to_string(),
        ));
    }
    std::fs::rename(server_dir, &aside).map_err(problem)?;
    let moved = std::fs::create_dir(server_dir).and_then(|()| move_kept(&aside, server_dir));
    if let Err(err) = moved {
        put_back(server_dir, &aside)?;
        return Err(problem(err));
    }
    Ok(aside)
}

/// Undoes [`set_aside`], with whatever was installed meanwhile.
pub fn put_back(server_dir: &Path, aside: &Path) -> Result<(), CoreError> {
    let undo = || {
        if server_dir.is_dir() {
            move_kept(server_dir, aside)?;
            std::fs::remove_dir_all(server_dir)?;
        }
        std::fs::rename(aside, server_dir)
    };
    undo().map_err(|err| {
        CoreError::message(format!(
            "Your files are safe in {}, but they could not be put back: {err}",
            aside.display()
        ))
    })
}

/// Deletes for good what could bring the previous server back. The backups
/// the person locked are never part of it.
pub fn erase_traces(server_dir: &Path, with_backups: bool) -> Result<(), CoreError> {
    for name in [own::EDITS, own::TRASH] {
        let folder = server_dir.join(name);
        if folder.is_dir() {
            std::fs::remove_dir_all(folder)
                .map_err(|err| CoreError::message(format!("Could not delete it: {err}")))?;
        }
    }
    if with_backups {
        for backup in backups::list_backups(server_dir)? {
            if !backup.locked {
                backups::delete_backup(server_dir, &backup.file_name)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(root: &Path) -> PathBuf {
        let server = root.join("server");
        for dir in ["world", "backups", ".fogat/trash/1-0"] {
            std::fs::create_dir_all(server.join(dir)).unwrap();
        }
        for file in ["world/level.dat", "eula.txt", ".fogat/manifest.json"] {
            std::fs::write(server.join(file), file).unwrap();
        }
        for name in [
            "backup-20260101-000000-manual.zip",
            "backup-20260102-000000-manual.zip",
        ] {
            std::fs::write(server.join("backups").join(name), "zip").unwrap();
        }
        server
    }

    #[test]
    fn a_failed_change_leaves_everything_as_it_was() {
        let root = tempfile::tempdir().unwrap();
        let server = server(root.path());
        let aside = set_aside(&server).unwrap();
        assert!(!server.join("world").exists() && !server.join("eula.txt").exists());
        assert!(!server.join(".fogat/manifest.json").exists());
        assert!(server.join(".fogat/trash/1-0").is_dir());
        assert_eq!(backups::list_backups(&server).unwrap().len(), 2);
        std::fs::write(server.join("server.jar"), "half").unwrap();
        put_back(&server, &aside).unwrap();
        assert!(server.join("world/level.dat").is_file());
        assert!(server.join(".fogat/manifest.json").is_file());
        assert!(server.join(".fogat/trash/1-0").is_dir());
        assert!(!server.join("server.jar").exists() && !aside.exists());
        assert_eq!(backups::list_backups(&server).unwrap().len(), 2);
    }

    #[test]
    fn erasing_respects_locked_backups() {
        let root = tempfile::tempdir().unwrap();
        let server = server(root.path());
        backups::lock_backup(&server, "backup-20260101-000000-manual.zip", true).unwrap();
        erase_traces(&server, false).unwrap();
        assert!(!server.join(".fogat/trash").exists());
        assert_eq!(backups::list_backups(&server).unwrap().len(), 2);
        erase_traces(&server, true).unwrap();
        let left = backups::list_backups(&server).unwrap();
        assert_eq!(left.len(), 1);
        assert!(left[0].locked);
    }

    #[test]
    fn java_and_bedrock_do_not_share_files() {
        assert!(can_share_files("Paper", "Fabric"));
        assert!(can_share_files("Bedrock", "Bedrock"));
        assert!(!can_share_files("Paper", "Bedrock"));
        assert!(!can_share_files("Bedrock", "Vanilla"));
        assert!(can_share_files("Bedrock", "Endstone"));
        assert!(!can_share_files("Bedrock", "Chorus"));
        assert!(!can_share_files("Altay", "Chorus"));
        assert!(!can_share_files("Chorus", "Paper"));
        for kind in ["Leaf", "Arclight", "Spigot", "Folia", "Sponge"] {
            assert!(can_share_files("Paper", kind), "{kind}");
            assert!(can_share_files(kind, "Paper"), "{kind}");
            assert!(!can_share_files(kind, "Bedrock"), "{kind}");
            assert!(!can_share_files("Bedrock", kind), "{kind}");
        }
    }
}
