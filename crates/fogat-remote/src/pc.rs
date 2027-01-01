//! The PC's side: one connection out to the relay and a session per phone.
//! Who may do what is decided here, for every message, and nowhere else.

use crate::invite::Invite;
use crate::messages::{
    Down, ForGuest, Grant, Notice, Permission, Request, Role, Subscription, Up, FEATURES,
};
use crate::noise::{self, Session};
use crate::push::{Outcome, Sender};
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use bytes::Bytes;
use fogat_protocol::guests::Badge;
use fogat_protocol::keys;
use fogat_protocol::relay::{self, Frame};
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, oneshot, watch, Notify, Semaphore};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::Connector;

pub const SITE: &str = "https://app.xero.lol";
/// How long the QR is good for.
pub const CODE_LIFE: Duration = Duration::from_secs(120);
const APPROVAL: Duration = Duration::from_secs(120);
const PATIENCE: Duration = Duration::from_secs(15);
/// The relay and the phones write at least every 20 seconds.
const SILENCE: Duration = Duration::from_secs(60);
/// The longest file, with what its line breaks and quotes add in JSON.
const FROM_PHONE: usize = 320 * 1024;
/// Messages a phone may send in each window.
const TEMPO: (u32, Duration) = (60, Duration::from_secs(10));
/// Things one phone can have going on at once.
const AT_ONCE: usize = 6;
/// Sessions of guests at once, of each one and of all of them, so that there
/// is always room for the owner's phones.
const GUEST_SESSIONS: (usize, usize) = (3, 10);
/// How long a guest whose device was refused waits to ask again.
const AFTER_REFUSAL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub id: i64,
    pub name: String,
    /// Its public key.
    pub key: String,
    pub role: Role,
    pub notices: Option<Subscription>,
}

/// Somebody else who may use some of the servers, by their Discord id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guest {
    pub person: String,
    pub grants: Vec<Grant>,
}

impl Guest {
    fn is_on(&self) -> bool {
        let now = keys::now();
        self.grants.iter().any(|g| g.is_on(now))
    }

    /// The ones that count now.
    fn active(&self) -> Vec<Grant> {
        let now = keys::now();
        self.grants
            .iter()
            .filter(|g| g.is_on(now))
            .cloned()
            .collect()
    }

    fn may(&self, server: i64, what: &[Permission]) -> bool {
        let now = keys::now();
        let grant = self.grants.iter().find(|g| g.server == server);
        grant.is_some_and(|g| g.is_on(now) && what.iter().all(|p| g.may.contains(p)))
    }

    /// The list of servers without the ones that are not theirs, nor the
    /// problems, whose text can name folders of the PC.
    fn only_theirs(&self, servers: &Value) -> Value {
        let all = servers.as_array().map(Vec::as_slice).unwrap_or_default();
        let theirs = all
            .iter()
            .filter(|s| s["id"].as_i64().is_some_and(|id| self.may(id, &[])));
        let clean = theirs.cloned().map(|mut s| {
            if let Some(s) = s.as_object_mut() {
                s.remove("problem");
            }
            s
        });
        clean.collect()
    }
}

/// A browser of a guest that the person at the PC accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestDevice {
    pub id: i64,
    pub person: String,
    /// The guest's name, for the list of actions.
    pub name: String,
    pub key: String,
}

/// Who makes a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct By {
    pub name: String,
    /// Its id when it is one of the owner's phones.
    pub phone: Option<i64>,
    /// And who it is when it is a guest.
    pub guest: Option<String>,
}

/// A new phone, or a new device of a guest, waiting for the person at the PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Asking {
    pub id: u64,
    pub name: String,
    /// The phone shows the same one.
    pub number: String,
    /// Only for a guest: who they are, as auth.xero.lol says.
    pub guest: Option<AskingGuest>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AskingGuest {
    pub person: String,
    pub name: String,
}

pub type Doing<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// What the rest of Fogat does for the phones.
pub trait Host: Send + Sync + 'static {
    /// Name of this PC, for the phone's screen.
    fn pc_name(&self) -> String;
    /// Does what an allowed phone asks. The error is a text to show.
    fn run(&self, who: By, request: Request) -> Doing<Result<Value, String>>;
    /// The new phones waiting for an answer, each time that changes.
    fn asking(&self, who: Vec<Asking>);
    /// Keeps a phone the person accepted.
    fn add(&self, name: String, key: String, role: Role) -> Result<Device, String>;
    fn seen(&self, device: i64);
    /// Keeps a device of a guest that the person accepted.
    fn add_guest_device(
        &self,
        guest: &AskingGuest,
        label: String,
        key: String,
    ) -> Result<GuestDevice, String>;
    fn guest_seen(&self, device: i64);
    /// Somebody brings an invitation link. If it is good it is spent, what it
    /// gives is theirs, and `set_guests` is called before answering.
    fn use_link(&self, guest: &AskingGuest, link: &str) -> Result<bool, String>;
}

/// The keys of this PC for the phones. Kept in the system's secure storage.
pub struct Keys {
    relay: keys::Key,
    noise: noise::Key,
    noise_public: noise::Key,
    push: Sender,
}

impl Keys {
    pub fn generate() -> Option<String> {
        let relay = keys::Key::generate()?;
        let noise = noise::new_pair().ok()?;
        let push = B64.encode(Sender::generate()?);
        let (private, public) = (B64.encode(noise.private), B64.encode(noise.public));
        Some(format!("1.{relay}.{private}.{public}.{push}"))
    }

    pub fn from_text(text: &str) -> Option<Self> {
        let parts: Vec<&str> = text.trim().split('.').collect();
        let ["1", relay, private, public, push] = parts[..] else {
            return None;
        };
        let key = |t: &str| B64.decode(t).ok()?.try_into().ok();
        Some(Self {
            relay: keys::Key::from_text(relay)?,
            noise: key(private)?,
            noise_public: key(public)?,
            push: Sender::from_bytes(&B64.decode(push).ok()?)?,
        })
    }

    pub fn room(&self) -> String {
        relay::room_of(&self.relay.public())
    }
}

struct Code {
    code: noise::Key,
    until: Instant,
}

/// The two lists have their own numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Who {
    Phone(i64),
    Guest(i64),
}

struct Live {
    who: Who,
    out: mpsc::Sender<Down>,
    /// Server whose console is on its screen.
    console: Option<i64>,
    end: Arc<Notify>,
}

type Waiting = (Asking, oneshot::Sender<Option<Role>>);

