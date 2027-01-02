//! Public addresses under xero.lol: which name each server has, and letting
//! players in only while it is running.

use super::*;
use fogat_tunnel::browser::Page;
use fogat_tunnel::xero::{
    AccountReply, AccountRequest, DiscordRequest, Overview, Region, Target, XeroTunnel,
};

fn key(server_id: i64) -> String {
    format!("public_{server_id}")
}

/// The server's name under xero.lol, if it has one.
pub fn name_of(state: &AppState, server_id: i64) -> Option<String> {
    let name = with_db(state, |db| db.get_meta(&key(server_id))).ok()??;
    (!name.is_empty()).then_some(name)
}

pub fn forget(state: &AppState, server_id: i64) {
    let _ = with_db(state, |db| db.set_meta(&key(server_id), ""));
}

fn target_of(state: &AppState, record: &ServerRecord) -> Option<Target> {
    let dir = dir_of(record, &with_db(state, |db| db.get_settings()).ok()?);
    let (map, ports) = network::opened(state, record.id, &dir);
    if bds::is_bedrock_kind(&record.kind) {
        return Some(Target {
            java: None,
            bedrock: Some(properties::server_port(&dir)),
            map,
            ports,
            ..Target::default()
        });
    }
    Some(Target {
        java: Some(properties::server_port(&dir)),
        bedrock: geyser::bedrock_port(&dir),
        map,
        ports,
        ..Target::default()
    })
}

/// What is said of the names must be what is true here when it is said.
static HOLDING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// How often to ask whether another device took one.
const ASK_AGAIN: Duration = Duration::from_secs(300);

/// Each name with what its server is called.
fn given(state: &AppState) -> Result<BTreeMap<String, String>, String> {
    let servers = with_db(state, |db| db.list_servers())?;
    Ok(servers
        .into_iter()
        .filter_map(|s| Some((name_of(state, s.id)?, s.name)))
        .collect())
}

/// Takes the name for a server of here. Two devices with the same one would
/// push each other out for ever.
async fn take(state: &AppState, server_id: i64, name: &str) -> Result<(), String> {
    let mut have = given(state)?;
    if let Some(previous) = name_of(state, server_id) {
        have.remove(&previous);
    }
    have.insert(name.to_string(), record_of(state, server_id)?.name);
    match state.public.hold(&have, Some(name)).await {
        Err(err) if state.public.held_away(name) => Err(report(err)),
        // Nobody else had it: it will be said later.
        _ => Ok(()),
    }
}

/// The ones that another device took are not of any server of here any more.
async fn say_holders(state: &AppState) -> Result<BTreeMap<String, String>, String> {
    let _turn = HOLDING.lock().await;
    let have = given(state)?;
    let lost = state.public.hold(&have, None).await.map_err(report)?;
    for name in lost {
        if let Some(id) = holders(state)?.get(&name).copied() {
            logs::info("An address is now in use on another device");
            state.public.stop(&name);
            forget(state, id);
            inviting::unshare(state, id);
        }
    }
    given(state)
}

fn follow_holders(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut said = BTreeMap::new();
        let mut next = std::time::Instant::now();
        let mut failed = false;
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            let Some(state) = app.try_state::<AppState>() else {
                continue;
            };
            let Ok(now) = given(&state) else { continue };
            let due = next <= std::time::Instant::now();
            let changed = now != said && (due || !failed);
            if !changed && (!due || now.is_empty()) {
                continue;
            }
            let answer = say_holders(&state).await;
            // Without network there is nothing to fix here.
            failed = answer.is_err();
            let pause = if failed {
                Duration::from_secs(60)
            } else {
                ASK_AGAIN
            };
            said = answer.unwrap_or(said);
            next = std::time::Instant::now() + pause;
        }
    });
}

/// Keeps what is open to the Internet equal to what is running, whatever the
/// reason a server started or stopped.
pub fn begin(app: &AppHandle) {
    follow_holders(app.clone());
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut wait: HashMap<String, std::time::Instant> = HashMap::new();
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let wanted = blocking(app.clone(), |state| {
                let servers = with_db(state, |db| db.list_servers())?;
                Ok(servers
                    .iter()
                    .filter(|s| state.processes.is_running(s.id) || state.sleepers.is_asleep(s.id))
                    .filter_map(|s| Some((name_of(state, s.id)?, target_of(state, s)?)))
                    .collect::<HashMap<_, _>>())
            })
            .await;
            let (Ok(wanted), Some(state)) = (wanted, app.try_state::<AppState>()) else {
                continue;
            };
            for name in state.public.serving() {
                if !wanted.contains_key(&name) {
                    state.public.stop(&name);
                }
            }
            for (name, target) in wanted {
                let due = wait
                    .get(&name)
                    .is_none_or(|t| t.elapsed() > Duration::from_secs(20));
                if state.public.target(&name).as_ref() == Some(&target) || !due {
                    continue;
                }
                match state.public.serve(&name, target).await {
                    Ok(()) => wait.remove(&name),
                    Err(err) => {
                        report(err);
                        wait.insert(name, std::time::Instant::now())
                    }
                };
            }
        }
    });
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicStatus {
    name: Option<String>,
    online: bool,
    /// Whether Bedrock players can join too, through Geyser.
    bedrock: bool,
    error: Option<String>,
    /// Names that other servers of this PC have.
    used: Vec<String>,
}

