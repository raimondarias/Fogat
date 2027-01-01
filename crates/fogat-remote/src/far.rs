//! The other way around: this Fogat handles the servers of another device of
//! the same person, like a phone does with a PC. Who it lets in and what each
//! one may do is decided there, for every message.

use crate::line::{self, Piece};
use crate::messages::{Down, Grant, Request, Role, Up};
use crate::noise::{Calling, Key, Session};
use crate::pc::Failure;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use fogat_protocol::relay;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot, Notify};
use tokio::task::AbortHandle;
use tokio::time::{interval, timeout};

/// The longest message that is taken from the other device.
const MOST: usize = 4 << 20;
const PATIENCE: Duration = Duration::from_secs(20);
const PING: Duration = Duration::from_secs(15);
const SILENCE: Duration = Duration::from_secs(45);
/// Between two tries with a device that is not there, at most.
const LONGEST_WAIT: Duration = Duration::from_secs(30);
const LOST: &str = "The connection with that device was lost.";
const AWAY: &str = "That device is not connected.";

/// Where one of them is, and how to know that it is really that one.
#[derive(Clone, PartialEq, Eq)]
pub struct Place {
    pub id: i64,
    pub room: String,
    pub key: Key,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Connecting,
    /// The relay answers, but the device is not there.
    Away,
    NoNetwork,
    Online,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct State {
    pub phase: Phase,
    pub role: Role,
    /// What may be done in each server, if they are somebody else's.
    pub guest: Option<Vec<Grant>>,
    pub features: u32,
    /// As that device tells them. Empty until it does.
    pub servers: Value,
}

impl Default for State {
    fn default() -> Self {
        Self {
            phase: Phase::Connecting,
            role: Role::View,
            guest: None,
            features: 0,
            servers: Value::Array(Vec::new()),
        }
    }
}

/// What the rest of Fogat does with what arrives.
pub trait Heard: Send + Sync + 'static {
    fn changed(&self);
    fn console(&self, id: i64, server: i64, lines: Vec<Value>);
    /// It let this one in.
    fn welcome(&self, id: i64);
    /// It does not want this one any more. With a no, it is tried again.
    fn removed(&self, id: i64) -> bool;
    /// Without anyone in front of the screen there is no need to be connected.
    fn is_looking(&self) -> bool;
}

/// A conversation that already knows who is at the other side.
pub struct Talk {
    session: Session,
    say: mpsc::Sender<Piece>,
    hear: mpsc::Receiver<Option<Piece>>,
}

/// It could not begin because the relay has nobody in that room.
#[derive(Debug)]
struct NotThere;
impl std::fmt::Display for NotThere {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("not there")
    }
}
impl std::error::Error for NotThere {}

impl Talk {
    /// Through the relay of `site`. With the code of a QR, to pair.
    pub async fn dial(
        site: &str,
        mine: &Key,
        place: &Place,
        code: Option<&Key>,
        name: &str,
    ) -> Result<Self, Failure> {
        Self::greet(site, mine, place, code, name, &Up::Hello).await
    }

    /// The first time in somebody else's PC: the badge says who this is, and
    /// the link, if there is one, that they were invited.
    pub async fn enter(
        site: &str,
        mine: &Key,
        place: &Place,
        badge: String,
        link: Option<String>,
        name: &str,
    ) -> Result<Self, Failure> {
        let greeting = Up::Guest { badge, link };
        Self::greet(site, mine, place, None, name, &greeting).await
    }

    async fn greet(
        site: &str,
        mine: &Key,
        place: &Place,
        code: Option<&Key>,
        name: &str,
        greeting: &Up,
    ) -> Result<Self, Failure> {
        let (say, out) = mpsc::channel(64);
        let (to, hear) = mpsc::channel(256);
        let site = site.to_string();
        tokio::spawn(async move {
            // Whoever sends more than what is being read is left.
            let full = Notify::new();
            let talk = line::talk(&site, out, |piece| {
                if to.try_send(piece).is_err() {
                    full.notify_one();
                }
            });
            tokio::select! {
                _ = talk => {}
                _ = full.notified() => {}
            }
        });
        Self::begin(say, hear, mine, place, code, name, greeting).await
    }

