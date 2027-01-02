//! Import an existing server, or duplicate one of Fogat's, by copying its
//! folder without touching the original.

use crate::backups::BACKUPS_DIR;
use crate::mcjars::ProgressCallback;
use crate::{bds, geyser, own, properties, CoreError};
use std::path::{Path, PathBuf};

/// The folder of a server with this name: the same one, without what some
/// system, Java or Paper (`!` and `+`) does not accept in a path.
pub fn folder_name(name: &str) -> String {
    // Java on Windows does not open every letter in a path.
    let accepted = |c: char| {
        (c.is_alphanumeric() && (!cfg!(windows) || c.is_ascii())) || " -_.()',&".contains(c)
    };
    let mut folder = String::new();
    for c in name.trim().chars() {
        let c = if accepted(c) { c } else { '-' };
        if folder.len() + c.len_utf8() > 80 {
            break;
        }
        if !(c == '-' && folder.ends_with('-')) {
            folder.push(c);
        }
    }
    let folder = folder.trim_matches([' ', '-', '.']);
    let stem = folder.split('.').next().unwrap_or_default().trim_end();
    let of_windows = ["con", "prn", "aux", "nul"].contains(&stem.to_lowercase().as_str())
        || (stem.len() == 4
            && stem.ends_with(|c: char| c.is_ascii_digit())
            && ["com", "lpt"].iter().any(|port| {
                stem.get(..3)
                    .is_some_and(|start| start.eq_ignore_ascii_case(port))
            }));
    if folder.is_empty() {
        "Server".to_string()
    } else if of_windows {
        format!("Server {folder}")
    } else {
        folder.to_string()
    }
}

/// The same name for the second, third... server that is called the same.
fn numbered(folder: &str, number: u32) -> String {
    if number < 2 {
        folder.to_string()
    } else {
        format!("{folder} ({number})")
    }
}

/// Whether a folder is already called as a server with this name would be.
pub(crate) fn is_named_after(folder: &str, name: &str) -> bool {
    let wanted = folder_name(name);
    folder == wanted
        || folder
            .strip_prefix(&format!("{wanted} ("))
            .and_then(|rest| rest.strip_suffix(')'))
            .is_some_and(|number| number.parse::<u32>().is_ok_and(|n| n > 1))
}

/// The first path in `base` for a server with this name that is not `taken`.
pub(crate) fn free_folder(base: &Path, name: &str, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let folder = folder_name(name);
    let mut number = 1;
    loop {
        let path = base.join(numbered(&folder, number));
        if !taken(&path) {
            return path;
        }
        number += 1;
    }
}

/// What is left behind, by the path inside the server folder.
type Skip = dyn Fn(&Path) -> bool;

/// Copies `source` into `base` under a unique name derived from
/// `base_name`. Does not modify the original. Must be called from a
/// blocking thread (the disk copy can take a while).
pub fn import_folder(source: &Path, base: &Path, base_name: &str) -> Result<PathBuf, CoreError> {
    // Logs add nothing to the imported server and are usually large.
    copy_server(
        source,
        base,
        base_name,
        &|path| path == Path::new("logs"),
        &mut |_| {},
    )
}

/// What belongs to the history of a server, or to what is running now.
fn not_duplicated(path: &Path) -> bool {
    let at_root = [
        BACKUPS_DIR,
        "logs",
        "crash-reports",
        own::EDITS,
        own::STAGING,
        own::TRASH,
    ];
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    at_root
        .iter()
        .chain(own::OLD_FOLDERS)
        .any(|skipped| path == Path::new(skipped))
        || name == "session.lock"
        || [".pid", ".part", ".tmp-fogat"]
            .iter()
            .any(|end| name.ends_with(end))
}

/// Like `import_folder`, for a second copy of a server of Fogat.
pub fn duplicate_folder(
    source: &Path,
    base: &Path,
    name: &str,
    progress: ProgressCallback<'_>,
) -> Result<PathBuf, CoreError> {
    copy_server(source, base, name, &not_duplicated, progress)
}

