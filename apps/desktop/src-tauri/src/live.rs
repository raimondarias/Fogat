//! Changes with the server on. Almost everything goes through as it is and is
//! read the next time it starts. The few that would break it are done with the
//! server off, which is then left as it was.

use super::*;

/// The world each server had open when another was chosen for its next start.
#[derive(Default)]
pub struct Opened(Mutex<HashMap<i64, (i64, String)>>);

/// Before anything that may change which world is used.
pub fn note_world(state: &AppState, server_id: i64, dir: &Path) {
    let Some(run) = state.processes.status(server_id).started_at else {
        return;
    };
    if let Ok(mut all) = state.opened.0.lock() {
        if all.get(&server_id).is_none_or(|(known, _)| *known != run) {
            all.insert(server_id, (run, properties::level_name(dir)));
        }
    }
}

/// Whether the server that is on has this world open.
pub fn has_open(state: &AppState, server_id: i64, dir: &Path, world: &str) -> bool {
    let Some(run) = state.processes.status(server_id).started_at else {
        return false;
    };
    let noted = state.opened.0.lock().ok().and_then(|all| {
        let (known, name) = all.get(&server_id)?;
        (*known == run).then(|| name.clone())
    });
    noted.unwrap_or_else(|| properties::level_name(dir)) == world
}

/// Stops the server if it is on, works and starts it again, also when the work
/// fails. The caller has the server reserved.
pub async fn while_off<T>(
    app: &AppHandle,
    state: &AppState,
    server_id: i64,
    work: impl std::future::Future<Output = Result<T, String>>,
) -> Result<T, String> {
    let was_on = state.processes.is_running(server_id);
    if was_on {
        progress_for(app.clone(), server_id)("Stopping the server…".to_string());
        blocking(app.clone(), move |state| {
            stop_politely(&state.processes, server_id)
        })
        .await?;
    }
    let result = work.await;
    let leaving = state.closing.load(Ordering::SeqCst) || state.leaving.load(Ordering::SeqCst);
    if !was_on || leaving || state.processes.is_running(server_id) {
        return result;
    }
    // Read again: the work may have changed what it is.
    let started = match record_of(state, server_id) {
        Ok(record) => launch(app, state, &record).await,
        Err(err) => Err(err),
    };
    match (result, started) {
        (Ok(done), Ok(())) => Ok(done),
        (Ok(_), Err(err)) => Err(format!(
            "The change was made, but the server could not be started again: {err}"
        )),
        (Err(err), started) => {
            if let Err(other) = started {
                logs::error(&other);
            }
            Err(err)
        }
    }
}

/// Windows does not let anyone change a file that a program is using.
pub fn explained<T>(
    state: &AppState,
    server_id: i64,
    result: Result<T, String>,
) -> Result<T, String> {
    result.map_err(|err| {
        if cfg!(windows) && state.processes.is_running(server_id) {
            format!("The server is using this file. Stop it and try again: {err}")
        } else {
            err
        }
    })
}
