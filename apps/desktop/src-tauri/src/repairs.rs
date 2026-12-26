//! One button for each problem the console tells of: what would be done, and
//! doing it.

use super::*;
use fogat_core::repair::{self, Missing, Problem, Repair, Situation};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    /// The problem it is for.
    id: String,
    repair: Repair,
}

fn situation(state: &AppState, record: &ServerRecord) -> Result<Situation, String> {
    let settings = with_db(state, |db| db.get_settings())?;
    let startup = with_db(state, |db| db.startup(record.id))?;
    let recommended = record.java_major.unwrap_or_default();
    let free = fogat_core::system::free_memory_mb().map_or(0, |(free, _)| free as i64);
    // While it runs, its memory is not free but it would be its own.
    let own = state
        .processes
        .process_info(record.id)
        .and_then(|p| p.memory_limit_mb)
        .map_or(0, |mb| mb as i64);
    Ok(Situation {
        kind: record.kind.clone(),
        version: record.version.clone(),
        ram_mb: record.ram_mb,
        free_mb: free + own,
        java: startup.java_major.unwrap_or(recommended),
        recommended_java: recommended,
        own_options: !startup.java_args.trim().is_empty()
            || startup.preset == startup::Preset::Custom,
        ports_of_others: ports_of_others(state, record.id, &settings)?,
    })
}

#[tauri::command]
pub async fn find_repairs(
    app: AppHandle,
    server_id: i64,
    problems: Vec<Problem>,
) -> Result<Vec<Offer>, String> {
    blocking(app, move |state| {
        let record = record_of(state, server_id)?;
        let dir = server_dir(state, server_id)?;
        let now = situation(state, &record)?;
        Ok(problems
            .iter()
            .filter_map(|problem| {
                Some(Offer {
                    id: problem.id.clone(),
                    repair: repair::find(&dir, &now, problem)?,
                })
            })
            .collect())
    })
    .await
}

/// Stops the server if it is on, repairs it and starts it.
#[tauri::command]
pub async fn apply_repair(app: AppHandle, server_id: i64, repair: Repair) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = reserve(&state, server_id)?;
    let handle = app.clone();
    blocking(app.clone(), move |state| {
        if state.processes.is_running(server_id) {
            stop_politely(&state.processes, server_id)?;
        }
        apply(&handle, state, server_id, repair)
    })
    .await?;
    if let Ok(mut recoveries) = state.recoveries.lock() {
        recoveries.remove(&server_id);
    }
    let record = record_of(&state, server_id)?;
    launch(&app, &state, &record).await
}

fn apply(app: &AppHandle, state: &AppState, id: i64, repair: Repair) -> Result<(), String> {
    let record = record_of(state, id)?;
    let dir = server_dir(state, id)?;
    let mut startup = with_db(state, |db| db.startup(id))?;
    match repair {
        Repair::Port { port } => {
            let mut map = properties::read_properties(&dir).map_err(report)?;
            map.insert("server-port".into(), port.to_string());
            properties::write_properties(&dir, &map).map_err(report)
        }
        Repair::Java { major } => {
            check_java_major(major)?;
            let base = state.app_data.join("jdks");
            let configured = configured_java(state, major);
            let mut progress = progress_for(app.clone(), id);
            let bin = java::ensure_java(major, &base, configured.as_deref(), &mut progress)
                .map_err(report)?;
            if bin.starts_with(&base) {
                with_db(state, |db| db.set_java_path(major, Some(&jdk_root(&bin))))?;
            }
            startup.java_major = (record.java_major != Some(major)).then_some(major);
            with_db(state, |db| db.save_startup(id, record.ram_mb, &startup))
        }
        Repair::Memory { ram_mb } => with_db(state, |db| db.save_startup(id, ram_mb, &startup)),
        Repair::PlainStartup => {
            startup.preset = startup::Preset::None;
            startup.java_args.clear();
            with_db(state, |db| db.save_startup(id, record.ram_mb, &startup))
        }
        Repair::View { distance } => repair::set_view(&dir, distance).map_err(report),
        Repair::Disable { files } | Repair::Repeated { files } => {
            turn(state, id, &dir, &files, false)
        }
        Repair::Enable { files } => turn(state, id, &dir, &files, true),
        Repair::Update {
            file,
            project_id,
            title,
        } => {
            installed_file_path(&dir, &file)?;
            let mut installed = with_db(state, |db| db.list_installed_mods(id))?;
            installed
                .retain(|row| row.file_name != file && !row.file_name.starts_with(DATAPACK_ROW));
            // Known or not until now, the new one takes its place.
            installed.push(InstalledModRecord {
                file_name: file,
                project_id: Some(project_id.clone()),
                version_id: None,
                title: Some(title.clone()),
            });
            let version = newest_for(&record, &project_id)?;
            put(app, state, &record, &dir, &version, title, &installed)
        }
        Repair::Install { missing } => {
            for one in &missing {
                install_missing(app, state, &record, &dir, one)?;
            }
            Ok(())
        }
    }
}

