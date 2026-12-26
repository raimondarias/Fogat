//! The switch that lets Bedrock players into a Java server.

use super::*;

/// Remembers that Fogat turned secure profiles off, to put them back.
fn profile_key(server_id: i64) -> String {
    format!("bedrock_profile_{server_id}")
}

pub fn forget(state: &AppState, server_id: i64) {
    let _ = with_db(state, |db| db.set_meta(&profile_key(server_id), ""));
}

const SECURE_PROFILE: &str = "enforce-secure-profile";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BedrockStatus {
    enabled: bool,
    port: Option<u16>,
    /// Why this server cannot have Bedrock players.
    problem: Option<String>,
}

#[tauri::command(async)]
pub fn bedrock_status(state: State<'_, AppState>, server_id: i64) -> Result<BedrockStatus, String> {
    let record = record_of(&state, server_id)?;
    let dir = dir_of(&record, &with_db(&state, |db| db.get_settings())?);
    Ok(BedrockStatus {
        enabled: geyser::is_enabled(&dir),
        port: geyser::bedrock_port(&dir),
        problem: geyser::problem(&record.kind, &record.version),
    })
}

/// Asks whether there is something newer than what the server has.
#[tauri::command]
pub async fn bedrock_has_update(app: AppHandle, server_id: i64) -> Result<bool, String> {
    blocking(app, move |state| {
        let record = record_of(state, server_id)?;
        let dir = dir_of(&record, &with_db(state, |db| db.get_settings())?);
        geyser::has_update(&dir, &record.kind, &record.version).map_err(report)
    })
    .await
}

/// Installs Geyser and Floodgate, or updates them if they were there.
#[tauri::command]
pub async fn bedrock_enable(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
) -> Result<(), String> {
    require_stopped(&state, server_id)?;
    let _guard = reserve(&state, server_id)?;
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    if let Some(problem) = geyser::problem(&record.kind, &record.version) {
        return Err(problem);
    }
    let mut progress = progress_for(app.clone(), server_id);
    blocking(app, move |state| {
        // Updating what is there needs no room.
        if !geyser::is_enabled(&dir) {
            metrics::require_storage(state, server_id, 0)?;
        }
        let servers = with_db(state, |db| db.list_servers())?;
        let mut taken = Vec::new();
        for server in &servers {
            let other = dir_of(server, &settings);
            taken.push(properties::server_port(&other));
            if server.id != server_id {
                taken.extend(geyser::bedrock_port(&other));
            }
        }
        let mut installed = with_db(state, |db| db.list_installed_mods(server_id))?;
        installed.retain(|row| !row.file_name.starts_with(DATAPACK_ROW));
        geyser::enable(
            &dir,
            &record.kind,
            &record.version,
            installed,
            &taken,
            &mut progress,
            &mut |done| {
                with_db(state, |db| {
                    db.record_install(server_id, &done.files, &done.replaced)
                })
                .map_err(fogat_core::CoreError::message)
            },
        )
        .map_err(report)?;
        // Bedrock cannot sign its messages, so its players could not chat.
        let mut properties = properties::read_properties(&dir).map_err(report)?;
        if properties.get(SECURE_PROFILE).map(String::as_str) != Some("false") {
            properties.insert(SECURE_PROFILE.into(), "false".into());
            properties::write_properties(&dir, &properties).map_err(report)?;
            with_db(state, |db| db.set_meta(&profile_key(server_id), "1"))?;
        }
        Ok(())
    })
    .await
}

#[tauri::command(async)]
pub fn bedrock_disable(state: State<'_, AppState>, server_id: i64) -> Result<(), String> {
    require_stopped(&state, server_id)?;
    let _guard = reserve(&state, server_id)?;
    let record = record_of(&state, server_id)?;
    let dir = dir_of(&record, &with_db(&state, |db| db.get_settings())?);
    let renamed = geyser::disable(&dir, &record.kind).map_err(report)?;
    let known = with_db(&state, |db| db.list_installed_mods(server_id))?;
    for (old, new) in renamed {
        if let Some(mut row) = known.iter().find(|row| row.file_name == old).cloned() {
            row.file_name = new;
            with_db(&state, |db| db.record_install(server_id, &[row], &[old]))?;
        }
    }
    let changed = with_db(&state, |db| db.get_meta(&profile_key(server_id)))?;
    if changed.as_deref() == Some("1") {
        let mut properties = properties::read_properties(&dir).map_err(report)?;
        properties.insert(SECURE_PROFILE.into(), "true".into());
        properties::write_properties(&dir, &properties).map_err(report)?;
        with_db(&state, |db| db.set_meta(&profile_key(server_id), ""))?;
    }
    Ok(())
}
