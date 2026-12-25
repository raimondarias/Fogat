//! New versions of Fogat. They come from its releases and are only installed
//! if they carry our signature, whose key is not on GitHub. Servers stay on
//! meanwhile: each one is held by its own process, and the new Fogat finds them.

use super::{logs, report, AppState};
use serde::Serialize;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_updater::{Update, UpdaterExt};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewVersion {
    version: String,
    notes: String,
}

#[derive(Clone, Serialize)]
#[serde(tag = "step", rename_all = "camelCase")]
enum Step {
    Downloading { percent: Option<u64> },
    Installing,
}

async fn newest(app: &AppHandle) -> Result<Option<Update>, String> {
    let failed = |err: tauri_plugin_updater::Error| {
        logs::error(&format!("Looking for updates: {err}"));
        "Could not look for updates. Check your connection and try again.".to_string()
    };
    app.updater_builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(failed)?
        .check()
        .await
        .map_err(failed)
}

#[tauri::command]
pub async fn find_update(app: AppHandle) -> Result<Option<NewVersion>, String> {
    Ok(newest(&app).await?.map(|update| NewVersion {
        version: update.version,
        notes: update.body.unwrap_or_default(),
    }))
}

/// Keeps anything new from starting; lifted if the update does not go ahead.
struct Closing<'a>(&'a AppState);

impl<'a> Closing<'a> {
    fn begin(state: &'a AppState) -> Result<Self, String> {
        // One at a time, and not while Fogat is already closing.
        if state.closing.swap(true, Ordering::SeqCst) {
            return Err("Fogat is closing.".to_string());
        }
        Ok(Self(state))
    }
}

impl Drop for Closing<'_> {
    fn drop(&mut self) {
        self.0.closing.store(false, Ordering::SeqCst);
    }
}

/// From here on, Fogat ending does not stop the servers.
struct Leaving<'a>(&'a AppState);

impl<'a> Leaving<'a> {
    fn begin(state: &'a AppState) -> Self {
        super::sleeping::note(state);
        state.leaving.store(true, Ordering::SeqCst);
        Self(state)
    }
}

impl Drop for Leaving<'_> {
    fn drop(&mut self) {
        self.0.leaving.store(false, Ordering::SeqCst);
    }
}

/// Downloads it, installs it and opens Fogat again, with the servers on.
#[tauri::command]
pub async fn install_update(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let Some(mut update) = newest(&app).await? else {
        return Err("Fogat is already up to date.".to_string());
    };
    // The time given above is for looking; a slow connection needs more here.
    update.timeout = Some(Duration::from_secs(30 * 60));
    let (mut received, mut shown) = (0, None);
    let _ = app.emit("app-update", Step::Downloading { percent: None });
    let bytes = update
        .download(
            |piece, total| {
                received += piece as u64;
                let percent = total
                    .filter(|total| *total > 0)
                    .map(|total| (received * 100 / total).min(100));
                if percent != shown {
                    shown = percent;
                    let _ = app.emit("app-update", Step::Downloading { percent });
                }
            },
            || {},
        )
        .await
        .map_err(|err| {
            logs::error(&format!("Downloading the update: {err}"));
            "Could not download the update, or it is not signed by us. Nothing has changed."
                .to_string()
        })?;

    let closing = Closing::begin(&state)?;
    if state.busy.lock().map_or(true, |busy| !busy.is_empty()) {
        return Err("A server has a task in progress. Wait for it to finish and update.".into());
    }
    let _ = app.emit("app-update", Step::Installing);
    logs::info(&format!("Updating to {}", update.version));
    let leaving = Leaving::begin(&state);
    // On Windows Fogat ends here and the installer opens it again.
    tauri::async_runtime::spawn_blocking(move || update.install(bytes))
        .await
        .map_err(report)?
        .map_err(|err| {
            logs::error(&format!("Installing the update: {err}"));
            "Could not install the update. Download it from the Fogat page.".to_string()
        })?;
    // It stays as closing until the new one opens.
    std::mem::forget((closing, leaving));
    app.restart();
}
