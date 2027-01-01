//! Fogat on an Android phone, with the servers on it. Its screen is the same
//! panel that controls a PC, and it asks for the same things: only here nothing
//! travels, because the one who asks and the one who answers are one app. What
//! the panel cannot ask a PC for, it asks with the commands of the computer.

use super::*;
use fogat_remote::messages::{Down, Request, Role, FEATURES};
use fogat_remote::pc::{By, Host};
use serde_json::{json, Value};
use tauri::plugin::PluginHandle;
use tauri::Wry;

/// What the panel hears without asking.
const EVENT: &str = "here";
/// Lines kept for a console that prints faster than the screen takes them.
const LINES: usize = 600;

#[derive(Default)]
struct Watched {
    server: Option<i64>,
    lines: Vec<Value>,
}

/// The console on screen, and what it has not been told yet.
#[derive(Default)]
pub struct Screen(Mutex<Watched>);

pub fn on_line(app: &AppHandle, server_id: i64, line: &ConsoleLine) {
    let Some(screen) = app.try_state::<Screen>() else {
        return;
    };
    if let Ok(mut watched) = screen.0.lock() {
        if watched.server == Some(server_id) {
            watched.lines.push(remote::short(line));
            if watched.lines.len() > LINES {
                watched.lines.drain(..LINES / 2);
            }
        }
    };
}

fn say(app: &AppHandle, what: &Down) {
    let _ = app.emit(EVENT, what);
}

/// The panel is on screen from now on.
#[tauri::command]
pub fn here_open(screen: State<'_, Screen>) -> Down {
    if let Ok(mut watched) = screen.0.lock() {
        *watched = Watched::default();
    }
    Down::Welcome {
        role: Role::Admin,
        pc: String::new(),
        push_key: String::new(),
        features: FEATURES,
        guest: None,
    }
}

/// The same requests a paired phone makes, with the same checks.
#[tauri::command]
pub async fn here_ask(
    app: AppHandle,
    screen: State<'_, Screen>,
    request: Request,
) -> Result<Value, String> {
    if !request.is_sane() {
        return Err("That request is not valid.".to_string());
    }
    if let Request::Console { .. } | Request::LeaveConsole = request {
        if let Ok(mut watched) = screen.0.lock() {
            *watched = Watched {
                server: match request {
                    Request::Console { server } => Some(server),
                    _ => None,
                },
                lines: Vec::new(),
            };
        }
    }
    let by = By {
        name: system::pc_name(),
        phone: None,
        guest: None,
    };
    remote::PhoneHost(app).run(by, request).await
}

/// A few times per second at most, and nothing while nobody looks.
async fn send_changes(app: AppHandle) {
    let mut last = Value::Null;
    let mut round = 0u64;
    loop {
        tokio::time::sleep(Duration::from_millis(250)).await;
        round += 1;
        let fresh = app.try_state::<Screen>().and_then(|screen| {
            let mut watched = screen.0.lock().ok()?;
            Some((watched.server?, std::mem::take(&mut watched.lines)))
        });
        if let Some((server, lines)) = fresh.filter(|(_, lines)| !lines.is_empty()) {
            say(&app, &Down::Console { server, lines });
        }
        if !round.is_multiple_of(4) {
            continue;
        }
        if let Ok(servers) = remote::overview(&app).await {
            if servers != last {
                last.clone_from(&servers);
                say(&app, &Down::Servers { servers });
            }
        }
    }
}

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

/// The panel with the PCs, in this same app. `to` is what it opens there.
#[tauri::command(async)]
pub fn here_panel(app: AppHandle, to: String) -> Result<(), String> {
    android(&app, "panel", json!({ "to": to })).map(|_| ())
}

/// What the panel with the PCs said when it opened this: their names.
#[tauri::command(async)]
pub fn here_opened(app: AppHandle) -> Result<Option<String>, String> {
    let said = android(&app, "opened", json!({}))?;
    Ok(said["text"].as_str().map(str::to_string))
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
        .setup(|app| {
            app.manage(Screen::default());
            begin(app)?;
            tauri::async_runtime::spawn(send_changes(app.handle().clone()));
            Ok(())
        })
        .invoke_handler(commands())
        .run(context);
    if let Err(err) = app {
        logs::error(&format!("Fogat failed to start: {err}"));
    }
}