#[tauri::command]
pub async fn public_status(app: AppHandle, server_id: i64) -> Result<PublicStatus, String> {
    blocking(app, move |state| {
        let record = record_of(state, server_id)?;
        let name = name_of(state, server_id);
        let used = with_db(state, |db| db.list_servers())?
            .iter()
            .filter(|s| s.id != server_id)
            .filter_map(|s| name_of(state, s.id))
            .collect();
        Ok(PublicStatus {
            online: name.as_ref().is_some_and(|n| state.public.is_online(n)),
            bedrock: target_of(state, &record).is_some_and(|t| t.bedrock.is_some()),
            error: state.public.last_error(),
            name,
            used,
        })
    })
    .await
}

#[tauri::command]
pub async fn public_overview(state: State<'_, AppState>) -> Result<Overview, String> {
    state.public.overview().await.map_err(report)
}

/// Milliseconds to each place, the nearest first.
#[tauri::command]
pub async fn public_measure(regions: Vec<Region>) -> Result<Vec<(String, u32)>, String> {
    Ok(XeroTunnel::measure(&regions).await)
}

/// Gives the server a name: a new one, or one that was free in this PC.
#[tauri::command]
pub async fn public_claim(
    state: State<'_, AppState>,
    server_id: i64,
    name: String,
    region: String,
) -> Result<String, String> {
    record_of(&state, server_id)?;
    let old = name_of(&state, server_id);
    let others = with_db(&state, |db| db.list_servers())?;
    let wanted = name.trim().to_ascii_lowercase();
    if others
        .iter()
        .any(|s| s.id != server_id && name_of(&state, s.id).as_deref() == Some(&wanted))
    {
        return Err("Another of your servers already uses that address.".to_string());
    }
    let mine = state.public.overview().await.map_err(report)?.names;
    // The previous name may have gone away with an account
    let old = old.filter(|o| mine.iter().any(|n| n.name == *o));
    let name = state
        .public
        .claim(&wanted, &region, old.as_deref())
        .await
        .map_err(report)?;
    let _turn = HOLDING.lock().await;
    take(&state, server_id, &name).await?;
    with_db(&state, |db| db.set_meta(&key(server_id), &name))?;
    Ok(name)
}

/// Removes the server's name: nobody can join from outside any more.
#[tauri::command]
pub async fn public_release(state: State<'_, AppState>, server_id: i64) -> Result<(), String> {
    let Some(name) = name_of(&state, server_id) else {
        return Ok(());
    };
    let mine = state.public.overview().await.map_err(report)?.names;
    if mine.iter().any(|n| n.name == name) {
        state.public.release(&name).await.map_err(report)?;
    }
    state.public.stop(&name);
    forget(&state, server_id);
    inviting::unshare(&state, server_id);
    Ok(())
}

/// The names that servers of this PC have.
fn holders(state: &AppState) -> Result<HashMap<String, i64>, String> {
    let servers = with_db(state, |db| db.list_servers())?;
    Ok(servers
        .iter()
        .filter_map(|s| Some((name_of(state, s.id)?, s.id)))
        .collect())
}

/// Which server of this PC has each name.
#[tauri::command]
pub async fn public_names(app: AppHandle) -> Result<HashMap<String, i64>, String> {
    blocking(app, holders).await
}

/// A new name that no server has yet.
#[tauri::command]
pub async fn public_create(
    state: State<'_, AppState>,
    name: String,
    region: String,
) -> Result<String, String> {
    state
        .public
        .claim(&name, &region, None)
        .await
        .map_err(report)
}

