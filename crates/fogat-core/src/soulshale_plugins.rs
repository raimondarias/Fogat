//! Plugins of Soulshale servers. There are three types: native ones (`.soul`)
//! and Java ones (`.jar`), which can do anything the server can, and
//! WebAssembly ones (`.wasm`), which run apart and ask for permissions.
//! The server itself downloads what the last two need to run.

use crate::content::{self, move_into, InstallOutcome, Staging};
use crate::downloads::{download_file, http_client_with_timeout};
use crate::mcjars::ProgressCallback;
use crate::soulshale::{KIND, SETTINGS};
use crate::{properties, CoreError, InstalledModRecord};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const CATALOGUE: &str = "https://soulshale.org/plugins.json";
const DOWNLOADS: &str = "https://github.com/";
const IMAGES: &str = "https://soulshale.org/";
/// The list may be asked for a few times a minute, and changes a few a day.
const FRESH: Duration = Duration::from_secs(300);
const LARGEST_CATALOGUE: u64 = 16 * 1024 * 1024;
/// Goes before the number of a project, to tell it from one of Modrinth.
const PROJECT: &str = "soulshale:";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PluginType {
    Native,
    Wasm,
    Java,
}

impl PluginType {
    /// Of a file, on or off. The server ignores names that start with a dot.
    pub fn of(file_name: &str) -> Option<Self> {
        let name = file_name.to_ascii_lowercase();
        let name = name.strip_suffix(content::DISABLED).unwrap_or(&name);
        if name.starts_with('.') {
            None
        } else if name.ends_with(".soul") {
            Some(Self::Native)
        } else if name.ends_with(".wasm") {
            Some(Self::Wasm)
        } else if name.ends_with(".jar") {
            Some(Self::Java)
        } else {
            None
        }
    }

    pub fn folder(self) -> &'static str {
        match self {
            Self::Wasm => "plugins/wasm",
            Self::Native | Self::Java => "plugins",
        }
    }
}

/// How plugins call the type of this PC.
fn target() -> Option<&'static str> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "x86_64-pc-windows-msvc",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        _ => return None,
    })
}

// ---- The switch of the server ----

fn unreadable(err: impl std::fmt::Display) -> CoreError {
    CoreError::message(format!("Could not read {SETTINGS}: {err}"))
}

pub(crate) fn settings(server_dir: &Path) -> Result<toml_edit::DocumentMut, CoreError> {
    match std::fs::read_to_string(server_dir.join(SETTINGS)) {
        Ok(text) => text.parse().map_err(unreadable),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
        Err(err) => Err(unreadable(err)),
    }
}

/// Whether the server loads its plugins: it does unless told not to.
pub fn are_on(server_dir: &Path) -> Result<bool, CoreError> {
    Ok(settings(server_dir)?
        .get("plugins")
        .and_then(|plugins| plugins.get("enabled"))
        .and_then(|enabled| enabled.as_bool())
        .unwrap_or(true))
}

/// Makes the server load its plugins. The rest of its settings, with their
/// comments, stay as they are.
pub fn turn_on(server_dir: &Path) -> Result<(), CoreError> {
    if are_on(server_dir)? {
        return Ok(());
    }
    let mut settings = settings(server_dir)?;
    settings["plugins"]["enabled"] = toml_edit::value(true);
    properties::write_atomically(server_dir, SETTINGS, &settings.to_string())
}

// ---- Files of the person ----

/// Whether the file is what its name says, and works on this PC.
fn check(path: &Path, name: &str, target: Option<&str>) -> Result<PluginType, CoreError> {
    let wrong = || CoreError::message(format!("{name} is not a mod or plugin."));
    // One that is off would be put in place without working.
    let kind = PluginType::of(name)
        .filter(|_| content::is_enabled(name))
        .ok_or_else(wrong)?;
    let mut file = std::fs::File::open(path).map_err(|_| wrong())?;
    if kind == PluginType::Wasm {
        let mut start = [0; 4];
        file.read_exact(&mut start).map_err(|_| wrong())?;
        return (&start == b"\0asm").then_some(kind).ok_or_else(wrong);
    }
    let zip = zip::ZipArchive::new(file).map_err(|_| wrong())?;
    if kind == PluginType::Native {
        if zip.index_for_name("plugin.toml").is_none() {
            return Err(wrong());
        }
        let mut made_for = zip
            .file_names()
            .flatten()
            .filter_map(|entry| {
                let (target, _) = entry.strip_prefix("native/")?.split_once('/')?;
                Some(target.to_string())
            })
            .peekable();
        if made_for.peek().is_some() && !made_for.any(|one| Some(one.as_str()) == target) {
            return Err(CoreError::message(format!(
                "{name} was not made for this type of PC."
            )));
        }
    }
    Ok(kind)
}

