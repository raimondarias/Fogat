//! History of what each server uses, the measure of its folder and the limit
//! the person may give it.

use super::*;
use fogat_core::metrics::{History, Recorder};
use fogat_core::storage::{self, Measured};

/// A measure older than this is taken again when someone looks.
const STALE_SECONDS: i64 = 60;
/// How often the folder of a running server is measured.
const RUNNING_SECONDS: i64 = 600;

#[derive(Default)]
pub struct Monitor {
    recorder: Mutex<Recorder>,
    /// Servers someone is looking at whose measure is old.
    wanted: Mutex<HashSet<i64>>,
    /// Servers whose automatic backup was already said to be skipped.
    skipped: Mutex<HashSet<i64>>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StorageNotice {
    server_id: i64,
    kind: &'static str,
    limit_gb: u64,
}

/// Called after each round of samples.
pub fn collect(state: &AppState, running: &[(i64, u32, Option<u16>)]) {
    // Kept until they are written, so that nobody asks in between and misses
    // them. Always taken before the database.
    let Ok(mut recorder) = state.metrics.recorder.lock() else {
        return;
    };
    for &(id, pid, _) in running {
        if let Some(sample) = state.usage.history(id, pid).last() {
            let storage = with_db(state, |db| db.storage_measured(id))
                .ok()
                .flatten()
                .map(|measured| measured.bytes / 1024 / 1024);
            let players = state.processes.status(id).players.len();
            recorder.add(id, sample, players, storage);
        }
    }
    let rows = recorder.due(backups::epoch_now());
    if !rows.is_empty() {
        // A failure is already in the log.
        let _ = with_db(state, |db| db.record_metrics(&rows));
    }
}

pub fn prune(state: &AppState) {
    let _ = with_db(state, |db| db.prune_metrics(backups::epoch_now()));
}

/// Measures at most one folder: of one being looked at, or of a running one.
pub fn measure_next(app: &AppHandle, state: &AppState) {
    let asked = state
        .metrics
        .wanted
        .lock()
        .ok()
        .and_then(|wanted| wanted.iter().next().copied());
    let due = asked.or_else(|| {
        let now = backups::epoch_now();
        state.processes.running_ids().into_iter().find(|&id| {
            with_db(state, |db| db.storage_measured(id))
                .is_ok_and(|last| last.is_none_or(|last| now - last.at >= RUNNING_SECONDS))
        })
    });
    let Some(id) = due else { return };
    if let Ok(dir) = server_dir(state, id) {
        let bytes = storage::folder_size(&dir, true);
        remember(state, id, bytes);
        warn_if_near(app, state, id);
    }
    if let Ok(mut wanted) = state.metrics.wanted.lock() {
        wanted.remove(&id);
    }
}

fn remember(state: &AppState, server_id: i64, bytes: u64) {
    let measured = Measured {
        bytes,
        at: backups::epoch_now(),
    };
    let _ = with_db(state, |db| db.save_storage_measured(server_id, measured));
}

fn warn_if_near(app: &AppHandle, state: &AppState, server_id: i64) {
    let key = format!("storage_warned_{server_id}");
    let found = with_db(state, |db| {
        let limit = db.storage_limit(server_id)?;
        let Some(measured) = db.storage_measured(server_id)? else {
            return Ok(None);
        };
        let before = db.get_meta(&key)?.as_deref() == Some("1");
        let now = storage::warned(measured.bytes, limit, before);
        if now != before {
            db.set_meta(&key, if now { "1" } else { "" })?;
        }
        Ok(limit.filter(|_| now && !before))
    });
    if let Ok(Some(limit_gb)) = found {
        tell(app, server_id, "near", limit_gb);
    }
}

fn tell(app: &AppHandle, server_id: i64, kind: &'static str, limit_gb: u64) {
    let notice = StorageNotice {
        server_id,
        kind,
        limit_gb,
    };
    let _ = app.emit("storage-notice", notice);
}

/// The one place that says whether something of `extra_bytes` (0 when unknown)
/// may be added to a server. Reads its whole folder: not for the async runtime.
pub fn require_storage(state: &AppState, server_id: i64, extra_bytes: u64) -> Result<(), String> {
    let Some(limit) = with_db(state, |db| db.storage_limit(server_id))? else {
        return Ok(());
    };
    let used = storage::folder_size(&server_dir(state, server_id)?, false);
    remember(state, server_id, used);
    storage::check(used, extra_bytes, limit).map_err(report)
}

/// The same, for a command about to copy these files from the PC.
pub async fn require_room(
    app: &AppHandle,
    server_id: i64,
    sources: Vec<PathBuf>,
) -> Result<(), String> {
    blocking(app.clone(), move |state| {
        require_storage(state, server_id, storage::size_of_sources(&sources))
    })
    .await
}

/// An automatic backup left out for lack of room is said once, not each time.
pub fn backup_skipped(app: &AppHandle, state: &AppState, server_id: i64) {
    let first = state
        .metrics
        .skipped
        .lock()
        .is_ok_and(|mut skipped| skipped.insert(server_id));
    if let Ok(Some(limit)) = with_db(state, |db| db.storage_limit(server_id)) {
        if first {
            logs::error("An automatic backup was skipped: the storage limit was reached.");
            tell(app, server_id, "backupSkipped", limit);
        }
    }
}

pub fn backup_fits(state: &AppState, server_id: i64) {
    if let Ok(mut skipped) = state.metrics.skipped.lock() {
        skipped.remove(&server_id);
    }
}

/// What a server is using right now.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Current {
    cpu: f32,
    memory_mb: u64,
}

