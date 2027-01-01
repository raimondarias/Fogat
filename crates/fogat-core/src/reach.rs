//! Which of the server's files someone may touch from outside the PC. With
//! some of them any program could be run here (scripts, Java's arguments, the
//! script that Spigot restarts with), so only plain settings can be changed.

use crate::files::{self, TextFile};
use crate::{trash, CoreError};
use serde::Serialize;
use std::path::Path;

/// It travels in one message, and the relay lets half a megabyte through every
/// ten seconds.
pub const LARGEST_TEXT: usize = 128 * 1024;
/// Entries of a folder at most: those of a world can have many thousands.
const MOST_ENTRIES: usize = 1000;

const SETTINGS: &[&str] = &[
    "yml",
    "yaml",
    "json",
    "json5",
    "jsonc",
    "toml",
    "properties",
    "txt",
    "conf",
    "cfg",
    "ini",
    "md",
    "lang",
    "mcmeta",
    "mcfunction",
    "snbt",
    "csv",
];
/// The server's own programs, and what starts it.
const PROGRAMS: &[&str] = &["libraries", "versions", "cache", "bundler"];
/// They have their own page, which hides passwords or asks before changing them.
const ELSEWHERE: &[&str] = &["server.properties", "eula.txt"];
/// Opening them would only say that they are not text.
const NOT_TEXT: &[&str] = &[
    "jar", "zip", "gz", "mcpack", "mcaddon", "mcworld", "dat", "dat_old", "mca", "nbt", "db",
    "ldb", "sqlite", "png", "jpg", "jpeg", "gif", "webp", "ogg", "so", "exe", "dll", "class",
    "lock", "soul", "wasm", "bin",
];
const SECRETS: &[&str] = &["password", "secret", "token", "keystore"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reach {
    /// Only its name is seen.
    Name,
    Read,
    Write,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    #[serde(flatten)]
    file: files::FileEntry,
    reach: Reach,
    /// Whether it can go to the trash.
    removable: bool,
}

#[derive(Debug, Serialize)]
pub struct Folder {
    entries: Vec<Entry>,
    /// Counting the ones that do not fit.
    total: usize,
}

fn refused() -> CoreError {
    CoreError::message("This file can only be changed on the PC.".to_string())
}

/// By its name alone; `relative` must be a plain path.
fn by_name(relative: &str) -> Reach {
    // As a disk that does not tell upper from lower case sees it.
    let path = relative.to_lowercase();
    let mut parts: Vec<&str> = path.split('/').collect();
    let name = parts.pop().unwrap_or_default();
    let extension = name.rsplit_once('.').map_or("", |(_, end)| end);
    let hidden = name.starts_with('.') || parts.iter().any(|part| part.starts_with('.'));
    let secret = SECRETS.iter().any(|word| name.contains(word));
    let elsewhere = parts.is_empty() && ELSEWHERE.contains(&name);
    let top = parts.first().copied().unwrap_or_default();
    // On Windows `run.bat:a.txt` is a part of `run.bat`.
    if hidden || secret || elsewhere || path.contains(':') || PROGRAMS.contains(&top) {
        return Reach::Name;
    }
    if extension == "log" {
        return Reach::Read;
    }
    if !SETTINGS.contains(&extension) {
        return Reach::Name;
    }
    let starts_something = name == "spigot.yml"
        || name.ends_with("launcher.properties")
        || extension == "txt" && name.contains("args");
    if starts_something || top == "logs" {
        Reach::Read
    } else {
        Reach::Write
    }
}

/// The path from the server folder once links and short names are followed.
/// The last part may not exist yet.
fn real_path(server_dir: &Path, relative: &str) -> Result<String, CoreError> {
    let path = files::resolve_item(server_dir, relative)?;
    let base = server_dir.canonicalize().map_err(|_| refused())?;
    let real = if path.symlink_metadata().is_ok() {
        path.canonicalize().map_err(|_| refused())?
    } else {
        let folder = path.parent().ok_or_else(refused)?;
        let name = path.file_name().ok_or_else(refused)?;
        folder.canonicalize().map_err(|_| refused())?.join(name)
    };
    let inside = real.strip_prefix(&base).map_err(|_| refused())?;
    let parts: Vec<String> = inside
        .components()
        .map(|part| part.as_os_str().to_string_lossy().to_string())
        .collect();
    Ok(parts.join("/"))
}

pub fn reach(server_dir: &Path, relative: &str) -> Reach {
    let Ok(real) = real_path(server_dir, relative) else {
        return Reach::Name;
    };
    let (named, real) = (by_name(relative), by_name(&real));
    match (named, real) {
        (Reach::Name, _) | (_, Reach::Name) => Reach::Name,
        (Reach::Read, _) | (_, Reach::Read) => Reach::Read,
        _ => Reach::Write,
    }
}

fn is_removable(relative: &str) -> bool {
    let path = relative.to_lowercase();
    let mut parts = path.split('/');
    let top = parts.next().unwrap_or_default();
    !PROGRAMS.contains(&top)
        && !path.split('/').any(|part| part.starts_with('.'))
        && !(parts.next().is_none() && ELSEWHERE.contains(&top))
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_string()
    } else {
        format!("{folder}/{name}")
    }
}

