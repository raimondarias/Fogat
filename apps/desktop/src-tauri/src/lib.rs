//! Fogat with its window. A phone runs the same, with another screen: see `phone`.
// What only the window of a computer asks for.
#![cfg_attr(mobile, allow(dead_code, unused_imports))]

use fogat_core::backups::{self, BackupInfo};
use fogat_core::content;
use fogat_core::curseforge::{self, Catalog};
use fogat_core::downloads;
use fogat_core::files;
use fogat_core::gamerules::{self, GameRules};
use fogat_core::geyser;
use fogat_core::horizon;
use fogat_core::import as importer;
use fogat_core::java;
use fogat_core::keeper;
use fogat_core::logs;
use fogat_core::mcjars;
use fogat_core::modrinth::{self, ContentKind, Filters, SearchPage};
use fogat_core::own_jar;
use fogat_core::players::{self, PlayerList};
use fogat_core::processes::{ConsoleLine, LiveStatus, Lost, ProcessManager};
use fogat_core::properties;
use fogat_core::schedules::{Action, Moment, Plan, Schedule};
use fogat_core::sleep::Sleepers;
use fogat_core::software;
use fogat_core::soulshale;
use fogat_core::startup::{self, Startup};
use fogat_core::system;
use fogat_core::trash as bin;
use fogat_core::usage::UsageMonitor;
use fogat_core::worlds;
use fogat_core::{altay, bds, bedrock_plugins, chorus, endstone};
use fogat_core::{Database, InstalledModRecord, NewServer, ServerRecord, Settings};
use fogat_protocol::keys;
use fogat_tunnel::xero::XeroTunnel;
use fogat_tunnel::{Claim, ClaimStatus, KeyStore, SystemKeyStore, TunnelInfo, TunnelManager};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

mod addons;
#[cfg(desktop)]
mod app_icon;
mod automation;
mod awake;
mod bedrock;
mod catalog_content;
#[cfg(desktop)]
mod closing;
mod diagnosis;
mod discord;
mod duplicate;
#[cfg(desktop)]
mod far;
mod guests;
mod hosting;
mod inviting;
mod listed_plugins;
mod live;
mod metrics;
mod network;
mod people;
#[cfg(mobile)]
pub mod phone;
mod public;
mod remote;
mod repairs;
#[cfg(desktop)]
mod shared;
mod sleeping;
mod soulshale_plugins;
mod trying;
#[cfg(desktop)]
mod updates;

struct AppState {
    db: Mutex<Database>,
    processes: ProcessManager,
    app_data: PathBuf,
    busy: Arc<Mutex<HashSet<i64>>>,
    tunnel: TunnelManager,
    /// Addresses under xero.lol, Fogat's own network.
    public: XeroTunnel,
    usage: UsageMonitor,
    metrics: metrics::Monitor,
    diagnosis: diagnosis::Desk,
    /// When each server was started again after closing by itself.
    recoveries: Mutex<HashMap<i64, Vec<i64>>>,
    /// Servers that are opening only to check their updates.
    trials: trying::Trials,
    closing: AtomicBool,
    /// Fogat is being replaced by its new version: the servers stay on.
    leaving: AtomicBool,
    sleepers: Sleepers,
    discord: discord::Discord,
    opened: live::Opened,
    /// Modpacks being downloaded, to cancel them.
    pack_downloads: Mutex<HashMap<i64, Arc<AtomicBool>>>,
}

/// Keeps a server reserved while one task works on its files. Released on drop.
struct BusyGuard {
    busy: Arc<Mutex<HashSet<i64>>>,
    server_id: i64,
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        if let Ok(mut busy) = self.busy.lock() {
            busy.remove(&self.server_id);
        }
    }
}

fn reserve(state: &AppState, server_id: i64) -> Result<BusyGuard, String> {
    if state.closing.load(Ordering::SeqCst) {
        return Err("Fogat is closing.".to_string());
    }
    let mut busy = state
        .busy
        .lock()
        .map_err(|_| "Data is locked; try again.".to_string())?;
    if !busy.insert(server_id) {
        return Err(
            "Another task is still running on this server. Wait for it to finish.".to_string(),
        );
    }
    Ok(BusyGuard {
        busy: Arc::clone(&state.busy),
        server_id,
    })
}

/// Error text for the interface, also kept in Fogat's log.
fn report(err: impl std::fmt::Display) -> String {
    let text = err.to_string();
    logs::error(&text);
    text
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ConsoleEvent {
    server_id: i64,
    line: ConsoleLine,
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
    id: i64,
    installed: bool,
    eula: Option<bool>,
    #[serde(flatten)]
    live: LiveStatus,
    /// Off until someone wants to come in.
    asleep: bool,
    busy: bool,
    /// Its updates are being checked, which can be cancelled.
    checking: bool,
    dir_path: String,
    port: u16,
    max_players: Option<u32>,
    whitelist: bool,
    tunnel_enabled: bool,
}

fn state_of(state: &AppState, record: &ServerRecord, settings: &Settings) -> ServerState {
    let dir = dir_of(record, settings);
    let map = properties::read_properties(&dir).unwrap_or_default();
    ServerState {
        id: record.id,
        installed: record.installed,
        eula: properties::eula_accepted(&dir),
        live: state.processes.status(record.id),
        asleep: state.sleepers.is_asleep(record.id),
        busy: state
            .busy
            .lock()
            .map(|b| b.contains(&record.id))
            .unwrap_or(false),
        checking: state.trials.is_on(record.id),
        dir_path: dir.to_string_lossy().to_string(),
        port: properties::server_port(&dir),
        max_players: map.get("max-players").and_then(|v| v.parse().ok()),
        whitelist: properties::whitelist_enabled(&dir),
        tunnel_enabled: tunnel_enabled(state, record.id),
    }
}

/// For commands that reach the Internet or read a lot of disk. The network
/// client is a blocking one: used straight from an async command it panics and
/// the interface waits for ever.
async fn blocking<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce(&AppState) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || work(&app.state::<AppState>()))
        .await
        .map_err(report)?
}

fn with_db<T>(
    state: &AppState,
    f: impl FnOnce(&Database) -> Result<T, fogat_core::CoreError>,
) -> Result<T, String> {
    let db = state
        .db
        .lock()
        .map_err(|_| "Data is locked; try again.".to_string())?;
    f(&db).map_err(report)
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

/// Remembers that the welcome tour was finished or skipped without having to
/// rewrite the whole settings object from the interface.
#[tauri::command]
fn set_welcome_tour(state: State<'_, AppState>, value: String) -> Result<Settings, String> {
    if !fogat_core::WELCOME_TOURS.contains(&value.as_str()) {
        return Err("That welcome tour state is not valid.".to_string());
    }
    with_db(&state, |db| {
        let mut settings = db.get_settings()?;
        settings.welcome_tour = value;
        db.save_settings(&settings)
    })
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<Settings, String> {
    let before = with_db(&state, |db| db.get_settings())?;
    let saved = with_db(&state, |db| db.save_settings(&settings))?;
    if saved.trash_days != before.trash_days {
        let app = app.clone();
        std::thread::spawn(move || {
            if let Some(state) = app.try_state::<AppState>() {
                automation::empty_old_trash(&state);
            }
        });
    }
    if saved.backups_limit_mb != before.backups_limit_mb {
        // Less space applies now; a lower count, when the next backup is made.
        let limits = backups::Limits {
            count: 0,
            ..saved.backup_limits()
        };
        std::thread::spawn(move || {
            if let Some(state) = app.try_state::<AppState>() {
                prune_every_server(&state, limits);
            }
        });
    }
    Ok(saved)
}

fn prune_every_server(state: &AppState, limits: backups::Limits) {
    let Ok(settings) = with_db(state, |db| db.get_settings()) else {
        return;
    };
    for record in with_db(state, |db| db.list_servers()).unwrap_or_default() {
        let Ok(_guard) = reserve(state, record.id) else {
            continue;
        };
        prune(&dir_of(&record, &settings), limits);
    }
}

fn versions_of(kind: &str, app_data: &Path) -> Result<Vec<String>, fogat_core::CoreError> {
    if kind == bds::KIND {
        return bds::versions();
    }
    if kind == endstone::KIND {
        return endstone::versions();
    }
    if kind == altay::KIND {
        return altay::versions();
    }
    if kind == chorus::KIND {
        return chorus::versions();
    }
    if kind == soulshale::KIND {
        return soulshale::versions();
    }
    if kind == horizon::KIND {
        return horizon::versions(&app_data.join("horizon"));
    }
    mcjars::list_versions(kind)
}

#[tauri::command]
async fn list_versions(state: State<'_, AppState>, kind: String) -> Result<Vec<String>, String> {
    let app_data = state.app_data.clone();
    tauri::async_runtime::spawn_blocking(move || versions_of(&kind, &app_data).map_err(report))
        .await
        .map_err(report)?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MemoryInfo {
    total_mb: u64,
    suggested_mb: u64,
    cpu_cores: usize,
}

#[tauri::command(async)]
fn memory_info() -> Option<MemoryInfo> {
    system::total_memory_mb().map(|total_mb| MemoryInfo {
        total_mb,
        suggested_mb: system::suggested_ram_mb(total_mb),
        cpu_cores: system::cpu_cores(),
    })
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

#[tauri::command(async)]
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
        .map_err(report)
    })
    .await
    .map_err(report)??;
    if bin.starts_with(&managed_base) {
        let root = jdk_root(&bin);
        let _ = with_db(&state, |db| db.set_java_path(major, Some(&root)));
    }
    Ok(java_info(&state, major))
}

#[tauri::command(async)]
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

#[tauri::command(async)]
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

#[tauri::command(async)]
fn get_server_state(state: State<'_, AppState>, server_id: i64) -> Result<ServerState, String> {
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    Ok(state_of(&state, &record, &settings))
}

#[tauri::command(async)]
fn list_server_states(state: State<'_, AppState>) -> Result<Vec<ServerState>, String> {
    let settings = with_db(&state, |db| db.get_settings())?;
    let servers = with_db(&state, |db| db.list_servers())?;
    Ok(servers
        .iter()
        .map(|record| state_of(&state, record, &settings))
        .collect())
}

#[tauri::command]
fn console_history(state: State<'_, AppState>, server_id: i64) -> Vec<ConsoleLine> {
    state.processes.history(server_id)
}

/// Address of this PC inside the home network.
#[tauri::command(async)]
fn local_address() -> Option<String> {
    fogat_core::system::local_address().map(|ip| ip.to_string())
}

#[tauri::command(async)]
fn rename_server(
    state: State<'_, AppState>,
    server_id: i64,
    name: String,
) -> Result<ServerRecord, String> {
    let renamed = with_db(&state, |db| db.rename_server(server_id, &name))?;
    // Busy or on, its folder gets the name the next time it starts.
    let Ok(_guard) = reserve(&state, server_id) else {
        return Ok(renamed);
    };
    if state.sleepers.is_asleep(server_id) {
        return Ok(renamed);
    }
    name_folder(&state, server_id);
    record_of(&state, server_id)
}

/// Calls the folder of a server like the server. It goes on with the name it
/// has if that is not possible. The caller has the server reserved.
fn name_folder(state: &AppState, server_id: i64) {
    if state.processes.is_running(server_id) || state.trials.is_on(server_id) {
        return;
    }
    let _ = with_db(state, |db| db.name_folder(server_id));
}

/// Removes a server from Fogat. Its folder (with its backups) goes to the
/// system's trash only when the person asks for it.
#[tauri::command(async)]
fn delete_server(
    state: State<'_, AppState>,
    server_id: i64,
    delete_files: bool,
) -> Result<(), String> {
    let _guard = reserve(&state, server_id)?;
    if state.processes.is_running(server_id) {
        stop_politely(&state.processes, server_id)?;
    }
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    if delete_files && dir.is_dir() {
        check_is_server(&state, &dir, &settings)?;
        move_to_trash(&dir)?;
    }
    public::forget(&state, server_id);
    inviting::forget(&state, server_id);
    bedrock::forget(&state, server_id);
    discord::forget(&state, server_id);
    with_db(&state, |db| db.delete_server(server_id))
}

/// Before emptying a folder: it could be one the person imported by mistake.
fn check_is_server(state: &AppState, dir: &Path, settings: &Settings) -> Result<(), String> {
    let holds_servers =
        Path::new(&settings.servers_dir).starts_with(dir) || state.app_data.starts_with(dir);
    let is_server = ["server.properties", "eula.txt", "backups"]
        .iter()
        .any(|name| dir.join(name).exists());
    if holds_servers || !is_server {
        return Err(format!(
            "That folder does not look like a server, so it was not deleted: {}",
            dir.display()
        ));
    }
    Ok(())
}

/// Something of a server that goes on. A phone has no bin of its own: there it
/// goes to the one of the server, where it can be brought back from.
fn throw_away(server_dir: &Path, path: &Path) -> Result<(), String> {
    #[cfg(mobile)]
    return bin::put_path(server_dir, path).map_err(report);
    #[cfg(desktop)]
    {
        let _ = server_dir;
        move_to_trash(path)
    }
}

/// A whole server. Whoever deletes it on a phone is told that it is for good.
#[cfg(mobile)]
fn move_to_trash(dir: &Path) -> Result<(), String> {
    std::fs::remove_dir_all(dir).map_err(|err| report(format!("Could not delete it: {err}")))
}

#[cfg(desktop)]
fn move_to_trash(dir: &Path) -> Result<(), String> {
    #[allow(unused_mut)]
    let mut trash = trash::TrashContext::default();
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        // Without going through Finder, which would ask for permission.
        trash.set_delete_method(DeleteMethod::NsFileManager);
    }
    trash
        .delete(dir)
        .map_err(|err| report(format!("Could not move the folder to the trash: {err}")))
}

#[tauri::command]
async fn install_server(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
) -> Result<ServerRecord, String> {
    require_stopped(&state, server_id)?;
    let _guard = reserve(&state, server_id)?;
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    let settings_file = if record.kind == chorus::KIND {
        "chorus.toml"
    } else {
        "server.properties"
    };
    let new = !dir.join(settings_file).exists();
    // A download cut short may have left the settings that Bedrock brings.
    let new_bedrock =
        bds::is_mojangs(&record.kind) && !record.installed && !dir.join("worlds").exists();
    let done = install_files(
        &app,
        &state,
        server_id,
        &record.kind,
        &record.version,
        record.variant.as_deref(),
        &dir,
    )
    .await?;
    if new_bedrock || new && !bds::is_mojangs(&record.kind) {
        first_settings(
            &state,
            server_id,
            &record.kind,
            &record.name,
            &dir,
            &settings,
        )?;
    }
    with_db(&state, |db| {
        db.mark_installed(server_id, &dir.to_string_lossy(), &done.program, done.java)?;
        db.set_server_version(server_id, &done.version, Some(&done.program), done.java)
    })
}

