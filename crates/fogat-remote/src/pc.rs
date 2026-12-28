//! The PC's side: one connection out to the relay and a session per phone.
//! Who may do what is decided here, for every message, and nowhere else.

use crate::invite::Invite;
use crate::messages::{Down, Notice, Request, Role, Subscription, Up, FEATURES};
use crate::noise::{self, Session};
use crate::push::{Outcome, Sender};
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use bytes::Bytes;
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub id: i64,
    pub name: String,
    /// Its public key.
    pub key: String,
    pub role: Role,
    pub notices: Option<Subscription>,
}

/// A new phone waiting for the person at the PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Asking {
    pub id: u64,
    pub name: String,
    /// The phone shows the same one.
    pub number: String,
}

pub type Doing<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// What the rest of Fogat does for the phones.
pub trait Host: Send + Sync + 'static {
    /// Name of this PC, for the phone's screen.
    fn pc_name(&self) -> String;
    /// Does what an allowed phone asks. The error is a text to show.
    fn run(&self, who: Device, request: Request) -> Doing<Result<Value, String>>;
    /// The new phones waiting for an answer, each time that changes.
    fn asking(&self, who: Vec<Asking>);
    /// Keeps a phone the person accepted.
    fn add(&self, name: String, key: String, role: Role) -> Result<Device, String>;
    fn seen(&self, device: i64);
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

struct Live {
    device: i64,
    out: mpsc::Sender<Down>,
    /// Server whose console is on its screen.
    console: Option<i64>,
    end: Arc<Notify>,
}

type Waiting = (Asking, oneshot::Sender<Option<Role>>);

struct Inner {
    host: Arc<dyn Host>,
    site: String,
    keys: Mutex<Option<Arc<Keys>>>,
    devices: Mutex<HashMap<String, Device>>,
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
    pub fn new(host: Arc<dyn Host>, site: &str) -> Self {
        Self(Arc::new(Inner {
            host,
            site: site.trim_end_matches('/').to_string(),
            keys: Mutex::default(),
            devices: Mutex::default(),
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
        lock(&self.0.live).values().map(|l| l.device).collect()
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
            match roles.get(&live.device) {
                None => live.end.notify_one(),
                Some(role)
                    if before
                        .values()
                        .any(|d| d.id == live.device && d.role != *role) =>
                {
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

    pub fn tell_all(&self, what: &Down) {
        for live in lock(&self.0.live).values() {
            let _ = live.out.try_send(what.clone());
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
        let allowed = |device| {
            self.0
                .device(device)
                .is_some_and(|d| d.role >= Role::Moderate)
        };
        for live in lock(&self.0.live).values() {
            if live.console == Some(server) && allowed(live.device) {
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

type Failure = Box<dyn std::error::Error + Send + Sync>;

// The deprecation is about post-quantum keys, which `ring` does not have. What
// matters travels encrypted with Noise inside.
#[allow(deprecated)]
fn tls() -> Result<Connector, Failure> {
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
    }

    fn asking(&self) -> Vec<Asking> {
        lock(&self.waiting).values().map(|w| w.0.clone()).collect()
    }

    fn device(&self, id: i64) -> Option<Device> {
        let all = lock(&self.devices);
        all.values().find(|d| d.id == id).cloned()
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
        keys: &Keys,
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
        let caller = noise::answer(&keys.noise, &keys.room(), code.as_ref(), &first)
            .map_err(|_| "refused")?;
        let mut line = Line {
            wire,
            session: caller.session,
        };
        line.wire.send(caller.answer).await?;
        let key = B64.encode(caller.key);
        // A first message can be a copy of an old one. This proves it is not.
        match line.read(timeout(PATIENCE, from.recv()).await?.ok_or("left")?)? {
            Some(Up::Hello) => {}
            _ => return Err("no greeting".into()),
        }
        if pairing {
            // Only now that the caller decrypted with the code's key is it
            // spent. A first message without the code cannot burn it.
            let mut kept = lock(&self.code);
            if kept.as_ref().map(|c| c.code) != code {
                return Err("used".into());
            }
            *kept = None;
        }
        let device = if pairing {
            self.approve(&mut line, &mut from, clean(&caller.name), key)
                .await?
        } else {
            let known = lock(&self.devices).get(&key).cloned();
            match known {
                Some(device) => device,
                None => return line.tell(&Down::Removed).await,
            }
        };

        let (out, mut news) = mpsc::channel(128);
        let end = Arc::new(Notify::new());
        let me = self.next.fetch_add(1, SeqCst);
        let live = Live {
            device: device.id,
            out: out.clone(),
            console: None,
            end: end.clone(),
        };
        lock(&self.live).insert(me, live);
        let _leaving = Leaving(self.clone(), me);
        // It may have been removed between the check and the line above.
        let Some(device) = self.device(device.id) else {
            return line.tell(&Down::Removed).await;
        };
        self.host.seen(device.id);
        let welcome = Down::Welcome {
            role: device.role,
            pc: self.host.pc_name(),
            push_key: keys.push.public(),
            features: FEATURES,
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
                    match line.read(message?.ok_or("left")?)? {
                        None | Some(Up::Hello) => {}
                        Some(Up::Ping) => line.tell(&Down::Pong).await?,
                        Some(Up::Unknown { id }) => {
                            let value = "That request is not valid.".into();
                            line.tell(&Down::Answer { id, ok: false, value }).await?;
                        }
                        Some(Up::Ask { id, request }) => {
                            self.ask(me, device.id, id, request, &out, &turns);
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
        device: i64,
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
        let Some(who) = self.device(device) else {
            return;
        };
        if who.role < request.needs() {
            return refuse("This phone does not have permission for that.");
        }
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
        let doing = self.host.run(who, request);
        let out = out.clone();
        // On its own: a phone that leaves does not cut a backup in half.
        tokio::spawn(async move {
            let result = doing.await;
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
        let (decide, decided) = oneshot::channel();
        let asking = Asking {
            id: self.next.fetch_add(1, SeqCst),
            name: name.clone(),
            number: line.session.number().to_string(),
        };
        let asked = Asked(self.clone(), asking.id);
        lock(&self.waiting).insert(asking.id, (asking, decide));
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
        let Some(role) = role else {
            line.tell(&Down::Refused).await?;
            return Err("refused".into());
        };
        let device = self.host.add(name, key.clone(), role)?;
        lock(&self.devices).insert(key, device.clone());
        Ok(device)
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
