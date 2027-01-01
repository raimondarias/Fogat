//! The servers that other people share with the person of this PC. The account
//! service only introduces them: the PC that has the servers decides who comes
//! in and what each one may do, for every message.

use super::*;
use fogat_protocol::guests::link_word;
use fogat_remote::far::{Place, Talk};
use fogat_remote::messages::{read_key, write_key, Down};
use fogat_remote::pc::SITE;
use fogat_tunnel::xero::GuestSession;
use fogat_tunnel::{KeyStore, SystemKeyStore};
use serde_json::{json, Value};
use tokio::sync::Notify;

const SESSION: SystemKeyStore = SystemKeyStore("guest-session");
/// The links that were taken and still have to be shown to their PC, by
/// invitation.
const LINKS: SystemKeyStore = SystemKeyStore("guest-links");
const FAILED: &str = "It could not be completed. Try again.";
const LINK_OVER: &str = "That link has already been used or has expired. Ask for another one.";
const LINK_YOURS: &str = "That link is yours. Send it to the person you want to invite.";
const AWAY: &str = "hostOff";
const SIGNED_OUT: u16 = 401;

/// Whoever is signed in, with the account that they were signed in with.
#[derive(Serialize, Deserialize)]
struct Signed {
    account: String,
    guest: GuestSession,
}

#[derive(Default)]
pub struct Shared {
    signed: tokio::sync::Mutex<Option<Signed>>,
    /// Stops waiting for somebody to let this PC in.
    stop: Notify,
}

pub fn begin(app: &AppHandle) {
    app.manage(Shared::default());
}

async fn on_store<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce() -> Result<T, fogat_tunnel::TunnelError> + Send + 'static,
) -> Result<T, String> {
    blocking(app.clone(), move |_| work().map_err(report)).await
}

/// Asks as the Discord of the account of this PC. A session that ended is
/// opened again once.
async fn ask(app: &AppHandle, account: &str, what: &str, body: Value) -> Result<Value, String> {
    let shared = app.state::<Shared>();
    let state = app.state::<AppState>();
    let mut signed = shared.signed.lock().await;
    if signed.is_none() {
        let kept = on_store(app, || SESSION.load()).await?;
        *signed = kept.and_then(|text| serde_json::from_str(&text).ok());
    }
    if signed.as_ref().is_some_and(|s| s.account != account) {
        *signed = None;
    }
    for _ in 0..2 {
        let now = match signed.take() {
            Some(now) => now,
            None => {
                let guest = state.public.guest_session().await.map_err(report)?;
                let now = Signed {
                    account: account.to_string(),
                    guest,
                };
                let text = serde_json::to_string(&now).map_err(|_| FAILED)?;
                on_store(app, move || SESSION.save(&text)).await?;
                now
            }
        };
        let token = &now.guest.session;
        let answer = state.public.as_guest(what, &body, token).await;
        if matches!(answer, Ok((SIGNED_OUT, _))) {
            continue;
        }
        *signed = Some(now);
        return match answer.map_err(report)? {
            (200..=299, value) => Ok(value),
            (404, _) if what == "take" => Err(LINK_OVER.to_string()),
            (409, _) if what == "take" => Err(LINK_YOURS.to_string()),
            _ => Err(FAILED.to_string()),
        };
    }
    Err(FAILED.to_string())
}

/// What is no longer shared leaves this PC too.
async fn tidy(app: &AppHandle, list: &Value) -> Result<(), String> {
    let Some(all) = list["invitations"].as_array() else {
        return Err(FAILED.to_string());
    };
    let rooms: Vec<String> = all
        .iter()
        .filter(|one| one["accepted"] == true)
        .filter_map(|one| one["room"].as_str().map(String::from))
        .collect();
    let handle = app.clone();
    blocking(app.clone(), move |state| {
        let hosts = with_db(state, |db| db.far_hosts())?;
        let gone: Vec<_> = hosts.iter().filter(|h| !rooms.contains(&h.room)).collect();
        for host in &gone {
            with_db(state, |db| db.remove_far_host(host.id))?;
        }
        if gone.is_empty() {
            Ok(())
        } else {
            far::refresh(&handle)
        }
    })
    .await
}

/// `account` is the Discord of this PC, as the page knows it.
#[tauri::command]
pub async fn shared_list(app: AppHandle, account: String) -> Result<Value, String> {
    let list = ask(&app, &account, "invitations", json!({})).await?;
    tidy(&app, &list).await?;
    Ok(list)
}

#[tauri::command]
pub async fn shared_answer(
    app: AppHandle,
    account: String,
    id: String,
    accept: bool,
) -> Result<Value, String> {
    let body = json!({ "id": id, "accept": accept });
    let list = ask(&app, &account, "answer", body).await?;
    tidy(&app, &list).await?;
    Ok(list)
}

/// The end of an invitation link, from what somebody pasted.
fn secret_of(link: &str) -> Result<&str, String> {
    let secret = link.trim().strip_prefix(SITE);
    let secret = secret.and_then(|rest| rest.strip_prefix("/#join="));
    let is_good = |s: &&str| read_key(s).is_some();
    secret
        .filter(is_good)
        .ok_or_else(|| "That is not an invitation link of Fogat.".to_string())
}