fn turn(state: &AppState, id: i64, dir: &Path, files: &[String], on: bool) -> Result<(), String> {
    let known = with_db(state, |db| db.list_installed_mods(id))?;
    for old in files {
        let new = content::set_enabled(&installed_file_path(dir, old)?, on).map_err(report)?;
        if let Some(mut row) = known.iter().find(|row| row.file_name == *old).cloned() {
            row.file_name = new;
            with_db(state, |db| {
                db.record_install(id, &[row], std::slice::from_ref(old))
            })?;
        }
    }
    Ok(())
}

/// Checked in a place apart before it gets to the server: a project may share
/// the name of what is missing and be something else.
fn install_missing(
    app: &AppHandle,
    state: &AppState,
    record: &ServerRecord,
    dir: &Path,
    missing: &Missing,
) -> Result<(), String> {
    let mut progress = progress_for(app.clone(), record.id);
    let version = newest_for(record, &missing.project_id)?;
    let file = version.file_ending_in(".jar").map_err(report)?;
    let apart = modpacks_dir(state).join(format!("missing-{}.jar", record.id));
    fogat_core::downloads::download_file(
        &file.url,
        &apart,
        file.size,
        file.hashes.sha256.as_deref(),
        file.hashes.sha1.as_deref(),
        file.hashes.sha512.as_deref(),
        &mut progress,
    )
    .map_err(report)?;
    let right = repair::is_the_missing_one(&apart, missing);
    let _ = std::fs::remove_file(&apart);
    if !right {
        return Err(format!(
            "{} on Modrinth is not what was missing ({}). Look for it by hand.",
            missing.title, missing.id
        ));
    }
    let mut installed = with_db(state, |db| db.list_installed_mods(record.id))?;
    installed.retain(|row| !row.file_name.starts_with(DATAPACK_ROW));
    let title = missing.title.clone();
    put(app, state, record, dir, &version, title, &installed)
}

fn newest_for(record: &ServerRecord, project_id: &str) -> Result<modrinth::VersionInfo, String> {
    let (_, loaders) = modrinth::loaders_for_kind(&record.kind).map_err(report)?;
    modrinth::project_versions(project_id, &record.version, &loaders)
        .map_err(report)?
        .into_iter()
        .next()
        .ok_or_else(|| "No compatible version was found on Modrinth.".to_string())
}

fn put(
    app: &AppHandle,
    state: &AppState,
    record: &ServerRecord,
    dir: &Path,
    version: &modrinth::VersionInfo,
    title: String,
    installed: &[InstalledModRecord],
) -> Result<(), String> {
    require_room_for_new(state, record.id, version, ".jar", installed)?;
    let outcome = content::install_version(
        dir,
        &record.kind,
        version,
        &record.version,
        Some(title),
        installed,
        &mut progress_for(app.clone(), record.id),
    )
    .map_err(report)?;
    with_db(state, |db| {
        db.record_install(record.id, &outcome.files, &outcome.replaced)
    })
}