/// Everything the metrics page shows, in one answer.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metrics {
    /// The clock the rows go by.
    now: i64,
    #[serde(flatten)]
    history: History,
    current: Option<Current>,
    memory_limit_mb: Option<u64>,
    /// The cores that are 100 % of its processor.
    cores: usize,
    storage: StorageStatus,
}

/// The whole day the first time; then only what is new from `after` on.
#[tauri::command]
pub async fn server_metrics(
    app: AppHandle,
    server_id: i64,
    after: Option<i64>,
) -> Result<Metrics, String> {
    blocking(app, move |state| {
        let process = state.processes.process_info(server_id);
        let sample = process
            .as_ref()
            .and_then(|process| state.usage.history(server_id, process.pid).pop());
        let recorder = state
            .metrics
            .recorder
            .lock()
            .map_err(|_| "Data is locked; try again.".to_string())?;
        let now = backups::epoch_now();
        let (history, storage) = with_db(state, |db| {
            Ok((
                db.metrics_history(&recorder, server_id, after, now)?,
                status_of(db, server_id)?,
            ))
        })?;
        Ok(Metrics {
            now,
            history,
            current: sample.map(|sample| Current {
                cpu: sample.cpu,
                memory_mb: sample.memory_mb,
            }),
            memory_limit_mb: process.as_ref().and_then(|p| p.memory_limit_mb),
            cores: process.and_then(|p| p.cores).map_or_else(
                || std::thread::available_parallelism().map_or(1, |n| n.get()),
                usize::from,
            ),
            storage,
        })
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageStatus {
    /// `None` until it is measured for the first time.
    bytes: Option<u64>,
    limit_gb: Option<u64>,
}

fn status_of(db: &Database, server_id: i64) -> Result<StorageStatus, fogat_core::CoreError> {
    Ok(StorageStatus {
        bytes: db.storage_measured(server_id)?.map(|last| last.bytes),
        limit_gb: db.storage_limit(server_id)?,
    })
}

/// The last measure. With `refresh`, as when a page is opened, an old one
/// is taken again in the background.
#[tauri::command(async)]
pub fn storage_status(
    state: State<'_, AppState>,
    server_id: i64,
    refresh: bool,
) -> Result<StorageStatus, String> {
    let (measured, limit_gb) = with_db(&state, |db| {
        Ok((
            db.storage_measured(server_id)?,
            db.storage_limit(server_id)?,
        ))
    })?;
    if refresh && measured.is_none_or(|last| backups::epoch_now() - last.at > STALE_SECONDS) {
        if let Ok(mut wanted) = state.metrics.wanted.lock() {
            wanted.insert(server_id);
        }
    }
    Ok(StorageStatus {
        bytes: measured.map(|measured| measured.bytes),
        limit_gb,
    })
}

#[tauri::command(async)]
pub fn set_storage_limit(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
    limit_gb: Option<u64>,
) -> Result<(), String> {
    record_of(&state, server_id)?;
    with_db(&state, |db| db.set_storage_limit(server_id, limit_gb))?;
    backup_fits(&state, server_id);
    warn_if_near(&app, &state, server_id);
    Ok(())
}