/// What a link offers, before taking it.
#[tauri::command]
pub async fn shared_offer(state: State<'_, AppState>, link: String) -> Result<Value, String> {
    let body = json!({ "word": link_word(secret_of(&link)?) });
    match state.public.as_guest("offer", &body, "").await {
        Ok((200..=299, value)) => Ok(value),
        Ok((404, _)) => Err(LINK_OVER.to_string()),
        Ok(_) => Err(FAILED.to_string()),
        Err(error) => Err(report(error)),
    }
}

async fn kept_links(app: &AppHandle) -> Result<HashMap<String, String>, String> {
    let kept = on_store(app, || LINKS.load()).await?;
    Ok(kept
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default())
}

async fn keep_links(app: &AppHandle, links: &HashMap<String, String>) -> Result<(), String> {
    let text = serde_json::to_string(links).map_err(|_| FAILED)?;
    on_store(app, move || LINKS.save(&text)).await
}

/// Takes a link. Its PC still has to see it, which is `shared_enter` with the
/// `taken` of the answer: it can be away now.
#[tauri::command]
pub async fn shared_take(app: AppHandle, account: String, link: String) -> Result<Value, String> {
    let secret = secret_of(&link)?;
    let body = json!({ "word": link_word(secret) });
    let list = ask(&app, &account, "take", body).await?;
    let id = list["taken"].as_str().ok_or(FAILED)?.to_string();
    let mut links = kept_links(&app).await?;
    // Those of invitations that no longer exist go away.
    let all = list["invitations"].as_array().cloned().unwrap_or_default();
    links.retain(|id, _| all.iter().any(|one| one["id"] == id.as_str()));
    links.insert(id, secret.to_string());
    keep_links(&app, &links).await?;
    tidy(&app, &list).await?;
    Ok(list)
}

/// The first time in that PC: whoever has it sees the same number, which is
/// told with `shared-number`, and lets this one in.
#[tauri::command]
pub async fn shared_enter(app: AppHandle, account: String, id: String) -> Result<(), String> {
    let list = ask(&app, &account, "invitations", json!({})).await?;
    let gone = || "You no longer have access to that server.".to_string();
    let all = list["invitations"].as_array().ok_or_else(gone)?;
    let one = all.iter().find(|one| one["id"] == id.as_str());
    let text = |what: &str| one.and_then(|one| one[what].as_str()).unwrap_or_default();
    let (room, pc, host) = (text("room"), text("pc"), text("host"));
    let key = read_key(pc).ok_or_else(gone)?;
    let own = app.state::<remote::Phones>().remote.address();
    if own.is_some_and(|(own, _)| own == room) {
        return Err(gone());
    }
    let handle = app.clone();
    let mine = blocking(app.clone(), move |_| far::my_keys(&handle)).await?;
    let body = json!({ "id": id, "key": write_key(&mine.public) });
    let badge = ask(&app, &account, "badge", body).await?;
    let badge = badge["badge"].as_str().ok_or(FAILED)?.to_string();
    let place = Place {
        id: 0,
        room: room.to_string(),
        key,
    };
    let mut links = kept_links(&app).await?;
    let link = links.get(&id).cloned();
    let shared = app.state::<Shared>();
    let let_in = tokio::select! {
        () = shared.stop.notified() => return Err("cancelled".to_string()),
        let_in = introduce(&app, &mine.private, &place, (badge, link), &id) => let_in,
    };
    // Seen by its PC, for good or bad, it is of no more use.
    if !matches!(&let_in, Err(why) if why == AWAY) && links.remove(&id).is_some() {
        keep_links(&app, &links).await?;
    }
    let_in?;
    let (room, pc, host) = (room.to_string(), pc.to_string(), host.to_string());
    let handle = app.clone();
    blocking(app.clone(), move |state| {
        // With one more server of somebody already here, nothing else changes.
        let known = with_db(state, |db| db.far_hosts())?;
        if !known.iter().any(|h| h.room == room) {
            with_db(state, |db| db.add_far_host(&room, &pc, &host))?;
        }
        far::refresh(&handle)
    })
    .await
}

/// The page says the ones of a single word with the name of that person.
async fn introduce(
    app: &AppHandle,
    mine: &fogat_remote::noise::Key,
    place: &Place,
    (badge, link): (String, Option<String>),
    id: &str,
) -> Result<(), String> {
    let away = |_| AWAY.to_string();
    let name = system::pc_name();
    let mut talk = Talk::enter(SITE, mine, place, badge, link, &name)
        .await
        .map_err(away)?;
    loop {
        match talk.next().await.map_err(away)? {
            Down::Waiting => {
                let what = json!({ "id": id, "number": talk.number() });
                let _ = app.emit("shared-number", what);
            }
            Down::Welcome { .. } => return Ok(()),
            Down::Refused => return Err("hostRefused".to_string()),
            Down::Removed => return Err("You no longer have access to that server.".to_string()),
            _ => {}
        }
    }
}

#[tauri::command]
pub fn shared_cancel(shared: State<'_, Shared>) {
    shared.stop.notify_waiters();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_link_of_fogat_is_one() {
        let secret = fogat_protocol::guests::new_link().unwrap();
        let link = format!(" {SITE}/#join={secret}\n");
        assert_eq!(secret_of(&link), Ok(secret.as_str()));
        for bad in [
            secret.clone(),
            format!("{SITE}/#join="),
            format!("https://evil.example/#join={secret}"),
            format!("{SITE}/#shared"),
        ] {
            assert!(secret_of(&bad).is_err(), "{bad}");
        }
    }
}