struct Inner {
    host: Arc<dyn Host>,
    site: String,
    /// Whose badges are believed.
    issuer: String,
    keys: Mutex<Option<Arc<Keys>>>,
    devices: Mutex<HashMap<String, Device>>,
    /// By person, and their devices by key.
    guests: Mutex<HashMap<String, Guest>>,
    guest_devices: Mutex<HashMap<String, GuestDevice>>,
    refused: Mutex<HashMap<String, Instant>>,
    /// Until when there is some invitation link that can be used.
    links: AtomicU64,
    code: Mutex<Option<Code>>,
    /// New phones waiting for the person, in order. Several may ask at once.
    waiting: Mutex<BTreeMap<u64, Waiting>>,
    live: Mutex<HashMap<u64, Live>>,
    next: AtomicU64,
    online: AtomicBool,
    changed: Notify,
    stop: watch::Sender<bool>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Phones that control this PC. Connected only while there is one, or while a
/// new one is being added.
#[derive(Clone)]
pub struct Remote(Arc<Inner>);

impl Remote {
    pub fn new(host: Arc<dyn Host>, site: &str, issuer: &str) -> Self {
        Self(Arc::new(Inner {
            host,
            site: site.trim_end_matches('/').to_string(),
            issuer: issuer.to_string(),
            keys: Mutex::default(),
            devices: Mutex::default(),
            guests: Mutex::default(),
            guest_devices: Mutex::default(),
            refused: Mutex::default(),
            links: AtomicU64::new(0),
            code: Mutex::default(),
            waiting: Mutex::default(),
            live: Mutex::default(),
            next: AtomicU64::new(1),
            online: AtomicBool::new(false),
            changed: Notify::new(),
            stop: watch::channel(false).0,
        }))
    }

    pub fn set_keys(&self, keys: Keys) {
        *lock(&self.0.keys) = Some(Arc::new(keys));
        self.0.changed.notify_one();
    }

    pub fn has_keys(&self) -> bool {
        lock(&self.0.keys).is_some()
    }

    pub fn is_online(&self) -> bool {
        self.0.online.load(SeqCst)
    }

    /// Ids of the phones connected right now.
    pub fn connected(&self) -> Vec<i64> {
        let live = lock(&self.0.live);
        let phone = |l: &Live| match l.who {
            Who::Phone(id) => Some(id),
            Who::Guest(_) => None,
        };
        live.values().filter_map(phone).collect()
    }

    /// The same with the devices of the guests.
    pub fn guests_connected(&self) -> Vec<i64> {
        let live = lock(&self.0.live);
        let guest = |l: &Live| match l.who {
            Who::Guest(id) => Some(id),
            Who::Phone(_) => None,
        };
        live.values().filter_map(guest).collect()
    }

    /// Where guests find this PC: its room and its public key.
    pub fn address(&self) -> Option<(String, String)> {
        let keys = lock(&self.0.keys).clone()?;
        Some((keys.room(), B64.encode(keys.noise_public)))
    }

    /// The guests from now on. Whoever is missing is cut at once.
    pub fn set_guests(&self, guests: Vec<Guest>, devices: Vec<GuestDevice>) {
        *lock(&self.0.guests) = guests.into_iter().map(|g| (g.person.clone(), g)).collect();
        *lock(&self.0.guest_devices) = devices.into_iter().map(|d| (d.key.clone(), d)).collect();
        for live in lock(&self.0.live).values() {
            let Who::Guest(id) = live.who else { continue };
            match self.0.guest(id) {
                Some((_, guest)) => {
                    let guest = guest.active();
                    // Without room for this it would keep showing what is no
                    // longer allowed: better to start again.
                    if live.out.try_send(Down::Access { guest }).is_err() {
                        live.end.notify_one();
                    }
                }
                None => live.end.notify_one(),
            }
        }
        self.0.changed.notify_one();
    }

    /// Someone may come with an invitation link until then, so this has to be
    /// connected for them.
    pub fn expect_links(&self, until: u64) {
        self.0.links.store(until, SeqCst);
        self.0.changed.notify_one();
    }

    /// The phones allowed from now on. The ones missing are cut at once.
    pub fn set_devices(&self, devices: Vec<Device>) {
        let mut roles = HashMap::new();
        for d in &devices {
            roles.insert(d.id, d.role);
        }
        let before = std::mem::replace(
            &mut *lock(&self.0.devices),
            devices.into_iter().map(|d| (d.key.clone(), d)).collect(),
        );
        for live in lock(&self.0.live).values() {
            let Who::Phone(device) = live.who else {
                continue;
            };
            match roles.get(&device) {
                None => live.end.notify_one(),
                Some(role) if before.values().any(|d| d.id == device && d.role != *role) => {
                    let _ = live.out.try_send(Down::Role { role: *role });
                }
                Some(_) => {}
            }
        }
        self.0.changed.notify_one();
    }

    /// A new QR. The one before stops working.
    pub fn invite(&self) -> Option<String> {
        let keys = lock(&self.0.keys).clone()?;
        let code = noise::new_pair().ok()?.private;
        *lock(&self.0.code) = Some(Code {
            code,
            until: Instant::now() + CODE_LIFE,
        });
        self.0.changed.notify_one();
        let invite = Invite {
            room: keys.room(),
            pc: keys.noise_public,
            code,
        };
        Some(invite.link(&self.0.site))
    }

    /// Whether the QR on screen can still be used.
    pub fn is_inviting(&self) -> bool {
        self.0.current_code().is_some()
    }

    pub fn stop_inviting(&self) {
        *lock(&self.0.code) = None;
        self.0.changed.notify_one();
    }

    /// The person's answer to one of the phones that ask. None refuses it.
    pub fn decide(&self, id: u64, role: Option<Role>) -> bool {
        let waiting = lock(&self.0.waiting).remove(&id);
        waiting.is_some_and(|(_, w)| w.send(role).is_ok())
    }

    pub fn asking(&self) -> Vec<Asking> {
        self.0.asking()
    }

    /// Guests only hear about their servers, and nothing else that is said here.
    pub fn tell_all(&self, what: &Down) {
        for live in lock(&self.0.live).values() {
            let what = match live.who {
                Who::Phone(_) => what.clone(),
                Who::Guest(id) => match (what, self.0.guest(id)) {
                    (Down::Servers { servers }, Some((_, guest))) => Down::Servers {
                        servers: guest.only_theirs(servers),
                    },
                    _ => continue,
                },
            };
            let _ = live.out.try_send(what);
        }
    }

    pub fn is_watched(&self) -> bool {
        !lock(&self.0.live).is_empty()
    }

    /// Servers whose console some phone has on screen.
    pub fn consoles(&self) -> Vec<i64> {
        let all = lock(&self.0.live);
        all.values().filter_map(|l| l.console).collect()
    }

    pub fn console(&self, server: i64, lines: &[Value]) {
        let allowed = |who| match who {
            Who::Phone(id) => self.0.device(id).is_some_and(|d| d.role >= Role::Moderate),
            Who::Guest(id) => {
                let guest = self.0.guest(id);
                guest.is_some_and(|(_, g)| g.may(server, &[Permission::Console]))
            }
        };
        for live in lock(&self.0.live).values() {
            if live.console == Some(server) && allowed(live.who) {
                let lines = lines.to_vec();
                let _ = live.out.try_send(Down::Console { server, lines });
            }
        }
    }

