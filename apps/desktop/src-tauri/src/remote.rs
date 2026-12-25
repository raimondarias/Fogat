//! Controlling Fogat from a phone: what each request does here. Permissions
//! were already checked, for every message, by `fogat-remote`.

use super::*;
use fogat_core::remote::Deed;
use fogat_remote::messages::{
    Down, Notice, NoticeKind, PlayerDeed, Power, Request, Role, Subscription,
};
use fogat_remote::pc::{Asking, Device, Doing, Host, Keys, Remote, CODE_LIFE, SITE};
use fogat_remote::push;
use fogat_tunnel::{KeyStore, SystemKeyStore};
use serde_json::{json, Value};

const KEYS: SystemKeyStore = SystemKeyStore("remote-keys");
/// Console lines sent when a phone opens it, and at most in each round.
const LINES: usize = 300;
const LONGEST_LINE: usize = 1000;
/// Little memory for this many rounds of `MEMORY_ROUND` is worth a notice.
const LOW_ROUNDS: u32 = 3;
const MEMORY_ROUND: Duration = Duration::from_secs(20);
const MEMORY_REST: i64 = 3600;

pub struct Phones {
    remote: Remote,
    /// Console lines not sent yet, by server.
    lines: Mutex<HashMap<i64, Vec<Value>>>,
    error: Mutex<Option<String>>,
}

struct PhoneHost(AppHandle);

fn device_of(phone: fogat_core::remote::Phone) -> Option<Device> {
    Some(Device {
        id: phone.id,
        name: phone.name,
        key: phone.public_key,
        role: Role::from_text(&phone.role)?,
        notices: phone
            .notices
            .and_then(|text| serde_json::from_str(&text).ok()),
    })
}

fn changed(app: &AppHandle) {
    let _ = app.emit("remote-changed", ());
}

/// Makes the phones allowed equal to the ones in the list.
fn refresh(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let phones = with_db(state, |db| db.phones())?;
    let devices = phones.into_iter().filter_map(device_of).collect();
    if let Some(all) = app.try_state::<Phones>() {
        all.remote.set_devices(devices);
    }
    changed(app);
    Ok(())
}

/// The keys are made with the first phone. Reading them may ask the person for
/// permission, so it only happens when they are needed.
fn ready_keys(phones: &Phones) -> Result<(), String> {
    if phones.remote.has_keys() {
        return Ok(());
    }
    let broken = || "The keys for controlling this PC from a phone could not be read.".to_string();
    let text = match KEYS.load().map_err(report)? {
        Some(text) => text,
        None => {
            let made = Keys::generate().ok_or_else(broken)?;
            KEYS.save(&made).map_err(report)?;
            made
        }
    };
    phones
        .remote
        .set_keys(Keys::from_text(&text).ok_or_else(broken)?);
    Ok(())
}

pub fn begin(app: &AppHandle) {
    let remote = Remote::new(Arc::new(PhoneHost(app.clone())), SITE);
    app.manage(Phones {
        remote: remote.clone(),
        lines: Mutex::default(),
        error: Mutex::default(),
    });
    let handle = app.clone();
    std::thread::spawn(move || {
        let (Some(state), Some(phones)) =
            (handle.try_state::<AppState>(), handle.try_state::<Phones>())
        else {
            return;
        };
        if with_db(&state, |db| db.phones()).is_ok_and(|all| !all.is_empty()) {
            if let Err(err) = ready_keys(&phones) {
                if let Ok(mut error) = phones.error.lock() {
                    *error = Some(err);
                }
            }
        }
        let _ = refresh(&handle, &state);
    });
    let watching = remote.clone();
    tauri::async_runtime::spawn(async move { remote.run().await });
    let handle = app.clone();
    tauri::async_runtime::spawn(async move { send_changes(handle, watching).await });
    let handle = app.clone();
    std::thread::spawn(move || watch_memory(&handle));
}

/// Tells the phones on screen what changed, a few times per second at most.
async fn send_changes(app: AppHandle, remote: Remote) {
    let mut last = Value::Null;
    let mut was = (false, Vec::new());
    let mut round = 0u64;
    loop {
        round += 1;
        tokio::time::sleep(Duration::from_millis(250)).await;
        let mut now = (remote.is_online(), remote.connected());
        now.1.sort_unstable();
        if now != was {
            was = now;
            changed(&app);
            // Whoever just arrived has not seen anything yet.
            last = Value::Null;
        }
        let lines = app
            .try_state::<Phones>()
            .and_then(|p| Some(std::mem::take(&mut *p.lines.lock().ok()?)))
            .unwrap_or_default();
        for (server, lines) in lines {
            remote.console(server, &lines[lines.len().saturating_sub(LINES)..]);
        }
        if round % 4 != 0 || !remote.is_watched() {
            continue;
        }
        if let Ok(servers) = blocking(app.clone(), summaries).await {
            if servers != last {
                last = servers.clone();
                remote.tell_all(&Down::Servers { servers });
            }
        }
    }
}

