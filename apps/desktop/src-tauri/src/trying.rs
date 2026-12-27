//! Updates that are checked by opening the server, and undone if it no longer
//! opens. The decisions are in `fogat_core::trial`.

use super::*;
use fogat_core::trial::{self, Bench, Opening, Shelf};

/// Until when what happens to a server is part of a check.
struct Trial {
    /// `i64::MAX` while it lasts.
    until: i64,
    cancelled: bool,
}

#[derive(Default)]
pub struct Trials(Mutex<HashMap<i64, Trial>>);

impl Trials {
    pub fn is_on(&self, id: i64) -> bool {
        self.with(id, |trial| trial.until == i64::MAX)
    }

    pub fn cancel(&self, id: i64) {
        self.with(id, |trial| {
            trial.cancelled = true;
            true
        });
    }

    fn is_cancelled(&self, id: i64) -> bool {
        self.with(id, |trial| trial.cancelled)
    }

    /// Whether a crash was part of a check.
    pub fn explains(&self, id: i64, crashed_at: Option<i64>) -> bool {
        self.with(id, |trial| {
            crashed_at.is_none_or(|crash| crash <= trial.until)
        })
    }

    fn with(&self, id: i64, ask: impl FnOnce(&mut Trial) -> bool) -> bool {
        self.0
            .lock()
            .is_ok_and(|mut all| all.get_mut(&id).is_some_and(ask))
    }

    fn begin(&self, id: i64) {
        if let Ok(mut all) = self.0.lock() {
            all.insert(
                id,
                Trial {
                    until: i64::MAX,
                    cancelled: false,
                },
            );
        }
    }
}

/// Marks the end of a check, however it ends.
struct Ending<'a>(&'a AppState, i64);

impl Drop for Ending<'_> {
    fn drop(&mut self) {
        self.0.trials.with(self.1, |trial| {
            trial.until = backups::epoch_now();
            true
        });
    }
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    updated: Vec<String>,
    /// The server does not open with them, so they stay as they were.
    held: Vec<String>,
    /// Also as they were: finding out was taking too long.
    unsure: Vec<String>,
    /// It did not open before updating either; nothing was changed.
    broken_before: bool,
    /// Why it cannot be opened to check; nothing was changed.
    cannot_check: Option<String>,
}

#[tauri::command]
pub fn cancel_update(state: State<'_, AppState>, server_id: i64) {
    state.trials.cancel(server_id);
}

/// Updates with the server on or off, and leaves it the way it was.
#[tauri::command]
pub async fn update_checked(
    app: AppHandle,
    server_id: i64,
    file_names: Vec<String>,
    backup: bool,
) -> Result<Report, String> {
    let state = app.state::<AppState>();
    let guard = reserve(&state, server_id)?;
    let record = record_of(&state, server_id)?;
    let settings = with_db(&state, |db| db.get_settings())?;
    let dir = dir_of(&record, &settings);

    state.trials.begin(server_id);
    let ending = Ending(&state, server_id);
    let was_on = state.processes.is_running(server_id);
    let was_asleep = state.sleepers.rouse(server_id);
    let ready = if was_on {
        Ok(())
    } else {
        undo_left(&state, &record, &dir)?;
        check_can_start(&state, &record, &dir)
    };
    let result = match ready {
        Ok(()) => run(&app, &state, &record, &dir, file_names, backup, was_on).await,
        Err(reason) => Ok(Report {
            cannot_check: Some(reason),
            ..Report::default()
        }),
    };
    drop(ending);
    if was_asleep && !state.processes.is_running(server_id) {
        if let Ok(startup) = with_db(&state, |db| db.startup(server_id)) {
            sleeping::lay_down(&state, server_id, &dir, startup.sleep_texts);
        }
    }
    drop(guard);
    if result.is_err() && trial::is_pending(&dir) {
        // It would not stop: what is left is undone as soon as it does.
        follow(&app, server_id, false);
    }
    result
}

