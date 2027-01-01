//! Fogat on an Android phone, with the servers on it: the same page and the same
//! engine as on a computer, and what only Android can do for them.

use super::*;
use serde_json::{json, Value};
use tauri::plugin::PluginHandle;
use tauri::Wry;

/// The part of the app written for Android itself: its page cannot call it.
struct Android(PluginHandle<Wry>);

fn android(app: &AppHandle, what: &str, with: Value) -> Result<Value, String> {
    let android = app.try_state::<Android>().ok_or("closed")?;
    let reply = android.0.run_mobile_plugin::<Value>(what, with);
    reply.map_err(|err| err.to_string())
}

/// While something is on, Android has to know that the app goes on with it.
pub fn hold(app: &AppHandle, on: bool) {
    if let Err(err) = android(app, "hold", json!({ "on": on })) {
        logs::error(&format!("Going on with the screen off: {err}"));
    }
}

/// The secrets, in Android's own storage.
struct Ring(AppHandle);

impl fogat_tunnel::KeyRing for Ring {
    fn read(&self, name: &str) -> Result<Option<String>, String> {
        let kept = android(&self.0, "readSecret", json!({ "name": name }))?;
        Ok(kept["value"].as_str().map(str::to_string))
    }

    fn write(&self, name: &str, value: Option<&str>) -> Result<(), String> {
        let with = json!({ "name": name, "value": value });
        android(&self.0, "writeSecret", with).map(|_| ())
    }
}

/// Whether Android lets the servers go on without counting their battery.
#[tauri::command(async)]
pub fn here_battery(app: AppHandle) -> bool {
    // If it cannot be known, there is nothing to ask the person for.
    android(&app, "battery", json!({})).map_or(true, |a| a["free"].as_bool().unwrap_or(true))
}

/// Android asks the person, with its own question.
#[tauri::command(async)]
pub fn here_ask_battery(app: AppHandle) -> Result<(), String> {
    android(&app, "askBattery", json!({})).map(|_| ())
}

/// What the bars of Android cover of the page: at the top and at the bottom.
#[tauri::command(async)]
pub fn here_bars(app: AppHandle) -> Result<(f64, f64), String> {
    let bars = android(&app, "bars", json!({}))?;
    let of = |side: &str| bars[side].as_f64().unwrap_or(0.0);
    Ok((of("top"), of("bottom")))
}

/// The panel that controls the PCs, in this same app.
#[tauri::command(async)]
pub fn here_panel(app: AppHandle) -> Result<(), String> {
    android(&app, "panel", json!({})).map(|_| ())
}

fn plugin() -> tauri::plugin::TauriPlugin<Wry> {
    tauri::plugin::Builder::new("host")
        .setup(|app, api| {
            let made = api.register_android_plugin("net.xerohost.fogat.host", "HostPlugin")?;
            app.manage(Android(made));
            fogat_tunnel::set_key_ring(Box::new(Ring(app.clone())));
            Ok(())
        })
        .build()
}

/// The only program Android lets the app run is the one that came with it,
/// unpacked beside the app's own library.
fn runner() -> Option<PathBuf> {
    let maps = std::fs::read_to_string("/proc/self/maps").ok()?;
    let library = maps
        .lines()
        .filter_map(|line| line.split_once('/'))
        .map(|(_, path)| PathBuf::from(format!("/{path}")))
        .find(|path| path.ends_with("libfogat_phone.so"))?;
    Some(library.with_file_name("libfogatrunner.so"))
}

pub fn run(context: tauri::Context) {
    if let Some(runner) = runner() {
        java::set_runner(runner);
    }
    let app = tauri::Builder::default()
        .plugin(plugin())
        .plugin(tauri_plugin_dialog::init())
        .setup(begin)
        .invoke_handler(commands())
        .run(context);
    if let Err(err) = app {
        logs::error(&format!("Fogat failed to start: {err}"));
    }
}