/// A console line, for the phones that have that console on screen.
pub fn on_line(app: &AppHandle, server_id: i64, line: &ConsoleLine) {
    let Some(phones) = app.try_state::<Phones>() else {
        return;
    };
    if !phones.remote.consoles().contains(&server_id) {
        return;
    }
    if let Ok(mut lines) = phones.lines.lock() {
        let lines = lines.entry(server_id).or_default();
        lines.push(short(line));
        if lines.len() > LINES * 2 {
            lines.drain(..LINES);
        }
    };
}

fn short(line: &ConsoleLine) -> Value {
    let text: String = line.text.chars().take(LONGEST_LINE).collect();
    json!({ "seq": line.seq, "run": line.run, "text": text })
}

fn summaries(state: &AppState) -> Result<Value, String> {
    let settings = with_db(state, |db| db.get_settings())?;
    let servers = with_db(state, |db| db.list_servers())?;
    let all: Vec<Value> = servers
        .iter()
        .map(|record| {
            let s = state_of(state, record, &settings);
            let process = state.processes.process_info(record.id);
            let usage = process
                .as_ref()
                .and_then(|p| state.usage.history(record.id, p.pid).pop());
            json!({
                "id": record.id,
                "name": record.name,
                "kind": record.kind,
                "version": record.version,
                "installed": s.installed,
                "eula": s.eula == Some(true),
                "running": s.live.running,
                "ready": s.live.ready,
                "busy": s.busy,
                "players": s.live.players,
                "maxPlayers": s.max_players,
                "startedAt": s.live.started_at,
                "crashedAt": s.live.crashed_at,
                "address": public::name_of(state, record.id).map(|n| format!("{n}.xero.lol")),
                "cpu": usage.as_ref().map(|u| u.cpu.round()),
                "memoryMb": usage.map(|u| u.memory_mb),
                "memoryLimitMb": process.and_then(|p| p.memory_limit_mb),
            })
        })
        .collect();
    Ok(Value::from(all))
}

/// What the list of actions says about a request.
fn describe(request: &Request) -> Option<(i64, String, String)> {
    let word = |value: Value| value.as_str().unwrap_or_default().to_string();
    let (server, action, detail) = match request {
        Request::Power { server, action } => (server, word(json!(action)), String::new()),
        Request::Player {
            server,
            action,
            name,
            text,
        } => (
            server,
            word(json!(action)),
            format!("{name} {text}").trim().to_string(),
        ),
        Request::Command { server, text } => (server, "command".to_string(), text.clone()),
        Request::CreateBackup { server } => (server, "createBackup".to_string(), String::new()),
        Request::RestoreBackup { server, file } => {
            (server, "restoreBackup".to_string(), file.clone())
        }
        _ => return None,
    };
    let detail = detail
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect();
    Some((*server, action, detail))
}

impl Host for PhoneHost {
    fn pc_name(&self) -> String {
        system::pc_name()
    }

    fn run(&self, who: Device, request: Request) -> Doing<Result<Value, String>> {
        let app = self.0.clone();
        Box::pin(async move {
            let deed = describe(&request);
            let name = who.name.clone();
            let result = act(&app, who, request).await;
            if let Some((server, action, detail)) = deed {
                let ok = result.is_ok();
                let kept = blocking(app.clone(), move |state| {
                    let server = record_of(state, server).map(|r| r.name).unwrap_or_default();
                    let deed = Deed {
                        at: backups::epoch_now(),
                        device: name,
                        server,
                        action,
                        detail,
                        ok,
                    };
                    with_db(state, |db| db.log_deed(&deed))
                });
                let _ = kept.await;
                changed(&app);
            }
            result
        })
    }

    fn asking(&self, who: Vec<Asking>) {
        let _ = self.0.emit("remote-asking", who);
        changed(&self.0);
    }

    fn add(&self, name: String, key: String, role: Role) -> Result<Device, String> {
        let state = self.0.state::<AppState>();
        let now = backups::epoch_now();
        let phone = with_db(&state, |db| db.add_phone(&name, &key, role.text(), now))?;
        changed(&self.0);
        device_of(phone).ok_or_else(|| "That phone is no longer in the list.".to_string())
    }