async fn run(
    app: &AppHandle,
    state: &AppState,
    record: &ServerRecord,
    dir: &Path,
    file_names: Vec<String>,
    backup: bool,
    was_on: bool,
) -> Result<Report, String> {
    let id = record.id;
    if backup {
        metrics::require_room(app, id, Vec::new()).await?;
        let limits = with_db(state, |db| db.get_settings())?.backup_limits();
        let progress = progress_for(app.clone(), id);
        backup_now(state, id, dir, "manual", Some(limits), progress).await?;
    }
    let (kind, folder, first) = (record.kind.clone(), dir.to_path_buf(), rows_of(state, id)?);
    let shelf = blocking(app.clone(), move |state| {
        if was_on {
            stop_politely(&state.processes, id)?;
        }
        Shelf::open(&folder, &kind, first).map_err(report)
    })
    .await;
    let mut shelf = match shelf {
        Ok(shelf) => shelf,
        Err(err) => {
            trial::forget(dir);
            return Err(back_on(app, state, record, was_on, err).await);
        }
    };
    let installed = install(app, state, id, &mut shelf, &file_names).await;
    let shelf = Arc::new(shelf);
    let result = match installed {
        Ok(()) if shelf.changes.is_empty() => Ok(Report::default()),
        Ok(()) => judge(app, record, dir, &shelf).await,
        Err(err) => Err(err),
    };
    let undo = match &result {
        Err(_) => true,
        Ok(report) => report.broken_before,
    };
    if undo {
        // The server must be off to touch its files.
        if let Err(err) = put_back(app, state, id, &shelf).await {
            let reason = result.err().unwrap_or_default();
            logs::error(&err);
            return Err(if reason.is_empty() { err } else { reason });
        }
    }
    trial::forget(dir);
    match result {
        Ok(report) => {
            settle(app, state, record, was_on).await?;
            Ok(report)
        }
        Err(err) => Err(back_on(app, state, record, was_on, err).await),
    }
}

/// On or off, as it was before starting.
async fn settle(
    app: &AppHandle,
    state: &AppState,
    record: &ServerRecord,
    was_on: bool,
) -> Result<(), String> {
    let id = record.id;
    let is_on = state.processes.is_running(id);
    if was_on && !is_on {
        return launch(app, state, record).await;
    }
    if !was_on && is_on {
        return blocking(app.clone(), move |state| {
            stop_politely(&state.processes, id)
        })
        .await;
    }
    Ok(())
}

/// Starts again a server that was on; the first error is the one that counts.
async fn back_on(
    app: &AppHandle,
    state: &AppState,
    record: &ServerRecord,
    was_on: bool,
    err: String,
) -> String {
    let leaving = state.closing.load(Ordering::SeqCst) || state.leaving.load(Ordering::SeqCst);
    if was_on && !leaving && !state.processes.is_running(record.id) {
        if let Err(other) = launch(app, state, record).await {
            logs::error(&other);
        }
    }
    err
}

async fn put_back(app: &AppHandle, state: &AppState, id: i64, shelf: &Shelf) -> Result<(), String> {
    progress_for(app.clone(), id)("Going back to the previous versions…".to_string());
    let app = app.clone();
    blocking(app, move |state| {
        if state.processes.is_running(id) {
            stop_politely(&state.processes, id)?;
        }
        Ok(())
    })
    .await?;
    let rows = shelf.put(&[]).map_err(report)?;
    save_rows(state, id, &rows)
}

/// Mods and plugins, without the datapacks of the worlds.
fn rows_of(state: &AppState, id: i64) -> Result<Vec<InstalledModRecord>, String> {
    let mut rows = with_db(state, |db| db.list_installed_mods(id))?;
    rows.retain(|row| !row.file_name.starts_with(DATAPACK_ROW));
    Ok(rows)
}

fn save_rows(state: &AppState, id: i64, rows: &[InstalledModRecord]) -> Result<(), String> {
    let now: Vec<String> = rows_of(state, id)?
        .into_iter()
        .map(|row| row.file_name)
        .collect();
    with_db(state, |db| db.record_install(id, rows, &now))
}

async fn install(
    app: &AppHandle,
    state: &AppState,
    id: i64,
    shelf: &mut Shelf,
    file_names: &[String],
) -> Result<(), String> {
    let first = rows_of(state, id)?;
    for name in file_names {
        if state.trials.is_cancelled(id) {
            return Err("The check was cancelled.".to_string());
        }
        // One before it may already have brought it.
        let now = rows_of(state, id)?;
        let Some(row) = now.iter().find(|row| &row.file_name == name) else {
            continue;
        };
        let Some(project) = row.project_id.clone().filter(|_| first.contains(row)) else {
            continue;
        };
        let title = row.title.clone().unwrap_or_else(|| name.clone());
        install_content(app, state, id, &project, None)
            .await
            .map_err(|err| format!("{title} could not be updated: {err}"))?;
        let rows = rows_of(state, id)?;
        shelf.note_change(&title, rows).map_err(report)?;
    }
    Ok(())
}

struct RealBench<'a> {
    app: &'a AppHandle,
    state: &'a AppState,
    record: &'a ServerRecord,
    dir: &'a Path,
    shelf: &'a Shelf,
    openings: usize,
}

