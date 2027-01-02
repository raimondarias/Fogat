//! A second server with everything the first one has, except its history, its
//! public addresses and its ports.

use super::*;

#[tauri::command]
pub async fn duplicate_server(
    app: AppHandle,
    server_id: i64,
    name: String,
) -> Result<ServerRecord, String> {
    let state = app.state::<AppState>();
    let _guard = reserve(&state, server_id)?;
    let bedrock = bds::is_bedrock_kind(&record_of(&state, server_id)?.kind);
    let handle = app.clone();
    let work = blocking(app.clone(), move |state| {
        duplicate(handle, state, server_id, name.trim())
    });
    if bedrock {
        // It cannot be told to leave its files still as Java can.
        live::while_off(&app, &state, server_id, work).await
    } else {
        work.await
    }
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
    let record = record_of(state, server_id)?;
    if !record.installed {
        return Err("Install the server first.".to_string());
    }
    let settings = with_db(state, |db| db.get_settings())?;
    let mut progress = progress_for(app, server_id);
    let mut copy = || {
        importer::duplicate_folder(
            &dir_of(&record, &settings),
            Path::new(&settings.servers_dir),
            name,
            &mut progress,
        )
    };
    let dir = if state.processes.is_running(server_id) {
        let limit = Duration::from_secs(120);
        state.processes.with_saving_paused(server_id, limit, copy)
    } else {
        copy()
    }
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
