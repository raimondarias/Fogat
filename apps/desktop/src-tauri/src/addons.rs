//! Add-ons of Mojang's Bedrock server, and whether it works on this PC.

use super::*;
use fogat_core::addons::{self, Addon};

/// Why this PC cannot run Mojang's Bedrock server, if it cannot.
#[tauri::command]
pub fn official_bedrock_problem() -> Option<&'static str> {
    bds::problem()
}

/// Folder and world of a Bedrock server.
fn place_of(state: &AppState, server_id: i64) -> Result<(PathBuf, String), String> {
    let dir = server_dir(state, server_id)?;
    let world = properties::level_name(&dir);
    Ok((dir, world))
}

#[tauri::command]
pub async fn list_addons(app: AppHandle, server_id: i64) -> Result<Vec<Addon>, String> {
    blocking(app, move |state| {
        let (dir, world) = place_of(state, server_id)?;
        addons::list(&dir, &world).map_err(report)
    })
    .await
}

/// Adds `.mcpack` and `.mcaddon` files and turns them on in the current world.
#[tauri::command]
pub async fn add_addons(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    paths: Vec<String>,
) -> Result<usize, String> {
    require_stopped(&state, server_id)?;
    let _guard = reserve(&state, server_id)?;
    let (dir, world) = place_of(&state, server_id)?;
    backup_before(&app, &state, server_id, &dir, "content").await?;
    blocking(app, move |_| {
        let mut added = 0;
        for path in paths {
            added += addons::add(&dir, &world, Path::new(&path))
                .map_err(report)?
                .len();
        }
        Ok(added)
    })
    .await
}

#[tauri::command]
pub async fn set_addon_active(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    id: String,
    active: bool,
) -> Result<(), String> {
    require_stopped(&state, server_id)?;
    let _guard = reserve(&state, server_id)?;
    let (dir, world) = place_of(&state, server_id)?;
    backup_before(&app, &state, server_id, &dir, "content").await?;
    blocking(app, move |_| {
        addons::set_active(&dir, &world, &id, active).map_err(report)
    })
    .await
}

#[tauri::command]
pub async fn remove_addon(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    id: String,
) -> Result<(), String> {
    require_stopped(&state, server_id)?;
    let _guard = reserve(&state, server_id)?;
    let (dir, world) = place_of(&state, server_id)?;
    backup_before(&app, &state, server_id, &dir, "content").await?;
    blocking(app, move |_| {
        let folder = addons::forget(&dir, &world, &id).map_err(report)?;
        move_to_trash(&folder)
    })
    .await
}