impl RealBench<'_> {
    fn leave_only(&self, chosen: &[usize]) -> Result<(), fogat_core::CoreError> {
        let id = self.record.id;
        if self.state.processes.is_running(id) {
            stop_politely(&self.state.processes, id).map_err(fogat_core::CoreError::message)?;
        }
        let rows = self.shelf.put(chosen)?;
        save_rows(self.state, id, &rows).map_err(fogat_core::CoreError::message)
    }
}

impl Bench for RealBench<'_> {
    fn open_with(&mut self, chosen: &[usize]) -> Result<Opening, fogat_core::CoreError> {
        let (state, id) = (self.state, self.record.id);
        self.openings += 1;
        let mut progress = progress_for(self.app.clone(), id);
        progress(if self.openings == 1 {
            "Opening the server to check the updates…".to_string()
        } else {
            format!(
                "It did not open. Looking for the cause, attempt {}…",
                self.openings
            )
        });
        self.leave_only(chosen)?;
        let before = trial::last_run(&state.processes, id);
        tauri::async_runtime::block_on(launch(self.app, state, self.record))
            .map_err(fogat_core::CoreError::message)?;
        let (open, files) = trial::watch(&state.processes, id, self.dir, before, &|| {
            state.trials.is_cancelled(id)
                || state.closing.load(Ordering::SeqCst)
                || state.leaving.load(Ordering::SeqCst)
        })?;
        Ok(Opening {
            open,
            named: self.shelf.owners(&files),
        })
    }
}

async fn judge(
    app: &AppHandle,
    record: &ServerRecord,
    dir: &Path,
    shelf: &Arc<Shelf>,
) -> Result<Report, String> {
    let (handle, record, dir) = (app.clone(), record.clone(), dir.to_path_buf());
    let shelf = Arc::clone(shelf);
    blocking(app.clone(), move |state| {
        decide(&handle, state, &record, &dir, &shelf)
    })
    .await
}

fn decide(
    app: &AppHandle,
    state: &AppState,
    record: &ServerRecord,
    dir: &Path,
    shelf: &Shelf,
) -> Result<Report, String> {
    let mut bench = RealBench {
        app,
        state,
        record,
        dir,
        shelf,
        openings: 0,
    };
    let verdict = trial::judge(shelf.changes.len(), &mut bench).map_err(report)?;
    if !verdict.broken_before && verdict.open_with.as_ref() != Some(&verdict.kept) {
        bench.leave_only(&verdict.kept).map_err(report)?;
    }
    let titles = |of: &[usize]| of.iter().map(|index| shelf.title(*index)).collect();
    Ok(Report {
        updated: titles(&verdict.kept),
        held: titles(&verdict.guilty),
        unsure: titles(&verdict.unsure),
        broken_before: verdict.broken_before,
        cannot_check: None,
    })
}

// ---- Left halfway ----

/// Undoes what an update left halfway, before its server starts.
pub fn undo_left(state: &AppState, record: &ServerRecord, dir: &Path) -> Result<(), String> {
    if !trial::is_pending(dir) || state.processes.is_running(record.id) {
        return Ok(());
    }
    let rows = trial::undo(dir, &record.kind).map_err(report)?;
    save_rows(state, record.id, &rows)
}

/// The ones that were being checked when Fogat closed.
pub fn resume(app: &AppHandle, state: &AppState) {
    let Ok(settings) = with_db(state, |db| db.get_settings()) else {
        return;
    };
    for record in with_db(state, |db| db.list_servers()).unwrap_or_default() {
        let dir = dir_of(&record, &settings);
        if !trial::is_pending(&dir) {
            continue;
        }
        if state.processes.is_running(record.id) {
            follow(app, record.id, true);
        } else if let Err(err) = undo_left(state, &record, &dir) {
            logs::error(&err);
        }
    }
}

/// Waits for a server that is on with updates nobody finished checking. If it
/// opens and may stay, it does; if it closes, they are undone.
fn follow(app: &AppHandle, id: i64, may_stay: bool) {
    let app = app.clone();
    std::thread::spawn(move || {
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        // Nothing else may change its files meanwhile.
        let Ok(_guard) = reserve(&state, id) else {
            return;
        };
        let (Ok(record), Ok(dir)) = (record_of(&state, id), server_dir(&state, id)) else {
            return;
        };
        while state.processes.is_running(id) {
            if state.closing.load(Ordering::SeqCst) {
                return;
            }
            if may_stay && state.processes.status(id).ready {
                return trial::forget(&dir);
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        if let Err(err) = undo_left(&state, &record, &dir) {
            logs::error(&err);
        }
    });
}
