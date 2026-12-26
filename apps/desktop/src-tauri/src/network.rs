//! What a server shows to the Internet besides the game: its web map at
//! `https://name.xero.lol/map`, and additional ports that lead to plugins.

use super::*;
use fogat_core::network::{self, Map, MapState};
use fogat_tunnel::xero::Forward;
use fogat_tunnel::{names, ports};

fn key(server_id: i64) -> String {
    format!("network_{server_id}")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    #[serde(flatten)]
    forward: Forward,
    label: String,
    /// The one of the voice chat, which tells players about it.
    #[serde(default)]
    voice: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Config {
    map: bool,
    ports: Vec<Entry>,
    /// Fogat wrote an address in the voice chat's settings.
    voice_told: bool,
}

fn config_of(state: &AppState, server_id: i64) -> Config {
    with_db(state, |db| db.get_meta(&key(server_id)))
        .ok()
        .flatten()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save(state: &AppState, server_id: i64, config: &Config) -> Result<(), String> {
    let text = serde_json::to_string(config).map_err(report)?;
    with_db(state, |db| db.set_meta(&key(server_id), &text))
}

/// The port of its map and its additional ones, for the tunnel.
pub fn opened(state: &AppState, server_id: i64, dir: &Path) -> (Option<u16>, Vec<Forward>) {
    let config = config_of(state, server_id);
    let map = network::map(dir).filter(|_| config.map).map(|map| map.port);
    (map, config.ports.iter().map(|e| e.forward).collect())
}

/// Ports for maps and voices that the other servers of this PC have.
fn used_by_others(state: &AppState, server_id: i64) -> Result<Vec<u16>, String> {
    let settings = with_db(state, |db| db.get_settings())?;
    let mut used = Vec::new();
    for other in with_db(state, |db| db.list_servers())? {
        if other.id != server_id && other.installed {
            let dir = dir_of(&other, &settings);
            used.extend(network::map(&dir).map(|map| map.port));
            used.extend(network::voice_port(&dir));
            used.extend(fogat_core::import::own_ports(&dir));
        }
    }
    Ok(used)
}

/// Keeps the voice chat's settings equal to what the server has now: its name
/// may have changed, or the port may be gone.
fn settle_voice(state: &AppState, record: &ServerRecord, dir: &Path) -> Result<(), String> {
    let mut config = config_of(state, record.id);
    let entry = config.ports.iter().position(|e| e.voice);
    if entry.is_none() && !config.voice_told || network::voice_port(dir).is_none() {
        return Ok(());
    }
    let name = public::name_of(state, record.id);
    let address = entry
        .zip(name)
        .map(|(e, name)| {
            let public = config.ports[e].forward.public;
            format!("{name}.{}:{public}", names::DOMAIN)
        })
        .unwrap_or_default();
    let used = used_by_others(state, record.id)?;
    let local = network::prepare_voice(dir, &address, &used).map_err(report)?;
    if let Some(e) = entry {
        config.ports[e].forward.local = local;
    }
    config.voice_told = !address.is_empty();
    save(state, record.id, &config)
}

/// Before a server starts. The game comes first: a failure here is only logged.
pub fn settle(state: &AppState, record: &ServerRecord, dir: &Path) {
    let _ = settle_voice(state, record, dir);
    if config_of(state, record.id).map {
        let used = used_by_others(state, record.id).unwrap_or_default();
        if let Err(err) = network::prepare_map(dir, &used, false) {
            report(err);
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortView {
    public: u16,
    /// Nothing until somebody says where it leads: it came with the name.
    local: Option<u16>,
    tcp: bool,
    udp: bool,
    label: String,
    voice: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Network {
    /// Its name under xero.lol; without one there is nothing to open.
    name: Option<String>,
    map: Option<MapState>,
    shared: bool,
    ports: Vec<PortView>,
    limit: usize,
    /// The voice chat's port, when it is installed.
    voice: Option<u16>,
}

fn dir_and_record(state: &AppState, server_id: i64) -> Result<(PathBuf, ServerRecord), String> {
    let record = record_of(state, server_id)?;
    let settings = with_db(state, |db| db.get_settings())?;
    Ok((dir_of(&record, &settings), record))
}

#[tauri::command]
pub async fn network_state(state: State<'_, AppState>, server_id: i64) -> Result<Network, String> {
    let (dir, _) = dir_and_record(&state, server_id)?;
    let name = public::name_of(&state, server_id);
    let mut mine = Vec::new();
    if name.is_some() {
        let known = state.public.overview().await.map_err(report)?;
        mine = known.ports;
        mine.retain(|p| Some(&p.name) == name.as_ref());
    }
    let mut config = config_of(&state, server_id);
    // Those that went away with another name or from another PC
    let before = config.ports.len();
    config
        .ports
        .retain(|e| mine.iter().any(|p| p.port == e.forward.public));
    if name.is_some() && config.ports.len() != before {
        save(&state, server_id, &config)?;
    }
    let ports = mine
        .iter()
        .map(
            |p| match config.ports.iter().find(|e| e.forward.public == p.port) {
                Some(e) => PortView {
                    public: p.port,
                    local: Some(e.forward.local),
                    tcp: e.forward.tcp,
                    udp: e.forward.udp,
                    label: e.label.clone(),
                    voice: e.voice,
                },
                None => PortView {
                    public: p.port,
                    local: None,
                    tcp: false,
                    udp: false,
                    label: String::new(),
                    voice: false,
                },
            },
        )
        .collect();
    Ok(Network {
        name,
        map: network::map(&dir),
        shared: config.map,
        ports,
        limit: ports::PER_NAME,
        voice: network::voice_port(&dir),
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortInput {
    /// The one to change; without it, a new one is taken.
    public: Option<u16>,
    local: u16,
    tcp: bool,
    udp: bool,
    label: String,
    voice: bool,
}

fn check(input: &PortInput, dir: &Path) -> Result<(), String> {
    if !input.tcp && !input.udp {
        return Err("Choose TCP, UDP or both.".to_string());
    }
    if !network::may_open(input.local) {
        return Err(
            "That port cannot be opened to the Internet: it belongs to the system, a database or remote control."
                .to_string(),
        );
    }
    let game = properties::server_port(dir);
    if input.tcp && input.local == game {
        return Err("That is the port of the game, which is already open.".to_string());
    }
    let rcon = properties::read_properties(dir).unwrap_or_default();
    if rcon.get("rcon.port").and_then(|p| p.parse().ok()) == Some(input.local) {
        return Err(
            "That port cannot be opened to the Internet: it belongs to the system, a database or remote control."
                .to_string(),
        );
    }
    Ok(())
}

/// Takes an additional port, or changes where one leads.
#[tauri::command]
pub async fn network_save_port(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    mut port: PortInput,
) -> Result<(), String> {
    let (dir, _) = dir_and_record(&state, server_id)?;
    if port.voice {
        let voice = network::voice_port(&dir)
            .ok_or_else(|| "This server has no voice chat installed.".to_string())?;
        (port.local, port.tcp, port.udp) = (voice, false, true);
    }
    check(&port, &dir)?;
    let name = public::name_of(&state, server_id)
        .ok_or_else(|| "Give the server a public address first.".to_string())?;
    let public = match port.public {
        Some(public) => {
            let known = state.public.overview().await.map_err(report)?.ports;
            if !known.iter().any(|p| p.port == public && p.name == name) {
                return Err("That port no longer belongs to this server.".to_string());
            }
            public
        }
        None => state.public.add_port(&name).await.map_err(report)?,
    };
    let entry = Entry {
        forward: Forward {
            public,
            local: port.local,
            tcp: port.tcp,
            udp: port.udp,
        },
        label: port.label.trim().chars().take(40).collect(),
        voice: port.voice,
    };
    blocking(app, move |state| {
        let mut config = config_of(state, server_id);
        config
            .ports
            .retain(|e| e.forward.public != public && !(entry.voice && e.voice));
        config.ports.push(entry);
        save(state, server_id, &config)?;
        let (dir, record) = dir_and_record(state, server_id)?;
        settle_voice(state, &record, &dir)
    })
    .await
}

#[tauri::command]
pub async fn network_remove_port(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    public: u16,
) -> Result<(), String> {
    record_of(&state, server_id)?;
    let known = state.public.overview().await.map_err(report)?.ports;
    let name = public::name_of(&state, server_id);
    let mine = |p: &ports::Port| p.port == public && Some(&p.name) == name.as_ref();
    if known.iter().any(mine) {
        state.public.remove_port(public).await.map_err(report)?;
    }
    blocking(app, move |state| {
        let mut config = config_of(state, server_id);
        config.ports.retain(|e| e.forward.public != public);
        save(state, server_id, &config)?;
        let (dir, record) = dir_and_record(state, server_id)?;
        settle_voice(state, &record, &dir)
    })
    .await
}

/// The maps this server can have, without the versions that do not fit it.
#[tauri::command]
pub async fn network_maps(app: AppHandle, server_id: i64) -> Result<Vec<Map>, String> {
    blocking(app, move |state| {
        let record = record_of(state, server_id)?;
        let Ok((_, loaders)) = modrinth::loaders_for_kind(&record.kind) else {
            return Ok(Vec::new());
        };
        let mut fit = Vec::new();
        for map in network::MAPS {
            let found = modrinth::project_versions(map.project(), &record.version, &loaders)
                .map_err(report)?;
            if !found.is_empty() {
                fit.push(map);
            }
        }
        Ok(fit)
    })
    .await
}

/// Shares the map, installing it first if a kind is given. `consent` is what
/// the person has said about downloading Minecraft's textures.
#[tauri::command]
pub async fn network_share_map(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    install: Option<Map>,
    consent: bool,
) -> Result<(), String> {
    if let Some(map) = install {
        require_stopped(&state, server_id)?;
        let _guard = reserve(&state, server_id)?;
        install_content(&app, &state, server_id, map.project(), None).await?;
    }
    blocking(app, move |state| {
        let (dir, _) = dir_and_record(state, server_id)?;
        let used = used_by_others(state, server_id)?;
        let map = network::prepare_map(&dir, &used, consent).map_err(report)?;
        if map.needs_consent {
            return Err("BlueMap cannot draw the map without Minecraft's textures.".to_string());
        }
        let mut config = config_of(state, server_id);
        config.map = true;
        save(state, server_id, &config)
    })
    .await
}

#[tauri::command(async)]
pub fn network_hide_map(state: State<'_, AppState>, server_id: i64) -> Result<(), String> {
    let mut config = config_of(&state, server_id);
    config.map = false;
    save(&state, server_id, &config)
}

/// Opens the map in the browser: the shared one, or the one of this PC.
#[tauri::command(async)]
pub fn network_open_map(
    state: State<'_, AppState>,
    server_id: i64,
    shared: bool,
) -> Result<(), String> {
    let (dir, _) = dir_and_record(&state, server_id)?;
    let url = match (shared, public::name_of(&state, server_id)) {
        (true, Some(name)) => format!("https://{name}.{}/map/", names::DOMAIN),
        _ => {
            let map = network::map(&dir)
                .ok_or_else(|| "This server has no web map installed.".to_string())?;
            format!("http://127.0.0.1:{}/", map.port)
        }
    };
    open_in_system(url)
}