/// What a .jar that the person chose is.
#[tauri::command(async)]
fn inspect_server_jar(path: String) -> Result<own_jar::JarInfo, String> {
    own_jar::inspect(Path::new(path.trim())).map_err(report)
}

/// Puts the person's own .jar in a server that starts from one. If it was
/// already installed, `version` is the one of Minecraft that the new file has.
#[tauri::command]
async fn use_server_jar(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    path: String,
    version: String,
) -> Result<ServerRecord, String> {
    let _guard = reserve(&state, server_id)?;
    let record = record_of(&state, server_id)?;
    if !own_jar::is_own(record.variant.as_deref()) {
        return Err("This software cannot be started from a .jar of your own.".to_string());
    }
    let dir = dir_of(&record, &with_db(&state, |db| db.get_settings())?);
    let target = dir.clone();
    let bring = blocking(app.clone(), move |_| {
        own_jar::bring(Path::new(path.trim()), &target).map_err(report)
    });
    if !record.installed {
        bring.await?;
        return Ok(record);
    }
    let asked = version.clone();
    let known = blocking(app.clone(), move |_| {
        mcjars::required_java(&asked).map_err(report)
    });
    // Before stopping anything.
    known.await?;
    let work = async {
        bring.await?;
        let variant = record.variant.as_deref();
        let done = install_files(
            &app,
            &state,
            server_id,
            &record.kind,
            &version,
            variant,
            &dir,
        )
        .await?;
        with_db(&state, |db| {
            db.set_server_version(server_id, &done.version, Some(&done.program), done.java)
        })
    };
    live::while_off(&app, &state, server_id, work).await
}

/// Why this device cannot have one of the servers with Mojang's inside.
fn problem_of(kind: &str) -> Option<&'static str> {
    if kind == endstone::KIND {
        endstone::problem()
    } else {
        bds::problem()
    }
}

/// What a server that starts from nothing needs: above all, a free port.
fn first_settings(
    state: &AppState,
    server_id: i64,
    kind: &str,
    name: &str,
    dir: &Path,
    settings: &Settings,
) -> Result<(), String> {
    let used = ports_of_others(state, server_id, settings)?;
    if bds::is_bedrock_kind(kind) {
        let port = (bds::DEFAULT_PORT..)
            .find(|port| !used.contains(port))
            .unwrap_or(bds::DEFAULT_PORT);
        if kind == chorus::KIND {
            return chorus::first_settings(dir, name, port).map_err(report);
        }
        if kind == altay::KIND {
            return altay::first_settings(dir, name, port).map_err(report);
        }
        return bds::first_settings(dir, name, port).map_err(report);
    }
    let port = (properties::DEFAULT_PORT..).find(|port| !used.contains(port));
    if let Some(port) = port.filter(|port| *port != properties::DEFAULT_PORT) {
        let map = BTreeMap::from([("server-port".to_string(), port.to_string())]);
        properties::write_properties(dir, &map).map_err(report)?;
    }
    Ok(())
}

/// Every port that the other servers of this PC use for something.
fn ports_of_others(
    state: &AppState,
    server_id: i64,
    settings: &Settings,
) -> Result<Vec<u16>, String> {
    let mut used = Vec::new();
    for other in with_db(state, |db| db.list_servers())? {
        if other.id != server_id && other.installed {
            let dir = dir_of(&other, settings);
            used.push(properties::server_port(&dir));
            used.extend(geyser::bedrock_port(&dir));
        }
    }
    Ok(used)
}

struct Installed {
    program: String,
    java: Option<i64>,
    version: String,
}

/// Downloads the server and, unless it is a Bedrock one, the Java it needs.
async fn install_files(
    app: &AppHandle,
    state: &AppState,
    server_id: i64,
    kind: &str,
    version: &str,
    variant: Option<&str>,
    dir: &Path,
) -> Result<Installed, String> {
    if bds::is_mojangs(kind) {
        let plugins = kind == endstone::KIND;
        let (dir, version) = (dir.to_path_buf(), version.to_string());
        let mut progress = progress_for(app.clone(), server_id);
        #[cfg(target_os = "macos")]
        let shared = state.app_data.join("linux");
        #[cfg(target_os = "android")]
        let shared = state.app_data.join("box64");
        return tauri::async_runtime::spawn_blocking(move || {
            let program = if plugins {
                endstone::install(&dir, &version, &mut progress)?
            } else {
                bds::install(&dir, &version, &mut progress)?
            };
            #[cfg(target_os = "macos")]
            fogat_core::small_linux::ensure(&shared, &mut progress)?;
            #[cfg(target_os = "android")]
            fogat_core::box64::ensure(&shared, &mut progress)?;
            progress("Installation finished.".to_string());
            Ok(Installed {
                program,
                java: None,
                version,
            })
        })
        .await
        .map_err(report)?
        .map_err(|err: fogat_core::CoreError| report(err));
    }
    if kind == chorus::KIND || kind == altay::KIND {
        let install = if kind == altay::KIND {
            altay::install
        } else {
            chorus::install
        };
        let (dir, version) = (dir.to_path_buf(), version.to_string());
        let mut progress = progress_for(app.clone(), server_id);
        return tauri::async_runtime::spawn_blocking(move || {
            let program = install(&dir, &version, &mut progress)?;
            progress("Installation finished.".to_string());
            Ok(Installed {
                program,
                java: None,
                version,
            })
        })
        .await
        .map_err(report)?
        .map_err(|err: fogat_core::CoreError| report(err));
    }
    if kind == soulshale::KIND {
        let (dir, version) = (dir.to_path_buf(), version.to_string());
        let mut progress = progress_for(app.clone(), server_id);
        return tauri::async_runtime::spawn_blocking(move || {
            let program = soulshale::install(&dir, &version, &mut progress)?;
            horizon::leave(&dir);
            progress("Installation finished.".to_string());
            Ok(Installed {
                program,
                java: None,
                version,
            })
        })
        .await
        .map_err(report)?
        .map_err(|err: fogat_core::CoreError| report(err));
    }
    if kind == horizon::KIND {
        let (dir, version) = (dir.to_path_buf(), version.to_string());
        let shared = state.app_data.join("horizon");
        let handle = app.clone();
        return tauri::async_runtime::spawn_blocking(move || {
            let find = |major: i64, progress: fogat_core::mcjars::ProgressCallback<'_>| {
                let state = handle.state::<AppState>();
                let configured = configured_java(&state, major);
                let base = state.app_data.join("jdks");
                java::ensure_java(major, &base, configured.as_deref(), progress)
            };
            let mut progress = progress_for(handle.clone(), server_id);
            let program = horizon::install(&dir, &version, &shared, &find, &mut progress)?;
            soulshale::leave(&dir);
            progress("Installation finished.".to_string());
            Ok(Installed {
                program,
                java: None,
                version,
            })
        })
        .await
        .map_err(report)?
        .map_err(|err: fogat_core::CoreError| report(err));
    }
    let installed_version = version.to_string();
    let managed_base = state.app_data.join("jdks");
    let version_for_java = version.to_string();
    let major = tauri::async_runtime::spawn_blocking(move || {
        mcjars::required_java(&version_for_java).map_err(report)
    })
    .await
    .map_err(report)??;
    let configured = configured_java(state, major);
    let base = managed_base.clone();
    let (kind, version, dir, variant) = (
        kind.to_string(),
        version.to_string(),
        dir.to_path_buf(),
        variant.map(str::to_string),
    );
    let handle = app.clone();
    let (jar_name, java_bin) =
        tauri::async_runtime::spawn_blocking(move || -> Result<(String, PathBuf), String> {
            let mut progress = progress_for(handle, server_id);
            let ensure_java = |progress: mcjars::ProgressCallback<'_>| {
                java::ensure_java(major, &base, configured.as_deref(), progress).map_err(report)
            };
            let java_bin = if own_jar::is_own(variant.as_deref()) {
                // The person brought it: nothing to download over it.
                if !dir.join(own_jar::FILE).is_file() {
                    return Err(
                        "The server.jar of this server is missing. Choose it again.".to_string()
                    );
                }
                ensure_java(&mut progress)?
            } else {
                progress(format!("Getting {kind} for Minecraft {version}…"));
                let build = mcjars::latest_build_for(&kind, &version, variant.as_deref())
                    .map_err(report)?;
                let java_bin = ensure_java(&mut progress)?;
                downloads::execute_steps(&build.installation, &dir, &mut progress)
                    .map_err(report)?;
                java_bin
            };
            soulshale::leave(&dir);
            horizon::leave(&dir);
            let jar = importer::detect_jar(&dir)
                .ok_or_else(|| "Installation finished without finding server.jar.".to_string())?;
            if properties::eula_accepted(&dir).is_none() {
                properties::write_eula(&dir, false).map_err(report)?;
            }
            progress("Installation finished.".to_string());
            Ok((jar, java_bin))
        })
        .await
        .map_err(report)??;
    if java_bin.starts_with(&managed_base) {
        let root = jdk_root(&java_bin);
        let _ = with_db(state, |db| db.set_java_path(major, Some(&root)));
    }
    Ok(Installed {
        program: jar_name,
        java: Some(major),
        version: installed_version,
    })
}

fn progress_for(app: AppHandle, server_id: i64) -> impl FnMut(String) + Send {
    move |message: String| {
        remote::on_progress(&app, server_id, &message);
        let _ = app.emit(
            "server-install-progress",
            InstallEvent { server_id, message },
        );
    }
}

/// Moves a server to another Minecraft version. A backup is made first and
/// put back if anything fails.
#[tauri::command]
async fn change_version(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    version: String,
    keep_backup: bool,
) -> Result<ServerRecord, String> {
    let _guard = reserve(&state, server_id)?;
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    if own_jar::is_own(record.variant.as_deref()) {
        return Err("This server uses your own server.jar. Replace that file instead.".to_string());
    }
    let kind = record.kind.clone();
    let wanted = version.clone();
    let app_data = state.app_data.clone();
    let known = tauri::async_runtime::spawn_blocking(move || versions_of(&kind, &app_data))
        .await
        .map_err(report)?
        .map_err(report)?;
    if !known.contains(&wanted) {
        return Err(format!("{} has no version {wanted}.", record.kind));
    }
    let work = async {
        // Always made: it is what undoes the change if the installation fails.
        let backup = backup_now(
            &state,
            server_id,
            &dir,
            "version",
            None,
            progress_for(app.clone(), server_id),
        )
        .await?;
        match install_files(
            &app,
            &state,
            server_id,
            &record.kind,
            &version,
            record.variant.as_deref(),
            &dir,
        )
        .await
        {
            Ok(done) => {
                if keep_backup {
                    prune(&dir, settings.backup_limits());
                } else if let Err(err) = backups::delete_backup(&dir, &backup.file_name) {
                    logs::error(&err.to_string());
                }
                with_db(&state, |db| {
                    db.set_server_version(server_id, &done.version, Some(&done.program), done.java)
                })
            }
            Err(err) => {
                undo_with(&dir, backup.file_name, !keep_backup).await?;
                Err(format!(
                    "The version was not changed and the server is as it was: {err}"
                ))
            }
        }
    };
    live::while_off(&app, &state, server_id, work).await
}

/// Settings of the person that an installation brings again.
const THEIRS: &str = "user_jvm_args.txt";

/// Puts the newest build of the same version in place of the program. Nothing
/// else changes, so there is no backup: if the download fails, the program is
/// still the one it had.
#[tauri::command]
async fn reinstall_server(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
) -> Result<ServerRecord, String> {
    let _guard = reserve(&state, server_id)?;
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    if !record.installed || !dir.is_dir() {
        return Err("Install the server first.".to_string());
    }
    let work = async {
        let theirs = std::fs::read(dir.join(THEIRS)).ok();
        let done = install_files(
            &app,
            &state,
            server_id,
            &record.kind,
            &record.version,
            record.variant.as_deref(),
            &dir,
        )
        .await;
        if let Some(theirs) = theirs {
            std::fs::write(dir.join(THEIRS), theirs)
                .map_err(|err| report(format!("Failed to write the file: {err}")))?;
        }
        let done = done?;
        with_db(&state, |db| {
            db.set_server_version(server_id, &done.version, Some(&done.program), done.java)
        })
    };
    live::while_off(&app, &state, server_id, work).await
}

/// Puts back what a failed installation left half done.
async fn undo_with(dir: &Path, backup: String, then_delete: bool) -> Result<(), String> {
    let dir = dir.to_path_buf();
    tauri::async_runtime::spawn_blocking(move || {
        let half_changed = backups::restore_backup(&dir, &backup)?;
        let _ = std::fs::remove_dir_all(half_changed);
        if then_delete {
            backups::delete_backup(&dir, &backup)?;
        }
        Ok::<(), fogat_core::CoreError>(())
    })
    .await
    .map_err(report)?
    .map_err(report)
}

/// What happens to the files when the software changes.
#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum OldFiles {
    /// They stay; a backup is made first.
    Keep,
    /// The server starts from nothing, and a locked backup keeps what it had.
    Clean,
    /// Nothing is left and there is no backup.
    Erase,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewSoftware {
    kind: String,
    version: String,
    files: OldFiles,
    /// With `Erase`, also the backups that are not locked.
    erase_backups: bool,
    /// The person accepted Minecraft's licence in this same change.
    accept_eula: bool,
}