pub fn list(server_dir: &Path, folder: &str) -> Result<Folder, CoreError> {
    let all = files::list(server_dir, folder)?;
    let total = all.len();
    let entries = all
        .into_iter()
        .take(MOST_ENTRIES)
        .map(|file| {
            let path = join(folder, &file.name);
            let reach = if file.is_dir || file.size_bytes > LARGEST_TEXT as u64 {
                Reach::Name
            } else {
                reach(server_dir, &path)
            };
            Entry {
                reach,
                removable: is_removable(&path),
                file,
            }
        })
        .collect();
    Ok(Folder { entries, total })
}

/// The ones of the very device that asks: everything is the person's, and only
/// what is not text cannot be opened.
pub fn list_own(server_dir: &Path, folder: &str) -> Result<Folder, CoreError> {
    let all = files::list(server_dir, folder)?;
    let total = all.len();
    let entries = all
        .into_iter()
        .take(MOST_ENTRIES)
        .map(|file| {
            let name = file.name.to_lowercase();
            let extension = name.rsplit_once('.').map_or("", |(_, end)| end);
            let closed = file.is_dir
                || file.size_bytes > files::MAX_TEXT_BYTES
                || NOT_TEXT.contains(&extension);
            Entry {
                reach: if closed { Reach::Name } else { Reach::Write },
                removable: true,
                file,
            }
        })
        .collect();
    Ok(Folder { entries, total })
}

/// With whether it can also be changed.
pub fn read(server_dir: &Path, relative: &str) -> Result<(TextFile, bool), CoreError> {
    let reach = reach(server_dir, relative);
    if reach == Reach::Name {
        return Err(CoreError::message(
            "This file can only be opened on the PC.".to_string(),
        ));
    }
    let file = files::read_text(server_dir, relative)?;
    if file.text.len() > LARGEST_TEXT {
        return Err(CoreError::message(
            "This file is too large to edit here.".to_string(),
        ));
    }
    Ok((file, reach == Reach::Write))
}

fn check_write(server_dir: &Path, relative: &str) -> Result<(), CoreError> {
    if reach(server_dir, relative) == Reach::Write {
        Ok(())
    } else {
        Err(refused())
    }
}

/// Returns its new revision.
pub fn write(
    server_dir: &Path,
    relative: &str,
    text: &str,
    revision: &str,
) -> Result<String, CoreError> {
    check_write(server_dir, relative)?;
    Ok(files::write_text(server_dir, relative, text, revision)?.revision)
}

/// Some letters are the same as others for a disk (`ſ` and `s`), so a new name
/// with them could pass for one that is not allowed.
fn check_new(server_dir: &Path, folder: &str, name: &str, is_dir: bool) -> Result<(), CoreError> {
    let name = name.trim();
    if !name.is_ascii() {
        return Err(CoreError::message(
            "Use only letters without accents, numbers and symbols in the name.".to_string(),
        ));
    }
    let path = join(folder, name);
    if !is_dir {
        return check_write(server_dir, &path);
    }
    if is_removable(&path) && is_removable(&real_path(server_dir, &path)?) {
        Ok(())
    } else {
        Err(refused())
    }
}