    /// Tells every phone: on its screen, or through its notices when closed.
    /// Returns the ones that no longer want them.
    pub async fn notify(&self, notice: &Notice) -> Vec<i64> {
        self.tell_all(&Down::Notice {
            notice: notice.clone(),
        });
        let connected = self.connected();
        let devices: Vec<Device> = lock(&self.0.devices).values().cloned().collect();
        let Some(keys) = lock(&self.0.keys).clone() else {
            return Vec::new();
        };
        let text = serde_json::to_string(notice).unwrap_or_default();
        let mut gone = Vec::new();
        for d in devices.iter().filter(|d| !connected.contains(&d.id)) {
            if let Some(to) = &d.notices {
                if keys.push.send(to, &text).await == Outcome::Gone {
                    gone.push(d.id);
                }
            }
        }
        gone
    }

    pub fn shut_down(&self) {
        self.0.stop.send_replace(true);
    }

    /// Stays connected for as long as it is needed. Runs until `shut_down`.
    pub async fn run(&self) {
        let mut stop = self.0.stop.subscribe();
        let mut wait = Duration::from_secs(1);
        while !*stop.borrow() {
            let keys = lock(&self.0.keys).clone().filter(|_| self.0.is_needed());
            let Some(keys) = keys else {
                tokio::select! {
                    _ = self.0.changed.notified() => {}
                    _ = stop.changed() => {}
                }
                continue;
            };
            let began = Instant::now();
            tokio::select! {
                _ = self.0.clone().connect(keys) => {}
                _ = stop.changed() => {}
            }
            self.0.online.store(false, SeqCst);
            if began.elapsed() > SILENCE {
                wait = Duration::from_secs(1);
            }
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = self.0.changed.notified() => {}
                _ = stop.changed() => {}
            }
            wait = (wait * 2).min(Duration::from_secs(30));
        }
    }
}

/// Removes a phone from the live list however its session ends.
struct Leaving(Arc<Inner>, u64);

impl Drop for Leaving {
    fn drop(&mut self) {
        lock(&self.0.live).remove(&self.1);
    }
}

/// Clears the question on the PC's screen however it ends.
struct Asked(Arc<Inner>, u64);

impl Drop for Asked {
    fn drop(&mut self) {
        lock(&self.0.waiting).remove(&self.1);
        self.0.host.asking(self.0.asking());
    }
}

pub(crate) type Failure = Box<dyn std::error::Error + Send + Sync>;

// The deprecation is about post-quantum keys, which `ring` does not have. What
// matters travels encrypted with Noise inside.
#[allow(deprecated)]
pub(crate) fn tls() -> Result<Connector, Failure> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Connector::Rustls(Arc::new(config)))
}

impl Inner {
    fn current_code(&self) -> Option<noise::Key> {
        let mut code = lock(&self.code);
        if code.as_ref().is_some_and(|c| c.until <= Instant::now()) {
            *code = None;
        }
        code.as_ref().map(|c| c.code)
    }

    fn is_needed(&self) -> bool {
        !lock(&self.devices).is_empty()
            || self.current_code().is_some()
            || !lock(&self.waiting).is_empty()
            || lock(&self.guests).values().any(Guest::is_on)
            || self.links.load(SeqCst) > keys::now()
    }

    fn asking(&self) -> Vec<Asking> {
        lock(&self.waiting).values().map(|w| w.0.clone()).collect()
    }

    fn device(&self, id: i64) -> Option<Device> {
        let all = lock(&self.devices);
        all.values().find(|d| d.id == id).cloned()
    }

    /// A device of a guest, while they may still use something.
    fn guest(&self, id: i64) -> Option<(GuestDevice, Guest)> {
        let device = lock(&self.guest_devices)
            .values()
            .find(|d| d.id == id)
            .cloned()?;
        let guest = lock(&self.guests).get(&device.person).cloned()?;
        guest.is_on().then_some((device, guest))
    }

    fn may_enter(&self, person: &str) -> bool {
        lock(&self.guests).get(person).is_some_and(Guest::is_on)
    }

    /// Puts a session in the list of live ones, if there is room for it.
    fn enter(&self, me: u64, live: Live) -> bool {
        // Who each guest's device belongs to, before taking the other list.
        let owners: HashMap<i64, String> = lock(&self.guest_devices)
            .values()
            .map(|d| (d.id, d.person.clone()))
            .collect();
        let mut all = lock(&self.live);
        if let Who::Guest(id) = live.who {
            let guests = || {
                all.values().filter_map(|l| match l.who {
                    Who::Guest(other) => Some(other),
                    Who::Phone(_) => None,
                })
            };
            let same = guests().filter(|other| owners.get(other) == owners.get(&id));
            if same.count() >= GUEST_SESSIONS.0 || guests().count() >= GUEST_SESSIONS.1 {
                return false;
            }
        }
        all.insert(me, live);
        true
    }

    async fn connect(self: Arc<Self>, keys: Arc<Keys>) -> Result<(), Failure> {
        let host = self
            .site
            .split("://")
            .nth(1)
            .unwrap_or_default()
            .to_string();
        let url = format!("{}{}", self.site.replacen("http", "ws", 1), relay::PC_PATH);
        let limits = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
            .max_message_size(Some(relay::LARGEST + 5))
            .max_frame_size(Some(relay::LARGEST + 5));
        let dial =
            tokio_tungstenite::connect_async_tls_with_config(url, Some(limits), true, Some(tls()?));
        let (mut socket, _) = timeout(PATIENCE, dial).await??;
        let Some(Message::Text(nonce)) = timeout(PATIENCE, socket.next()).await?.transpose()?
        else {
            return Err("unexpected greeting".into());
        };
        let hello = relay::Hello {
            key: keys.relay.public(),
            signature: keys.relay.sign(&relay::hello_text(&host, &nonce)),
        };
        let hello = serde_json::to_string(&hello)?;
        socket.send(Message::Text(hello.into())).await?;
        match timeout(PATIENCE, socket.next()).await?.transpose()? {
            Some(Message::Text(t)) if t.as_str() == relay::OPEN => {}
            _ => return Err("not accepted".into()),
        }
        self.online.store(true, SeqCst);

        let (mut sink, mut stream) = socket.split();
        let (out, mut outgoing) = mpsc::channel::<Frame>(256);
        let mut phones: HashMap<u32, mpsc::Sender<Bytes>> = HashMap::new();
        // Its tasks end with this function.
        let mut sessions = tokio::task::JoinSet::new();
        let mut check = tokio::time::interval(Duration::from_secs(5));
        let mut heard = Instant::now();
        loop {
            tokio::select! {
                message = stream.next() => {
                    heard = Instant::now();
                    let data = match message.transpose()? {
                        Some(Message::Binary(data)) => data,
                        Some(Message::Close(_)) | None => return Ok(()),
                        Some(_) => continue,
                    };
                    match Frame::open(data).ok_or("bad frame")? {
                        Frame::Opened(id) => {
                            let (to, from) = mpsc::channel(64);
                            if phones.len() >= relay::PHONES {
                                out.try_send(Frame::Closed(id))?;
                                continue;
                            }
                            phones.insert(id, to);
                            let (me, keys, out) = (self.clone(), keys.clone(), out.clone());
                            sessions.spawn(async move {
                                let _ = me.session(&keys, from, Wire { id, out: out.clone() }).await;
                                let _ = out.send(Frame::Closed(id)).await;
                            });
                        }
                        Frame::Data(id, data) => {
                            // Too fast for its session: it is sent away.
                            if phones.get(&id).is_some_and(|p| p.try_send(data).is_err()) {
                                phones.remove(&id);
                            }
                        }
                        Frame::Closed(id) => { phones.remove(&id); }
                    }
                }
                Some(frame) = outgoing.recv() => {
                    if let Frame::Closed(id) = &frame {
                        phones.remove(id);
                    }
                    timeout(PATIENCE, sink.send(Message::Binary(frame.seal()))).await??;
                }
                _ = check.tick() => {
                    while sessions.try_join_next().is_some() {}
                    if heard.elapsed() > SILENCE || !self.is_needed() {
                        return Ok(());
                    }
                }
            }
        }
    }

