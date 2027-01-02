//! Installing server content: Modrinth mods/plugins (with required
//! dependencies) and `.mrpack` modpack imports. Everything is downloaded and
//! verified in a staging folder first and only moved into the server when
//! nothing failed, so a broken download never leaves a half-made change.

use crate::curseforge::Catalog;
use crate::downloads::{download_file, safe_path, unzip_to};
use crate::mcjars::ProgressCallback;
use crate::modrinth::{self, VersionInfo};
use crate::{CoreError, InstalledModRecord};
use serde_json::Value;
use std::collections::{HashSet, VecDeque};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

pub const STAGING_DIR: &str = crate::own::STAGING;

/// Result of an installation: new files and old ones they replaced.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstallOutcome {
    pub files: Vec<InstalledModRecord>,
    pub replaced: Vec<String>,
}

/// Staging folder that cleans up after itself, also on errors.
pub(crate) struct Staging {
    pub(crate) path: PathBuf,
}

impl Staging {
    pub(crate) fn new(server_dir: &Path) -> Result<Self, CoreError> {
        let path = server_dir.join(STAGING_DIR);
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).map_err(|err| {
            CoreError::message(format!("Could not create the content folder: {err}"))
        })?;
        Ok(Self { path })
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
        // Only if there is nothing else of Fogat's in it.
        if let Some(own) = self.path.parent() {
            let _ = std::fs::remove_dir(own);
        }
    }
}

/// File name safe to use inside the mods/plugins folder.
pub(crate) fn plain_name(name: &str) -> Result<&str, CoreError> {
    if name.is_empty() || name.contains(['/', '\\']) || name == "." || name == ".." {
        return Err(CoreError::message(format!("Invalid file name: {name}")));
    }
    Ok(name)
}

/// Files of the same projects that the new ones make obsolete. A file that
/// keeps its name is not listed: the new one already took its place.
fn obsolete_files(new: &[InstalledModRecord], installed: &[InstalledModRecord]) -> Vec<String> {
    installed
        .iter()
        .filter(|old| {
            old.project_id.is_some()
                && new.iter().any(|n| n.project_id == old.project_id)
                && !new.iter().any(|n| n.file_name == old.file_name)
        })
        .map(|old| old.file_name.clone())
        .collect()
}

pub(crate) fn move_into(source: &Path, dest: &Path) -> Result<(), CoreError> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|err| {
            CoreError::message(format!("Could not create the content folder: {err}"))
        })?;
    }
    std::fs::rename(source, dest).map_err(|err| {
        CoreError::message(format!(
            "Could not save {}: {err}",
            dest.file_name().unwrap_or_default().to_string_lossy()
        ))
    })
}

/// Moves the verified files into `dest_dir` and removes the ones they replace.
fn commit(
    staging: &Path,
    dest_dir: &Path,
    files: Vec<InstalledModRecord>,
    installed: &[InstalledModRecord],
) -> Result<InstallOutcome, CoreError> {
    let replaced = obsolete_files(&files, installed);
    for file in &files {
        move_into(
            &staging.join(&file.file_name),
            &dest_dir.join(&file.file_name),
        )?;
    }
    for name in &replaced {
        let old = dest_dir.join(plain_name(name)?);
        if old.is_file() {
            std::fs::remove_file(&old).map_err(|err| {
                CoreError::message(format!("Could not remove the old version {name}: {err}"))
            })?;
        }
    }
    Ok(InstallOutcome { files, replaced })
}

/// Whether the dependency `wanted` (a pinned version, if any) is already
/// covered by what is installed. A pinned version only replaces an older one.
fn dependency_is_covered(
    project_id: &str,
    wanted: Option<&VersionInfo>,
    dest_dir: &Path,
    installed: &[InstalledModRecord],
) -> bool {
    let Some(current) = installed.iter().find(|m| {
        m.project_id.as_deref() == Some(project_id)
            && is_enabled(&m.file_name)
            && dest_dir.join(&m.file_name).is_file()
    }) else {
        return false;
    };
    let (Some(wanted), Some(current_id)) = (wanted, current.version_id.as_deref()) else {
        return true;
    };
    if wanted.id == current_id {
        return true;
    }
    match modrinth::version_by_id(current_id) {
        // ISO-8601 dates in UTC compare correctly as text.
        Ok(current) => current.date_published >= wanted.date_published,
        Err(_) => true,
    }
}

/// Installs one Modrinth version plus its required dependencies (and theirs)
/// into the server's mods/plugins folder, replacing older files of the same
/// projects.
#[allow(clippy::too_many_arguments)]
pub fn install_version(
    server_dir: &Path,
    kind: &str,
    version: &VersionInfo,
    game_version: &str,
    title: Option<String>,
    installed: &[InstalledModRecord],
    progress: ProgressCallback<'_>,
) -> Result<InstallOutcome, CoreError> {
    let (folder, loaders) = modrinth::loaders_for_kind(kind)?;
    let soulshale = kind == crate::soulshale::KIND;
    if soulshale {
        // Before downloading anything, that its settings can be changed.
        crate::soulshale_plugins::are_on(server_dir)?;
    }
    let target = Target {
        server_dir,
        dest_dir: server_dir.join(folder),
        loaders: &loaders,
        extension: ".jar",
    };
    let outcome =
        install_with_dependencies(&target, version, game_version, title, installed, progress)?;
    if soulshale {
        crate::soulshale_plugins::turn_on(server_dir)?;
    }
    Ok(outcome)
}

fn cf_fits(version: &VersionInfo, game_version: &str, loaders: &[&str]) -> bool {
    let mc = version.game_versions.is_empty()
        || version.game_versions.iter().any(|one| one == game_version);
    let loader = version.loaders.is_empty()
        || version.loaders.iter().any(|one| {
            loaders
                .iter()
                .any(|wanted| wanted.eq_ignore_ascii_case(one))
        });
    mc && loader
}

/// Installs a CurseForge mod or plugin plus its required dependencies, all
/// downloaded through Fogat's catalog.
#[allow(clippy::too_many_arguments)]
pub fn install_curseforge(
    catalog: &Catalog,
    server_dir: &Path,
    kind: &str,
    version: &VersionInfo,
    game_version: &str,
    title: Option<String>,
    installed: &[InstalledModRecord],
    progress: ProgressCallback<'_>,
) -> Result<InstallOutcome, CoreError> {
    let (folder, loaders) = modrinth::loaders_for_kind(kind)?;
    let soulshale = kind == crate::soulshale::KIND;
    if soulshale {
        crate::soulshale_plugins::are_on(server_dir)?;
    }
    let target = Target {
        server_dir,
        dest_dir: server_dir.join(folder),
        loaders: &loaders,
        extension: ".jar",
    };
    let outcome = install_from_catalog(
        catalog,
        &target,
        version,
        game_version,
        title,
        installed,
        progress,
    )?;
    if soulshale {
        crate::soulshale_plugins::turn_on(server_dir)?;
    }
    Ok(outcome)
}