/// Adds plugins from the PC. All are checked and copied before any is put in
/// place; one with the same name is replaced.
pub(crate) fn add_local(
    server_dir: &Path,
    sources: &[PathBuf],
) -> Result<Vec<InstalledModRecord>, CoreError> {
    let staging = Staging::new(server_dir)?;
    let mut files = Vec::new();
    for source in sources {
        let name = source
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let kind = check(source, &name, target())?;
        std::fs::copy(source, staging.path.join(&name))
            .map_err(|err| CoreError::message(format!("Could not save {name}: {err}")))?;
        files.push((kind, name));
    }
    turn_on(server_dir)?;
    files
        .into_iter()
        .map(|(kind, name)| {
            let dest = server_dir.join(kind.folder()).join(&name);
            move_into(&staging.path.join(&name), &dest)?;
            Ok(InstalledModRecord {
                file_name: name,
                project_id: None,
                version_id: None,
                title: None,
            })
        })
        .collect()
}

// ---- The catalogue of soulshale.org ----

#[derive(Deserialize)]
struct Answer {
    version: u32,
    plugins: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    repo_id: u64,
    name: String,
    repo: String,
    #[serde(default)]
    description: String,
    title: Option<String>,
    #[serde(default)]
    category: String,
    image: Option<Image>,
    #[serde(default)]
    stars: u64,
    updated_at: Option<String>,
    release: Option<Release>,
}

#[derive(Deserialize)]
struct Image {
    url: String,
}

#[derive(Deserialize)]
struct Release {
    tag: String,
    version: String,
    published_at: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    url: String,
    size: u64,
    kind: String,
    #[serde(default)]
    targets: Vec<String>,
    sha256: Option<String>,
}

/// One file of a plugin that works on this PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub kind: PluginType,
    pub size: u64,
    #[serde(skip)]
    name: String,
    #[serde(skip)]
    url: String,
    #[serde(skip)]
    sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    pub project_id: String,
    pub title: String,
    /// `owner/name` on GitHub: nobody checks the names of the authors.
    pub repo: String,
    pub description: String,
    pub category: String,
    pub icon_url: Option<String>,
    pub stars: u64,
    pub updated_at: Option<String>,
    pub version: String,
    pub published_at: Option<String>,
    /// Empty when it does not work on this PC.
    pub downloads: Vec<Download>,
    #[serde(skip)]
    tag: String,
}

fn no_answer(err: impl std::fmt::Display) -> CoreError {
    CoreError::message(format!("Could not open the Soulshale plugin list: {err}"))
}

