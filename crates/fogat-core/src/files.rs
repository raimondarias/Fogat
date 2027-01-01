//! The server's own files, for the file manager. Every path is relative to
//! the server folder and can never leave it, not even through a link.

use crate::{own, properties, CoreError};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Larger files are for a real editor.
pub(crate) const MAX_TEXT_BYTES: u64 = 2 * 1024 * 1024;

/// Fogat's own data: shown elsewhere (backups) or of no use to a person.
const HIDDEN_AT_ROOT: &[&str] = &["backups", own::DIR, ".fogat-backups", ".fogat-staging"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub name: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    /// Milliseconds since 1970.
    pub modified: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextFile {
    pub text: String,
    /// Changes whenever the content does; used to notice outside changes.
    pub revision: String,
}

/// `what` is a whole message with a `{}` for the cause, so it can be translated.
fn fail(what: &str, err: std::io::Error) -> CoreError {
    CoreError::message(what.replace("{}", &err.to_string()))
}

fn is_hidden(rel: &Path) -> bool {
    match rel.components().next() {
        Some(Component::Normal(first)) => {
            let first = first.to_string_lossy();
            // Windows and macOS do not tell upper from lower case.
            HIDDEN_AT_ROOT.iter().any(|h| first.eq_ignore_ascii_case(h))
        }
        _ => false,
    }
}

/// Turns a relative path into a real one, or refuses it. The parent must
/// exist; the file itself may not (it may be about to be created).
pub fn resolve(server_dir: &Path, relative: &str) -> Result<PathBuf, CoreError> {
    let refused = || CoreError::message(format!("That path is not available: {relative}"));
    let rel = Path::new(relative);
    let plain = rel
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if !plain || relative.contains(['\\', ':', '\0']) || is_hidden(rel) {
        return Err(refused());
    }
    let base = server_dir
        .canonicalize()
        .map_err(|err| fail("Could not open the server folder: {}", err))?;
    let path = base.join(rel);
    let real = if path.symlink_metadata().is_ok() {
        path.canonicalize()
    } else {
        path.parent().unwrap_or(&base).canonicalize()
    }
    .map_err(|_| refused())?;
    if !real.starts_with(&base) || is_hidden(real.strip_prefix(&base).unwrap_or(rel)) {
        return Err(refused());
    }
    Ok(path)
}

/// Same as [`resolve`], but the server folder itself is not accepted.
pub fn resolve_item(server_dir: &Path, relative: &str) -> Result<PathBuf, CoreError> {
    if relative.is_empty() {
        return Err(CoreError::message(
            "That path is not available: /".to_string(),
        ));
    }
    resolve(server_dir, relative)
}

/// A name that works on Windows, macOS and Linux.
pub fn check_new_name(name: &str) -> Result<&str, CoreError> {
    let name = name.trim();
    let valid = !name.is_empty()
        && name.len() <= 200
        && name != "."
        && name != ".."
        && !name.ends_with('.')
        && !name
            .chars()
            .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c));
    if valid {
        Ok(name)
    } else {
        Err(CoreError::message(format!("Invalid file name: {name}")))
    }
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_string()
    } else {
        format!("{folder}/{name}")
    }
}

/// Folders first, then by name.
pub fn list(server_dir: &Path, folder: &str) -> Result<Vec<FileEntry>, CoreError> {
    let path = resolve(server_dir, folder)?;
    let entries =
        std::fs::read_dir(&path).map_err(|err| fail("Could not open the folder: {}", err))?;
    let mut list = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if folder.is_empty() && is_hidden(Path::new(&name)) || name.ends_with(".tmp-fogat") {
            continue;
        }
        let Ok(meta) = std::fs::metadata(entry.path()) else {
            continue;
        };
        list.push(FileEntry {
            name,
            is_dir: meta.is_dir(),
            size_bytes: meta.len(),
            modified: meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .and_then(|time| u64::try_from(time.as_millis()).ok()),
        });
    }
    list.sort_by_key(|entry| (!entry.is_dir, entry.name.to_lowercase()));
    Ok(list)
}

fn revision_of(bytes: &[u8]) -> String {
    format!("{:x}", md5::compute(bytes))
}

