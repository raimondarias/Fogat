//! The file manager's trash. What is deleted stays inside the server, in
//! `.fogat/trash/<id>/`, until its days pass or the person empties it.

use crate::{backups, files, own, properties, CoreError};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

const INFO: &str = "info.json";
/// Always this name: the real one could clash with `info.json`.
const DATA: &str = "data";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashItem {
    #[serde(default)]
    pub id: String,
    /// Where it was, from the server folder.
    pub path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    /// Seconds since 1970.
    pub deleted_at: i64,
}

fn fail(what: &str, err: std::io::Error) -> CoreError {
    CoreError::message(what.replace("{}", &err.to_string()))
}

fn size_of(path: &Path) -> u64 {
    let Ok(meta) = path.symlink_metadata() else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    let entries = std::fs::read_dir(path).into_iter().flatten().flatten();
    entries.map(|entry| size_of(&entry.path())).sum()
}

fn folder_of(server_dir: &Path, id: &str) -> Result<PathBuf, CoreError> {
    let folder = server_dir.join(own::TRASH).join(id);
    let plain = !id.is_empty() && id.chars().all(|c| c.is_ascii_digit() || c == '-');
    if plain && folder.is_dir() {
        Ok(folder)
    } else {
        Err(CoreError::message(
            "That is no longer in the trash.".to_string(),
        ))
    }
}

/// Moves a file or folder to the trash.
pub fn put(server_dir: &Path, relative: &str) -> Result<(), CoreError> {
    let source = files::resolve_item(server_dir, relative)?;
    let problem = |err| fail("Could not move it to the trash: {}", err);
    let meta = source.symlink_metadata().map_err(problem)?;
    let now = backups::epoch_now();
    let trash = server_dir.join(own::TRASH);
    std::fs::create_dir_all(&trash).map_err(problem)?;
    let mut number = 0;
    let folder = loop {
        let folder = trash.join(format!("{now}-{number}"));
        match std::fs::create_dir(&folder) {
            Ok(()) => break folder,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => number += 1,
            Err(err) => return Err(problem(err)),
        }
    };
    let item = TrashItem {
        id: String::new(),
        path: relative.to_string(),
        is_dir: meta.is_dir(),
        size_bytes: size_of(&source),
        deleted_at: now,
    };
    // Its description goes first: cut here, nothing has moved yet.
    let done = serde_json::to_string(&item)
        .map_err(|err| CoreError::message(format!("Could not move it to the trash: {err}")))
        .and_then(|text| properties::write_atomically(&folder, INFO, &text))
        .and_then(|()| std::fs::rename(&source, folder.join(DATA)).map_err(problem));
    if done.is_err() {
        // Its content is still in its place.
        let _ = std::fs::remove_dir_all(&folder);
    }
    done
}

/// The same with a path of the computer, or of another folder next to the
/// server, which goes in with its own name.
pub fn put_path(server_dir: &Path, path: &Path) -> Result<(), CoreError> {
    let problem = |err| fail("Could not move it to the trash: {}", err);
    // On Android the same folder has two names.
    let base = server_dir.canonicalize().map_err(problem)?;
    let name = path.file_name().unwrap_or_default();
    let parent = path.parent().unwrap_or(path).canonicalize();
    let real = parent.map_err(problem)?.join(name);
    if let Ok(inside) = real.strip_prefix(&base) {
        let parts: Vec<_> = inside
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect();
        return put(server_dir, &parts.join("/"));
    }
    let name = name.to_string_lossy();
    let name = name.trim_start_matches('.');
    std::fs::rename(&real, base.join(name)).map_err(problem)?;
    put(server_dir, name)
}

fn read(folder: &Path, id: &str) -> Option<TrashItem> {
    folder.join(DATA).symlink_metadata().ok()?;
    let text = std::fs::read_to_string(folder.join(INFO)).ok()?;
    let item: TrashItem = serde_json::from_str(&text).ok()?;
    Some(TrashItem {
        id: id.to_string(),
        ..item
    })
}

/// Newest first.
pub fn list(server_dir: &Path) -> Vec<TrashItem> {
    let entries = std::fs::read_dir(server_dir.join(own::TRASH));
    let mut items: Vec<TrashItem> = entries
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| read(&entry.path(), &entry.file_name().to_string_lossy()))
        .collect();
    items.sort_by(|a, b| (b.deleted_at, &b.id).cmp(&(a.deleted_at, &a.id)));
    items
}

/// Puts it back where it was. If something took its place, it gets another
/// name next to it. Returns where it ended up.
pub fn restore(server_dir: &Path, id: &str) -> Result<String, CoreError> {
    let folder = folder_of(server_dir, id)?;
    let item = read(&folder, id)
        .ok_or_else(|| CoreError::message("That is no longer in the trash.".to_string()))?;
    let problem = |err| fail("Could not restore it: {}", err);
    // Its folder may be gone too. Each step is checked: none leaves the server.
    let parts: Vec<_> = Path::new(&item.path).components().collect();
    let mut parent = String::new();
    for part in parts.iter().take(parts.len().saturating_sub(1)) {
        let Component::Normal(name) = part else {
            return Err(CoreError::message(format!(
                "That path is not available: {}",
                item.path
            )));
        };
        if !parent.is_empty() {
            parent.push('/');
        }
        parent.push_str(&name.to_string_lossy());
        let path = files::resolve_item(server_dir, &parent)?;
        if !path.exists() {
            std::fs::create_dir(&path).map_err(problem)?;
        }
    }
    let name = item.path.rsplit('/').next().unwrap_or(&item.path);
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() && !item.is_dir => {
            (stem, format!(".{extension}"))
        }
        _ => (name, String::new()),
    };
    let mut number = 1;
    let (relative, dest) = loop {
        let name = match number {
            1 => name.to_string(),
            _ => format!("{stem} ({number}){extension}"),
        };
        let relative = match parent.as_str() {
            "" => name,
            parent => format!("{parent}/{name}"),
        };
        let dest = files::resolve_item(server_dir, &relative)?;
        if dest.symlink_metadata().is_err() {
            break (relative, dest);
        }
        number += 1;
    };
    std::fs::rename(folder.join(DATA), dest).map_err(problem)?;
    let _ = std::fs::remove_dir_all(folder);
    Ok(relative)
}