fn install_from_catalog(
    catalog: &Catalog,
    target: &Target<'_>,
    version: &VersionInfo,
    game_version: &str,
    title: Option<String>,
    installed: &[InstalledModRecord],
    progress: ProgressCallback<'_>,
) -> Result<InstallOutcome, CoreError> {
    let dest_dir = &target.dest_dir;
    let staging = Staging::new(target.server_dir)?;
    let mut files: Vec<InstalledModRecord> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<(VersionInfo, Option<String>)> = VecDeque::new();
    seen.insert(version.project_id.clone());
    queue.push_back((version.clone(), title));
    while let Some((current, title)) = queue.pop_front() {
        let file = current.file_ending_in(target.extension)?;
        let name = plain_name(&file.filename)?;
        progress(format!("Downloading {name}…"));
        catalog.download(
            &file.url,
            &staging.path.join(name),
            file.size,
            file.hashes.sha1.as_deref(),
            &mut *progress,
        )?;
        files.push(InstalledModRecord {
            file_name: name.to_string(),
            project_id: Some(current.project_id.clone()),
            version_id: Some(current.id.clone()),
            title: title.or_else(|| catalog.project_title(&current.project_id)),
        });
        for dep in &current.dependencies {
            if dep.dependency_type != "required" {
                continue;
            }
            let Some(project_id) = dep.project_id.clone() else {
                continue;
            };
            if !seen.insert(project_id.clone())
                || dependency_is_covered(&project_id, None, dest_dir, installed)
            {
                continue;
            }
            let list = catalog.versions(&project_id, Some(game_version), target.loaders, None)?;
            let fits = |one: &VersionInfo| {
                one.file_ending_in(target.extension).is_ok()
                    && cf_fits(one, game_version, target.loaders)
            };
            let chosen = list
                .iter()
                .position(|one| fits(one) && one.version_type == "release")
                .or_else(|| list.iter().position(fits))
                .and_then(|index| list.into_iter().nth(index))
                .ok_or_else(|| {
                    CoreError::message(format!(
                        "A required dependency ({project_id}) has no version for Minecraft {game_version}."
                    ))
                })?;
            queue.push_back((chosen, None));
        }
    }
    commit(&staging.path, dest_dir, files, installed)
}

/// Same for a datapack, into the `datapacks` folder of a world. `installed`
/// are the ones already in that folder. With a catalog, it is one of CurseForge.
pub fn install_datapack(
    catalog: Option<&Catalog>,
    server_dir: &Path,
    dest_dir: PathBuf,
    version: &VersionInfo,
    game_version: &str,
    installed: &[InstalledModRecord],
    progress: ProgressCallback<'_>,
) -> Result<InstallOutcome, CoreError> {
    let target = Target {
        server_dir,
        dest_dir,
        loaders: &["datapack"],
        extension: ".zip",
    };
    match catalog {
        Some(catalog) => install_from_catalog(
            catalog,
            &target,
            version,
            game_version,
            None,
            installed,
            progress,
        ),
        None => {
            install_with_dependencies(&target, version, game_version, None, installed, progress)
        }
    }
}

struct Target<'a> {
    server_dir: &'a Path,
    dest_dir: PathBuf,
    loaders: &'a [&'a str],
    extension: &'a str,
}

fn install_with_dependencies(
    target: &Target<'_>,
    version: &VersionInfo,
    game_version: &str,
    title: Option<String>,
    installed: &[InstalledModRecord],
    progress: ProgressCallback<'_>,
) -> Result<InstallOutcome, CoreError> {
    let dest_dir = &target.dest_dir;
    let staging = Staging::new(target.server_dir)?;
    let mut files: Vec<InstalledModRecord> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<(VersionInfo, Option<String>)> = VecDeque::new();
    seen.insert(version.project_id.clone());
    queue.push_back((version.clone(), title));

    while let Some((current, title)) = queue.pop_front() {
        let file = current.file_ending_in(target.extension)?;
        let name = plain_name(&file.filename)?;
        progress(format!("Downloading {name}…"));
        download_file(
            &file.url,
            &staging.path.join(name),
            file.size,
            file.hashes.sha256.as_deref(),
            file.hashes.sha1.as_deref(),
            file.hashes.sha512.as_deref(),
            &mut *progress,
        )?;
        files.push(InstalledModRecord {
            file_name: name.to_string(),
            project_id: Some(current.project_id.clone()),
            version_id: Some(current.id.clone()),
            title: title.or_else(|| modrinth::project_title(&current.project_id)),
        });

        for dep in &current.dependencies {
            if dep.dependency_type != "required" {
                continue;
            }
            let pinned = match &dep.version_id {
                Some(id) => Some(modrinth::version_by_id(id)?),
                None => None,
            };
            let Some(project_id) = pinned
                .as_ref()
                .map(|v| v.project_id.clone())
                .or_else(|| dep.project_id.clone())
            else {
                continue;
            };
            if !seen.insert(project_id.clone())
                || dependency_is_covered(&project_id, pinned.as_ref(), dest_dir, installed)
            {
                continue;
            }
            let dep_version = match pinned {
                Some(version) => version,
                None => modrinth::project_versions(&project_id, game_version, target.loaders)?
                    .into_iter()
                    .next()
                    .ok_or_else(|| {
                        CoreError::message(format!(
                            "A required dependency ({project_id}) has no version for Minecraft {game_version}."
                        ))
                    })?,
            };
            queue.push_back((dep_version, None));
        }
    }
    commit(&staging.path, dest_dir, files, installed)
}

/// Loaders skip files that do not end in `.jar`: this is how one is turned
/// off without losing it.
pub(crate) const DISABLED: &str = ".disabled";

pub fn is_enabled(file_name: &str) -> bool {
    !file_name.to_ascii_lowercase().ends_with(DISABLED)
}

/// Whether a file in the mods or plugins folder is content, on or off.
pub fn is_content(file_name: &str) -> bool {
    let name = file_name.to_ascii_lowercase();
    name.strip_suffix(DISABLED)
        .unwrap_or(&name)
        .ends_with(".jar")
}

/// Turns a mod or plugin on or off. Returns its new file name.
pub fn set_enabled(path: &Path, enabled: bool) -> Result<String, CoreError> {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    if is_enabled(&name) == enabled {
        return Ok(name);
    }
    let new_name = if enabled {
        name[..name.len() - DISABLED.len()].to_string()
    } else {
        format!("{name}{DISABLED}")
    };
    let dest = path.with_file_name(&new_name);
    if dest.exists() {
        return Err(CoreError::message(format!(
            "There is already something called {new_name} here."
        )));
    }
    std::fs::rename(path, &dest)
        .map_err(|err| CoreError::message(format!("Could not save {new_name}: {err}")))?;
    Ok(new_name)
}

/// Adds `.jar` files from the PC. All are checked and copied before any is
/// put in place; one with the same name is replaced.
pub fn add_local(
    server_dir: &Path,
    kind: &str,
    sources: &[PathBuf],
) -> Result<Vec<InstalledModRecord>, CoreError> {
    if kind == crate::soulshale::KIND {
        return crate::soulshale_plugins::add_local(server_dir, sources);
    }
    if crate::bedrock_plugins::has_plugins(kind) {
        return crate::bedrock_plugins::add_local(server_dir, kind, sources);
    }
    let (folder, _) = modrinth::loaders_for_kind(kind)?;
    let staging = Staging::new(server_dir)?;
    let mut files = Vec::new();
    for source in sources {
        let name = source
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let is_jar = name.to_ascii_lowercase().ends_with(".jar")
            && std::fs::File::open(source).is_ok_and(|file| zip::ZipArchive::new(file).is_ok());
        if !is_jar {
            return Err(CoreError::message(format!(
                "{name} is not a mod or plugin."
            )));
        }
        std::fs::copy(source, staging.path.join(&name))
            .map_err(|err| CoreError::message(format!("Could not save {name}: {err}")))?;
        files.push(InstalledModRecord {
            file_name: name,
            project_id: None,
            version_id: None,
            title: None,
        });
    }
    Ok(commit(&staging.path, &server_dir.join(folder), files, &[])?.files)
}

