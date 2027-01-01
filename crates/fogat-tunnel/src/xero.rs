//! Public addresses under xero.lol, Fogat's own network. The PC keeps one
//! connection to the nearest server, which sends it the players of its names.
//!
//! There is no account: the PC makes a key the first time, keeps it in the
//! system's secure storage and signs with it. The key is never sent or logged.

use crate::browser::{Door, Page};
use crate::{fail, KeyStore, SystemKeyStore, TunnelError};
use bytes::Bytes;
use fogat_protocol::frames::{self, Joiner};
use fogat_protocol::invite::Invitation;
use fogat_protocol::keys::{self, Key};
use fogat_protocol::messages::{self, FromEdge, MapReply, Open, Refusal, Reply, ToEdge};
use fogat_protocol::ports::{self, Opening, Port};
use fogat_protocol::{names, sdp, stun};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicU16, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::{watch, Notify, Semaphore};

const BASE: &str = "https://auth.xero.lol";
const KEY_NAME: &str = "xero-device";
/// Renews the pass this long before it ends.
const EARLY: u64 = 15 * 60;
const FLOW_IDLE: Duration = Duration::from_secs(60);
const FLOWS: usize = 2000;
/// Time to say yes in the browser.
const BROWSER: Duration = Duration::from_secs(5 * 60);

type Failure = Box<dyn std::error::Error + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Name {
    pub name: String,
    pub region: String,
    /// Where it is in use, as far as is known.
    #[serde(default)]
    pub holder: Option<Holder>,
}

/// The device whose server has a name, among those of the account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holder {
    /// It is this one.
    pub here: bool,
    pub device: String,
    pub server: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Region {
    pub id: String,
    pub city: String,
    pub host: String,
    pub port: u16,
}

/// The optional account that keeps the names when a PC is lost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub username: String,
    pub devices: Vec<Device>,
    /// Recovery codes not used yet.
    pub codes: u32,
    /// The name of the Discord it is linked to.
    #[serde(default)]
    pub discord: Option<String>,
    /// An account made with Discord may have none.
    #[serde(default = "yes", rename(serialize = "hasPassword"))]
    pub has_password: bool,
    /// Other devices asking to come in.
    pub waiting: Vec<Waiting>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub label: String,
    pub added: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Waiting {
    pub id: String,
    pub label: String,
    /// Shown on both screens, to know it is the right one.
    pub number: String,
}

/// What the person asks of their account. It has no `Debug`: it carries passwords.
#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AccountRequest {
    Register {
        username: String,
        password: String,
    },
    Login {
        username: String,
        password: String,
    },
    Recover {
        username: String,
        password: String,
        code: String,
    },
    /// Asks the account's other devices to approve this one.
    Ask {
        username: String,
        password: String,
    },
    Password {
        password: String,
        new_password: String,
    },
    Codes {
        password: String,
    },
    Delete {
        password: String,
    },
    DiscordUnlink {
        password: String,
    },
    Decide {
        id: String,
        approve: bool,
    },
    Unlink {
        device: String,
    },
}

/// What is done after confirming with Discord, in place of the password.
/// It has no `Debug` either.
#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum DiscordRequest {
    Enter,
    /// After `Enter` with a Discord that has no account yet.
    Register {
        username: String,
    },
    Link {
        password: String,
    },
    Unlink,
    Password {
        new_password: String,
    },
    Codes,
    Delete,
}

#[derive(Clone, Default, Serialize)]
pub struct AccountReply {
    /// Recovery codes, which are only shown this once.
    pub codes: Vec<String>,
    /// To compare with the device that approves.
    pub number: Option<String>,
    /// A username for whoever has no account with that Discord.
    pub suggestion: Option<String>,
    pub overview: Overview,
}

/// It has no `Debug`: whoever has it is that person.
#[derive(Serialize, Deserialize)]
pub struct GuestSession {
    pub session: String,
    pub person: String,
    pub name: String,
}

/// The page of the guests, which is the only one their service answers to.
const PANEL: &str = "https://app.xero.lol";
const GUEST_REQUESTS: [&str; 6] = ["invitations", "answer", "badge", "leave", "offer", "take"];

#[derive(Debug, Clone, Deserialize)]
struct Known {
    pass: String,
    expires: u64,
    names: Vec<Name>,
    regions: Vec<Region>,
    account: Option<Account>,
    #[serde(default)]
    ports: Vec<Port>,
    #[serde(default)]
    discord: bool,
    #[serde(default = "least")]
    limit: usize,
}

fn least() -> usize {
    names::PER_DEVICE
}

/// What this PC has, for the interface.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub names: Vec<Name>,
    pub regions: Vec<Region>,
    pub limit: usize,
    /// Ports of their own that the names have.
    pub ports: Vec<Port>,
    pub account: Option<Account>,
    /// Whether the service can sign in with Discord.
    pub discord: bool,
    /// This PC in `account.devices`.
    pub device: String,
}

/// Where players of a name go on this PC.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Target {
    pub java: Option<u16>,
    pub bedrock: Option<u16>,
    pub blocked: Vec<IpAddr>,
    /// Where its web map answers.
    pub map: Option<u16>,
    pub ports: Vec<Forward>,
}

/// One of the name's own ports and where it leads in this PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Forward {
    pub public: u16,
    pub local: u16,
    pub tcp: bool,
    pub udp: bool,
}

pub struct XeroTunnel {
    inner: Arc<Inner>,
}

/// Says what to share of the server that has a name, if it is shared.
type Inviter = Arc<dyn Fn(&str) -> Option<Invitation> + Send + Sync>;
type Pictures = Arc<dyn Fn(&str, &str) -> Option<Vec<u8>> + Send + Sync>;

