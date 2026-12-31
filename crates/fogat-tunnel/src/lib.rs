//! Public address for a Java server through playit.gg, so friends can join
//! without opening ports. Uses playit's official agent library inside Fogat:
//! there is nothing else to install.
//!
//! The agent key lives only in the system's secure storage. It is never
//! logged, returned to the interface or written to Fogat's database.

pub use fogat_protocol::{names, ports};

pub mod browser;
mod vault;
pub mod xero;

use playit_agent_core::network::origin_lookup::OriginLookup;
use playit_agent_core::network::tcp::tcp_settings::TcpSettings;
use playit_agent_core::network::udp::udp_settings::UdpSettings;
use playit_agent_core::playit_agent::{PlayitAgent, PlayitAgentSettings};
use playit_api_client::api::{
    AccountTunnelOfflineReason, AccountTunnelOriginCreate, AccountTunnelV1, AgentOrigin,
    AgentRunDataV1, AgentTunnelAttr, AgentTunnelConfig, ApiError, ApiErrorNoFail, ApiResponseError,
    AssignedAgentCreate, AuthError, ClaimAgentType, ClaimExchangeError, ClaimSetupError,
    ClaimSetupResponse, ConnectAddress, PortType, ReqClaimExchange, ReqClaimSetup,
    ReqTunnelsConfigV1, ReqTunnelsCreate, ReqTunnelsCreateV1, ReqTunnelsDelete,
    TunnelCreateErrorV1, TunnelOriginCreate, TunnelPortDetails, TunnelType,
};
use playit_api_client::PlayitApi;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

const API_BASE: &str = "https://api.playit.gg";
#[cfg(not(target_os = "android"))]
const KEYRING_SERVICE: &str = match option_env!("FOGAT_TEST_APP") {
    // Built by scripts/test-app.sh: it never sees the keys of the installed one.
    Some(_) => "net.xerohost.fogat.test",
    None => "net.xerohost.fogat",
};
const PLAYIT_KEY: &str = "playit-agent";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TunnelError(String);

impl std::fmt::Display for TunnelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for TunnelError {}

impl TunnelError {
    pub fn message(text: String) -> Self {
        Self(text)
    }
}

fn fail(text: impl Into<String>) -> TunnelError {
    TunnelError(text.into())
}

/// Where the agent key is kept. Behind a trait so tests never touch the real one.
pub trait KeyStore: Send + Sync {
    fn load(&self) -> Result<Option<String>, TunnelError>;
    fn save(&self, key: &str) -> Result<(), TunnelError>;
    fn clear(&self) -> Result<(), TunnelError>;
}

/// One secret in the system's secure storage, by its name.
pub struct SystemKeyStore(pub &'static str);

#[cfg(not(target_os = "android"))]
fn store_error(err: keyring::Error) -> TunnelError {
    fail(format!(
        "The system's secure storage is not available: {err}"
    ))
}

/// Each secret with its own name, as the system keeps them.
struct Keyring;

/// Android's own storage is only within reach of the app, which gives it here.
#[cfg(target_os = "android")]
static PHONE: std::sync::OnceLock<Box<dyn KeyRing>> = std::sync::OnceLock::new();

/// Somewhere to keep secrets by name.
#[cfg(target_os = "android")]
pub trait KeyRing: Send + Sync {
    fn read(&self, name: &str) -> Result<Option<String>, String>;
    /// Without a value, it is deleted.
    fn write(&self, name: &str, value: Option<&str>) -> Result<(), String>;
}

#[cfg(target_os = "android")]
pub fn set_key_ring(ring: Box<dyn KeyRing>) {
    let _ = PHONE.set(ring);
}

#[cfg(target_os = "android")]
fn phone_error(err: impl std::fmt::Display) -> TunnelError {
    fail(format!(
        "The system's secure storage is not available: {err}"
    ))
}

#[cfg(target_os = "android")]
fn phone() -> Result<&'static dyn KeyRing, TunnelError> {
    PHONE
        .get()
        .map(Box::as_ref)
        .ok_or_else(|| phone_error("closed"))
}

