//! Server backups: made by the person, scheduled, or before a risky change.
//! Each backup is a zip of the server folder in `backups/`, named
//! `backup-YYYYMMDD-HHMMSS-<kind>.zip`; see [`KINDS`].
//! Restoring returns the folder that was there, so it can itself be undone.

use crate::downloads;
use crate::mcjars::ProgressCallback;
use crate::{own, CoreError};
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const BACKUPS_DIR: &str = "backups";
/// Why a backup was made. All but the first two come before a change; `auto`
/// is what older versions of Fogat wrote for any of them.
const KINDS: &[&str] = &[
    "manual",
    "scheduled",
    "version",
    "content",
    "world",
    "files",
    "restore",
    "software",
    "auto",
];
const EXCLUDED_DIRS: &[&str] = &["backups", "logs", "cache"];
/// Next to a backup, says that it must not be deleted.
const LOCK: &str = ".locked";
/// How many of the ones made before a change are kept.
const KEPT_BEFORE_CHANGES: usize = 3;
/// Changes in a row share the backup made before the first one.
const SHARED_FOR: Duration = Duration::from_secs(600);
/// Already compressed: doing it again takes long and saves next to nothing.
const COMPRESSED: &[&str] = &[
    "jar", "zip", "gz", "mca", "mcr", "mcc", "linear", "png", "jpg", "jpeg", "webp", "ogg", "mp3",
    "xz", "zst", "lz4", "7z", "bz2", "mrpack",
];
/// Folders a restore carries over from the current server instead of losing them.
const KEPT_ON_RESTORE: &[&str] = &[BACKUPS_DIR, own::EDITS, own::TRASH];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub file_name: String,
    pub kind: String,
    pub size_bytes: u64,
    pub created_at: String,
    /// Neither the person nor the automatic cleaning can delete it.
    pub locked: bool,
}

pub fn backups_dir(server_dir: &Path) -> PathBuf {
    server_dir.join(BACKUPS_DIR)
}

pub fn epoch_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Formats an epoch second as YYYYMMDD-HHMMSS (UTC).
fn stamp_of(epoch: i64) -> String {
    let (anio, mes, dia, hora, minuto, segundo) = civil(epoch);
    format!("{anio:04}{mes:02}{dia:02}-{hora:02}{minuto:02}{segundo:02}")
}

/// Parses a backup file name into an ISO-8601 UTC timestamp.
pub fn created_at_of(file_name: &str) -> String {
    let digits: String = file_name
        .strip_prefix("backup-")
        .unwrap_or(file_name)
        .chars()
        .take(15)
        .collect();
    if digits.len() == 15 && digits.as_bytes().get(8) == Some(&b'-') {
        format!(
            "{}-{}-{}T{}:{}:{}Z",
            &digits[0..4],
            &digits[4..6],
            &digits[6..8],
            &digits[9..11],
            &digits[11..13],
            &digits[13..15]
        )
    } else {
        String::new()
    }
}

pub fn kind_of(file_name: &str) -> String {
    let base = file_name.strip_suffix(".zip").unwrap_or(file_name);
    let written = base.rsplit('-').next().unwrap_or_default();
    KINDS
        .iter()
        .find(|kind| **kind == written)
        .unwrap_or(&"manual")
        .to_string()
}

fn civil(epoch: i64) -> (i64, i64, i64, i64, i64, i64) {
    let dias = epoch.div_euclid(86_400);
    let resto = epoch.rem_euclid(86_400);
    let (hora, minuto, segundo) = (resto / 3600, (resto % 3600) / 60, resto % 60);
    let z = dias + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let anio = if mes <= 2 { y + 1 } else { y };
    (anio, mes, dia, hora, minuto, segundo)
}

fn collect_files(dir: &Path, base: &Path, out: &mut Vec<PathBuf>) -> Result<(), CoreError> {
    let entradas = std::fs::read_dir(dir)
        .map_err(|err| CoreError::message(format!("Could not read a server folder: {err}")))?;
    for entrada in entradas.flatten() {
        let ruta = entrada.path();
        let es_raiz = dir == base;
        let nombre = entrada.file_name();
        if es_raiz
            && EXCLUDED_DIRS
                .iter()
                .chain(own::OLD_FOLDERS)
                .any(|name| nombre == *name)
        {
            continue;
        }
        if own::NOT_IN_BACKUPS
            .iter()
            .any(|name| ruta == base.join(name))
        {
            continue;
        }
        // Held open (and locked on Windows) by a running server; never needed.
        if nombre == "session.lock" {
            continue;
        }
        if ruta.is_dir() {
            collect_files(&ruta, base, out)?;
        } else if ruta.is_file() {
            out.push(ruta);
        }
    }
    Ok(())
}