fn copy_server(
    source: &Path,
    base: &Path,
    base_name: &str,
    skip: &Skip,
    progress: ProgressCallback<'_>,
) -> Result<PathBuf, CoreError> {
    if !source.is_dir() {
        return Err(CoreError::message(format!(
            "The server folder does not exist or is not a folder: {}",
            source.display()
        )));
    }
    std::fs::create_dir_all(base)
        .map_err(|err| CoreError::message(format!("Failed to create the servers folder: {err}")))?;
    let canonical_source = source
        .canonicalize()
        .map_err(|err| CoreError::message(format!("Failed to read the specified folder: {err}")))?;
    let canonical_base = base
        .canonicalize()
        .map_err(|err| CoreError::message(format!("Failed to create the servers folder: {err}")))?;
    if canonical_base.starts_with(&canonical_source) {
        return Err(CoreError::message(
            "The destination folder ends up inside the folder you want to import.".to_string(),
        ));
    }
    let mut files = Vec::new();
    list_files(&canonical_source, Path::new(""), skip, &mut files)?;
    let folder = folder_name(base_name);
    let mut destination = base.join(&folder);
    let mut suffix = 2;
    // Creating it says whether it is ours, so only ours is ever removed.
    while let Err(err) = std::fs::create_dir(&destination) {
        if err.kind() != std::io::ErrorKind::AlreadyExists {
            return Err(CoreError::message(format!(
                "Failed to create the destination folder: {err}"
            )));
        }
        destination = base.join(numbered(&folder, suffix));
        suffix += 1;
    }
    if let Err(err) = copy_files(&canonical_source, &destination, &files, progress) {
        // Fogat just created this folder: do not leave half a copy behind.
        let _ = std::fs::remove_dir_all(&destination);
        return Err(err);
    }
    Ok(destination)
}

/// Every folder and file to copy, each folder before what is inside.
fn list_files(
    source: &Path,
    relative: &Path,
    skip: &Skip,
    found: &mut Vec<(PathBuf, bool)>,
) -> Result<(), CoreError> {
    let entries = std::fs::read_dir(source.join(relative))
        .map_err(|err| CoreError::message(format!("Failed to read a server folder: {err}")))?;
    for entry in entries {
        let entry = entry
            .map_err(|err| CoreError::message(format!("Failed to read a server folder: {err}")))?;
        let path = relative.join(entry.file_name());
        if skip(&path) {
            continue;
        }
        let file_type = entry
            .file_type()
            .map_err(|err| CoreError::message(format!("Failed to read a server file: {err}")))?;
        if file_type.is_dir() {
            found.push((path.clone(), true));
            list_files(source, &path, skip, found)?;
        } else if file_type.is_file() {
            found.push((path, false));
        }
        // Symbolic links and other special types are deliberately skipped.
    }
    Ok(())
}

fn copy_files(
    source: &Path,
    destination: &Path,
    files: &[(PathBuf, bool)],
    progress: ProgressCallback<'_>,
) -> Result<(), CoreError> {
    let mut shown = None;
    for (done, (path, is_folder)) in files.iter().enumerate() {
        let percent = done * 100 / files.len();
        if shown != Some(percent) {
            shown = Some(percent);
            progress(format!("Copying the server… {percent}%"));
        }
        if *is_folder {
            std::fs::create_dir_all(destination.join(path)).map_err(|err| {
                CoreError::message(format!("Failed to create the destination folder: {err}"))
            })?;
        } else {
            std::fs::copy(source.join(path), destination.join(path)).map_err(|err| {
                CoreError::message(format!(
                    "Failed to copy {}: {err}",
                    source.join(path).display()
                ))
            })?;
        }
    }
    Ok(())
}

/// A port that a server uses only if its settings turn it on.
fn optional_ports() -> [(&'static str, &'static str, u16); 2] {
    [
        ("enable-query", "query.port", properties::DEFAULT_PORT),
        ("enable-rcon", "rcon.port", 25575),
    ]
}

