//! Plugins of the servers for Bedrock that have them: `.phar` of Altay, and of
//! Endstone `.whl` in Python or, in C++, the library of each system. All can do
//! anything the server can. The lists are made by `scripts/bedrock-plugins.py`.

use crate::content::{self, move_into, InstallOutcome, Staging};
use crate::downloads::{download_file, http_client_with_timeout};
use crate::mcjars::ProgressCallback;
use crate::{altay, endstone, CoreError, InstalledModRecord};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const LISTS: &str = "https://catalog.xero.lol/files/";
const FRESH: Duration = Duration::from_secs(300);
const LARGEST_LIST: u64 = 8 * 1024 * 1024;
pub const FOLDER: &str = "plugins";
/// Where the files of each list may come from.
const ALTAY_FROM: &[&str] = &["https://hub.getaltay.org/download/"];
const ENDSTONE_FROM: &[&str] = &["https://github.com/", "https://files.pythonhosted.org/"];
const ICONS: &[&str] = &[
    "https://hub.getaltay.org/icon/",
    "https://avatars.githubusercontent.com/",
];

/// Of the systems where Endstone runs: on a Mac it is a Linux.
const LIBRARY: &str = if cfg!(windows) { ".dll" } else { ".so" };

/// How the plugins of a server end.
pub fn endings(kind: &str) -> &'static [&'static str] {
    match kind {
        altay::KIND => &[".phar"],
        endstone::KIND => &[".whl", LIBRARY],
        _ => &[],
    }
}

/// Whether a server of this kind has this kind of plugins.
pub fn has_plugins(kind: &str) -> bool {
    !endings(kind).is_empty()
}

/// Whether a file of the folder of plugins is one, on or off.
pub fn is_plugin(kind: &str, file_name: &str) -> bool {
    let name = file_name.to_ascii_lowercase();
    let name = name.strip_suffix(content::DISABLED).unwrap_or(&name);
    !name.starts_with('.') && endings(kind).iter().any(|end| name.ends_with(end))
}

fn prefix(kind: &str) -> String {
    format!("{}:", kind.to_lowercase())
}

/// The kind of server whose list this project is from, if it is from one.
pub fn list_of(project_id: &str) -> Option<&'static str> {
    [altay::KIND, endstone::KIND]
        .into_iter()
        .find(|kind| project_id.starts_with(&prefix(kind)))
}

// ---- The lists ----

#[derive(Deserialize)]
struct Answer {
    version: u32,
    plugins: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    title: String,
    repo: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    tags: Vec<String>,
    icon: Option<String>,
    #[serde(default)]
    stars: u64,
    updated: Option<String>,
    version: String,
    file: File,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct File {
    name: String,
    url: String,
    size: u64,
    sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    pub project_id: String,
    pub title: String,
    /// `owner/name` on GitHub.
    pub repo: String,
    pub description: String,
    pub tags: Vec<String>,
    pub icon_url: Option<String>,
    pub stars: u64,
    pub updated_at: Option<String>,
    pub version: String,
    pub size: u64,
    #[serde(skip)]
    file: File,
}

fn is_right(kind: &str, entry: &Entry) -> bool {
    let from = if kind == altay::KIND {
        ALTAY_FROM
    } else {
        ENDSTONE_FROM
    };
    let file = &entry.file;
    let plain = |text: &str| {
        !text.is_empty()
            && !text.contains("..")
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
    };
    plain(&entry.id)
        && entry
            .repo
            .split_once('/')
            .is_some_and(|(owner, name)| plain(owner) && plain(name))
        && content::plain_name(&file.name).is_ok()
        && content::is_enabled(&file.name)
        && is_plugin(kind, &file.name)
        && from.iter().any(|start| file.url.starts_with(start))
        && file.sha256.len() == 64
        && file.sha256.bytes().all(|b| b.is_ascii_hexdigit())
}

fn listed_in(kind: &str, answer: Answer) -> Vec<Listed> {
    answer
        .plugins
        .into_iter()
        .filter(|entry| is_right(kind, entry))
        .map(|entry| Listed {
            project_id: format!("{}{}", prefix(kind), entry.id),
            title: entry.title,
            repo: entry.repo,
            description: entry.description,
            tags: entry.tags,
            icon_url: entry
                .icon
                .filter(|url| ICONS.iter().any(|start| url.starts_with(start))),
            stars: entry.stars,
            updated_at: entry.updated,
            version: entry.version,
            size: entry.file.size,
            file: entry.file,
        })
        .collect()
}

/// Everything there is for a kind of server, kept for a few minutes.
pub fn catalogue(kind: &str) -> Result<Vec<Listed>, CoreError> {
    type Kept = HashMap<String, (Instant, Vec<Listed>)>;
    static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
    if !has_plugins(kind) {
        return Err(not_here());
    }
    if let Ok(kept) = KEPT.lock() {
        let list = kept.as_ref().and_then(|all| all.get(kind));
        if let Some((_, list)) = list.filter(|(when, _)| when.elapsed() < FRESH) {
            return Ok(list.clone());
        }
    }
    let no_answer = |err: String| {
        CoreError::message(format!("Could not open the list of {kind} plugins: {err}"))
    };
    let mut text = Vec::new();
    http_client_with_timeout(30)?
        .get(format!("{LISTS}{}-plugins.json", kind.to_lowercase()))
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|err| no_answer(err.to_string()))?
        .take(LARGEST_LIST)
        .read_to_end(&mut text)
        .map_err(|err| no_answer(err.to_string()))?;
    let answer: Answer = serde_json::from_slice(&text).map_err(|err| no_answer(err.to_string()))?;
    if answer.version != 1 {
        return Err(no_answer(format!("version {}", answer.version)));
    }
    let list = listed_in(kind, answer);
    if let Ok(mut kept) = KEPT.lock() {
        kept.get_or_insert_with(Kept::new)
            .insert(kind.to_string(), (Instant::now(), list.clone()));
    }
    Ok(list)
}