/// Turns a server into one of another software. Until the new one is
/// installed nothing is lost: if it fails, the server goes back to how it was.
#[tauri::command]
async fn change_software(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    wanted: NewSoftware,
) -> Result<ServerRecord, String> {
    let _guard = reserve(&state, server_id)?;
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    if !record.installed || !dir.is_dir() {
        return Err("Install the server first.".to_string());
    }
    let NewSoftware {
        kind,
        version,
        files,
        ..
    } = wanted;
    if files == OldFiles::Keep && !software::can_share_files(&record.kind, &kind) {
        return Err(
            "Java and Bedrock servers cannot share their files: choose to start from nothing."
                .to_string(),
        );
    }
    if bds::is_mojangs(&kind) {
        if let Some(problem) = problem_of(&kind) {
            return Err(problem.to_string());
        }
        if files != OldFiles::Keep && !wanted.accept_eula {
            return Err(
                "Accept the Minecraft licence before downloading the Bedrock server.".to_string(),
            );
        }
    }
    let asked = kind.clone();
    let app_data = state.app_data.clone();
    let known = tauri::async_runtime::spawn_blocking(move || versions_of(&asked, &app_data))
        .await
        .map_err(report)?
        .map_err(report)?;
    if !known.contains(&version) {
        return Err(format!("{kind} has no version {version}."));
    }
    let work = async {
        let backup = if files == OldFiles::Erase {
            None
        } else {
            let progress = progress_for(app.clone(), server_id);
            Some(backup_now(&state, server_id, &dir, "software", None, progress).await?)
        };
        if files == OldFiles::Keep {
            let done =
                match install_files(&app, &state, server_id, &kind, &version, None, &dir).await {
                    Ok(done) => done,
                    Err(err) => {
                        if let Some(backup) = backup {
                            undo_with(&dir, backup.file_name, true).await?;
                        }
                        return Err(not_changed(&err));
                    }
                };
            prune(&dir, settings.backup_limits());
            return with_db(&state, |db| {
                let Installed {
                    version,
                    program,
                    java,
                } = &done;
                db.set_software(server_id, &kind, version, program, *java, false)
            });
        }

        check_is_server(&state, &dir, &settings)?;
        let aside = software::set_aside(&dir).map_err(report)?;
        let installed = async {
            if wanted.accept_eula {
                properties::write_eula(&dir, true).map_err(report)?;
            }
            let done = install_files(&app, &state, server_id, &kind, &version, None, &dir).await?;
            first_settings(&state, server_id, &kind, &record.name, &dir, &settings)?;
            with_db(&state, |db| {
                let Installed {
                    version,
                    program,
                    java,
                } = &done;
                db.set_software(server_id, &kind, version, program, *java, true)
            })
        }
        .await;
        let saved = match installed {
            Ok(saved) => saved,
            Err(err) => {
                software::put_back(&dir, &aside).map_err(report)?;
                if let Some(backup) = backup {
                    if let Err(err) = backups::delete_backup(&dir, &backup.file_name) {
                        logs::error(&err.to_string());
                    }
                }
                return Err(not_changed(&err));
            }
        };
        // It is the only way back: the automatic cleaning must not take it.
        if let Some(backup) = &backup {
            backups::lock_backup(&dir, &backup.file_name, true).map_err(report)?;
            prune(&dir, settings.backup_limits());
        }
        let erase = files == OldFiles::Erase;
        tauri::async_runtime::spawn_blocking(move || {
            std::fs::remove_dir_all(&aside).map_err(|err| {
                report(format!(
                    "The software was changed, but some old files stayed in {}: {err}",
                    aside.display()
                ))
            })?;
            if erase {
                software::erase_traces(&dir, wanted.erase_backups).map_err(report)?;
            }
            Ok::<(), String>(())
        })
        .await
        .map_err(report)??;
        Ok(saved)
    };
    live::while_off(&app, &state, server_id, work).await
}

fn not_changed(err: &str) -> String {
    format!("The software was not changed and the server is as it was: {err}")
}

/// Backup with the server on or off, including what Fogat knows about it.
/// Without limits it takes no other's place: it may only be there to undo.
async fn backup_now(
    state: &AppState,
    server_id: i64,
    dir: &Path,
    kind: &'static str,
    limits: Option<backups::Limits>,
    mut progress: impl FnMut(String) + Send + 'static,
) -> Result<BackupInfo, String> {
    let manifest = with_db(state, |db| db.manifest(server_id))?;
    let processes = state.processes.clone();
    let dir = dir.to_path_buf();
    tauri::async_runtime::spawn_blocking(move || {
        make_backup(
            &processes,
            server_id,
            &manifest,
            &dir,
            kind,
            limits,
            &mut progress,
        )
        .map_err(report)
    })
    .await
    .map_err(report)?
}

/// Makes room for a backup that stays. The backup is already safe: failing to
/// tidy up must not hide that.
fn prune(dir: &Path, limits: backups::Limits) {
    if let Err(err) = backups::prune_backups(dir, limits) {
        logs::error(&err.to_string());
    }
}

fn make_backup(
    processes: &ProcessManager,
    server_id: i64,
    manifest: &fogat_core::ServerManifest,
    dir: &Path,
    kind: &str,
    limits: Option<backups::Limits>,
    progress: mcjars::ProgressCallback<'_>,
) -> Result<BackupInfo, fogat_core::CoreError> {
    if dir.is_dir() {
        manifest.write(dir)?;
    }
    let limit = Duration::from_secs(120);
    let info = if !processes.is_running(server_id) {
        backups::create_backup(dir, kind, progress)?
    } else if bds::is_bedrock(dir) && !altay::is_here(dir) {
        processes.with_bedrock_saving_paused(server_id, limit, |sizes| {
            backups::create_backup_of(dir, kind, &sizes, progress)
        })?
    } else {
        processes.with_saving_paused(server_id, limit, || {
            backups::create_backup(dir, kind, progress)
        })?
    };
    if let Some(limits) = limits {
        prune(dir, limits);
    }
    Ok(info)
}

struct Launch {
    dir: PathBuf,
    jar: PathBuf,
    java: PathBuf,
    arguments: Vec<String>,
}

fn resolve_start(state: &AppState, record: &ServerRecord) -> Result<Launch, String> {
    let settings = with_db(state, |db| db.get_settings())?;
    let startup = with_db(state, |db| db.startup(record.id))?;
    let dir = dir_of(record, &settings);
    if record.kind == altay::KIND {
        let (java, arguments) = altay::launch(&dir).map_err(report)?;
        return Ok(Launch {
            jar: dir.join(altay::PROGRAM),
            dir,
            java,
            arguments,
        });
    }
    if bds::is_mojangs(&record.kind) {
        if let Some(problem) = problem_of(&record.kind) {
            return Err(problem.to_string());
        }
        #[cfg(target_os = "macos")]
        if record.kind == endstone::KIND {
            endstone::launch(&dir).map_err(report)?;
        }
        #[cfg(target_os = "macos")]
        return on_a_mac(state, dir);
        #[cfg(target_os = "android")]
        return on_a_phone(state, dir);
        #[cfg(not(any(target_os = "macos", target_os = "android")))]
        if record.kind == endstone::KIND {
            let (java, arguments) = endstone::launch(&dir).map_err(report)?;
            return Ok(Launch {
                jar: dir.join(bds::program(&dir).unwrap_or("bedrock_server")),
                dir,
                java,
                arguments,
            });
        }
        #[cfg(not(any(target_os = "macos", target_os = "android")))]
        let program = dir.join(bds::program(&dir).unwrap_or("bedrock_server"));
        #[cfg(not(any(target_os = "macos", target_os = "android")))]
        return Ok(Launch {
            dir,
            jar: program.clone(),
            java: program,
            arguments: Vec::new(),
        });
    }
    if record.kind == chorus::KIND {
        let program = dir.join(
            chorus::program(&dir)
                .ok_or_else(|| "The server's program is missing; install it again.".to_string())?,
        );
        return Ok(Launch {
            dir,
            jar: program.clone(),
            java: program,
            arguments: Vec::new(),
        });
    }
    if record.kind == soulshale::KIND {
        let program = dir.join(
            soulshale::program(&dir)
                .ok_or_else(|| "The server's program is missing; install it again.".to_string())?,
        );
        return Ok(Launch {
            dir,
            jar: program.clone(),
            java: program,
            arguments: Vec::new(),
        });
    }
    if record.kind == horizon::KIND {
        let program = dir.join(
            horizon::program(&dir)
                .ok_or_else(|| "The server's program is missing; install it again.".to_string())?,
        );
        horizon::before_start(&dir, &state.app_data.join("horizon")).map_err(report)?;
        return Ok(Launch {
            dir,
            jar: program.clone(),
            java: program,
            arguments: vec!["run".to_string()],
        });
    }
    let jar = dir.join(jar_of(record));
    let major = startup
        .java_major
        .or(record.java_major)
        .ok_or_else(|| "This server has no recorded Java version; install it again.".to_string())?;
    let configured = configured_java(state, major);
    let java = java::find_java(major, &state.app_data.join("jdks"), configured.as_deref())
        .ok_or_else(|| {
            if startup.java_major.is_some() {
                format!("Java {major} is not installed. Install it in the settings or choose another one in the startup options.")
            } else {
                "No compatible Java was found on this PC; install the server again.".to_string()
            }
        })?;
    let arguments = startup
        .arguments(record.ram_mb, major, &jar.to_string_lossy())
        .map_err(report)?;
    Ok(Launch {
        dir,
        jar,
        java,
        arguments,
    })
}

/// The server is Fogat's own program, being the Linux where it runs.
#[cfg(target_os = "macos")]
fn on_a_mac(state: &AppState, dir: PathBuf) -> Result<Launch, String> {
    let jar = dir.join("bedrock_server");
    if !jar.is_file() {
        // One brought from Windows, for example.
        return Err("The server's program is missing; install it again.".to_string());
    }
    let port = properties::server_port(&dir);
    Ok(Launch {
        arguments: fogat_core::small_linux::arguments(&state.app_data.join("linux"), &dir, port),
        java: std::env::current_exe().map_err(report)?,
        dir,
        jar,
    })
}

/// The server is Box64, being told which program to run.
#[cfg(target_os = "android")]
fn on_a_phone(state: &AppState, dir: PathBuf) -> Result<Launch, String> {
    let jar = dir.join("bedrock_server");
    if !jar.is_file() {
        // One brought from Windows, for example.
        return Err("The server's program is missing; install it again.".to_string());
    }
    let shared = state.app_data.join("box64");
    Ok(Launch {
        arguments: vec![jar.to_string_lossy().to_string()],
        java: fogat_core::box64::program(&shared),
        dir,
        jar,
    })
}

fn jar_of(record: &ServerRecord) -> &str {
    record.jar_name.as_deref().unwrap_or("server.jar")
}

/// Port and whether it is a UDP one, of everything a server listens on.
fn listens_on(dir: &Path) -> Vec<(u16, bool)> {
    let port = properties::server_port(dir);
    let udp = if bds::is_bedrock(dir) {
        Some(port)
    } else {
        geyser::bedrock_port(dir)
    };
    let mut ports = vec![(port, false)];
    ports.extend(udp.map(|port| (port, true)));
    ports
}

/// Clear reasons why a server would fail right after starting.
fn check_can_start(state: &AppState, record: &ServerRecord, dir: &Path) -> Result<(), String> {
    if !record.installed {
        return Err("Install the server first.".to_string());
    }
    if properties::eula_accepted(dir) != Some(true) {
        return Err("Accept the Minecraft EULA before starting the server.".to_string());
    }
    let ports = listens_on(dir);
    let settings = with_db(state, |db| db.get_settings())?;
    for other in with_db(state, |db| db.list_servers())? {
        let on = state.processes.is_running(other.id) || state.sleepers.is_asleep(other.id);
        if other.id == record.id || !on {
            continue;
        }
        let used = listens_on(&dir_of(&other, &settings));
        if let Some((port, _)) = ports.iter().find(|port| used.contains(port)) {
            return Err(format!(
                "\"{}\" is already using port {port}. Stop it or change the port of this server in its settings.",
                other.name
            ));
        }
    }
    for (port, udp) in ports {
        let free = if udp {
            std::net::UdpSocket::bind(("0.0.0.0", port)).map(|_| ())
        } else {
            std::net::TcpListener::bind(("0.0.0.0", port)).map(|_| ())
        };
        if free.is_err_and(|err| err.kind() == std::io::ErrorKind::AddrInUse) {
            return Err(format!(
                "Port {port} is already in use by another program. Close it or change the port of this server in its settings."
            ));
        }
    }
    Ok(())
}

#[tauri::command]
async fn start_server(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
) -> Result<(), String> {
    let _guard = reserve(&state, server_id)?;
    if state.processes.is_running(server_id) {
        return Err("This server is already running.".to_string());
    }
    if let Ok(mut recoveries) = state.recoveries.lock() {
        recoveries.remove(&server_id);
    }
    state.sleepers.rouse(server_id);
    name_folder(&state, server_id);
    let record = record_of(&state, server_id)?;
    launch(&app, &state, &record).await
}

async fn launch(app: &AppHandle, state: &AppState, record: &ServerRecord) -> Result<(), String> {
    let settings = with_db(state, |db| db.get_settings())?;
    // Asleep, Fogat has its port.
    state.sleepers.rouse(record.id);
    let dir = dir_of(record, &settings);
    if !state.trials.is_on(record.id) {
        trying::undo_left(state, record, &dir)?;
    }
    check_can_start(state, record, &dir)?;
    network::before_start(app, state, record.id).await;
    let (handle, settling) = (app.clone(), record.clone());
    let _ = blocking(handle, move |state| {
        network::settle(state, &settling, &dir);
        Ok(())
    })
    .await;
    #[cfg(target_os = "macos")]
    if bds::is_mojangs(&record.kind) {
        // It may have been made on another PC, or before this Linux changed.
        blocking(app.clone(), |state| {
            fogat_core::small_linux::ensure(&state.app_data.join("linux"), &mut |_| {})
                .map_err(report)
        })
        .await?;
    }
    #[cfg(target_os = "android")]
    if record.kind == bds::KIND {
        blocking(app.clone(), |state| {
            fogat_core::box64::ensure(&state.app_data.join("box64"), &mut |_| {}).map_err(report)
        })
        .await?;
    }
    let start = resolve_start(state, record)?;
    let processes = state.processes.clone();
    let server_id = record.id;
    tauri::async_runtime::spawn_blocking(move || {
        processes
            .start_with(
                server_id,
                &start.dir,
                &start.jar,
                &start.java,
                &start.arguments,
            )
            .map_err(report)
    })
    .await
    .map_err(report)??;
    if tunnel_enabled(state, server_id) {
        connect_tunnel(app.clone());
    }
    Ok(())
}

#[tauri::command]
async fn stop_server(
    state: State<'_, AppState>,
    server_id: i64,
    force: bool,
) -> Result<bool, String> {
    // Stopping mid-backup would change the files being copied. Forcing is the
    // person's explicit way out.
    let _guard = if force {
        state.trials.cancel(server_id);
        None
    } else {
        Some(reserve(&state, server_id)?)
    };
    if state.sleepers.rouse(server_id) {
        return Ok(true);
    }
    let processes = state.processes.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if force {
            processes.kill(server_id).map_err(report)
        } else {
            // `false` is not a failure: it keeps saving and can be forced.
            processes
                .stop(server_id, Duration::from_secs(60))
                .map_err(report)
        }
    })
    .await
    .map_err(report)?
}

