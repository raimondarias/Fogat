//! Invitations: what a friend needs to join, for the page that shows it.

use super::*;
use fogat_core::invite::{self, About};
use fogat_protocol::invite::Invitation;

fn key(server_id: i64) -> String {
    format!("invite_{server_id}")
}

fn is_shared(state: &AppState, server_id: i64) -> bool {
    with_db(state, |db| db.get_meta(&key(server_id)))
        .ok()
        .flatten()
        .is_some_and(|value| value == "1")
}

pub fn forget(state: &AppState, server_id: i64) {
    let _ = with_db(state, |db| db.set_meta(&key(server_id), ""));
}

fn read(state: &AppState, record: &ServerRecord) -> Result<Invitation, String> {
    let dir = dir_of(record, &with_db(state, |db| db.get_settings())?);
    let rows = with_db(state, |db| db.list_installed_mods(record.id))?;
    let about = About {
        name: &record.name,
        kind: &record.kind,
        version: &record.version,
        jar: jar_of(record),
    };
    let mut invitation = invite::invitation(&dir, &about, &rows);
    // Who may join; the page already knows the address it was opened with.
    if record.kind == bds::KIND || geyser::bedrock_port(&dir).is_some() {
        invitation.bedrock = Some(String::new());
    }
    if record.kind != bds::KIND {
        invitation.java = Some(String::new());
    }
    Ok(invitation)
}

/// Answers whoever opens the address of a server in a browser.
pub fn begin(app: &AppHandle) {
    let handle = app.clone();
    app.state::<AppState>().public.invite_with(move |name| {
        let state = handle.try_state::<AppState>()?;
        let servers = with_db(&state, |db| db.list_servers()).ok()?;
        let record = servers
            .iter()
            .find(|s| public::name_of(&state, s.id).as_deref() == Some(name))?;
        if !is_shared(&state, record.id) {
            return None;
        }
        let mut invitation = read(&state, record).ok()?;
        let own = format!("{name}.{}", fogat_protocol::names::DOMAIN);
        invitation.bedrock = invitation.bedrock.map(|_| format!("{own}:19132"));
        invitation.java = invitation.java.map(|_| own);
        Some(invitation)
    });
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvitationView {
    /// Nothing until it is shared, or without any address.
    link: Option<String>,
    /// It always shows what the server has now, while it is on.
    live: bool,
    mods: usize,
    /// Mods that are not on Modrinth, which the friend has to look for.
    others: Vec<String>,
}

/// `address` is the one from playit.gg, for a server without a name of its own.
#[tauri::command]
pub async fn get_invitation(
    app: AppHandle,
    server_id: i64,
    address: Option<String>,
) -> Result<InvitationView, String> {
    blocking(app, move |state| {
        let record = record_of(state, server_id)?;
        let mut invitation = read(state, &record)?;
        let (mods, others) = (invitation.mods.len(), invitation.others.clone());
        let name = public::name_of(state, server_id);
        let live = name.is_some();
        let link = match name {
            Some(name) => is_shared(state, server_id).then(|| invite::live_link(&name)),
            None => address.and_then(|address| {
                // That address only takes to the Java server.
                invitation.java = Some(address);
                invitation.bedrock = None;
                invite::whole_link(&invitation.tidy()?)
            }),
        };
        Ok(InvitationView {
            link,
            live,
            mods,
            others,
        })
    })
    .await
}

#[tauri::command]
pub fn share_invitation(
    state: State<'_, AppState>,
    server_id: i64,
    shared: bool,
) -> Result<(), String> {
    record_of(&state, server_id)?;
    let value = if shared { "1" } else { "" };
    with_db(&state, |db| db.set_meta(&key(server_id), value))
}
