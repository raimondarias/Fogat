//! Closing Fogat with servers on: every one is asked to stop and Fogat waits
//! until their worlds are saved. Nothing is ever killed unless the person
//! confirms it.

use super::{logs, AppState};
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, Window, WindowEvent};

const QUIT_ID: &str = "fogat-quit";

fn has_work(state: &AppState) -> bool {
    !state.processes.running_ids().is_empty() || state.busy.lock().is_ok_and(|b| !b.is_empty())
}

/// Returns whether Fogat has to stay open for now.
fn begin(app: &AppHandle) -> bool {
    let Some(state) = app.try_state::<AppState>() else {
        return false;
    };
    if state.closing.load(Ordering::SeqCst) {
        return has_work(&state);
    }
    if !has_work(&state) {
        return false;
    }
    state.closing.store(true, Ordering::SeqCst);
    super::hosting::cancel(None);
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = app.emit("app-closing", "stopping");
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        // A backup or installation in progress finishes first.
        while state.busy.lock().is_ok_and(|b| !b.is_empty()) {
            std::thread::sleep(Duration::from_millis(200));
        }
        if !state.processes.stop_all(Duration::from_secs(60)) {
            logs::error("A server is taking long to stop while closing.");
            let _ = app.emit("app-closing", "slow");
            while !state.processes.running_ids().is_empty() {
                std::thread::sleep(Duration::from_millis(200));
            }
        }
        app.exit(0);
    });
    true
}

/// Only offered after a server has taken long, with a warning.
#[tauri::command]
pub fn force_exit(app: AppHandle, state: State<'_, AppState>) {
    if !state.closing.load(Ordering::SeqCst) {
        return;
    }
    for id in state.processes.running_ids() {
        logs::error("A server was forced to stop while closing.");
        let _ = state.processes.kill(id);
    }
    app.exit(0);
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        if begin(window.app_handle()) {
            api.prevent_close();
        }
    }
}

pub fn on_run_event(app: &AppHandle, event: RunEvent) {
    match event {
        RunEvent::ExitRequested {
            api, code: None, ..
        } => {
            if begin(app) {
                api.prevent_exit();
            }
        }
        // The system is ending the app (Dock, log out): there is no going
        // back, but the servers still get their time to save.
        RunEvent::Exit => {
            if let Some(state) = app.try_state::<AppState>() {
                state.processes.stop_all(Duration::from_secs(60));
            }
        }
        _ => {}
    }
}

/// On macOS the standard Quit item ends the app at once, so Fogat uses its own.
pub fn setup_menu(app: &AppHandle) -> tauri::Result<()> {
    if !cfg!(target_os = "macos") {
        return Ok(());
    }
    let name = app.package_info().name.clone();
    let language = app
        .try_state::<AppState>()
        .and_then(|state| super::with_db(&state, |db| db.get_settings()).ok())
        .map(|settings| settings.language)
        .unwrap_or_default();
    let (quit, edit, window) = match language.as_str() {
        "es" => (format!("Salir de {name}"), "Edición", "Ventana"),
        "pt" => (format!("Encerrar {name}"), "Editar", "Janela"),
        "fr" => (format!("Quitter {name}"), "Édition", "Fenêtre"),
        "de" => (format!("{name} beenden"), "Bearbeiten", "Fenster"),
        "it" => (format!("Esci da {name}"), "Modifica", "Finestra"),
        _ => (format!("Quit {name}"), "Edit", "Window"),
    };
    let menu = Menu::with_items(
        app,
        &[
            &Submenu::with_items(
                app,
                &name,
                true,
                &[
                    &PredefinedMenuItem::about(app, None, Some(AboutMetadata::default()))?,
                    &PredefinedMenuItem::separator(app)?,
                    &PredefinedMenuItem::hide(app, None)?,
                    &PredefinedMenuItem::hide_others(app, None)?,
                    &PredefinedMenuItem::separator(app)?,
                    &MenuItem::with_id(app, QUIT_ID, quit, true, Some("CmdOrCtrl+Q"))?,
                ],
            )?,
            &Submenu::with_items(
                app,
                edit,
                true,
                &[
                    &PredefinedMenuItem::undo(app, None)?,
                    &PredefinedMenuItem::redo(app, None)?,
                    &PredefinedMenuItem::separator(app)?,
                    &PredefinedMenuItem::cut(app, None)?,
                    &PredefinedMenuItem::copy(app, None)?,
                    &PredefinedMenuItem::paste(app, None)?,
                    &PredefinedMenuItem::select_all(app, None)?,
                ],
            )?,
            &Submenu::with_items(
                app,
                window,
                true,
                &[
                    &PredefinedMenuItem::minimize(app, None)?,
                    &PredefinedMenuItem::fullscreen(app, None)?,
                ],
            )?,
        ],
    )?;
    app.set_menu(menu)?;
    app.on_menu_event(|app, event| {
        if event.id().as_ref() == QUIT_ID && !begin(app) {
            app.exit(0);
        }
    });
    Ok(())
}
