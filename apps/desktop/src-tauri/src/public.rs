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
    if record.kind == bds::KIND {
        return Some(Target {
            java: None,
            bedrock: Some(properties::server_port(&dir)),
            blocked: Vec::new(),
        });
    }
    Some(Target {
        java: Some(properties::server_port(&dir)),
        bedrock: geyser::bedrock_port(&dir),
        blocked: Vec::new(),
    })
}

/// Keeps what is open to the Internet equal to what is running, whatever the
/// reason a server started or stopped.
pub fn begin(app: &AppHandle) {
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
    Ok(())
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