pub fn read_text(server_dir: &Path, relative: &str) -> Result<TextFile, CoreError> {
    let path = resolve_item(server_dir, relative)?;
    let size = path
        .metadata()
        .map_err(|err| fail("Could not open the file: {}", err))?
        .len();
    if size > MAX_TEXT_BYTES {
        return Err(CoreError::message(
            "This file is too large to edit here.".to_string(),
        ));
    }
    let bytes = std::fs::read(&path).map_err(|err| fail("Could not open the file: {}", err))?;
    let revision = revision_of(&bytes);
    match String::from_utf8(bytes) {
        Ok(text) if !text.contains('\0') => Ok(TextFile { text, revision }),
        _ => Err(CoreError::message("This is not a text file.".to_string())),
    }
}

/// Saves a text file, keeping a copy of the previous one. `revision` is the
/// one it had when it was opened: if it changed since, nothing is written.
pub fn write_text(
    server_dir: &Path,
    relative: &str,
    text: &str,
    revision: &str,
) -> Result<TextFile, CoreError> {
    let path = resolve_item(server_dir, relative)?;
    if read_text(server_dir, relative)?.revision != revision {
        return Err(CoreError::message(
            "This file changed after you opened it. Open it again before saving.".to_string(),
        ));
    }
    // Through a link, the real file is the one that has to be replaced.
    let path = path
        .canonicalize()
        .map_err(|err| fail("Could not open the file: {}", err))?;
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(CoreError::message(format!("Invalid file name: {relative}")));
    };
    // The copy goes to the server's own folder: next to a plugin's settings,
    // the plugin could load it as one more file.
    let flat = relative.replace('/', "_");
    let copies = server_dir.join(own::EDITS);
    std::fs::create_dir_all(&copies)
        .map_err(|err| fail("Failed to make the backup copy: {}", err))?;
    let stamp = crate::backups::epoch_now();
    std::fs::copy(&path, copies.join(format!("{flat}.{stamp}.bak")))
        .map_err(|err| fail("Failed to make the backup copy: {}", err))?;
    properties::write_atomically(folder, &name.to_string_lossy(), text)?;
    Ok(TextFile {
        text: text.to_string(),
        revision: revision_of(text.as_bytes()),
    })
}

fn free_path(server_dir: &Path, folder: &str, name: &str) -> Result<PathBuf, CoreError> {
    let name = check_new_name(name)?;
    let path = resolve_item(server_dir, &join(folder, name))?;
    if path.symlink_metadata().is_ok() {
        return Err(CoreError::message(format!(
            "There is already something called {name} here."
        )));
    }
    Ok(path)
}

pub fn create(server_dir: &Path, folder: &str, name: &str, is_dir: bool) -> Result<(), CoreError> {
    let path = free_path(server_dir, folder, name)?;
    if is_dir {
        std::fs::create_dir(&path)
    } else {
        std::fs::File::create_new(&path).map(|_| ())
    }
    .map_err(|err| fail("Could not create it: {}", err))
}

pub fn rename(server_dir: &Path, relative: &str, new_name: &str) -> Result<(), CoreError> {
    let source = resolve_item(server_dir, relative)?;
    let folder = relative.rsplit_once('/').map_or("", |(folder, _)| folder);
    let current = relative.rsplit('/').next().unwrap_or(relative);
    let new_name = check_new_name(new_name)?;
    // Changing only upper and lower case is the same file on many disks.
    let dest = if new_name.eq_ignore_ascii_case(current) {
        resolve_item(server_dir, &join(folder, new_name))?
    } else {
        free_path(server_dir, folder, new_name)?
    };
    std::fs::rename(&source, &dest).map_err(|err| fail("Could not rename it: {}", err))
}