fn stop_politely(processes: &ProcessManager, server_id: i64) -> Result<(), String> {
    if processes
        .stop(server_id, Duration::from_secs(60))
        .map_err(report)?
    {
        Ok(())
    } else {
        Err("The server is still saving and has not stopped yet. Wait a little longer; force it to stop only if it does not respond.".to_string())
    }
}

#[tauri::command]
async fn restart_server(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
) -> Result<(), String> {
    let _guard = reserve(&state, server_id)?;
    let processes = state.processes.clone();
    tauri::async_runtime::spawn_blocking(move || stop_politely(&processes, server_id))
        .await
        .map_err(report)??;
    name_folder(&state, server_id);
    let record = record_of(&state, server_id)?;
    launch(&app, &state, &record).await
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
        .map_err(report)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StartupInfo {
    #[serde(flatten)]
    startup: Startup,
    ram_mb: i64,
    /// The Java its version needs.
    recommended_java: Option<i64>,
}

#[tauri::command]
fn get_startup(state: State<'_, AppState>, server_id: i64) -> Result<StartupInfo, String> {
    let record = record_of(&state, server_id)?;
    Ok(StartupInfo {
        startup: with_db(&state, |db| db.startup(server_id))?,
        ram_mb: record.ram_mb,
        recommended_java: record.java_major,
    })
}

/// The exact command, without the folders of this PC. Its errors are shown
/// while typing, so they do not go to the log.
#[tauri::command]
fn preview_startup(
    state: State<'_, AppState>,
    server_id: i64,
    ram_mb: i64,
    startup: Startup,
) -> Result<StartupPreview, String> {
    let record = record_of(&state, server_id)?;
    let major = startup.java_major.or(record.java_major).unwrap_or(21);
    let preview = || {
        let arguments = startup.arguments(ram_mb, major, jar_of(&record))?;
        Ok(StartupPreview {
            command: format!("java {}", startup::join_arguments(&arguments)),
            tuning: startup.tuning_text(ram_mb, major)?,
            arguments,
        })
    };
    preview().map_err(|err: fogat_core::CoreError| err.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StartupPreview {
    arguments: Vec<String>,
    /// The same, as it would be written.
    command: String,
    /// What a custom optimization starts from.
    tuning: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WrittenStartup {
    ram_mb: i64,
    startup: Startup,
}

/// Turns the command the person wrote into the options of the form.
#[tauri::command]
fn read_startup_command(
    state: State<'_, AppState>,
    server_id: i64,
    command: String,
    startup: Startup,
) -> Result<WrittenStartup, String> {
    let record = record_of(&state, server_id)?;
    let major = startup.java_major.or(record.java_major).unwrap_or(21);
    let (ram_mb, startup) = startup
        .from_command(&command, major, jar_of(&record))
        .map_err(|err| err.to_string())?;
    Ok(WrittenStartup { ram_mb, startup })
}

/// With the server on, it applies the next time it starts.
#[tauri::command]
fn save_startup(
    state: State<'_, AppState>,
    server_id: i64,
    ram_mb: i64,
    startup: Startup,
) -> Result<(), String> {
    with_db(&state, |db| db.save_startup(server_id, ram_mb, &startup))
}

#[tauri::command]
fn list_schedules(state: State<'_, AppState>, server_id: i64) -> Result<Vec<Schedule>, String> {
    with_db(&state, |db| db.schedules(Some(server_id)))
}

#[tauri::command]
fn save_schedule(
    state: State<'_, AppState>,
    server_id: i64,
    schedule_id: Option<i64>,
    plan: Plan,
) -> Result<(), String> {
    record_of(&state, server_id)?;
    with_db(&state, |db| {
        db.save_schedule(server_id, schedule_id, &plan, backups::epoch_now())
    })
}

#[tauri::command]
fn delete_schedule(state: State<'_, AppState>, schedule_id: i64) -> Result<(), String> {
    with_db(&state, |db| db.delete_schedule(schedule_id))
}

/// Runs it right now, without waiting for its time.
#[tauri::command]
async fn run_schedule(app: AppHandle, schedule_id: i64) -> Result<(), String> {
    let handle = app.clone();
    blocking(app, move |state| {
        let schedule = with_db(state, |db| db.schedule(schedule_id))?;
        automation::run(&handle, state, &schedule)
    })
    .await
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
    open_in_system(&dir)
}

#[tauri::command]
fn open_logs_dir(state: State<'_, AppState>) -> Result<(), String> {
    open_in_system(state.app_data.join("logs"))
}

/// Opens one of the few web pages Fogat links to, never an arbitrary address.
#[tauri::command]
fn open_link(link: String) -> Result<(), String> {
    let url = match link.as_str() {
        "eula" => "https://aka.ms/MinecraftEULA",
        "privacy" => "https://go.microsoft.com/fwlink/?LinkId=521839",
        "playit" => "https://playit.gg/account",
        "horizon" => "https://playhorizon.dev/download",
        "shared" => "https://app.xero.lol/#shared",
        "edge" => "https://github.com/raimondarias/fogat-edge",
        "xerohost" => "https://www.xerohost.net",
        "xerohostPanel" => fogat_core::hosting::PANEL,
        "xerohostKey" => "https://panel.xerohost.net/account/api",
        _ => return Err("Unknown link.".to_string()),
    };
    open_in_system(url)
}

#[cfg(mobile)]
fn open_in_system(target: impl AsRef<std::ffi::OsStr>) -> Result<(), String> {
    phone::browse(&target.as_ref().to_string_lossy())
}

#[cfg(desktop)]
fn open_in_system(target: impl AsRef<std::ffi::OsStr>) -> Result<(), String> {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(target)
        .spawn()
        .map(|_| ())
        .map_err(|err| report(format!("Could not open it: {err}")))
}

#[tauri::command(async)]
fn accept_eula(state: State<'_, AppState>, server_id: i64) -> Result<(), String> {
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    // Bedrock's has to be accepted before anything is downloaded.
    std::fs::create_dir_all(&dir)
        .map_err(|err| report(format!("Could not create the server folder: {err}")))?;
    properties::write_eula(&dir, true).map_err(report)
}

#[tauri::command(async)]
fn get_properties(
    state: State<'_, AppState>,
    server_id: i64,
) -> Result<BTreeMap<String, String>, String> {
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    properties::read_properties(&dir).map_err(report)
}

#[tauri::command(async)]
fn save_properties(
    state: State<'_, AppState>,
    server_id: i64,
    properties_map: BTreeMap<String, String>,
) -> Result<(), String> {
    let _guard = reserve(&state, server_id)?;
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    live::note_world(&state, server_id, &dir);
    properties::write_properties(&dir, &properties_map).map_err(report)
}

#[tauri::command(async)]
fn list_players(
    state: State<'_, AppState>,
    server_id: i64,
    list: String,
) -> Result<Vec<players::PlayerEntry>, String> {
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    players::read_list(&dir, list_of(&list)?).map_err(report)
}

#[tauri::command]
async fn add_player(
    app: AppHandle,
    server_id: i64,
    list: String,
    name: String,
    reason: Option<String>,
    until: Option<i64>,
) -> Result<Vec<players::PlayerEntry>, String> {
    blocking(app, move |state| {
        let change = people::ListChange {
            list: &list,
            name: &name,
            reason: reason.as_deref().map(str::trim).filter(|r| !r.is_empty()),
            until,
            adding: true,
            by: None,
        };
        people::edit_players(state, server_id, &change)
    })
    .await
}

#[tauri::command(async)]
fn set_whitelist(state: State<'_, AppState>, server_id: i64, enabled: bool) -> Result<(), String> {
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    let status = state.processes.status(server_id);
    if !status.running {
        let _guard = reserve(&state, server_id)?;
        return properties::set_whitelist(&dir, enabled).map_err(report);
    }
    if !status.ready {
        return Err(
            "The server is still starting. Wait until it is ready and try again.".to_string(),
        );
    }
    if bds::is_bedrock(&dir) && !altay::is_here(&dir) {
        // Its command is forgotten when it stops: both are needed.
        properties::set_whitelist(&dir, enabled).map_err(report)?;
        let command = if enabled {
            "allowlist on"
        } else {
            "allowlist off"
        };
        return state
            .processes
            .send_command(server_id, command)
            .map_err(report);
    }
    let command = if enabled {
        "whitelist on"
    } else {
        "whitelist off"
    };
    state
        .processes
        .send_command(server_id, command)
        .map_err(report)?;
    // The server saves it in server.properties by itself.
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(100));
        if properties::whitelist_enabled(&dir) == enabled {
            return Ok(());
        }
    }
    Err("Minecraft did not apply the change. Check the console for the reason.".to_string())
}

#[tauri::command]
async fn remove_player(
    app: AppHandle,
    server_id: i64,
    list: String,
    name: String,
) -> Result<Vec<players::PlayerEntry>, String> {
    blocking(app, move |state| {
        let change = people::ListChange {
            list: &list,
            name: &name,
            reason: None,
            until: None,
            adding: false,
            by: None,
        };
        people::edit_players(state, server_id, &change)
    })
    .await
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
        importer::import_folder(Path::new(&source_path), &base, &name).map_err(report)
    })
    .await
    .map_err(report)??;
    let jar_name = importer::detect_jar(&dest);
    let java_major = if matches!(
        input.kind.as_str(),
        bds::KIND | endstone::KIND | altay::KIND | chorus::KIND | soulshale::KIND | horizon::KIND
    ) {
        None
    } else {
        tauri::async_runtime::spawn_blocking(move || mcjars::required_java(&version_for_java).ok())
            .await
            .map_err(report)?
    };
    with_db(&state, |db| {
        db.register_imported(&input, &dest, jar_name.as_deref(), java_major)
    })
}

#[tauri::command(async)]
fn inspect_server_folder(path: String) -> Result<importer::FolderInfo, String> {
    importer::inspect_folder(Path::new(path.trim())).map_err(report)
}

fn require_stopped(state: &AppState, server_id: i64) -> Result<(), String> {
    if state.processes.is_running(server_id) {
        Err("Stop the server before making this change.".to_string())
    } else {
        Ok(())
    }
}

#[tauri::command(async)]
fn list_backups(state: State<'_, AppState>, server_id: i64) -> Result<Vec<BackupInfo>, String> {
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    backups::list_backups(&dir).map_err(report)
}

/// The rules of the world in use. With the server on it saves them first.
#[tauri::command]
async fn read_gamerules(app: AppHandle, server_id: i64) -> Result<GameRules, String> {
    with_gamerules(app, server_id, None).await
}

/// Changes only those given; right away if the server is on.
#[tauri::command]
async fn save_gamerules(
    app: AppHandle,
    server_id: i64,
    changes: BTreeMap<String, gamerules::RuleValue>,
) -> Result<GameRules, String> {
    with_gamerules(app, server_id, Some(changes)).await
}

async fn with_gamerules(
    app: AppHandle,
    server_id: i64,
    changes: Option<BTreeMap<String, gamerules::RuleValue>>,
) -> Result<GameRules, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        // Neither starts nor is copied meanwhile.
        let _guard = reserve(&state, server_id)?;
        let dir = server_dir(&state, server_id)?;
        let processes = &state.processes;
        match (processes.is_running(server_id), changes) {
            (true, None) => gamerules::read_live(processes, server_id, &dir),
            (true, Some(changes)) => gamerules::save_live(processes, server_id, &dir, &changes),
            (false, None) => gamerules::read(&dir),
            (false, Some(changes)) => gamerules::save(&dir, &changes),
        }
        .map_err(report)
    })
    .await
    .map_err(report)?
}

#[tauri::command]
async fn create_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
) -> Result<BackupInfo, String> {
    let _guard = reserve(&state, server_id)?;
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    metrics::require_room(&app, server_id, Vec::new()).await?;
    backup_now(
        &state,
        server_id,
        &dir,
        "manual",
        Some(settings.backup_limits()),
        progress_for(app, server_id),
    )
    .await
}

#[tauri::command]
async fn restore_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    file_name: String,
) -> Result<(), String> {
    let _guard = reserve(&state, server_id)?;
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    let work = async {
        // Goes with the previous state, which ends in the trash.
        let manifest = with_db(&state, |db| db.manifest(server_id))?;
        let restore_dir = dir.clone();
        progress_for(app.clone(), server_id)("Restoring the backup…".to_string());
        let trashed = tauri::async_runtime::spawn_blocking(move || {
            manifest.write(&restore_dir)?;
            let previous = backups::restore_backup(&restore_dir, &file_name)?;
            Ok::<_, fogat_core::CoreError>(throw_away(&restore_dir, &previous).map_err(|err| {
                format!(
                    "The backup was restored, but the previous state stayed in {}: {err}",
                    previous.display()
                )
            }))
        })
        .await
        .map_err(report)?
        .map_err(report)?;
        with_db(&state, |db| db.apply_restored(server_id, &dir))?;
        trashed
    };
    live::while_off(&app, &state, server_id, work).await
}

#[tauri::command(async)]
fn delete_backup(
    state: State<'_, AppState>,
    server_id: i64,
    file_name: String,
) -> Result<(), String> {
    let _guard = reserve(&state, server_id)?;
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    backups::delete_backup(&dir, &file_name).map_err(report)
}

#[tauri::command(async)]
fn lock_backup(
    state: State<'_, AppState>,
    server_id: i64,
    file_name: String,
    locked: bool,
) -> Result<(), String> {
    let _guard = reserve(&state, server_id)?;
    backups::lock_backup(&server_dir(&state, server_id)?, &file_name, locked).map_err(report)
}

/// The PC's key for signed requests to Fogat's catalog. It is the same key of
/// its public addresses, created the first time and kept in secure storage.
fn catalog() -> Result<Catalog, String> {
    let store = SystemKeyStore("xero-device");
    let text = match store.load().map_err(report)? {
        Some(text) => text,
        None => {
            let text = keys::Key::generate()
                .ok_or_else(|| report("The system's secure storage is not available."))?;
            store.save(&text).map_err(report)?;
            text
        }
    };
    let key = keys::Key::from_text(&text)
        .ok_or_else(|| report("The saved key of this PC is not valid."))?;
    Catalog::new(key).map_err(report)
}