/// Whether a jar is a mod and not a plugin, by the description inside.
pub fn is_mod(path: &Path) -> bool {
    let Some(zip) = std::fs::File::open(path)
        .ok()
        .and_then(|file| zip::ZipArchive::new(file).ok())
    else {
        return false;
    };
    let has = |names: &[&str]| names.iter().any(|name| zip.index_for_name(name).is_some());
    !has(&["plugin.yml", "paper-plugin.yml"])
        && has(&[
            "fabric.mod.json",
            "META-INF/mods.toml",
            "META-INF/neoforge.mods.toml",
        ])
}

pub fn sha1_of(path: &Path) -> Result<String, CoreError> {
    use sha1::Digest;
    let mut file = std::fs::File::open(path)
        .map_err(|err| CoreError::message(format!("Could not read a server file: {err}")))?;
    let mut hasher = sha1::Sha1::new();
    std::io::copy(&mut file, &mut hasher)
        .map_err(|err| CoreError::message(format!("Could not read a server file: {err}")))?;
    Ok(format!("{:x}", hasher.finalize()))
}

/// What a modpack needs, to create a server for it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackInfo {
    pub name: String,
    pub kind: String,
    pub version: String,
}

pub fn inspect_mrpack(path: &Path) -> Result<PackInfo, CoreError> {
    let unreadable = |err: String| {
        CoreError::message(format!(
            "This .mrpack has no readable modrinth.index.json: {err}"
        ))
    };
    let file = std::fs::File::open(path)
        .map_err(|err| CoreError::message(format!("Could not read the modpack: {err}")))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|err| unreadable(err.to_string()))?;
    let entry = zip
        .by_name("modrinth.index.json")
        .map_err(|err| unreadable(err.to_string()))?;
    let index: Value = serde_json::from_reader(std::io::Read::take(entry, 32 * 1024 * 1024))
        .map_err(|err| CoreError::message(format!("The modpack index is not valid: {err}")))?;
    let needs = |key: &str| index.get("dependencies").and_then(|d| d.get(key));
    let version = needs("minecraft").and_then(|v| v.as_str()).ok_or_else(|| {
        CoreError::message("This modpack does not say which Minecraft version it needs.".into())
    })?;
    let kind = [
        ("neoforge", "NeoForge"),
        ("forge", "Forge"),
        ("quilt-loader", "Quilt"),
        ("fabric-loader", "Fabric"),
    ]
    .into_iter()
    .find(|(key, _)| needs(key).is_some())
    .map_or("Vanilla", |(_, kind)| kind);
    Ok(PackInfo {
        name: index
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .trim()
            .chars()
            .take(60)
            .collect(),
        kind: kind.to_string(),
        version: version.to_string(),
    })
}

#[derive(Debug)]
pub struct MrpackOutcome {
    pub downloaded: usize,
    /// Client-only files, which a server does not need.
    pub skipped: usize,
    pub files: Vec<InstalledModRecord>,
}

fn walk_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), CoreError> {
    let entries = std::fs::read_dir(dir)
        .map_err(|err| CoreError::message(format!("Could not read the modpack: {err}")))?;
    for entry in entries {
        let path = entry
            .map_err(|err| CoreError::message(format!("Could not read the modpack: {err}")))?
            .path();
        if path.is_dir() {
            walk_files(&path, out)?;
        } else if path.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

/// Checks that the modpack is for this server's Minecraft version and loader.
fn check_compatible(index: &Value, kind: &str, game_version: &str) -> Result<(), CoreError> {
    let Some(needs) = index.get("dependencies").and_then(|v| v.as_object()) else {
        return Err(CoreError::message(
            "This modpack does not say which Minecraft version it needs.".to_string(),
        ));
    };
    if let Some(wanted) = needs.get("minecraft").and_then(|v| v.as_str()) {
        if wanted != game_version {
            return Err(CoreError::message(format!(
                "This modpack needs Minecraft {wanted}, but the server uses {game_version}."
            )));
        }
    }
    for (key, loader, accepted) in [
        ("fabric-loader", "Fabric", &["Fabric", "Quilt"][..]),
        ("quilt-loader", "Quilt", &["Quilt"][..]),
        ("forge", "Forge", &["Forge"][..]),
        ("neoforge", "NeoForge", &["NeoForge"][..]),
    ] {
        if needs.contains_key(key) && !accepted.contains(&kind) {
            return Err(CoreError::message(format!(
                "This modpack needs {loader}, but the server uses {kind}."
            )));
        }
    }
    Ok(())
}

/// Project and version from an official Modrinth download link
/// (`…/data/<project>/versions/<version>/<file>`).
fn modrinth_ids(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("https://cdn.modrinth.com/data/")?;
    let mut parts = rest.split('/');
    let project = parts.next()?;
    if parts.next()? != "versions" {
        return None;
    }
    Some((project.to_string(), parts.next()?.to_string()))
}

/// A file in the index of a modpack.
struct PackFile<'a> {
    entry: &'a Value,
    rel_path: &'a str,
    dest: PathBuf,
}

impl PackFile<'_> {
    fn urls(&self) -> Vec<&str> {
        self.entry
            .get("downloads")
            .and_then(|v| v.as_array())
            .map(|list| list.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default()
    }

    /// Tries its links in order.
    fn download(&self) -> Result<(), CoreError> {
        let hash = |name: &str| {
            self.entry
                .get("hashes")
                .and_then(|h| h.get(name))
                .and_then(|v| v.as_str())
        };
        let size = self
            .entry
            .get("fileSize")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let mut result = Err(CoreError::message("it has no download link".to_string()));
        for url in self.urls() {
            result = download_file(
                url,
                &self.dest,
                size,
                hash("sha256"),
                hash("sha1"),
                hash("sha512"),
                &mut |_| {},
            );
            if result.is_ok() {
                break;
            }
        }
        result.map_err(|err| {
            CoreError::message(format!(
                "The modpack was not installed because {} could not be downloaded: {err}",
                self.rel_path
            ))
        })
    }
}

/// How many files of a modpack are downloaded at once.
const PARALLEL: usize = 6;

/// Downloads several files at a time. The first failure stops the rest.
fn download_all(files: &[PackFile<'_>], progress: ProgressCallback<'_>) -> Result<(), CoreError> {
    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let total = files.len();
    // How many are done and how to say it, together so that it never goes back.
    let report = Mutex::new((0usize, progress));
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..PARALLEL.min(total))
            .map(|_| {
                scope.spawn(|| -> Result<(), CoreError> {
                    while !failed.load(Ordering::SeqCst) {
                        let Some(file) = files.get(next.fetch_add(1, Ordering::SeqCst)) else {
                            break;
                        };
                        if let Err(err) = file.download() {
                            failed.store(true, Ordering::SeqCst);
                            return Err(err);
                        }
                        if let Ok(mut report) = report.lock() {
                            report.0 += 1;
                            let done = report.0;
                            let percentage = done * 100 / total;
                            (report.1)(format!(
                                "Downloading {done} of {total} files… {percentage}%"
                            ));
                        }
                    }
                    Ok(())
                })
            })
            .collect();
        workers.into_iter().try_for_each(|worker| {
            worker.join().unwrap_or_else(|_| {
                Err(CoreError::message(
                    "A download stopped unexpectedly.".to_string(),
                ))
            })
        })
    })
}