    async fn session(
        self: Arc<Self>,
        keys_of: &Keys,
        mut from: mpsc::Receiver<Bytes>,
        wire: Wire,
    ) -> Result<(), Failure> {
        let first = timeout(PATIENCE, from.recv()).await?.ok_or("left")?;
        let pairing = noise::is_pairing(&first);
        let code = if pairing {
            Some(self.current_code().ok_or("no code")?)
        } else {
            None
        };
        let caller = noise::answer(&keys_of.noise, &keys_of.room(), code.as_ref(), &first)
            .map_err(|_| "refused")?;
        let mut line = Line {
            wire,
            session: caller.session,
        };
        line.wire.send(caller.answer).await?;
        let key = B64.encode(caller.key);
        // A first message can be a copy of an old one. This proves it is not.
        let badge = match line.read(timeout(PATIENCE, from.recv()).await?.ok_or("left")?)? {
            Some(Up::Hello) => None,
            Some(Up::Guest { badge, link }) if !pairing => Some((badge, link)),
            _ => return Err("no greeting".into()),
        };
        if pairing {
            // Only now that the caller decrypted with the code's key is it
            // spent. A first message without the code cannot burn it.
            let mut kept = lock(&self.code);
            if kept.as_ref().map(|c| c.code) != code {
                return Err("used".into());
            }
            *kept = None;
        }
        let who = if pairing {
            let device = self
                .approve(&mut line, &mut from, clean(&caller.name), key)
                .await?;
            Who::Phone(device.id)
        } else {
            let phone = lock(&self.devices).get(&key).map(|d| d.id);
            let guest = lock(&self.guest_devices).get(&key).map(|d| d.id);
            let (badge, link) = badge.unzip();
            let badge = badge
                .and_then(|b| Badge::open(&b, &self.issuer, keys::now()))
                // For this key and this PC, and for nobody else's.
                .filter(|b| b.key == key && b.room == keys_of.room());
            // Also from a device that is already known: it can give more.
            let invited = match (&badge, link.flatten()) {
                (Some(badge), Some(link)) if phone.is_none() => {
                    self.host.use_link(&asking_guest(badge), &link)?
                }
                _ => false,
            };
            let badge = badge.filter(|b| self.may_enter(&b.person));
            match (phone, guest, badge) {
                (Some(id), ..) => Who::Phone(id),
                (None, Some(id), _) => Who::Guest(id),
                (None, None, Some(badge)) => {
                    let label = clean(&caller.name);
                    let device = if invited {
                        self.keep_guest(badge, label)?
                    } else {
                        self.approve_guest(&mut line, &mut from, badge, label)
                            .await?
                    };
                    Who::Guest(device.id)
                }
                (None, None, None) => return line.tell(&Down::Removed).await,
            }
        };

        let (out, mut news) = mpsc::channel(128);
        let end = Arc::new(Notify::new());
        let me = self.next.fetch_add(1, SeqCst);
        let live = Live {
            who,
            out: out.clone(),
            console: None,
            end: end.clone(),
        };
        if !self.enter(me, live) {
            return Err("too many".into());
        }
        let _leaving = Leaving(self.clone(), me);
        // It may have been removed between the check and the line above.
        let (role, pc, guest) = match who {
            Who::Phone(id) => match self.device(id) {
                Some(device) => (device.role, self.host.pc_name(), None),
                None => return line.tell(&Down::Removed).await,
            },
            // The name of the PC is not theirs to know.
            Who::Guest(id) => match self.guest(id) {
                Some((_, guest)) => (Role::View, String::new(), Some(guest.active())),
                None => return line.tell(&Down::Removed).await,
            },
        };
        match who {
            Who::Phone(id) => self.host.seen(id),
            Who::Guest(id) => self.host.guest_seen(id),
        }
        let welcome = Down::Welcome {
            role,
            pc,
            push_key: keys_of.push.public(),
            features: FEATURES,
            guest,
        };
        line.tell(&welcome).await?;

        let turns = Arc::new(Semaphore::new(AT_ONCE));
        let mut tempo = (Instant::now(), 0);
        loop {
            tokio::select! {
                biased;
                _ = end.notified() => return line.tell(&Down::Removed).await,
                message = timeout(SILENCE, from.recv()) => {
                    if tempo.0.elapsed() > TEMPO.1 {
                        tempo = (Instant::now(), 0);
                    }
                    tempo.1 += 1;
                    if tempo.1 > TEMPO.0 {
                        return Err("too fast".into());
                    }
                    let message = line.read(message?.ok_or("left")?)?;
                    // Their time may have run out since the last one.
                    if matches!(who, Who::Guest(id) if self.guest(id).is_none()) {
                        return line.tell(&Down::Removed).await;
                    }
                    match message {
                        None | Some(Up::Hello | Up::Guest { .. }) => {}
                        Some(Up::Ping) => line.tell(&Down::Pong).await?,
                        Some(Up::Unknown { id }) => {
                            let value = "That request is not valid.".into();
                            line.tell(&Down::Answer { id, ok: false, value }).await?;
                        }
                        Some(Up::Ask { id, request }) => {
                            self.ask(me, who, id, request, &out, &turns);
                        }
                    }
                }
                Some(what) = news.recv() => line.tell(&what).await?,
            }
        }
    }