/// Whether the newest backup still covers the server: it is recent and the
/// server has not run since. Otherwise a new one is needed before a change.
pub fn is_covered(server_dir: &Path) -> bool {
    let modified = |path: PathBuf| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let Some(made) = list_backups(server_dir)
        .ok()
        .and_then(|list| list.into_iter().next())
        .and_then(|newest| modified(backups_dir(server_dir).join(newest.file_name)))
    else {
        return false;
    };
    let recent = made.elapsed().is_ok_and(|age| age < SHARED_FOR);
    let ran = if crate::bds::is_bedrock(server_dir) {
        let world = crate::properties::level_name(server_dir);
        server_dir.join("worlds").join(world).join("level.dat")
    } else {
        server_dir.join("logs/latest.log")
    };
    recent && modified(ran).is_none_or(|ran| ran < made)
}

pub fn create_backup(
    server_dir: &Path,
    kind: &str,
    progress: ProgressCallback<'_>,
) -> Result<BackupInfo, CoreError> {
    create_backup_of(server_dir, kind, &BTreeMap::new(), progress)
}

/// How much to take of a file. A running Bedrock server keeps writing at the
/// end of its files and says, in `sizes`, up to where they are good.
fn wanted_size(relative: &str, sizes: &BTreeMap<String, u64>) -> Option<u64> {
    let Some(path) = relative.strip_prefix("worlds/") else {
        return Some(u64::MAX);
    };
    if let Some(size) = sizes.get(path) {
        return Some(*size);
    }
    let in_use = path
        .split_once("/db/")
        .is_some_and(|(world, _)| sizes.contains_key(&format!("{world}/db/CURRENT")));
    (!in_use).then_some(u64::MAX)
}