#[cfg(target_os = "android")]
impl vault::Items for Keyring {
    fn get(&self, name: &str) -> Result<Option<String>, TunnelError> {
        phone()?.read(name).map_err(phone_error)
    }

    fn set(&self, name: &str, value: &str) -> Result<(), TunnelError> {
        phone()?.write(name, Some(value)).map_err(phone_error)
    }

    fn delete(&self, name: &str) -> Result<(), TunnelError> {
        phone()?.write(name, None).map_err(phone_error)
    }
}

#[cfg(not(target_os = "android"))]
impl Keyring {
    fn entry(name: &str) -> Result<keyring::Entry, TunnelError> {
        keyring::Entry::new(KEYRING_SERVICE, name).map_err(store_error)
    }
}

#[cfg(not(target_os = "android"))]
impl vault::Items for Keyring {
    fn get(&self, name: &str) -> Result<Option<String>, TunnelError> {
        match Self::entry(name)?.get_password() {
            Ok(key) => Ok(Some(key)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(store_error(err)),
        }
    }

    fn set(&self, name: &str, value: &str) -> Result<(), TunnelError> {
        Self::entry(name)?.set_password(value).map_err(store_error)
    }

    fn delete(&self, name: &str) -> Result<(), TunnelError> {
        match Self::entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(store_error(err)),
        }
    }
}

/// Only macOS asks. Windows would not fit all of them in one item.
const TOGETHER: bool = cfg!(target_os = "macos");
static VAULT: vault::Vault<Keyring> = vault::Vault::new(Keyring);

use vault::Items as _;

fn load_secret(name: &str) -> Result<Option<String>, TunnelError> {
    if TOGETHER {
        VAULT.load(name)
    } else {
        Keyring.get(name)
    }
}

fn save_secret(name: &str, value: &str) -> Result<(), TunnelError> {
    if TOGETHER {
        VAULT.save(name, value)
    } else {
        Keyring.set(name, value)
    }
}

fn clear_secret(name: &str) -> Result<(), TunnelError> {
    if TOGETHER {
        VAULT.clear(name)
    } else {
        Keyring.delete(name)
    }
}

impl KeyStore for SystemKeyStore {
    fn load(&self) -> Result<Option<String>, TunnelError> {
        load_secret(self.0)
    }

    fn save(&self, key: &str) -> Result<(), TunnelError> {
        save_secret(self.0, key)
    }

    fn clear(&self) -> Result<(), TunnelError> {
        clear_secret(self.0)
    }
}

/// Like [`SystemKeyStore`], for a name only known while running.
pub struct NamedKeyStore(pub String);

impl KeyStore for NamedKeyStore {
    fn load(&self) -> Result<Option<String>, TunnelError> {
        load_secret(&self.0)
    }

    fn save(&self, key: &str) -> Result<(), TunnelError> {
        save_secret(&self.0, key)
    }

