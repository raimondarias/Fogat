//! Fogat on an Android phone, with the servers on it. Its screen is the same
//! panel that controls a PC, and it asks for the same things: only here nothing
//! travels, because the one who asks and the one who answers are one app. What
//! the panel cannot ask a PC for, it asks with the commands of the computer.

use super::*;
use fogat_core::{game_files, reach};
use fogat_remote::line::{self, Piece};
use fogat_remote::messages::{read_key, Down, Request, Role, FEATURES};
use fogat_remote::pc::{By, Host, SITE};
use jni::objects::{GlobalRef, JClass, JObject, JString};
use jni::{JNIEnv, JavaVM};
use serde_json::{json, Value};
use std::sync::atomic::AtomicUsize;
use std::sync::OnceLock;
use tauri::ipc::Channel;
use tauri::plugin::PluginHandle;
use tauri::Wry;
use tokio::sync::mpsc;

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

/// The files of this phone are the person's: what is kept from who asks from
/// outside can be changed here, as on a computer.
async fn own_files(app: AppHandle, request: Request) -> Result<Value, String> {
    let handle = app.clone();
    blocking(app, move |_| {
        let state = || handle.state::<AppState>();
        let done = |()| Value::Null;
        match request {
            Request::Files { server, folder } => {
                let all = reach::list_own(&server_dir(&state(), server)?, &folder);
                all.map(|all| json!(all)).map_err(report)
            }
            Request::ReadFile { server, path } => {
                let file = read_file(state(), server, path)?;
                Ok(json!({ "text": file.text, "revision": file.revision, "editable": true }))
            }
            Request::WriteFile {
                server,
                path,
                text,
                revision,
            } => write_file(state(), server, path, text, revision).map(|f| json!(f.revision)),
            Request::CreateFile {
                server,
                folder,
                name,
                is_folder,
            } => create_file(state(), server, folder, name, is_folder).map(done),
            Request::RenameFile { server, path, name } => {
                tauri::async_runtime::block_on(rename_file(state(), server, path, name)).map(done)
            }
            Request::DeleteFile { server, path } => {
                tauri::async_runtime::block_on(delete_file(state(), server, path)).map(done)
            }
            _ => Err("That request is not valid.".to_string()),
        }
    })
    .await
}