/// Every port a server takes for something.
pub fn own_ports(dir: &Path) -> Vec<u16> {
    let map = properties::read_properties(dir).unwrap_or_default();
    let number = |key: &str| map.get(key).and_then(|v| v.parse::<u16>().ok());
    let mut ports = vec![properties::server_port(dir)];
    ports.extend(geyser::bedrock_port(dir));
    ports.extend(number("server-portv6"));
    for (switch, key, default) in optional_ports() {
        if map.get(switch).is_some_and(|v| v == "true") {
            ports.push(number(key).unwrap_or(default));
        }
    }
    ports
}

/// Moves a copy to ports that none of the `used` ones are.
pub fn give_own_ports(dir: &Path, mut used: Vec<u16>) -> Result<(), CoreError> {
    let mut free = |first: u16| {
        let port = (first..=u16::MAX)
            .find(|port| !used.contains(port))
            .ok_or_else(|| CoreError::message("There is no free port on this PC.".into()))?;
        used.push(port);
        Ok::<_, CoreError>(port)
    };
    let mut map = properties::read_properties(dir)?;
    let first = if bds::is_bedrock(dir) {
        bds::DEFAULT_PORT
    } else {
        properties::DEFAULT_PORT
    };
    let port = free(first)?;
    map.insert("server-port".into(), port.to_string());
    if map.contains_key("server-portv6") {
        map.insert("server-portv6".into(), free(first)?.to_string());
    }
    for (switch, key, default) in optional_ports() {
        if map.get(switch).is_some_and(|v| v == "true") {
            // Query is UDP, so it can share the number of the game, as usual.
            let own = if key == "query.port" {
                port
            } else {
                free(default)?
            };
            map.insert(key.into(), own.to_string());
        }
    }
    properties::write_properties(dir, &map)?;
    if geyser::configured_port(dir).is_some() {
        geyser::move_port(dir, free(bds::DEFAULT_PORT)?)?;
    }
    Ok(())
}

/// Server jar to use in an already installed/imported folder.
pub fn detect_jar(dir: &Path) -> Option<String> {
    if let Some(program) = crate::bds::program(dir) {
        return Some(program.to_string());
    }
    if crate::altay::is_here(dir) {
        return Some(crate::altay::PROGRAM.to_string());
    }
    if let Some(program) = crate::chorus::program(dir) {
        return Some(program.to_string());
    }
    if let Some(program) = crate::soulshale::program(dir) {
        return Some(program.to_string());
    }
    if let Some(program) = crate::horizon::program(dir) {
        return Some(program);
    }
    let preferred = dir.join("server.jar");
    if preferred.is_file() {
        return Some("server.jar".to_string());
    }
    let mut candidates: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_file()
                && name.to_lowercase().ends_with(".jar")
                && !name.to_lowercase().contains("installer")
            {
                candidates.push(name);
            }
        }
    }
    candidates.sort();
    candidates.into_iter().next()
}

/// What an existing server folder looks like, to fill in the import form.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderInfo {
    pub name: String,
    pub looks_like_server: bool,
    pub kind: Option<String>,
    pub version: Option<String>,
}

pub fn inspect_folder(dir: &Path) -> Result<FolderInfo, CoreError> {
    if !dir.is_dir() {
        return Err(CoreError::message(format!(
            "The server folder does not exist or is not a folder: {}",
            dir.display()
        )));
    }
    let jar = detect_jar(dir);
    let has = |path: &str| dir.join(path).exists();
    let kind = if crate::altay::is_here(dir) {
        Some(crate::altay::KIND)
    } else if crate::endstone::is_here(dir) {
        Some(crate::endstone::KIND)
    } else if crate::chorus::is_here(dir) {
        Some(crate::chorus::KIND)
    } else if crate::bds::is_bedrock(dir) {
        Some(crate::bds::KIND)
    } else if crate::soulshale::program(dir).is_some() {
        Some(crate::soulshale::KIND)
    } else if crate::horizon::was_here(dir) {
        Some(crate::horizon::KIND)
    } else if has("config/sponge") {
        Some("Sponge")
    } else if has("config/leaf-global.yml") {
        Some("Leaf")
    } else if has("purpur.yml") {
        Some("Purpur")
    } else if has("config/paper-global.yml") || has("paper.yml") {
        Some("Paper")
    } else if has("spigot.yml") {
        Some("Spigot")
    } else if has("libraries/net/neoforged") {
        Some("NeoForge")
    } else if has("libraries/net/minecraftforge") {
        Some("Forge")
    } else if has("quilt-server-launch.jar") || has("libraries/org/quiltmc") {
        Some("Quilt")
    } else if has("fabric-server-launch.jar") || has(".fabric") || has("libraries/net/fabricmc") {
        Some("Fabric")
    } else if jar.is_some() && !has("plugins") && !has("mods") {
        Some("Vanilla")
    } else {
        None
    };
    let version = version_from_folder(dir)
        .or_else(|| jar.as_ref().and_then(|j| version_from_jar(&dir.join(j))));
    Ok(FolderInfo {
        name: dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default(),
        looks_like_server: jar.is_some() || has("server.properties"),
        kind: kind.map(|k| k.to_string()),
        version,
    })
}

