//! Puts servers to sleep when nobody plays and wakes them up when someone
//! wants to come in.

use super::*;
use fogat_core::sleep;

/// How long each server has been empty: which start it was and since when.
#[derive(Default)]
pub struct Idle(HashMap<i64, (i64, i64)>);

pub fn begin(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        resume(&state);
    }
    let idle = Mutex::new(Idle::default());
    automation::every(app, Duration::from_secs(5), move |app, state| {
        if let Ok(mut idle) = idle.lock() {
            tend(app, state, &mut idle);
        }
    });
}

const ASLEEP: &str = "asleep_in_update";

/// Notes which ones are asleep, so that the Fogat that opens next goes on.
pub fn note(state: &AppState) {
    let ids: Vec<String> = state.sleepers.ids().iter().map(i64::to_string).collect();
    let _ = with_db(state, |db| db.set_meta(ASLEEP, &ids.join(",")));
}

/// The ones that were asleep when Fogat was updated.
fn resume(state: &AppState) {
    let noted = with_db(state, |db| db.get_meta(ASLEEP)).ok().flatten();
    let Some(noted) = noted.filter(|ids| !ids.is_empty()) else {
        return;
    };
    let _ = with_db(state, |db| db.set_meta(ASLEEP, ""));
    for id in noted.split(',').filter_map(|id| id.parse().ok()) {
        let (Ok(record), Ok(settings), Ok(startup)) = (
            record_of(state, id),
            with_db(state, |db| db.get_settings()),
            with_db(state, |db| db.startup(id)),
        ) else {
            continue;
        };
        if startup.sleep_after > 0 && !state.processes.is_running(id) {
            lay_down(state, id, &dir_of(&record, &settings), startup.sleep_texts);
        }
    }
}

fn tend(app: &AppHandle, state: &AppState, idle: &mut Idle) {
    let (Ok(servers), Ok(settings)) = (
        with_db(state, |db| db.list_servers()),
        with_db(state, |db| db.get_settings()),
    ) else {
        return;
    };
    for id in state.sleepers.ids() {
        if !servers.iter().any(|s| s.id == id) {
            state.sleepers.rouse(id);
        }
    }
    let now = backups::epoch_now();
    for record in servers {
        let id = record.id;
        let Ok(startup) = with_db(state, |db| db.startup(id)) else {
            continue;
        };
        let dir = dir_of(&record, &settings);
        if state.sleepers.is_asleep(id) {
            let port = properties::server_port(&dir);
            if startup.sleep_after == 0 {
                state.sleepers.rouse(id);
            } else if state.sleepers.port(id) != Some(port) {
                // Not while it is being started.
                let Ok(_guard) = reserve(state, id) else {
                    continue;
                };
                if !state.sleepers.is_asleep(id) {
                    continue;
                }
                lay_down(state, id, &dir, startup.sleep_texts);
            }
            continue;
        }
        let status = state.processes.status(id);
        let started = status.started_at.unwrap_or_default();
        let wants = startup.sleep_after > 0 && !bds::is_bedrock_kind(&record.kind);
        if !wants || !status.ready || !status.players.is_empty() {
            idle.0.remove(&id);
            continue;
        }
        let since = match idle.0.get(&id) {
            Some((start, since)) if *start == started => *since,
            _ => {
                idle.0.insert(id, (started, now));
                now
            }
        };
        if now - since < i64::from(startup.sleep_after) * 60 {
            continue;
        }
        // Without an answer it stays on: someone could be inside.
        if sleep::players_online(&dir).ok() != Some(0) {
            idle.0.insert(id, (started, now));
            continue;
        }
        // One thread per server: the rest must not wait while this one saves.
        idle.0.remove(&id);
        let app = app.clone();
        std::thread::spawn(move || {
            let Some(state) = app.try_state::<AppState>() else {
                return;
            };
            // Something is using its files: there will be another round.
            let Ok(_guard) = reserve(&state, id) else {
                return;
            };
            if stop_politely(&state.processes, id).is_ok() && !state.closing.load(Ordering::SeqCst)
            {
                lay_down(&state, id, &dir, startup.sleep_texts);
            }
        });
    }
}

pub fn lay_down(state: &AppState, id: i64, dir: &Path, texts: sleep::SleepTexts) {
    if let Err(err) = state.sleepers.lay_down(id, dir, texts) {
        logs::error(&err.to_string());
    }
}

/// Someone wants to come in.
pub fn wake(app: &AppHandle, id: i64) {
    let app = app.clone();
    std::thread::spawn(move || {
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        // A backup may have it for a while.
        for _ in 0..60 {
            if !state.sleepers.is_asleep(id) || state.closing.load(Ordering::SeqCst) {
                return;
            }
            let Err(err) = automation::launch_now(&app, &state, id) else {
                return;
            };
            if !state.sleepers.is_asleep(id) {
                logs::error(&err);
                automation::could_not_start(&app, id, err);
                return;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}
