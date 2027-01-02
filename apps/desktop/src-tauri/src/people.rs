//! Commands of the Players page: how each one looks, what they carry, what has
//! been done to them and the bans that end.

use super::*;
use fogat_core::items::{ItemName, Items};
use fogat_core::moderation::{self, Deed, Ended};
use fogat_core::playerdata::{self, PlayerState};
use fogat_core::skins::{self, Skin};

/// Enough for a full inventory with its boxes; more is a mistake.
const MOST_ITEMS: usize = 600;
const SAVE_WAIT: Duration = Duration::from_secs(20);

/// How a change of a list is written in the history.
fn deed_name(list: players::PlayerList, adding: bool) -> &'static str {
    use players::PlayerList::{BannedIps, BannedPlayers, Ops, Whitelist};
    match (list, adding) {
        (Whitelist, true) => "allow",
        (Whitelist, false) => "disallow",
        (Ops, true) => "op",
        (Ops, false) => "deop",
        (BannedPlayers, true) => "ban",
        (BannedPlayers, false) => "pardon",
        (BannedIps, true) => "banIp",
        (BannedIps, false) => "pardonIp",
    }
}

/// It is already done: not being able to write it down does not undo it.
fn note(
    dir: &Path,
    player: &str,
    action: &str,
    detail: &str,
    until: Option<i64>,
    by: Option<&str>,
) {
    let detail = detail.chars().filter(|c| !c.is_control()).take(200);
    let deed = Deed {
        at: backups::epoch_now(),
        player: player.trim().to_string(),
        action: action.to_string(),
        detail: detail.collect(),
        until,
        by: by.map(str::to_string),
    };
    if let Err(err) = moderation::note(dir, deed) {
        logs::error(&err.to_string());
    }
}

/// What to do with a player of a list, and who asks: a phone, or nobody else.
pub struct ListChange<'a> {
    pub list: &'a str,
    pub name: &'a str,
    pub reason: Option<&'a str>,
    /// Only for bans.
    pub until: Option<i64>,
    pub adding: bool,
    pub by: Option<&'a str>,
}

pub fn edit_players(
    state: &AppState,
    server_id: i64,
    change: &ListChange,
) -> Result<Vec<players::PlayerEntry>, String> {
    let list = list_of(change.list)?;
    let until = change
        .until
        .filter(|_| change.adding && list == players::PlayerList::BannedPlayers);
    if until.is_some_and(|until| until <= backups::epoch_now()) {
        return Err("The end of the ban has to be in the future.".to_string());
    }
    let entries = change_list(state, server_id, list, change, until)?;
    let dir = server_dir(state, server_id)?;
    let action = deed_name(list, change.adding);
    let reason = change.reason.unwrap_or_default();
    note(&dir, change.name, action, reason, until, change.by);
    Ok(entries)
}

/// A running server changes its own lists through the console; the files are
/// only edited while it is stopped.
fn change_list(
    state: &AppState,
    server_id: i64,
    list: players::PlayerList,
    change: &ListChange,
    until: Option<i64>,
) -> Result<Vec<players::PlayerEntry>, String> {
    let ListChange {
        name,
        reason,
        adding,
        ..
    } = *change;
    let dir = server_dir(state, server_id)?;
    let in_files = || {
        if adding {
            players::add_until(&dir, list, name, reason, until)
        } else {
            players::remove(&dir, list, name)
        }
        .map_err(report)
    };
    let status = state.processes.status(server_id);
    if !status.running {
        let _guard = reserve(state, server_id)?;
        return in_files();
    }
    if !status.ready {
        return Err(
            "The server is still starting. Wait until it is ready and try again.".to_string(),
        );
    }
    let say = |command: &str| {
        state
            .processes
            .send_command(server_id, command)
            .map_err(report)
    };
    if altay::is_here(&dir) {
        let command = altay::live_command(list, adding, name, reason).map_err(report)?;
        say(&command)?;
        return applied(&dir, list, name, adding);
    }
    if bds::is_bedrock(&dir) {
        let entries = in_files()?;
        // Chorus reads them when it starts.
        if let Some(command) = bds::reload_command(list).filter(|_| !chorus::is_here(&dir)) {
            say(command)?;
        }
        return Ok(entries);
    }
    let name = players::check_name(list, name).map_err(report)?;
    say(&players::live_command(list, adding, name, reason).map_err(report)?)?;
    applied(&dir, list, name, adding)
}

/// Waits for the server to have written the change in its list.
fn applied(
    dir: &Path,
    list: players::PlayerList,
    name: &str,
    adding: bool,
) -> Result<Vec<players::PlayerEntry>, String> {
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(100));
        // A read halfway through the server's own write fails: just retry.
        if let Ok(entries) = players::read_list(dir, list) {
            if players::contains(&entries, name) == adding {
                return Ok(entries);
            }
        }
    }
    Err("Minecraft did not apply the change. Check the console for the reason.".to_string())
}

