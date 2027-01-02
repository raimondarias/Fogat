//! Controlling Fogat from a phone: what each request does here. Permissions
//! were already checked, for every message, by `fogat-remote`.

use super::*;
use fogat_core::guests::GuestDeed;
use fogat_core::reach;
use fogat_core::remote::Deed;
use fogat_protocol::guests::ISSUER;
use fogat_remote::messages::{
    is_secret, Down, Kind, Notice, NoticeKind, PlayerDeed, Power, Request, Role, Rule, Start,
    Subscription,
};
use fogat_remote::pc::{
    Asking, AskingGuest, By, Device, Doing, GuestDevice, Host, Keys, Remote, CODE_LIFE, SITE,
};
use fogat_remote::push;
use fogat_tunnel::{KeyStore, SystemKeyStore};
use serde_json::{json, Value};

const KEYS: SystemKeyStore = SystemKeyStore("remote-keys");
/// Console lines sent when a phone opens it, and at most in each round.
const LINES: usize = 300;
const LONGEST_LINE: usize = 1000;
/// Results of a search in each page, and versions of a project at most.
const PAGE: u32 = 20;
const VERSIONS: usize = 40;
/// Little memory for this many rounds of `MEMORY_ROUND` is worth a notice.
const LOW_ROUNDS: u32 = 3;
const MEMORY_ROUND: Duration = Duration::from_secs(20);
const MEMORY_REST: i64 = 3600;
/// New servers that phones can have installing at once.
const MOST_NEW: usize = 2;

pub struct Phones {
    pub remote: Remote,
    /// Console lines not sent yet, by server.
    lines: Mutex<HashMap<i64, Vec<Value>>>,
    error: Mutex<Option<String>>,
    /// How the installation of each server is going, or why it stopped.
    steps: Mutex<HashMap<i64, Step>>,
    /// Servers being installed because a phone asked.
    creating: Mutex<HashSet<i64>>,
}

#[derive(Clone)]
enum Step {
    Doing(String),
    Failed(String),
}

pub struct PhoneHost(pub AppHandle);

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

pub fn changed(app: &AppHandle) {
    let _ = app.emit("remote-changed", ());
}

/// Makes the phones and the guests allowed equal to the ones in the list.
pub fn refresh(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let phones = with_db(state, |db| db.phones())?;
    let devices = phones.into_iter().filter_map(device_of).collect();
    let guests = guests::load(state)?;
    let links = guests::links_until(state)?;
    if let Some(all) = app.try_state::<Phones>() {
        all.remote.set_devices(devices);
        all.remote.set_guests(guests.0, guests.1);
        all.remote.expect_links(links);
    }
    changed(app);
    Ok(())
}

