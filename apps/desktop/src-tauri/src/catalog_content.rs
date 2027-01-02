//! Worlds, and the packs of Bedrock, from CurseForge.

use super::*;
use fogat_core::addons::{self, Addon};

/// What Fogat knows about the packs of Bedrock goes in the table of mods, next
/// to the datapacks: whoever leaves those out leaves these out too.
const ADDON_ROW: &str = "datapacks/@addons/";

pub fn addon_row(id: &str) -> String {
    format!("{ADDON_ROW}{id}")
}

/// Endings of the files that serve for each kind.
pub fn endings(kind: ContentKind, bedrock: bool) -> &'static [&'static str] {
    match (kind, bedrock) {
        (ContentKind::Mod | ContentKind::Plugin, _) => &[".jar"],
        (ContentKind::Modpack | ContentKind::Datapack, _) | (ContentKind::World, false) => {
            &[".zip"]
        }
        (ContentKind::World, true) => &[".mcworld", ".mctemplate", ".zip", ".mcaddon", ".mcpack"],
        (ContentKind::Addon | ContentKind::Texture, _) => &[".mcaddon", ".mcpack", ".zip"],
    }
}

/// The name of each kind in the catalog.
pub fn name_in_catalog(kind: ContentKind, plugins: bool, bedrock: bool) -> &'static str {
    match kind {
        ContentKind::Mod | ContentKind::Plugin if plugins => "plugin",
        ContentKind::Mod | ContentKind::Plugin => "mod",
        ContentKind::Modpack => "modpack",
        ContentKind::Datapack => "datapack",
        ContentKind::World if bedrock => "bedrock-world",
        ContentKind::World => "world",
        ContentKind::Addon => "bedrock-addon",
        ContentKind::Texture => "bedrock-texture",
    }
}

pub fn file_of(version: &modrinth::VersionInfo, endings: &[&str]) -> Option<modrinth::ModFile> {
    endings
        .iter()
        .find_map(|ending| version.file_ending_in(ending).ok())
        .cloned()
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonView {
    #[serde(flatten)]
    addon: Addon,
    project_id: Option<String>,
    /// What its project is called, when it came from one.
    project: Option<String>,
}

pub fn with_projects(
    state: &AppState,
    server_id: i64,
    packs: Vec<Addon>,
) -> Result<Vec<AddonView>, String> {
    let known = with_db(state, |db| db.list_installed_mods(server_id))?;
    Ok(packs
        .into_iter()
        .map(|addon| {
            let name = addon_row(&addon.id);
            let row = known.iter().find(|row| row.file_name == name);
            AddonView {
                project_id: row.and_then(|row| row.project_id.clone()),
                project: row.and_then(|row| row.title.clone()),
                addon,
            }
        })
        .collect())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogInstall {
    /// How many packs it brought.
    packs: usize,
    /// The name of the world in the server.
    world: Option<String>,
}

/// Leaves nothing of a download, however it ends.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Installs a file of CurseForge that is a world or packs of Bedrock. Some
/// maps have both: what decides is what the file has inside.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn install_from_curseforge(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    kind: ContentKind,
    project_id: String,
    version_id: String,
    title: String,
    activate: bool,
) -> Result<CatalogInstall, String> {
    let _guard = reserve(&state, server_id)?;
    let handle = app.clone();
    blocking(app, move |state| {
        let record = record_of(state, server_id)?;
        let dir = server_dir(state, server_id)?;
        let bedrock = bds::is_bedrock(&dir);
        let official = bds::program(&dir).is_some();
        if matches!(kind, ContentKind::Addon | ContentKind::Texture) && !official {
            return Err("This only works on Bedrock servers.".to_string());
        }
        let catalog = catalog()?;
        let version = catalog.file(&project_id, &version_id).map_err(report)?;
        let file = file_of(&version, endings(kind, bedrock))
            .ok_or_else(|| "This version has no file that a server can use.".to_string())?;
        metrics::require_storage(state, server_id, file.size)?;
        let folder = Folder(state.app_data.join("downloads").join(server_id.to_string()));
        // Its name may end up being the one of the world.
        let path = folder
            .0
            .join(files::check_new_name(&file.filename).map_err(report)?);
        let mut progress = progress_for(handle, server_id);
        progress(format!("Downloading {title}…"));
        let sha1 = file.hashes.sha1.as_deref();
        catalog
            .download(&file.url, &path, file.size, sha1, &mut progress)
            .map_err(report)?;
        if bedrock && !addons::has_world(&path) {
            let world = properties::level_name(&dir);
            let packs = addons::add(&dir, &world, &path).map_err(report)?;
            let rows: Vec<InstalledModRecord> = packs
                .iter()
                .map(|pack| InstalledModRecord {
                    file_name: addon_row(&pack.id),
                    project_id: Some(version.project_id.clone()),
                    version_id: Some(version.id.clone()),
                    title: Some(title.clone()),
                })
                .collect();
            with_db(state, |db| db.record_install(server_id, &rows, &[]))?;
            return Ok(CatalogInstall {
                packs: packs.len(),
                world: None,
            });
        }
        let name =
            worlds::install_world(&dir, &record.kind, &path, &mut progress).map_err(report)?;
        if activate {
            live::note_world(state, server_id, &dir);
            worlds::set_active(&dir, &name).map_err(report)?;
        }
        Ok(CatalogInstall {
            packs: 0,
            world: Some(name),
        })
    })
    .await
}