/// Without a server, everything a new one could use.
#[tauri::command]
async fn search_content(
    app: AppHandle,
    server_id: Option<i64>,
    kind: ContentKind,
    mut filters: Filters,
    provider: Option<String>,
) -> Result<SearchPage, String> {
    blocking(app, move |state| {
        let fitting = loaders_for(state, server_id, kind)?;
        // Never something for another type of server.
        filters.loaders.retain(|l| fitting.contains(&l.as_str()));
        let is_jar = matches!(kind, ContentKind::Mod | ContentKind::Plugin);
        if filters.loaders.is_empty() && is_jar && server_id.is_some() {
            filters.loaders = fitting.iter().map(|l| l.to_string()).collect();
        }
        if provider.as_deref() == Some("curseforge") {
            let bedrock = server_id
                .map(|id| record_of(state, id))
                .transpose()?
                .is_some_and(|record| bds::is_bedrock_kind(&record.kind));
            if is_jar && !modrinth::is_on_curseforge(&fitting) {
                return Ok(SearchPage {
                    hits: Vec::new(),
                    total: 0,
                });
            }
            let plugin = fitting.contains(&"bukkit");
            let what = catalog_content::name_in_catalog(kind, plugin, bedrock);
            return catalog()?.search(what, &filters).map_err(report);
        }
        modrinth::search(kind, &filters).map_err(report)
    })
    .await
}

/// What the server is for its mods or for its plugins: only an Arclight has
/// both.
fn kind_for(record: &ServerRecord, mods: bool) -> &str {
    modrinth::mods_of_hybrid(&record.kind, record.variant.as_deref())
        .filter(|_| mods)
        .unwrap_or(&record.kind)
}

/// The same for something that will be installed: a version says what it is
/// for, and what is already there is in its folder.
fn kind_for_install(
    record: &ServerRecord,
    dir: &Path,
    installed: &[InstalledModRecord],
    project_id: &str,
    version: Option<&modrinth::VersionInfo>,
) -> String {
    let mods = match version {
        Some(version) => {
            let is_for = |loaders: &[&str]| {
                version
                    .loaders
                    .iter()
                    .any(|one| loaders.iter().any(|l| l.eq_ignore_ascii_case(one)))
            };
            let loaders = |mods| {
                modrinth::loaders_for_kind(kind_for(record, mods))
                    .map(|(_, loaders)| loaders)
                    .unwrap_or_default()
            };
            is_for(&loaders(true)) && !is_for(&loaders(false))
        }
        None => installed.iter().any(|row| {
            row.project_id.as_deref() == Some(project_id)
                && dir.join("mods").join(&row.file_name).is_file()
        }),
    };
    kind_for(record, mods).to_string()
}