    pub(crate) async fn begin(
        say: mpsc::Sender<Piece>,
        mut hear: mpsc::Receiver<Option<Piece>>,
        mine: &Key,
        place: &Place,
        code: Option<&Key>,
        name: &str,
        greeting: &Up,
    ) -> Result<Self, Failure> {
        let mut next = async || {
            timeout(PATIENCE, hear.recv())
                .await?
                .ok_or(Failure::from("left"))
        };
        if next().await?.is_some() {
            return Err("out of order".into());
        }
        say.send(Piece::Text(place.room.clone())).await?;
        match next().await? {
            Some(Piece::Text(text)) if text == relay::OPEN => {}
            _ => return Err(NotThere.into()),
        }
        let (calling, first) =
            Calling::start(mine, &place.key, &place.room, code, name).map_err(|_| "broken")?;
        say.send(Piece::Data(B64.encode(first))).await?;
        let Some(Piece::Data(answer)) = next().await? else {
            return Err("no answer".into());
        };
        let session = calling
            .finish(&B64.decode(answer)?)
            .map_err(|_| "not the one it should be")?;
        let mut talk = Self { session, say, hear };
        talk.tell(greeting).await?;
        Ok(talk)
    }

    /// Both screens show it while a new device waits to be let in.
    pub fn number(&self) -> &str {
        self.session.number()
    }

    pub async fn tell(&mut self, what: &Up) -> Result<(), Failure> {
        let text = serde_json::to_vec(what)?;
        for piece in self.session.seal(&text).map_err(|_| "broken")? {
            let piece = Piece::Data(B64.encode(piece));
            timeout(PATIENCE, self.say.send(piece)).await??;
        }
        Ok(())
    }

    /// The next whole message. One that this Fogat does not know is skipped.
    pub async fn next(&mut self) -> Result<Down, Failure> {
        loop {
            let piece = self.hear.recv().await.flatten().ok_or("left")?;
            let Piece::Data(data) = piece else {
                return Err("out of order".into());
            };
            let whole = self.session.open(&B64.decode(data)?, MOST);
            if let Some(text) = whole.map_err(|_| "broken")? {
                if let Ok(what) = serde_json::from_slice(&text) {
                    return Ok(what);
                }
            }
        }
    }
}

type Answer = oneshot::Sender<Result<Value, String>>;

struct One {
    place: Place,
    state: State,
    asks: Option<mpsc::Sender<(Request, Answer)>>,
    now: Arc<Notify>,
    task: Option<AbortHandle>,
}

struct Inner {
    heard: Arc<dyn Heard>,
    site: String,
    all: Mutex<HashMap<i64, One>>,
}

/// Every device this one handles.
#[derive(Clone)]
pub struct Far(Arc<Inner>);

enum End {
    Removed,
    Away,
    NoNetwork,
    Lost,
}

impl Far {
    pub fn new(heard: Arc<dyn Heard>, site: &str) -> Self {
        Self(Arc::new(Inner {
            heard,
            site: site.to_string(),
            all: Mutex::default(),
        }))
    }

    fn all(&self) -> MutexGuard<'_, HashMap<i64, One>> {
        self.0.all.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The devices from now on. The missing ones are left at once.
    pub fn set_places(&self, on: &Handle, mine: &Key, places: Vec<Place>) {
        let mut all = self.all();
        all.retain(|_, one| {
            let stays = places.contains(&one.place);
            if let (false, Some(task)) = (stays, &one.task) {
                task.abort();
            }
            stays
        });
        for place in places {
            if all.contains_key(&place.id) {
                continue;
            }
            let now = Arc::new(Notify::new());
            let task = on.spawn(self.clone().follow(place.clone(), *mine, now.clone()));
            let one = One {
                state: State::default(),
                asks: None,
                now,
                task: Some(task.abort_handle()),
                place,
            };
            all.insert(one.place.id, one);
        }
        drop(all);
        self.0.heard.changed();
    }

    pub fn state(&self, id: i64) -> Option<State> {
        self.all().get(&id).map(|one| one.state.clone())
    }

