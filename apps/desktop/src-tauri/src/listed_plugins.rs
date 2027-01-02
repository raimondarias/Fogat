//! What the interface needs of the plugins of Altay and Endstone servers,
//! besides what it shares with the mods and plugins of the others.

use super::*;
use fogat_core::bedrock_plugins::{self as plugins, Listed};

/// The plugins there are for a server.
#[tauri::command]
pub async fn listed_plugins(app: AppHandle, server_id: i64) -> Result<Vec<Listed>, String> {
    blocking(app, move |state| {
        let kind = record_of(state, server_id)?.kind;
        plugins::catalogue(&kind).map_err(report)
    })
    .await
}

/// Opens the page of a plugin of those lists, where its code is.
#[tauri::command]
pub async fn open_listed_plugin(app: AppHandle, project_id: String) -> Result<(), String> {
    let page = blocking(app, move |_| plugins::page(&project_id).map_err(report)).await?;
    open_in_system(page)
}

pub async fn install(
    app: &AppHandle,
    state: &AppState,
    server_id: i64,
    project_id: String,
) -> Result<Vec<String>, String> {
    let kind = record_of(state, server_id)?.kind;
    let dir = server_dir(state, server_id)?;
    let installed = with_db(state, |db| db.list_installed_mods(server_id))?;
    metrics::require_room(app, server_id, Vec::new()).await?;
    let mut progress = progress_for(app.clone(), server_id);
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        plugins::install(&dir, &kind, &project_id, &installed, &mut progress)
    })
    .await
    .map_err(report)?
    .map_err(report)?;
    with_db(state, |db| {
        db.record_install(server_id, &outcome.files, &outcome.replaced)
    })?;
    Ok(outcome.files.into_iter().map(|f| f.file_name).collect())
}

/// What the list has newer than what the server has turned on.
pub fn updates(state: &AppState, server_id: i64, kind: &str) -> Result<Vec<ModUpdate>, String> {
    let dir = server_dir(state, server_id)?;
    let mut rows = with_db(state, |db| db.list_installed_mods(server_id))?;
    rows.retain(|row| {
        row.project_id.is_some()
            && content::is_enabled(&row.file_name)
            && installed_file_path(&dir, &row.file_name).is_ok()
    });
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let list = plugins::catalogue(kind).map_err(report)?;
    Ok(rows
        .iter()
        .filter_map(|row| {
            Some(ModUpdate {
                file_name: row.file_name.clone(),
                version_number: plugins::newer(&list, row)?,
            })
        })
        .collect())
}

/// Icons of the ones that are installed; without a connection, none.
pub fn icons(project_ids: &[String]) -> HashMap<String, String> {
    let kinds: HashSet<&str> = project_ids
        .iter()
        .filter_map(|id| plugins::list_of(id))
        .collect();
    kinds
        .into_iter()
        .flat_map(|kind| plugins::catalogue(kind).unwrap_or_default())
        .filter(|one| project_ids.contains(&one.project_id))
        .filter_map(|one| Some((one.project_id, one.icon_url?)))
        .collect()
}