fn not_here() -> CoreError {
    CoreError::message("This server does not use that kind of plugins.".to_string())
}

fn find(project_id: &str) -> Result<Listed, CoreError> {
    let kind = list_of(project_id).ok_or_else(not_here)?;
    catalogue(kind)?
        .into_iter()
        .find(|one| one.project_id == project_id)
        .ok_or_else(|| CoreError::message("That plugin is no longer in the list.".to_string()))
}

/// Where the code of a plugin is.
pub fn page(project_id: &str) -> Result<String, CoreError> {
    Ok(format!("https://github.com/{}", find(project_id)?.repo))
}

/// The version that would replace an installed one, if there is another.
pub fn newer(list: &[Listed], row: &InstalledModRecord) -> Option<String> {
    let plugin = list
        .iter()
        .find(|one| Some(&one.project_id) == row.project_id.as_ref())?;
    (row.version_id.as_ref() != Some(&plugin.version)).then(|| plugin.version.clone())
}

// ---- Files ----

/// Whether a file is what its name says. Nothing of it is run.
fn check(kind: &str, path: &Path, name: &str) -> Result<(), CoreError> {
    let wrong = || {
        CoreError::message(format!(
            "{name} is not a plugin for {kind}. Its plugins end in {}.",
            endings(kind).join(", ")
        ))
    };
    if !content::is_enabled(name) || !is_plugin(kind, name) {
        return Err(wrong());
    }
    let mut file = std::fs::File::open(path).map_err(|_| wrong())?;
    let lower = name.to_ascii_lowercase();
    let right = if lower.ends_with(".whl") {
        // Endstone only loads what says that it is for it.
        let mut zip = zip::ZipArchive::new(file).map_err(|_| wrong())?;
        let points = zip
            .file_names()
            .flatten()
            .find(|entry| entry.ends_with(".dist-info/entry_points.txt"))
            .map(|entry| entry.to_string());
        let mut text = String::new();
        if let Some(mut entry) = points.and_then(|points| zip.by_name(&points).ok()) {
            let _ = entry.by_ref().take(64 * 1024).read_to_string(&mut text);
        }
        text.lines().any(|line| line.trim() == "[endstone]")
    } else if lower.ends_with(".phar") {
        // What a `.phar` begins with, before its files.
        let mut start = Vec::new();
        file.by_ref()
            .take(1024 * 1024)
            .read_to_end(&mut start)
            .map_err(|_| wrong())?;
        let end = b"__HALT_COMPILER();";
        start.windows(end.len()).any(|part| part == end)
    } else {
        let mut start = [0; 4];
        file.read_exact(&mut start).map_err(|_| wrong())?;
        start.starts_with(if cfg!(windows) { b"MZ" } else { b"\x7fELF" })
    };
    right.then_some(()).ok_or_else(wrong)
}

/// Adds plugins from the PC. All are checked and copied before any is put in
/// place; one with the same name is replaced.
pub(crate) fn add_local(
    server_dir: &Path,
    kind: &str,
    sources: &[PathBuf],
) -> Result<Vec<InstalledModRecord>, CoreError> {
    let staging = Staging::new(server_dir)?;
    let mut names = Vec::new();
    for source in sources {
        let name = source
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        check(kind, source, &name)?;
        std::fs::copy(source, staging.path.join(&name))
            .map_err(|err| CoreError::message(format!("Could not save {name}: {err}")))?;
        names.push(name);
    }
    names
        .into_iter()
        .map(|name| {
            move_into(
                &staging.path.join(&name),
                &server_dir.join(FOLDER).join(&name),
            )?;
            Ok(InstalledModRecord {
                file_name: name,
                project_id: None,
                version_id: None,
                title: None,
            })
        })
        .collect()
}