fn limited_text(path: &Path, cap: u64) -> Result<String, CoreError> {
    std::fs::read_to_string(path)
        .map_err(|err| CoreError::message(format!("Could not read {}: {err}", path.display())))
        .and_then(|text| {
            if text.len() as u64 > cap {
                Err(CoreError::message(
                    "The modpack file is too large.".to_string(),
                ))
            } else {
                Ok(text)
            }
        })
}

fn zip_entry_text(path: &Path, wanted: &str, cap: u64) -> Result<Option<String>, CoreError> {
    let file = std::fs::File::open(path)
        .map_err(|err| CoreError::message(format!("Could not read the modpack: {err}")))?;
    let mut zip = zip::ZipArchive::new(file)
        .map_err(|err| CoreError::message(format!("The modpack is not a valid archive: {err}")))?;
    let Ok(entry) = zip.by_name(wanted) else {
        return Ok(None);
    };
    let mut text = String::new();
    std::io::Read::take(entry, cap)
        .read_to_string(&mut text)
        .map_err(|err| CoreError::message(format!("Could not read {wanted}: {err}")))?;
    Ok(Some(text))
}

fn cf_loader_kind(manifest: &Value) -> Option<&'static str> {
    let loaders = manifest
        .get("minecraft")
        .and_then(|mc| mc.get("modLoaders"))
        .and_then(|v| v.as_array())?;
    let chosen = loaders
        .iter()
        .find(|one| one.get("primary").and_then(|v| v.as_bool()) == Some(true))
        .or_else(|| loaders.first())?;
    let id = chosen.get("id")?.as_str()?.to_ascii_lowercase();
    let prefix = id.split(['-', '_']).next().unwrap_or_default();
    match prefix {
        "forge" => Some("Forge"),
        "fabric" | "fabricloader" => Some("Fabric"),
        "quilt" => Some("Quilt"),
        "neoforge" => Some("NeoForge"),
        _ => None,
    }
}

fn cf_loader_id(manifest: &Value) -> Option<String> {
    let loaders = manifest
        .get("minecraft")
        .and_then(|mc| mc.get("modLoaders"))
        .and_then(|v| v.as_array())?;
    let chosen = loaders
        .iter()
        .find(|one| one.get("primary").and_then(|v| v.as_bool()) == Some(true))
        .or_else(|| loaders.first())?;
    chosen.get("id").and_then(|v| v.as_str()).map(String::from)
}

/// Reads a CurseForge modpack's `manifest.json`.
fn inspect_cfpack(path: &Path) -> Result<PackInfo, CoreError> {
    let text = zip_entry_text(path, "manifest.json", 32 * 1024 * 1024)?.ok_or_else(|| {
        CoreError::message("This modpack has no readable manifest.json.".to_string())
    })?;
    let manifest: Value = serde_json::from_str(&text)
        .map_err(|err| CoreError::message(format!("The modpack manifest is not valid: {err}")))?;
    if manifest.get("manifestType").and_then(|v| v.as_str()) != Some("minecraftModpack") {
        return Err(CoreError::message(
            "This file is not a CurseForge modpack.".to_string(),
        ));
    }
    let version = manifest
        .get("minecraft")
        .and_then(|mc| mc.get("version"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            CoreError::message("This modpack does not say which Minecraft version it needs.".into())
        })?;
    let kind = cf_loader_kind(&manifest).unwrap_or("Vanilla");
    Ok(PackInfo {
        name: manifest
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .trim()
            .chars()
            .take(60)
            .collect(),
        kind: kind.to_string(),
        version: version.to_string(),
    })
}

/// What a downloaded modpack is, by what it has inside.
enum PackFormat {
    Modrinth,
    /// `manifest.json` with the list of mods, as CurseForge's own app uses it.
    CurseForge,
    /// A server folder with its mods, maybe inside another one.
    Server(String),
}

fn pack_format(path: &Path) -> Result<Option<PackFormat>, CoreError> {
    if zip_entry_text(path, "modrinth.index.json", 32 * 1024 * 1024)?.is_some() {
        return Ok(Some(PackFormat::Modrinth));
    }
    let names = zip_names(path)?;
    if let Some(root) = server_pack_root(&names) {
        return Ok(Some(PackFormat::Server(root)));
    }
    let manifest = zip_entry_text(path, "manifest.json", 32 * 1024 * 1024)?;
    Ok(manifest.map(|_| PackFormat::CurseForge))
}

fn zip_names(path: &Path) -> Result<Vec<String>, CoreError> {
    let invalid =
        |err: String| CoreError::message(format!("The modpack is not a valid archive: {err}"));
    let file = std::fs::File::open(path)
        .map_err(|err| CoreError::message(format!("Could not read the modpack: {err}")))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|err| invalid(err.to_string()))?;
    let mut names = Vec::with_capacity(zip.len());
    for index in 0..zip.len() {
        let entry = zip
            .by_index_raw(index)
            .map_err(|err| invalid(err.to_string()))?;
        if let (false, Some(name)) = (entry.is_dir(), entry.enclosed_name()) {
            names.push(name.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(names)
}

/// Name of a mod that is directly in `<root>mods/`.
fn mod_in<'a>(name: &'a str, root: &str) -> Option<&'a str> {
    let file = name.strip_prefix(root)?.strip_prefix("mods/")?;
    let is_mod = !file.contains('/') && !file.starts_with("._") && file.ends_with(".jar");
    is_mod.then_some(file)
}

/// Folder of the zip where the server is: "" or "name/". `None` if it does
/// not bring its mods: some only have a script that would download them.
fn server_pack_root(names: &[String]) -> Option<String> {
    const FEWEST: usize = 3;
    let mut roots = vec![String::new()];
    for name in names {
        let Some((folder, rest)) = name.split_once('/') else {
            continue;
        };
        if rest.starts_with("mods/") && !["overrides", "__MACOSX"].contains(&folder) {
            let root = format!("{folder}/");
            if !roots.contains(&root) {
                roots.push(root);
            }
        }
    }
    roots
        .into_iter()
        .find(|root| names.iter().filter(|n| mod_in(n, root).is_some()).count() >= FEWEST)
}