    /// Checks one request against what this phone may do now, and starts it.
    fn ask(
        self: &Arc<Self>,
        me: u64,
        who: Who,
        id: u32,
        request: Request,
        out: &mpsc::Sender<Down>,
        turns: &Arc<Semaphore>,
    ) {
        let reply = move |result: Result<Value, String>| Down::Answer {
            id,
            ok: result.is_ok(),
            value: result.unwrap_or_else(Value::from),
        };
        let refuse = |why: &str| {
            let _ = out.try_send(reply(Err(why.to_string())));
        };
        let by = match who {
            Who::Phone(id) => {
                let Some(device) = self.device(id) else {
                    return;
                };
                if device.role < request.needs() {
                    return refuse("This phone does not have permission for that.");
                }
                By {
                    name: device.name,
                    phone: Some(id),
                    guest: None,
                }
            }
            Who::Guest(id) => {
                let Some((device, guest)) = self.guest(id) else {
                    return;
                };
                let allowed = match request.for_guest() {
                    ForGuest::Always => true,
                    ForGuest::On(server, what) => guest.may(server, what),
                    ForGuest::Never => false,
                };
                if !allowed {
                    return refuse("You do not have permission for that.");
                }
                By {
                    name: device.name,
                    phone: None,
                    guest: Some(device.person),
                }
            }
        };
        if !request.is_sane() {
            return refuse("That request is not valid.");
        }
        let Ok(turn) = turns.clone().try_acquire_owned() else {
            return refuse("Wait for the previous actions to finish.");
        };
        if let Request::Console { .. } | Request::LeaveConsole = request {
            if let Some(live) = lock(&self.live).get_mut(&me) {
                live.console = match request {
                    Request::Console { server } => Some(server),
                    _ => None,
                };
            }
        }
        let is_list = request == Request::Servers;
        let doing = self.host.run(by, request);
        let here = self.clone();
        let out = out.clone();
        // On its own: a phone that leaves does not cut a backup in half.
        tokio::spawn(async move {
            let mut result = doing.await;
            if let (Who::Guest(id), true) = (who, is_list) {
                // With what they may see now, not when they asked.
                result = result.map(|all| match here.guest(id) {
                    Some((_, guest)) => guest.only_theirs(&all),
                    None => Value::Array(Vec::new()),
                });
            }
            drop(turn);
            let _ = out.send(reply(result)).await;
        });
    }

    async fn approve(
        self: &Arc<Self>,
        line: &mut Line,
        from: &mut mpsc::Receiver<Bytes>,
        name: String,
        key: String,
    ) -> Result<Device, Failure> {
        let role = self.wait_for(line, from, name.clone(), None).await?;
        let Some(role) = role else {
            line.tell(&Down::Refused).await?;
            return Err("refused".into());
        };
        let device = self.host.add(name, key.clone(), role)?;
        lock(&self.devices).insert(key, device.clone());
        Ok(device)
    }

    /// The badge says who they are; that this device is theirs is for the
    /// person at the PC to say, comparing the number with them.
    async fn approve_guest(
        self: &Arc<Self>,
        line: &mut Line,
        from: &mut mpsc::Receiver<Bytes>,
        badge: Badge,
        label: String,
    ) -> Result<GuestDevice, Failure> {
        let too_soon = {
            let mut refused = lock(&self.refused);
            refused.retain(|_, at| at.elapsed() < AFTER_REFUSAL);
            refused.contains_key(&badge.person)
        };
        let guest = asking_guest(&badge);
        let accepted = if too_soon {
            None
        } else {
            let asked = Some(guest.clone());
            self.wait_for(line, from, label.clone(), asked).await?
        };
        // Access may have been taken away while they waited.
        if accepted.is_none() || !self.may_enter(&badge.person) {
            if !too_soon {
                lock(&self.refused).insert(badge.person, Instant::now());
            }
            line.tell(&Down::Refused).await?;
            return Err("refused".into());
        }
        self.keep_guest(badge, label)
    }

    fn keep_guest(&self, badge: Badge, label: String) -> Result<GuestDevice, Failure> {
        let guest = asking_guest(&badge);
        let device = self
            .host
            .add_guest_device(&guest, label, badge.key.clone())?;
        lock(&self.guest_devices).insert(badge.key, device.clone());
        Ok(device)
    }

    /// Asks the person at the PC. None is a no, or no answer.
    async fn wait_for(
        self: &Arc<Self>,
        line: &mut Line,
        from: &mut mpsc::Receiver<Bytes>,
        name: String,
        guest: Option<AskingGuest>,
    ) -> Result<Option<Role>, Failure> {
        let (decide, decided) = oneshot::channel();
        let asking = Asking {
            id: self.next.fetch_add(1, SeqCst),
            name,
            number: line.session.number().to_string(),
            guest,
        };
        let id = asking.id;
        {
            let mut waiting = lock(&self.waiting);
            // One question at a time for each guest.
            let same = |w: &Waiting| match (&w.0.guest, &asking.guest) {
                (Some(a), Some(b)) => a.person == b.person,
                _ => false,
            };
            if waiting.values().any(same) {
                return Err("already asking".into());
            }
            waiting.insert(id, (asking, decide));
        }
        let asked = Asked(self.clone(), id);
        line.tell(&Down::Waiting).await?;
        self.host.asking(self.asking());
        let leaves = async {
            // Only pings are expected meanwhile.
            while let Some(data) = from.recv().await {
                if !matches!(line.read(data), Ok(Some(Up::Ping))) {
                    break;
                }
            }
        };
        let role = tokio::select! {
            role = timeout(APPROVAL, decided) => role.ok().and_then(Result::ok).flatten(),
            _ = leaves => return Err("left".into()),
        };
        drop(asked);
        Ok(role)
    }
}

fn asking_guest(badge: &Badge) -> AskingGuest {
    AskingGuest {
        person: badge.person.clone(),
        name: clean(&badge.name),
    }
}

/// Letters only, and not many: it goes on the PC's screen.
fn clean(name: &str) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(
                c,
                '\u{00AD}'
                    | '\u{200B}'..='\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2060}'..='\u{206F}'
                    | '\u{FEFF}'
            )
    };
    let name: String = name.chars().filter(|c| !hidden(*c)).take(40).collect();
    if name.trim().is_empty() {
        "?".to_string()
    } else {
        name.trim().to_string()
    }
}

struct Wire {
    id: u32,
    out: mpsc::Sender<Frame>,
}

impl Wire {
    async fn send(&self, data: Vec<u8>) -> Result<(), Failure> {
        Ok(self.out.send(Frame::Data(self.id, data.into())).await?)
    }
}

struct Line {
    wire: Wire,
    session: Session,
}

impl Line {
    async fn tell(&mut self, what: &Down) -> Result<(), Failure> {
        let text = serde_json::to_vec(what)?;
        for piece in self.session.seal(&text).map_err(|_| "broken")? {
            self.wire.send(piece).await?;
        }
        Ok(())
    }

