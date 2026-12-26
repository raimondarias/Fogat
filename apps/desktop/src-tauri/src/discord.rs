//! Tells a Discord channel what happens in a server. The webhook address is kept
//! in the system's secure storage and never goes back to the interface.

use super::*;
use fogat_core::discord::{self, Events, Happening, Outbox, SendError, Texts, Webhook};
use fogat_tunnel::{KeyStore, NamedKeyStore};
use std::time::Instant;

/// Lines that come this close go in one message.
const TOGETHER: Duration = Duration::from_secs(2);
const TEXTS: &str = "discord_texts";

/// The options of a server that are not secret.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Config {
    /// An address is kept, so the secure storage is worth asking.
    connected: bool,
    events: Events,
}

#[derive(Default)]
pub struct Discord {
    /// Read from the secure storage once: asking may need a password.
    hooks: Mutex<HashMap<i64, Arc<Webhook>>>,
    outboxes: Mutex<HashMap<i64, Outbox>>,
    /// Why the last message did not arrive, and whether it is for good.
    errors: Mutex<HashMap<i64, (String, bool)>>,
    /// Each server as it was at the last look.
    seen: Mutex<HashMap<i64, LiveStatus>>,
}

fn locked() -> String {
    "Data is locked; try again.".to_string()
}

fn key(server_id: i64) -> String {
    format!("discord_{server_id}")
}

fn store(server_id: i64) -> NamedKeyStore {
    NamedKeyStore(format!("discord-{server_id}"))
}

fn config_of(state: &AppState, server_id: i64) -> Config {
    with_db(state, |db| db.get_meta(&key(server_id)))
        .ok()
        .flatten()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_config(state: &AppState, server_id: i64, config: &Config) -> Result<(), String> {
    let text = serde_json::to_string(config).map_err(report)?;
    with_db(state, |db| db.set_meta(&key(server_id), &text))
}

fn texts_of(state: &AppState) -> Texts {
    with_db(state, |db| db.get_meta(TEXTS))
        .ok()
        .flatten()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn hook_of(state: &AppState, server_id: i64) -> Result<Arc<Webhook>, String> {
    let missing = || "Paste the address of a Discord webhook first.".to_string();
    if !config_of(state, server_id).connected {
        return Err(missing());
    }
    let mut hooks = state.discord.hooks.lock().map_err(|_| locked())?;
    if let Some(hook) = hooks.get(&server_id) {
        return Ok(Arc::clone(hook));
    }
    let address = store(server_id)
        .load()
        .map_err(report)?
        .ok_or_else(missing)?;
    let hook = Arc::new(Webhook::parse(&address).map_err(report)?);
    hooks.insert(server_id, Arc::clone(&hook));
    Ok(hook)
}

fn note(state: &AppState, server_id: i64, result: &Result<(), SendError>) {
    let Ok(mut errors) = state.discord.errors.lock() else {
        return;
    };
    match result {
        Ok(()) => errors.remove(&server_id),
        Err(err) => errors.insert(server_id, (err.to_string(), matches!(err, SendError::Gone))),
    };
}

fn deliver(app: &AppHandle, server_id: i64, message: &str) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    // Removed while the message was waiting.
    if !config_of(&state, server_id).connected {
        return;
    }
    let Ok(hook) = hook_of(&state, server_id) else {
        return;
    };
    let result = discord::send(&hook, message);
    if let Err(err) = &result {
        logs::error(&err.to_string());
    }
    note(&state, server_id, &result);
}

/// Queues the notice, if this server has Discord and wants to hear of it.
pub fn tell(app: &AppHandle, server_id: i64, what: Happening) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let config = config_of(&state, server_id);
    let gone = state
        .discord
        .errors
        .lock()
        .is_ok_and(|errors| errors.get(&server_id).is_some_and(|(_, gone)| *gone));
    if !config.connected || gone {
        return;
    }
    let Ok(record) = record_of(&state, server_id) else {
        return;
    };
    let Some(line) = discord::line(config.events, &texts_of(&state), &record.name, &what) else {
        return;
    };
    let Ok(mut outboxes) = state.discord.outboxes.lock() else {
        return;
    };
    let app = app.clone();
    outboxes
        .entry(server_id)
        .or_default()
        .push(line, TOGETHER, move |message| {
            deliver(&app, server_id, message);
        });
}

