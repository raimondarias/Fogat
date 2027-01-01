//! Add-ons of Mojang's Bedrock server, and whether it works on this PC.

use super::*;
use catalog_content::{addon_row, AddonView};
use fogat_core::addons;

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
pub async fn list_addons(app: AppHandle, server_id: i64) -> Result<Vec<AddonView>, String> {
    blocking(app, move |state| {
        let (dir, world) = place_of(state, server_id)?;
        let packs = addons::list(&dir, &world).map_err(report)?;
        catalog_content::with_projects(state, server_id, packs)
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
    let _guard = reserve(&state, server_id)?;
    let (dir, world) = place_of(&state, server_id)?;
    let sources = paths.iter().map(PathBuf::from).collect();
    metrics::require_room(&app, server_id, sources).await?;
    blocking(app, move |state| {
        let mut added = 0;
        for path in paths {
            let packs = addons::add(&dir, &world, Path::new(&path)).map_err(report)?;
            added += packs.len();
            for pack in packs {
                // One that replaces another is no longer the one of its project.
                with_db(state, |db| {
                    db.delete_installed_mod(server_id, &addon_row(&pack.id))
                })?;
            }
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
    let _guard = reserve(&state, server_id)?;
    let (dir, world) = place_of(&state, server_id)?;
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
    let _guard = reserve(&state, server_id)?;
    let (dir, world) = place_of(&state, server_id)?;
    blocking(app, move |state| {
        let folder = addons::forget(&dir, &world, &id).map_err(report)?;
        throw_away(&dir, &folder)?;
        with_db(state, |db| {
            db.delete_installed_mod(server_id, &addon_row(&id))
        })
    })
    .await
}
