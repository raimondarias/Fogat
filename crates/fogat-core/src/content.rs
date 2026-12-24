//! Installing server content: Modrinth mods/plugins (with required
//! dependencies) and `.mrpack` modpack imports. Downloads always go through
//! the verified HTTPS downloader; archive entries are confined to the
//! server folder.

use crate::downloads::{download_file, safe_path, unzip_to};
use crate::mcjars::ProgressCallback;
use crate::modrinth::{self, VersionInfo};
use crate::CoreError;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledFile {
    pub file_name: String,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub title: Option<String>,
}

fn target_dir(server_dir: &Path, kind: &str) -> Result<PathBuf, CoreError> {
    let (folder, _) = modrinth::loaders_for_kind(kind)?;
    Ok(server_dir.join(folder))
}

fn download_mod_file(
    file: &modrinth::ModFile,
    dest_dir: &Path,
    mut progress: ProgressCallback<'_>,
) -> Result<(), CoreError> {
    std::fs::create_dir_all(dest_dir)
        .map_err(|err| CoreError::message(format!("Could not create the content folder: {err}")))?;
    let dest = safe_path(dest_dir, &file.filename)?;
    download_file(
        &file.url,
        &dest,
        file.size,
        file.hashes.sha256.as_deref(),
        file.hashes.sha1.as_deref(),
        file.hashes.sha512.as_deref(),
        &mut progress,
    )
}

/// Downloads one Modrinth version plus its required dependencies into the
/// server's mods/plugins folder.
pub fn install_version(
    server_dir: &Path,
    kind: &str,
    version: &VersionInfo,
    game_version: &str,
    loaders: &[&str],
    title: Option<String>,
    mut progress: ProgressCallback<'_>,
) -> Result<Vec<InstalledFile>, CoreError> {
    let dest_dir = target_dir(server_dir, kind)?;
    let mut instalados = Vec::new();

    let main_file = version.primary_file()?;
    progress(format!("Downloading {}…", main_file.filename));
    download_mod_file(main_file, &dest_dir, &mut progress)?;
    instalados.push(InstalledFile {
        file_name: main_file.filename.clone(),
        project_id: None,
        version_id: Some(version.id.clone()),
        title,
    });

    for dep in &version.dependencies {
        if dep.dependency_type != "required" {
            continue;
        }
        let dep_version: VersionInfo = if let Some(version_id) = &dep.version_id {
            modrinth::version_by_id(version_id)?
        } else if let Some(project_id) = &dep.project_id {
            modrinth::project_versions(project_id, game_version, loaders)?
                .into_iter()
                .next()
                .ok_or_else(|| {
                    CoreError::message(format!(
                        "A required dependency ({project_id}) has no version for Minecraft {game_version}."
                    ))
                })?
        } else {
            continue;
        };
        let dep_file = dep_version.primary_file()?;
        let ya_esta = dest_dir.join(&dep_file.filename).is_file();
        if ya_esta && instalados.iter().any(|f| f.file_name == dep_file.filename) {
            continue;
        }
        progress(format!("Downloading dependency {}…", dep_file.filename));
        download_mod_file(dep_file, &dest_dir, &mut progress)?;
        instalados.push(InstalledFile {
            file_name: dep_file.filename.clone(),
            project_id: dep.project_id.clone(),
            version_id: Some(dep_version.id.clone()),
            title: None,
        });
    }
    Ok(instalados)
}

pub struct MrpackOutcome {
    pub downloaded: usize,
    pub skipped: usize,
    pub files: Vec<InstalledFile>,
}

fn walk_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), CoreError> {
    if !dir.is_dir() {
        return Ok(());
    }
    let entries = std::fs::read_dir(dir)
        .map_err(|err| CoreError::message(format!("Could not read the modpack: {err}")))?;
    for entry in entries.flatten() {
        let ruta = entry.path();
        if ruta.is_dir() {
            walk_files(&ruta, out)?;
        } else if ruta.is_file() {
            out.push(ruta);
        }
    }
    Ok(())
}