fn is_version(text: &str) -> bool {
    text.contains('.') && text.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// Paper, Vanilla and Fabric unpack the game into `versions/<version>/`. Only
/// trusted when there is a single one: after an update the old ones remain.
fn version_from_folder(dir: &Path) -> Option<String> {
    let mut found: Vec<String> = std::fs::read_dir(dir.join("versions"))
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|name| is_version(name))
        .collect();
    if found.len() == 1 {
        found.pop()
    } else {
        None
    }
}

fn version_from_jar(jar: &Path) -> Option<String> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(jar).ok()?).ok()?;
    let entry = zip.by_name("version.json").ok()?;
    let data: serde_json::Value = serde_json::from_reader(entry).ok()?;
    let id = data.get("id")?.as_str()?;
    is_version(id).then(|| id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_a_paper_folder() {
        let dir = std::env::temp_dir().join(format!("fogat-inspect-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("versions/1.21.4")).unwrap();
        std::fs::create_dir_all(dir.join("config")).unwrap();
        std::fs::write(dir.join("config/paper-global.yml"), "").unwrap();
        std::fs::write(dir.join("server.jar"), "").unwrap();
        let info = inspect_folder(&dir).unwrap();
        assert_eq!(info.kind.as_deref(), Some("Paper"));
        assert_eq!(info.version.as_deref(), Some("1.21.4"));
        assert!(info.looks_like_server);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recognises_the_new_engines_without_confusing_paper() {
        let root = tempfile::tempdir().unwrap();
        let cases: [(&str, &[(&str, &str)]); 5] = [
            (
                "Leaf",
                &[
                    ("config/leaf-global.yml", ""),
                    ("config/paper-global.yml", ""),
                ],
            ),
            ("Sponge", &[("config/sponge/sponge.conf", "")]),
            ("Spigot", &[("spigot.yml", "")]),
            (
                "Paper",
                &[("config/paper-global.yml", ""), ("spigot.yml", "")],
            ),
            ("Purpur", &[("purpur.yml", ""), ("spigot.yml", "")]),
        ];
        for (expected, files) in cases {
            let dir = root.path().join(expected);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("server.jar"), "").unwrap();
            for (path, text) in files {
                write(&dir, path, text);
            }
            let info = inspect_folder(&dir).unwrap();
            assert_eq!(info.kind.as_deref(), Some(expected), "{expected}");
        }
    }

    fn write(dir: &Path, path: &str, text: &str) {
        std::fs::create_dir_all(dir.join(path).parent().unwrap()).unwrap();
        std::fs::write(dir.join(path), text).unwrap();
    }

    #[test]
    fn a_duplicate_takes_the_server_and_not_its_history() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source");
        let kept = [
            "world/region/r.0.0.mca",
            "plugins/a.jar",
            "mods/b.jar",
            "server-icon.png",
            "whitelist.json",
            ".fogat/manifest.json",
            "config/logs/keep.txt",
        ];
        let left = [
            "backups/a.zip",
            "logs/latest.log",
            "crash-reports/c.txt",
            "world/session.lock",
            "server.pid",
            "config.yml.tmp-fogat",
            "plugins/x.part",
            ".fogat/edits/a.bak",
            ".fogat/trash/t",
            ".fogat/staging/s",
        ];
        for path in kept.iter().chain(&left) {
            write(&source, path, path);
        }
        #[cfg(unix)]
        {
            write(root.path(), "outside/secret", "x");
            std::os::unix::fs::symlink(root.path().join("outside"), source.join("linked")).unwrap();
            std::os::unix::fs::symlink(root.path().join("outside/secret"), source.join("file"))
                .unwrap();
        }
        let base = root.path().join("servers");
        std::fs::create_dir_all(base.join("Copy")).unwrap();
        let mut told = Vec::new();
        let copy = duplicate_folder(&source, &base, "Copy", &mut |text| told.push(text)).unwrap();
        assert_eq!(copy, base.join("Copy (2)"));
        assert!(!told.is_empty());
        for path in kept {
            assert_eq!(std::fs::read_to_string(copy.join(path)).unwrap(), path);
        }
        for path in left.iter().chain(&["linked", "file"]) {
            assert!(!copy.join(path).exists(), "{path}");
            assert!(
                std::fs::symlink_metadata(copy.join(path)).is_err(),
                "{path}"
            );
        }
        assert!(source.join("backups/a.zip").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn a_copy_that_fails_leaves_nothing_of_its_own() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source");
        write(&source, "a", "a");
        write(&source, "z/locked", "z");
        let locked = source.join("z/locked");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Root reads it anyway, and then there is nothing to see.
        if std::fs::read(&locked).is_ok() {
            return;
        }
        let base = root.path().join("servers");
        write(&base, "copy/mine", "1");
        assert!(duplicate_folder(&source, &base, "Copy", &mut |_| {}).is_err());
        let left: Vec<_> = std::fs::read_dir(&base).unwrap().flatten().collect();
        assert_eq!(left.len(), 1, "{left:?}");
        assert!(base.join("Copy/mine").is_file());
    }

    #[test]
    fn a_duplicate_gets_ports_of_its_own() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        write(
            dir,
            "server.properties",
            "server-port=25565\nenable-rcon=true\nrcon.port=25575\nenable-query=true\nquery.port=25565\nmotd=Hi\n",
        );
        let geyser_config = "bedrock:\n  port: 19132\njava:\n  port: 25565\n";
        write(dir, "plugins/Geyser-Spigot/config.yml", geyser_config);
        write(dir, "plugins/Geyser-Spigot.jar", "");
        let used = own_ports(dir);
        assert_eq!(used, [25565, 19132, 25565, 25575]);
        give_own_ports(dir, used.clone()).unwrap();
        let map = properties::read_properties(dir).unwrap();
        assert_eq!(map["server-port"], "25566");
        assert_eq!(map["query.port"], "25566");
        assert_eq!(map["rcon.port"], "25576");
        assert_eq!(map["motd"], "Hi");
        assert_eq!(geyser::bedrock_port(dir), Some(19133));
        assert!(own_ports(dir).iter().all(|port| !used.contains(port)));
    }

    #[test]
    fn a_folder_is_called_like_its_server() {
        assert_eq!(folder_name(" My Server 1 "), "My Server 1");
        assert_eq!(
            folder_name("Survival: día/noche!"),
            if cfg!(windows) {
                "Survival- d-a-noche"
            } else {
                "Survival- día-noche"
            }
        );
        assert_eq!(folder_name("../../etc"), "etc");
        assert_eq!(folder_name("🔥🔥"), "Server");
        assert_eq!(folder_name("con"), "Server con");
        assert_eq!(folder_name("LPT1.txt"), "Server LPT1.txt");
        assert_eq!(folder_name("Console"), "Console");
        assert!(folder_name(&"ñ".repeat(200)).len() <= 80);
        assert!(is_named_after("A (2)", "A") && is_named_after("A", "A"));
        assert!(!is_named_after("server-4", "A") && !is_named_after("A (x)", "A"));
    }
}