    fn clear(&self) -> Result<(), TunnelError> {
        clear_secret(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Claim {
    pub code: String,
    pub url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ClaimStatus {
    Waiting,
    Linked,
    Rejected,
    Expired,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TunnelInfo {
    /// Address to share. Missing while playit is still assigning it.
    pub address: Option<String>,
    pub enabled: bool,
    /// Why playit keeps the address offline, when it is not Fogat's connection.
    pub problem: Option<TunnelProblem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TunnelProblem {
    /// Too many agents on the account.
    OverLimit,
    /// Switched off on playit's website.
    Disabled,
}

struct Agent {
    key: String,
    lookup: Arc<OriginLookup>,
    connected: Arc<AtomicBool>,
    cancel: CancellationToken,
}

pub struct TunnelManager {
    api_base: String,
    store: Arc<dyn KeyStore>,
    /// Key kept in memory: the system may ask for permission on every read.
    key: Mutex<Option<String>>,
    agent: Mutex<Option<Agent>>,
}

impl Default for TunnelManager {
    fn default() -> Self {
        Self::new(Arc::new(SystemKeyStore(PLAYIT_KEY)))
    }
}

impl TunnelManager {
    pub fn new(store: Arc<dyn KeyStore>) -> Self {
        Self {
            api_base: API_BASE.to_string(),
            store,
            key: Mutex::new(None),
            agent: Mutex::new(None),
        }
    }

    async fn key(&self) -> Result<Option<String>, TunnelError> {
        let mut cached = self.key.lock().await;
        if cached.is_none() {
            let store = Arc::clone(&self.store);
            *cached = tokio::task::spawn_blocking(move || store.load())
                .await
                .map_err(|err| fail(err.to_string()))??;
        }
        Ok(cached.clone())
    }

    async fn api(&self) -> Result<PlayitApi, TunnelError> {
        let key = self
            .key()
            .await?
            .ok_or_else(|| fail("Link your playit.gg account first."))?;
        Ok(PlayitApi::create(self.api_base.clone(), Some(key)))
    }

    pub async fn is_linked(&self) -> Result<bool, TunnelError> {
        Ok(self.key().await?.is_some())
    }

    /// Starts linking: the person approves Fogat on playit's own website.
    pub fn new_claim() -> Claim {
        let code: String = rand::random::<[u8; 5]>()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Claim {
            url: format!("https://playit.gg/claim/{code}"),
            code,
        }
    }

    /// Checks whether the person has approved the link; if so, stores the key.
    pub async fn check_claim(&self, code: &str) -> Result<ClaimStatus, TunnelError> {
        let api = PlayitApi::create(self.api_base.clone(), None);
        let setup = within(api.claim_setup(ReqClaimSetup {
            code: code.to_string(),
            agent_type: ClaimAgentType::SelfManaged,
            version: concat!("fogat ", env!("CARGO_PKG_VERSION")).to_string(),
        }))
        .await?;
        match setup {
            Ok(ClaimSetupResponse::UserAccepted) => {}
            Ok(ClaimSetupResponse::UserRejected) => return Ok(ClaimStatus::Rejected),
            Ok(_) => return Ok(ClaimStatus::Waiting),
            Err(ApiError::Fail(ClaimSetupError::CodeExpired)) => return Ok(ClaimStatus::Expired),
            Err(err) => return Err(api_error(err)),
        }
        let exchange = within(api.claim_exchange(ReqClaimExchange {
            code: code.to_string(),
        }))
        .await?;
        let key = match exchange {
            Ok(answer) => answer.secret_key,
            Err(ApiError::Fail(ClaimExchangeError::UserRejected)) => {
                return Ok(ClaimStatus::Rejected)
            }
            Err(ApiError::Fail(ClaimExchangeError::CodeExpired)) => {
                return Ok(ClaimStatus::Expired)
            }
            Err(ApiError::Fail(_)) => return Ok(ClaimStatus::Waiting),
            Err(err) => return Err(api_error(err)),
        };
        let store = Arc::clone(&self.store);
        let to_save = key.clone();
        tokio::task::spawn_blocking(move || store.save(&to_save))
            .await
            .map_err(|err| fail(err.to_string()))??;
        *self.key.lock().await = Some(key);
        Ok(ClaimStatus::Linked)
    }

    /// Forgets the account on this PC. Its tunnels stay in playit.gg.
    pub async fn unlink(&self) -> Result<(), TunnelError> {
        self.stop_agent().await;
        let store = Arc::clone(&self.store);
        tokio::task::spawn_blocking(move || store.clear())
            .await
            .map_err(|err| fail(err.to_string()))??;
        *self.key.lock().await = None;
        Ok(())
    }

    async fn find(
        &self,
        api: &PlayitApi,
        server_id: i64,
    ) -> Result<Option<AccountTunnelV1>, TunnelError> {
        let list = within(api.v1_tunnels_list()).await?.map_err(plain_error)?;
        let name = tunnel_name(server_id);
        Ok(list
            .tunnels
            .into_iter()
            .find(|t| t.name.as_deref() == Some(name.as_str())))
    }

    pub async fn info(&self, server_id: i64) -> Result<Option<TunnelInfo>, TunnelError> {
        let api = self.api().await?;
        Ok(self.find(&api, server_id).await?.map(|t| info_of(&t)))
    }

    /// Gives the server its public address, connecting this PC first: playit
    /// checks a tunnel against the version of the agent that will carry it, and
    /// it only knows that version once the agent has been online.
    pub async fn enable(&self, server_id: i64, port: u16) -> Result<TunnelInfo, TunnelError> {
        self.start_agent().await?;
        self.ensure(server_id, port).await
    }

    /// Creates the server's tunnel, or points the existing one to `port`.
    async fn ensure(&self, server_id: i64, port: u16) -> Result<TunnelInfo, TunnelError> {
        let api = self.api().await?;
        if let Some(tunnel) = self.find(&api, server_id).await? {
            within(api.v1_tunnels_config(ReqTunnelsConfigV1 {
                tunnel_id: tunnel.id,
                new_agent_id: None,
                new_config: Some(local_target(port)),
            }))
            .await?
            .or_else(|err| match err {
                ApiError::Fail(playit_api_client::api::TunnelConfigError::NothingToUpdate) => {
                    Ok(())
                }
                other => Err(api_error(other)),
            })?;
        } else {
            self.create(&api, server_id, port).await?;
        }
        // playit assigns the address a moment later.
        let mut info = TunnelInfo::default();
        for attempt in 0..15 {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            if let Some(tunnel) = self.find(&api, server_id).await? {
                info = info_of(&tunnel);
                if info.address.is_some() {
                    break;
                }
            }
        }
        self.refresh().await?;
        Ok(info)
    }

    async fn create(&self, api: &PlayitApi, server_id: i64, port: u16) -> Result<(), TunnelError> {
        let agent_id = run_data(api).await?.agent_id;
        let mut last = fail("playit.gg could not complete the request.");
        for attempt in 0..CREATE_ATTEMPTS {
            if attempt > 0 {
                tokio::time::sleep(CREATE_PAUSE).await;
                // A request that seemed to fail may have been carried out.
                if self.find(api, server_id).await?.is_some() {
                    return Ok(());
                }
            }
            let answer = within(api.v1_tunnels_create(ReqTunnelsCreateV1 {
                ports: TunnelPortDetails::TunnelType(TunnelType::MinecraftJava),
                origin: AccountTunnelOriginCreate::Agent(AgentOrigin {
                    agent_id: Some(agent_id),
                    config: local_target(port),
                }),
                enabled: true,
                alloc: None,
                name: Some(tunnel_name(server_id)),
                firewall_id: None,
            }))
            .await?;
            match answer {
                Ok(_) => return Ok(()),
                Err(err) => {
                    let retry = may_work_later(&err);
                    last = create_error(err);
                    if !retry {
                        return Err(last);
                    }
                }
            }
        }
        if self.find(api, server_id).await?.is_some() {
            return Ok(());
        }
        // playit's earlier way of creating tunnels, which does not depend on
        // the agent's version. The first explanation is the one worth showing.
        within(api.tunnels_create(ReqTunnelsCreate {
            name: Some(tunnel_name(server_id)),
            tunnel_type: Some(TunnelType::MinecraftJava),
            port_type: PortType::Tcp,
            port_count: 1,
            origin: TunnelOriginCreate::Agent(AssignedAgentCreate {
                agent_id,
                local_ip: std::net::Ipv4Addr::LOCALHOST.into(),
                local_port: Some(port),
            }),
            enabled: true,
            alloc: None,
            firewall_id: None,
            proxy_protocol: None,
        }))
        .await?
        .map(|_| ())
        .map_err(|_| last)
    }

    pub async fn delete(&self, server_id: i64) -> Result<(), TunnelError> {
        let api = self.api().await?;
        if let Some(tunnel) = self.find(&api, server_id).await? {
            within(api.tunnels_delete(ReqTunnelsDelete {
                tunnel_id: tunnel.id,
            }))
            .await?
            .map_err(api_error)?;
        }
        self.refresh().await
    }

    async fn refresh(&self) -> Result<(), TunnelError> {
        let lookup = match self.agent.lock().await.as_ref() {
            Some(agent) => Arc::clone(&agent.lookup),
            None => return Ok(()),
        };
        let data = run_data(&self.api().await?).await?;
        lookup.update_from_run_data(&data).await;
        Ok(())
    }

    /// Connects this PC to playit so that tunnels carry players, and keeps it
    /// connected. Safe to call again: it does nothing when already connected.
    pub async fn start_agent(&self) -> Result<(), TunnelError> {
        let key = self
            .key()
            .await?
            .ok_or_else(|| fail("Link your playit.gg account first."))?;
        let mut slot = self.agent.lock().await;
        if slot
            .as_ref()
            .is_some_and(|a| a.key == key && a.connected.load(Ordering::SeqCst))
        {
            return Ok(());
        }
        if let Some(old) = slot.take() {
            old.cancel.cancel();
        }
        let api = PlayitApi::create(self.api_base.clone(), Some(key.clone()));
        let lookup = Arc::new(OriginLookup::default());
        lookup.update_from_run_data(&run_data(&api).await?).await;
        let settings = PlayitAgentSettings {
            api_url: self.api_base.clone(),
            secret_key: key.clone(),
            tcp_settings: TcpSettings::default(),
            udp_settings: UdpSettings::default(),
        };
        let agent = connect(&settings, &lookup).await?;
        let connected = Arc::new(AtomicBool::new(true));
        let cancel = CancellationToken::new();
        tokio::spawn(keep_connected(
            agent,
            settings,
            Arc::clone(&lookup),
            Arc::clone(&connected),
            cancel.clone(),
        ));

        // Keeps up with changes made on playit's website.
        let refresh_lookup = Arc::clone(&lookup);
        let refresh_cancel = cancel.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = refresh_cancel.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_secs(30)) => {}
                }
                if let Ok(data) = run_data(&api).await {
                    refresh_lookup.update_from_run_data(&data).await;
                }
            }
        });
        *slot = Some(Agent {
            key,
            lookup,
            connected,
            cancel,
        });
        Ok(())
    }

    pub async fn stop_agent(&self) {
        if let Some(agent) = self.agent.lock().await.take() {
            agent.cancel.cancel();
        }
    }

    pub async fn is_connected(&self) -> bool {
        self.agent
            .lock()
            .await
            .as_ref()
            .is_some_and(|a| a.connected.load(Ordering::SeqCst))
    }
}

const CREATE_ATTEMPTS: u32 = 4;
#[cfg(not(test))]
const CREATE_PAUSE: Duration = Duration::from_secs(2);
#[cfg(test)]
const CREATE_PAUSE: Duration = Duration::from_millis(5);

/// playit needs a moment to know an agent that has just connected.
fn may_work_later<C>(err: &ApiError<TunnelCreateErrorV1, C>) -> bool {
    matches!(
        err,
        ApiError::ApiError(ApiResponseError::Validation(_) | ApiResponseError::Internal(_))
            | ApiError::Fail(
                TunnelCreateErrorV1::AgentNotFound
                    | TunnelCreateErrorV1::AgentVersionTooOld
                    | TunnelCreateErrorV1::InvalidTunnelConfig
            )
    )
}

async fn connect(
    settings: &PlayitAgentSettings,
    lookup: &Arc<OriginLookup>,
) -> Result<PlayitAgent, TunnelError> {
    tokio::time::timeout(
        Duration::from_secs(30),
        PlayitAgent::new(settings.clone(), Arc::clone(lookup)),
    )
    .await
    .map_err(|_| fail("playit.gg did not answer in time."))?
    // The detail may carry the request: it stays out of the message.
    .map_err(|_| fail("Could not connect to playit.gg."))
}

/// Runs the agent and connects it again if it ends without being asked to.
async fn keep_connected(
    mut agent: PlayitAgent,
    settings: PlayitAgentSettings,
    lookup: Arc<OriginLookup>,
    connected: Arc<AtomicBool>,
    cancel: CancellationToken,
) {
    loop {
        let running = agent.cancellation_token();
        let mut task = tokio::spawn(agent.run());
        tokio::select! {
            _ = cancel.cancelled() => {
                running.cancel();
                let _ = task.await;
                connected.store(false, Ordering::SeqCst);
                return;
            }
            _ = &mut task => connected.store(false, Ordering::SeqCst),
        }
        let mut pause = Duration::from_secs(2);
        agent = loop {
            tokio::select! {
                _ = cancel.cancelled() => return,
                _ = tokio::time::sleep(pause) => {}
            }
            match connect(&settings, &lookup).await {
                Ok(agent) => break agent,
                Err(_) => pause = (pause * 2).min(Duration::from_secs(60)),
            }
        };
        connected.store(true, Ordering::SeqCst);
    }
}

async fn within<T>(call: impl std::future::Future<Output = T>) -> Result<T, TunnelError> {
    tokio::time::timeout(Duration::from_secs(20), call)
        .await
        .map_err(|_| fail("playit.gg did not answer in time."))
}

async fn run_data(api: &PlayitApi) -> Result<AgentRunDataV1, TunnelError> {
    within(api.v1_agents_rundata()).await?.map_err(plain_error)
}

fn tunnel_name(server_id: i64) -> String {
    format!("fogat-server-{server_id}")
}

fn local_target(port: u16) -> AgentTunnelConfig {
    let field = |name: &str, value: String| AgentTunnelAttr {
        name: name.to_string(),
        value,
    };
    AgentTunnelConfig {
        fields: vec![
            field("local_ip", "127.0.0.1".to_string()),
            field("local_port", port.to_string()),
        ],
    }
}

/// The friendliest address: own domain, then playit's name, then a bare IP.
fn info_of(tunnel: &AccountTunnelV1) -> TunnelInfo {
    let rank = |address: &ConnectAddress| match address {
        ConnectAddress::Domain(d) => (0, d.address.clone()),
        ConnectAddress::Auto(a) => (1, a.address.clone()),
        ConnectAddress::Addr4(a) => (2, a.address.to_string()),
        ConnectAddress::Ip4(a) => (3, format!("{}:{}", a.address, a.default_port)),
        ConnectAddress::Addr6(a) => (4, a.address.to_string()),
        ConnectAddress::Ip6(a) => (5, format!("[{}]:{}", a.address, a.default_port)),
    };
    TunnelInfo {
        address: tunnel
            .connect_addresses
            .iter()
            .map(rank)
            .min()
            .map(|(_, address)| address),
        enabled: tunnel.user_enabled,
        problem: tunnel
            .offline_reasons
            .iter()
            .flatten()
            .find_map(|reason| match reason {
                AccountTunnelOfflineReason::AgentOverLimit => Some(TunnelProblem::OverLimit),
                AccountTunnelOfflineReason::AgentDisabled
                | AccountTunnelOfflineReason::TunnelDisabled => Some(TunnelProblem::Disabled),
                _ => None,
            }),
    }
}

fn response_error(err: &ApiResponseError) -> TunnelError {
    match err {
        ApiResponseError::Auth(AuthError::EmailMustBeVerified) => {
            fail("Verify your email on playit.gg to create tunnels.")
        }
        ApiResponseError::Auth(AuthError::GuestAccountNotAllowed) => {
            fail("playit.gg does not allow this with a guest account. Create a free account there and link it again.")
        }
        ApiResponseError::Auth(_) => {
            fail("playit.gg no longer accepts this link. Unlink the account and link it again.")
        }
        ApiResponseError::Validation(reason) => fail(format!(
            "playit.gg did not accept the request: {}",
            reason.chars().take(200).collect::<String>()
        )),
        ApiResponseError::Internal(err) => fail(format!(
            "playit.gg had a problem on its side. Try again in a few minutes (reference {}).",
            err.trace_id
        )),
        ApiResponseError::PathNotFound(_) => fail("playit.gg could not complete the request."),
    }
}

/// Client errors can include the raw response, so only a summary is shown.
fn plain_error<C>(err: ApiErrorNoFail<C>) -> TunnelError {
    match err {
        ApiErrorNoFail::ApiError(err) => response_error(&err),
        ApiErrorNoFail::ClientError(_) => fail("Could not connect to playit.gg."),
    }
}

fn api_error<F: std::fmt::Debug, C>(err: ApiError<F, C>) -> TunnelError {
    match err {
        ApiError::Fail(reason) => fail(format!("playit.gg rejected the request: {reason:?}")),
        ApiError::ApiError(err) => response_error(&err),
        ApiError::ClientError(_) => fail("Could not connect to playit.gg."),
    }
}

fn create_error<C>(err: ApiError<TunnelCreateErrorV1, C>) -> TunnelError {
    match err {
        ApiError::Fail(TunnelCreateErrorV1::RequiresVerifiedAccount) => {
            fail("Verify your email on playit.gg to create tunnels.")
        }
        ApiError::Fail(
            TunnelCreateErrorV1::RequiresPlayitPremium
            | TunnelCreateErrorV1::RegionRequiresPlayitPremium
            | TunnelCreateErrorV1::PublicPortRequiresPlayitPremium,
        ) => fail("Your playit.gg account has reached its tunnel limit."),
        other => api_error(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct MemoryStore(std::sync::Mutex<Option<String>>);

    impl KeyStore for MemoryStore {
        fn load(&self) -> Result<Option<String>, TunnelError> {
            Ok(self.0.lock().unwrap().clone())
        }
        fn save(&self, key: &str) -> Result<(), TunnelError> {
            *self.0.lock().unwrap() = Some(key.to_string());
            Ok(())
        }
        fn clear(&self) -> Result<(), TunnelError> {
            *self.0.lock().unwrap() = None;
            Ok(())
        }
    }

    #[test]
    fn claims_are_random_and_open_the_official_site() {
        let (a, b) = (TunnelManager::new_claim(), TunnelManager::new_claim());
        assert_ne!(a.code, b.code);
        assert_eq!(a.code.len(), 10);
        assert_eq!(a.url, format!("https://playit.gg/claim/{}", a.code));
    }

    #[test]
    fn errors_never_show_the_raw_response() {
        let err: ApiErrorNoFail<String> = ApiErrorNoFail::ClientError("sensitive".to_string());
        assert!(!plain_error(err).to_string().contains("sensitive"));
    }

    #[tokio::test]
    async fn needs_a_linked_account_and_forgets_it() {
        let store = Arc::new(MemoryStore::default());
        let manager = TunnelManager::new(store.clone());
        assert!(!manager.is_linked().await.unwrap());
        assert!(manager.start_agent().await.is_err());
        store.save("example").unwrap();
        assert!(manager.is_linked().await.unwrap());
        manager.unlink().await.unwrap();
        assert!(!manager.is_linked().await.unwrap());
        assert!(store.load().unwrap().is_none());
    }

    /// A stand-in for playit's API: answers each path with the next text of its list.
    async fn fake_api(
        mut answers: std::collections::HashMap<&'static str, Vec<String>>,
    ) -> (String, Arc<Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let calls = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&calls);
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut request = Vec::new();
                let mut buffer = [0u8; 4096];
                loop {
                    let n = socket.read(&mut buffer).await.unwrap();
                    request.extend_from_slice(&buffer[..n]);
                    let text = String::from_utf8_lossy(&request).to_lowercase();
                    let Some((head, body)) = text.split_once("\r\n\r\n") else {
                        continue;
                    };
                    let length = head
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length: "))
                        .map_or(0, |v| v.trim().parse::<usize>().unwrap());
                    if n == 0 || body.len() >= length {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&request);
                let path = text.split(' ').nth(1).unwrap().to_string();
                let list = answers.get_mut(path.as_str()).unwrap();
                let body = if list.len() > 1 {
                    list.remove(0)
                } else {
                    list[0].clone()
                };
                seen.lock().await.push(path);
                let head = format!(
                    "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                socket.write_all((head + &body).as_bytes()).await.unwrap();
            }
        });
        (base, calls)
    }

    const NO_TUNNELS: &str = r#"{"status":"success","data":{"tunnels":[]}}"#;
    const RUN_DATA: &str = r#"{"status":"success","data":{"agent_id":"00000000-0000-0000-0000-000000000001","tunnels":[],"pending":[],"notices":[],"permissions":{"is_self_managed":true,"has_premium":false,"account_status":"verified"}}}"#;
    const CREATED: &str =
        r#"{"status":"success","data":{"id":"00000000-0000-0000-0000-000000000002"}}"#;
    const INVALID: &str =
        r#"{"status":"error","data":{"type":"validation","message":"unknown agent version"}}"#;

    async fn create_with(v1: &[&str], old: &str) -> (Result<(), TunnelError>, Vec<String>) {
        let list = |texts: &[&str]| texts.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let (base, calls) = fake_api(std::collections::HashMap::from([
            ("/v1/tunnels/list", list(&[NO_TUNNELS])),
            ("/v1/agents/rundata", list(&[RUN_DATA])),
            ("/v1/tunnels/create", list(v1)),
            ("/tunnels/create", list(&[old])),
        ]))
        .await;
        let mut manager = TunnelManager::new(Arc::new(MemoryStore::default()));
        manager.api_base = base;
        manager.store.save("example").unwrap();
        let api = manager.api().await.unwrap();
        let result = manager.create(&api, 1, 25565).await;
        let calls = calls.lock().await.clone();
        (result, calls)
    }

    #[tokio::test]
    async fn waits_for_playit_to_know_the_new_agent() {
        let (result, calls) = create_with(&[INVALID, INVALID, CREATED], INVALID).await;
        result.unwrap();
        assert!(!calls.contains(&"/tunnels/create".to_string()));
    }

    #[tokio::test]
    async fn uses_the_earlier_way_when_the_new_one_keeps_failing() {
        let (result, calls) = create_with(&[INVALID], CREATED).await;
        result.unwrap();
        assert_eq!(calls.last().unwrap(), "/tunnels/create");
    }

    #[tokio::test]
    async fn explains_why_playit_said_no() {
        let (result, _) = create_with(&[INVALID], INVALID).await;
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("unknown agent version"));
        let limit = r#"{"status":"fail","data":"RequiresPlayitPremium"}"#;
        let (result, calls) = create_with(&[limit], CREATED).await;
        assert!(result.unwrap_err().to_string().contains("limit"));
        assert!(!calls.contains(&"/tunnels/create".to_string()));
    }

    #[tokio::test]
    #[ignore = "requires network access to playit.gg; links nothing"]
    async fn playit_recognises_a_new_claim() {
        let manager = TunnelManager::new(Arc::new(MemoryStore::default()));
        let claim = TunnelManager::new_claim();
        assert_eq!(
            manager.check_claim(&claim.code).await.unwrap(),
            ClaimStatus::Waiting
        );
    }
}