    fn read(&mut self, data: Bytes) -> Result<Option<Up>, Failure> {
        match self.session.open(&data, FROM_PHONE).map_err(|_| "broken")? {
            Some(message) => Ok(Some(Up::read(&message).ok_or("not a message")?)),
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::far::{Place, Talk};
    use crate::line::Piece;
    use crate::noise::Calling;
    use base64::engine::general_purpose::STANDARD;
    use serde_json::json;
    use Permission::{Command, Console, Files, Power};

    const ANA: &str = "123456789012345678";
    const LEO: &str = "876543210987654321";

    #[derive(Default)]
    struct Pc {
        ran: Mutex<Vec<(By, Request)>>,
        kept: AtomicU64,
        link: Mutex<Option<(String, Remote)>>,
    }

    impl Host for Pc {
        fn pc_name(&self) -> String {
            "Secret name".into()
        }
        fn run(&self, who: By, request: Request) -> Doing<Result<Value, String>> {
            lock(&self.ran).push((who, request));
            let all = json!([
                { "id": 1, "name": "one", "problem": "/Users/someone/x" },
                { "id": 2, "name": "two" },
                { "name": "no id" },
            ]);
            Box::pin(async move { Ok(all) })
        }
        fn asking(&self, _: Vec<Asking>) {}
        fn add(&self, name: String, key: String, role: Role) -> Result<Device, String> {
            let id = 1;
            let notices = None;
            Ok(Device {
                id,
                name,
                key,
                role,
                notices,
            })
        }
        fn seen(&self, _: i64) {}
        fn add_guest_device(
            &self,
            guest: &AskingGuest,
            _: String,
            key: String,
        ) -> Result<GuestDevice, String> {
            Ok(GuestDevice {
                id: 1 + self.kept.fetch_add(1, SeqCst) as i64,
                person: guest.person.clone(),
                name: guest.name.clone(),
                key,
            })
        }
        fn guest_seen(&self, _: i64) {}
        fn use_link(&self, guest: &AskingGuest, link: &str) -> Result<bool, String> {
            let taken = lock(&self.link).take_if(|(good, _)| good == link);
            let Some((_, remote)) = taken else {
                return Ok(false);
            };
            let person = guest.person.clone();
            let grants = vec![grant(2, &[Files], None)];
            // With the devices there were, as it happens in the app.
            let devices = lock(&remote.0.guest_devices).values().cloned().collect();
            remote.set_guests(vec![Guest { person, grants }], devices);
            Ok(true)
        }
    }

    struct World {
        remote: Remote,
        host: Arc<Pc>,
        keys: Arc<Keys>,
        issuer: keys::Key,
    }

    /// The other end of a session, without a relay in between.
    struct Browser {
        to: mpsc::Sender<Bytes>,
        from: mpsc::Receiver<Frame>,
        session: Session,
    }

    fn grant(server: i64, may: &[Permission], until: Option<u64>) -> Grant {
        let may = may.to_vec();
        Grant { server, may, until }
    }

    fn guest(person: &str, grants: Vec<Grant>) -> Guest {
        let person = person.to_string();
        Guest { person, grants }
    }

    impl World {
        fn new() -> Self {
            let issuer = keys::Key::from_text(&keys::Key::generate().unwrap()).unwrap();
            let host = Arc::new(Pc::default());
            let remote = Remote::new(host.clone(), "https://x", &issuer.public());
            let keys = Arc::new(Keys::from_text(&Keys::generate().unwrap()).unwrap());
            Self {
                remote,
                host,
                keys,
                issuer,
            }
        }

        fn badge(&self, person: &str, mine: &noise::Pair) -> Badge {
            Badge {
                person: person.into(),
                name: "ana".into(),
                key: B64.encode(mine.public),
                room: self.keys.room(),
                expires: keys::now() + 60,
            }
        }

        async fn call(&self, mine: &noise::Pair, badge: Option<String>) -> Browser {
            let (to, inbox) = mpsc::channel(64);
            let (out, mut from) = mpsc::channel(256);
            let (me, keys) = (self.remote.0.clone(), self.keys.clone());
            tokio::spawn(async move {
                let wire = Wire {
                    id: 1,
                    out: out.clone(),
                };
                let _ = me.session(&keys, inbox, wire).await;
                let _ = out.send(Frame::Closed(1)).await;
            });
            let (room, pc) = (self.keys.room(), &self.keys.noise_public);
            let (calling, first) = Calling::start(&mine.private, pc, &room, None, "Tab").unwrap();
            to.send(first.into()).await.unwrap();
            let Some(Frame::Data(_, answer)) = from.recv().await else {
                panic!("no answer");
            };
            let session = calling.finish(&answer).unwrap();
            let mut browser = Browser { to, from, session };
            browser
                .say(&badge.map_or(Up::Hello, |badge| Up::Guest { badge, link: None }))
                .await;
            browser
        }

        /// A device of Ana that was accepted, with what she may do.
        async fn ana(&self, grants: Vec<Grant>) -> (Browser, noise::Pair) {
            self.remote.set_guests(vec![guest(ANA, grants)], vec![]);
            let mine = noise::new_pair().unwrap();
            let badge = self.badge(ANA, &mine).seal(&self.issuer).unwrap();
            let mut browser = self.call(&mine, Some(badge)).await;
            assert_eq!(browser.hear().await, Some(Down::Waiting));
            let asking = self.asked().await;
            assert_eq!(asking.guest.as_ref().unwrap().person, ANA);
            assert_eq!(asking.number, browser.session.number());
            assert!(self.remote.decide(asking.id, Some(Role::Admin)));
            (browser, mine)
        }

        async fn asked(&self) -> Asking {
            for _ in 0..200 {
                if let Some(one) = self.remote.asking().pop() {
                    return one;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            panic!("nobody asks");
        }
    }

    impl Browser {
        async fn say(&mut self, what: &Up) {
            for piece in self
                .session
                .seal(&serde_json::to_vec(what).unwrap())
                .unwrap()
            {
                let _ = self.to.send(piece.into()).await;
            }
        }

        async fn hear(&mut self) -> Option<Down> {
            loop {
                let frame = timeout(Duration::from_secs(5), self.from.recv()).await;
                let Some(Frame::Data(_, data)) = frame.expect("silence") else {
                    return None;
                };
                if let Some(text) = self.session.open(&data, usize::MAX).unwrap() {
                    return Some(serde_json::from_slice(&text).unwrap());
                }
            }
        }

        async fn ask(&mut self, request: Request) -> (bool, Value) {
            self.say(&Up::Ask { id: 7, request }).await;
            match self.hear().await {
                Some(Down::Answer { id: 7, ok, value }) => (ok, value),
                other => panic!("{other:?}"),
            }
        }
    }

    /// What the relay does, for one conversation.
    fn through(w: &World, mine: &noise::Pair) -> impl Future<Output = Result<Talk, Failure>> {
        greeted(w, mine, Up::Hello)
    }

    fn greeted(
        w: &World,
        mine: &noise::Pair,
        greeting: Up,
    ) -> impl Future<Output = Result<Talk, Failure>> {
        let (say, mut said) = mpsc::channel::<Piece>(64);
        let (hear, heard) = mpsc::channel(256);
        let (me, keys) = (w.remote.0.clone(), w.keys.clone());
        tokio::spawn(async move {
            hear.send(None).await.unwrap();
            assert_eq!(said.recv().await, Some(Piece::Text(keys.room())));
            hear.send(Some(Piece::Text(relay::OPEN.into())))
                .await
                .unwrap();
            let (to, inbox) = mpsc::channel(64);
            let (out, mut from) = mpsc::channel(256);
            tokio::spawn(async move { me.session(&keys, inbox, Wire { id: 1, out }).await.ok() });
            loop {
                tokio::select! {
                    piece = said.recv() => {
                        let Some(Piece::Data(data)) = piece else { return };
                        let _ = to.send(STANDARD.decode(data).unwrap().into()).await;
                    }
                    frame = from.recv() => {
                        // Without the session there is nobody left.
                        let Some(Frame::Data(_, data)) = frame else { return };
                        let _ = hear.send(Some(Piece::Data(STANDARD.encode(data)))).await;
                    }
                }
            }
        });
        let (room, key) = (w.keys.room(), w.keys.noise_public);
        let (place, private) = (Place { id: 1, room, key }, mine.private);
        async move { Talk::begin(say, heard, &private, &place, None, "", &greeting).await }
    }

    #[tokio::test]
    async fn another_fogat_handles_this_one_only_while_it_is_allowed() {
        let w = World::new();
        let mine = noise::new_pair().unwrap();
        let mut stranger = through(&w, &mine).await.unwrap();
        assert_eq!(stranger.next().await.unwrap(), Down::Removed);

        let device = Device {
            id: 4,
            name: "My PC".into(),
            key: B64.encode(mine.public),
            role: Role::Admin,
            notices: None,
        };
        w.remote.set_devices(vec![device]);
        let mut talk = through(&w, &mine).await.unwrap();
        let Down::Welcome { role, guest, .. } = talk.next().await.unwrap() else {
            panic!("not welcome");
        };
        assert_eq!((role, guest), (Role::Admin, None));
        let request = Request::Servers;
        talk.tell(&Up::Ask { id: 3, request }).await.unwrap();
        let Down::Answer {
            id: 3, ok: true, ..
        } = talk.next().await.unwrap()
        else {
            panic!("no answer");
        };
        w.remote.set_devices(vec![]);
        assert_eq!(talk.next().await.unwrap(), Down::Removed);
        assert!(talk.next().await.is_err());
    }

    #[tokio::test]
    async fn nobody_passes_for_the_device() {
        let w = World::new();
        let mine = noise::new_pair().unwrap();
        // The same room, with the keys of somebody else.
        let (say, mut said) = mpsc::channel::<Piece>(8);
        let (hear, heard) = mpsc::channel(8);
        hear.send(None).await.unwrap();
        hear.send(Some(Piece::Text(relay::OPEN.into())))
            .await
            .unwrap();
        let room = w.keys.room();
        let false_one = noise::new_pair().unwrap();
        tokio::spawn(async move {
            said.recv().await;
            let Some(Piece::Data(_)) = said.recv().await else {
                return;
            };
            let other = noise::new_pair().unwrap();
            let (_, first) =
                Calling::start(&other.private, &false_one.public, "r", None, "").unwrap();
            let answer = noise::answer(&false_one.private, "r", None, &first).unwrap();
            let _ = hear
                .send(Some(Piece::Data(STANDARD.encode(answer.answer))))
                .await;
        });
        let (id, key) = (1, w.keys.noise_public);
        let place = Place { id, room, key };
        assert!(
            Talk::begin(say, heard, &mine.private, &place, None, "", &Up::Hello)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn another_fogat_comes_in_as_a_guest() {
        let w = World::new();
        let given = vec![grant(1, &[Console], None)];
        w.remote.set_guests(vec![guest(ANA, given.clone())], vec![]);
        let mine = noise::new_pair().unwrap();
        let badge = w.badge(ANA, &mine).seal(&w.issuer).unwrap();
        let mut talk = greeted(&w, &mine, Up::Guest { badge, link: None })
            .await
            .unwrap();
        assert_eq!(talk.next().await.unwrap(), Down::Waiting);
        let asking = w.asked().await;
        assert_eq!(asking.number, talk.number());
        assert!(w.remote.decide(asking.id, Some(Role::Admin)));
        let Down::Welcome {
            guest: Some(may), ..
        } = talk.next().await.unwrap()
        else {
            panic!("not as a guest");
        };
        assert_eq!(may, given);
    }

    #[tokio::test]
    async fn a_link_lets_in_without_asking_and_only_once() {
        let w = World::new();
        assert!(!w.remote.0.is_needed());
        w.remote.expect_links(keys::now() + 60);
        assert!(w.remote.0.is_needed(), "someone may come");
        *lock(&w.host.link) = Some(("good".into(), w.remote.clone()));
        let mine = noise::new_pair().unwrap();
        let greeting = |badge: Option<String>, link: &str| Up::Guest {
            badge: badge.unwrap(),
            link: Some(link.into()),
        };
        // Without a good badge the link is not even looked at.
        let other = keys::Key::from_text(&keys::Key::generate().unwrap()).unwrap();
        let fake = w.badge(ANA, &mine).seal(&other);
        let badge = w.badge(ANA, &mine).seal(&w.issuer);
        for bad in [
            greeting(fake, "good"),
            greeting(badge.clone(), "bad"),
            Up::Hello,
        ] {
            let mut talk = greeted(&w, &mine, bad).await.unwrap();
            assert_eq!(talk.next().await.unwrap(), Down::Removed);
        }
        let mut talk = greeted(&w, &mine, greeting(badge.clone(), "good"))
            .await
            .unwrap();
        let Down::Welcome { guest, .. } = talk.next().await.unwrap() else {
            panic!("it had to wait");
        };
        assert_eq!(guest, Some(vec![grant(2, &[Files], None)]));
        // The same device comes back without it, and with one more.
        *lock(&w.host.link) = Some(("more".into(), w.remote.clone()));
        let mut again = greeted(&w, &mine, greeting(badge, "more")).await.unwrap();
        assert!(matches!(again.next().await.unwrap(), Down::Welcome { .. }));
        assert!(lock(&w.host.link).is_none());
        assert_eq!(w.host.kept.load(SeqCst), 1);
        // Nobody else enters with a spent one.
        let leo = noise::new_pair().unwrap();
        let badge = w.badge(LEO, &leo).seal(&w.issuer);
        let mut late = greeted(&w, &leo, greeting(badge, "good")).await.unwrap();
        assert_eq!(late.next().await.unwrap(), Down::Removed);
        assert!(w.remote.asking().is_empty());
    }

    #[tokio::test]
    async fn a_guest_only_reaches_what_was_given() {
        let w = World::new();
        let (mut ana, _) = w.ana(vec![grant(1, &[Console, Power], None)]).await;
        let Some(Down::Welcome {
            role, pc, guest, ..
        }) = ana.hear().await
        else {
            panic!("not welcome");
        };
        // Whatever the person answered, it is not one of their phones.
        assert_eq!((role, pc.as_str()), (Role::View, ""));
        assert_eq!(guest, Some(vec![grant(1, &[Console, Power], None)]));

        let (ok, servers) = ana.ask(Request::Servers).await;
        assert!(ok);
        assert_eq!(servers, json!([{ "id": 1, "name": "one" }]));

        let start = crate::messages::Power::Start;
        let power = |server| Request::Power {
            server,
            action: start,
        };
        assert!(ana.ask(power(1)).await.0);
        let text = "op ana".to_string();
        for request in [
            power(2),
            power(3),
            Request::Console { server: 2 },
            Request::Usage { server: 2 },
            Request::Command { server: 1, text },
            Request::Files {
                server: 1,
                folder: String::new(),
            },
            Request::Startup { server: 1 },
            Request::AcceptEula { server: 1 },
            Request::Creating,
            Request::Notices { to: None },
        ] {
            let (ok, _) = ana.ask(request.clone()).await;
            assert!(!ok, "{request:?}");
        }
        let ran = lock(&w.host.ran);
        assert_eq!(ran.len(), 2, "what is refused never reaches Fogat");
        assert!(ran
            .iter()
            .all(|(by, _)| by.phone.is_none() && by.guest.as_deref() == Some(ANA)));
    }

    #[tokio::test]
    async fn guests_only_hear_about_their_servers() {
        let w = World::new();
        let (mut ana, _) = w.ana(vec![grant(1, &[Console], None)]).await;
        ana.hear().await;
        ana.ask(Request::Console { server: 1 }).await;
        let servers = json!([{ "id": 2, "name": "two" }, { "id": 1, "name": "one" }]);
        let notice = Notice {
            kind: crate::messages::NoticeKind::Crashed,
            server: "two".into(),
        };
        w.remote.tell_all(&Down::Notice { notice });
        w.remote.tell_all(&Down::Servers { servers });
        let servers = json!([{ "id": 1, "name": "one" }]);
        assert_eq!(ana.hear().await, Some(Down::Servers { servers }));

        // Without that permission the console stops at once.
        let now = vec![grant(1, &[Files], None)];
        let device = lock(&w.remote.0.guest_devices).values().next().cloned();
        let devices: Vec<_> = device.into_iter().collect();
        w.remote.set_guests(vec![guest(ANA, now.clone())], devices);
        w.remote.console(1, &[json!("secret")]);
        assert_eq!(ana.hear().await, Some(Down::Access { guest: now }));
        assert!(
            ana.ask(Request::Files {
                server: 1,
                folder: String::new()
            })
            .await
            .0
        );
        assert!(!ana.ask(Request::Console { server: 1 }).await.0);
    }

    #[tokio::test]
    async fn access_ends_at_once() {
        let w = World::new();
        let (mut ana, mine) = w.ana(vec![grant(1, &[Power], None)]).await;
        ana.hear().await;
        assert_eq!(w.remote.guests_connected(), [1]);
        assert!(w.remote.connected().is_empty());
        w.remote.set_guests(vec![], vec![]);
        assert_eq!(ana.hear().await, Some(Down::Removed));
        assert_eq!(ana.hear().await, None);
        // Nor does it come back, even with a badge that is still good.
        let badge = w.badge(ANA, &mine).seal(&w.issuer);
        let mut again = w.call(&mine, badge).await;
        assert_eq!(again.hear().await, Some(Down::Removed));
    }

    #[tokio::test]
    async fn access_ends_when_its_time_comes() {
        let w = World::new();
        let soon = keys::now() + 2;
        let (mut ana, mine) = w.ana(vec![grant(1, &[Power], Some(soon))]).await;
        ana.hear().await;
        assert!(ana.ask(Request::Usage { server: 1 }).await.0);
        tokio::time::sleep(Duration::from_millis(2100)).await;
        ana.say(&Up::Ping).await;
        assert_eq!(ana.hear().await, Some(Down::Removed));
        let mut again = w.call(&mine, None).await;
        assert_eq!(again.hear().await, Some(Down::Removed));
    }

    #[tokio::test]
    async fn an_accepted_device_comes_back_without_asking() {
        let w = World::new();
        let (mut ana, mine) = w.ana(vec![grant(1, &[Command], None)]).await;
        ana.hear().await;
        let mut again = w.call(&mine, None).await;
        assert!(matches!(again.hear().await, Some(Down::Welcome { .. })));
        // Up to so many at once.
        let mut third = w.call(&mine, None).await;
        assert!(matches!(third.hear().await, Some(Down::Welcome { .. })));
        assert_eq!(w.call(&mine, None).await.hear().await, None);
    }

    #[tokio::test]
    async fn only_a_good_badge_gets_to_ask() {
        let w = World::new();
        let guests = vec![guest(ANA, vec![grant(1, &[Power], None)])];
        w.remote.set_guests(guests, vec![]);
        let mine = noise::new_pair().unwrap();
        let good = w.badge(ANA, &mine);
        let other = keys::Key::from_text(&keys::Key::generate().unwrap()).unwrap();
        let stolen = Badge {
            key: B64.encode(noise::new_pair().unwrap().public),
            ..good.clone()
        };
        let elsewhere = Badge {
            room: "another".into(),
            ..good.clone()
        };
        let old = Badge {
            expires: keys::now(),
            ..good.clone()
        };
        let stranger = Badge {
            person: LEO.into(),
            ..good.clone()
        };
        for (why, badge) in [
            ("nobody signed it", good.seal(&other)),
            ("of another device", stolen.seal(&w.issuer)),
            ("for another PC", elsewhere.seal(&w.issuer)),
            ("old", old.seal(&w.issuer)),
            ("not invited", stranger.seal(&w.issuer)),
            ("without one", None),
        ] {
            let mut browser = w.call(&mine, badge).await;
            assert_eq!(browser.hear().await, Some(Down::Removed), "{why}");
        }
        assert!(w.remote.asking().is_empty());
    }

    #[tokio::test]
    async fn a_refused_device_does_not_insist() {
        let w = World::new();
        let guests = vec![guest(ANA, vec![grant(1, &[Power], None)])];
        w.remote.set_guests(guests, vec![]);
        let mine = noise::new_pair().unwrap();
        let badge = w.badge(ANA, &mine).seal(&w.issuer);
        let mut first = w.call(&mine, badge.clone()).await;
        assert_eq!(first.hear().await, Some(Down::Waiting));
        // A second question while there is one gets no answer.
        assert_eq!(w.call(&mine, badge.clone()).await.hear().await, None);
        w.remote.decide(w.asked().await.id, None);
        assert_eq!(first.hear().await, Some(Down::Refused));
        let mut again = w.call(&mine, badge).await;
        assert_eq!(again.hear().await, Some(Down::Refused));
        assert!(w.remote.asking().is_empty());
        assert_eq!(w.host.kept.load(SeqCst), 0);
    }
}