pub fn create_backup_of(
    server_dir: &Path,
    kind: &str,
    sizes: &BTreeMap<String, u64>,
    progress: ProgressCallback<'_>,
) -> Result<BackupInfo, CoreError> {
    if !server_dir.is_dir() {
        return Err(CoreError::message(format!(
            "The server folder does not exist: {}",
            server_dir.display()
        )));
    }
    let carpeta = backups_dir(server_dir);
    std::fs::create_dir_all(&carpeta)
        .map_err(|err| CoreError::message(format!("Could not create the backups folder: {err}")))?;
    // Two backups in the same second must not overwrite each other.
    let mut epoch = epoch_now();
    while KINDS.iter().any(|k| {
        carpeta
            .join(format!("backup-{}-{k}.zip", stamp_of(epoch)))
            .exists()
    }) {
        epoch += 1;
    }
    let stamp = stamp_of(epoch);
    let file_name = format!("backup-{stamp}-{kind}.zip");
    let destino = carpeta.join(&file_name);
    let temporal = carpeta.join(format!("{file_name}.part"));

    let mut archivos: Vec<PathBuf> = Vec::new();
    collect_files(server_dir, server_dir, &mut archivos)?;
    archivos.sort();

    let resultado = (|| -> Result<(), CoreError> {
        let fichero = std::fs::File::create(&temporal)
            .map_err(|err| CoreError::message(format!("Could not write the backup: {err}")))?;
        let mut zip = zip::ZipWriter::new(std::io::BufWriter::with_capacity(1 << 20, fichero));
        let total: u64 = archivos
            .iter()
            .filter_map(|archivo| archivo.metadata().ok())
            .map(|m| m.len())
            .sum();
        let (mut copied, mut last) = (0u64, 0u64);
        let mut buffer = vec![0u8; 1 << 18];
        progress("Making a backup…".to_string());
        for archivo in &archivos {
            let relativa = archivo.strip_prefix(server_dir).map_err(|_| {
                CoreError::message("A server file is outside its folder.".to_string())
            })?;
            let nombre_en_zip = relativa.to_string_lossy().replace('\\', "/");
            let Some(wanted) = wanted_size(&nombre_en_zip, sizes) else {
                continue;
            };
            let mut entrada = match std::fs::File::open(archivo) {
                Ok(file) => file.take(wanted),
                // A running server may delete temporary files meanwhile.
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                Err(err) => {
                    return Err(CoreError::message(format!(
                        "Could not read a server file: {err}"
                    )))
                }
            };
            let packed = archivo
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| COMPRESSED.contains(&e.to_ascii_lowercase().as_str()));
            let opciones = zip::write::SimpleFileOptions::default()
                .compression_method(if packed {
                    zip::CompressionMethod::Stored
                } else {
                    zip::CompressionMethod::Deflated
                })
                .large_file(true);
            // Without this, a program copied and brought back cannot be run.
            #[cfg(unix)]
            let opciones = {
                use std::os::unix::fs::PermissionsExt;
                match archivo.metadata() {
                    Ok(meta) => opciones.unix_permissions(meta.permissions().mode() & 0o777),
                    Err(_) => opciones,
                }
            };
            zip.start_file(nombre_en_zip, opciones).map_err(|err| {
                CoreError::message(format!("Could not write the backup zip: {err}"))
            })?;
            loop {
                let n = entrada.read(&mut buffer).map_err(|err| {
                    CoreError::message(format!("Could not read a server file: {err}"))
                })?;
                if n == 0 {
                    break;
                }
                zip.write_all(&buffer[..n]).map_err(|err| {
                    CoreError::message(format!("Could not write the backup: {err}"))
                })?;
                copied += n as u64;
                let percentage = (copied * 100).checked_div(total).unwrap_or(100).min(100);
                if percentage >= last + 2 || (percentage == 100 && last < 100) {
                    last = percentage;
                    progress(format!("Making a backup… {percentage}%"));
                }
            }
        }
        zip.finish()
            .map_err(|err| CoreError::message(format!("Could not finish the backup zip: {err}")))?
            .flush()
            .map_err(|err| CoreError::message(format!("Could not write the backup: {err}")))?;
        Ok(())
    })();
    if let Err(err) = resultado {
        let _ = std::fs::remove_file(&temporal);
        return Err(err);
    }
    std::fs::rename(&temporal, &destino).map_err(|err| {
        let _ = std::fs::remove_file(&temporal);
        CoreError::message(format!("Could not save the backup: {err}"))
    })?;
    let size_bytes = std::fs::metadata(&destino).map(|m| m.len()).unwrap_or(0);
    Ok(BackupInfo {
        created_at: created_at_of(&file_name),
        kind: kind_of(&file_name),
        file_name,
        size_bytes,
        locked: false,
    })
}

pub fn list_backups(server_dir: &Path) -> Result<Vec<BackupInfo>, CoreError> {
    let carpeta = backups_dir(server_dir);
    if !carpeta.is_dir() {
        return Ok(Vec::new());
    }
    let mut backups = Vec::new();
    let entradas = std::fs::read_dir(&carpeta)
        .map_err(|err| CoreError::message(format!("Could not read the backups folder: {err}")))?;
    for entrada in entradas.flatten() {
        let ruta = entrada.path();
        let nombre = entrada.file_name().to_string_lossy().to_string();
        if ruta.is_file() && nombre.starts_with("backup-") && nombre.ends_with(".zip") {
            backups.push(BackupInfo {
                size_bytes: entrada.metadata().map(|m| m.len()).unwrap_or(0),
                kind: kind_of(&nombre),
                created_at: created_at_of(&nombre),
                locked: carpeta.join(format!("{nombre}{LOCK}")).exists(),
                file_name: nombre,
            });
        }
    }
    backups.sort_by(|a, b| b.file_name.cmp(&a.file_name));
    Ok(backups)
}