/// The loader most mods of a server pack are made for.
fn loader_of_mods(path: &Path, root: &str) -> Result<Option<&'static str>, CoreError> {
    const ENOUGH: usize = 40;
    let unreadable = |err: String| CoreError::message(format!("Could not read the modpack: {err}"));
    let file = std::fs::File::open(path).map_err(|err| unreadable(err.to_string()))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|err| unreadable(err.to_string()))?;
    let mut votes = [("NeoForge", 0), ("Forge", 0), ("Fabric", 0), ("Quilt", 0)];
    let mut read = 0;
    for index in 0..zip.len() {
        let entry = zip
            .by_index(index)
            .map_err(|err| unreadable(err.to_string()))?;
        let name = entry
            .enclosed_name()
            .map(|n| n.to_string_lossy().replace('\\', "/"));
        if name
            .as_deref()
            .and_then(|name| mod_in(name, root))
            .is_none()
        {
            continue;
        }
        let mut bytes = Vec::new();
        std::io::Read::take(entry, 64 * 1024 * 1024)
            .read_to_end(&mut bytes)
            .map_err(|err| unreadable(err.to_string()))?;
        let Ok(jar) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else {
            continue;
        };
        let has = |name: &str| jar.index_for_name(name).is_some();
        let fits = [
            has("META-INF/neoforge.mods.toml"),
            has("META-INF/mods.toml") || has("mcmod.info"),
            has("fabric.mod.json"),
            has("quilt.mod.json"),
        ];
        // One made for several says nothing.
        if fits.iter().filter(|fits| **fits).count() == 1 {
            for (vote, fits) in votes.iter_mut().zip(fits) {
                vote.1 += usize::from(fits);
            }
        }
        read += 1;
        if read == ENOUGH {
            break;
        }
    }
    let best = votes.into_iter().max_by_key(|(_, count)| *count);
    Ok(best.filter(|(_, count)| *count > 0).map(|(kind, _)| kind))
}

/// The newest finished version of Minecraft of a list such as "1.20, 1.20.1".
fn newest_game(versions: &[String]) -> Option<&str> {
    let numbers = |text: &str| -> Option<Vec<u32>> {
        text.split('.').map(|part| part.parse().ok()).collect()
    };
    versions
        .iter()
        .filter_map(|version| Some((numbers(version)?, version.as_str())))
        .max()
        .map(|(_, version)| version)
}

/// What the file of `version`, already downloaded from CurseForge, needs. A
/// server pack does not say it: it comes from its page and its mods.
pub fn inspect_downloaded(path: &Path, version: &VersionInfo) -> Result<PackInfo, CoreError> {
    let root = match pack_format(path)? {
        Some(PackFormat::Server(root)) => root,
        Some(_) => return inspect_pack(path),
        None => {
            return Err(CoreError::message(
                "This server pack does not include its mods, so Fogat cannot install it."
                    .to_string(),
            ))
        }
    };
    let declared = version.loaders.iter().find_map(|name| match name.as_str() {
        "neoforge" => Some("NeoForge"),
        "forge" => Some("Forge"),
        "fabric" => Some("Fabric"),
        "quilt" => Some("Quilt"),
        _ => None,
    });
    let kind = match declared {
        Some(kind) => kind,
        None => loader_of_mods(path, &root)?.ok_or_else(|| {
            CoreError::message("This modpack needs a loader that Fogat does not know.".to_string())
        })?,
    };
    let game = newest_game(&version.game_versions).ok_or_else(|| {
        CoreError::message("This modpack does not say which Minecraft version it needs.".into())
    })?;
    Ok(PackInfo {
        name: String::new(),
        kind: kind.to_string(),
        version: game.to_string(),
    })
}

/// Whether something of a server pack belongs in the server. Fogat already
/// puts the software and how it starts, and who has power is the person's
/// decision: a pack never brings its own operators nor accepts the EULA.
fn wanted_from_server_pack(rel: &Path, has_world: bool) -> bool {
    let mut parts = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase());
    let Some(first) = parts.next() else {
        return false;
    };
    if parts.next().is_some() {
        const FOLDERS: &[&str] = &[
            "libraries",
            "versions",
            "logs",
            "crash-reports",
            "java",
            "jre",
            ".curseclient",
            ".git",
            "__macosx",
        ];
        return !FOLDERS.contains(&first.as_str()) && !(has_world && first.starts_with("world"));
    }
    const FILES: &[&str] = &[
        "eula.txt",
        "server.properties",
        "user_jvm_args.txt",
        "variables.txt",
        "manifest.json",
        "modlist.html",
        "ops.json",
        "whitelist.json",
        "banned-players.json",
        "banned-ips.json",
        "usercache.json",
    ];
    const ENDINGS: &[&str] = &[
        "bat", "cmd", "sh", "ps1", "fish", "command", "exe", "jar", "log", "bak",
    ];
    let ending = first.rsplit_once('.').map_or("", |(_, ending)| ending);
    !FILES.contains(&first.as_str())
        && !ENDINGS.contains(&ending)
        && !first.starts_with("minecraftinstance.json")
}

/// How the world of a pack is meant to be. The rest of `server.properties`
/// (ports, who may join, remote control) stays as the person has it.
const PACK_PROPERTIES: &[&str] = &[
    "allow-flight",
    "allow-nether",
    "difficulty",
    "enable-command-block",
    "force-gamemode",
    "gamemode",
    "generate-structures",
    "generator-settings",
    "hardcore",
    "level-seed",
    "level-type",
    "max-tick-time",
    "max-world-size",
    "motd",
    "pvp",
    "simulation-distance",
    "spawn-animals",
    "spawn-monsters",
    "spawn-npcs",
    "spawn-protection",
    "view-distance",
];

/// Imports a server pack: its mods and settings, over a server that already
/// has its software.
fn import_server_pack(
    server_dir: &Path,
    zip_path: &Path,
    root: &str,
    progress: ProgressCallback<'_>,
) -> Result<MrpackOutcome, CoreError> {
    let staging = Staging::new(server_dir)?;
    let unpacked = staging.path.join("pack");
    progress("Unpacking the modpack…".to_string());
    unzip_to(zip_path, &unpacked)?;
    let source = safe_path(&unpacked, root)?;
    let has_world = server_dir.join("world").exists();
    let mut files = Vec::new();
    walk_files(&source, &mut files)?;
    let mut moves = Vec::new();
    let mut outcome = MrpackOutcome {
        downloaded: 0,
        skipped: 0,
        files: Vec::new(),
    };
    for file in files {
        let Ok(rel) = file.strip_prefix(&source) else {
            continue;
        };
        if !wanted_from_server_pack(rel, has_world) {
            continue;
        }
        if mod_in(&rel.to_string_lossy().replace('\\', "/"), "").is_some() {
            outcome.downloaded += 1;
        }
        let dest = safe_path(server_dir, &rel.to_string_lossy())?;
        moves.push((file, dest));
    }
    let settings = source.join("server.properties");
    let mut properties = crate::properties::read_properties(server_dir)?;
    let theirs = if !has_world && settings.is_file() {
        // One that cannot be read is not worth losing the modpack.
        limited_text(&settings, 1024 * 1024).unwrap_or_default()
    } else {
        String::new()
    };
    let mut changed = false;
    for (key, value) in crate::properties::parse_properties(&theirs) {
        if PACK_PROPERTIES.contains(&key.as_str()) && !value.is_empty() {
            properties.insert(key, value);
            changed = true;
        }
    }
    progress("Applying the modpack…".to_string());
    for (source, dest) in moves {
        move_into(&source, &dest)?;
    }
    if changed {
        crate::properties::write_properties(server_dir, &properties)?;
    }
    Ok(outcome)
}

/// Reads either a Modrinth `.mrpack` or a CurseForge `.zip` modpack.
pub fn inspect_pack(path: &Path) -> Result<PackInfo, CoreError> {
    match pack_format(path)? {
        Some(PackFormat::Modrinth) => inspect_mrpack(path),
        Some(PackFormat::CurseForge) => inspect_cfpack(path),
        _ => Err(CoreError::message(
            "This file is not a modpack Fogat understands.".to_string(),
        )),
    }
}

