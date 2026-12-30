//! Other people who may use one server, by their Discord account. What each one
//! may do is kept here; auth.xero.lol only takes them the invitation.

use super::*;
use crate::remote::{changed, ready_keys, refresh, Phones};
use fogat_core::guests::{GuestDeed, GuestDeviceRow, GuestRow};
use fogat_protocol::guests::is_person;
use fogat_remote::messages::{Grant, Permission};
use fogat_remote::pc::{Guest, GuestDevice};
use serde_json::{json, Value};

const MOST: usize = 50;
const DEEDS: u32 = 100;
/// One change at a time, so that what is here and what our servers keep agree.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    people: Vec<Row>,
    log: Vec<GuestDeed>,
    /// Our servers did not answer: what is here still counts.
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    #[serde(flatten)]
    guest: GuestRow,
    /// `pending`, `accepted` or `declined`; nothing while it is not known.
    state: Option<String>,
    connected: bool,
    devices: Vec<GuestDeviceRow>,
}

#[derive(serde::Deserialize)]
struct Sent {
    person: String,
    server: i64,
    state: String,
    name: Option<String>,
}

fn sent(answer: &Value) -> Vec<Sent> {
    serde_json::from_value(answer["guests"].clone()).unwrap_or_default()
}

fn word(what: Permission) -> String {
    let word = json!(what);
    word.as_str().unwrap_or_default().to_string()
}

/// A permission this Fogat does not know is not given.
fn permission(word: &str) -> Option<Permission> {
    serde_json::from_value(Value::from(word)).ok()
}

/// What the sessions go by, as it is written now.
pub fn load(state: &AppState) -> Result<(Vec<Guest>, Vec<GuestDevice>), String> {
    let mut guests: Vec<Guest> = Vec::new();
    for row in with_db(state, |db| db.guests())? {
        let grant = Grant {
            server: row.server,
            may: row.may.iter().filter_map(|m| permission(m)).collect(),
            // One that cannot be read has already passed.
            until: row.until.map(|u| u64::try_from(u).unwrap_or(0)),
        };
        match guests.iter_mut().find(|g| g.person == row.person) {
            Some(guest) => guest.grants.push(grant),
            None => guests.push(Guest {
                person: row.person,
                grants: vec![grant],
            }),
        }
    }
    let devices = with_db(state, |db| db.guest_devices())?;
    let devices = devices.into_iter().map(device_of).collect();
    Ok((guests, devices))
}

pub fn device_of(row: GuestDeviceRow) -> GuestDevice {
    GuestDevice {
        id: row.id,
        person: row.person,
        name: row.name,
        key: row.public_key,
    }
}

fn overview(
    app: &AppHandle,
    state: &AppState,
    server: i64,
    answer: Result<Value, String>,
) -> Result<Overview, String> {
    let (sent, error) = match answer {
        Ok(answer) => (sent(&answer), None),
        Err(error) => (Vec::new(), Some(error)),
    };
    for one in &sent {
        if let Some(name) = &one.name {
            with_db(state, |db| db.name_guest(&one.person, name))?;
        }
    }
    Ok(Overview {
        people: rows(app, state, server, &sent)?,
        log: with_db(state, |db| db.guest_deeds(server, DEEDS))?,
        error,
    })
}

fn rows(app: &AppHandle, state: &AppState, server: i64, sent: &[Sent]) -> Result<Vec<Row>, String> {
    let connected = app
        .try_state::<Phones>()
        .map(|p| p.remote.guests_connected())
        .unwrap_or_default();
    let devices = with_db(state, |db| db.guest_devices())?;
    let guests = with_db(state, |db| db.guests())?;
    let here = guests.into_iter().filter(|g| g.server == server);
    Ok(here
        .map(|guest| {
            let theirs: Vec<_> = devices
                .iter()
                .filter(|d| d.person == guest.person)
                .cloned()
                .collect();
            let answer = sent
                .iter()
                .find(|s| s.person == guest.person && s.server == server);
            Row {
                state: answer.map(|s| s.state.clone()),
                connected: theirs.iter().any(|d| connected.contains(&d.id)),
                devices: theirs,
                guest,
            }
        })
        .collect())
}