fn loaders_for(
    state: &AppState,
    server_id: Option<i64>,
    kind: ContentKind,
) -> Result<Vec<&'static str>, String> {
    match (kind, server_id) {
        (ContentKind::Datapack, _) => Ok(vec!["datapack"]),
        (ContentKind::World | ContentKind::Addon | ContentKind::Texture, _) => Ok(Vec::new()),
        (_, None) => Ok(vec!["fabric", "neoforge", "forge", "quilt"]),
        (_, Some(id)) => {
            let record = record_of(state, id)?;
            let mods = matches!(kind, ContentKind::Mod | ContentKind::Modpack);
            modrinth::loaders_for_kind(kind_for(&record, mods))
                .map(|(_, loaders)| loaders)
                .map_err(report)
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct VersionSummary {
    id: String,
    version_number: String,
    version_type: String,
    game_versions: Vec<String>,
    loaders: Vec<String>,
    date_published: Option<String>,
    downloads: i64,
    size: u64,
}

/// Versions of a project for this type of server, newest first, whatever
/// their Minecraft version: the interface says which ones fit.
#[tauri::command]
async fn list_content_versions(
    app: AppHandle,
    server_id: Option<i64>,
    kind: ContentKind,
    project_id: String,
) -> Result<Vec<VersionSummary>, String> {
    blocking(app, move |state| {
        let loaders = loaders_for(state, server_id, kind)?;
        if curseforge::is_curseforge(&project_id) {
            let record = server_id.map(|id| record_of(state, id)).transpose()?;
            let bedrock = record
                .as_ref()
                .is_some_and(|r| bds::is_bedrock_kind(&r.kind));
            let endings = catalog_content::endings(kind, bedrock);
            // Worlds and packs of an older version open in a newer server.
            let by_version = matches!(
                kind,
                ContentKind::Mod | ContentKind::Plugin | ContentKind::Modpack
            );
            let game_version = record.filter(|_| by_version).map(|r| r.version);
            let catalog = catalog()?;
            let versions = if kind == ContentKind::Modpack {
                catalog.server_packs(&project_id, game_version.as_deref())
            } else {
                catalog.versions(&project_id, game_version.as_deref(), &loaders, None)
            }
            .map_err(report)?;
            let mut versions = versions;
            if bedrock && kind == ContentKind::World {
                // Some maps publish the packs they need apart: the map goes first.
                versions.sort_by_key(|version| {
                    catalog_content::file_of(version, &[".mcworld", ".mctemplate", ".zip"])
                        .is_none()
                });
            }
            return Ok(versions
                .into_iter()
                .filter(|version| {
                    !by_version
                        || version.loaders.is_empty()
                        || version
                            .loaders
                            .iter()
                            .any(|l| loaders.contains(&l.as_str()))
                })
                .filter_map(|version| {
                    let size = catalog_content::file_of(&version, endings)?.size;
                    Some(VersionSummary {
                        id: version.id,
                        version_number: version.version_number,
                        version_type: version.version_type,
                        game_versions: version.game_versions,
                        loaders: version.loaders,
                        date_published: version.date_published,
                        downloads: version.downloads,
                        size,
                    })
                })
                .collect());
        }
        let extension = match kind {
            ContentKind::Mod | ContentKind::Plugin => ".jar",
            ContentKind::Modpack => ".mrpack",
            _ => ".zip",
        };
        let versions = modrinth::all_versions(&project_id, &loaders).map_err(report)?;
        Ok(versions
            .into_iter()
            .filter(|version| {
                version
                    .loaders
                    .iter()
                    .any(|l| loaders.contains(&l.as_str()))
            })
            .filter_map(|version| {
                let size = version.file_ending_in(extension).ok()?.size;
                Some(VersionSummary {
                    id: version.id,
                    version_number: version.version_number,
                    version_type: version.version_type,
                    game_versions: version.game_versions,
                    loaders: version.loaders,
                    date_published: version.date_published,
                    downloads: version.downloads,
                    size,
                })
            })
            .collect())
    })
    .await
}

#[tauri::command]
async fn install_mod(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    project_id: String,
    version_id: Option<String>,
) -> Result<Vec<String>, String> {
    let _guard = reserve(&state, server_id)?;
    install_content(&app, &state, server_id, &project_id, version_id).await
}

/// An update of something installed always goes through; something new needs
/// room. Not for the async runtime.
fn require_room_for_new(
    state: &AppState,
    server_id: i64,
    version: &modrinth::VersionInfo,
    extension: &str,
    installed: &[InstalledModRecord],
) -> Result<(), String> {
    let project = Some(version.project_id.as_str());
    if installed
        .iter()
        .any(|row| row.project_id.as_deref() == project)
    {
        return Ok(());
    }
    let size = version
        .file_ending_in(extension)
        .map_or(0, |file| file.size);
    metrics::require_storage(state, server_id, size)
}

fn cf_version_fits(version: &modrinth::VersionInfo, game_version: &str, loaders: &[&str]) -> bool {
    let mc = version.game_versions.is_empty()
        || version.game_versions.iter().any(|one| one == game_version);
    let loader = version.loaders.is_empty()
        || version.loaders.iter().any(|one| {
            loaders
                .iter()
                .any(|wanted| wanted.eq_ignore_ascii_case(one))
        });
    mc && loader
}

/// Installs a CurseForge mod, plugin or modpack file through Fogat's catalog.
async fn install_curseforge_content(
    app: &AppHandle,
    state: &AppState,
    server_id: i64,
    project_id: &str,
    version_id: Option<String>,
) -> Result<Vec<String>, String> {
    let record = record_of(state, server_id)?;
    let settings = with_db(state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    let mut installed = with_db(state, |db| db.list_installed_mods(server_id))?;
    installed.retain(|row| !row.file_name.starts_with(DATAPACK_ROW));
    let game_version = record.version.clone();
    let kind = kind_for_install(&record, &dir, &installed, project_id, None);
    let (_, loaders) = modrinth::loaders_for_kind(&kind).map_err(report)?;
    let wanted_project = project_id.to_string();
    let wanted_version = version_id.clone();
    let loaders_for_version = loaders.clone();
    let game_for_version = game_version.clone();
    let version = tauri::async_runtime::spawn_blocking(move || {
        let catalog = catalog()?;
        match wanted_version {
            Some(id) => catalog.file(&wanted_project, &id).map_err(report),
            None => {
                let list = catalog
                    .versions(
                        &wanted_project,
                        Some(&game_for_version),
                        &loaders_for_version,
                        None,
                    )
                    .map_err(report)?;
                let fits = |one: &modrinth::VersionInfo| {
                    cf_version_fits(one, &game_for_version, &loaders_for_version)
                        && one.file_ending_in(".jar").is_ok()
                };
                list.iter()
                    .position(|one| fits(one) && one.version_type == "release")
                    .or_else(|| list.iter().position(fits))
                    .and_then(|index| list.into_iter().nth(index))
                    .ok_or_else(|| report("No compatible version was found on CurseForge."))
            }
        }
    })
    .await
    .map_err(report)??;
    let (wanted, rows, handle) = (version.clone(), installed.clone(), app.clone());
    blocking(handle, move |state| {
        require_room_for_new(state, server_id, &wanted, ".jar", &rows)
    })
    .await?;
    let mut progress = progress_for(app.clone(), server_id);
    let record_kind = kind_for_install(&record, &dir, &installed, project_id, Some(&version));
    let dir_for_install = dir.clone();
    let installed_for_install = installed.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let catalog = catalog()?;
        content::install_curseforge(
            &catalog,
            &dir_for_install,
            &record_kind,
            &version,
            &game_version,
            None,
            &installed_for_install,
            &mut progress,
        )
        .map_err(report)
    })
    .await
    .map_err(report)??;
    with_db(state, |db| {
        db.record_install(server_id, &outcome.files, &outcome.replaced)
    })?;
    network::added(app, state, server_id).await;
    Ok(outcome.files.into_iter().map(|f| f.file_name).collect())
}

/// Installs a version (the newest compatible one by default).
async fn install_content(
    app: &AppHandle,
    state: &AppState,
    server_id: i64,
    project_id: &str,
    version_id: Option<String>,
) -> Result<Vec<String>, String> {
    if curseforge::is_curseforge(project_id)
        || version_id.as_deref().is_some_and(curseforge::is_curseforge)
    {
        return install_curseforge_content(app, state, server_id, project_id, version_id).await;
    }
    if bedrock_plugins::list_of(project_id).is_some() {
        return listed_plugins::install(app, state, server_id, project_id.to_string()).await;
    }
    if fogat_core::soulshale_plugins::is_listed(project_id) {
        let project = project_id.to_string();
        return soulshale_plugins::install(app, state, server_id, project, version_id).await;
    }
    let record = record_of(state, server_id)?;
    let settings = with_db(state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    let mut installed = with_db(state, |db| db.list_installed_mods(server_id))?;
    installed.retain(|row| !row.file_name.starts_with(DATAPACK_ROW));
    let project_id = project_id.to_string();
    let game_version = record.version.clone();
    let kind = kind_for_install(&record, &dir, &installed, &project_id, None);
    let version = tauri::async_runtime::spawn_blocking(move || match version_id {
        Some(id) => modrinth::version_by_id(&id),
        None => {
            let (_, loaders) = modrinth::loaders_for_kind(&kind)?;
            modrinth::project_versions(&project_id, &game_version, &loaders)?
                .into_iter()
                .next()
                .ok_or_else(|| {
                    fogat_core::CoreError::message(
                        "No compatible version was found on Modrinth.".to_string(),
                    )
                })
        }
    })
    .await
    .map_err(report)?
    .map_err(report)?;
    let (wanted, rows, handle) = (version.clone(), installed.clone(), app.clone());
    blocking(handle, move |state| {
        require_room_for_new(state, server_id, &wanted, ".jar", &rows)
    })
    .await?;
    let mut progress = progress_for(app.clone(), server_id);
    let kind = kind_for_install(
        &record,
        &dir,
        &installed,
        &version.project_id,
        Some(&version),
    );
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        content::install_version(
            &dir,
            &kind,
            &version,
            &record.version,
            None,
            &installed,
            &mut progress,
        )
    })
    .await
    .map_err(report)?
    .map_err(report)?;
    with_db(state, |db| {
        db.record_install(server_id, &outcome.files, &outcome.replaced)
    })?;
    network::added(app, state, server_id).await;
    Ok(outcome.files.into_iter().map(|f| f.file_name).collect())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstalledModView {
    #[serde(flatten)]
    record: InstalledModRecord,
    size_bytes: u64,
    enabled: bool,
    /// In the folder of mods; an Arclight has plugins too.
    is_mod: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ModUpdate {
    file_name: String,
    version_number: String,
}

/// Content of the server, straight from its folder: also what the person
/// added by hand or came with an imported server.
#[tauri::command(async)]
fn list_installed_mods(
    state: State<'_, AppState>,
    server_id: i64,
) -> Result<Vec<InstalledModView>, String> {
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    let known = with_db(&state, |db| db.list_installed_mods(server_id))?;
    let mut views = Vec::new();
    for folder in CONTENT_FOLDERS {
        let Ok(entries) = std::fs::read_dir(dir.join(folder)) else {
            continue;
        };
        for entry in entries.flatten() {
            let file_name = entry.file_name().to_string_lossy().to_string();
            let is_content =
                fogat_core::soulshale_plugins::is_content_of(&record.kind, folder, &file_name);
            if !is_content || !entry.path().is_file() {
                continue;
            }
            let record = known
                .iter()
                .find(|r| r.file_name == file_name)
                .cloned()
                .unwrap_or(InstalledModRecord {
                    file_name,
                    project_id: None,
                    version_id: None,
                    title: None,
                });
            views.push(InstalledModView {
                enabled: content::is_enabled(&record.file_name),
                record,
                size_bytes: entry.metadata().map(|m| m.len()).unwrap_or(0),
                is_mod: folder == "mods",
            });
        }
    }
    views.sort_by_key(|v| {
        v.record
            .title
            .as_ref()
            .unwrap_or(&v.record.file_name)
            .to_lowercase()
    });
    Ok(views)
}

/// Icons of the installed content, by Modrinth project.
#[tauri::command]
async fn content_icons(
    app: AppHandle,
    project_ids: Vec<String>,
) -> Result<HashMap<String, String>, String> {
    blocking(app, move |_| soulshale_plugins::icons(&project_ids)).await
}

/// Newer compatible versions of the installed content, a few at a time.
#[tauri::command]
async fn check_mod_updates(app: AppHandle, server_id: i64) -> Result<Vec<ModUpdate>, String> {
    blocking(app, move |state| newer_versions(state, server_id)).await
}

fn newer_versions(state: &AppState, server_id: i64) -> Result<Vec<ModUpdate>, String> {
    let record = record_of(state, server_id)?;
    if bedrock_plugins::has_plugins(&record.kind) {
        return listed_plugins::updates(state, server_id, &record.kind);
    }
    let Ok((_, own)) = modrinth::loaders_for_kind(&record.kind) else {
        return Ok(Vec::new());
    };
    let of_mods = modrinth::loaders_for_kind(kind_for(&record, true))
        .map(|(_, loaders)| loaders)
        .unwrap_or_default();
    let settings = with_db(state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    let mut rows = with_db(state, |db| db.list_installed_mods(server_id))?;
    // Updating something turned off would turn it on again.
    rows.retain(|row| {
        content::is_enabled(&row.file_name) && installed_file_path(&dir, &row.file_name).is_ok()
    });
    let mut updates = soulshale_plugins::updates(&rows);
    rows.retain(|row| {
        !row.project_id
            .as_deref()
            .is_some_and(fogat_core::soulshale_plugins::is_listed)
    });
    for chunk in rows.chunks(6) {
        let found: Vec<Option<ModUpdate>> = std::thread::scope(|scope| {
            let tasks: Vec<_> = chunk
                .iter()
                .map(|row| {
                    let is_mod = dir.join("mods").join(&row.file_name).is_file();
                    let loaders = if is_mod { &of_mods } else { &own };
                    let version = &record.version;
                    scope.spawn(move || {
                        let project = row.project_id.as_ref()?;
                        let latest = if curseforge::is_curseforge(project) {
                            let catalog = catalog().ok()?;
                            let list = catalog
                                .versions(project, Some(version), loaders, None)
                                .ok()?;
                            let fits = |one: &modrinth::VersionInfo| {
                                cf_version_fits(one, version, loaders)
                                    && one.file_ending_in(".jar").is_ok()
                            };
                            list.iter()
                                .position(|one| fits(one) && one.version_type == "release")
                                .or_else(|| list.iter().position(fits))
                                .and_then(|index| list.into_iter().nth(index))?
                        } else {
                            modrinth::project_versions(project, version, loaders)
                                .ok()?
                                .into_iter()
                                .next()?
                        };
                        (row.version_id.as_deref() != Some(latest.id.as_str())).then(|| ModUpdate {
                            file_name: row.file_name.clone(),
                            version_number: latest.version_number,
                        })
                    })
                })
                .collect();
            tasks
                .into_iter()
                .map(|task| task.join().unwrap_or(None))
                .collect()
        });
        updates.extend(found.into_iter().flatten());
    }
    Ok(updates)
}

/// Where a server may have mods or plugins; the last one, only Soulshale.
const CONTENT_FOLDERS: [&str; 3] = ["mods", "plugins", "plugins/wasm"];

fn installed_file_path(dir: &Path, file_name: &str) -> Result<PathBuf, String> {
    if file_name.is_empty()
        || file_name.contains('/')
        || file_name.contains('\\')
        || file_name.contains("..")
    {
        return Err(format!("Invalid file name: {file_name}"));
    }
    for folder in CONTENT_FOLDERS {
        let candidate = dir.join(folder).join(file_name);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err(format!("That file is not installed: {file_name}"))
}

#[tauri::command]
async fn update_mod(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    file_name: String,
) -> Result<(), String> {
    let _guard = reserve(&state, server_id)?;
    let project_id = with_db(&state, |db| db.list_installed_mods(server_id))?
        .into_iter()
        .find(|r| r.file_name == file_name)
        .and_then(|r| r.project_id)
        .ok_or_else(|| {
            "This file has no known Modrinth project, so updates cannot be checked. Remove it and install it again."
                .to_string()
        })?;
    install_content(&app, &state, server_id, &project_id, None)
        .await
        .map(|_| ())
}

#[tauri::command]
async fn remove_mod(
    state: State<'_, AppState>,
    server_id: i64,
    file_name: String,
) -> Result<(), String> {
    let _guard = reserve(&state, server_id)?;
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    let path = installed_file_path(&dir, &file_name)?;
    let removed = tauri::async_runtime::spawn_blocking(move || throw_away(&dir, &path))
        .await
        .map_err(report)?;
    live::explained(&state, server_id, removed)?;
    with_db(&state, |db| db.delete_installed_mod(server_id, &file_name))
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MrpackOutcomeView {
    downloaded: i64,
    skipped: i64,
}

#[tauri::command]
async fn import_mrpack(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    mrpack_path: String,
) -> Result<MrpackOutcomeView, String> {
    let _guard = reserve(&state, server_id)?;
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    let path = PathBuf::from(mrpack_path);
    metrics::require_room(&app, server_id, vec![path.clone()]).await?;
    let mut progress = progress_for(app, server_id);
    let downloaded_by_fogat = path.starts_with(modpacks_dir(&state)).then(|| path.clone());
    let installed = with_db(&state, |db| db.list_installed_mods(server_id))?;
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let catalog = catalog()?;
        content::import_modpack(
            &catalog,
            &dir,
            kind_for(&record, true),
            &record.version,
            &path,
            &installed,
            &mut progress,
        )
        .map_err(report)
    })
    .await
    .map_err(report)??;
    with_db(&state, |db| {
        db.record_install(server_id, &outcome.files, &[])
    })?;
    if let Some(path) = downloaded_by_fogat {
        let _ = std::fs::remove_file(path);
    }
    Ok(MrpackOutcomeView {
        downloaded: outcome.downloaded as i64,
        skipped: outcome.skipped as i64,
    })
}

/// Installs the newest version of everything that has one, with one backup.
#[tauri::command]
async fn update_all_mods(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    file_names: Vec<String>,
) -> Result<usize, String> {
    let _guard = reserve(&state, server_id)?;
    let mut done = 0;
    for name in &file_names {
        // Read each time: updating one may already have updated another.
        let project = with_db(&state, |db| db.list_installed_mods(server_id))?
            .into_iter()
            .find(|row| &row.file_name == name)
            .and_then(|row| row.project_id);
        let Some(project) = project else { continue };
        install_content(&app, &state, server_id, &project, None)
            .await
            .map_err(|err| format!("{done} updated, but {name} could not be updated: {err}"))?;
        done += 1;
    }
    Ok(done)
}

#[tauri::command(async)]
fn set_mod_enabled(
    state: State<'_, AppState>,
    server_id: i64,
    file_name: String,
    enabled: bool,
) -> Result<(), String> {
    let _guard = reserve(&state, server_id)?;
    let dir = server_dir(&state, server_id)?;
    let path = installed_file_path(&dir, &file_name)?;
    if enabled && record_of(&state, server_id)?.kind == soulshale::KIND {
        fogat_core::soulshale_plugins::turn_on(&dir).map_err(report)?;
    }
    // Nothing is lost and it is undone the same way, so no backup is needed.
    let new_name = live::explained(
        &state,
        server_id,
        content::set_enabled(&path, enabled).map_err(report),
    )?;
    let known = with_db(&state, |db| db.list_installed_mods(server_id))?
        .into_iter()
        .find(|row| row.file_name == file_name);
    if let Some(mut row) = known.filter(|_| new_name != file_name) {
        row.file_name = new_name;
        with_db(&state, |db| {
            db.record_install(server_id, &[row], &[file_name])
        })?;
    }
    Ok(())
}

#[tauri::command]
async fn add_local_mods(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    paths: Vec<String>,
) -> Result<usize, String> {
    let _guard = reserve(&state, server_id)?;
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    let sources = paths.iter().map(PathBuf::from).collect();
    metrics::require_room(&app, server_id, sources).await?;
    let files = tauri::async_runtime::spawn_blocking(move || {
        let sources: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        let (mods, plugins): (Vec<_>, Vec<_>) =
            sources.into_iter().partition(|path| content::is_mod(path));
        let mut files = Vec::new();
        for (kind, sources) in [
            (kind_for(&record, true), mods),
            (record.kind.as_str(), plugins),
        ] {
            if !sources.is_empty() {
                files.extend(content::add_local(&dir, kind, &sources).map_err(report)?);
            }
        }
        Ok::<_, String>(files)
    })
    .await
    .map_err(report)??;
    // One that replaces a known file is no longer that Modrinth version.
    for file in &files {
        with_db(&state, |db| {
            db.delete_installed_mod(server_id, &file.file_name)
        })?;
    }
    Ok(files.len())
}

/// Looks up on Modrinth the files added by hand, by their hash, so they can
/// be updated like the rest. Returns how many were recognized.
#[tauri::command]
async fn identify_mods(app: AppHandle, server_id: i64) -> Result<usize, String> {
    blocking(app, move |state| identify(state, server_id)).await
}

fn identify(state: &AppState, server_id: i64) -> Result<usize, String> {
    let _guard = reserve(state, server_id)?;
    let dir = server_dir(state, server_id)?;
    let known = with_db(state, |db| db.list_installed_mods(server_id))?;
    let mut hashes = BTreeMap::new();
    for folder in ["mods", "plugins"] {
        for entry in std::fs::read_dir(dir.join(folder))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name().to_string_lossy().to_string();
            let is_known = known
                .iter()
                .any(|row| row.file_name == name && row.project_id.is_some());
            if content::is_content(&name) && !is_known && entry.path().is_file() {
                hashes.insert(content::sha1_of(&entry.path()).map_err(report)?, name);
            }
        }
    }
    if hashes.is_empty() {
        return Ok(0);
    }
    let list: Vec<String> = hashes.keys().cloned().collect();
    let found = modrinth::versions_by_sha1(&list).map_err(report)?;
    let mut rows = Vec::new();
    for (hash, version) in found {
        if let Some(name) = hashes.get(&hash) {
            rows.push(InstalledModRecord {
                file_name: name.clone(),
                title: modrinth::project_title(&version.project_id),
                project_id: Some(version.project_id),
                version_id: Some(version.id),
            });
        }
    }
    with_db(state, |db| db.record_install(server_id, &rows, &[]))?;
    Ok(rows.len())
}

fn modpacks_dir(state: &AppState) -> PathBuf {
    state.app_data.join("modpacks")
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ModpackDownload {
    path: String,
    info: content::PackInfo,
}

/// Downloads a version of a modpack and says what it needs. `download_id`
/// is negative: its progress is told like the one of a server, and no server
/// has a negative number.
#[tauri::command]
async fn download_modpack(
    app: AppHandle,
    download_id: i64,
    version_id: String,
) -> Result<ModpackDownload, String> {
    if download_id >= 0 {
        return Err("The download was cancelled.".to_string());
    }
    let handle = app.clone();
    blocking(app, move |state| {
        let stop = Arc::new(AtomicBool::new(false));
        pack_downloads(state)?.insert(download_id, Arc::clone(&stop));
        let mut progress = move |message: String| {
            let _ = handle.emit(
                "server-install-progress",
                InstallEvent {
                    server_id: download_id,
                    message,
                },
            );
        };
        let folder = modpacks_dir(state).join(download_id.unsigned_abs().to_string());
        let done =
            downloads::stoppable(&stop, || fetch_modpack(&folder, &version_id, &mut progress));
        pack_downloads(state)?.remove(&download_id);
        if done.is_err() {
            let _ = std::fs::remove_dir_all(&folder);
        }
        done
    })
    .await
}

fn pack_downloads(
    state: &AppState,
) -> Result<std::sync::MutexGuard<'_, HashMap<i64, Arc<AtomicBool>>>, String> {
    state
        .pack_downloads
        .lock()
        .map_err(|_| "Data is locked; try again.".to_string())
}

/// Stops a download, or deletes what it left if it had already ended.
#[tauri::command(async)]
fn discard_modpack(state: State<'_, AppState>, download_id: i64) -> Result<(), String> {
    if let Some(stop) = pack_downloads(&state)?.get(&download_id) {
        stop.store(true, Ordering::SeqCst);
        return Ok(());
    }
    if download_id < 0 {
        let folder = modpacks_dir(&state).join(download_id.unsigned_abs().to_string());
        let _ = std::fs::remove_dir_all(folder);
    }
    Ok(())
}

fn fetch_modpack(
    folder: &Path,
    version_id: &str,
    progress: fogat_core::mcjars::ProgressCallback<'_>,
) -> Result<ModpackDownload, String> {
    // Not named after what comes from the Internet.
    let (path, info) = if curseforge::is_curseforge(version_id) {
        let catalog = catalog()?;
        let version = catalog.server_pack(version_id).map_err(report)?;
        let file = version.file_ending_in(".zip").map_err(report)?;
        let path = folder.join("pack.zip");
        let sha1 = file.hashes.sha1.as_deref();
        catalog
            .download(&file.url, &path, file.size, sha1, progress)
            .map_err(report)?;
        let info = content::inspect_downloaded(&path, &version).map_err(report)?;
        (path, info)
    } else {
        let version = modrinth::version_by_id(version_id).map_err(report)?;
        let file = version.file_ending_in(".mrpack").map_err(report)?;
        let path = folder.join("pack.mrpack");
        downloads::download_file(
            &file.url,
            &path,
            file.size,
            file.hashes.sha256.as_deref(),
            file.hashes.sha1.as_deref(),
            file.hashes.sha512.as_deref(),
            progress,
        )
        .map_err(report)?;
        let info = content::inspect_pack(&path).map_err(report)?;
        (path, info)
    };
    Ok(ModpackDownload {
        path: path.to_string_lossy().to_string(),
        info,
    })
}

#[tauri::command(async)]
fn inspect_modpack(path: String) -> Result<content::PackInfo, String> {
    content::inspect_pack(Path::new(&path)).map_err(report)
}

fn server_dir(state: &AppState, server_id: i64) -> Result<PathBuf, String> {
    let record = record_of(state, server_id)?;
    let settings = with_db(state, |db| db.get_settings())?;
    Ok(dir_of(&record, &settings))
}

#[tauri::command(async)]
fn list_files(
    state: State<'_, AppState>,
    server_id: i64,
    folder: String,
) -> Result<Vec<files::FileEntry>, String> {
    files::list(&server_dir(&state, server_id)?, &folder).map_err(report)
}

#[tauri::command(async)]
fn read_file(
    state: State<'_, AppState>,
    server_id: i64,
    path: String,
) -> Result<files::TextFile, String> {
    files::read_text(&server_dir(&state, server_id)?, &path).map_err(report)
}

#[tauri::command(async)]
fn write_file(
    state: State<'_, AppState>,
    server_id: i64,
    path: String,
    text: String,
    revision: String,
) -> Result<files::TextFile, String> {
    let _guard = reserve(&state, server_id)?;
    files::write_text(&server_dir(&state, server_id)?, &path, &text, &revision).map_err(report)
}

#[tauri::command(async)]
fn create_file(
    state: State<'_, AppState>,
    server_id: i64,
    folder: String,
    name: String,
    is_dir: bool,
) -> Result<(), String> {
    let _guard = reserve(&state, server_id)?;
    files::create(&server_dir(&state, server_id)?, &folder, &name, is_dir).map_err(report)
}

#[tauri::command]
async fn rename_file(
    state: State<'_, AppState>,
    server_id: i64,
    path: String,
    name: String,
) -> Result<(), String> {
    let _guard = reserve(&state, server_id)?;
    let dir = server_dir(&state, server_id)?;
    let renamed = files::rename(&dir, &path, &name).map_err(report);
    live::explained(&state, server_id, renamed)
}

#[tauri::command]
async fn delete_file(
    state: State<'_, AppState>,
    server_id: i64,
    path: String,
) -> Result<(), String> {
    let _guard = reserve(&state, server_id)?;
    let dir = server_dir(&state, server_id)?;
    files::resolve_item(&dir, &path).map_err(report)?;
    let deleted =
        tauri::async_runtime::spawn_blocking(move || bin::put(&dir, &path).map_err(report))
            .await
            .map_err(report)?;
    live::explained(&state, server_id, deleted)
}

#[tauri::command]
async fn list_trash(app: AppHandle, server_id: i64) -> Result<Vec<bin::TrashItem>, String> {
    blocking(app, move |state| {
        Ok(bin::list(&server_dir(state, server_id)?))
    })
    .await
}

/// Returns where it ended up: its place may be taken.
#[tauri::command]
async fn restore_trash(app: AppHandle, server_id: i64, id: String) -> Result<String, String> {
    blocking(app, move |state| {
        let _guard = reserve(state, server_id)?;
        bin::restore(&server_dir(state, server_id)?, &id).map_err(report)
    })
    .await
}

#[tauri::command]
async fn delete_trash(app: AppHandle, server_id: i64, ids: Vec<String>) -> Result<(), String> {
    blocking(app, move |state| {
        let _guard = reserve(state, server_id)?;
        let dir = server_dir(state, server_id)?;
        ids.iter()
            .try_for_each(|id| bin::delete(&dir, id))
            .map_err(report)
    })
    .await
}

/// The text the person copied, for the editor's own menu.
#[cfg(desktop)]
#[tauri::command(async)]
fn read_clipboard() -> Result<String, String> {
    match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text()) {
        Ok(text) => Ok(text),
        // Empty, or something that is not text.
        Err(arboard::Error::ContentNotAvailable) => Ok(String::new()),
        // Its content never goes to the log, nor does this.
        Err(_) => Err("Could not read what was copied.".to_string()),
    }
}

#[tauri::command]
async fn upload_files(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    folder: String,
    paths: Vec<String>,
) -> Result<usize, String> {
    let _guard = reserve(&state, server_id)?;
    let dir = server_dir(&state, server_id)?;
    let sources: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    metrics::require_room(&app, server_id, sources.clone()).await?;
    tauri::async_runtime::spawn_blocking(move || {
        files::upload(&dir, &folder, &sources).map_err(report)
    })
    .await
    .map_err(report)?
}

#[tauri::command]
async fn list_worlds(app: AppHandle, server_id: i64) -> Result<Vec<worlds::WorldInfo>, String> {
    blocking(app, move |state| {
        worlds::list_worlds(&server_dir(state, server_id)?).map_err(report)
    })
    .await
}

/// Adds a world from the PC. Returns its name in the server.
#[tauri::command]
async fn install_world(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    path: String,
    activate: bool,
) -> Result<String, String> {
    let _guard = reserve(&state, server_id)?;
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    metrics::require_room(&app, server_id, vec![PathBuf::from(&path)]).await?;
    if activate {
        live::note_world(&state, server_id, &dir);
    }
    let mut progress = progress_for(app, server_id);
    tauri::async_runtime::spawn_blocking(move || {
        let source = Path::new(&path);
        let name = worlds::install_world(&dir, &record.kind, source, &mut progress)?;
        if activate {
            worlds::set_active(&dir, &name)?;
        }
        Ok(name)
    })
    .await
    .map_err(report)?
    .map_err(|err: fogat_core::CoreError| report(err))
}

/// Nothing is deleted: the world in use until now stays in its folder.
#[tauri::command(async)]
fn activate_world(state: State<'_, AppState>, server_id: i64, name: String) -> Result<(), String> {
    let _guard = reserve(&state, server_id)?;
    let dir = server_dir(&state, server_id)?;
    live::note_world(&state, server_id, &dir);
    worlds::set_active(&dir, &name).map_err(report)
}

#[tauri::command]
async fn delete_world(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    name: String,
) -> Result<(), String> {
    let _guard = reserve(&state, server_id)?;
    let dir = server_dir(&state, server_id)?;
    let folders = worlds::world_folders(&dir, &name).map_err(report)?;
    let open = live::has_open(&state, server_id, &dir, &name);
    let work = async {
        tauri::async_runtime::spawn_blocking(move || {
            folders
                .iter()
                .try_for_each(|folder| throw_away(&dir, folder))
        })
        .await
        .map_err(report)?
    };
    if open {
        live::while_off(&app, &state, server_id, work).await?;
    } else {
        work.await?;
    }
    let prefix = datapack_row(&name, "");
    for row in with_db(&state, |db| db.list_installed_mods(server_id))? {
        if row.file_name.starts_with(&prefix) {
            with_db(&state, |db| {
                db.delete_installed_mod(server_id, &row.file_name)
            })?;
        }
    }
    Ok(())
}

/// Datapacks share the table of mods, told apart by the start of their name.
const DATAPACK_ROW: &str = "datapacks/";

fn datapack_row(world: &str, file_name: &str) -> String {
    format!("{DATAPACK_ROW}{world}/{file_name}")
}

/// What Fogat knows about the datapacks of a world, by their file name.
fn known_datapacks(
    state: &AppState,
    server_id: i64,
    world: &str,
) -> Result<Vec<InstalledModRecord>, String> {
    let prefix = datapack_row(world, "");
    let rows = with_db(state, |db| db.list_installed_mods(server_id))?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let file_name = row.file_name.strip_prefix(&prefix)?.to_string();
            Some(InstalledModRecord { file_name, ..row })
        })
        .collect())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DatapackView {
    #[serde(flatten)]
    info: worlds::DatapackInfo,
    title: Option<String>,
    project_id: Option<String>,
}