/// Deletes the oldest backups Fogat made by itself until the total size fits
/// the limit, and those made before a change beyond the last few. The person's
/// own and the locked ones are never deleted, nor is the newest one. A limit of 0 (or negative)
/// disables pruning.
pub fn prune_backups(server_dir: &Path, limit_mb: i64) -> Result<(), CoreError> {
    if limit_mb <= 0 {
        return Ok(());
    }
    let limite = (limit_mb as u64).saturating_mul(1024 * 1024);
    let mut backups = list_backups(server_dir)?;
    let mut total: u64 = backups.iter().map(|b| b.size_bytes).sum();
    let before_a_change = |b: &BackupInfo| !b.locked && b.kind != "manual" && b.kind != "scheduled";
    loop {
        let index = if total > limite {
            backups
                .iter()
                .skip(1)
                .rposition(|b| !b.locked && b.kind != "manual")
        } else if backups.iter().filter(|b| before_a_change(b)).count() > KEPT_BEFORE_CHANGES {
            backups.iter().skip(1).rposition(before_a_change)
        } else {
            None
        };
        let Some(index) = index else { break };
        let viejo = backups.remove(index + 1);
        std::fs::remove_file(backups_dir(server_dir).join(&viejo.file_name))
            .map_err(|err| CoreError::message(format!("Could not delete an old backup: {err}")))?;
        total = total.saturating_sub(viejo.size_bytes);
    }
    Ok(())
}

fn ruta_segura_de_backup(server_dir: &Path, file_name: &str) -> Result<PathBuf, CoreError> {
    if file_name.is_empty()
        || file_name.contains('/')
        || file_name.contains('\\')
        || file_name.contains("..")
        || !file_name.ends_with(".zip")
    {
        return Err(CoreError::message(format!(
            "Invalid backup name: {file_name}"
        )));
    }
    Ok(backups_dir(server_dir).join(file_name))
}

pub fn delete_backup(server_dir: &Path, file_name: &str) -> Result<(), CoreError> {
    let ruta = ruta_segura_de_backup(server_dir, file_name)?;
    if !ruta.is_file() {
        return Err(CoreError::message(format!(
            "That backup does not exist: {file_name}"
        )));
    }
    if lock_of(&ruta).exists() {
        return Err(CoreError::message(
            "That backup is locked. Unlock it before deleting it.".to_string(),
        ));
    }
    std::fs::remove_file(&ruta)
        .map_err(|err| CoreError::message(format!("Could not delete the backup: {err}")))
}

fn lock_of(backup: &Path) -> PathBuf {
    let mut name = backup.as_os_str().to_owned();
    name.push(LOCK);
    PathBuf::from(name)
}

/// A locked backup cannot be deleted until it is unlocked.
pub fn lock_backup(server_dir: &Path, file_name: &str, locked: bool) -> Result<(), CoreError> {
    let backup = ruta_segura_de_backup(server_dir, file_name)?;
    if !backup.is_file() {
        return Err(CoreError::message(format!(
            "That backup does not exist: {file_name}"
        )));
    }
    let lock = lock_of(&backup);
    let done = if locked {
        std::fs::write(lock, "")
    } else if lock.exists() {
        std::fs::remove_file(lock)
    } else {
        Ok(())
    };
    done.map_err(|err| CoreError::message(format!("Could not lock or unlock the backup: {err}")))
}

/// Puts `extracted` in place of the server (already moved to `old_dir`) and
/// moves the kept folders into it. On failure everything goes back.
fn swap_in(extracted: &Path, old_dir: &Path, server_dir: &Path) -> std::io::Result<()> {
    let mut moved: Vec<&str> = Vec::new();
    let result = (|| {
        for name in KEPT_ON_RESTORE {
            let source = old_dir.join(name);
            if source.is_dir() {
                let target = extracted.join(name);
                if target.exists() {
                    std::fs::remove_dir_all(&target)?;
                }
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::rename(&source, &target)?;
                moved.push(name);
            }
        }
        std::fs::rename(extracted, server_dir)
    })();
    if result.is_err() {
        for name in moved {
            let _ = std::fs::rename(extracted.join(name), old_dir.join(name));
        }
        let _ = std::fs::rename(old_dir, server_dir);
    }
    result
}

