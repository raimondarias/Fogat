//! Server backups: manual, automatic (before risky changes) and scheduled.
//! Each backup is a zip of the server folder in `backups/`, named
//! `backup-YYYYMMDD-HHMMSS-<kind>.zip` (kinds: manual, auto, scheduled).
//! Restoring first takes an automatic backup of the current state, so a
//! restore can itself be undone.

use crate::downloads;
use crate::CoreError;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const BACKUPS_DIR: &str = "backups";
const EXCLUDED_DIRS: &[&str] = &["backups", "logs", "cache", ".fogat-backups"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub file_name: String,
    pub kind: String,
    pub size_bytes: u64,
    pub created_at: String,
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
    match base.rsplit('-').next() {
        Some("auto") => "auto".to_string(),
        Some("scheduled") => "scheduled".to_string(),
        _ => "manual".to_string(),
    }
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
        if es_raiz && EXCLUDED_DIRS.contains(&nombre.to_string_lossy().as_ref()) {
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

pub fn create_backup(server_dir: &Path, kind: &str) -> Result<BackupInfo, CoreError> {
    if !server_dir.is_dir() {
        return Err(CoreError::message(format!(
            "The server folder does not exist: {}",
            server_dir.display()
        )));
    }
    let carpeta = backups_dir(server_dir);
    std::fs::create_dir_all(&carpeta)
        .map_err(|err| CoreError::message(format!("Could not create the backups folder: {err}")))?;
    let stamp = stamp_of(epoch_now());
    let file_name = format!("backup-{stamp}-{kind}.zip");
    let destino = carpeta.join(&file_name);
    let temporal = carpeta.join(format!("{file_name}.part"));

    let mut archivos: Vec<PathBuf> = Vec::new();
    collect_files(server_dir, server_dir, &mut archivos)?;
    archivos.sort();

    let resultado = (|| -> Result<(), CoreError> {
        let fichero = std::fs::File::create(&temporal)
            .map_err(|err| CoreError::message(format!("Could not write the backup: {err}")))?;
        let mut zip = zip::ZipWriter::new(fichero);
        let opciones = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for archivo in &archivos {
            let relativa = archivo.strip_prefix(server_dir).map_err(|_| {
                CoreError::message("A server file is outside its folder.".to_string())
            })?;
            let nombre_en_zip = relativa.to_string_lossy().replace('\\', "/");
            zip.start_file(nombre_en_zip, opciones).map_err(|err| {
                CoreError::message(format!("Could not write the backup zip: {err}"))
            })?;
            let mut entrada = std::fs::File::open(archivo).map_err(|err| {
                CoreError::message(format!("Could not read a server file: {err}"))
            })?;
            std::io::copy(&mut entrada, &mut zip)
                .map_err(|err| CoreError::message(format!("Could not write the backup: {err}")))?;
        }
        zip.finish()
            .map_err(|err| CoreError::message(format!("Could not finish the backup zip: {err}")))?;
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
                file_name: nombre,
            });
        }
    }
    backups.sort_by(|a, b| b.file_name.cmp(&a.file_name));
    Ok(backups)
}

/// Deletes the oldest backups until the total size fits the limit.
/// A limit of 0 (or negative) disables pruning. Always keeps the newest.
pub fn prune_backups(server_dir: &Path, limit_mb: i64) -> Result<(), CoreError> {
    if limit_mb <= 0 {
        return Ok(());
    }
    let limite = (limit_mb as u64).saturating_mul(1024 * 1024);
    let mut backups = list_backups(server_dir)?;
    let mut total: u64 = backups.iter().map(|b| b.size_bytes).sum();
    while total > limite && backups.len() > 1 {
        let viejo = backups.pop().ok_or_else(|| {
            CoreError::message("Could not read the backup list to prune.".to_string())
        })?;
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
    std::fs::remove_file(&ruta)
        .map_err(|err| CoreError::message(format!("Could not delete the backup: {err}")))
}

/// Restores a backup: first snapshots the current state as an automatic
/// backup (kept inside the restored folder), then swaps folders atomically.
pub fn restore_backup(server_dir: &Path, file_name: &str) -> Result<(), CoreError> {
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

    // Snapshot of the current state, preserved across the restore.
    let pre = create_backup(server_dir, "auto")?;
    let pre_path = backups_dir(server_dir).join(&pre.file_name);

    let resultado = (|| -> Result<(), CoreError> {
        let _ = std::fs::remove_dir_all(&tmp_extract);
        std::fs::create_dir_all(&tmp_extract).map_err(|err| {
            CoreError::message(format!("Could not prepare the restore folder: {err}"))
        })?;
        downloads::unzip_to(&zip_path, &tmp_extract)?;
        // The backup zip lives in backups/, which snapshots exclude; put the
        // pre-restore snapshot back into the extracted copy.
        let destino_pre = backups_dir(&tmp_extract).join(&pre.file_name);
        if let Some(parent) = destino_pre.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::copy(&pre_path, &destino_pre);
        let _ = std::fs::remove_dir_all(&old_dir);
        std::fs::rename(server_dir, &old_dir)
            .map_err(|err| CoreError::message(format!("Could not prepare the restore: {err}")))?;
        if let Err(err) = std::fs::rename(&tmp_extract, server_dir) {
            let _ = std::fs::rename(&old_dir, server_dir);
            return Err(CoreError::message(format!(
                "The restore could not be completed: {err}"
            )));
        }
        let _ = std::fs::remove_dir_all(&old_dir);
        Ok(())
    })();
    if resultado.is_err() {
        let _ = std::fs::remove_dir_all(&tmp_extract);
    }
    resultado
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;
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
        let created = create_backup(&dir, "manual").unwrap();
        assert!(backups_dir(&dir).join(&created.file_name).is_file());
        assert!(created.size_bytes > 0);
        let list = list_backups(&dir).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].kind, "manual");
        // Break things, then restore in one step.
        std::fs::write(dir.join("server.properties"), "motd=broken\n").unwrap();
        std::fs::remove_file(dir.join("world/level.dat")).unwrap();
        restore_backup(&dir, &created.file_name).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("server.properties")).unwrap(),
            "motd=before\n"
        );
        assert!(dir.join("world/level.dat").is_file());
        // The pre-restore automatic snapshot survived inside the restored folder.
        let after = list_backups(&dir).unwrap();
        assert!(after.iter().any(|b| b.kind == "auto"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prune_keeps_the_newest() {
        let dir = server_temporal("prune");
        let carpeta = backups_dir(&dir);
        std::fs::create_dir_all(&carpeta).unwrap();
        for (nombre, bytes) in [
            ("backup-20260101-000000-manual.zip", 600_000),
            ("backup-20260102-000000-manual.zip", 600_000),
        ] {
            let mut f = std::fs::File::create(carpeta.join(nombre)).unwrap();
            f.write_all(&vec![7u8; bytes]).unwrap();
        }
        // 1.2 MB total; a 1 MB limit must drop the oldest, keep the newest.
        prune_backups(&dir, 1).unwrap();
        let remaining = list_backups(&dir).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].file_name, "backup-20260102-000000-manual.zip");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
