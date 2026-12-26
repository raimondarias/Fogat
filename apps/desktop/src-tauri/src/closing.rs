//! Closing Fogat with servers on: the person decides whether they stay on, with
//! Fogat in the background, or stop. To stop, every one is asked to and Fogat
//! waits until their worlds are saved. Nothing is ever killed unless the person
//! confirms it.

use super::{logs, with_db, AppState};
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, Window, WindowEvent};

const QUIT_ID: &str = "fogat-quit";
const OPEN_ID: &str = "fogat-open";

fn has_work(state: &AppState) -> bool {
    !state.processes.running_ids().is_empty() || state.busy.lock().is_ok_and(|b| !b.is_empty())
}

/// Shows the window again, wherever it was.
pub fn show(app: &AppHandle) {
    let _ = app.emit("app-closing", "open");
    bring(app);
}

fn bring(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// Only the window: Fogat may stay in the background.
    Window,
    /// The person wants Fogat out.
    Quit,
}

/// Returns whether Fogat has to stay open for now.
fn ask(app: &AppHandle, way: Way) -> bool {
    let Some(state) = app.try_state::<AppState>() else {
        return false;
    };
    // The new version is being put in place.
    if state.leaving.load(Ordering::SeqCst) {
        return true;
    }
    let on = !state.processes.running_ids().is_empty() || !state.sleepers.ids().is_empty();
    if !on || state.closing.load(Ordering::SeqCst) {
        return stop(app);
    }
    let action = with_db(&state, |db| db.get_settings()).map(|s| s.close_action);
    match (action.as_deref(), way) {
        (Ok("stop"), _) => stop(app),
        (Ok("background"), Way::Window) => {
            hide(app);
            true
        }
        _ => {
            bring(app);
            let _ = app.emit("app-closing", "ask");
            true
        }
    }
}

/// What the person chose for the servers that are on.
#[tauri::command]
pub fn close_app(
    app: AppHandle,
    state: State<'_, AppState>,
    choice: &str,
    remember: bool,
) -> Result<(), String> {
    if !matches!(choice, "background" | "stop") {
        return Err("That way of closing is not valid.".to_string());
    }
    if remember {
        with_db(&state, |db| {
            let mut settings = db.get_settings()?;
            settings.close_action = choice.to_string();
            db.save_settings(&settings)
        })?;
    }
    if choice == "background" {
        hide(&app);
    } else if !stop(&app) {
        app.exit(0);
    }
    Ok(())
}

/// Stops everything and then closes. Returns whether that takes a while.
fn stop(app: &AppHandle) -> bool {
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
        super::discord::flush(&app);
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
        if ask(window.app_handle(), Way::Window) {
            api.prevent_close();
        }
    }
}