/// Installs a plugin of the lists, or updates it, in place of what `installed`
/// says that the server has of it.
pub fn install(
    server_dir: &Path,
    kind: &str,
    project_id: &str,
    installed: &[InstalledModRecord],
    progress: ProgressCallback<'_>,
) -> Result<InstallOutcome, CoreError> {
    if list_of(project_id) != Some(kind) {
        return Err(not_here());
    }
    let plugin = find(project_id)?;
    let file = &plugin.file;
    let staging = Staging::new(server_dir)?;
    let new = staging.path.join(&file.name);
    progress(format!("Downloading {}…", file.name));
    let hash = file.sha256.to_ascii_lowercase();
    download_file(
        &file.url,
        &new,
        file.size,
        Some(&hash),
        None,
        None,
        progress,
    )?;
    check(kind, &new, &file.name)?;
    let folder = server_dir.join(FOLDER);
    move_into(&new, &folder.join(&file.name))?;
    let mut replaced = Vec::new();
    let old = installed
        .iter()
        .filter(|row| row.project_id.as_deref() == Some(project_id) && row.file_name != file.name);
    for row in old {
        let name = content::plain_name(&row.file_name)?;
        let path = folder.join(name);
        if is_plugin(kind, name) && path.is_file() {
            std::fs::remove_file(&path).map_err(|err| {
                CoreError::message(format!("Could not remove the old version {name}: {err}"))
            })?;
        }
        replaced.push(name.to_string());
    }
    Ok(InstallOutcome {
        files: vec![InstalledModRecord {
            file_name: file.name.clone(),
            project_id: Some(plugin.project_id.clone()),
            version_id: Some(plugin.version.clone()),
            title: Some(plugin.title.clone()),
        }],
        replaced,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    fn wheel(path: &Path, points: &str) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        zip.start_file(
            "endstone_a-1.dist-info/entry_points.txt",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(points.as_bytes()).unwrap();
        zip.finish().unwrap();
    }

    #[test]
    fn each_server_only_takes_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let (from, server) = (dir.path().join("from"), dir.path().join("server"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&server).unwrap();
        wheel(&from.join("good.whl"), "[endstone]\na = a:A\n");
        wheel(&from.join("other.whl"), "[console_scripts]\na = a:A\n");
        std::fs::write(from.join("good.phar"), "<?php __HALT_COMPILER(); ?>x").unwrap();
        std::fs::write(from.join("bad.phar"), "<?php echo 1;").unwrap();
        std::fs::write(from.join("bad.so"), "text").unwrap();
        let add = |kind: &str, names: &[&str]| {
            let files: Vec<PathBuf> = names.iter().map(|name| from.join(name)).collect();
            content::add_local(&server, kind, &files)
        };
        for (kind, name) in [
            (endstone::KIND, "other.whl"),
            (endstone::KIND, "good.phar"),
            (endstone::KIND, "bad.so"),
            (altay::KIND, "bad.phar"),
            (altay::KIND, "good.whl"),
        ] {
            assert!(add(kind, &[name]).is_err(), "{kind} {name}");
        }
        // One wrong file and nothing is changed.
        assert!(add(altay::KIND, &["good.phar", "bad.phar"]).is_err());
        assert!(!server.join(FOLDER).exists());
        assert_eq!(add(altay::KIND, &["good.phar"]).unwrap().len(), 1);
        assert_eq!(add(endstone::KIND, &["good.whl"]).unwrap().len(), 1);
        assert!(server.join("plugins/good.phar").is_file());
        assert!(is_plugin(altay::KIND, "good.phar.disabled"));
        assert!(!is_plugin(altay::KIND, "good.whl"));
        assert!(!is_plugin("Bedrock", "good.whl"));
    }

    #[test]
    fn only_what_is_right_is_listed() {
        let entry = |id: &str, url: &str, name: &str, sha256: &str| {
            serde_json::json!({
                "id": id, "title": "A", "repo": "a/b", "version": "1", "icon": "https://example.com/x.png",
                "file": { "name": name, "url": url, "size": 1, "sha256": sha256 }
            })
        };
        let (hash, hub) = ("a".repeat(64), "https://hub.getaltay.org/download/a/1");
        let answer = serde_json::json!({ "version": 1, "plugins": [
            entry("a", hub, "a.phar", &hash),
            entry("../b", hub, "b.phar", &hash),
            entry("c", "https://example.com/c.phar", "c.phar", &hash),
            entry("d", hub, "../d.phar", &hash),
            entry("e", hub, "e.exe", &hash),
            entry("f", hub, "f.phar", "short"),
        ] });
        let list = listed_in(altay::KIND, serde_json::from_value(answer).unwrap());
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].project_id, "altay:a");
        assert_eq!(list[0].icon_url, None);
        assert_eq!(list_of("altay:a"), Some(altay::KIND));
        assert_eq!(list_of("soulshale:1"), None);
        let mut row = InstalledModRecord {
            file_name: "a.phar".into(),
            project_id: Some("altay:a".into()),
            version_id: Some("0.9".into()),
            title: None,
        };
        assert_eq!(newer(&list, &row).as_deref(), Some("1"));
        row.version_id = Some("1".into());
        assert_eq!(newer(&list, &row), None);
    }
}
