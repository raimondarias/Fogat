//! What the interface needs of the plugins of Soulshale servers, besides what
//! it shares with the mods and plugins of the others.

use super::*;
use fogat_core::soulshale_plugins::{self as plugins, Listed, PluginType};

/// The list of soulshale.org.
#[tauri::command]
pub async fn soulshale_catalogue(app: AppHandle) -> Result<Vec<Listed>, String> {
    blocking(app, |_| plugins::catalogue().map_err(report)).await
}

/// Opens the page of a plugin of that list.
#[tauri::command]
pub async fn open_soulshale_plugin(app: AppHandle, project_id: String) -> Result<(), String> {
    let page = blocking(app, move |_| plugins::page(&project_id).map_err(report)).await?;
    open_in_system(page)
}

/// Whether the server loads the plugins it has.
#[tauri::command(async)]
pub fn soulshale_plugins_on(state: State<'_, AppState>, server_id: i64) -> Result<bool, String> {
    plugins::are_on(&server_dir(&state, server_id)?).map_err(report)
}

#[tauri::command(async)]
pub fn turn_on_soulshale_plugins(state: State<'_, AppState>, server_id: i64) -> Result<(), String> {
    let _guard = reserve(&state, server_id)?;
    plugins::turn_on(&server_dir(&state, server_id)?).map_err(report)
}

/// Installs a plugin of that list. `wanted` is its type, when it has several.
pub async fn install(
    app: &AppHandle,
    state: &AppState,
    server_id: i64,
    project_id: String,
    wanted: Option<String>,
) -> Result<Vec<String>, String> {
    if record_of(state, server_id)?.kind != soulshale::KIND {
        return Err("This plugin only works on Soulshale servers.".to_string());
    }
    let wanted = match wanted.as_deref() {
        None => None,
        Some("native") => Some(PluginType::Native),
        Some("wasm") => Some(PluginType::Wasm),
        Some(other) => return Err(format!("Invalid value: {other}")),
    };
    let dir = server_dir(state, server_id)?;
    let installed = with_db(state, |db| db.list_installed_mods(server_id))?;
    let project = Some(project_id.as_str());
    if !installed
        .iter()
        .any(|row| row.project_id.as_deref() == project)
    {
        metrics::require_room(app, server_id, Vec::new()).await?;
    }
    let mut progress = progress_for(app.clone(), server_id);
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        plugins::install(&dir, &project_id, wanted, &installed, &mut progress)
    })
    .await
    .map_err(report)?
    .map_err(report)?;
    with_db(state, |db| {
        db.record_install(server_id, &outcome.files, &outcome.replaced)
    })?;
    Ok(outcome.files.into_iter().map(|f| f.file_name).collect())
}

/// What the list has newer than these files.
pub fn updates(rows: &[InstalledModRecord]) -> Vec<ModUpdate> {
    let is_listed =
        |row: &&InstalledModRecord| row.project_id.as_deref().is_some_and(plugins::is_listed);
    if !rows.iter().any(|row| is_listed(&row)) {
        return Vec::new();
    }
    let list = plugins::catalogue().unwrap_or_default();
    rows.iter()
        .filter(is_listed)
        .filter_map(|row| {
            Some(ModUpdate {
                file_name: row.file_name.clone(),
                version_number: plugins::newer(&list, row)?,
            })
        })
        .collect()
}

/// Icons of installed content, from its list or from Modrinth. One of the two
/// not answering does not leave the other without them.
pub fn icons(project_ids: &[String]) -> Result<HashMap<String, String>, String> {
    let (listed, others): (Vec<String>, Vec<String>) = project_ids
        .iter()
        .cloned()
        .partition(|id| plugins::is_listed(id));
    let mut icons = HashMap::new();
    if !listed.is_empty() {
        icons.extend(
            plugins::catalogue()
                .unwrap_or_default()
                .into_iter()
                .filter(|one| listed.contains(&one.project_id))
                .filter_map(|one| Some((one.project_id, one.icon_url?))),
        );
    }
    let (own, others): (Vec<String>, Vec<String>) = others
        .into_iter()
        .partition(|id| bedrock_plugins::list_of(id).is_some());
    icons.extend(listed_plugins::icons(&own));
    let (curse, others): (Vec<String>, Vec<String>) = others
        .into_iter()
        .partition(|id| fogat_core::curseforge::is_curseforge(id));
    if !curse.is_empty() {
        match catalog().and_then(|catalog| catalog.icons(&curse).map_err(report)) {
            Ok(found) => icons.extend(found),
            Err(err) if icons.is_empty() && others.is_empty() => return Err(err),
            Err(_) => {}
        }
    }
    if !others.is_empty() {
        match modrinth::project_icons(&others) {
            Ok(found) => icons.extend(found),
            Err(err) if icons.is_empty() => return Err(report(err)),
            Err(_) => {}
        }
    }
    Ok(icons)
}
