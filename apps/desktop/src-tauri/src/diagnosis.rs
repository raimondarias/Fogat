//! "Why is it slow?": spark measures the server for a minute and leaves the
//! result in a file of its folder, which is read here and deleted. Its results
//! never go to its web page: `spark health` and a plain `stop` would.

use super::*;
use fogat_core::diagnosis::{self, Report, Support};

const MEASURE: Duration = Duration::from_secs(60);
const PAUSE: Duration = Duration::from_millis(500);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Finished {
    at: i64,
    #[serde(flatten)]
    report: Report,
}

#[derive(Default)]
pub struct Desk {
    /// Since when each server is being measured.
    measuring: Mutex<HashMap<i64, i64>>,
    /// The last result of each one, while Fogat is open.
    last: Mutex<HashMap<i64, Finished>>,
    /// Why the last measure of each one ended without a result.
    failed: Mutex<HashMap<i64, String>>,
}

/// Forgets that a server is being measured, however it ends.
struct Measuring<'a> {
    desk: &'a Desk,
    server_id: i64,
}

impl Drop for Measuring<'_> {
    fn drop(&mut self) {
        if let Ok(mut measuring) = self.desk.measuring.lock() {
            measuring.remove(&self.server_id);
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnosis {
    support: Support,
    /// Seconds it has been measuring; nothing when it is not.
    elapsed: Option<i64>,
    /// How long it takes.
    seconds: u64,
    last: Option<Finished>,
    failed: Option<String>,
}

#[tauri::command]
pub async fn diagnosis_state(app: AppHandle, server_id: i64) -> Result<Diagnosis, String> {
    blocking(app, move |state| {
        let record = record_of(state, server_id)?;
        let dir = server_dir(state, server_id)?;
        let desk = &state.diagnosis;
        let since = desk
            .measuring
            .lock()
            .ok()
            .and_then(|measuring| measuring.get(&server_id).copied());
        Ok(Diagnosis {
            support: diagnosis::support(&dir, &record.kind),
            elapsed: since.map(|since| (backups::epoch_now() - since).max(0)),
            seconds: MEASURE.as_secs(),
            last: desk
                .last
                .lock()
                .ok()
                .and_then(|last| last.get(&server_id).cloned()),
            failed: desk
                .failed
                .lock()
                .ok()
                .and_then(|failed| failed.get(&server_id).cloned()),
        })
    })
    .await
}

/// Installs spark, for the servers with mods.
#[tauri::command]
pub async fn diagnosis_install(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
) -> Result<(), String> {
    require_stopped(&state, server_id)?;
    let _guard = reserve(&state, server_id)?;
    install_content(&app, &state, server_id, diagnosis::SPARK, None)
        .await
        .map(|_| ())
}

fn stopped() -> String {
    "The server stopped while it was being measured.".to_string()
}

/// Measures for a minute. The answer is also kept for `diagnosis_state`.
#[tauri::command]
pub async fn diagnosis_run(
    app: AppHandle,
    state: State<'_, AppState>,
    server_id: i64,
) -> Result<(), String> {
    let desk = &state.diagnosis;
    {
        let mut measuring = desk
            .measuring
            .lock()
            .map_err(|_| "Data is locked; try again.".to_string())?;
        if measuring.contains_key(&server_id) {
            return Err("This server is already being measured.".to_string());
        }
        measuring.insert(server_id, backups::epoch_now());
    }
    let _measuring = Measuring { desk, server_id };
    let result = measure(&app, &state, server_id).await;
    if let Ok(mut failed) = desk.failed.lock() {
        match &result {
            Ok(()) => failed.remove(&server_id),
            Err(error) => failed.insert(server_id, error.clone()),
        };
    }
    result
}

async fn measure(app: &AppHandle, state: &AppState, server_id: i64) -> Result<(), String> {
    let desk = &state.diagnosis;
    if !state.processes.status(server_id).ready {
        return Err(
            "The server is still starting. Wait until it is ready and try again.".to_string(),
        );
    }
    let dir = server_dir(state, server_id)?;
    let kind = record_of(state, server_id)?.kind;
    let folder = dir.clone();
    // Looked at again here: an old spark would publish the results.
    let (support, before) = blocking(app.clone(), move |_| {
        Ok((
            diagnosis::support(&folder, &kind),
            diagnosis::profiles(&folder),
        ))
    })
    .await?;
    if support != Support::Ready {
        return Err("This server has no spark that Fogat can use.".to_string());
    }

    let run = state
        .processes
        .history(server_id)
        .last()
        .map(|l| (l.run, l.seq));
    let send = |command: &str| {
        state
            .processes
            .send_command(server_id, command)
            .map_err(report)
    };
    send("spark profiler start")?;
    let said = |text: &str| {
        state.processes.history(server_id).iter().any(|line| {
            run.is_none_or(|(run, seq)| line.run == run && line.seq > seq)
                && line.text.contains(text)
        })
    };
    // Someone else's measure is left alone: stopping it would take it away.
    let mut waited = Duration::ZERO;
    while !said("Profiler is now running") {
        if waited >= Duration::from_secs(20) {
            return Err(
                "spark did not start measuring. It may be off, or already measuring for someone else."
                    .to_string(),
            );
        }
        tokio::time::sleep(PAUSE).await;
        waited += PAUSE;
    }
    if let Ok(mut measuring) = desk.measuring.lock() {
        measuring.insert(server_id, backups::epoch_now());
    }
    let mut waited = Duration::ZERO;
    while waited < MEASURE {
        if !state.processes.is_running(server_id) {
            return Err(stopped());
        }
        tokio::time::sleep(PAUSE).await;
        waited += PAUSE;
    }
    send("spark profiler stop --save-to-file")?;
    let mut waited = Duration::ZERO;
    let found = loop {
        let (folder, before) = (dir.clone(), before.clone());
        let found = blocking(app.clone(), move |_| Ok(new_profile(&folder, &before))).await?;
        if let Some(found) = found {
            break found;
        }
        if !state.processes.is_running(server_id) {
            return Err(stopped());
        }
        // A very slow server also takes its time for this.
        if waited >= Duration::from_secs(90) {
            return Err("spark did not give the results. Try again.".to_string());
        }
        tokio::time::sleep(PAUSE).await;
        waited += PAUSE;
    };
    if let Ok(mut last) = desk.last.lock() {
        let at = backups::epoch_now();
        last.insert(server_id, Finished { at, report: found });
    }
    Ok(())
}

/// The profile that was not there before, once it is whole. It is deleted: it
/// is only for this, and it says a lot about the PC.
fn new_profile(dir: &Path, before: &[PathBuf]) -> Option<Report> {
    let path = diagnosis::profiles(dir)
        .into_iter()
        .find(|path| !before.contains(path))?;
    let report = diagnosis::read_profile(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    Some(report)
}
