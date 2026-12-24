use fogat_core::downloads;
use fogat_core::import as importer;
use fogat_core::java;
use fogat_core::mcjars;
use fogat_core::players::{self, PlayerList};
use fogat_core::processes::ProcessManager;
use fogat_core::properties;
use fogat_core::system;
use fogat_core::{Database, NewServer, ServerRecord, Settings};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

struct AppState {
    db: Mutex<Database>,
    processes: ProcessManager,
    app_data: PathBuf,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ConsoleEvent {
    server_id: i64,
    line: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallEvent {
    server_id: i64,
    message: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JavaInfo {
    major: i64,
    configured_path: Option<String>,
    resolved_path: Option<String>,
    managed: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JavaInstallEvent {
    major: i64,
    message: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ServerState {
    installed: bool,
    eula: Option<bool>,
    running: bool,
    dir_path: String,
    jar_name: Option<String>,
}

fn with_db<T>(
    state: &AppState,
    f: impl FnOnce(&Database) -> Result<T, fogat_core::CoreError>,
) -> Result<T, String> {
    let db = state
        .db
        .lock()
        .map_err(|_| "Data is locked; try again.".to_string())?;
    f(&db).map_err(|err| err.to_string())
}

fn record_of(state: &AppState, id: i64) -> Result<ServerRecord, String> {
    with_db(state, |db| db.server_by_id(id))?
        .ok_or_else(|| "That server was not found.".to_string())
}

fn dir_of(record: &ServerRecord, settings: &Settings) -> PathBuf {
    if record.dir_path.is_empty() {
        PathBuf::from(&settings.servers_dir).join(format!("server-{}", record.id))
    } else {
        PathBuf::from(&record.dir_path)
    }
}

fn list_of(text: &str) -> Result<PlayerList, String> {
    match text {
        "whitelist" => Ok(PlayerList::Whitelist),
        "ops" => Ok(PlayerList::Ops),
        "bannedPlayers" => Ok(PlayerList::BannedPlayers),
        "bannedIps" => Ok(PlayerList::BannedIps),
        other => Err(format!("Invalid list: {other}")),
    }
}

#[tauri::command]
fn list_servers(state: State<'_, AppState>) -> Result<Vec<ServerRecord>, String> {
    with_db(&state, |db| db.list_servers())
}

#[tauri::command]
fn create_server(state: State<'_, AppState>, input: NewServer) -> Result<ServerRecord, String> {
    with_db(&state, |db| db.create_server(&input))
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    with_db(&state, |db| db.get_settings())
}

#[tauri::command]
fn save_settings(state: State<'_, AppState>, settings: Settings) -> Result<Settings, String> {
    with_db(&state, |db| db.save_settings(&settings))
}

#[tauri::command]
async fn list_versions(state: State<'_, AppState>, kind: String) -> Result<Vec<String>, String> {
    let _ = &state;
    tauri::async_runtime::spawn_blocking(move || {
        mcjars::list_versions(&kind).map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
fn ram_suggestion() -> Option<u64> {
    system::total_memory_mb().map(system::suggested_ram_mb)
}

/// Java versions Fogat can install (like Orbiont's manager), in addition
/// to the one each server installs automatically for its Minecraft version.
const JAVA_MAJORS: [i64; 4] = [25, 21, 17, 8];

fn jdk_root(bin: &Path) -> PathBuf {
    bin.parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| bin.to_path_buf())
}

fn configured_java(state: &AppState, major: i64) -> Option<PathBuf> {
    with_db(state, |db| db.get_java_path(major)).ok().flatten()
}

fn java_info(state: &AppState, major: i64) -> JavaInfo {
    let managed_base = state.app_data.join("jdks");
    let configured = configured_java(state, major);
    let bin = java::find_java(major, &managed_base, configured.as_deref());
    let managed = bin
        .as_ref()
        .map(|p| jdk_root(p).starts_with(&managed_base))
        .unwrap_or(false);
    JavaInfo {
        major,
        configured_path: configured.map(|p| p.to_string_lossy().to_string()),
        resolved_path: bin.map(|p| jdk_root(&p).to_string_lossy().to_string()),
        managed,
    }
}

fn check_java_major(major: i64) -> Result<(), String> {
    if JAVA_MAJORS.contains(&major) {
        Ok(())
    } else {
        Err(format!("Unsupported Java version: {major}"))
    }
}

#[tauri::command]
fn list_javas(state: State<'_, AppState>) -> Vec<JavaInfo> {
    JAVA_MAJORS
        .iter()
        .map(|major| java_info(&state, *major))
        .collect()
}

#[tauri::command]
async fn install_java(
    app: AppHandle,
    state: State<'_, AppState>,
    major: i64,
) -> Result<JavaInfo, String> {
    check_java_major(major)?;
    let managed_base = state.app_data.join("jdks");
    let managed_base_for_install = managed_base.clone();
    let configured = configured_java(&state, major);
    let handle = app.clone();
    let bin = tauri::async_runtime::spawn_blocking(move || {
        let mut progress = |message_text: String| {
            let _ = handle.emit(
                "java-install-progress",
                JavaInstallEvent {
                    major,
                    message: message_text,
                },
            );
        };
        java::ensure_java(
            major,
            &managed_base_for_install,
            configured.as_deref(),
            &mut progress,
        )
        .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())??;
    if bin.starts_with(&managed_base) {
        let root = jdk_root(&bin);
        let _ = with_db(&state, |db| db.set_java_path(major, Some(&root)));
    }
    Ok(java_info(&state, major))
}

#[tauri::command]
fn detect_java(state: State<'_, AppState>, major: i64) -> Result<JavaInfo, String> {
    check_java_major(major)?;
    let managed_base = state.app_data.join("jdks");
    let configured = configured_java(&state, major);
    let bin = java::find_java(major, &managed_base, configured.as_deref())
        .ok_or_else(|| format!("No Java {major} was found on this PC."))?;
    let root = jdk_root(&bin);
    with_db(&state, |db| db.set_java_path(major, Some(&root)))?;
    Ok(java_info(&state, major))
}

#[tauri::command]
fn set_java_path(
    state: State<'_, AppState>,
    major: i64,
    path: Option<String>,
) -> Result<JavaInfo, String> {
    check_java_major(major)?;
    let trimmed = path.unwrap_or_default();
    let trimmed = trimmed.trim();
    if trimmed.is_empty() {
        with_db(&state, |db| db.set_java_path(major, None))?;
    } else {
        with_db(&state, |db| {
            db.set_java_path(major, Some(Path::new(trimmed)))
        })?;
    }
    Ok(java_info(&state, major))
}

#[tauri::command]
fn get_server_state(state: State<'_, AppState>, server_id: i64) -> Result<ServerState, String> {
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    Ok(ServerState {
        installed: record.installed,
        eula: properties::eula_accepted(&dir),
        running: state.processes.is_running(server_id),
        dir_path: dir.to_string_lossy().to_string(),
        jar_name: record.jar_name.clone(),
    })
}

#[tauri::command]
async fn install_server(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
) -> Result<ServerRecord, String> {
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    let managed_base = state.app_data.join("jdks");
    let version_for_java = record.version.clone();
    let major = tauri::async_runtime::spawn_blocking(move || {
        mcjars::required_java(&version_for_java).map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())??;
    let configured = configured_java(&state, major);
    let managed_base_for_install = managed_base.clone();
    let dir_to_install = dir.clone();
    let handle = app.clone();
    let (jar_name, java_bin) =
        tauri::async_runtime::spawn_blocking(move || -> Result<(String, PathBuf), String> {
            let mut progress = |message_text: String| {
                let _ = handle.emit(
                    "server-install-progress",
                    InstallEvent {
                        server_id,
                        message: message_text,
                    },
                );
            };
            progress(format!(
                "Getting {} for Minecraft {} from mcjars.app…",
                record.kind, record.version
            ));
            let build = mcjars::latest_build(&record.kind, &record.version)
                .map_err(|err| err.to_string())?;
            let java_bin = java::ensure_java(
                major,
                &managed_base_for_install,
                configured.as_deref(),
                &mut progress,
            )
            .map_err(|err| err.to_string())?;
            downloads::ejecutar_pasos(&build.installation, &dir_to_install, &mut progress)
                .map_err(|err| err.to_string())?;
            let jar = importer::detect_jar(&dir_to_install)
                .ok_or_else(|| "Installation finished without finding server.jar.".to_string())?;
            if properties::eula_accepted(&dir_to_install).is_none() {
                let _ = properties::write_eula(&dir_to_install, false);
            }
            progress("Installation finished.".to_string());
            Ok((jar, java_bin))
        })
        .await
        .map_err(|err| err.to_string())??;
    if java_bin.starts_with(&managed_base) {
        let root = jdk_root(&java_bin);
        let _ = with_db(&state, |db| db.set_java_path(major, Some(&root)));
    }
    with_db(&state, |db| {
        db.mark_installed(server_id, &dir.to_string_lossy(), &jar_name, major)
    })
}

fn resolve_start(
    state: &AppState,
    record: &ServerRecord,
) -> Result<(PathBuf, PathBuf, PathBuf, i64), String> {
    let settings = with_db(state, |db| db.get_settings())?;
    let dir = dir_of(record, &settings);
    let jar_name = record
        .jar_name
        .clone()
        .unwrap_or_else(|| "server.jar".to_string());
    let jar = dir.join(&jar_name);
    let major = record
        .java_major
        .ok_or_else(|| "This server has no recorded Java version; install it again.".to_string())?;
    let configured = configured_java(state, major);
    let java_bin = java::find_java(major, &state.app_data.join("jdks"), configured.as_deref())
        .ok_or_else(|| {
            "No compatible Java was found on this PC; install the server again.".to_string()
        })?;
    Ok((dir, jar, java_bin, record.ram_mb))
}

#[tauri::command]
async fn start_server(state: State<'_, AppState>, server_id: i64) -> Result<(), String> {
    let record = record_of(&state, server_id)?;
    if !record.installed {
        return Err("Install the server first.".to_string());
    }
    let (dir, jar, java_bin, ram_mb) = resolve_start(&state, &record)?;
    let processes = state.processes.clone();
    tauri::async_runtime::spawn_blocking(move || {
        processes
            .start(server_id, &dir, &jar, &java_bin, ram_mb)
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
async fn stop_server(
    state: State<'_, AppState>,
    server_id: i64,
    force: bool,
) -> Result<bool, String> {
    let processes = state.processes.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if force {
            processes.kill(server_id)
        } else {
            processes.stop(server_id, Duration::from_secs(30))
        }
        .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
async fn restart_server(state: State<'_, AppState>, server_id: i64) -> Result<(), String> {
    let record = record_of(&state, server_id)?;
    let (dir, jar, java_bin, ram_mb) = resolve_start(&state, &record)?;
    let processes = state.processes.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let _ = processes.stop(server_id, Duration::from_secs(30));
        if processes.is_running(server_id) {
            return Err(
                "The server did not stop in time; use the force-stop button if you want to close it now."
                    .to_string(),
            );
        }
        processes
            .start(server_id, &dir, &jar, &java_bin, ram_mb)
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
fn send_console_command(
    state: State<'_, AppState>,
    server_id: i64,
    command: String,
) -> Result<(), String> {
    state
        .processes
        .send_command(server_id, &command)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn update_server_ram(
    state: State<'_, AppState>,
    server_id: i64,
    ram_mb: i64,
) -> Result<ServerRecord, String> {
    if state.processes.is_running(server_id) {
        return Err("Stop the server before changing its RAM.".to_string());
    }
    with_db(&state, |db| db.update_server_ram(server_id, ram_mb))
}

#[tauri::command]
fn open_server_dir(state: State<'_, AppState>, server_id: i64) -> Result<(), String> {
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    if !dir.is_dir() {
        return Err(format!(
            "The server folder does not exist yet: {}",
            dir.display()
        ));
    }
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(&dir)
        .spawn()
        .map_err(|err| format!("Could not open the folder: {err}"))?;
    Ok(())
}

#[tauri::command]
fn accept_eula(state: State<'_, AppState>, server_id: i64) -> Result<(), String> {
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    properties::write_eula(&dir, true).map_err(|err| err.to_string())
}

#[tauri::command]
fn get_properties(
    state: State<'_, AppState>,
    server_id: i64,
) -> Result<BTreeMap<String, String>, String> {
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    properties::read_properties(&dir).map_err(|err| err.to_string())
}

#[tauri::command]
fn save_properties(
    state: State<'_, AppState>,
    server_id: i64,
    properties_map: BTreeMap<String, String>,
) -> Result<(), String> {
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    properties::write_properties(&dir, &properties_map).map_err(|err| err.to_string())
}

#[tauri::command]
fn list_players(
    state: State<'_, AppState>,
    server_id: i64,
    list: String,
) -> Result<Vec<players::PlayerEntry>, String> {
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    players::leer(&dir, list_of(&list)?).map_err(|err| err.to_string())
}

#[tauri::command]
fn add_player(
    state: State<'_, AppState>,
    server_id: i64,
    list: String,
    name: String,
    reason: Option<String>,
) -> Result<Vec<players::PlayerEntry>, String> {
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    players::add(&dir, list_of(&list)?, &name, reason.as_deref()).map_err(|err| err.to_string())
}

#[tauri::command]
fn remove_player(
    state: State<'_, AppState>,
    server_id: i64,
    list: String,
    name: String,
) -> Result<Vec<players::PlayerEntry>, String> {
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    players::remove(&dir, list_of(&list)?, &name).map_err(|err| err.to_string())
}

#[tauri::command]
async fn import_server(
    state: State<'_, AppState>,
    input: NewServer,
    source_path: String,
) -> Result<ServerRecord, String> {
    let settings = with_db(&state, |db| db.get_settings())?;
    let base = PathBuf::from(&settings.servers_dir);
    let name = input.name.clone();
    let version_for_java = input.version.clone();
    let dest = tauri::async_runtime::spawn_blocking(move || {
        importer::import_folder(Path::new(&source_path), &base, &name)
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())??;
    let jar_name = importer::detect_jar(&dest);
    let java_major = mcjars::required_java(&version_for_java).ok();
    with_db(&state, |db| {
        db.register_imported(&input, &dest, jar_name.as_deref(), java_major)
    })
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&app_dir)?;
            let default_servers_dir = app_dir.join("servers").to_string_lossy().into_owned();
            let db = Database::open(&app_dir.join("fogat.db"), default_servers_dir)
                .map_err(|err| -> Box<dyn std::error::Error> { err.to_string().into() })?;
            let handle = app.app_handle().clone();
            let processes = ProcessManager::new(Arc::new(move |server_id, line| {
                let _ = handle.emit("server-console", ConsoleEvent { server_id, line });
            }));
            app.manage(AppState {
                db: Mutex::new(db),
                processes,
                app_data: app_dir,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_servers,
            create_server,
            get_settings,
            save_settings,
            get_server_state,
            list_versions,
            ram_suggestion,
            list_javas,
            install_java,
            detect_java,
            set_java_path,
            install_server,
            start_server,
            stop_server,
            restart_server,
            send_console_command,
            update_server_ram,
            open_server_dir,
            accept_eula,
            get_properties,
            save_properties,
            list_players,
            add_player,
            remove_player,
            import_server
        ])
        .build(tauri::generate_context!());

    let app = match app {
        Ok(app) => app,
        Err(err) => {
            eprintln!("Fogat failed to start: {err}");
            std::process::exit(1);
        }
    };

    app.run(|handle, event| {
        if let tauri::RunEvent::ExitRequested { .. } = event {
            // Closing the app must never corrupt a world: stop gracefully.
            if let Some(state) = handle.try_state::<AppState>() {
                state.processes.stop_all(Duration::from_secs(30));
            }
        }
    });
}