/// Something that can be downloaded, if everything about it is right: without
/// its hash it is not offered.
fn download_of(asset: Asset, target: Option<&str>) -> Option<Download> {
    let kind = match asset.kind.as_str() {
        "native" if asset.targets.iter().any(|one| Some(one.as_str()) == target) => {
            PluginType::Native
        }
        "wasm" => PluginType::Wasm,
        _ => return None,
    };
    let sha256 = asset
        .sha256
        .filter(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let fits = content::plain_name(&asset.name).is_ok()
        && content::is_enabled(&asset.name)
        && PluginType::of(&asset.name) == Some(kind)
        && asset.url.starts_with(DOWNLOADS);
    fits.then(|| Download {
        kind,
        size: asset.size,
        name: asset.name,
        url: asset.url,
        sha256: sha256.to_ascii_lowercase(),
    })
}

/// Whether it is `owner/name`: it becomes part of an address.
fn is_repo(repo: &str) -> bool {
    let is_name = |name: &str| {
        !matches!(name, "" | "." | "..")
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    };
    repo.split_once('/')
        .is_some_and(|(owner, name)| is_name(owner) && is_name(name))
}

/// The page of a plugin of the list, where its code is.
pub fn page(project_id: &str) -> Result<String, CoreError> {
    let list = catalogue()?;
    let plugin = list.iter().find(|one| one.project_id == project_id);
    plugin
        .map(|one| format!("{DOWNLOADS}{}", one.repo))
        .ok_or_else(gone)
}

fn gone() -> CoreError {
    CoreError::message("That plugin is no longer in the Soulshale list.".to_string())
}

/// The plugins that have something to download, for this PC or another.
fn listed_in(answer: Answer, target: Option<&str>) -> Vec<Listed> {
    answer
        .plugins
        .into_iter()
        .filter_map(|entry| {
            let release = entry.release.filter(|_| is_repo(&entry.repo))?;
            let mut downloads: Vec<Download> = Vec::new();
            for asset in release.assets {
                if let Some(found) = download_of(asset, target) {
                    if downloads.iter().all(|one| one.kind != found.kind) {
                        downloads.push(found);
                    }
                }
            }
            Some(Listed {
                project_id: format!("{PROJECT}{}", entry.repo_id),
                title: entry.title.unwrap_or(entry.name),
                repo: entry.repo,
                description: entry.description,
                category: entry.category,
                icon_url: entry
                    .image
                    .map(|image| image.url)
                    .filter(|url| url.starts_with(IMAGES)),
                stars: entry.stars,
                updated_at: entry.updated_at,
                version: release.version,
                published_at: release.published_at,
                downloads,
                tag: release.tag,
            })
        })
        .collect()
}

/// Everything in the list of soulshale.org, kept for a few minutes.
pub fn catalogue() -> Result<Vec<Listed>, CoreError> {
    static KEPT: Mutex<Option<(Instant, Vec<Listed>)>> = Mutex::new(None);
    if let Ok(kept) = KEPT.lock() {
        if let Some((_, list)) = kept.as_ref().filter(|(when, _)| when.elapsed() < FRESH) {
            return Ok(list.clone());
        }
    }
    let response = http_client_with_timeout(30)?
        .get(CATALOGUE)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(no_answer)?;
    let mut text = Vec::new();
    response
        .take(LARGEST_CATALOGUE)
        .read_to_end(&mut text)
        .map_err(no_answer)?;
    let answer: Answer = serde_json::from_slice(&text).map_err(no_answer)?;
    if answer.version != 1 {
        return Err(CoreError::message(
            "Update Fogat to see the Soulshale plugins.".to_string(),
        ));
    }
    let list = listed_in(answer, target());
    if let Ok(mut kept) = KEPT.lock() {
        *kept = Some((Instant::now(), list.clone()));
    }
    Ok(list)
}

/// Whether a project is from that list and not from Modrinth.
pub fn is_listed(project_id: &str) -> bool {
    project_id.starts_with(PROJECT)
}

/// The type to download: the one asked for, or the one it already has, or the
/// one that cannot harm the PC.
fn choose<'a>(
    plugin: &'a Listed,
    wanted: Option<PluginType>,
    old: &[&InstalledModRecord],
) -> Option<&'a Download> {
    let of = |kind| plugin.downloads.iter().find(move |one| one.kind == kind);
    if let Some(kind) = wanted {
        return of(kind);
    }
    old.iter()
        .filter_map(|row| PluginType::of(&row.file_name))
        .find_map(of)
        .or_else(|| of(PluginType::Wasm))
        .or_else(|| of(PluginType::Native))
}

/// Installs a plugin of the list, or updates it, in place of what `installed`
/// says that the server has of it.
pub fn install(
    server_dir: &Path,
    project_id: &str,
    wanted: Option<PluginType>,
    installed: &[InstalledModRecord],
    progress: ProgressCallback<'_>,
) -> Result<InstallOutcome, CoreError> {
    let plugin = catalogue()?
        .into_iter()
        .find(|one| one.project_id == project_id)
        .ok_or_else(gone)?;
    let old: Vec<&InstalledModRecord> = installed
        .iter()
        .filter(|row| row.project_id.as_deref() == Some(project_id))
        .collect();
    let file = choose(&plugin, wanted, &old).ok_or_else(|| {
        CoreError::message(format!(
            "{} was not made for this type of PC.",
            plugin.title
        ))
    })?;
    let staging = Staging::new(server_dir)?;
    let new = staging.path.join(&file.name);
    progress(format!("Downloading {}…", file.name));
    download_file(
        &file.url,
        &new,
        file.size,
        Some(&file.sha256),
        None,
        None,
        progress,
    )?;
    check(&new, &file.name, target())?;
    turn_on(server_dir)?;
    move_into(&new, &server_dir.join(file.kind.folder()).join(&file.name))?;
    let mut replaced = Vec::new();
    for row in old.iter().filter(|row| row.file_name != file.name) {
        let name = content::plain_name(&row.file_name)?;
        if let Some(kind) = PluginType::of(name) {
            let path = server_dir.join(kind.folder()).join(name);
            if path.is_file() {
                std::fs::remove_file(&path).map_err(|err| {
                    CoreError::message(format!("Could not remove the old version {name}: {err}"))
                })?;
            }
        }
        replaced.push(name.to_string());
    }
    Ok(InstallOutcome {
        files: vec![InstalledModRecord {
            file_name: file.name.clone(),
            project_id: Some(plugin.project_id.clone()),
            version_id: Some(plugin.tag.clone()),
            title: Some(plugin.title.clone()),
        }],
        replaced,
    })
}