/// Without `sync` it does not ask our servers how the invitations are.
#[tauri::command]
pub async fn guests_overview(app: AppHandle, server: i64, sync: bool) -> Result<Overview, String> {
    let _turn = TURN.lock().await;
    let state = app.state::<AppState>();
    let guests = with_db(&state, |db| db.guests())?;
    let mut answer = Ok(json!({}));
    if sync && guests.iter().any(|g| g.server == server) {
        answer = state.public.guests("list", json!({})).await.map_err(report);
    }
    // Taken away here while our servers could not be told.
    let gone = answer.as_ref().map(sent).unwrap_or_default();
    let is_here = |s: &Sent| {
        let mut all = guests.iter();
        all.any(|g| g.person == s.person && g.server == s.server)
    };
    for one in gone.iter().filter(|s| !is_here(s)) {
        let body = json!({ "person": one.person, "server": one.server });
        let _ = state.public.guests("withdraw", body).await;
    }
    overview(&app, &state, server, answer)
}

/// Invites someone, or changes what they may do. It counts at once here, so
/// taking a permission away does not wait for our servers.
#[tauri::command]
pub async fn guest_save(
    app: AppHandle,
    server: i64,
    person: String,
    may: Vec<Permission>,
    until: Option<i64>,
) -> Result<Overview, String> {
    let person = person.trim().to_string();
    if !is_person(&person) {
        return Err("That is not a Discord ID. It is a number of 17 to 20 digits.".to_string());
    }
    let now = backups::epoch_now();
    if until.is_some_and(|until| until <= now) {
        return Err("Choose a date that has not passed.".to_string());
    }
    let _turn = TURN.lock().await;
    let state = app.state::<AppState>();
    let record = record_of(&state, server)?;
    let guests = with_db(&state, |db| db.guests())?;
    let is_known = guests
        .iter()
        .any(|g| g.server == server && g.person == person);
    if !is_known && guests.iter().filter(|g| g.server == server).count() >= MOST {
        return Err("This server already has too many people with access.".to_string());
    }
    let handle = app.clone();
    let address = blocking(app.clone(), move |_| {
        let phones = handle.state::<Phones>();
        ready_keys(&phones)?;
        phones.remote.address().ok_or_else(|| {
            "The keys for controlling this PC from a phone could not be read.".to_string()
        })
    })
    .await?;
    let words: Vec<String> = may.iter().map(|m| word(*m)).collect();
    let (handle, who, kept) = (app.clone(), person.clone(), words.clone());
    let save = move |state: &AppState| {
        let may: Vec<&str> = kept.iter().map(String::as_str).collect();
        with_db(state, |db| db.save_guest(server, &who, &may, until, now))?;
        refresh(&handle, state)
    };
    let invite = state.public.guests(
        "invite",
        json!({
            "person": person,
            "server": server,
            "name": record.name.chars().take(60).collect::<String>(),
            "kind": record.kind,
            "may": words,
            "until": until,
            "room": address.0,
            "pc": address.1,
        }),
    );
    let answer = if is_known {
        blocking(app.clone(), save).await?;
        invite.await.map_err(report)
    } else {
        let answer = invite.await.map_err(report)?;
        blocking(app.clone(), save).await?;
        Ok(answer)
    };
    overview(&app, &state, server, answer)
}

/// They are out right now. The invitation is taken back when possible.
#[tauri::command]
pub async fn guest_remove(app: AppHandle, server: i64, person: String) -> Result<Overview, String> {
    let _turn = TURN.lock().await;
    let (handle, who) = (app.clone(), person.clone());
    blocking(app.clone(), move |state| {
        with_db(state, |db| db.remove_guest(server, &who))?;
        refresh(&handle, state)
    })
    .await?;
    let state = app.state::<AppState>();
    let body = json!({ "person": person, "server": server });
    let answer = state.public.guests("withdraw", body).await;
    overview(&app, &state, server, answer.map_err(report))
}

/// That browser has to ask again.
#[tauri::command(async)]
pub fn guest_forget_device(
    app: AppHandle,
    state: State<'_, AppState>,
    device: i64,
) -> Result<(), String> {
    with_db(&state, |db| db.remove_guest_device(device))?;
    refresh(&app, &state)?;
    changed(&app);
    Ok(())
}