/// For good.
pub fn delete(server_dir: &Path, id: &str) -> Result<(), CoreError> {
    std::fs::remove_dir_all(folder_of(server_dir, id)?)
        .map_err(|err| fail("Could not delete it: {}", err))
}

/// Deletes what has been there for `days` or more; 0 keeps everything.
pub fn delete_old(server_dir: &Path, days: i64, now: i64) -> Result<(), CoreError> {
    if days <= 0 {
        return Ok(());
    }
    for item in list(server_dir) {
        if now.saturating_sub(item.deleted_at) >= days.saturating_mul(86_400) {
            delete(server_dir, &item.id)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_there_before_a_restore_can_come_back() {
        let root = tempfile::tempdir().unwrap();
        let server = root.path().join("server");
        let old = root.path().join(".server-old-1");
        std::fs::create_dir_all(server.join("world")).unwrap();
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("a.txt"), "before").unwrap();
        put_path(&server, &old).unwrap();
        put_path(&server, &server.join("world")).unwrap();
        assert!(!old.exists() && !server.join("world").exists());
        let mut paths: Vec<_> = list(&server).into_iter().map(|i| i.path).collect();
        paths.sort();
        assert_eq!(paths, ["server-old-1", "world"]);
        let item = list(&server).into_iter().find(|i| i.path != "world");
        restore(&server, &item.unwrap().id).unwrap();
        assert!(server.join("server-old-1/a.txt").is_file());
    }

    #[test]
    fn deleted_files_come_back_without_replacing_anything() {
        let root = tempfile::tempdir().unwrap();
        let server = root.path();
        let write = |name: &str, text: &str| std::fs::write(server.join(name), text).unwrap();
        let read = |name: &str| std::fs::read_to_string(server.join(name)).unwrap();
        std::fs::create_dir_all(server.join("config/deep")).unwrap();
        write("config/deep/a.yml", "one");
        put(server, "config/deep/a.yml").unwrap();
        assert!(!server.join("config/deep/a.yml").exists());
        write("config/deep/a.yml", "two");
        let item = list(server).remove(0);
        assert_eq!(
            (item.path.as_str(), item.size_bytes),
            ("config/deep/a.yml", 3)
        );
        assert_eq!(restore(server, &item.id).unwrap(), "config/deep/a (2).yml");
        assert_eq!(read("config/deep/a.yml"), "two");
        assert_eq!(read("config/deep/a (2).yml"), "one");
        assert!(list(server).is_empty());
        assert!(restore(server, &item.id).is_err());

        // A whole folder, and one whose own folder is gone.
        put(server, "config/deep/a.yml").unwrap();
        put(server, "config").unwrap();
        assert_eq!(list(server).len(), 2);
        let file = list(server).into_iter().find(|i| !i.is_dir).unwrap();
        restore(server, &file.id).unwrap();
        assert_eq!(read("config/deep/a.yml"), "two");
        let folder = list(server).remove(0);
        assert_eq!(restore(server, &folder.id).unwrap(), "config (2)");
        assert_eq!(read("config (2)/deep/a (2).yml"), "one");
    }

    #[test]
    fn only_what_is_old_goes_for_good() {
        let root = tempfile::tempdir().unwrap();
        let server = root.path();
        std::fs::write(server.join("a"), "a").unwrap();
        put(server, "a").unwrap();
        let day = 86_400;
        let at = list(server)[0].deleted_at;
        delete_old(server, 3, at + 3 * day - 1).unwrap();
        delete_old(server, 0, at + 900 * day).unwrap();
        assert_eq!(list(server).len(), 1);
        delete_old(server, 3, at + 3 * day).unwrap();
        assert!(list(server).is_empty());
    }

    #[test]
    fn nothing_outside_the_server_can_be_reached() {
        let root = tempfile::tempdir().unwrap();
        let server = root.path().join("server");
        std::fs::create_dir(&server).unwrap();
        std::fs::write(root.path().join("mine"), "x").unwrap();
        for path in ["../mine", ".fogat", "backups", ""] {
            assert!(put(&server, path).is_err(), "{path}");
        }
        for id in ["..", "../..", "", "."] {
            assert!(delete(&server, id).is_err(), "{id}");
            assert!(restore(&server, id).is_err(), "{id}");
        }
        std::fs::write(server.join("a"), "a").unwrap();
        put(&server, "a").unwrap();
        let id = list(&server).remove(0).id;
        let info = server.join(own::TRASH).join(&id).join(INFO);
        let text = std::fs::read_to_string(&info).unwrap();
        std::fs::write(&info, text.replace("\"a\"", "\"../b\"")).unwrap();
        assert!(restore(&server, &id).is_err());
        assert!(!root.path().join("b").exists());
    }
}