/// The keys are made with the first phone. Reading them may ask the person for
/// permission, so it only happens when they are needed.
pub fn ready_keys(phones: &Phones) -> Result<(), String> {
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
    let remote = Remote::new(Arc::new(PhoneHost(app.clone())), SITE, ISSUER);
    app.manage(Phones {
        remote: remote.clone(),
        lines: Mutex::default(),
        error: Mutex::default(),
        steps: Mutex::default(),
        creating: Mutex::default(),
    });
    let handle = app.clone();
    std::thread::spawn(move || {
        let (Some(state), Some(phones)) =
            (handle.try_state::<AppState>(), handle.try_state::<Phones>())
        else {
            return;
        };
        let phones_in = with_db(&state, |db| db.phones()).is_ok_and(|all| !all.is_empty());
        let guests_in = with_db(&state, |db| db.guests()).is_ok_and(|all| !all.is_empty());
        if phones_in || guests_in {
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
    let mut was = (false, Vec::new(), Vec::new());
    let mut round = 0u64;
    loop {
        round += 1;
        tokio::time::sleep(Duration::from_millis(250)).await;
        let mut now = (
            remote.is_online(),
            remote.connected(),
            remote.guests_connected(),
        );
        now.1.sort_unstable();
        now.2.sort_unstable();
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
        if !round.is_multiple_of(4) || !remote.is_watched() {
            continue;
        }
        if let Ok(servers) = overview(&app).await {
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

pub fn short(line: &ConsoleLine) -> Value {
    let text: String = line.text.chars().take(LONGEST_LINE).collect();
    let mut short = json!({ "seq": line.seq, "run": line.run, "text": text });
    if let Some(styled) = line.styled.as_ref().filter(|s| s.len() <= LONGEST_LINE * 2) {
        short["styled"] = json!(styled);
    }
    short
}

/// What the PC is downloading for a server, for the phones too.
pub fn on_progress(app: &AppHandle, server_id: i64, message: &str) {
    set_step(app, server_id, Some(Step::Doing(message.to_string())));
}

fn set_step(app: &AppHandle, server_id: i64, step: Option<Step>) {
    let Some(phones) = app.try_state::<Phones>() else {
        return;
    };
    if let Ok(mut steps) = phones.steps.lock() {
        match step {
            Some(step) => steps.insert(server_id, step),
            None => steps.remove(&server_id),
        };
    };
}

pub async fn overview(app: &AppHandle) -> Result<Value, String> {
    let steps = app
        .try_state::<Phones>()
        .and_then(|phones| Some(phones.steps.lock().ok()?.clone()))
        .unwrap_or_default();
    let creating = app
        .try_state::<Phones>()
        .and_then(|phones| Some(phones.creating.lock().ok()?.clone()))
        .unwrap_or_default();
    blocking(app.clone(), move |state| {
        summaries(state, &steps, &creating)
    })
    .await
}

fn summaries(
    state: &AppState,
    steps: &HashMap<i64, Step>,
    creating: &HashSet<i64>,
) -> Result<Value, String> {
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
            let busy = s.busy || creating.contains(&record.id);
            // Old ones stay here until the next installation.
            let (progress, problem) = match steps.get(&record.id) {
                Some(Step::Doing(text)) if busy => (Some(text), None),
                Some(Step::Failed(text)) if !busy && !s.live.running => (None, Some(text)),
                _ => (None, None),
            };
            json!({
                "id": record.id,
                "name": record.name,
                "kind": record.kind,
                "version": record.version,
                "installed": s.installed,
                "eula": s.eula == Some(true),
                "running": s.live.running,
                "ready": s.live.ready,
                "busy": busy,
                "progress": progress,
                "problem": problem,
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
        Request::DeleteBackup { server, file } => {
            (server, "deleteBackup".to_string(), file.clone())
        }
        Request::LockBackup {
            server,
            file,
            locked,
        } => {
            let action = if *locked {
                "lockBackup"
            } else {
                "unlockBackup"
            };
            (server, action.to_string(), file.clone())
        }
        Request::Whitelist { server, on } => {
            let action = if *on { "whitelistOn" } else { "whitelistOff" };
            (server, action.to_string(), String::new())
        }
        Request::SaveProperties { server, changes } => {
            let all: Vec<_> = changes.iter().map(|(k, v)| format!("{k}={v}")).collect();
            (server, "saveProperties".to_string(), all.join(", "))
        }
        Request::SaveGamerules { server, changes } => {
            let all: Vec<_> = changes
                .iter()
                .map(|(k, v)| format!("{k}={}", json!(v)))
                .collect();
            (server, "saveGamerules".to_string(), all.join(", "))
        }
        Request::SaveStartup { server, startup } => (
            server,
            "saveStartup".to_string(),
            format!("{} MB, {}", startup.ram_mb, startup.preset),
        ),
        Request::SaveTask { server, plan, .. } => {
            let command = plan["command"].as_str().unwrap_or_default();
            let action = plan["action"].as_str().unwrap_or_default();
            let detail = if command.is_empty() { action } else { command };
            (server, "saveTask".to_string(), detail.to_string())
        }
        Request::DeleteTask { server, .. } => (server, "deleteTask".to_string(), String::new()),
        Request::RunTask { server, .. } => (server, "runTask".to_string(), String::new()),
        Request::Install {
            server, project, ..
        } => (server, "installContent".to_string(), project.clone()),
        Request::UpdateContent { server, files } => {
            (server, "updateContent".to_string(), files.join(", "))
        }
        Request::EnableContent { server, file, on } => {
            let action = if *on {
                "enableContent"
            } else {
                "disableContent"
            };
            (server, action.to_string(), file.clone())
        }
        Request::RemoveContent { server, file } => {
            (server, "removeContent".to_string(), file.clone())
        }
        Request::UseWorld { server, world } => (server, "useWorld".to_string(), world.clone()),
        Request::DeleteWorld { server, world } => {
            (server, "deleteWorld".to_string(), world.clone())
        }
        Request::InstallDatapack {
            server,
            world,
            project,
            ..
        } => (
            server,
            "installContent".to_string(),
            format!("{world}: {project}"),
        ),
        Request::RemoveDatapack {
            server,
            world,
            file,
        } => (
            server,
            "removeContent".to_string(),
            format!("{world}: {file}"),
        ),
        Request::WriteFile { server, path, .. } => (server, "writeFile".to_string(), path.clone()),
        Request::CreateFile {
            server,
            folder,
            name,
            ..
        } => (
            server,
            "createFile".to_string(),
            format!("{folder}/{name}")
                .trim_start_matches('/')
                .to_string(),
        ),
        Request::RenameFile { server, path, name } => {
            (server, "renameFile".to_string(), format!("{path} → {name}"))
        }
        Request::DeleteFile { server, path } => (server, "deleteFile".to_string(), path.clone()),
        Request::TakeItem {
            server, name, item, ..
        } => (server, "takeItem".to_string(), format!("{name}: {item}")),
        // It has no number yet.
        Request::CreateServer {
            name,
            kind,
            version,
            eula,
            ..
        } => {
            let action = if *eula {
                "createServerEula"
            } else {
                "createServer"
            };
            (&0, action.to_string(), format!("{name} ({kind} {version})"))
        }
        Request::InstallServer { server, eula } => {
            let action = if *eula {
                "installServerEula"
            } else {
                "installServer"
            };
            (server, action.to_string(), String::new())
        }
        Request::AcceptEula { server } => (server, "acceptEula".to_string(), String::new()),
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

    fn run(&self, who: By, request: Request) -> Doing<Result<Value, String>> {
        let app = self.0.clone();
        Box::pin(async move {
            let deed = describe(&request);
            let (name, guest) = (who.name.clone(), who.guest.is_some());
            let result = act(&app, who, request).await;
            if let Some((server, action, detail)) = deed {
                let ok = result.is_ok();
                let kept = blocking(app.clone(), move |state| {
                    if guest {
                        let at = backups::epoch_now();
                        let deed = GuestDeed {
                            at,
                            name,
                            action,
                            detail,
                            ok,
                        };
                        return with_db(state, |db| db.log_guest(server, &deed));
                    }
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

    fn add_guest_device(
        &self,
        guest: &AskingGuest,
        label: String,
        key: String,
    ) -> Result<GuestDevice, String> {
        let state = self.0.state::<AppState>();
        let now = backups::epoch_now();
        let row = with_db(&state, |db| {
            db.add_guest_device(&guest.person, &guest.name, &label, &key, now)
        })?;
        changed(&self.0);
        Ok(guests::device_of(row))
    }

    fn guest_seen(&self, device: i64) {
        let state = self.0.state::<AppState>();
        let _ = with_db(&state, |db| db.set_guest_seen(device, backups::epoch_now()));
    }

    fn use_link(&self, guest: &AskingGuest, link: &str) -> Result<bool, String> {
        guests::use_link(&self.0, guest, link)
    }
}

async fn act(app: &AppHandle, who: By, request: Request) -> Result<Value, String> {
    let state = app.state::<AppState>();
    let done = |()| Value::Bool(true);
    match request {
        Request::Servers => overview(app).await,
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
                    // Older versions could not see what Bedrock players carry.
                    "carries": !chorus::is_here(&dir) && !altay::is_here(&dir),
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
            Power::Start => {
                set_step(app, server, None);
                start_server(app.clone(), state, server).await.map(done)
            }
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
            let from = who.name;
            on_player(state, server, action, &name, &text, &from)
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
            known_backup(app, server, &file).await?;
            restore_backup(app.clone(), state, server, file)
                .await
                .map(done)
        }
        Request::DeleteBackup { server, file } => {
            known_backup(app, server, &file).await?;
            on_state(app, move |state| delete_backup(state, server, file))
                .await
                .map(done)
        }
        Request::LockBackup {
            server,
            file,
            locked,
        } => {
            known_backup(app, server, &file).await?;
            on_state(app, move |state| lock_backup(state, server, file, locked))
                .await
                .map(done)
        }
        Request::Whitelist { server, on } => {
            on_state(app, move |state| set_whitelist(state, server, on))
                .await
                .map(done)
        }
        Request::Properties { server } => {
            let mut all = on_state(app, move |state| get_properties(state, server)).await?;
            all.retain(|key, _| !is_secret(key));
            Ok(json!(all))
        }
        Request::SaveProperties { server, changes } => {
            save_settings(app, server, changes).await.map(done)
        }
        Request::Gamerules { server } => Ok(json!(read_gamerules(app.clone(), server).await?)),
        Request::SaveGamerules { server, changes } => {
            let changes = changes.into_iter().map(|(id, value)| {
                let value = match value {
                    Rule::Switch(on) => gamerules::RuleValue::Switch(on),
                    Rule::Number(number) => gamerules::RuleValue::Number(number),
                };
                (id, value)
            });
            Ok(json!(
                save_gamerules(app.clone(), server, changes.collect()).await?
            ))
        }
        Request::Startup { server } => on_state(app, move |state| start_of(&state, server)).await,
        Request::SaveStartup { server, startup } => {
            on_state(app, move |state| save_start(state, server, startup))
                .await
                .map(done)
        }
        Request::Tasks { server } => {
            let tasks = on_state(app, move |state| list_schedules(state, server));
            Ok(json!(tasks.await?))
        }
        Request::SaveTask { server, id, plan } => {
            let plan: Plan = serde_json::from_value(plan)
                .map_err(|_| "That request is not valid.".to_string())?;
            on_state(app, move |state| {
                if let Some(id) = id {
                    own_task(&state, server, id)?;
                }
                save_schedule(state, server, id, plan)
            })
            .await
            .map(done)
        }
        Request::DeleteTask { server, id } => on_state(app, move |state| {
            own_task(&state, server, id)?;
            delete_schedule(state, id)
        })
        .await
        .map(done),
        Request::RunTask { server, id } => {
            on_state(app, move |state| own_task(&state, server, id)).await?;
            run_schedule(app.clone(), id).await.map(done)
        }
        Request::Content { server } => on_state(app, move |state| content_of(state, server)).await,
        Request::ContentUpdates { server } => {
            Ok(json!(check_mod_updates(app.clone(), server).await?))
        }
        Request::Search {
            server,
            kind,
            query,
            offset,
        } => {
            let version = record_of(&state, server)?.version;
            let filters = Filters {
                query,
                game_version: Some(version),
                limit: PAGE,
                offset,
                ..Filters::default()
            };
            Ok(json!(
                search_content(app.clone(), Some(server), kind_of(kind), filters, None).await?
            ))
        }
        Request::Versions {
            server,
            kind,
            project,
        } => {
            let mut all =
                list_content_versions(app.clone(), Some(server), kind_of(kind), project).await?;
            all.truncate(VERSIONS);
            Ok(json!({ "game": record_of(&state, server)?.version, "versions": all }))
        }
        Request::Install {
            server,
            project,
            version,
        } => {
            if let Some(version) = &version {
                own_version(app, server, Kind::Mod, &project, version).await?;
            }
            Ok(json!(
                install_mod(app.clone(), state, server, project, version).await?
            ))
        }
        Request::UpdateContent { server, files } => Ok(json!(
            update_all_mods(app.clone(), state, server, files).await?
        )),
        Request::EnableContent { server, file, on } => {
            on_state(app, move |state| set_mod_enabled(state, server, file, on))
                .await
                .map(done)
        }
        Request::RemoveContent { server, file } => remove_mod(state, server, file).await.map(done),
        Request::Worlds { server } => Ok(json!(list_worlds(app.clone(), server).await?)),
        Request::UseWorld { server, world } => {
            on_state(app, move |state| activate_world(state, server, world))
                .await
                .map(done)
        }
        Request::DeleteWorld { server, world } => delete_world(app.clone(), state, server, world)
            .await
            .map(done),
        Request::Datapacks { server, world } => {
            Ok(json!(list_datapacks(app.clone(), server, world).await?))
        }
        Request::InstallDatapack {
            server,
            world,
            project,
            version,
        } => {
            own_version(app, server, Kind::Datapack, &project, &version).await?;
            install_datapack(app.clone(), state, server, world, version)
                .await
                .map(done)
        }
        Request::RemoveDatapack {
            server,
            world,
            file,
        } => remove_datapack(state, server, world, file).await.map(done),
        Request::Files { server, folder } => {
            on_files(app, server, move |_, dir| reach::list(dir, &folder))
                .await
                .map(|all| json!(all))
        }
        Request::ReadFile { server, path } => {
            let (file, editable) =
                on_files(app, server, move |_, dir| reach::read(dir, &path)).await?;
            Ok(json!({ "text": file.text, "revision": file.revision, "editable": editable }))
        }
        Request::WriteFile {
            server,
            path,
            text,
            revision,
        } => on_state(app, move |state| {
            let _guard = reserve(&state, server)?;
            let dir = server_dir(&state, server)?;
            reach::write(&dir, &path, &text, &revision).map_err(report)
        })
        .await
        .map(Value::from),
        Request::CreateFile {
            server,
            folder,
            name,
            is_folder,
        } => on_state(app, move |state| {
            let _guard = reserve(&state, server)?;
            let dir = server_dir(&state, server)?;
            reach::create(&dir, &folder, &name, is_folder).map_err(report)
        })
        .await
        .map(done),
        Request::RenameFile { server, path, name } => on_state(app, move |state| {
            let _guard = reserve(&state, server)?;
            reach::rename(&server_dir(&state, server)?, &path, &name).map_err(report)
        })
        .await
        .map(done),
        Request::DeleteFile { server, path } => on_state(app, move |state| {
            let _guard = reserve(&state, server)?;
            reach::remove(&server_dir(&state, server)?, &path).map_err(report)
        })
        .await
        .map(done),
        Request::Inventory { server, name } => {
            on_state(app, move |state| {
                let Some(uuid) = uuid_of(&state, server, &name)? else {
                    return Ok(Value::Null);
                };
                Ok(json!(people::state_of(&state, server, &name, &uuid)?))
            })
            .await
        }
        Request::Looks {
            server,
            items,
            enchantments,
        } => Ok(json!(
            people::item_looks(app.clone(), server, items, enchantments).await?
        )),
        Request::TakeItem {
            server,
            name,
            place,
            slot,
            item,
        } => {
            on_state(app, move |state| {
                let uuid = uuid_of(&state, server, &name)?
                    .ok_or_else(|| "That player ID is not valid.".to_string())?;
                let seen = people::Place {
                    place: &place,
                    slot,
                    item: &item,
                };
                let by = Some(who.name.as_str());
                let after = people::take_item(&state, server, &name, &uuid, &seen, by)?;
                Ok(json!(after))
            })
            .await
        }
        Request::Creating => {
            let pc = memory_info();
            Ok(json!({
                "kinds": kinds(),
                "bedrockProblem": bds::problem(),
                // Not tried on a phone yet.
                "crossplay": cfg!(desktop),
                "totalMb": pc.as_ref().map(|pc| pc.total_mb),
                "suggestedMb": pc.map(|pc| pc.suggested_mb),
                "gameFiles": missing_game_files(&state),
            }))
        }
        // A phone has nobody else's servers on its screen.
        #[cfg(mobile)]
        Request::Manage { .. } => Err("That request is not valid.".to_string()),
        #[cfg(desktop)]
        Request::Manage { room, key } => {
            let phone = who.phone.ok_or("That request is not valid.")?;
            far::accept(app, phone, room, key).await
        }
        Request::GameFiles { name, at } => {
            on_state(app, move |state| {
                let shared = state.app_data.join("horizon");
                fogat_core::game_files::piece(&shared, &name, at)
                    .map(|piece| json!(piece))
                    .map_err(report)
            })
            .await
        }
        Request::GameVersions { kind } => Ok(json!(list_versions(state, kind).await?)),
        Request::CreateServer {
            name,
            kind,
            version,
            ram_mb,
            eula,
            geyser,
        } => {
            let new = NewServer {
                name,
                kind,
                version,
                ram_mb,
                variant: None,
            };
            let id = create_from_phone(app, new, eula, geyser).await?;
            Ok(json!(id))
        }
        Request::InstallServer { server, eula } => {
            let record = record_of(&state, server)?;
            if record.installed {
                return Err("This server is already installed.".to_string());
            }
            begin_install(app, &record, eula).await.map(done)
        }
        Request::AcceptEula { server } => on_state(app, move |state| accept_eula(state, server))
            .await
            .map(done),
        Request::Notices { to } => {
            let phone = who
                .phone
                .ok_or("Only a phone of this PC can have notices.")?;
            set_notices(app, &state, phone, to)?;
            Ok(Value::Bool(true))
        }
    }
}

/// What a phone has to get from a PC before it can have a Horizon server.
fn missing_game_files(state: &AppState) -> Option<&'static str> {
    #[cfg(target_os = "android")]
    return fogat_core::horizon::missing_files(&state.app_data.join("horizon"));
    #[cfg(not(target_os = "android"))]
    {
        let _ = state;
        None
    }
}

/// What starts here. Android forbids the second Java that these open by
/// themselves.
fn kinds() -> Vec<&'static str> {
    let not_yet = ["Forge", "NeoForge", "Arclight"];
    let all = fogat_core::SERVER_KINDS.iter().copied();
    all.filter(|kind| cfg!(desktop) || !not_yet.contains(kind))
        .filter(|kind| match *kind {
            chorus::KIND => chorus::problem().is_none(),
            altay::KIND => altay::problem().is_none(),
            endstone::KIND => cfg!(desktop),
            _ => true,
        })
        .collect()
}

async fn on_files<T: Send + 'static>(
    app: &AppHandle,
    server: i64,
    work: impl FnOnce(&AppState, &Path) -> Result<T, fogat_core::CoreError> + Send + 'static,
) -> Result<T, String> {
    on_state(app, move |state| {
        let dir = server_dir(&state, server)?;
        work(&state, &dir).map_err(report)
    })
    .await
}

/// Found here by the name: it ends up in the name of a file.
fn uuid_of(state: &AppState, server: i64, name: &str) -> Result<Option<String>, String> {
    let dir = server_dir(state, server)?;
    let online = state.processes.status(server).players;
    Ok(players::known_players(&dir, &online)
        .into_iter()
        .find(|player| player.name.eq_ignore_ascii_case(name))
        .and_then(|player| player.uuid))
}

async fn create_from_phone(
    app: &AppHandle,
    new: NewServer,
    eula: bool,
    geyser: bool,
) -> Result<i64, String> {
    if bds::is_mojangs(&new.kind) {
        if let Some(problem) = problem_of(&new.kind) {
            return Err(problem.to_string());
        }
        if !eula {
            return Err(
                "Accept the Minecraft licence before downloading the Bedrock server.".to_string(),
            );
        }
    }
    has_room(app)?;
    if geyser {
        if let Some(problem) = fogat_core::geyser::problem(&new.kind, &new.version) {
            return Err(problem);
        }
    }
    let record = on_state(app, move |state| create_server(state, new)).await?;
    if geyser {
        // Remembered: the first try of installing it may fail.
        let key = wants_geyser(record.id);
        on_state(app, move |state| {
            with_db(&state, |db| db.set_meta(&key, "yes"))
        })
        .await?;
    }
    begin_install(app, &record, eula).await?;
    Ok(record.id)
}

fn has_room(app: &AppHandle) -> Result<(), String> {
    let phones = app.state::<Phones>();
    let creating = phones.creating.lock();
    if creating.is_ok_and(|all| all.len() < MOST_NEW) {
        Ok(())
    } else {
        Err("Wait for the previous actions to finish.".to_string())
    }
}

/// Goes on by itself: it takes minutes, and the phone may leave. With the
/// licence accepted it also starts, like one created on the PC.
async fn begin_install(app: &AppHandle, record: &ServerRecord, eula: bool) -> Result<(), String> {
    has_room(app)?;
    let id = record.id;
    let new = app
        .state::<Phones>()
        .creating
        .lock()
        .is_ok_and(|mut all| all.insert(id));
    if !new {
        return Err(
            "Another task is still running on this server. Wait for it to finish.".to_string(),
        );
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        set_step(&app, id, None);
        let result = install_and_start(&app, id, eula).await;
        set_step(&app, id, result.err().map(Step::Failed));
        if let Ok(mut all) = app.state::<Phones>().creating.lock() {
            all.remove(&id);
        }
    });
    Ok(())
}

/// Where it is kept that a new server has to let Bedrock players in.
fn wants_geyser(server: i64) -> String {
    format!("wants-geyser:{server}")
}

async fn install_and_start(app: &AppHandle, id: i64, eula: bool) -> Result<(), String> {
    if eula {
        on_state(app, move |state| accept_eula(state, id)).await?;
    }
    install_server(app.clone(), app.state(), id).await?;
    let key = wants_geyser(id);
    let asked = on_state(app, {
        let key = key.clone();
        move |state| with_db(&state, |db| db.get_meta(&key))
    });
    if asked.await?.is_some_and(|value| value == "yes") {
        bedrock::bedrock_enable(app.clone(), app.state(), id).await?;
        on_state(app, move |state| {
            with_db(&state, |db| db.set_meta(&key, ""))
        })
        .await?;
    }
    // It may have been accepted before a try that failed.
    let accepted = on_state(app, move |state| {
        Ok(properties::eula_accepted(&server_dir(&state, id)?) == Some(true))
    });
    if accepted.await? {
        start_server(app.clone(), app.state(), id).await?;
    }
    Ok(())
}

fn kind_of(kind: Kind) -> ContentKind {
    match kind {
        // Only an Arclight has both, and there the phone shows its plugins.
        Kind::Mod => ContentKind::Plugin,
        Kind::Datapack => ContentKind::Datapack,
    }
}

/// Only a version of that project for this type of server.
async fn own_version(
    app: &AppHandle,
    server: i64,
    kind: Kind,
    project: &str,
    version: &str,
) -> Result<(), String> {
    let all = list_content_versions(
        app.clone(),
        Some(server),
        kind_of(kind),
        project.to_string(),
    );
    if all.await?.iter().any(|one| one.id == version) {
        Ok(())
    } else {
        Err("No compatible version was found on Modrinth.".to_string())
    }
}

/// What is installed, with its icons if Modrinth answers.
fn content_of(state: State<'_, AppState>, server: i64) -> Result<Value, String> {
    let all = list_installed_mods(state, server)?;
    let mut projects: Vec<String> = all
        .iter()
        .filter_map(|one| one.record.project_id.clone())
        .collect();
    projects.sort();
    projects.dedup();
    let icons = soulshale_plugins::icons(&projects).unwrap_or_default();
    Ok(json!({ "installed": all, "icons": icons }))
}

/// Runs a command of the desktop app away from the async runtime.
async fn on_state<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce(State<'_, AppState>) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let handle = app.clone();
    blocking(app.clone(), move |_| work(handle.state())).await
}

/// Only one from the list: never a path made up by the phone.
async fn known_backup(app: &AppHandle, server: i64, file: &str) -> Result<(), String> {
    let all = on_state(app, move |state| list_backups(state, server)).await?;
    if all.iter().any(|b| b.file_name == file) {
        Ok(())
    } else {
        Err("That backup no longer exists.".to_string())
    }
}

/// Tasks have one numbering for all the servers.
fn own_task(state: &AppState, server: i64, id: i64) -> Result<(), String> {
    let all = with_db(state, |db| db.schedules(Some(server)))?;
    if all.iter().any(|task| task.id == id) {
        Ok(())
    } else {
        Err("That task no longer exists.".to_string())
    }
}

async fn save_settings(
    app: &AppHandle,
    server: i64,
    changes: BTreeMap<String, String>,
) -> Result<(), String> {
    let new_port = changes.contains_key("server-port");
    // It is the name of a folder.
    if changes
        .get("level-name")
        .is_some_and(|name| name.contains(['/', '\\']) || name.contains(".."))
    {
        return Err("That request is not valid.".to_string());
    }
    let public = on_state(app, move |state| {
        // Starts from the file as it is now, so nothing else in it is lost.
        let mut all = get_properties(state.clone(), server)?;
        all.extend(changes);
        let public = tunnel_enabled(&state, server);
        save_properties(state, server, all)?;
        Ok(public)
    })
    .await?;
    if new_port && public {
        tunnel_enable(app.state(), server).await?;
    }
    Ok(())
}

fn start_of(state: &AppState, server: i64) -> Result<Value, String> {
    let record = record_of(state, server)?;
    let startup = with_db(state, |db| db.startup(server))?;
    let pc = memory_info();
    Ok(json!({
        "ramMb": record.ram_mb,
        "preset": startup.preset,
        "cpuCores": startup.cpu_cores,
        "reserveRam": startup.reserve_ram,
        "autoStart": startup.auto_start,
        "restartOnCrash": startup.restart_on_crash,
        "sleepAfter": startup.sleep_after,
        "hasCustom": !startup.custom.is_empty(),
        "totalMb": pc.as_ref().map(|pc| pc.total_mb),
        "cores": pc.map(|pc| pc.cpu_cores),
    }))
}

/// What is only written on the PC (Java's arguments) stays as it was.
fn save_start(state: State<'_, AppState>, server: i64, new: Start) -> Result<(), String> {
    let mut startup = with_db(&state, |db| db.startup(server))?;
    startup.preset = serde_json::from_value(Value::from(new.preset))
        .map_err(|_| "That request is not valid.".to_string())?;
    startup.cpu_cores = new.cpu_cores;
    startup.reserve_ram = new.reserve_ram;
    startup.auto_start = new.auto_start;
    startup.restart_on_crash = new.restart_on_crash;
    startup.sleep_after = new.sleep_after;
    if let Some([list, waking, denied]) = new.sleep_texts {
        startup.sleep_texts = fogat_core::sleep::SleepTexts {
            list,
            waking,
            denied,
        };
    }
    save_startup(state, server, new.ram_mb, startup)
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
    from: &str,
) -> Result<(), String> {
    let list = |list: &str, adding| {
        let change = people::ListChange {
            list,
            name,
            reason: Some(text.trim()).filter(|t| !t.is_empty()),
            until: None,
            adding,
            by: Some(from),
        };
        people::edit_players(state, server, &change).map(|_| ())
    };
    let now = |action| people::act_on(state, server, action, name, text, Some(from));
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

#[tauri::command(async)]
pub fn remote_rename(
    app: AppHandle,
    state: State<'_, AppState>,
    device: i64,
    name: String,
) -> Result<(), String> {
    with_db(&state, |db| db.rename_phone(device, &name))?;
    // Its servers are listed here under that name.
    let _ = app.emit("far-changed", ());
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
    #[cfg(desktop)]
    far::refresh(&app)?;
    refresh(&app, &state)
}