#[tauri::command]
async fn list_datapacks(
    app: AppHandle,
    server_id: i64,
    world: String,
) -> Result<Vec<DatapackView>, String> {
    blocking(app, move |state| {
        let known = known_datapacks(state, server_id, &world)?;
        let packs = worlds::list_datapacks(&server_dir(state, server_id)?, &world);
        Ok(packs
            .map_err(report)?
            .into_iter()
            .map(|info| {
                let row = known.iter().find(|row| row.file_name == info.file_name);
                DatapackView {
                    title: row.and_then(|row| row.title.clone()),
                    project_id: row.and_then(|row| row.project_id.clone()),
                    info,
                }
            })
            .collect())
    })
    .await
}

#[tauri::command]
async fn install_datapack(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    world: String,
    version_id: String,
) -> Result<(), String> {
    let _guard = reserve(&state, server_id)?;
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);
    let installed = known_datapacks(&state, server_id, &world)?;
    let dest = worlds::datapacks_dir(&dir, &world).map_err(report)?;
    let mut progress = progress_for(app.clone(), server_id);
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let catalog = if curseforge::is_curseforge(&version_id) {
            Some(catalog().map_err(fogat_core::CoreError::message)?)
        } else {
            None
        };
        let version = match &catalog {
            Some(catalog) => catalog.file("", &version_id)?,
            None => modrinth::version_by_id(&version_id)?,
        };
        require_room_for_new(&app.state(), server_id, &version, ".zip", &installed)
            .map_err(fogat_core::CoreError::message)?;
        let game = &record.version;
        content::install_datapack(
            catalog.as_ref(),
            &dir,
            dest,
            &version,
            game,
            &installed,
            &mut progress,
        )
    })
    .await
    .map_err(report)?
    .map_err(report)?;
    let rows: Vec<InstalledModRecord> = outcome
        .files
        .into_iter()
        .map(|file| InstalledModRecord {
            file_name: datapack_row(&world, &file.file_name),
            ..file
        })
        .collect();
    let replaced: Vec<String> = outcome
        .replaced
        .iter()
        .map(|name| datapack_row(&world, name))
        .collect();
    with_db(&state, |db| db.record_install(server_id, &rows, &replaced))
}

#[tauri::command]
async fn add_datapacks(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    world: String,
    paths: Vec<String>,
) -> Result<usize, String> {
    let _guard = reserve(&state, server_id)?;
    let dir = server_dir(&state, server_id)?;
    let sources: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    // One with the same name is replaced, and it is no longer the one of Modrinth.
    let rows: Vec<InstalledModRecord> = sources
        .iter()
        .filter_map(|path| path.file_name())
        .map(|name| InstalledModRecord {
            file_name: datapack_row(&world, &name.to_string_lossy()),
            project_id: None,
            version_id: None,
            title: None,
        })
        .collect();
    metrics::require_room(&app, server_id, sources.clone()).await?;
    let added = tauri::async_runtime::spawn_blocking(move || {
        worlds::add_datapacks(&dir, &world, &sources).map_err(report)
    })
    .await
    .map_err(report)??;
    with_db(&state, |db| db.record_install(server_id, &rows, &[]))?;
    Ok(added)
}

#[tauri::command]
async fn remove_datapack(
    state: State<'_, AppState>,
    server_id: i64,
    world: String,
    file_name: String,
) -> Result<(), String> {
    let _guard = reserve(&state, server_id)?;
    let dir = server_dir(&state, server_id)?;
    let path = worlds::datapack_path(&dir, &world, &file_name).map_err(report)?;
    tauri::async_runtime::spawn_blocking(move || throw_away(&dir, &path))
        .await
        .map_err(report)??;
    let row = datapack_row(&world, &file_name);
    with_db(&state, |db| db.delete_installed_mod(server_id, &row))
}

#[tauri::command(async)]
fn list_config_files(state: State<'_, AppState>, server_id: i64) -> Result<Vec<String>, String> {
    Ok(files::config_files(&server_dir(&state, server_id)?))
}

#[tauri::command(async)]
fn known_players(
    state: State<'_, AppState>,
    server_id: i64,
) -> Result<Vec<players::KnownPlayer>, String> {
    let online = state.processes.status(server_id).players;
    Ok(players::known_players(
        &server_dir(&state, server_id)?,
        &online,
    ))
}

#[tauri::command(async)]
fn player_action(
    state: State<'_, AppState>,
    server_id: i64,
    action: players::PlayerAction,
    name: String,
    value: String,
) -> Result<(), String> {
    people::act_on(&state, server_id, action, &name, &value, None)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TunnelStatus {
    linked: bool,
    connected: bool,
}

fn tunnel_key(server_id: i64) -> String {
    format!("tunnel_{server_id}")
}

fn tunnel_enabled(state: &AppState, server_id: i64) -> bool {
    with_db(state, |db| db.get_meta(&tunnel_key(server_id)))
        .ok()
        .flatten()
        .is_some_and(|v| v == "1")
}

#[tauri::command]
async fn tunnel_status(state: State<'_, AppState>) -> Result<TunnelStatus, String> {
    Ok(TunnelStatus {
        linked: state.tunnel.is_linked().await.map_err(report)?,
        connected: state.tunnel.is_connected().await,
    })
}

/// Connects to playit in the background. Servers are useful without it: a
/// failure is only logged, and the Friends tab shows that it is not connected.
fn connect_tunnel(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        for pause in [5, 15, 60, 0] {
            match state.tunnel.start_agent().await {
                Ok(()) => return,
                Err(err) => report(err),
            };
            tokio::time::sleep(Duration::from_secs(pause)).await;
        }
    });
}

/// Opens playit's website so the person approves Fogat in their account.
#[tauri::command]
fn tunnel_link_start() -> Result<Claim, String> {
    let claim = TunnelManager::new_claim();
    open_in_system(&claim.url)?;
    Ok(claim)
}

#[tauri::command]
async fn tunnel_link_check(
    state: State<'_, AppState>,
    code: String,
) -> Result<ClaimStatus, String> {
    let status = state.tunnel.check_claim(&code).await.map_err(report)?;
    if status == ClaimStatus::Linked {
        // playit's website waits for this to finish its setup.
        // The account is linked anyway; creating the address tries again.
        let _ = state.tunnel.start_agent().await.map_err(report);
    }
    Ok(status)
}

#[tauri::command]
async fn tunnel_unlink(state: State<'_, AppState>) -> Result<(), String> {
    state.tunnel.unlink().await.map_err(report)?;
    for server in with_db(&state, |db| db.list_servers())? {
        with_db(&state, |db| db.set_meta(&tunnel_key(server.id), "0"))?;
    }
    Ok(())
}

#[tauri::command]
async fn tunnel_info(
    state: State<'_, AppState>,
    server_id: i64,
) -> Result<Option<TunnelInfo>, String> {
    state.tunnel.info(server_id).await.map_err(report)
}

/// Gives the server a public address and connects it.
#[tauri::command]
async fn tunnel_enable(state: State<'_, AppState>, server_id: i64) -> Result<TunnelInfo, String> {
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let port = properties::server_port(&dir_of(&record, &settings));
    let info = state.tunnel.enable(server_id, port).await.map_err(report)?;
    with_db(&state, |db| db.set_meta(&tunnel_key(server_id), "1"))?;
    Ok(info)
}

/// Removes the public address: nobody can join from outside any more.
#[tauri::command]
async fn tunnel_disable(state: State<'_, AppState>, server_id: i64) -> Result<(), String> {
    state.tunnel.delete(server_id).await.map_err(report)?;
    with_db(&state, |db| db.set_meta(&tunnel_key(server_id), "0"))
}