/// Something done right now to someone who is connected.
pub fn act_on(
    state: &AppState,
    server_id: i64,
    action: players::PlayerAction,
    name: &str,
    value: &str,
    by: Option<&str>,
) -> Result<(), String> {
    let dir = server_dir(state, server_id)?;
    let bedrock = bds::is_bedrock(&dir);
    use players::PlayerAction as Do;
    if chorus::is_here(&dir)
        && !matches!(
            action,
            Do::Give | Do::Heal | Do::Feed | Do::Levels | Do::Kill
        )
        || altay::is_here(&dir) && matches!(action, Do::Levels | Do::BanIp)
    {
        let kind = record_of(state, server_id)?.kind;
        return Err(format!("{kind} cannot do that yet."));
    }
    let command = players::action_command(action, name, value, bedrock).map_err(report)?;
    if !state.processes.status(server_id).ready {
        return Err("This server is not running.".to_string());
    }
    state
        .processes
        .send_command(server_id, &command)
        .map_err(report)?;
    note(&dir, name, action.name(), value, None, by);
    Ok(())
}

/// Lifts the bans whose time is over. What cannot be done now, because the
/// server is starting or busy, is for the next round.
pub fn lift_ended_bans(state: &AppState) {
    let now = backups::epoch_now();
    for record in with_db(state, |db| db.list_servers()).unwrap_or_default() {
        let Ok(dir) = server_dir(state, record.id) else {
            continue;
        };
        for ended in moderation::ended(&dir, now) {
            let name = match ended {
                Ended::Forget(name) => name,
                Ended::Lift(name) => {
                    let change = ListChange {
                        list: "bannedPlayers",
                        name: &name,
                        reason: None,
                        until: None,
                        adding: false,
                        by: None,
                    };
                    let list = players::PlayerList::BannedPlayers;
                    if change_list(state, record.id, list, &change, None).is_err() {
                        continue;
                    }
                    name
                }
            };
            note(&dir, &name, moderation::EXPIRED, "", None, None);
        }
    }
}

#[tauri::command]
pub async fn player_skin(
    app: AppHandle,
    name: String,
    uuid: Option<String>,
) -> Result<Option<Skin>, String> {
    blocking(app, move |state| {
        // Without internet there is a letter instead: nothing to report.
        skins::skin(&state.app_data.join("skins"), &name, uuid.as_deref())
            .map_err(|err| err.to_string())
    })
    .await
}

pub fn state_of(
    state: &AppState,
    server_id: i64,
    name: &str,
    uuid: &str,
) -> Result<Option<PlayerState>, String> {
    let dir = server_dir(state, server_id)?;
    let status = state.processes.status(server_id);
    // What they carry is in the server's memory while they play.
    let playing = status.players.iter().any(|p| p.eq_ignore_ascii_case(name));
    if bds::is_bedrock(&dir) {
        if status.ready && playing {
            let held = state
                .processes
                .with_bedrock_saving_paused(server_id, SAVE_WAIT, |sizes| {
                    playerdata::read_bedrock(&dir, uuid, Some(&sizes))
                });
            return held.map_err(report);
        }
    } else if status.ready && playing {
        state
            .processes
            .save_now(server_id, SAVE_WAIT)
            .map_err(report)?;
    }
    playerdata::read(&dir, uuid).map_err(report)
}

#[tauri::command]
pub async fn player_state(
    app: AppHandle,
    server_id: i64,
    name: String,
    uuid: String,
) -> Result<Option<PlayerState>, String> {
    blocking(app, move |state| state_of(state, server_id, &name, &uuid)).await
}

/// Takes away what is in one place, if it is still what the person saw there.
#[tauri::command]
pub async fn remove_player_item(
    app: AppHandle,
    server_id: i64,
    name: String,
    uuid: String,
    place: String,
    slot: i64,
    item: String,
) -> Result<Option<PlayerState>, String> {
    blocking(app, move |state| {
        let place = Place {
            place: &place,
            slot,
            item: &item,
        };
        take_item(state, server_id, &name, &uuid, &place, None)
    })
    .await
}

/// One place of what a player carries, and what was seen there.
pub struct Place<'a> {
    pub place: &'a str,
    pub slot: i64,
    pub item: &'a str,
}