struct Inner {
    base: String,
    store: Arc<dyn KeyStore>,
    key: tokio::sync::Mutex<Option<Arc<Key>>>,
    http: reqwest::Client,
    /// For the web maps of this PC.
    local: reqwest::Client,
    /// Only for tests, where there is no real certificate.
    root: Option<Vec<u8>>,
    known: Mutex<Option<Known>>,
    targets: watch::Sender<HashMap<String, Target>>,
    inviter: Mutex<Option<Inviter>>,
    pictures: Mutex<Option<Pictures>>,
    online: Mutex<HashSet<String>>,
    running: Mutex<HashSet<String>>,
    last_error: Mutex<Option<String>>,
    /// Of a Discord that still has to choose a username.
    ticket: Mutex<Option<String>>,
    cancel: Notify,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[allow(deprecated)] // ring has no post-quantum exchange, but builds without a C toolchain
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

impl Default for XeroTunnel {
    fn default() -> Self {
        Self::new(BASE, Arc::new(SystemKeyStore(KEY_NAME)), None)
    }
}

impl XeroTunnel {
    pub fn new(base: &str, store: Arc<dyn KeyStore>, root: Option<Vec<u8>>) -> Self {
        let http = reqwest::Client::builder()
            .user_agent(concat!("fogat/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(15))
            .https_only(base.starts_with("https://"))
            .build()
            .unwrap_or_default();
        let local = reqwest::Client::builder()
            .no_proxy()
            // Compressed files travel as they are
            .no_gzip()
            .no_brotli()
            .no_deflate()
            .no_zstd()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(120))
            .build()
            .unwrap_or_default();
        Self {
            inner: Arc::new(Inner {
                base: base.to_string(),
                store,
                key: Default::default(),
                http,
                local,
                root,
                known: Default::default(),
                targets: watch::Sender::new(HashMap::new()),
                inviter: Default::default(),
                pictures: Default::default(),
                online: Default::default(),
                running: Default::default(),
                last_error: Default::default(),
                ticket: Default::default(),
                cancel: Default::default(),
            }),
        }
    }

    /// Who to ask when somebody opens an invitation.
    pub fn invite_with(
        &self,
        inviter: impl Fn(&str) -> Option<Invitation> + Send + Sync + 'static,
    ) {
        *lock(&self.inner.inviter) = Some(Arc::new(inviter));
    }

    /// Who has the pictures of those invitations: the name and which one.
    pub fn pictures_with(
        &self,
        pictures: impl Fn(&str, &str) -> Option<Vec<u8>> + Send + Sync + 'static,
    ) {
        *lock(&self.inner.pictures) = Some(Arc::new(pictures));
    }

    /// The PC's names and the places to choose from.
    pub async fn overview(&self) -> Result<Overview, TunnelError> {
        self.inner
            .ask(reqwest::Method::POST, "/v1/pass", None)
            .await?;
        self.overview_now().await
    }

    /// Takes a name, or moves a server from `instead_of` to it.
    pub async fn claim(
        &self,
        name: &str,
        region: &str,
        instead_of: Option<&str>,
    ) -> Result<String, TunnelError> {
        let name = names::tidy(name);
        names::check(&name).map_err(|p| fail(name_text(p)))?;
        let body = serde_json::json!({ "name": name, "region": region, "instead_of": instead_of });
        self.inner
            .ask(reqwest::Method::POST, "/v1/names", Some(body))
            .await?;
        if let Some(old) = instead_of.filter(|o| *o != name) {
            self.stop(old);
        }
        Ok(name)
    }

    pub async fn release(&self, name: &str) -> Result<(), TunnelError> {
        self.stop(name);
        let body = serde_json::json!({ "name": name });
        self.inner
            .ask(reqwest::Method::DELETE, "/v1/names", Some(body))
            .await
            .map(|_| ())
    }

    /// Takes a port of the Internet for `name`, always the same from then on.
    pub async fn add_port(&self, name: &str) -> Result<u16, TunnelError> {
        let body = serde_json::json!({ "name": name });
        let answer = self
            .inner
            .ask(reqwest::Method::POST, "/v1/ports", Some(body))
            .await?;
        let port = answer["port"].as_u64().and_then(|p| u16::try_from(p).ok());
        port.filter(|p| ports::RANGE.contains(p))
            .ok_or_else(|| fail(UNREACHABLE))
    }

    pub async fn remove_port(&self, port: u16) -> Result<(), TunnelError> {
        let body = serde_json::json!({ "port": port });
        self.inner
            .ask(reqwest::Method::DELETE, "/v1/ports", Some(body))
            .await
            .map(|_| ())
    }

    /// Takes a comment about Fogat to who makes it. Without this PC's key: it
    /// does not say which one it comes from.
    pub async fn comment(
        &self,
        kind: &str,
        text: &str,
        version: &str,
        system: &str,
        language: &str,
        files: Vec<(String, Vec<u8>)>,
    ) -> Result<(), TunnelError> {
        let body = serde_json::json!({
            "kind": kind, "text": text, "version": version, "system": system, "language": language,
        })
        .to_string();
        let address = format!("{}/v1/feedback", self.inner.base);
        let request = if files.is_empty() {
            self.inner.http.post(address).body(body)
        } else {
            use reqwest::multipart::{Form, Part};
            let form = files
                .into_iter()
                .fold(Form::new().text("comment", body), |form, (name, bytes)| {
                    form.part("file", Part::bytes(bytes).file_name(name))
                });
            self.inner
                .http
                .post(address + "/files")
                .multipart(form)
                .timeout(Duration::from_secs(180))
        };
        let answer = request.send().await.map_err(|_| fail(UNREACHABLE))?;
        match answer.status().as_u16() {
            200..=299 => Ok(()),
            429 => Err(fail("Too many attempts. Wait a while and try again.")),
            _ => Err(fail(
                "Fogat's servers could not complete the request. Try again later.",
            )),
        }
    }

    /// Takes invitations to people, and says how they are.
    pub async fn guests(
        &self,
        what: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, TunnelError> {
        let path = format!("/v1/guests/{what}");
        self.inner
            .ask(reqwest::Method::POST, &path, Some(body))
            .await
    }

    pub async fn account(&self, request: AccountRequest) -> Result<AccountReply, TunnelError> {
        use serde_json::json;
        use AccountRequest as R;
        let label = label();
        let (what, body) = match request {
            R::Register { username, password } => (
                "register",
                json!({ "username": username, "password": password, "label": label }),
            ),
            R::Login { username, password } => (
                "login",
                json!({ "username": username, "password": password, "label": label }),
            ),
            R::Recover {
                username,
                password,
                code,
            } => (
                "recover",
                json!({ "username": username, "password": password, "code": code, "label": label }),
            ),
            R::Ask { username, password } => (
                "ask",
                json!({ "username": username, "password": password, "label": label }),
            ),
            R::Password {
                password,
                new_password,
            } => (
                "password",
                json!({ "password": password, "new_password": new_password }),
            ),
            R::Codes { password } => ("codes", json!({ "password": password })),
            R::Delete { password } => ("delete", json!({ "password": password })),
            R::DiscordUnlink { password } => ("discord-unlink", json!({ "password": password })),
            R::Decide { id, approve } => ("decide", json!({ "id": id, "approve": approve })),
            R::Unlink { device } => ("unlink", json!({ "device": device })),
        };
        self.act(what, body).await
    }

    /// Signs in with Discord, or uses it instead of the password. `open` shows
    /// the person an address in their browser. `None` when it was cancelled.
    pub async fn discord(
        &self,
        request: DiscordRequest,
        page: Page,
        open: impl FnOnce(&str) -> Result<(), TunnelError>,
    ) -> Result<Option<AccountReply>, TunnelError> {
        use serde_json::json;
        use DiscordRequest as R;
        let label = label();
        if let R::Register { username } = request {
            let ticket = lock(&self.inner.ticket).clone().unwrap_or_default();
            let body = json!({ "ticket": ticket, "username": username, "label": label });
            let reply = self.act("discord-enter", body).await?;
            *lock(&self.inner.ticket) = None;
            return Ok(Some(reply));
        }
        let Some(ticket) = self.confirm(page, open).await? else {
            return Ok(None);
        };
        let reply = match request {
            R::Enter | R::Register { .. } => {
                let body = json!({ "ticket": ticket, "label": label });
                let reply = self.act("discord-enter", body).await?;
                // The same one makes the account once there is a username
                *lock(&self.inner.ticket) = reply.suggestion.is_some().then_some(ticket);
                reply
            }
            R::Link { password } => {
                self.act(
                    "discord-link",
                    json!({ "ticket": ticket, "password": password }),
                )
                .await?
            }
            R::Unlink => {
                self.act("discord-unlink", json!({ "ticket": ticket }))
                    .await?
            }
            R::Password { new_password } => {
                self.act(
                    "password",
                    json!({ "ticket": ticket, "new_password": new_password }),
                )
                .await?
            }
            R::Codes => self.act("codes", json!({ "ticket": ticket })).await?,
            R::Delete => self.act("delete", json!({ "ticket": ticket })).await?,
        };
        Ok(Some(reply))
    }

    /// With the account of this device, a session to see what other people share
    /// with its Discord. The same that their page opens by itself.
    pub async fn guest_session(&self) -> Result<GuestSession, TunnelError> {
        let path = "/v1/guests/session";
        let body = Some(serde_json::json!({}));
        let answer = self.inner.ask(reqwest::Method::POST, path, body).await?;
        serde_json::from_value(answer).map_err(|_| fail(UNREACHABLE))
    }

    /// What the page of the guests asks, from the app: its number and its answer.
    pub async fn as_guest(
        &self,
        what: &str,
        body: &serde_json::Value,
        token: &str,
    ) -> Result<(u16, serde_json::Value), TunnelError> {
        if !GUEST_REQUESTS.contains(&what) {
            return Err(fail(UNREACHABLE));
        }
        let answer = self
            .inner
            .http
            .post(format!("{}/v1/web/{what}", self.inner.base))
            .header("origin", PANEL)
            .header("content-type", "application/json")
            .bearer_auth(token)
            .body(body.to_string())
            .send()
            .await
            .map_err(|_| fail(UNREACHABLE))?;
        let status = answer.status().as_u16();
        let body = answer.bytes().await.map_err(|_| fail(UNREACHABLE))?;
        Ok((status, serde_json::from_slice(&body).unwrap_or_default()))
    }

    /// Goes to the browser and comes back with a ticket for this PC.
    async fn confirm(
        &self,
        page: Page,
        open: impl FnOnce(&str) -> Result<(), TunnelError>,
    ) -> Result<Option<String>, TunnelError> {
        // Only one at a time: the previous one gives up
        self.cancel_discord();
        let cancelled = self.inner.cancel.notified();
        let door = Door::open().await?;
        let body = serde_json::json!({ "port": door.port, "path": door.path });
        let answer = self
            .inner
            .ask(reqwest::Method::POST, "/v1/account/discord", Some(body))
            .await?;
        let url = answer["url"].as_str().unwrap_or_default();
        // A test server is the only one without https
        let real = self.inner.base.starts_with("https://");
        if real && !url.starts_with("https://discord.com/oauth2/authorize?") {
            return Err(fail(UNREACHABLE));
        }
        open(url)?;
        tokio::select! {
            () = cancelled => Ok(None),
            () = tokio::time::sleep(BROWSER) => Err(fail("Discord was not confirmed in time. Try again.")),
            ticket = door.wait(page) => match ticket {
                Some(ticket) => Ok(Some(ticket)),
                None => Err(fail("Discord did not confirm it. Try again.")),
            },
        }
    }

    pub fn cancel_discord(&self) {
        self.inner.cancel.notify_waiters();
    }

    async fn act(&self, what: &str, body: serde_json::Value) -> Result<AccountReply, TunnelError> {
        let answer = self
            .inner
            .ask(
                reqwest::Method::POST,
                &format!("/v1/account/{what}"),
                Some(body),
            )
            .await?;
        // The names of this PC may be others now
        self.inner.targets.send_modify(|_| {});
        Ok(AccountReply {
            codes: serde_json::from_value(answer["codes"].clone()).unwrap_or_default(),
            number: answer["number"].as_str().map(str::to_string),
            suggestion: answer["suggestion"].as_str().map(str::to_string),
            overview: self.overview_now().await?,
        })
    }

    /// Says which server of this device has each name, `have`, and takes one
    /// from wherever it was. Returns those that are now on another device.
    pub async fn hold(
        &self,
        have: &BTreeMap<String, String>,
        take: Option<&str>,
    ) -> Result<Vec<String>, TunnelError> {
        let body = serde_json::json!({ "label": label(), "have": have, "take": take });
        self.inner
            .ask(reqwest::Method::POST, "/v1/holders", Some(body))
            .await?;
        let away = |name: &&String| self.held_away(name);
        Ok(have.keys().filter(away).cloned().collect())
    }

    /// Whether another device has it, as far as is known.
    pub fn held_away(&self, name: &str) -> bool {
        let known = lock(&self.inner.known);
        let all = known.as_ref().map_or(&[][..], |a| &a.names);
        let holder = all
            .iter()
            .find(|n| n.name == name)
            .and_then(|n| n.holder.as_ref());
        holder.is_some_and(|holder| !holder.here)
    }

    async fn overview_now(&self) -> Result<Overview, TunnelError> {
        let device = self.inner.key().await?.public();
        Ok(self.inner.overview(device))
    }

    /// Where the players of `name` are being sent, if they are.
    pub fn target(&self, name: &str) -> Option<Target> {
        self.inner.target(name)
    }

    pub fn serving(&self) -> Vec<String> {
        self.inner.targets.borrow().keys().cloned().collect()
    }

    /// Lets the players of `name` in. Connects this PC if it was not connected.
    pub async fn serve(&self, name: &str, target: Target) -> Result<(), TunnelError> {
        self.inner.fresh().await?;
        let region = self.inner.region_of(name).ok_or_else(|| {
            fail("This address no longer belongs to this PC. Choose another one.")
        })?;
        self.inner.targets.send_modify(|t| {
            t.insert(name.to_string(), target);
        });
        if lock(&self.inner.running).insert(region.id.clone()) {
            tokio::spawn(keep_connected(self.inner.clone(), region));
        }
        Ok(())
    }

    pub fn stop(&self, name: &str) {
        self.inner
            .targets
            .send_if_modified(|t| t.remove(name).is_some());
    }

    /// Whether players can reach `name` right now.
    pub fn is_online(&self, name: &str) -> bool {
        let region = self.inner.region_of(name);
        self.inner.targets.borrow().contains_key(name)
            && region.is_some_and(|r| lock(&self.inner.online).contains(&r.id))
    }

    /// Why the last attempt to connect failed.
    pub fn last_error(&self) -> Option<String> {
        lock(&self.inner.last_error).clone()
    }

    /// Orders the places by how fast they answer this PC. Unreachable ones are left out.
    pub async fn measure(regions: &[Region]) -> Vec<(String, u32)> {
        let mut tasks = tokio::task::JoinSet::new();
        for r in regions.iter().cloned() {
            tasks.spawn(async move {
                let mut best = None;
                for _ in 0..3 {
                    let at = Instant::now();
                    let dial = TcpStream::connect((r.host.as_str(), 25565));
                    if let Ok(Ok(_)) = tokio::time::timeout(Duration::from_secs(2), dial).await {
                        let took = at.elapsed().as_millis() as u32;
                        best = Some(best.map_or(took, |b: u32| b.min(took)));
                    }
                }
                best.map(|ms| (r.id, ms))
            });
        }
        let mut all: Vec<_> = tasks.join_all().await.into_iter().flatten().collect();
        all.sort_by_key(|r| r.1);
        all
    }
}

/// How this PC is called among the account's devices.
fn label() -> &'static str {
    match std::env::consts::OS {
        "macos" => "macOS",
        "windows" => "Windows",
        "android" => "Android",
        _ => "Linux",
    }
}

fn name_text(p: names::Problem) -> &'static str {
    match p {
        names::Problem::Length => "The address must have between 3 and 24 characters.",
        names::Problem::Characters => "Use only letters without accents, numbers and hyphens.",
        names::Problem::Reserved => "That address is reserved. Try another one.",
    }
}

const UNREACHABLE: &str = "Fogat's servers cannot be reached. Check your connection.";

impl Inner {
    async fn key(&self) -> Result<Arc<Key>, TunnelError> {
        let mut kept = self.key.lock().await;
        if let Some(k) = kept.as_ref() {
            return Ok(k.clone());
        }
        let store = Arc::clone(&self.store);
        let text = tokio::task::spawn_blocking(move || match store.load()? {
            Some(text) => Ok(text),
            None => {
                let text = Key::generate()
                    .ok_or_else(|| fail("The key of this PC could not be created."))?;
                store.save(&text)?;
                Ok(text)
            }
        })
        .await
        .map_err(|e| fail(e.to_string()))??;
        let key = Key::from_text(&text).ok_or_else(|| fail("The key of this PC is damaged."))?;
        Ok(kept.insert(Arc::new(key)).clone())
    }