fn watch(app: &AppHandle, state: &AppState) {
    let Ok(mut seen) = state.discord.seen.lock() else {
        return;
    };
    for record in with_db(state, |db| db.list_servers()).unwrap_or_default() {
        let now = state.processes.status(record.id);
        let before = seen.insert(record.id, now.clone()).unwrap_or_default();
        for what in discord::changes(&before, &now) {
            tell(app, record.id, what);
        }
    }
}

pub fn begin(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        // What is already on is remembered, not told again.
        if let Ok(mut seen) = state.discord.seen.lock() {
            for record in with_db(&state, |db| db.list_servers()).unwrap_or_default() {
                seen.insert(record.id, state.processes.status(record.id));
            }
        }
    }
    automation::every(app, Duration::from_secs(2), watch);
}

/// Before closing: tells that the servers stopped, without waiting for ever.
pub fn flush(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    watch(app, &state);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(8) {
        let idle = state
            .discord
            .outboxes
            .lock()
            .is_ok_and(|all| all.values().all(Outbox::is_idle));
        if idle {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn drop_address(state: &AppState, server_id: i64) -> Result<(), String> {
    if let Ok(mut outboxes) = state.discord.outboxes.lock() {
        if let Some(outbox) = outboxes.get(&server_id) {
            outbox.clear();
        }
        outboxes.remove(&server_id);
    }
    let mut hooks = state.discord.hooks.lock().map_err(|_| locked())?;
    store(server_id).clear().map_err(report)?;
    hooks.remove(&server_id);
    if let Ok(mut errors) = state.discord.errors.lock() {
        errors.remove(&server_id);
    }
    Ok(())
}

/// A deleted server leaves no address behind.
pub fn forget(state: &AppState, server_id: i64) {
    if config_of(state, server_id).connected {
        // Its failure is logged and does not keep the server from being deleted.
        let _ = drop_address(state, server_id);
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordStatus {
    /// Whether there is an address. The address itself is never given back.
    connected: bool,
    events: Events,
    error: Option<String>,
}

#[tauri::command(async)]
pub fn discord_state(state: State<'_, AppState>, server_id: i64) -> DiscordStatus {
    let config = config_of(&state, server_id);
    let error = state
        .discord
        .errors
        .lock()
        .ok()
        .and_then(|errors| errors.get(&server_id).map(|(text, _)| text.clone()));
    DiscordStatus {
        connected: config.connected,
        events: config.events,
        error,
    }
}

#[tauri::command(async)]
pub fn discord_save(
    state: State<'_, AppState>,
    server_id: i64,
    events: Events,
) -> Result<(), String> {
    record_of(&state, server_id)?;
    let mut config = config_of(&state, server_id);
    config.events = events;
    save_config(&state, server_id, &config)
}

/// The messages in the language of the app, each time it changes.
#[tauri::command(async)]
pub fn discord_texts(state: State<'_, AppState>, texts: Texts) -> Result<(), String> {
    let text = serde_json::to_string(&texts).map_err(report)?;
    with_db(&state, |db| db.set_meta(TEXTS, &text))
}

#[tauri::command]
pub async fn discord_set_address(
    app: AppHandle,
    server_id: i64,
    address: String,
) -> Result<(), String> {
    blocking(app, move |state| {
        record_of(state, server_id)?;
        let hook = Webhook::parse(&address).map_err(report)?;
        let mut hooks = state.discord.hooks.lock().map_err(|_| locked())?;
        store(server_id).save(hook.secret()).map_err(report)?;
        hooks.insert(server_id, Arc::new(hook));
        if let Ok(mut errors) = state.discord.errors.lock() {
            errors.remove(&server_id);
        }
        let mut config = config_of(state, server_id);
        config.connected = true;
        save_config(state, server_id, &config)
    })
    .await
}

#[tauri::command]
pub async fn discord_remove_address(app: AppHandle, server_id: i64) -> Result<(), String> {
    blocking(app, move |state| {
        drop_address(state, server_id)?;
        let mut config = config_of(state, server_id);
        config.connected = false;
        save_config(state, server_id, &config)
    })
    .await
}

#[tauri::command]
pub async fn discord_test(app: AppHandle, server_id: i64) -> Result<(), String> {
    blocking(app, move |state| {
        let record = record_of(state, server_id)?;
        let hook = hook_of(state, server_id)?;
        let result = discord::send(&hook, &discord::test_line(&texts_of(state), &record.name));
        note(state, server_id, &result);
        result.map_err(report)
    })
    .await
}
