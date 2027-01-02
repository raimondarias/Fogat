//! Invitations: what a friend needs to join, for the page that shows it.

use super::*;
use fogat_core::invite::{self, About};
use fogat_core::page;
use fogat_protocol::design::Design;
use fogat_protocol::invite::{Invitation, Players};

fn key(server_id: i64) -> String {
    format!("invite_{server_id}")
}

fn is_shared(state: &AppState, server_id: i64) -> bool {
    with_db(state, |db| db.get_meta(&key(server_id)))
        .ok()
        .flatten()
        .is_some_and(|value| value == "1")
}

/// Where the design of its page is.
fn page_dir(state: &AppState, server_id: i64) -> PathBuf {
    state
        .app_data
        .join("invitations")
        .join(server_id.to_string())
}

pub fn forget(state: &AppState, server_id: i64) {
    if let Err(err) = page::forget(&page_dir(state, server_id)) {
        eprintln!("The page of server {server_id} was not removed: {err}");
    }
    unshare(state, server_id);
}

/// Stops sharing the page without losing its design.
pub fn unshare(state: &AppState, server_id: i64) {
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
    if bds::is_bedrock_kind(&record.kind) || geyser::bedrock_port(&dir).is_some() {
        invitation.bedrock = Some(String::new());
    }
    if !bds::is_bedrock_kind(&record.kind) {
        invitation.java = Some(String::new());
    }
    Ok(invitation)
}

/// The server of a name, if it shares its invitation.
fn shared_as(state: &AppState, name: &str) -> Option<ServerRecord> {
    let servers = with_db(state, |db| db.list_servers()).ok()?;
    servers
        .into_iter()
        .find(|s| public::name_of(state, s.id).as_deref() == Some(name) && is_shared(state, s.id))
}

/// What the page shows and changes at every moment.
fn dress(state: &AppState, record: &ServerRecord, invitation: &mut Invitation) {
    let Ok(settings) = with_db(state, |db| db.get_settings()) else {
        return;
    };
    let dir = dir_of(record, &settings);
    invitation.map = network::opened(state, record.id, &dir).0.is_some();
    invitation.design = page::load(&page_dir(state, record.id));
    if invitation.design.as_ref().is_some_and(Design::has_players) {
        let online = state.processes.status(record.id).players.len();
        let most = properties::read_properties(&dir)
            .ok()
            .and_then(|p| p.get("max-players")?.parse().ok());
        invitation.players = Some(Players {
            online: online.try_into().unwrap_or(u32::MAX),
            most,
        });
    }
}

/// Answers whoever opens the address of a server in a browser.
pub fn begin(app: &AppHandle) {
    let handle = app.clone();
    app.state::<AppState>()
        .public
        .pictures_with(move |name, image| {
            let state = handle.try_state::<AppState>()?;
            let dir = page_dir(&state, shared_as(&state, name)?.id);
            // Not the ones that were only tried in the editor.
            let shown = page::load(&dir)?.images().contains(&image);
            shown
                .then(|| page::image(&dir, image))?
                .map(|found| found.0)
        });
    let handle = app.clone();
    app.state::<AppState>().public.invite_with(move |name| {
        let state = handle.try_state::<AppState>()?;
        let record = shared_as(&state, name)?;
        let mut invitation = read(&state, &record).ok()?;
        dress(&state, &record, &mut invitation);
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
        let shared = is_shared(state, server_id);
        let link = match name {
            Some(name) => shared.then(|| invite::live_link(&name)),
            None if shared => address.and_then(|address| {
                // That address only takes to the Java server.
                invitation.java = Some(address);
                invitation.bedrock = None;
                invite::whole_link(&invitation.tidy()?)
            }),
            None => None,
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageView {
    /// Nothing while it has the usual look.
    design: Option<Design>,
    /// What the page would say now, to show it while it is designed.
    invitation: Invitation,
}

#[tauri::command]
pub async fn get_page(app: AppHandle, server_id: i64) -> Result<PageView, String> {
    blocking(app, move |state| {
        let record = record_of(state, server_id)?;
        let mut invitation = read(state, &record)?;
        dress(state, &record, &mut invitation);
        let own = public::name_of(state, server_id)
            .map(|name| format!("{name}.{}", fogat_protocol::names::DOMAIN));
        let own = own.unwrap_or_else(|| format!("example.{}", fogat_protocol::names::DOMAIN));
        invitation.bedrock = invitation.bedrock.map(|_| format!("{own}:19132"));
        invitation.java = invitation.java.map(|_| own);
        Ok(PageView {
            design: invitation.design.take(),
            invitation,
        })
    })
    .await
}

/// Without a design, the page has the usual look again.
#[tauri::command]
pub async fn save_page(
    app: AppHandle,
    server_id: i64,
    design: Option<Design>,
) -> Result<Option<Design>, String> {
    blocking(app, move |state| {
        record_of(state, server_id)?;
        let dir = page_dir(state, server_id);
        match design {
            Some(design) => page::save(&dir, design).map(Some),
            None => page::forget(&dir).map(|()| None),
        }
        .map_err(|err| err.to_string())
    })
    .await
}

/// `data` is the picture in base64, already made smaller by the interface.
#[tauri::command]
pub async fn add_page_image(
    app: AppHandle,
    server_id: i64,
    data: String,
) -> Result<String, String> {
    blocking(app, move |state| {
        record_of(state, server_id)?;
        page::add_encoded_image(&page_dir(state, server_id), &data).map_err(|err| err.to_string())
    })
    .await
}

/// A picture as an address that the interface can show.
#[tauri::command]
pub async fn page_image(app: AppHandle, server_id: i64, name: String) -> Result<String, String> {
    blocking(app, move |state| {
        page::image_url(&page_dir(state, server_id), &name).map_err(|err| err.to_string())
    })
    .await
}