/// The same requests a paired phone makes, with the same checks.
#[tauri::command]
pub async fn here_ask(
    app: AppHandle,
    screen: State<'_, Screen>,
    request: Request,
) -> Result<Value, String> {
    if let Request::Files { .. }
    | Request::ReadFile { .. }
    | Request::WriteFile { .. }
    | Request::CreateFile { .. }
    | Request::RenameFile { .. }
    | Request::DeleteFile { .. } = request
    {
        return own_files(app, request).await;
    }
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

/// Where the servers of this phone are for a PC of the same person: its room
/// and its public key.
#[tauri::command]
pub(crate) async fn here_place(app: AppHandle) -> Result<Value, String> {
    let handle = app.clone();
    blocking(app, move |_| {
        let phones = handle.state::<remote::Phones>();
        remote::ready_keys(&phones)?;
        let (room, key) = phones
            .remote
            .address()
            .ok_or("The keys for controlling this PC from a phone could not be read.")?;
        Ok(json!({ "room": room, "key": key }))
    })
    .await
}

/// The person lets a PC, which has just given its key, do everything here.
#[tauri::command]
pub(crate) async fn here_allow(app: AppHandle, key: String, name: String) -> Result<(), String> {
    if read_key(&key).is_none() {
        return Err("That request is not valid.".to_string());
    }
    let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
    let handle = app.clone();
    blocking(app, move |state| {
        let now = backups::epoch_now();
        with_db(state, |db| {
            db.add_phone(name.trim(), &key, Role::Admin.text(), now)
        })?;
        remote::refresh(&handle, state)
    })
    .await
}

/// The keys of the PCs that can handle the servers of this phone.
#[tauri::command]
pub(crate) async fn here_allowed(app: AppHandle) -> Result<Vec<String>, String> {
    let of = |state: &AppState| with_db(state, |db| db.phones());
    let all = blocking(app, of).await?;
    Ok(all.into_iter().map(|one| one.public_key).collect())
}

/// It is cut at once, also in the middle of something.
#[tauri::command]
pub(crate) async fn here_disallow(app: AppHandle, key: String) -> Result<(), String> {
    let handle = app.clone();
    blocking(app, move |state| {
        with_db(state, |db| db.remove_phone_key(&key))?;
        remote::refresh(&handle, state)
    })
    .await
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

/// What of Android works without a screen: the servers go on when the person
/// closes it, and everything else needs one to be there.
static GROUND: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();

/// `Ground.kt` introduces itself before anything else starts.
pub fn meet(env: &JNIEnv, class: &JClass) {
    if let (Ok(vm), Ok(class)) = (env.get_java_vm(), env.new_global_ref(class)) {
        let _ = GROUND.set((vm, class));
    }
}

fn ask_ground(what: &str, with: &Value) -> jni::errors::Result<Option<String>> {
    let Some((vm, class)) = GROUND.get() else {
        return Ok(None);
    };
    let mut env = vm.attach_current_thread()?;
    env.with_local_frame(8, |env| {
        let what = JObject::from(env.new_string(what)?);
        let with = JObject::from(env.new_string(with.to_string())?);
        let class: &JClass = class.as_obj().into();
        let shape = "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;";
        let reply = env.call_static_method(class, "call", shape, &[(&what).into(), (&with).into()]);
        if reply.is_err() {
            let _ = env.exception_clear();
        }
        let reply = JString::from(reply?.l()?);
        let text = String::from(env.get_string(&reply)?);
        Ok(Some(text))
    })
}

fn ground(what: &str, with: &Value) -> Result<Value, String> {
    let reply = ask_ground(what, with).map_err(|err| err.to_string())?;
    let reply: Value = serde_json::from_str(&reply.ok_or("closed")?).map_err(|_| "closed")?;
    match reply["error"].as_str() {
        Some(error) => Err(error.to_string()),
        None => Ok(reply),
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
    if let Err(err) = ground("hold", &json!({ "on": on })) {
        logs::error(&format!("Going on with the screen off: {err}"));
    }
    if on {
        // Only with a screen, and only what it has not answered yet.
        let _ = android(app, "askToGoOn", json!({}));
    }
}

/// A server that is about to be started again. Meanwhile there may be none on,
/// and Android would stop the app before it is time.
pub struct Coming;

static COMING: AtomicUsize = AtomicUsize::new(0);

impl Coming {
    pub fn begin() -> Self {
        COMING.fetch_add(1, Ordering::SeqCst);
        Self
    }

    pub fn any() -> bool {
        COMING.load(Ordering::SeqCst) > 0
    }
}

impl Drop for Coming {
    fn drop(&mut self) {
        COMING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Seconds since 1970 when the phone was turned on.
fn turned_on_at() -> Option<i64> {
    let mut up = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: it only writes in `up`.
    let done = unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut up) };
    (done == 0).then(|| backups::epoch_now() - up.tv_sec)
}

/// Seconds: if the whole app falls again sooner than this, the servers are
/// probably too much for the phone.
const CALM: i64 = 600;
/// When this Fogat was opened with servers missing, and whether it may start them.
static BRINGS_BACK: OnceLock<bool> = OnceLock::new();

/// Not after the phone itself was off, nor over and over.
pub fn may_bring_back(folder: &Path, lost: &Lost) -> bool {
    if let (Some(started), Some(on)) = (lost.started_at, turned_on_at()) {
        if started < on {
            return false;
        }
    }
    // With its process known, it fell while this Fogat looked: that is counted
    // with the crashes.
    lost.pid.is_some()
        || *BRINGS_BACK.get_or_init(|| {
            let file = folder.join("brought-back");
            let last = std::fs::read_to_string(&file).ok();
            let last = last.and_then(|text| text.trim().parse::<i64>().ok());
            let now = backups::epoch_now();
            let _ = std::fs::write(&file, now.to_string());
            last.is_none_or(|last| now - last > CALM)
        })
}

/// A server that outlived its keeper has the world open. It saves it and ends
/// when it is told to, as when a PC is turned off.
pub fn finish_alone(pid: Option<u32>) {
    let Some(pid) = pid
        .and_then(|pid| i32::try_from(pid).ok())
        .filter(|p| *p > 1)
    else {
        return;
    };
    // SAFETY: they only send signals, and to a process of this app.
    let is_there = || unsafe { libc::kill(pid, 0) } == 0;
    if !is_there() {
        return;
    }
    unsafe { libc::kill(pid, libc::SIGTERM) };
    for _ in 0..60 {
        std::thread::sleep(Duration::from_secs(1));
        if !is_there() {
            return;
        }
    }
}

/// The app, for what has to open the browser and was not given it.
static APP: OnceLock<AppHandle> = OnceLock::new();
/// The person is in the browser and has to find Fogat alive when they are back.
static AWAY: AtomicBool = AtomicBool::new(false);
/// Held from here, which `awake` has to hear of: otherwise it would never let go.
static ASKED: AtomicBool = AtomicBool::new(false);

pub fn was_asked() -> bool {
    ASKED.swap(false, Ordering::SeqCst)
}

pub fn is_away() -> bool {
    AWAY.load(Ordering::SeqCst)
}

/// Android stops an app soon after another one covers it. Asked for while this
/// one is still on screen, because later it is not allowed.
pub struct Away;

impl Away {
    pub fn begin(app: &AppHandle) -> Self {
        AWAY.store(true, Ordering::SeqCst);
        hold(app, true);
        ASKED.store(true, Ordering::SeqCst);
        Self
    }
}

impl Drop for Away {
    /// `awake` lets go in its next round, if there is nothing else.
    fn drop(&mut self) {
        AWAY.store(false, Ordering::SeqCst);
    }
}

/// Opens a web page in the browser of the phone.
pub fn browse(url: &str) -> Result<(), String> {
    let app = APP.get().ok_or("closed")?;
    android(app, "browse", json!({ "to": url })).map(|_| ())
}

/// The secrets, in Android's own storage.
struct Ring;

impl fogat_tunnel::KeyRing for Ring {
    fn read(&self, name: &str) -> Result<Option<String>, String> {
        let kept = ground("readSecret", &json!({ "name": name }))?;
        Ok(kept["value"].as_str().map(str::to_string))
    }

    fn write(&self, name: &str, value: Option<&str>) -> Result<(), String> {
        let with = json!({ "name": name, "value": value });
        ground("writeSecret", &with).map(|_| ())
    }
}

/// Whether Android lets the servers go on without counting their battery.
#[tauri::command(async)]
pub fn here_battery() -> bool {
    // If it cannot be known, there is nothing to ask the person for.
    ground("battery", &json!({})).map_or(true, |a| a["free"].as_bool().unwrap_or(true))
}

/// Android asks the person, with its own question.
#[tauri::command(async)]
pub fn here_ask_battery() -> Result<(), String> {
    ground("askBattery", &json!({})).map(|_| ())
}

/// The end of what Fogat writes down about itself, to send when something goes
/// wrong. Nothing secret is ever written there.
#[tauri::command(async)]
pub(crate) fn here_log(state: State<'_, AppState>) -> String {
    const MOST: usize = 60_000;
    let file = state.app_data.join("logs").join("fogat.log");
    let text = std::fs::read(file).unwrap_or_default();
    let text = String::from_utf8_lossy(&text[text.len().saturating_sub(MOST)..]).into_owned();
    [concat!("Fogat ", env!("CARGO_PKG_VERSION")), &text].join("\n")
}

/// Where the files the person picks wait to go to a server.
fn picked(state: &AppState) -> PathBuf {
    state.app_data.join("picked")
}

/// What the person picks in the phone can only be read by the page, which
/// gives it in pieces. Returns where it is, for the commands that want a path.
#[tauri::command]
pub(crate) async fn here_take_in(
    app: AppHandle,
    number: u32,
    name: String,
    at: u64,
    data: String,
) -> Result<String, String> {
    blocking(app, move |state| {
        let path = files::take_in(&picked(state), number, &name, at, &data);
        path.map(|path| path.to_string_lossy().to_string())
            .map_err(report)
    })
    .await
}

/// They are already in the server, or nobody wants them any more.
#[tauri::command]
pub(crate) async fn here_drop_taken(app: AppHandle) -> Result<(), String> {
    blocking(app, move |state| {
        match std::fs::remove_dir_all(picked(state)) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(report(err)),
            _ => Ok(()),
        }
    })
    .await
}

/// A piece of the files of the game, which the page has asked a PC for.
#[tauri::command]
pub(crate) async fn here_game_piece(app: AppHandle, at: u64, data: String) -> Result<(), String> {
    blocking(app, move |state| {
        game_files::arrive(&state.app_data.join("horizon"), at, &data).map_err(report)
    })
    .await
}

#[tauri::command]
pub(crate) async fn here_game_files(
    app: AppHandle,
    name: String,
    sha256: String,
) -> Result<(), String> {
    blocking(app, move |state| {
        game_files::settle(&state.app_data.join("horizon"), &name, &sha256).map_err(report)
    })
    .await
}

/// Why Android ended this app the last times, which only it knows.
fn note_past_ends() {
    let Ok(said) = ground("ends", &json!({})) else {
        return;
    };
    for end in said["ends"].as_array().into_iter().flatten() {
        if let Some(end) = end.as_str() {
            logs::info(&format!("Android ended Fogat before: {end}"));
        }
    }
}

/// The person closed the screen. With servers on, Fogat goes on without it.
fn goes_on(app: &AppHandle) -> bool {
    is_away()
        || Coming::any()
        || app.try_state::<AppState>().is_some_and(|state| {
            !state.processes.running_ids().is_empty()
                || !state.sleepers.ids().is_empty()
                || state.busy.lock().is_ok_and(|busy| !busy.is_empty())
        })
}

/// Android opened the app again, and its new screen has nothing on it.
fn fill_screen(app: &AppHandle, activity: i32) {
    let Some(config) = app.config().app.windows.first() else {
        return;
    };
    let made = tauri::WebviewWindowBuilder::from_config(app, config)
        .and_then(|window| window.activity_id(activity).build());
    if let Err(err) = made {
        logs::error(&format!("The screen could not be opened again: {err}"));
    }
}

/// What the bars of Android cover of the page: at the top and at the bottom.
#[tauri::command(async)]
pub fn here_bars(app: AppHandle) -> Result<(f64, f64), String> {
    let bars = android(&app, "bars", json!({}))?;
    let of = |side: &str| bars[side].as_f64().unwrap_or(0.0);
    Ok((of("top"), of("bottom")))
}

/// The address the app was opened with: the QR of a PC, or a notice. Each one
/// is given once.
#[tauri::command(async)]
pub fn here_opened(app: AppHandle) -> Result<Option<String>, String> {
    let said = android(&app, "opened", json!({}))?;
    Ok(said["address"].as_str().map(str::to_string))
}

/// Pieces that may wait to go out to a PC.
const WAITING: usize = 256;

/// The conversations with PCs, by the number the page gave each one.
#[derive(Default)]
pub struct Lines(Mutex<HashMap<u32, mpsc::Sender<Piece>>>);

/// Talks with the relay for the page. It ends when the conversation does.
#[tauri::command]
pub async fn here_line(
    lines: State<'_, Lines>,
    id: u32,
    heard: Channel<Option<Piece>>,
) -> Result<(), String> {
    let (say, out) = mpsc::channel(WAITING);
    let mine = say.downgrade();
    lines.0.lock().map_err(|_| "closed")?.insert(id, say);
    let mut opened = false;
    let ended = line::talk(SITE, out, |piece| {
        opened = true;
        let _ = heard.send(piece);
    })
    .await;
    if let Ok(mut lines) = lines.0.lock() {
        // After a reload, the page may already use the same number for another.
        let same =
            |line: &mpsc::Sender<Piece>| mine.upgrade().is_some_and(|mine| mine.same_channel(line));
        if lines.get(&id).is_some_and(same) {
            lines.remove(&id);
        }
    }
    // The end goes the same way as the messages, so as not to get there first.
    if opened {
        let _ = heard.send(None);
        return Ok(());
    }
    // Having no network is not a fault of Fogat: the page says it.
    ended.map_err(|_| "closed".to_string())
}

/// In the order of the list. The page waits for each one before the next.
#[tauri::command]
pub async fn here_say(lines: State<'_, Lines>, id: u32, pieces: Vec<Piece>) -> Result<(), String> {
    let line = lines.0.lock().map_err(|_| "closed")?.get(&id).cloned();
    let line = line.ok_or("closed")?;
    for piece in pieces {
        line.send(piece).await.map_err(|_| "closed")?;
    }
    Ok(())
}

#[tauri::command]
pub fn here_hang_up(lines: State<'_, Lines>, id: u32) {
    if let Ok(mut lines) = lines.0.lock() {
        lines.remove(&id);
    }
}

/// What the page of the guests asks their service.
#[tauri::command]
pub(crate) async fn here_web(
    state: State<'_, AppState>,
    what: String,
    body: Value,
    token: String,
) -> Result<(u16, Value), String> {
    state
        .public
        .as_guest(&what, &body, &token)
        .await
        .map_err(report)
}

/// With the account already on this phone, who it is for the servers that
/// other people share: signing in once is enough.
#[tauri::command]
pub(crate) async fn here_session(
    state: State<'_, AppState>,
) -> Result<fogat_tunnel::xero::GuestSession, String> {
    state.public.guest_session().await.map_err(report)
}

/// The notices of a PC: whether Android lets the app show them, and where that
/// PC has to send them if they are on.
#[tauri::command(async)]
pub fn here_notices(app: AppHandle, room: String) -> Result<Value, String> {
    android(&app, "notices", json!({ "room": room }))
}

/// Any app of the phone can take a text, such as an invitation link.
#[tauri::command(async)]
pub fn here_share(app: AppHandle, text: String) -> Result<(), String> {
    android(&app, "share", json!({ "text": text })).map(|_| ())
}

/// Turns them on with the key of that PC, and gives where it has to send them.
#[tauri::command(async)]
pub fn here_notices_on(app: AppHandle, room: String, key: String) -> Result<Value, String> {
    android(&app, "noticesOn", json!({ "room": room, "key": key }))
}

#[tauri::command(async)]
pub fn here_notices_off(app: AppHandle, room: String) -> Result<(), String> {
    android(&app, "noticesOff", json!({ "room": room })).map(|_| ())
}

/// The texts of the notices and the names of the PCs: they arrive with the
/// page closed.
#[tauri::command(async)]
pub fn here_notice_texts(app: AppHandle, texts: Value) -> Result<(), String> {
    android(&app, "noticeTexts", json!({ "texts": texts.to_string() })).map(|_| ())
}

fn plugin() -> tauri::plugin::TauriPlugin<Wry> {
    tauri::plugin::Builder::new("host")
        .setup(|app, api| {
            let made = api.register_android_plugin("net.xerohost.fogat.host", "HostPlugin")?;
            app.manage(Android(made));
            let _ = APP.set(app.clone());
            fogat_tunnel::set_key_ring(Box::new(Ring));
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

/// Where `Names.kt` writes. The servers inherit it, and there is always one:
/// without the app's answer, the public ones.
fn tell_names(app: &tauri::App) {
    let Ok(folder) = app.path().app_data_dir().map(|dir| dir.join("files")) else {
        return;
    };
    let file = folder.join("names");
    let made = file.exists()
        || (std::fs::create_dir_all(&folder).is_ok()
            && std::fs::write(&file, "nameserver 1.1.1.1\nnameserver 8.8.8.8\n").is_ok());
    if made {
        std::env::set_var(java::NAMES, file);
    }
}

pub fn run(context: tauri::Context) {
    if let Some(runner) = runner() {
        java::set_runner(runner);
    }
    let app = tauri::Builder::default()
        .plugin(plugin())
        .setup(|app| {
            app.manage(Screen::default());
            app.manage(Lines::default());
            tell_names(app);
            begin(app)?;
            note_past_ends();
            tauri::async_runtime::spawn(send_changes(app.handle().clone()));
            Ok(())
        })
        .invoke_handler(commands())
        .build(context);
    match app {
        Ok(app) => app.run(|app, event| match event {
            tauri::RunEvent::ExitRequested {
                code: None, api, ..
            } if goes_on(app) => {
                logs::info("The screen was closed with servers on");
                api.prevent_exit();
            }
            tauri::RunEvent::ActivityRequested { activity_id, .. } => {
                fill_screen(app, activity_id);
            }
            _ => {}
        }),
        Err(err) => logs::error(&format!("Fogat failed to start: {err}")),
    }
}