/// Restores a backup by swapping folders. Every existing backup is carried
/// over; if that is not possible, the server goes back to how it was. Returns
/// the folder with the previous state, for the caller to dispose of.
pub fn restore_backup(server_dir: &Path, file_name: &str) -> Result<PathBuf, CoreError> {
    let zip_path = ruta_segura_de_backup(server_dir, file_name)?;
    if !zip_path.is_file() {
        return Err(CoreError::message(format!(
            "That backup does not exist: {file_name}"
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
    let stamp = stamp_of(epoch_now());
    let tmp_extract = parent.join(format!(".{dir_name}-restore-{stamp}"));
    let old_dir = parent.join(format!(".{dir_name}-old-{stamp}"));

    let resultado = (|| -> Result<(), CoreError> {
        let _ = std::fs::remove_dir_all(&tmp_extract);
        std::fs::create_dir_all(&tmp_extract).map_err(|err| {
            CoreError::message(format!("Could not prepare the restore folder: {err}"))
        })?;
        downloads::unzip_to(&zip_path, &tmp_extract)?;
        std::fs::rename(server_dir, &old_dir)
            .map_err(|err| CoreError::message(format!("Could not prepare the restore: {err}")))?;
        if let Err(err) = swap_in(&tmp_extract, &old_dir, server_dir) {
            return Err(CoreError::message(format!(
                "The restore could not be completed: {err}"
            )));
        }
        Ok(())
    })();
    if resultado.is_err() {
        let _ = std::fs::remove_dir_all(&tmp_extract);
    }
    resultado.map(|()| old_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_running_bedrock_world_is_copied_up_to_where_it_is_good() {
        let dir = std::env::temp_dir().join(format!("fogat-sizes-{}", std::process::id()));
        let db = dir.join("worlds/Mi mundo/db");
        std::fs::create_dir_all(&db).unwrap();
        for name in ["CURRENT", "1.log", "2.log"] {
            std::fs::write(db.join(name), "0123456789").unwrap();
        }
        std::fs::write(dir.join("worlds/Mi mundo/world_behavior_packs.json"), "[]").unwrap();
        let sizes = crate::bds::sizes_in("Mi mundo/db/CURRENT:10, Mi mundo/db/1.log:4");
        let made = create_backup_of(&dir, "manual", &sizes, &mut |_| {}).unwrap();
        let out = dir.join("out");
        crate::downloads::unzip_to(&backups_dir(&dir).join(made.file_name), &out).unwrap();
        let world = out.join("worlds/Mi mundo");
        assert_eq!(std::fs::read(world.join("db/1.log")).unwrap(), b"0123");
        assert!(!world.join("db/2.log").exists());
        assert!(world.join("world_behavior_packs.json").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
    use std::time::{SystemTime, UNIX_EPOCH};

    fn server_temporal(label: &str) -> PathBuf {
        let unique = format!(
            "fogat-backups-test-{}-{}-{}",
            std::process::id(),
            label,
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let dir = std::env::temp_dir().join(unique);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("world")).unwrap();
        std::fs::create_dir_all(dir.join("logs")).unwrap();
        std::fs::write(dir.join("server.properties"), "motd=before\n").unwrap();
        std::fs::write(dir.join("world/level.dat"), "world-bytes").unwrap();
        std::fs::write(dir.join("logs/latest.log"), "log").unwrap();
        dir
    }

    #[test]
    fn create_list_and_restore() {
        let dir = server_temporal("restore");
        let created = create_backup(&dir, "manual", &mut |_| {}).unwrap();
        assert!(backups_dir(&dir).join(&created.file_name).is_file());
        assert!(created.size_bytes > 0);
        let list = list_backups(&dir).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].kind, "manual");
        // Break things, then restore in one step.
        std::fs::write(dir.join("server.properties"), "motd=broken\n").unwrap();
        std::fs::remove_file(dir.join("world/level.dat")).unwrap();
        let old = restore_backup(&dir, &created.file_name).unwrap();
        // What was there is not lost: the caller decides.
        assert_eq!(
            std::fs::read_to_string(old.join("server.properties")).unwrap(),
            "motd=broken\n"
        );
        std::fs::remove_dir_all(&old).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("server.properties")).unwrap(),
            "motd=before\n"
        );
        assert!(dir.join("world/level.dat").is_file());
        let after = list_backups(&dir).unwrap();
        assert!(after.iter().any(|b| b.file_name == created.file_name));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restoring_keeps_every_backup() {
        let dir = server_temporal("history");
        let names: Vec<String> = (0..3)
            .map(|_| {
                create_backup(&dir, "manual", &mut |_| {})
                    .unwrap()
                    .file_name
            })
            .collect();
        let old = restore_backup(&dir, &names[1]).unwrap();
        std::fs::remove_dir_all(&old).unwrap();
        let after: Vec<String> = list_backups(&dir)
            .unwrap()
            .into_iter()
            .map(|b| b.file_name)
            .collect();
        assert_eq!(after.len(), 3, "{after:?}");
        assert!(names.iter().all(|n| after.contains(n)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_backup_leaves_the_server_untouched() {
        let dir = server_temporal("damaged");
        create_backup(&dir, "manual", &mut |_| {}).unwrap();
        let bad = "backup-20260101-000000-manual.zip";
        std::fs::write(backups_dir(&dir).join(bad), "not a zip").unwrap();
        assert!(restore_backup(&dir, bad).is_err());
        assert_eq!(
            std::fs::read_to_string(dir.join("world/level.dat")).unwrap(),
            "world-bytes"
        );
        assert_eq!(list_backups(&dir).unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_drops_automatic_backups_first() {
        let dir = server_temporal("prune-kind");
        let carpeta = backups_dir(&dir);
        std::fs::create_dir_all(&carpeta).unwrap();
        for name in [
            "backup-20260101-000000-manual.zip",
            "backup-20260102-000000-auto.zip",
            "backup-20260103-000000-version.zip",
        ] {
            std::fs::write(carpeta.join(name), vec![7u8; 500_000]).unwrap();
        }
        prune_backups(&dir, 1).unwrap();
        let left: Vec<String> = list_backups(&dir)
            .unwrap()
            .into_iter()
            .map(|b| b.file_name)
            .collect();
        assert_eq!(
            left,
            [
                "backup-20260103-000000-version.zip",
                "backup-20260101-000000-manual.zip"
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_keeps_the_newest_and_the_persons_own() {
        let dir = server_temporal("prune");
        let carpeta = backups_dir(&dir);
        std::fs::create_dir_all(&carpeta).unwrap();
        for (nombre, bytes) in [
            ("backup-20260101-000000-manual.zip", 600_000),
            ("backup-20260102-000000-manual.zip", 600_000),
            ("backup-20260103-000000-scheduled.zip", 600_000),
            ("backup-20260104-000000-content.zip", 600_000),
        ] {
            let mut f = std::fs::File::create(carpeta.join(nombre)).unwrap();
            f.write_all(&vec![7u8; bytes]).unwrap();
        }
        // Over a 1 MB limit even without the scheduled one, which is the only one to go.
        prune_backups(&dir, 1).unwrap();
        let kinds: Vec<String> = list_backups(&dir)
            .unwrap()
            .into_iter()
            .map(|b| b.kind)
            .collect();
        assert_eq!(kinds, ["content", "manual", "manual"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn changes_in_a_row_share_one_backup() {
        let dir = server_temporal("shared");
        assert!(!is_covered(&dir));
        create_backup(&dir, "content", &mut |_| {}).unwrap();
        assert!(is_covered(&dir));
        // The server ran afterwards: its world is no longer the one saved.
        let log = std::fs::File::create(dir.join("logs/latest.log")).unwrap();
        log.set_modified(SystemTime::now() + Duration::from_secs(5))
            .unwrap();
        assert!(!is_covered(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_a_few_made_before_changes_are_kept() {
        let dir = server_temporal("prune-count");
        let folder = backups_dir(&dir);
        std::fs::create_dir_all(&folder).unwrap();
        for day in 1..=5 {
            std::fs::write(
                folder.join(format!("backup-2026010{day}-000000-content.zip")),
                "x",
            )
            .unwrap();
        }
        std::fs::write(folder.join("backup-20260101-000001-manual.zip"), "x").unwrap();
        std::fs::write(folder.join("backup-20260101-000002-scheduled.zip"), "x").unwrap();
        prune_backups(&dir, 1024).unwrap();
        let left = list_backups(&dir).unwrap();
        assert_eq!(left.iter().filter(|b| b.kind == "content").count(), 3);
        assert_eq!(left.len(), 5);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn jars_are_stored_and_progress_reaches_the_end() {
        let dir = server_temporal("stored");
        std::fs::write(dir.join("server.jar"), vec![0u8; 400_000]).unwrap();
        let mut messages = Vec::new();
        let made = create_backup(&dir, "manual", &mut |m| messages.push(m)).unwrap();
        assert!(made.size_bytes > 400_000);
        assert_eq!(messages.last().unwrap(), "Making a backup… 100%");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