/// Scheduled backups, also with the server running.
fn run_scheduled_backups(app: &AppHandle, state: &AppState) {
    let Ok(settings) = with_db(state, |db| db.get_settings()) else {
        return;
    };
    // A phone has little room: there they are only made by hand or with a task.
    if cfg!(mobile) || settings.backups_interval_hours <= 0 {
        return;
    }
    let Ok(servers) = with_db(state, |db| db.list_servers()) else {
        return;
    };
    for record in servers.iter().filter(|r| r.installed) {
        let now = backups::epoch_now();
        let key = format!("last_scheduled_{}", record.id);
        let last = with_db(state, |db| db.get_meta(&key))
            .ok()
            .flatten()
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
        if now - last < settings.backups_interval_hours.saturating_mul(3600) {
            continue;
        }
        let status = state.processes.status(record.id);
        if status.running && !status.ready {
            continue;
        }
        // Busy now: the next round will try again.
        let Ok(_guard) = reserve(state, record.id) else {
            continue;
        };
        if metrics::require_storage(state, record.id, 0).is_err() {
            metrics::backup_skipped(app, state, record.id);
            // Tried again in ten minutes, without measuring every round.
            let again = now - settings.backups_interval_hours.saturating_mul(3600) + 600;
            let _ = with_db(state, |db| db.set_meta(&key, &again.to_string()));
            continue;
        }
        metrics::backup_fits(state, record.id);
        let dir = dir_of(record, &settings);
        let result = with_db(state, |db| db.manifest(record.id)).and_then(|manifest| {
            make_backup(
                &state.processes,
                record.id,
                &manifest,
                &dir,
                "scheduled",
                Some(settings.backup_limits()),
                &mut |_| {},
            )
            .map_err(report)
        });
        if result.is_ok() {
            let _ = with_db(state, |db| db.set_meta(&key, &now.to_string()));
        }
    }
}

/// The program that keeps a server on: this same one, in a place where an
/// update does not take it away.
#[cfg(desktop)]
fn keeper_program(folder: &Path) -> Result<PathBuf, fogat_core::CoreError> {
    let failed = |err: std::io::Error| {
        fogat_core::CoreError::message(format!("Failed to start the server: {err}"))
    };
    // What an AppImage has inside is only there while it is open.
    if let Some(image) = std::env::var_os("APPIMAGE").filter(|_| cfg!(target_os = "linux")) {
        return Ok(image.into());
    }
    let program = std::env::current_exe().map_err(failed)?;
    if !cfg!(windows) {
        return Ok(program);
    }
    // Windows does not replace a program in use, and the installer closes
    // everything called like Fogat.
    let size = std::fs::metadata(&program).map_err(failed)?.len();
    let name = format!("fogat-keeper-{}-{size}.exe", env!("CARGO_PKG_VERSION"));
    let copy = folder.join(&name);
    if std::fs::metadata(&copy).is_ok_and(|m| m.len() == size) {
        return Ok(copy);
    }
    std::fs::create_dir_all(folder).map_err(failed)?;
    // Those of other versions, except the ones still in use.
    for old in std::fs::read_dir(folder).map_err(failed)?.flatten() {
        let _ = std::fs::remove_file(old.path());
    }
    let draft = folder.join("fogat-keeper.tmp");
    std::fs::copy(&program, &draft).map_err(failed)?;
    std::fs::rename(&draft, &copy).map_err(failed)?;
    Ok(copy)
}

/// Opens what Fogat keeps and starts everything that works by itself.
fn begin(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let app_dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(&app_dir)?;
    logs::init(&app_dir.join("logs"));
    logs::info(concat!("Fogat ", env!("CARGO_PKG_VERSION"), " started"));
    let default_servers_dir = app_dir.join("servers").to_string_lossy().into_owned();
    let db = Database::open(&app_dir.join("fogat.db"), default_servers_dir)
        .map_err(|err| -> Box<dyn std::error::Error> { err.to_string().into() })?;
    // Modpacks downloaded for something that was not finished.
    let _ = std::fs::remove_dir_all(app_dir.join("modpacks"));
    let _ = std::fs::remove_dir_all(app_dir.join("downloads"));
    let handle = app.app_handle().clone();
    let on_line = Arc::new(move |server_id, line| {
        remote::on_line(&handle, server_id, &line);
        #[cfg(mobile)]
        phone::on_line(&handle, server_id, &line);
        let _ = handle.emit("server-console", ConsoleEvent { server_id, line });
    });
    #[cfg(desktop)]
    let programs = app_dir.join("keeper");
    #[cfg(desktop)]
    let launcher =
        Arc::new(move |order: &keeper::Order| keeper::launch(&keeper_program(&programs)?, order));
    #[cfg(mobile)]
    let launcher = Arc::new(|order: &keeper::Order| keeper::launch(&java::runner()?, order));
    let processes = ProcessManager::new(app_dir.join("running"), launcher, on_line);
    let on = processes.find_running().len();
    if on > 0 {
        logs::info(&format!("{on} servers stayed on"));
    }
    let for_waking = app.app_handle().clone();
    app.manage(AppState {
        db: Mutex::new(db),
        processes,
        app_data: app_dir,
        busy: Arc::default(),
        tunnel: TunnelManager::default(),
        public: XeroTunnel::default(),
        usage: UsageMonitor::default(),
        opened: live::Opened::default(),
        metrics: metrics::Monitor::default(),
        diagnosis: diagnosis::Desk::default(),
        recoveries: Mutex::default(),
        trials: trying::Trials::default(),
        closing: AtomicBool::new(false),
        leaving: AtomicBool::new(false),
        sleepers: Sleepers::new(Arc::new(move |id| sleeping::wake(&for_waking, id))),
        discord: discord::Discord::default(),
        pack_downloads: Mutex::default(),
    });
    #[cfg(desktop)]
    closing::setup_menu(app.handle())?;
    #[cfg(desktop)]
    if let Err(err) = closing::setup_tray(app.handle()) {
        logs::error(&format!("The tray icon could not be shown: {err}"));
    }
    #[cfg(target_os = "macos")]
    closing::answer_the_dock(app.handle());
    // In case the page never says that it is there.
    let unseen = app.app_handle().clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(5));
        if let Some(window) = unseen.get_webview_window("main") {
            if !window.is_visible().unwrap_or(false) {
                let _ = window.show();
            }
        }
    });
    let state = app.state::<AppState>();
    let servers = with_db(&state, |db| db.list_servers()).unwrap_or_default();
    // Those of before had a number. Nothing works with them yet.
    for server in &servers {
        name_folder(&state, server.id);
    }
    if servers.iter().any(|s| tunnel_enabled(&state, s.id)) {
        connect_tunnel(app.handle().clone());
    }
    // Before anything starts a server: what is on now is not news.
    discord::begin(app.handle());
    automation::begin(app.handle());
    awake::begin(app.handle());
    sleeping::begin(app.handle());
    inviting::begin(app.handle());
    public::begin(app.handle());
    remote::begin(app.handle());
    #[cfg(desktop)]
    far::begin(app.handle());
    #[cfg(desktop)]
    shared::begin(app.handle());
    Ok(())
}

/// What the page can ask for. A phone has all of it, but what only a computer has.
fn commands() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        list_server_states,
        console_history,
        local_address,
        rename_server,
        delete_server,
        change_version,
        reinstall_server,
        change_software,
        open_logs_dir,
        open_link,
        set_whitelist,
        inspect_server_folder,
        check_mod_updates,
        content_icons,
        listed_plugins::listed_plugins,
        listed_plugins::open_listed_plugin,
        soulshale_plugins::soulshale_catalogue,
        soulshale_plugins::open_soulshale_plugin,
        soulshale_plugins::soulshale_plugins_on,
        soulshale_plugins::turn_on_soulshale_plugins,
        tunnel_status,
        tunnel_link_start,
        tunnel_link_check,
        tunnel_unlink,
        tunnel_info,
        tunnel_enable,
        tunnel_disable,
        addons::official_bedrock_problem,
        catalog_content::install_from_curseforge,
        addons::list_addons,
        addons::add_addons,
        addons::set_addon_active,
        addons::remove_addon,
        bedrock::bedrock_status,
        #[cfg(desktop)]
        updates::find_update,
        #[cfg(desktop)]
        updates::install_update,
        hosting::hosting_servers,
        hosting::hosting_connect,
        hosting::hosting_disconnect,
        hosting::hosting_contents,
        hosting::hosting_cancel,
        hosting::hosting_move,
        repairs::find_repairs,
        repairs::apply_repair,
        trying::update_checked,
        trying::cancel_update,
        inviting::get_invitation,
        inviting::share_invitation,
        inviting::get_page,
        inviting::save_page,
        inviting::add_page_image,
        inviting::page_image,
        bedrock::bedrock_has_update,
        bedrock::bedrock_enable,
        bedrock::bedrock_disable,
        public::public_status,
        public::public_overview,
        public::public_measure,
        public::public_claim,
        public::public_release,
        public::public_names,
        public::public_create,
        public::public_assign,
        public::public_delete,
        public::feedback_files,
        public::send_feedback,
        public::public_account,
        public::public_discord,
        public::public_discord_cancel,
        remote::remote_overview,
        remote::remote_invite,
        remote::remote_stop_inviting,
        remote::remote_decide,
        remote::remote_set_role,
        remote::remote_rename,
        remote::remote_remove,
        #[cfg(desktop)]
        far::far_list,
        #[cfg(desktop)]
        far::far_ask,
        #[cfg(desktop)]
        far::far_retry,
        #[cfg(desktop)]
        far::far_forget,
        #[cfg(desktop)]
        shared::shared_list,
        #[cfg(desktop)]
        shared::shared_answer,
        #[cfg(desktop)]
        shared::shared_offer,
        #[cfg(desktop)]
        shared::shared_take,
        #[cfg(desktop)]
        shared::shared_enter,
        #[cfg(desktop)]
        shared::shared_cancel,
        guests::guests_overview,
        guests::guest_save,
        guests::guest_link,
        guests::guest_link_remove,
        guests::guest_remove,
        guests::guest_forget_device,
        #[cfg(desktop)]
        app_icon::set_app_icon,
        discord::discord_state,
        discord::discord_save,
        discord::discord_texts,
        discord::discord_set_address,
        discord::discord_remove_address,
        discord::discord_test,
        duplicate::duplicate_server,
        network::network_state,
        network::network_save_port,
        network::network_remove_port,
        network::network_maps,
        network::network_share_map,
        network::network_hide_map,
        network::network_open_map,
        #[cfg(desktop)]
        closing::force_exit,
        #[cfg(desktop)]
        closing::close_app,
        list_servers,
        create_server,
        get_settings,
        save_settings,
        set_welcome_tour,
        get_server_state,
        list_versions,
        list_javas,
        install_java,
        detect_java,
        set_java_path,
        install_server,
        inspect_server_jar,
        use_server_jar,
        start_server,
        stop_server,
        restart_server,
        send_console_command,
        get_startup,
        preview_startup,
        read_startup_command,
        save_startup,
        metrics::server_metrics,
        diagnosis::diagnosis_state,
        diagnosis::diagnosis_install,
        diagnosis::diagnosis_run,
        metrics::storage_status,
        metrics::set_storage_limit,
        list_schedules,
        save_schedule,
        delete_schedule,
        run_schedule,
        memory_info,
        open_server_dir,
        accept_eula,
        get_properties,
        save_properties,
        list_players,
        add_player,
        remove_player,
        import_server,
        list_backups,
        create_backup,
        read_gamerules,
        save_gamerules,
        restore_backup,
        delete_backup,
        lock_backup,
        search_content,
        list_content_versions,
        list_worlds,
        install_world,
        activate_world,
        delete_world,
        list_datapacks,
        install_datapack,
        add_datapacks,
        remove_datapack,
        install_mod,
        list_installed_mods,
        update_mod,
        remove_mod,
        import_mrpack,
        update_all_mods,
        set_mod_enabled,
        add_local_mods,
        identify_mods,
        download_modpack,
        discard_modpack,
        inspect_modpack,
        list_files,
        read_file,
        write_file,
        create_file,
        rename_file,
        delete_file,
        list_trash,
        restore_trash,
        delete_trash,
        #[cfg(desktop)]
        read_clipboard,
        upload_files,
        list_config_files,
        known_players,
        people::player_skin,
        people::player_state,
        people::remove_player_item,
        people::player_history,
        people::item_looks,
        people::item_list,
        player_action,
        #[cfg(mobile)]
        phone::here_battery,
        #[cfg(mobile)]
        phone::here_ask_battery,
        #[cfg(mobile)]
        phone::here_log,
        #[cfg(mobile)]
        phone::here_take_in,
        #[cfg(mobile)]
        phone::here_drop_taken,
        #[cfg(mobile)]
        phone::here_game_piece,
        #[cfg(mobile)]
        phone::here_game_files,
        #[cfg(mobile)]
        phone::here_bars,
        #[cfg(mobile)]
        phone::here_line,
        #[cfg(mobile)]
        phone::here_say,
        #[cfg(mobile)]
        phone::here_hang_up,
        #[cfg(mobile)]
        phone::here_web,
        #[cfg(mobile)]
        phone::here_session,
        #[cfg(mobile)]
        phone::here_notices,
        #[cfg(mobile)]
        phone::here_notices_on,
        #[cfg(mobile)]
        phone::here_share,
        #[cfg(mobile)]
        phone::here_notices_off,
        #[cfg(mobile)]
        phone::here_notice_texts,
        #[cfg(mobile)]
        phone::here_opened,
        #[cfg(mobile)]
        phone::here_open,
        #[cfg(mobile)]
        phone::here_ask,
        #[cfg(mobile)]
        phone::here_place,
        #[cfg(mobile)]
        phone::here_allow,
        #[cfg(mobile)]
        phone::here_allowed,
        #[cfg(mobile)]
        phone::here_disallow
    ]
}

/// Fogat on a computer.
#[cfg(desktop)]
pub fn run(context: tauri::Context) {
    // Before anything else: here it is not Fogat, but what keeps a server on.
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == keeper::ARGUMENT)
    {
        std::process::exit(keeper::run());
    }
    // Nor here: it is the Linux where the Bedrock server runs on a Mac.
    #[cfg(target_os = "macos")]
    fogat_linux::run_if_asked();
    let builder = tauri::Builder::default();
    // Opening it again shows the one in the background. macOS does it by itself.
    // One under development may be open next to the installed one.
    #[cfg(not(target_os = "macos"))]
    let builder = if cfg!(debug_assertions) {
        builder
    } else {
        builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            closing::show(app);
        }))
    };
    let app = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(begin)
        // Hidden until there is something to see: it would be a white window.
        .on_page_load(|webview, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                let _ = webview.window().show();
            }
        })
        .on_window_event(closing::on_window_event)
        .invoke_handler(commands())
        .build(context);

    let app = match app {
        Ok(app) => app,
        Err(err) => {
            eprintln!("Fogat failed to start: {err}");
            std::process::exit(1);
        }
    };

    app.run(closing::on_run_event);
}