/// Imports a `.mrpack`: downloads every server file from its index
/// (verifying hashes when published) and applies overrides.
pub fn import_mrpack(
    server_dir: &Path,
    mrpack_path: &Path,
    mut progress: ProgressCallback<'_>,
) -> Result<MrpackOutcome, CoreError> {
    if !mrpack_path.is_file() {
        return Err(CoreError::message(format!(
            "The modpack file does not exist: {}",
            mrpack_path.display()
        )));
    }
    let parent = server_dir
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    let dir_name = server_dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "server".to_string());
    let temporal = parent.join(format!(
        ".{dir_name}-mrpack-{}",
        crate::backups::epoch_now()
    ));
    let _ = std::fs::remove_dir_all(&temporal);
    std::fs::create_dir_all(&temporal).map_err(|err| {
        CoreError::message(format!("Could not prepare the modpack folder: {err}"))
    })?;

    let resultado = (|| -> Result<MrpackOutcome, CoreError> {
        progress("Unpacking the modpack…".to_string());
        unzip_to(mrpack_path, &temporal)?;
        let index_path = temporal.join("modrinth.index.json");
        let index_text = std::fs::read_to_string(&index_path).map_err(|err| {
            CoreError::message(format!(
                "This .mrpack has no readable modrinth.index.json: {err}"
            ))
        })?;
        let index: Value = serde_json::from_str(&index_text)
            .map_err(|err| CoreError::message(format!("The modpack index is not valid: {err}")))?;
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
        for entry in &entries {
            let rel_path = entry
                .get("path")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let server_env = entry
                .get("env")
                .and_then(|e| e.get("server"))
                .and_then(|v| v.as_str())
                .unwrap_or("required");
            if server_env == "unsupported" || rel_path.is_empty() {
                outcome.skipped += 1;
                continue;
            }
            let downloads = entry
                .get("downloads")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let sha256 = entry
                .get("hashes")
                .and_then(|h| h.get("sha256"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let sha1 = entry
                .get("hashes")
                .and_then(|h| h.get("sha1"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let sha512 = entry
                .get("hashes")
                .and_then(|h| h.get("sha512"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let size = entry.get("fileSize").and_then(|v| v.as_u64()).unwrap_or(0);
            let dest = safe_path(server_dir, rel_path)?;
            let mut downloaded_ok = false;
            for source in &downloads {
                if let Some(url) = source.as_str() {
                    progress(format!("Downloading {rel_path}…"));
                    match download_file(
                        url,
                        &dest,
                        size,
                        sha256.as_deref(),
                        sha1.as_deref(),
                        sha512.as_deref(),
                        &mut progress,
                    ) {
                        Ok(()) => {
                            downloaded_ok = true;
                            break;
                        }
                        Err(err) => {
                            progress(format!("Source failed for {rel_path}: {err}"));
                        }
                    }
                }
            }
            if downloaded_ok {
                outcome.downloaded += 1;
                let file_name = Path::new(rel_path)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| rel_path.to_string());
                outcome.files.push(InstalledFile {
                    file_name,
                    project_id: None,
                    version_id: None,
                    title: None,
                });
            } else {
                outcome.skipped += 1;
            }
        }
        // Overrides (and server-overrides) are copied over the server folder.
        for carpeta in ["overrides", "server-overrides"] {
            let origen = temporal.join(carpeta);
            if origen.is_dir() {
                let mut archivos = Vec::new();
                walk_files(&origen, &mut archivos)?;
                for archivo in archivos {
                    if let Ok(rel) = archivo.strip_prefix(&origen) {
                        let destino = safe_path(server_dir, &rel.to_string_lossy())?;
                        if let Some(parent) = destino.parent() {
                            std::fs::create_dir_all(parent).map_err(|err| {
                                CoreError::message(format!(
                                    "Could not create an overrides folder: {err}"
                                ))
                            })?;
                        }
                        std::fs::copy(&archivo, &destino).map_err(|err| {
                            CoreError::message(format!("Could not copy an override file: {err}"))
                        })?;
                    }
                }
            }
        }
        Ok(outcome)
    })();
    let _ = std::fs::remove_dir_all(&temporal);
    resultado
}