    /// Makes a signed request. Every good answer renews the pass.
    async fn ask(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<serde_json::Value, TunnelError> {
        let key = self.key().await?;
        let body = body.map(|b| b.to_string()).unwrap_or_default();
        let time = keys::now();
        let text = keys::request_text(method.as_str(), path, time, body.as_bytes());
        let answer = self
            .http
            .request(method, format!("{}{path}", self.base))
            .header("x-fogat-device", key.public())
            .header("x-fogat-time", time)
            .header("x-fogat-signature", key.sign(&text))
            .body(body)
            .send()
            .await
            .map_err(|_| fail(UNREACHABLE))?;
        let good = answer.status().is_success();
        let body = answer.bytes().await.map_err(|_| fail(UNREACHABLE))?;
        if good {
            let known = serde_json::from_slice(&body).map_err(|_| fail(UNREACHABLE))?;
            *lock(&self.known) = Some(known);
            return serde_json::from_slice(&body).map_err(|_| fail(UNREACHABLE));
        }
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
        Err(fail(match v["error"].as_str().unwrap_or("") {
            "length" => name_text(names::Problem::Length),
            "characters" => name_text(names::Problem::Characters),
            "reserved" => name_text(names::Problem::Reserved),
            "taken" => "That address is already taken. Try another one.",
            "limit" if lock(&self.known).as_ref().is_some_and(|a| a.account.is_some()) => {
                "You already have 6 public addresses. Remove one first."
            }
            "limit" => "You already have 3 public addresses. Remove one first.",
            "user" => "That username is already taken. Try another one.",
            "user-length" => "The username must have between 3 and 24 characters.",
            "user-characters" => "Use only letters without accents, numbers and hyphens.",
            "password" => "Choose a password of at least 10 characters that is not easy to guess and does not contain your username.",
            "credentials" => "The username, password or code is not correct.",
            "current" => "That is not your current password.",
            "linked" => "This PC is already in an account. Sign out first.",
            "merge" => "Together with this PC's addresses the account would have more than 6. Remove some first.",
            "devices" => "The account already has 10 devices. Remove one first.",
            "ticket" => "The Discord confirmation is no longer valid. Try again.",
            "discord-off" => "Discord is not available right now. Try again later.",
            "discord-taken" => "That Discord is linked to another account, or this account already has a different one.",
            "discord-only" => "Create a password before unlinking Discord: it is how you sign in.",
            "discord-other" => "That is not the Discord linked to this account.",
            "discord-needed" => "To give access to other people, sign in to your account and link your Discord first.",
            "yourself" => "That is your own Discord ID. To control this PC yourself, add your phone in Settings.",
            "guests" => "There are too many invitations. Remove one first.",
            "ports" => "This server already has 3 additional ports. Remove one first.",
            "no-ports" => "There are no free ports right now. Try again later.",
            "missing" => "This address no longer belongs to this PC. Choose another one.",
            "slow" => "Too many attempts. Wait a while and try again.",
            "clock" => "The clock of this PC is wrong. Set the right time and try again.",
            "region" => "That location is not available. Choose another one.",
            _ => "Fogat's servers could not complete the request. Try again later.",
        }))
    }

    /// Makes sure there is a pass with some life left.
    async fn fresh(&self) -> Result<(), TunnelError> {
        let until = lock(&self.known).as_ref().map_or(0, |a| a.expires);
        if until > keys::now() + EARLY {
            return Ok(());
        }
        self.ask(reqwest::Method::POST, "/v1/pass", None)
            .await
            .map(|_| ())
    }

    fn overview(&self, device: String) -> Overview {
        lock(&self.known)
            .as_ref()
            .map_or_else(Overview::default, |a| Overview {
                names: a.names.clone(),
                regions: a.regions.clone(),
                limit: a.limit,
                ports: a.ports.clone(),
                account: a.account.clone(),
                discord: a.discord,
                device,
            })
    }

    fn region_of(&self, name: &str) -> Option<Region> {
        let account = lock(&self.known);
        let a = account.as_ref()?;
        let region = &a.names.iter().find(|n| n.name == name)?.region;
        a.regions.iter().find(|r| r.id == *region).cloned()
    }

    fn pass(&self) -> String {
        lock(&self.known)
            .as_ref()
            .map(|a| a.pass.clone())
            .unwrap_or_default()
    }

    /// The names of a region whose servers are running.
    fn active(&self, region: &str) -> Vec<String> {
        let running: Vec<String> = self.targets.borrow().keys().cloned().collect();
        let here = |n: &String| self.region_of(n).is_some_and(|r| r.id == region);
        running.into_iter().filter(here).collect()
    }

    fn target(&self, name: &str) -> Option<Target> {
        self.targets.borrow().get(name).cloned()
    }

    /// Where one of the additional ports leads, if a running server has it.
    fn forward(&self, public: u16) -> Option<(Forward, Vec<IpAddr>)> {
        self.targets.borrow().values().find_map(|t| {
            let f = t.ports.iter().find(|f| f.public == public)?;
            Some((*f, t.blocked.clone()))
        })
    }

    /// What some running servers have to show besides the game.
    fn extras(&self, names: &[String]) -> (Vec<String>, Vec<Opening>) {
        let targets = self.targets.borrow();
        let all = || names.iter().filter_map(|n| Some((n, targets.get(n)?)));
        let maps = all().filter(|(_, t)| t.map.is_some());
        let open = all().flat_map(|(_, t)| &t.ports).map(|f| Opening {
            port: f.public,
            tcp: f.tcp,
            udp: f.udp,
        });
        (maps.map(|(n, _)| n.clone()).collect(), open.collect())
    }
}

/// Lives while some server of the region is running.
async fn keep_connected(inner: Arc<Inner>, region: Region) {
    let mut wait = Duration::from_secs(1);
    loop {
        {
            // Checked and left under the same lock, so `serve` never misses it
            let mut running = lock(&inner.running);
            if inner.active(&region.id).is_empty() {
                running.remove(&region.id);
                return;
            }
        }
        let started = Instant::now();
        let end = connection(&inner, &region).await;
        lock(&inner.online).remove(&region.id);
        if let Err(e) = end {
            *lock(&inner.last_error) = Some(e.to_string());
            if started.elapsed() > Duration::from_secs(30) {
                wait = Duration::from_secs(1);
            }
            tokio::time::sleep(wait).await;
            wait = (wait * 2).min(Duration::from_secs(30));
        }
    }
}

async fn dial(
    inner: &Inner,
    region: &Region,
) -> Result<(quinn::Endpoint, quinn::Connection), Failure> {
    let mut roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    if let Some(extra) = &inner.root {
        roots.add(extra.clone().into())?;
    }
    let mut tls = rustls::ClientConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_root_certificates(roots)
        .with_no_client_auth();
    tls.alpn_protocols = vec![b"fogat-edge".to_vec()];
    let mut config = quinn::ClientConfig::new(Arc::new(
        quinn::crypto::rustls::QuicClientConfig::try_from(tls)?,
    ));
    let mut t = quinn::TransportConfig::default();
    t.keep_alive_interval(Some(Duration::from_secs(5)));
    // A busy PC can go quiet for a while; leaving sends everyone away.
    t.max_idle_timeout(Some(Duration::from_secs(30).try_into()?));
    // Measured with the upload full: the usual control fills the router's queue
    // and everyone's ping goes up; BBR does not, and copes better with losses.
    t.congestion_controller_factory(Arc::new(quinn::congestion::BbrConfig::default()));
    t.stream_receive_window((256u32 * 1024).into());
    t.send_window(1024 * 1024);
    t.max_concurrent_bidi_streams(500u32.into());
    t.max_concurrent_uni_streams(0u8.into());
    t.datagram_send_buffer_size(512 * 1024);
    config.transport_config(Arc::new(t));
    let mut found = tokio::net::lookup_host((region.host.as_str(), region.port)).await?;
    let to = found.find(SocketAddr::is_ipv4).ok_or(UNREACHABLE)?;
    let mut endpoint = quinn::Endpoint::client((Ipv4Addr::UNSPECIFIED, 0).into())?;
    endpoint.set_default_client_config(config);
    let connection =
        tokio::time::timeout(Duration::from_secs(10), endpoint.connect(to, &region.host)?)
            .await??;
    Ok((endpoint, connection))
}

async fn connection(inner: &Arc<Inner>, region: &Region) -> Result<(), Failure> {
    inner.fresh().await?;
    let (_endpoint, c) = dial(inner, region).await?;
    let (mut to, mut from) = c.open_bi().await?;
    let mut tie = [0; 32];
    c.export_keying_material(&mut tie, keys::EXPORTER, b"")
        .map_err(|_| UNREACHABLE)?;
    let proof = inner.key().await?.sign(&keys::connection_text(&tie));
    messages::write(
        &mut to,
        &ToEdge::Hello {
            version: messages::VERSION,
            pass: inner.pass(),
            proof,
        },
    )
    .await?;
    let answer = tokio::time::timeout(Duration::from_secs(10), messages::read(&mut from)).await??;
    match answer {
        FromEdge::Welcome => {}
        FromEdge::Refused {
            reason: Refusal::Version,
        } => return Err("Update Fogat to use its addresses.".into()),
        FromEdge::Refused {
            reason: Refusal::Pass,
        } => {
            *lock(&inner.known) = None; // the next attempt asks for a new one
            return Err(UNREACHABLE.into());
        }
    }

    let sessions: Arc<Mutex<HashMap<String, (SocketAddr, Instant)>>> = Default::default();
    let mut targets = inner.targets.subscribe();
    let control = async {
        loop {
            let active = inner.active(&region.id);
            let last = active.is_empty();
            messages::write(&mut to, &ToEdge::Renew { pass: inner.pass() }).await?;
            let (maps, ports) = inner.extras(&active);
            let active = ToEdge::Active {
                names: active,
                maps,
                ports,
            };
            messages::write(&mut to, &active).await?;
            if last {
                return Ok(());
            }
            lock(&inner.online).insert(region.id.clone());
            *lock(&inner.last_error) = None;
            loop {
                tokio::select! {
                    changed = targets.changed() => { changed?; break }
                    _ = tokio::time::sleep(Duration::from_secs(60)) => {
                        let left = lock(&inner.known).as_ref().map_or(0, |a| a.expires).saturating_sub(keys::now());
                        // Without network it keeps trying until the pass really ends
                        if left <= EARLY && inner.fresh().await.is_ok() { break }
                    }
                }
            }
        }
    };
    let streams = async {
        loop {
            let (to, from) = c.accept_bi().await?;
            let (inner, sessions) = (inner.clone(), sessions.clone());
            tokio::spawn(async move {
                let _ = visitor(&inner, &sessions, to, from).await;
            });
        }
    };
    let done: Result<(), Failure> = tokio::select! {
        r = control => r,
        r = streams => r,
        r = game_packets(inner, &c, &sessions) => r,
    };
    c.close(0u8.into(), b"");
    done
}

type Sessions = Mutex<HashMap<String, (SocketAddr, Instant)>>;

async fn visitor(
    inner: &Inner,
    sessions: &Sessions,
    mut to: quinn::SendStream,
    mut from: quinn::RecvStream,
) -> Result<(), Failure> {
    let welcome = |name: &str, player: Option<IpAddr>| {
        inner
            .target(name)
            .filter(|t| !player.is_some_and(|p| t.blocked.contains(&p.to_canonical())))
    };
    let (request, port, join) = match messages::read(&mut from).await? {
        Open::Java { name, player } => {
            let port = welcome(&name, Some(player))
                .and_then(|t| t.java)
                .ok_or("closed")?;
            return joined(port, to, from).await;
        }
        Open::Port { port, player } => {
            let (forward, blocked) = inner.forward(port).ok_or("closed")?;
            if !forward.tcp || blocked.contains(&player.to_canonical()) {
                return Err("closed".into());
            }
            return joined(forward.local, to, from).await;
        }
        Open::Map {
            name,
            path,
            gzip,
            etag,
        } => {
            let port = welcome(&name, None).and_then(|t| t.map).ok_or("closed")?;
            return map_file(&inner.local, port, &path, gzip, etag, to).await;
        }
        Open::Invite { name } => {
            welcome(&name, None).ok_or("closed")?;
            let inviter = lock(&inner.inviter).clone();
            let found = tokio::task::spawn_blocking(move || inviter.and_then(|ask| ask(&name)));
            let reply = match found.await?.and_then(Invitation::tidy) {
                Some(invitation) => Reply {
                    status: 200,
                    body: serde_json::to_string(&invitation)?,
                },
                None => Reply {
                    status: 404,
                    body: String::new(),
                },
            };
            messages::write(&mut to, &reply).await?;
            to.finish()?;
            let _ = to.stopped().await;
            return Ok(());
        }
        Open::InviteImage { name, image } => {
            welcome(&name, None).ok_or("closed")?;
            let pictures = lock(&inner.pictures).clone();
            let found =
                tokio::task::spawn_blocking(move || pictures.and_then(|ask| ask(&name, &image)));
            let found = found.await?;
            let reply = MapReply {
                status: if found.is_some() { 200 } else { 404 },
                length: found.as_ref().map(|bytes| bytes.len() as u64),
                ..MapReply::default()
            };
            messages::write(&mut to, &reply).await?;
            to.write_all(&found.unwrap_or_default()).await?;
            to.finish()?;
            let _ = to.stopped().await;
            return Ok(());
        }
        Open::BedrockStatus { name } => {
            let port = welcome(&name, None)
                .and_then(|t| t.bedrock)
                .ok_or("closed")?;
            let host = format!("{name}.{}", names::DOMAIN);
            (
                format!("GET /v1/join HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"),
                port,
                false,
            )
        }
        Open::BedrockJoin {
            name,
            player,
            id,
            offer,
        } => {
            let port = welcome(&name, Some(player))
                .and_then(|t| t.bedrock)
                .ok_or("closed")?;
            if id.is_empty()
                || !id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
            {
                return Err("bad id".into());
            }
            let head = format!(
                "POST /v1/join/{id} HTTP/1.1\r\nHost: {name}.{}\r\nX-Forwarded-For: {player}\r\n\
                 Content-Type: application/sdp\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                names::DOMAIN,
                offer.len()
            );
            (head + &offer, port, true)
        }
    };
    let reply =
        tokio::time::timeout(Duration::from_secs(12), local_request(port, &request)).await??;
    if join && reply.status == 200 {
        let ufrag = sdp::value(&reply.body, "a=ice-ufrag:")
            .ok_or("no session")?
            .to_string();
        let media = media_address(&sdp::hosts(&reply.body), port);
        let mut all = lock(sessions);
        all.retain(|_, s| s.1.elapsed() < Duration::from_secs(120));
        all.insert(ufrag, (media, Instant::now()));
    }
    messages::write(&mut to, &reply).await?;
    to.finish()?;
    let _ = to.stopped().await;
    Ok(())
}

/// Joins a visitor with a port of this PC until either leaves.
async fn joined(
    port: u16,
    mut to: quinn::SendStream,
    mut from: quinn::RecvStream,
) -> Result<(), Failure> {
    let mut server = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
    server.set_nodelay(true)?;
    let (mut r, mut w) = server.split();
    tokio::select! {
        r = tokio::io::copy(&mut from, &mut w) => { r?; }
        r = tokio::io::copy(&mut r, &mut to) => { r?; let _ = to.finish(); let _ = to.stopped().await; }
    }
    Ok(())
}

/// Reads a file of the server's web map, and nothing else: no form is ever
/// sent and no redirection followed.
async fn map_file(
    http: &reqwest::Client,
    port: u16,
    path: &str,
    gzip: bool,
    etag: Option<String>,
    mut to: quinn::SendStream,
) -> Result<(), Failure> {
    let mut url = reqwest::Url::parse(&format!("http://127.0.0.1:{port}/"))?;
    url.set_path(path);
    let mut request = http.get(url);
    if gzip {
        request = request.header("accept-encoding", "gzip");
    }
    if let Some(etag) = etag {
        request = request.header("if-none-match", etag);
    }
    let mut answer = request.send().await?;
    let get = |k: &str| Some(answer.headers().get(k)?.to_str().ok()?.to_string());
    let reply = MapReply {
        status: answer.status().as_u16(),
        length: answer.content_length(),
        gzip: get("content-encoding").as_deref() == Some("gzip"),
        etag: get("etag"),
    };
    messages::write(&mut to, &reply).await?;
    if reply.status == 200 {
        while let Some(part) = answer.chunk().await? {
            to.write_all(&part).await?;
        }
    }
    to.finish()?;
    let _ = to.stopped().await;
    Ok(())
}

async fn local_request(port: u16, request: &str) -> Result<Reply, Failure> {
    // To the server, everybody who comes through here is this PC, and
    // Soulshale drops the third request of the same address.
    static TURNS: Mutex<BTreeMap<u16, Arc<Semaphore>>> = Mutex::new(BTreeMap::new());
    let turns = lock(&TURNS)
        .entry(port)
        .or_insert_with(|| Arc::new(Semaphore::new(2)))
        .clone();
    let _turn = turns.acquire_owned().await?;
    let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
    s.write_all(request.as_bytes()).await?;
    let mut b = Vec::new();
    s.take(200 * 1024).read_to_end(&mut b).await?;
    let mut headers = [httparse::EMPTY_HEADER; 32];
    let mut r = httparse::Response::new(&mut headers);
    let httparse::Status::Complete(start) = r.parse(&b)? else {
        return Err("cut answer".into());
    };
    Ok(Reply {
        status: r.code.unwrap_or(502),
        body: String::from_utf8(b[start..].to_vec())?,
    })
}

struct Flow {
    socket: Arc<UdpSocket>,
    last: Instant,
    task: tokio::task::AbortHandle,
}

impl Drop for Flow {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Each player's path has its own local socket, so the server tells them apart.
async fn game_packets(
    inner: &Inner,
    c: &quinn::Connection,
    sessions: &Sessions,
) -> Result<(), Failure> {
    let mut parts = Joiner::default();
    let mut flows: HashMap<u32, Flow> = HashMap::new();
    let mut swept = Instant::now();
    loop {
        let Some((id, data)) = parts.add(c.read_datagram().await?) else {
            continue;
        };
        let own = (id & ports::FLOW != 0).then(|| ports::unmark(&data));
        let (data, port) = match own {
            None => (&data[..], None),
            Some(Some((port, data))) => (data, Some(port)),
            Some(None) => continue,
        };
        if swept.elapsed() > FLOW_IDLE {
            flows.retain(|_, f| f.last.elapsed() < FLOW_IDLE);
            swept = Instant::now();
        }
        if !flows.contains_key(&id) && flows.len() < FLOWS {
            let to = match port {
                Some(port) => inner
                    .forward(port)
                    .filter(|(f, _)| f.udp)
                    .map(|(f, _)| (Ipv4Addr::LOCALHOST, f.local).into()),
                None => stun::server_ufrag(data).and_then(|u| lock(sessions).get(u).map(|s| s.0)),
            };
            if let Some(to) = to {
                if let Ok(flow) = open_flow(c.clone(), id, to).await {
                    flows.insert(id, flow);
                }
            }
        }
        if let Some(f) = flows.get_mut(&id) {
            f.last = Instant::now();
            let _ = f.socket.send(data).await;
        }
    }
}

/// Where the server takes game packets. Mojang's own server only listens on
/// the network addresses it announces, never on `127.0.0.1`. An address that
/// is not of this PC is not followed.
fn media_address(announced: &[SocketAddr], port: u16) -> SocketAddr {
    let own = |a: &&SocketAddr| a.is_ipv4() && std::net::UdpSocket::bind((a.ip(), 0)).is_ok();
    announced.iter().find(own).copied().unwrap_or_else(|| {
        let port = announced.first().map_or(port, SocketAddr::port);
        (Ipv4Addr::LOCALHOST, port).into()
    })
}

async fn open_flow(c: quinn::Connection, id: u32, to: SocketAddr) -> std::io::Result<Flow> {
    let socket = Arc::new(UdpSocket::bind((to.ip(), 0)).await?);
    socket.connect(to).await?;
    let back = socket.clone();
    let task = tokio::spawn(async move {
        let count = AtomicU16::new(0);
        let mut b = vec![0; 2048];
        loop {
            match back.recv(&mut b).await {
                Ok(n) => {
                    let most = c.max_datagram_size().unwrap_or(1100);
                    let parts: Vec<Bytes> =
                        frames::split(id, count.fetch_add(1, Relaxed), &b[..n], most);
                    for p in parts {
                        if let Err(quinn::SendDatagramError::ConnectionLost(_)) = c.send_datagram(p)
                        {
                            return;
                        }
                    }
                }
                // The server closed its port for a moment
                Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
            }
        }
    });
    Ok(Flow {
        socket,
        last: Instant::now(),
        task: task.abort_handle(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_packets_stay_in_this_pc() {
        let at = |a: &str| a.parse::<SocketAddr>().unwrap();
        // 192.0.2.0/24 is for documentation: no PC has it.
        assert_eq!(
            media_address(&[at("192.0.2.7:19140")], 19132),
            at("127.0.0.1:19140")
        );
        assert_eq!(media_address(&[], 19132), at("127.0.0.1:19132"));
        assert_eq!(
            media_address(&[at("192.0.2.7:1"), at("127.0.0.1:19141")], 19132),
            at("127.0.0.1:19141")
        );
    }
}