    fn seen(&self, device: i64) {
        let state = self.0.state::<AppState>();
        let _ = with_db(&state, |db| db.set_phone_seen(device, backups::epoch_now()));
    }
}

async fn act(app: &AppHandle, who: Device, request: Request) -> Result<Value, String> {
    let state = app.state::<AppState>();
    let done = |()| Value::Bool(true);
    match request {
        Request::Servers => blocking(app.clone(), summaries).await,
        Request::Usage { server } => {
            let process = state.processes.process_info(server);
            let samples = process.map(|p| state.usage.history(server, p.pid));
            Ok(json!(samples.unwrap_or_default()))
        }
        Request::Players { server } => {
            blocking(app.clone(), move |state| {
                let online = state.processes.status(server).players;
                let dir = server_dir(state, server)?;
                Ok(json!({
                    "players": players::known_players(&dir, &online),
                    "whitelist": properties::whitelist_enabled(&dir),
                    "bedrock": bds::is_bedrock(&dir),
                }))
            })
            .await
        }
        Request::Backups { server } => {
            blocking(app.clone(), move |state| {
                let dir = server_dir(state, server)?;
                Ok(json!(backups::list_backups(&dir).map_err(report)?))
            })
            .await
        }
        Request::Console { server } => {
            record_of(&state, server)?;
            let history = state.processes.history(server);
            let last = history.iter().skip(history.len().saturating_sub(LINES));
            Ok(last.map(short).collect())
        }
        Request::LeaveConsole => Ok(Value::Null),
        Request::Power { server, action } => match action {
            Power::Start => start_server(app.clone(), state, server).await.map(done),
            Power::Restart => restart_server(app.clone(), state, server).await.map(done),
            Power::Stop => Ok(json!(stop_server(state, server, false).await?)),
            Power::Kill => Ok(json!(stop_server(state, server, true).await?)),
        },
        Request::Player {
            server,
            action,
            name,
            text,
        } => blocking(app.clone(), move |state| {
            on_player(state, server, action, &name, &text)
        })
        .await
        .map(done),
        Request::Command { server, text } => blocking(app.clone(), move |state| {
            let command = text.trim().trim_start_matches('/');
            let sent = state.processes.send_command(server, command);
            sent.map_err(report)
        })
        .await
        .map(done),
        Request::CreateBackup { server } => {
            Ok(json!(create_backup(app.clone(), state, server).await?))
        }
        Request::RestoreBackup { server, file } => {
            // Only one from the list: never a path made up by the phone.
            let dir = server_dir(&state, server)?;
            let known = blocking(app.clone(), move |_| {
                backups::list_backups(&dir).map_err(report)
            });
            if !known.await?.iter().any(|b| b.file_name == file) {
                return Err("That backup no longer exists.".to_string());
            }
            restore_backup(app.clone(), state, server, file)
                .await
                .map(done)
        }
        Request::Notices { to } => {
            set_notices(app, &state, who.id, to)?;
            Ok(Value::Bool(true))
        }
    }
}

fn set_notices(
    app: &AppHandle,
    state: &AppState,
    device: i64,
    to: Option<Subscription>,
) -> Result<(), String> {
    if to.as_ref().is_some_and(|to| !push::is_valid(to)) {
        return Err("This phone's notices are not supported.".to_string());
    }
    let text = to.and_then(|to| serde_json::to_string(&to).ok());
    with_db(state, |db| db.set_phone_notices(device, text.as_deref()))?;
    refresh(app, state)
}

fn on_player(
    state: &AppState,
    server: i64,
    action: PlayerDeed,
    name: &str,
    text: &str,
) -> Result<(), String> {
    let list = |list: &str, adding| {
        let reason = Some(text.trim()).filter(|t| !t.is_empty());
        edit_players(state, server, list, name, reason, adding).map(|_| ())
    };
    let now = |action| {
        let bedrock = bds::is_bedrock(&server_dir(state, server)?);
        let command = players::action_command(action, name, text, bedrock).map_err(report)?;
        if !state.processes.status(server).ready {
            return Err("This server is not running.".to_string());
        }
        let sent = state.processes.send_command(server, &command);
        sent.map_err(report)
    };
    match action {
        PlayerDeed::Message => now(players::PlayerAction::Message),
        PlayerDeed::Kick => now(players::PlayerAction::Kick),
        PlayerDeed::Ban => list("bannedPlayers", true),
        PlayerDeed::Pardon => list("bannedPlayers", false),
        PlayerDeed::Allow => list("whitelist", true),
        PlayerDeed::Disallow => list("whitelist", false),
        PlayerDeed::Op => list("ops", true),
        PlayerDeed::Deop => list("ops", false),
    }
}

