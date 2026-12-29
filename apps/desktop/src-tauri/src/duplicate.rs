//! A second server with everything the first one has, except its history, its
//! public addresses and its ports.

use super::*;

#[tauri::command]
pub async fn duplicate_server(
    app: AppHandle,
    server_id: i64,
    name: String,
) -> Result<ServerRecord, String> {
    let handle = app.clone();
    blocking(app, move |state| {
        duplicate(handle, state, server_id, name.trim())
    })
    .await
}

fn duplicate(
    app: AppHandle,
    state: &AppState,
    server_id: i64,
    name: &str,
) -> Result<ServerRecord, String> {
    if name.is_empty() {
        return Err("The server name cannot be empty.".to_string());
    }
    let _guard = reserve(state, server_id)?;
    require_stopped(state, server_id)?;
    let record = record_of(state, server_id)?;
    if !record.installed {
        return Err("Install the server first.".to_string());
    }
    let settings = with_db(state, |db| db.get_settings())?;
    let dir = importer::duplicate_folder(
        &dir_of(&record, &settings),
        Path::new(&settings.servers_dir),
        name,
        &mut progress_for(app, server_id),
    )
    .map_err(report)?;
    let copy = register(state, &record, name, &dir, &settings);
    if copy.is_err() {
        // Fogat has just made this folder and nothing knows of it.
        let _ = std::fs::remove_dir_all(&dir);
    }
    copy
}

fn register(
    state: &AppState,
    record: &ServerRecord,
    name: &str,
    dir: &Path,
    settings: &Settings,
) -> Result<ServerRecord, String> {
    let used = with_db(state, |db| db.list_servers())?
        .iter()
        .filter(|other| other.installed)
        .flat_map(|other| importer::own_ports(&dir_of(other, settings)))
        .collect();
    importer::give_own_ports(dir, used).map_err(report)?;
    let input = NewServer {
        name: name.to_string(),
        kind: record.kind.clone(),
        version: record.version.clone(),
        ram_mb: record.ram_mb,
        variant: record.variant.clone(),
    };
    with_db(state, |db| {
        let copy =
            db.register_imported(&input, dir, record.jar_name.as_deref(), record.java_major)?;
        if let Err(err) = db.copy_server_setup(record.id, copy.id, backups::epoch_now()) {
            db.delete_server(copy.id)?;
            return Err(err);
        }
        Ok(copy)
    })
}