pub fn take_item(
    state: &AppState,
    server_id: i64,
    name: &str,
    uuid: &str,
    seen: &Place,
    by: Option<&str>,
) -> Result<Option<PlayerState>, String> {
    let status = state.processes.status(server_id);
    let playing = status.players.iter().any(|p| p.eq_ignore_ascii_case(name));
    if !status.ready || !playing {
        return Err("The player has to be connected to change what they carry.".to_string());
    }
    let nowhere = || "That place of the inventory does not exist.".to_string();
    let record = record_of(state, server_id)?;
    let command = if bds::is_bedrock_kind(&record.kind) {
        let slot = playerdata::bedrock_slot_name(seen.place, seen.slot).ok_or_else(nowhere)?;
        players::empty_bedrock_slot_command(name, &slot)
    } else {
        let slot = playerdata::slot_name(seen.place, seen.slot).ok_or_else(nowhere)?;
        players::empty_slot_command(name, &slot, &record.version)
    }
    .map_err(report)?;
    let there = |now: &Option<PlayerState>| {
        now.as_ref()
            .and_then(|now| now.item_at(seen.place, seen.slot))
            .is_some_and(|found| found.id == seen.item)
    };
    if !there(&state_of(state, server_id, name, uuid)?) {
        return Err("The player has moved that item. Look again and retry.".to_string());
    }
    state
        .processes
        .send_command(server_id, &command)
        .map_err(report)?;
    let after = state_of(state, server_id, name, uuid)?;
    if there(&after) {
        return Err(
            "Minecraft did not apply the change. Check the console for the reason.".to_string(),
        );
    }
    let dir = server_dir(state, server_id)?;
    note(&dir, name, "removeItem", seen.item, None, by);
    Ok(after)
}

#[tauri::command(async)]
pub fn player_history(state: State<'_, AppState>, server_id: i64) -> Result<Vec<Deed>, String> {
    Ok(moderation::history(&server_dir(&state, server_id)?))
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ItemsProgress {
    server_id: i64,
    message: String,
}

/// Bedrock's items look like Java's, and only Java's can be downloaded: the
/// newest version or, without internet, the last one that was.
fn java_looks(cache: &Path) -> Result<String, String> {
    static NEWEST: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    if let Some(version) = NEWEST.get() {
        return Ok(version.clone());
    }
    match fogat_core::mcjars::list_versions("Vanilla") {
        Ok(versions) => {
            let version = versions.into_iter().next().unwrap_or_default();
            Ok(NEWEST.get_or_init(|| version).clone())
        }
        Err(err) => fogat_core::items::last_used(cache).ok_or_else(|| report(err)),
    }
}

fn open_items(app: &AppHandle, state: &AppState, server_id: i64) -> Result<Items, String> {
    let record = record_of(state, server_id)?;
    let version = if bds::is_bedrock_kind(&record.kind) {
        java_looks(&state.app_data.join("items"))?
    } else {
        record.version
    };
    let language = with_db(state, |db| db.get_settings())?.language;
    let mut tell = |message: String| {
        let _ = app.emit("items-progress", ItemsProgress { server_id, message });
    };
    Items::open(
        &state.app_data.join("items"),
        &version,
        &language,
        &mut tell,
    )
    .map_err(report)
}

#[derive(Default, Serialize)]
pub struct Looks {
    names: BTreeMap<String, String>,
    /// As images; those of a mod, or that the game draws by itself, are not here.
    icons: BTreeMap<String, String>,
    enchantments: BTreeMap<String, String>,
}

/// The pictures and names of some items. The first time it downloads them.
#[tauri::command]
pub async fn item_looks(
    app: AppHandle,
    server_id: i64,
    items: Vec<String>,
    enchantments: Vec<String>,
) -> Result<Looks, String> {
    let handle = app.clone();
    blocking(app, move |state| {
        let mut game = open_items(&handle, state, server_id)?;
        let bedrock = bds::is_bedrock_kind(&record_of(state, server_id)?.kind);
        let mut looks = Looks::default();
        for id in items.into_iter().take(MOST_ITEMS) {
            let own = if bedrock {
                fogat_core::items::from_bedrock(&id)
            } else {
                id.clone()
            };
            if let Some(name) = game.name(&own) {
                looks.names.insert(id.clone(), name);
            }
            if let Some(icon) = game.icon(&own) {
                looks.icons.insert(id, fogat_core::image_url(&icon));
            }
        }
        for id in enchantments.into_iter().take(MOST_ITEMS) {
            if let Some(name) = game.enchantment(&id) {
                looks.enchantments.insert(id, name);
            }
        }
        Ok(looks)
    })
    .await
}

/// Every item there is, to give one.
#[tauri::command]
pub async fn item_list(app: AppHandle, server_id: i64) -> Result<Vec<ItemName>, String> {
    let handle = app.clone();
    blocking(app, move |state| {
        Ok(open_items(&handle, state, server_id)?.all())
    })
    .await
}