/// Tells the phones that something happened to a server, or to the PC.
pub fn notify(app: &AppHandle, server_id: Option<i64>, kind: NoticeKind) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let (Some(state), Some(phones)) = (app.try_state::<AppState>(), app.try_state::<Phones>())
        else {
            return;
        };
        let server = server_id
            .and_then(|id| record_of(&state, id).ok())
            .map(|record| record.name)
            .unwrap_or_default();
        let gone = phones.remote.notify(&Notice { kind, server }).await;
        for id in &gone {
            let _ = with_db(&state, |db| db.set_phone_notices(*id, None));
        }
        if !gone.is_empty() {
            let _ = refresh(&app, &state);
        }
    });
}

/// Warns when the PC runs out of memory with servers on.
fn watch_memory(app: &AppHandle) {
    let (mut rounds, mut last) = (0, 0);
    loop {
        std::thread::sleep(MEMORY_ROUND);
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        let has_phones = app
            .try_state::<Phones>()
            .is_some_and(|p| p.remote.has_keys());
        if !has_phones || state.processes.running_ids().is_empty() {
            rounds = 0;
            continue;
        }
        let low =
            system::free_memory_mb().is_some_and(|(free, all)| system::is_memory_low(free, all));
        rounds = if low { rounds + 1 } else { 0 };
        let now = backups::epoch_now();
        if rounds >= LOW_ROUNDS && now - last > MEMORY_REST {
            last = now;
            notify(app, None, NoticeKind::LowMemory);
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneRow {
    #[serde(flatten)]
    phone: fogat_core::remote::Phone,
    connected: bool,
    notices: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteOverview {
    phones: Vec<PhoneRow>,
    online: bool,
    /// The QR on screen can still be used.
    inviting: bool,
    asking: Vec<Asking>,
    log: Vec<Deed>,
    error: Option<String>,
}

#[tauri::command]
pub async fn remote_overview(app: AppHandle) -> Result<RemoteOverview, String> {
    let handle = app.clone();
    blocking(app, move |state| {
        let phones = handle.state::<Phones>();
        let connected = phones.remote.connected();
        let rows = with_db(state, |db| db.phones())?
            .into_iter()
            .map(|phone| PhoneRow {
                connected: connected.contains(&phone.id),
                notices: phone.notices.is_some(),
                phone,
            })
            .collect();
        Ok(RemoteOverview {
            phones: rows,
            online: phones.remote.is_online(),
            inviting: phones.remote.is_inviting(),
            asking: phones.remote.asking(),
            log: with_db(state, |db| db.deeds(100))?,
            error: phones.error.lock().ok().and_then(|e| e.clone()),
        })
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteInvite {
    link: String,
    seconds: u64,
}

/// A new QR. Its link is a secret for two minutes: it is never logged.
#[tauri::command]
pub async fn remote_invite(app: AppHandle) -> Result<RemoteInvite, String> {
    let handle = app.clone();
    blocking(app, move |_| {
        let phones = handle.state::<Phones>();
        ready_keys(&phones)?;
        if let Ok(mut error) = phones.error.lock() {
            *error = None;
        }
        let link = phones.remote.invite().ok_or_else(|| {
            "The keys for controlling this PC from a phone could not be read.".to_string()
        })?;
        Ok(RemoteInvite {
            link,
            seconds: CODE_LIFE.as_secs(),
        })
    })
    .await
}

#[tauri::command]
pub fn remote_stop_inviting(phones: State<'_, Phones>) {
    phones.remote.stop_inviting();
}

/// The person's answer to a new phone. Without a role, it does not get in.
#[tauri::command]
pub fn remote_decide(phones: State<'_, Phones>, id: u64, role: Option<Role>) -> Result<(), String> {
    if phones.remote.decide(id, role) {
        Ok(())
    } else {
        Err("That phone is no longer waiting.".to_string())
    }
}

#[tauri::command(async)]
pub fn remote_set_role(
    app: AppHandle,
    state: State<'_, AppState>,
    device: i64,
    role: Role,
) -> Result<(), String> {
    with_db(&state, |db| db.set_phone_role(device, role.text()))?;
    refresh(&app, &state)
}

/// The phone loses its access right now, also if it is connected.
#[tauri::command(async)]
pub fn remote_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    device: i64,
) -> Result<(), String> {
    with_db(&state, |db| db.remove_phone(device))?;
    refresh(&app, &state)
}