pub fn on_run_event(app: &AppHandle, event: RunEvent) {
    match event {
        RunEvent::ExitRequested {
            api, code: None, ..
        } => {
            if ask(app, Way::Quit) {
                api.prevent_exit();
            }
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => show(app),
        // The system is ending the app (log out): there is no going back, but
        // the servers still get their time to save. In an update they stay.
        RunEvent::Exit => {
            let state = app.try_state::<AppState>();
            if let Some(state) = state.filter(|s| !s.leaving.load(Ordering::SeqCst)) {
                state.processes.stop_all(Duration::from_secs(60));
            }
        }
        _ => {}
    }
}

fn language(app: &AppHandle) -> String {
    app.try_state::<AppState>()
        .and_then(|state| with_db(&state, |db| db.get_settings()).ok())
        .map(|settings| settings.language)
        .unwrap_or_default()
}

fn quit(app: &AppHandle) {
    if !ask(app, Way::Quit) {
        app.exit(0);
    }
}

/// The icon in the menu bar or the system tray, the way back to a hidden window.
pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let name = app.package_info().name.clone();
    let (open, quit) = match language(app).as_str() {
        "es" => (format!("Abrir {name}"), format!("Salir de {name}")),
        "pt" => (format!("Abrir {name}"), format!("Encerrar {name}")),
        "fr" => (format!("Ouvrir {name}"), format!("Quitter {name}")),
        "de" => (format!("{name} öffnen"), format!("{name} beenden")),
        "it" => (format!("Apri {name}"), format!("Esci da {name}")),
        _ => (format!("Open {name}"), format!("Quit {name}")),
    };
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, OPEN_ID, open, true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, QUIT_ID, quit, true, None::<&str>)?,
        ],
    )?;
    // The menu bar of macOS paints it in its own colour.
    #[cfg(target_os = "macos")]
    let icon = tauri::include_image!("icons/menu-bar.png");
    #[cfg(not(target_os = "macos"))]
    let icon = tauri::include_image!("icons/32x32.png");
    let tray = TrayIconBuilder::with_id("fogat");
    #[cfg(target_os = "macos")]
    let tray = tray.icon_templated(icon);
    #[cfg(not(target_os = "macos"))]
    let tray = tray.icon(icon);
    tray.tooltip(name)
        .menu(&menu)
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_tray_icon_event(|tray, event| {
            let click = matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            );
            if click && !cfg!(target_os = "macos") {
                show(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

/// Quitting from the Dock ends the app without asking anybody: the window
/// library does not answer when macOS asks whether it may. Fogat does.
#[cfg(target_os = "macos")]
pub fn answer_the_dock(app: &AppHandle) {
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2::{msg_send, sel};
    use std::sync::OnceLock;

    static APP: OnceLock<AppHandle> = OnceLock::new();
    const CANCEL: usize = 0;
    const NOW: usize = 1;

    extern "C-unwind" fn may_end(_: *mut AnyObject, _: Sel, _: *mut AnyObject) -> usize {
        // SAFETY: plain messages to objects of the system, on the main thread.
        let system_is_ending = unsafe {
            let class = objc2::class!(NSAppleEventManager);
            let manager: *mut AnyObject = msg_send![class, sharedAppleEventManager];
            let event: *mut AnyObject = msg_send![manager, currentAppleEvent];
            // It says why only when it logs out, restarts or turns off.
            let why = u32::from_be_bytes(*b"why?");
            let reason: *mut AnyObject = if event.is_null() {
                std::ptr::null_mut()
            } else {
                msg_send![event, attributeDescriptorForKeyword: why]
            };
            !reason.is_null()
        };
        match APP.get() {
            Some(app) if !system_is_ending && ask(app, Way::Quit) => CANCEL,
            _ => NOW,
        }
    }

    if APP.set(app.clone()).is_err() {
        return;
    }
    // SAFETY: the types are the ones of `applicationShouldTerminate:`, and it is
    // only added if the class does not have it.
    unsafe {
        let application: *mut AnyObject =
            msg_send![objc2::class!(NSApplication), sharedApplication];
        let delegate: *mut AnyObject = msg_send![application, delegate];
        let Some(delegate) = delegate.as_ref() else {
            return;
        };
        let class: *const AnyClass = delegate.class();
        let act = std::mem::transmute::<
            extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> usize,
            Imp,
        >(may_end);
        objc2::ffi::class_addMethod(
            class.cast_mut(),
            sel!(applicationShouldTerminate:),
            act,
            c"Q@:@".as_ptr(),
        );
        // What a delegate answers to is noted when it is set.
        let _: () = msg_send![application, setDelegate: delegate];
    }
}

/// On macOS the standard Quit item ends the app at once, so Fogat uses its own.
pub fn setup_menu(app: &AppHandle) -> tauri::Result<()> {
    app.on_menu_event(|app, event| match event.id().as_ref() {
        QUIT_ID => quit(app),
        OPEN_ID => show(app),
        _ => {}
    });
    if !cfg!(target_os = "macos") {
        return Ok(());
    }
    let name = app.package_info().name.clone();
    let language = language(app);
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
    Ok(())
}