/// Gives a name to another server, or to none. The one that server had is
/// free, and nothing is lost.
#[tauri::command]
pub async fn public_assign(
    state: State<'_, AppState>,
    name: String,
    server_id: Option<i64>,
) -> Result<(), String> {
    if let Some(id) = server_id {
        record_of(&state, id)?;
        let mine = state.public.overview().await.map_err(report)?.names;
        if !mine.iter().any(|n| n.name == name) {
            return Err(
                "This address no longer belongs to this PC. Choose another one.".to_string(),
            );
        }
    }
    let _turn = HOLDING.lock().await;
    let before = holders(&state)?.get(&name).copied();
    if before == server_id {
        return Ok(());
    }
    if let Some(id) = server_id {
        take(&state, id, &name).await?;
    }
    if let Some(old) = before {
        forget(&state, old);
        inviting::unshare(&state, old);
    }
    // It opens again by itself, now towards the other server.
    state.public.stop(&name);
    if let Some(id) = server_id {
        if let Some(previous) = name_of(&state, id) {
            state.public.stop(&previous);
        }
        with_db(&state, |db| db.set_meta(&key(id), &name))?;
    }
    Ok(())
}

/// Gives the name back: anybody can take it afterwards.
#[tauri::command]
pub async fn public_delete(state: State<'_, AppState>, name: String) -> Result<(), String> {
    let holder = holders(&state)?.get(&name).copied();
    state.public.release(&name).await.map_err(report)?;
    if let Some(id) = holder {
        forget(&state, id);
        inviting::unshare(&state, id);
    }
    Ok(())
}

const FEEDBACK_FILES: usize = 4;
const FEEDBACK_BYTES: u64 = 8 * 1024 * 1024;
const FEEDBACK_KINDS: [&str; 15] = [
    "png",
    "jpg",
    "jpeg",
    "gif",
    "webp",
    "txt",
    "log",
    "json",
    "yml",
    "yaml",
    "toml",
    "properties",
    "cfg",
    "conf",
    "zip",
];

#[derive(Serialize)]
pub struct Attached {
    path: String,
    name: String,
    size: u64,
}

/// Looks at the files chosen for a comment, before sending anything.
fn look_at(paths: &[String]) -> Result<Vec<Attached>, String> {
    if paths.len() > FEEDBACK_FILES {
        return Err(format!("You can attach up to {FEEDBACK_FILES} files."));
    }
    let mut found = Vec::new();
    for path in paths {
        let file = Path::new(path);
        let name = file
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let kind = file
            .extension()
            .map(|kind| kind.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let size = std::fs::metadata(file)
            .ok()
            .filter(|meta| meta.is_file() && meta.len() > 0)
            .map(|meta| meta.len());
        let Some(size) = size.filter(|_| FEEDBACK_KINDS.contains(&kind.as_str())) else {
            return Err(format!(
                "{name} cannot be attached. Choose images, text files or a .zip."
            ));
        };
        found.push(Attached {
            path: path.clone(),
            name,
            size,
        });
    }
    if found.iter().map(|file| file.size).sum::<u64>() > FEEDBACK_BYTES {
        return Err("The files are too large: 8 MB at most between all of them.".to_string());
    }
    Ok(found)
}

#[tauri::command(async)]
pub fn feedback_files(paths: Vec<String>) -> Result<Vec<Attached>, String> {
    look_at(&paths)
}

/// What somebody says about Fogat. Only this and what is shown next to it.
#[tauri::command]
pub async fn send_feedback(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: String,
    text: String,
    language: String,
    files: Vec<String>,
) -> Result<(), String> {
    let files = blocking(app.clone(), move |_| {
        look_at(&files)?
            .into_iter()
            .map(|file| {
                let bytes = std::fs::read(&file.path)
                    .map_err(|err| format!("Could not read {}: {err}", file.name))?;
                Ok((file.name, bytes))
            })
            .collect::<Result<Vec<_>, String>>()
    })
    .await?;
    let version = app.package_info().version.to_string();
    let system = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    state
        .public
        .comment(&kind, &text, &version, &system, &language, files)
        .await
        .map_err(report)
}

#[tauri::command]
pub async fn public_account(
    state: State<'_, AppState>,
    request: AccountRequest,
) -> Result<AccountReply, String> {
    state.public.account(request).await.map_err(report)
}

/// The same with Discord, in the person's own browser. Nothing is returned if
/// it was cancelled.
#[tauri::command]
pub async fn public_discord(
    app: AppHandle,
    state: State<'_, AppState>,
    request: DiscordRequest,
    page: Page,
) -> Result<Option<AccountReply>, String> {
    let open = |url: &str| open_url(url).map_err(fogat_tunnel::TunnelError::message);
    #[cfg(mobile)]
    let _away = phone::Away::begin(&app);
    let reply = state.public.discord(request, page, open).await;
    // Back from the browser.
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_focus();
    }
    reply.map_err(report)
}

#[tauri::command]
pub fn public_discord_cancel(state: State<'_, AppState>) {
    state.public.cancel_discord();
}

/// Windows' explorer does not take addresses with parameters well.
fn open_url(url: &str) -> Result<(), String> {
    if cfg!(windows) {
        return std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
            .map(|_| ())
            .map_err(|err| report(format!("Could not open it: {err}")));
    }
    open_in_system(url)
}