pub(crate) fn copy_all(source: &Path, dest: &Path) -> std::io::Result<()> {
    if source.is_dir() {
        std::fs::create_dir(dest)?;
        for entry in std::fs::read_dir(source)? {
            let entry = entry?;
            // Links could point anywhere on the PC.
            if entry.file_type()?.is_symlink() {
                continue;
            }
            copy_all(&entry.path(), &dest.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(source, dest).map(|_| ())
    }
}

/// Copies files from the PC into a folder of the server. Nothing is replaced:
/// if any name is taken, nothing is copied.
pub fn upload(server_dir: &Path, folder: &str, sources: &[PathBuf]) -> Result<usize, CoreError> {
    let base = server_dir
        .canonicalize()
        .map_err(|err| fail("Could not open the server folder: {}", err))?;
    let mut copies = Vec::new();
    for source in sources {
        let name = source
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let real = source
            .canonicalize()
            .map_err(|err| fail("Could not open the file: {}", err))?;
        if base.starts_with(&real) {
            return Err(CoreError::message(
                "A folder cannot be copied inside itself.".to_string(),
            ));
        }
        copies.push((real, free_path(server_dir, folder, &name)?));
    }
    for (source, dest) in &copies {
        // Under another name until it is complete.
        let part = dest.with_file_name(format!(
            "{}.tmp-fogat",
            dest.file_name().unwrap_or_default().to_string_lossy()
        ));
        let result = copy_all(source, &part).and_then(|()| std::fs::rename(&part, dest));
        if let Err(err) = result {
            let _ = std::fs::remove_dir_all(&part);
            let _ = std::fs::remove_file(&part);
            return Err(fail("Could not copy the file: {}", err));
        }
    }
    Ok(copies.len())
}

/// A piece of a file that arrives little by little, in order from the
/// beginning. Each one has its own folder, so that none takes the name of
/// another. Returns where it is.
pub fn take_in(
    folder: &Path,
    number: u32,
    name: &str,
    at: u64,
    data: &str,
) -> Result<PathBuf, CoreError> {
    let problem = |err| fail("Could not copy the file: {}", err);
    let out_of_order = || problem(std::io::ErrorKind::InvalidData.into());
    let data = STANDARD.decode(data).map_err(|_| out_of_order())?;
    let folder = folder.join(number.to_string());
    let path = folder.join(check_new_name(name)?);
    let mut file = if at == 0 {
        std::fs::create_dir_all(&folder).map_err(problem)?;
        std::fs::File::create(&path)
    } else {
        std::fs::File::options().append(true).open(&path)
    }
    .map_err(problem)?;
    if file.metadata().map_err(problem)?.len() != at {
        return Err(out_of_order());
    }
    file.write_all(&data).map_err(problem)?;
    Ok(path)
}

/// Settings files of the server software (not of each mod or plugin) that
/// exist in this server, whatever its type.
pub fn config_files(server_dir: &Path) -> Vec<String> {
    let world = properties::level_name(server_dir);
    [
        "config/paper-global.yml",
        "config/paper-world-defaults.yml",
        "config/leaf-global.yml",
        "config/sponge/sponge.conf",
        "config/sponge/global.conf",
        "paper.yml",
        "purpur.yml",
        "spigot.yml",
        "bukkit.yml",
        "config/fml.toml",
        "config/neoforge-common.toml",
        "config/neoforge-server.toml",
        "config/forge-common.toml",
    ]
    .iter()
    .map(|path| path.to_string())
    .chain(
        ["neoforge-server.toml", "forge-server.toml"]
            .iter()
            .map(|name| format!("{world}/serverconfig/{name}")),
    )
    .filter(|path| resolve_item(server_dir, path).is_ok_and(|p| p.is_file()))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fogat-files-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("plugins/Essentials")).unwrap();
        std::fs::create_dir_all(dir.join("backups")).unwrap();
        std::fs::write(dir.join("plugins/Essentials/config.yml"), "a: 1\n").unwrap();
        dir
    }

    #[test]
    fn a_file_arrives_in_pieces_and_in_order() {
        let root = tempfile::tempdir().unwrap();
        let take =
            |name: &str, at, text: &str| take_in(root.path(), 1, name, at, &STANDARD.encode(text));
        take("a.jar", 0, "old and longer").unwrap();
        take("a.jar", 0, "one ").unwrap();
        assert!(take("a.jar", 9, "x").is_err());
        let path = take("a.jar", 4, "two").unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), "one two");
        for name in ["../a", "a/b", "..", ""] {
            assert!(take(name, 0, "x").is_err(), "{name:?}");
        }
    }

    #[test]
    fn paths_never_leave_the_server() {
        let dir = server("escape");
        for bad in [
            "..",
            "../x",
            "plugins/../../x",
            "/etc/passwd",
            "C:\\x",
            "plugins\\..\\x",
            "backups",
            "Backups/a.zip",
            ".fogat-backups/x",
            ".fogat/manifest.json",
        ] {
            assert!(resolve(&dir, bad).is_err(), "{bad}");
        }
        assert!(resolve(&dir, "plugins/new.txt").is_ok());
        assert!(resolve_item(&dir, "").is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc", dir.join("link")).unwrap();
            assert!(list(&dir, "link").is_err());
            assert!(read_text(&dir, "link/hosts").is_err());
            std::os::unix::fs::symlink(dir.join("backups"), dir.join("sneaky")).unwrap();
            assert!(list(&dir, "sneaky").is_err());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn saving_keeps_a_copy_and_notices_outside_changes() {
        let dir = server("save");
        let path = "plugins/Essentials/config.yml";
        let opened = read_text(&dir, path).unwrap();
        let saved = write_text(&dir, path, "a: 2\n", &opened.revision).unwrap();
        assert_eq!(read_text(&dir, path).unwrap(), saved);
        let copies: Vec<_> = std::fs::read_dir(dir.join(own::EDITS))
            .unwrap()
            .flatten()
            .collect();
        assert_eq!(std::fs::read_to_string(copies[0].path()).unwrap(), "a: 1\n");
        // Still has the old revision: someone else saved in between.
        assert!(write_text(&dir, path, "a: 3\n", &opened.revision).is_err());
        assert_eq!(read_text(&dir, path).unwrap().text, "a: 2\n");
        std::fs::write(dir.join("ops.json"), "[]").unwrap();
        let ops = read_text(&dir, "ops.json").unwrap();
        write_text(&dir, "ops.json", "[1]", &ops.revision).unwrap();
        std::fs::write(dir.join("x.bin"), [0u8, 159, 1]).unwrap();
        assert!(read_text(&dir, "x.bin").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn creating_renaming_and_uploading_never_replace() {
        let dir = server("write");
        create(&dir, "", "notes.txt", false).unwrap();
        assert!(create(&dir, "", "notes.txt", false).is_err());
        assert!(create(&dir, "", "a/b", true).is_err());
        create(&dir, "", "docs", true).unwrap();
        assert!(rename(&dir, "notes.txt", "docs").is_err());
        assert!(rename(&dir, "notes.txt", "../x").is_err());
        rename(&dir, "notes.txt", "Notes.txt").unwrap();

        let source = server("write-source");
        std::fs::write(source.join("Notes.txt"), "other").unwrap();
        std::fs::write(source.join("new.txt"), "new").unwrap();
        let both = [source.join("new.txt"), source.join("Notes.txt")];
        assert!(upload(&dir, "", &both).is_err());
        assert!(!dir.join("new.txt").exists(), "all or nothing");
        assert_eq!(upload(&dir, "docs", &both).unwrap(), 2);
        assert_eq!(upload(&dir, "docs", &[source.join("plugins")]).unwrap(), 1);
        assert!(dir.join("docs/plugins/Essentials/config.yml").is_file());
        assert!(upload(&dir, "docs", std::slice::from_ref(&dir)).is_err());
        let names: Vec<_> = list(&dir, "")
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert_eq!(names, ["docs", "plugins", "Notes.txt"]);
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&source).unwrap();
    }

    #[test]
    fn only_existing_settings_files_are_listed() {
        let dir = server("configs");
        std::fs::write(dir.join("spigot.yml"), "").unwrap();
        std::fs::create_dir_all(dir.join("world/serverconfig")).unwrap();
        std::fs::write(dir.join("world/serverconfig/forge-server.toml"), "").unwrap();
        assert_eq!(
            config_files(&dir),
            ["spigot.yml", "world/serverconfig/forge-server.toml"]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn new_engine_settings_are_listed_when_present() {
        let dir = server("new-configs");
        std::fs::create_dir_all(dir.join("config/sponge")).unwrap();
        std::fs::write(dir.join("config/leaf-global.yml"), "").unwrap();
        std::fs::write(dir.join("config/sponge/sponge.conf"), "").unwrap();
        std::fs::write(dir.join("config/sponge/global.conf"), "").unwrap();
        assert_eq!(
            config_files(&dir),
            [
                "config/leaf-global.yml",
                "config/sponge/sponge.conf",
                "config/sponge/global.conf"
            ]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
