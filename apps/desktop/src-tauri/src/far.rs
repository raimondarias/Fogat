//! The servers of the phones of the same person, from this PC. Each phone
//! gives its address and its key while it is connected as what it already is:
//! nobody has to pair anything twice.

use super::*;
use fogat_remote::far::{Far, Heard, Place, State as FarState};
use fogat_remote::messages::{read_key, write_key, Request};
use fogat_remote::noise::{self, Key, Pair};
use fogat_remote::pc::SITE;
use fogat_tunnel::{KeyStore, SystemKeyStore};
use serde_json::{json, Value};

/// What this PC shows to the phones to be known. Made with the first one.
const KEY: SystemKeyStore = SystemKeyStore("far-key");
/// Devices from here on are the PCs of other people; the page knows it too.
pub const GUESTS: i64 = 1_000_000;
/// A phone writes this PC down a moment after giving its address.
const MOMENT: i64 = 120;

#[derive(Default)]
struct Mine(Mutex<Option<Arc<Pair>>>);

struct Listener(AppHandle);

impl Heard for Listener {
    fn changed(&self) {
        let _ = self.0.emit("far-changed", ());
    }

    fn console(&self, id: i64, server: i64, lines: Vec<Value>) {
        let what = json!({ "device": id, "server": server, "lines": lines });
        let _ = self.0.emit("far-console", what);
    }

    fn welcome(&self, id: i64) {
        if id >= GUESTS {
            return;
        }
        let state = self.0.state::<AppState>();
        let _ = with_db(&state, |db| db.set_far_seen(id, backups::epoch_now()));
    }

    fn removed(&self, id: i64) -> bool {
        let state = self.0.state::<AppState>();
        if id >= GUESTS {
            let gone = with_db(&state, |db| db.remove_far_host(id - GUESTS)).is_ok();
            self.changed();
            return gone;
        }
        let now = backups::epoch_now();
        let all = with_db(&state, |db| db.far_devices()).unwrap_or_default();
        let fresh = |d: &fogat_core::remote::FarDevice| {
            d.id == id && d.last_seen.is_none() && now - d.created < MOMENT
        };
        if all.iter().any(fresh) {
            return false;
        }
        let gone = with_db(&state, |db| db.remove_far_device(id)).is_ok();
        self.changed();
        gone
    }

    fn is_looking(&self) -> bool {
        let window = self.0.get_webview_window("main");
        window
            .is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
    }
}

pub fn begin(app: &AppHandle) {
    app.manage(Far::new(Arc::new(Listener(app.clone())), SITE));
    app.manage(Mine::default());
    let handle = app.clone();
    std::thread::spawn(move || {
        if let Err(err) = refresh(&handle) {
            logs::error(&format!("The devices could not be read: {err}"));
        }
    });
}

fn read_pair(text: &str) -> Option<Pair> {
    let (private, public) = text.trim().split_once('.')?;
    Some(Pair {
        private: read_key(private)?,
        public: read_key(public)?,
    })
}

/// Reading it may ask the person for permission: only when it is needed.
pub fn my_keys(app: &AppHandle) -> Result<Arc<Pair>, String> {
    let broken = || "The keys for controlling other devices could not be read.".to_string();
    let mine = app.state::<Mine>();
    let mut kept = mine.0.lock().map_err(|_| broken())?;
    if let Some(pair) = &*kept {
        return Ok(pair.clone());
    }
    let pair = match KEY.load().map_err(report)? {
        Some(text) => read_pair(&text).ok_or_else(broken)?,
        None => {
            let made = noise::new_pair().map_err(|_| broken())?;
            let text = format!("{}.{}", write_key(&made.private), write_key(&made.public));
            KEY.save(&text).map_err(report)?;
            made
        }
    };
    Ok(kept.insert(Arc::new(pair)).clone())
}

/// Follows the devices of the list, and no other.
pub fn refresh(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let all = with_db(&state, |db| db.far_devices())?;
    let hosts = with_db(&state, |db| db.far_hosts())?;
    let places: Vec<Place> = all
        .into_iter()
        .filter_map(|d| {
            Some(Place {
                id: d.id,
                room: d.room,
                key: read_key(&d.public_key)?,
            })
        })
        .chain(hosts.into_iter().filter_map(|h| {
            Some(Place {
                id: GUESTS + h.id,
                room: h.room,
                key: read_key(&h.public_key)?,
            })
        }))
        .collect();
    let key = if places.is_empty() {
        Key::default()
    } else {
        my_keys(app)?.private
    };
    let on = tauri::async_runtime::handle();
    app.state::<Far>().set_places(on.inner(), &key, places);
    Ok(())
}

/// A phone lets this PC handle its servers. Returns the key this PC has.
pub async fn accept(
    app: &AppHandle,
    phone: i64,
    room: String,
    key: String,
) -> Result<Value, String> {
    let handle = app.clone();
    blocking(app.clone(), move |state| {
        let own = handle.state::<remote::Phones>().remote.address();
        if own.is_some_and(|(own, _)| own == room) {
            return Err("That request is not valid.".to_string());
        }
        let mine = my_keys(&handle)?;
        let now = backups::epoch_now();
        with_db(state, |db| db.add_far_device(phone, &room, &key, now))?;
        refresh(&handle)?;
        Ok(json!({ "key": write_key(&mine.public), "name": system::pc_name() }))
    })
    .await
}

#[derive(Serialize)]
pub struct Device {
    id: i64,
    name: String,
    room: String,
    #[serde(flatten)]
    state: FarState,
}

#[tauri::command]
pub async fn far_list(app: AppHandle) -> Result<Vec<Device>, String> {
    let handle = app.clone();
    blocking(app, move |state| {
        let far = handle.state::<Far>();
        let all = with_db(state, |db| db.far_devices())?;
        let hosts = with_db(state, |db| db.far_hosts())?;
        let with_state = |(id, name, room)| Device {
            state: far.state(id).unwrap_or_default(),
            id,
            name,
            room,
        };
        let devices = all.into_iter().map(|d| (d.id, d.name, d.room));
        let hosts = hosts.into_iter().map(|h| (GUESTS + h.id, h.name, h.room));
        Ok(devices.chain(hosts).map(with_state).collect())
    })
    .await
}

/// The phone checks it again, with what it lets this PC do.
#[tauri::command]
pub async fn far_ask(far: State<'_, Far>, device: i64, request: Request) -> Result<Value, String> {
    if !request.is_sane() {
        return Err("That request is not valid.".to_string());
    }
    far.ask(device, request).await
}

/// The person is waiting for a device that was not there.
#[tauri::command]
pub fn far_retry(far: State<'_, Far>) {
    far.nudge();
}

/// This PC no longer handles that phone. The phone goes on controlling this PC.
#[tauri::command]
pub async fn far_forget(app: AppHandle, device: i64) -> Result<(), String> {
    let handle = app.clone();
    blocking(app, move |state| {
        with_db(state, |db| db.remove_far_device(device))?;
        refresh(&handle)
    })
    .await
}