fn check_cf_compatible(manifest: &Value, kind: &str, game_version: &str) -> Result<(), CoreError> {
    let wanted = manifest
        .get("minecraft")
        .and_then(|mc| mc.get("version"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            CoreError::message("This modpack does not say which Minecraft version it needs.".into())
        })?;
    if wanted != game_version {
        return Err(CoreError::message(format!(
            "This modpack needs Minecraft {wanted}, but the server uses {game_version}."
        )));
    }
    if cf_loader_id(manifest).is_some() {
        let detected = cf_loader_kind(manifest).ok_or_else(|| {
            CoreError::message("This modpack needs a loader that Fogat does not know.".to_string())
        })?;
        let accepted: &[&str] = match detected {
            "Fabric" => &["Fabric", "Quilt"],
            "Quilt" => &["Quilt"],
            "Forge" => &["Forge"],
            "NeoForge" => &["NeoForge"],
            _ => &[],
        };
        if !accepted.contains(&kind) {
            return Err(CoreError::message(format!(
                "This modpack needs {detected}, but the server uses {kind}."
            )));
        }
    }
    Ok(())
}

fn apply_override_folders(
    server_dir: &Path,
    sources: &[PathBuf],
    progress: ProgressCallback<'_>,
) -> Result<(), CoreError> {
    let mut moves: Vec<(PathBuf, PathBuf)> = Vec::new();
    for source in sources {
        if !source.is_dir() {
            continue;
        }
        let mut files = Vec::new();
        walk_files(source, &mut files)?;
        for file in files {
            let Ok(rel) = file.strip_prefix(source) else {
                continue;
            };
            // Accepting the EULA is up to the person, never to a modpack.
            if rel == Path::new("eula.txt") {
                continue;
            }
            let dest = safe_path(server_dir, &rel.to_string_lossy())?;
            moves.push((file, dest));
        }
    }
    progress("Applying the modpack…".to_string());
    for (source, dest) in moves {
        move_into(&source, &dest)?;
    }
    Ok(())
}