    /// Does not wait for the next try.
    pub fn nudge(&self) {
        for one in self.all().values() {
            one.now.notify_one();
        }
    }

    pub async fn ask(&self, id: i64, request: Request) -> Result<Value, String> {
        let asks = self.all().get(&id).and_then(|one| one.asks.clone());
        let (answer, answered) = oneshot::channel();
        let sent = asks.ok_or(AWAY)?.send((request, answer)).await;
        sent.map_err(|_| AWAY)?;
        answered.await.map_err(|_| LOST)?
    }

    fn change(&self, id: i64, change: impl FnOnce(&mut One)) {
        if let Some(one) = self.all().get_mut(&id) {
            change(one);
        }
        self.0.heard.changed();
    }

    async fn follow(self, place: Place, mine: Key, now: Arc<Notify>) {
        let mut wait = Duration::from_secs(1);
        loop {
            if self.0.heard.is_looking() {
                let end = match Talk::dial(&self.0.site, &mine, &place, None, "").await {
                    Ok(talk) => self.hold(&place, talk, &mut wait).await,
                    Err(err) if err.is::<NotThere>() => End::Away,
                    Err(_) => End::NoNetwork,
                };
                let phase = match end {
                    End::Removed if self.0.heard.removed(place.id) => return,
                    End::Away | End::Removed => Phase::Away,
                    End::NoNetwork => Phase::NoNetwork,
                    End::Lost => Phase::Connecting,
                };
                self.change(place.id, |one| {
                    one.asks = None;
                    one.state.phase = phase;
                });
            }
            let _ = timeout(wait, now.notified()).await;
            wait = (wait * 2).min(LONGEST_WAIT);
        }
    }

    /// Until one of the two leaves.
    async fn hold(&self, place: &Place, mut talk: Talk, wait: &mut Duration) -> End {
        let (asks, mut asked) = mpsc::channel::<(Request, Answer)>(16);
        let mut waiting: HashMap<u32, Answer> = HashMap::new();
        let mut next = 0u32;
        let mut ping = interval(PING);
        let mut heard = tokio::time::Instant::now();
        let servers = Up::Ask {
            id: next,
            request: Request::Servers,
        };
        loop {
            tokio::select! {
                what = talk.next() => {
                    heard = tokio::time::Instant::now();
                    let Ok(what) = what else { return End::Lost };
                    match what {
                        Down::Removed | Down::Refused => return End::Removed,
                        Down::Welcome { role, features, guest, .. } => {
                            *wait = Duration::from_secs(1);
                            self.0.heard.welcome(place.id);
                            self.change(place.id, |one| {
                                one.asks = Some(asks.clone());
                                one.state = State { phase: Phase::Online, role, features, guest, ..std::mem::take(&mut one.state) };
                            });
                            if talk.tell(&servers).await.is_err() { return End::Lost }
                        }
                        Down::Role { role } => self.change(place.id, |one| one.state.role = role),
                        Down::Servers { servers } | Down::Answer { id: 0, ok: true, value: servers } => {
                            if servers.is_array() {
                                self.change(place.id, |one| one.state.servers = servers);
                            }
                        }
                        Down::Answer { id, ok, value } => {
                            if let Some(answer) = waiting.remove(&id) {
                                let _ = answer.send(if ok { Ok(value) } else {
                                    Err(value.as_str().unwrap_or(LOST).to_string())
                                });
                            }
                        }
                        Down::Console { server, lines } => self.0.heard.console(place.id, server, lines),
                        Down::Access { guest } => self.change(place.id, |one| one.state.guest = Some(guest)),
                        Down::Waiting | Down::Pong | Down::Notice { .. } => {}
                    }
                }
                Some((request, answer)) = asked.recv() => {
                    // The zero is for the list of servers.
                    next = next.checked_add(1).unwrap_or(1);
                    if talk.tell(&Up::Ask { id: next, request }).await.is_err() { return End::Lost }
                    waiting.insert(next, answer);
                }
                _ = ping.tick() => {
                    let quiet = heard.elapsed() > SILENCE || !self.0.heard.is_looking();
                    if quiet || talk.tell(&Up::Ping).await.is_err() { return End::Lost }
                }
            }
        }
    }
}