/// The version that would replace an installed one, if there is another.
pub fn newer(list: &[Listed], row: &InstalledModRecord) -> Option<String> {
    let plugin = list
        .iter()
        .find(|one| Some(&one.project_id) == row.project_id.as_ref())?;
    let kind = PluginType::of(&row.file_name)?;
    (row.version_id.as_ref() != Some(&plugin.tag)
        && plugin.downloads.iter().any(|one| one.kind == kind))
    .then(|| plugin.version.clone())
}

/// Whether a file of a server is content of it, on or off.
pub fn is_content_of(server_kind: &str, folder: &str, file_name: &str) -> bool {
    if crate::bedrock_plugins::has_plugins(server_kind) {
        return folder == crate::bedrock_plugins::FOLDER
            && crate::bedrock_plugins::is_plugin(server_kind, file_name);
    }
    if server_kind != KIND {
        return content::is_content(file_name) && folder != PluginType::Wasm.folder();
    }
    PluginType::of(file_name).is_some_and(|kind| kind.folder() == folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINUX: &str = "x86_64-unknown-linux-gnu";

    fn zip_with(path: &Path, names: &[&str]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for name in names {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn turning_them_on_keeps_the_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        assert!(are_on(dir).unwrap());
        turn_on(dir).unwrap();
        assert!(!dir.join(SETTINGS).exists());

        let mine = "# mine\nprofile = \"vanilla\"  # exact\n\n[plugins]\nenabled = false # no\nskip-crashed = true\n";
        std::fs::write(dir.join(SETTINGS), mine).unwrap();
        assert!(!are_on(dir).unwrap());
        turn_on(dir).unwrap();
        assert!(are_on(dir).unwrap());
        let now = std::fs::read_to_string(dir.join(SETTINGS)).unwrap();
        assert!(now.starts_with("# mine\nprofile = \"vanilla\"  # exact\n"));
        assert!(now.contains("enabled = true") && now.contains("skip-crashed = true"));

        std::fs::write(dir.join(SETTINGS), "[plugins\n").unwrap();
        assert!(are_on(dir).is_err() && turn_on(dir).is_err());
    }

    #[test]
    fn puts_each_type_in_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (from, server) = (dir.path().join("from"), dir.path().join("server"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&server).unwrap();
        std::fs::write(server.join(SETTINGS), "[plugins]\nenabled = false\n").unwrap();
        zip_with(&from.join("a.jar"), &["plugin.yml"]);
        zip_with(&from.join("b.soul"), &["plugin.toml"]);
        std::fs::write(from.join("c.wasm"), b"\0asm\x01\0\0\0").unwrap();
        std::fs::write(from.join("bad.wasm"), b"hello").unwrap();
        zip_with(&from.join("bad.soul"), &["other.txt"]);
        zip_with(&from.join("off.jar.disabled"), &["plugin.yml"]);

        // One wrong file and nothing is changed.
        for bad in ["bad.wasm", "bad.soul", "off.jar.disabled", "missing.jar"] {
            assert!(add_local(&server, &[from.join("a.jar"), from.join(bad)]).is_err());
        }
        assert!(!server.join("plugins").exists() && !are_on(&server).unwrap());

        let all = ["a.jar", "b.soul", "c.wasm"].map(|name| from.join(name));
        assert_eq!(add_local(&server, &all).unwrap().len(), 3);
        for file in ["plugins/a.jar", "plugins/b.soul", "plugins/wasm/c.wasm"] {
            assert!(server.join(file).is_file(), "{file}");
        }
        assert!(are_on(&server).unwrap());
    }

    #[test]
    fn refuses_a_native_one_of_another_system() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.soul");
        zip_with(
            &path,
            &["plugin.toml", "native/aarch64-apple-darwin/liba.dylib"],
        );
        assert!(check(&path, "a.soul", Some(LINUX)).is_err());
        let kind = check(&path, "a.soul", Some("aarch64-apple-darwin")).unwrap();
        assert_eq!(kind, PluginType::Native);
    }

    #[test]
    fn knows_what_is_content() {
        let is = |kind, folder, name| is_content_of(kind, folder, name);
        assert!(is(KIND, "plugins", "a.soul.disabled") && is(KIND, "plugins", "a.jar"));
        assert!(is(KIND, "plugins/wasm", "a.wasm"));
        assert!(!is(KIND, "plugins", "a.wasm") && !is(KIND, "plugins/wasm", "plugin.toml"));
        assert!(!is(KIND, "plugins", ".hidden.soul") && !is(KIND, "mods", "a.jar"));
        assert!(is("Paper", "plugins", "a.jar") && !is("Paper", "plugins", "a.soul"));
        assert!(!is("Paper", "plugins/wasm", "a.jar"));
    }

    fn answer() -> Answer {
        let hash = "a".repeat(64);
        serde_json::from_value(serde_json::json!({ "version": 1, "plugins": [
            { "repo_id": 7, "name": "guard", "repo": "Me/guard",
              "image": { "url": "https://example.com/x.webp" },
              "release": { "tag": "v2", "version": "2", "assets": [
                { "name": "guard.soul", "url": "https://github.com/Me/guard/a", "size": 1, "kind": "native",
                  "targets": [LINUX], "sha256": hash },
                { "name": "guard.wasm", "url": "https://github.com/Me/guard/b", "size": 1, "kind": "wasm",
                  "sha256": hash } ] } },
            { "repo_id": 8, "name": "bad", "repo": "Me/bad",
              "release": { "tag": "v1", "version": "1", "assets": [
                { "name": "../bad.soul", "url": "https://github.com/a", "size": 1, "kind": "native",
                  "targets": [LINUX], "sha256": hash },
                { "name": "bad.jar", "url": "https://github.com/a", "size": 1, "kind": "wasm", "sha256": hash },
                { "name": "a.wasm", "url": "https://example.com/a", "size": 1, "kind": "wasm", "sha256": hash },
                { "name": "b.wasm", "url": "https://github.com/a", "size": 1, "kind": "wasm" } ] } },
            { "repo_id": 9, "name": "none", "repo": "Me/none" }
        ] }))
        .unwrap()
    }

    #[test]
    fn offers_only_what_can_be_checked() {
        let list = listed_in(answer(), Some(LINUX));
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].project_id, "soulshale:7");
        assert_eq!(list[0].downloads.len(), 2);
        assert_eq!(list[0].icon_url, None);
        assert!(list[1].downloads.is_empty());
        assert!(is_repo("Me/a.b-c_1"));
        for bad in ["a", "a/b/c", "../b", "a/..", "a/b?c", "a/b c", "/b"] {
            assert!(!is_repo(bad), "{bad}");
        }
        // Elsewhere only the one for every system is left.
        let list = listed_in(answer(), Some("x86_64-apple-darwin"));
        assert_eq!(list[0].downloads.len(), 1);
        assert_eq!(list[0].downloads[0].kind, PluginType::Wasm);
    }

    #[test]
    fn an_update_keeps_the_type() {
        let list = listed_in(answer(), Some(LINUX));
        let mut row = InstalledModRecord {
            file_name: "guard-1.soul".into(),
            project_id: Some("soulshale:7".into()),
            version_id: Some("v1".into()),
            title: None,
        };
        let kind =
            |wanted, old: &[&InstalledModRecord]| choose(&list[0], wanted, old).unwrap().kind;
        assert_eq!(kind(None, &[&row]), PluginType::Native);
        assert_eq!(kind(None, &[]), PluginType::Wasm);
        assert_eq!(kind(Some(PluginType::Native), &[]), PluginType::Native);
        assert_eq!(newer(&list, &row).as_deref(), Some("2"));
        row.version_id = Some("v2".into());
        assert_eq!(newer(&list, &row), None);
    }

    /// Downloads real ones: `cargo test -- --ignored installs_real_plugins`.
    #[test]
    #[ignore = "uses the network"]
    fn installs_real_plugins() {
        let dir = tempfile::tempdir().unwrap();
        let list = catalogue().unwrap();
        let both = list.iter().find(|one| one.downloads.len() == 2).unwrap();
        let get = |wanted, installed: &[InstalledModRecord]| {
            install(dir.path(), &both.project_id, wanted, installed, &mut |_| {}).unwrap()
        };
        let native = get(Some(PluginType::Native), &[]);
        let old = dir.path().join("plugins").join(&native.files[0].file_name);
        assert!(old.is_file());
        let wasm = get(Some(PluginType::Wasm), &native.files);
        assert!(!old.exists() && wasm.replaced == [native.files[0].file_name.clone()]);
        let new = dir.path().join("plugins/wasm");
        assert!(new.join(&wasm.files[0].file_name).is_file());
    }
}