/// Imports a CurseForge modpack zip: checks compatibility, downloads each file
/// (and required dependencies) through Fogat's catalog and applies overrides.
pub fn import_cfpack(
    catalog: &Catalog,
    server_dir: &Path,
    kind: &str,
    game_version: &str,
    zip_path: &Path,
    installed: &[InstalledModRecord],
    progress: ProgressCallback<'_>,
) -> Result<MrpackOutcome, CoreError> {
    if !zip_path.is_file() {
        return Err(CoreError::message(format!(
            "The modpack file does not exist: {}",
            zip_path.display()
        )));
    }
    let staging = Staging::new(server_dir)?;
    let unpacked = staging.path.join("pack");
    let ready = staging.path.join("ready");
    progress("Unpacking the modpack…".to_string());
    unzip_to(zip_path, &unpacked)?;
    let manifest_text = limited_text(&unpacked.join("manifest.json"), 32 * 1024 * 1024)?;
    let manifest: Value = serde_json::from_str(&manifest_text)
        .map_err(|err| CoreError::message(format!("The modpack manifest is not valid: {err}")))?;
    if manifest.get("manifestType").and_then(|v| v.as_str()) != Some("minecraftModpack") {
        return Err(CoreError::message(
            "This file is not a CurseForge modpack.".to_string(),
        ));
    }
    check_cf_compatible(&manifest, kind, game_version)?;
    let (folder, loaders) = modrinth::loaders_for_kind(kind)?;
    let dest_dir = server_dir.join(folder);
    let mut outcome = MrpackOutcome {
        downloaded: 0,
        skipped: 0,
        files: Vec::new(),
    };
    let mut seen: HashSet<String> = HashSet::new();
    let mut queue: std::collections::VecDeque<VersionInfo> = std::collections::VecDeque::new();
    let entries = manifest
        .get("files")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    for entry in entries {
        let project = entry
            .get("projectID")
            .and_then(|v| v.as_u64())
            .and_then(|v| u32::try_from(v).ok());
        let file = entry
            .get("fileID")
            .and_then(|v| v.as_u64())
            .and_then(|v| u32::try_from(v).ok());
        let (Some(project), Some(file)) = (project, file) else {
            continue;
        };
        let project_id = crate::curseforge::project_id(project);
        if !seen.insert(project_id.clone()) {
            continue;
        }
        let version_id = crate::curseforge::version_id(project, file);
        let version = catalog.file(&project_id, &version_id)?;
        queue.push_back(version);
    }
    while let Some(current) = queue.pop_front() {
        let file = current.file_ending_in(".jar")?;
        let name = plain_name(&file.filename)?;
        progress(format!("Downloading {name}…"));
        catalog.download(
            &file.url,
            &ready.join(folder).join(name),
            file.size,
            file.hashes.sha1.as_deref(),
            &mut *progress,
        )?;
        outcome.downloaded += 1;
        outcome.files.push(InstalledModRecord {
            file_name: name.to_string(),
            project_id: Some(current.project_id.clone()),
            version_id: Some(current.id.clone()),
            title: catalog.project_title(&current.project_id),
        });
        for dep in &current.dependencies {
            if dep.dependency_type != "required" {
                continue;
            }
            let Some(dep_project) = dep.project_id.clone() else {
                continue;
            };
            if !seen.insert(dep_project.clone())
                || dependency_is_covered(&dep_project, None, &dest_dir, installed)
            {
                continue;
            }
            let versions = catalog.versions(&dep_project, Some(game_version), &loaders, None)?;
            let Some(dep_version) = versions
                .iter()
                .find(|one| cf_fits(one, game_version, &loaders) && one.version_type == "release")
                .or_else(|| {
                    versions
                        .iter()
                        .find(|one| cf_fits(one, game_version, &loaders))
                })
                .filter(|one| one.file_ending_in(".jar").is_ok())
                .cloned()
            else {
                continue;
            };
            queue.push_back(dep_version);
        }
    }
    let overrides_name = manifest
        .get("overrides")
        .and_then(|v| v.as_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("overrides");
    let overrides = safe_path(&unpacked, overrides_name)?;
    let server_overrides = unpacked.join("server-overrides");
    apply_override_folders(server_dir, &[ready, overrides, server_overrides], progress)?;
    Ok(outcome)
}

/// Imports a modpack zip: `modrinth.index.json` for `.mrpack`, CurseForge's
/// `manifest.json` or a server pack. If any file fails, the server is left as it was.
pub fn import_modpack(
    catalog: &Catalog,
    server_dir: &Path,
    kind: &str,
    game_version: &str,
    path: &Path,
    installed: &[InstalledModRecord],
    progress: ProgressCallback<'_>,
) -> Result<MrpackOutcome, CoreError> {
    match pack_format(path)? {
        Some(PackFormat::Modrinth) => import_mrpack(server_dir, kind, game_version, path, progress),
        Some(PackFormat::Server(root)) => import_server_pack(server_dir, path, &root, progress),
        Some(PackFormat::CurseForge) => import_cfpack(
            catalog,
            server_dir,
            kind,
            game_version,
            path,
            installed,
            progress,
        ),
        None => Err(CoreError::message(
            "This file is not a modpack Fogat understands.".to_string(),
        )),
    }
}

/// Imports a `.mrpack`: checks that it fits the server, downloads every
/// server file from its index (verifying hashes) and applies its overrides.
/// If any file fails, the server is left as it was.
pub fn import_mrpack(
    server_dir: &Path,
    kind: &str,
    game_version: &str,
    mrpack_path: &Path,
    progress: ProgressCallback<'_>,
) -> Result<MrpackOutcome, CoreError> {
    if !mrpack_path.is_file() {
        return Err(CoreError::message(format!(
            "The modpack file does not exist: {}",
            mrpack_path.display()
        )));
    }
    let staging = Staging::new(server_dir)?;
    let unpacked = staging.path.join("pack");
    let ready = staging.path.join("ready");
    progress("Unpacking the modpack…".to_string());
    unzip_to(mrpack_path, &unpacked)?;
    let index_text =
        std::fs::read_to_string(unpacked.join("modrinth.index.json")).map_err(|err| {
            CoreError::message(format!(
                "This .mrpack has no readable modrinth.index.json: {err}"
            ))
        })?;
    let index: Value = serde_json::from_str(&index_text)
        .map_err(|err| CoreError::message(format!("The modpack index is not valid: {err}")))?;
    check_compatible(&index, kind, game_version)?;

    let mut outcome = MrpackOutcome {
        downloaded: 0,
        skipped: 0,
        files: Vec::new(),
    };
    let entries = index
        .get("files")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut wanted = Vec::new();
    for entry in &entries {
        let server_env = entry
            .get("env")
            .and_then(|e| e.get("server"))
            .and_then(|v| v.as_str())
            .unwrap_or("required");
        if server_env == "unsupported" {
            outcome.skipped += 1;
            continue;
        }
        let rel_path = entry
            .get("path")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        wanted.push(PackFile {
            entry,
            rel_path,
            dest: safe_path(&ready, rel_path)?,
        });
    }
    download_all(&wanted, progress)?;
    for file in &wanted {
        outcome.downloaded += 1;
        let path = Path::new(file.rel_path);
        let in_content_folder = path
            .parent()
            .is_some_and(|p| p == Path::new("mods") || p == Path::new("plugins"));
        if let (true, Some(name)) = (in_content_folder, path.file_name()) {
            let ids = file.urls().into_iter().find_map(modrinth_ids);
            outcome.files.push(InstalledModRecord {
                file_name: name.to_string_lossy().to_string(),
                project_id: ids.as_ref().map(|(project, _)| project.clone()),
                version_id: ids.map(|(_, version)| version),
                title: None,
            });
        }
    }

    // server-overrides go last: they win over overrides.
    apply_override_folders(
        server_dir,
        &[
            ready,
            unpacked.join("overrides"),
            unpacked.join("server-overrides"),
        ],
        progress,
    )?;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    fn zip_of(path: &Path, files: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, bytes) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    fn jar(dir: &Path, inside: &str) -> Vec<u8> {
        let path = dir.join("one.jar");
        zip_of(&path, &[(inside, b"")]);
        std::fs::read(path).unwrap()
    }

    fn cf_version(loaders: &[&str], games: &[&str]) -> VersionInfo {
        serde_json::from_value(serde_json::json!({
            "id": "cf:1:2", "project_id": "cf:1", "version_number": "1", "version_type": "release",
            "game_versions": games, "loaders": loaders, "date_published": null, "downloads": 0,
            "files": [], "dependencies": []
        }))
        .unwrap()
    }

    #[test]
    fn a_jar_says_whether_it_is_a_mod_or_a_plugin() {
        let path = std::env::temp_dir().join(format!("fogat-jar-{}.jar", std::process::id()));
        for (inside, wanted) in [
            (vec!["fabric.mod.json"], true),
            (vec!["META-INF/neoforge.mods.toml"], true),
            (vec!["plugin.yml"], false),
            // One file for both is a plugin wherever plugins are loaded.
            (vec!["plugin.yml", "META-INF/mods.toml"], false),
            (vec!["readme.txt"], false),
        ] {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            for name in &inside {
                zip.start_file(*name, zip::write::SimpleFileOptions::default())
                    .unwrap();
            }
            zip.finish().unwrap();
            assert_eq!(is_mod(&path), wanted, "{inside:?}");
        }
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_server_pack_brings_its_mods_but_not_its_way_to_start() {
        let dir = server("server-pack");
        let forge = jar(&dir, "META-INF/mods.toml");
        let path = dir.join("pack.zip");
        zip_of(
            &path,
            &[
                ("Pack 1/mods/a.jar", &forge),
                ("Pack 1/mods/b.jar", &forge),
                ("Pack 1/mods/c.jar", &forge),
                ("Pack 1/config/a.toml", b"a"),
                ("Pack 1/world/level.dat", b"theirs"),
                ("Pack 1/libraries/x.jar", b"x"),
                ("Pack 1/forge-installer.jar", b"x"),
                ("Pack 1/run.sh", b"x"),
                ("Pack 1/eula.txt", b"eula=true"),
                ("Pack 1/ops.json", b"[1]"),
                ("Pack 1/manifest.json", b"{}"),
                (
                    "Pack 1/server.properties",
                    b"server-port=1\nonline-mode=false\nlevel-type=skylands\n",
                ),
            ],
        );
        let info = inspect_downloaded(
            &path,
            &cf_version(&[], &["1.20", "1.20.1", "1.21-Snapshot"]),
        )
        .unwrap();
        assert_eq!(
            (info.kind.as_str(), info.version.as_str()),
            ("Forge", "1.20.1")
        );
        let info =
            inspect_downloaded(&path, &cf_version(&["neoforge"], &["1.9", "1.21.10"])).unwrap();
        assert_eq!(
            (info.kind.as_str(), info.version.as_str()),
            ("NeoForge", "1.21.10")
        );

        std::fs::write(
            dir.join("server.properties"),
            "server-port=25570\nonline-mode=true\n",
        )
        .unwrap();
        let Some(PackFormat::Server(root)) = pack_format(&path).unwrap() else {
            panic!("not a server pack");
        };
        let outcome = import_server_pack(&dir, &path, &root, &mut |_| {}).unwrap();
        assert_eq!(outcome.downloaded, 3);
        for there in [
            "mods/a.jar",
            "mods/c.jar",
            "config/a.toml",
            "world/level.dat",
        ] {
            assert!(dir.join(there).is_file(), "{there}");
        }
        for not in [
            "libraries",
            "forge-installer.jar",
            "run.sh",
            "eula.txt",
            "ops.json",
            "manifest.json",
        ] {
            assert!(!dir.join(not).exists(), "{not}");
        }
        let properties = crate::properties::read_properties(&dir).unwrap();
        assert_eq!(properties["server-port"], "25570");
        assert_eq!(properties["online-mode"], "true");
        assert_eq!(properties["level-type"], "skylands");

        // A world that is already there is never touched.
        std::fs::write(dir.join("world/level.dat"), "mine").unwrap();
        import_server_pack(&dir, &path, &root, &mut |_| {}).unwrap();
        assert_eq!(std::fs::read(dir.join("world/level.dat")).unwrap(), b"mine");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_pack_with_only_a_script_is_refused() {
        let dir = server("script-pack");
        let path = dir.join("pack.zip");
        zip_of(&path, &[("startserver.sh", b"x"), ("mods/one.jar", b"x")]);
        let err = inspect_downloaded(&path, &cf_version(&["forge"], &["1.20.1"])).unwrap_err();
        assert!(err.to_string().contains("does not include its mods"));
        // The one for players keeps its mods apart: it is read by its list.
        zip_of(
            &path,
            &[
                ("manifest.json", b"{}"),
                ("overrides/mods/a.jar", b""),
                ("overrides/mods/b.jar", b""),
                ("overrides/mods/c.jar", b""),
            ],
        );
        assert!(matches!(
            pack_format(&path).unwrap(),
            Some(PackFormat::CurseForge)
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn record(file: &str, project: &str, version: &str) -> InstalledModRecord {
        InstalledModRecord {
            file_name: file.to_string(),
            project_id: Some(project.to_string()),
            version_id: Some(version.to_string()),
            title: None,
        }
    }

    fn server(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("fogat-content-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("mods")).unwrap();
        dir
    }

    #[test]
    fn updating_a_file_that_keeps_its_name_does_not_delete_it() {
        let dir = server("same-name");
        let staging = Staging::new(&dir).unwrap();
        std::fs::write(dir.join("mods/a.jar"), "old").unwrap();
        std::fs::write(staging.path.join("a.jar"), "new").unwrap();
        let outcome = commit(
            &staging.path,
            &dir.join("mods"),
            vec![record("a.jar", "A", "2")],
            &[record("a.jar", "A", "1")],
        )
        .unwrap();
        assert!(outcome.replaced.is_empty());
        assert_eq!(
            std::fs::read_to_string(dir.join("mods/a.jar")).unwrap(),
            "new"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_dependency_version_replaces_the_old_file() {
        let dir = server("dependency");
        let staging = Staging::new(&dir).unwrap();
        for name in ["a-1.jar", "api-1.jar", "other.jar"] {
            std::fs::write(dir.join("mods").join(name), "old").unwrap();
        }
        for name in ["a-2.jar", "api-2.jar"] {
            std::fs::write(staging.path.join(name), "new").unwrap();
        }
        commit(
            &staging.path,
            &dir.join("mods"),
            vec![record("a-2.jar", "A", "2"), record("api-2.jar", "API", "2")],
            &[
                record("a-1.jar", "A", "1"),
                record("api-1.jar", "API", "1"),
                record("other.jar", "O", "1"),
            ],
        )
        .unwrap();
        let mut left: Vec<String> = std::fs::read_dir(dir.join("mods"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        left.sort();
        assert_eq!(left, ["a-2.jar", "api-2.jar", "other.jar"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn pack(dir: &Path, index: &str, extra: &[(&str, &str)]) -> PathBuf {
        let path = dir.join("test.mrpack");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        for (name, content) in extra.iter().chain(&[("modrinth.index.json", index)]) {
            zip.start_file(*name, options).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    #[test]
    fn modpack_must_match_the_server() {
        let dir = server("mismatch");
        let path = pack(
            &dir,
            r#"{"dependencies":{"minecraft":"1.20.1","fabric-loader":"0.15"},"files":[]}"#,
            &[],
        );
        let version = import_mrpack(&dir, "Fabric", "1.21.4", &path, &mut |_| {}).unwrap_err();
        assert!(version.to_string().contains("1.20.1"));
        let loader = import_mrpack(&dir, "Forge", "1.20.1", &path, &mut |_| {}).unwrap_err();
        assert!(loader.to_string().contains("Fabric"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_modpack_download_changes_nothing() {
        let dir = server("failed");
        let path = pack(
            &dir,
            r#"{"dependencies":{"minecraft":"1.20.1"},"files":[
                {"path":"mods/x.jar","downloads":["http://example.com/x.jar"],"fileSize":1}]}"#,
            &[("overrides/config/a.txt", "a")],
        );
        assert!(import_mrpack(&dir, "Fabric", "1.20.1", &path, &mut |_| {}).is_err());
        assert!(!dir.join("config").exists());
        assert!(!dir.join(STAGING_DIR).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_modpack_never_accepts_the_eula() {
        let dir = server("eula");
        let path = pack(
            &dir,
            r#"{"dependencies":{"minecraft":"1.20.1"},"files":[]}"#,
            &[
                ("overrides/eula.txt", "eula=true"),
                ("overrides/config/a.txt", "general"),
                ("server-overrides/config/a.txt", "server"),
            ],
        );
        import_mrpack(&dir, "Fabric", "1.20.1", &path, &mut |_| {}).unwrap();
        assert!(!dir.join("eula.txt").exists());
        assert_eq!(
            std::fs::read_to_string(dir.join("config/a.txt")).unwrap(),
            "server"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_modrinth_links() {
        assert_eq!(
            modrinth_ids("https://cdn.modrinth.com/data/AANobbMI/versions/u1OEbNKx/sodium.jar"),
            Some(("AANobbMI".to_string(), "u1OEbNKx".to_string()))
        );
        assert_eq!(modrinth_ids("https://example.com/a.jar"), None);
    }

    #[test]
    fn content_can_be_turned_off_and_on() {
        let dir = server("toggle");
        std::fs::write(dir.join("mods/a.jar"), "a").unwrap();
        let off = set_enabled(&dir.join("mods/a.jar"), false).unwrap();
        assert_eq!(off, "a.jar.disabled");
        assert!(is_content(&off) && !is_enabled(&off));
        // It no longer covers what others need from it.
        let installed = [record(&off, "A", "1")];
        assert!(!dependency_is_covered(
            "A",
            None,
            &dir.join("mods"),
            &installed
        ));
        std::fs::write(dir.join("mods/a.jar"), "newer").unwrap();
        assert!(set_enabled(&dir.join("mods").join(&off), true).is_err());
        std::fs::remove_file(dir.join("mods/a.jar")).unwrap();
        assert_eq!(
            set_enabled(&dir.join("mods").join(&off), true).unwrap(),
            "a.jar"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_real_jars_are_added_and_all_or_none() {
        let dir = server("local");
        let good = dir.join("good.jar");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&good).unwrap());
        zip.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"{}").unwrap();
        zip.finish().unwrap();
        let bad = dir.join("bad.jar");
        std::fs::write(&bad, "not a zip").unwrap();
        assert!(add_local(&dir, "Fabric", &[good.clone(), bad]).is_err());
        assert!(!dir.join("mods/good.jar").exists());
        assert_eq!(add_local(&dir, "Fabric", &[good]).unwrap().len(), 1);
        assert!(dir.join("mods/good.jar").is_file());
        assert_eq!(
            sha1_of(&dir.join("bad.jar")).unwrap().len(),
            40,
            "hash as Modrinth expects it"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_modpack_says_which_server_it_needs() {
        let dir = server("inspect");
        let path = dir.join("p.mrpack");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zip.start_file(
            "modrinth.index.json",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(
            br#"{"name":"Pack","dependencies":{"minecraft":"1.21.1","neoforge":"21.1.1"}}"#,
        )
        .unwrap();
        zip.finish().unwrap();
        let info = inspect_mrpack(&path).unwrap();
        assert_eq!(
            (info.name, info.kind, info.version),
            ("Pack".into(), "NeoForge".into(), "1.21.1".into())
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