pub fn create(server_dir: &Path, folder: &str, name: &str, is_dir: bool) -> Result<(), CoreError> {
    check_new(server_dir, folder, name, is_dir)?;
    files::create(server_dir, folder, name, is_dir)
}

/// Only files: with a folder, what is inside would change place unseen.
pub fn rename(server_dir: &Path, relative: &str, name: &str) -> Result<(), CoreError> {
    check_write(server_dir, relative)?;
    if files::resolve_item(server_dir, relative)?.is_dir() {
        return Err(refused());
    }
    let folder = relative.rsplit_once('/').map_or("", |(folder, _)| folder);
    check_new(server_dir, folder, name, false)?;
    files::rename(server_dir, relative, name)
}

pub fn remove(server_dir: &Path, relative: &str) -> Result<(), CoreError> {
    if !is_removable(relative) || !is_removable(&real_path(server_dir, relative)?) {
        return Err(refused());
    }
    trash::put(server_dir, relative)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn server(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fogat-reach-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for folder in ["plugins/Essentials", "libraries/net", "logs", "world"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        for (path, text) in [
            ("plugins/Essentials/config.yml", "a: 1\n"),
            ("spigot.yml", "settings:\n  restart-script: ./start.sh\n"),
            ("server.properties", "rcon.password=x\n"),
            ("eula.txt", "eula=false\n"),
            ("run.sh", "java\n"),
            ("user_jvm_args.txt", "-Xmx2G\n"),
            ("server.jar", "x"),
            ("libraries/net/unix_args.txt", "-cp x\n"),
            ("libraries/net/a.json", "{}"),
            ("logs/latest.log", "hello\n"),
            ("bukkit.yml", "b: 1\n"),
        ] {
            std::fs::write(dir.join(path), text).unwrap();
        }
        dir
    }

    #[test]
    fn only_settings_can_be_changed() {
        let dir = server("names");
        for (path, wanted) in [
            ("plugins/Essentials/config.yml", Reach::Write),
            ("bukkit.yml", Reach::Write),
            ("world/notes.txt", Reach::Write),
            ("spigot.yml", Reach::Read),
            ("SPIGOT.YML", Reach::Read),
            ("user_jvm_args.txt", Reach::Read),
            ("fabric-server-launcher.properties", Reach::Read),
            ("logs/latest.log", Reach::Read),
            ("logs/a.txt", Reach::Read),
            ("run.sh", Reach::Name),
            ("run.bat", Reach::Name),
            ("run.bat:a.txt", Reach::Name),
            ("server.jar", Reach::Name),
            ("Server.Properties", Reach::Name),
            ("eula.txt", Reach::Name),
            ("libraries/net/a.json", Reach::Name),
            ("Libraries/net/a.json", Reach::Name),
            (".fogat/startup.json", Reach::Name),
            ("plugins/.hidden/a.yml", Reach::Name),
            ("plugins/Essentials/secrets.yml", Reach::Name),
            ("noextension", Reach::Name),
            ("../other/a.yml", Reach::Name),
            ("/etc/a.conf", Reach::Name),
            ("plugins/../spigot.yml", Reach::Name),
            ("", Reach::Name),
        ] {
            assert_eq!(reach(&dir, path), wanted, "{path:?}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_owner_opens_everything_that_is_text() {
        let dir = server("own");
        let shown = list_own(&dir, "").unwrap();
        let of = |name: &str| shown.entries.iter().find(|e| e.file.name == name).unwrap();
        for name in ["server.properties", "spigot.yml", "run.sh", "eula.txt"] {
            assert_eq!(of(name).reach, Reach::Write, "{name}");
        }
        assert_eq!(of("server.jar").reach, Reach::Name);
        assert!(of("server.jar").removable && of("libraries").removable);
        assert!(list_own(&dir, "../").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nothing_that_starts_a_program_is_written() {
        let dir = server("write");
        let (file, can) = read(&dir, "plugins/Essentials/config.yml").unwrap();
        assert!(can);
        let new = write(
            &dir,
            "plugins/Essentials/config.yml",
            "a: 2\n",
            &file.revision,
        );
        assert_ne!(new.unwrap(), file.revision);
        for path in ["spigot.yml", "user_jvm_args.txt", "run.sh", "eula.txt"] {
            let revision = files::read_text(&dir, path).unwrap().revision;
            assert!(write(&dir, path, "x", &revision).is_err(), "{path}");
        }
        assert!(read(&dir, "server.properties").is_err());
        assert!(!read(&dir, "spigot.yml").unwrap().1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_new_name_cannot_make_a_program_of_it() {
        let dir = server("rename");
        for name in [
            "run.sh",
            "a.jar",
            "a.bat",
            "spigot.yml",
            "Spigot.yml ",
            "\u{17f}pigot.yml",
            "user_jvm_args.txt",
            "eula.txt",
            "server.properties",
            ".a.yml",
            "../a.yml",
            "x/a.yml",
        ] {
            let _ = std::fs::remove_file(dir.join("spigot.yml"));
            assert!(create(&dir, "", name, false).is_err(), "{name:?}");
            assert!(rename(&dir, "bukkit.yml", name).is_err(), "{name:?}");
        }
        for name in ["libraries", "versions", ".fogat", "Cache", "x/y"] {
            assert!(create(&dir, "", name, true).is_err(), "{name:?}");
        }
        assert!(create(&dir, "libraries", "x", true).is_err());
        assert!(rename(&dir, "run.sh", "run.txt").is_err());
        assert!(rename(&dir, "plugins", "plugins.yml").is_err());
        create(&dir, "plugins", "New", true).unwrap();
        create(&dir, "plugins/New", "a.yml", false).unwrap();
        rename(&dir, "plugins/New/a.yml", "b.yml").unwrap();
        assert!(dir.join("plugins/New/b.yml").is_file());
        // A folder can look like a file: it is still not renamed.
        create(&dir, "plugins", "folder.yml", true).unwrap();
        assert!(rename(&dir, "plugins/folder.yml", "other.yml").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_starts_the_server_is_not_removed() {
        let dir = server("remove");
        for path in [
            "libraries",
            "libraries/net",
            "server.properties",
            "eula.txt",
            ".fogat",
        ] {
            assert!(remove(&dir, path).is_err(), "{path}");
        }
        remove(&dir, "bukkit.yml").unwrap();
        assert!(!dir.join("bukkit.yml").exists());
        assert_eq!(trash::list(&dir).len(), 1);
        let shown = list(&dir, "").unwrap();
        let of = |name: &str| shown.entries.iter().find(|e| e.file.name == name).unwrap();
        assert!(!of("libraries").removable && of("plugins").removable);
        assert_eq!(of("spigot.yml").reach, Reach::Read);
        assert_eq!(shown.total, shown.entries.len());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_as_free_as_what_it_leads_to() {
        use std::os::unix::fs::symlink;
        let dir = server("links");
        symlink(dir.join("run.sh"), dir.join("notes.txt")).unwrap();
        symlink(dir.join("spigot.yml"), dir.join("other.yml")).unwrap();
        symlink(dir.join("libraries"), dir.join("books")).unwrap();
        symlink("/etc", dir.join("etc")).unwrap();
        assert_eq!(reach(&dir, "notes.txt"), Reach::Name);
        assert_eq!(reach(&dir, "other.yml"), Reach::Read);
        assert_eq!(reach(&dir, "books/net/a.json"), Reach::Name);
        assert_eq!(reach(&dir, "etc/a.conf"), Reach::Name);
        assert!(create(&dir, "books", "a.json", false).is_err());
        assert!(create(&dir, "books", "a", true).is_err());
        assert!(remove(&dir, "books/net").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
