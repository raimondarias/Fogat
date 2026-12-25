//! What a phone may ask and what the PC tells it, as JSON inside the channel.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// How much this PC lets a phone do, so that a newer app hides what an older
/// Fogat does not know: 1 adds properties, game rules, startup and tasks; 2,
/// plugins, mods, worlds and datapacks.
pub const FEATURES: u32 = 2;

/// What a phone may do. Each one includes the ones before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    View,
    Moderate,
    Admin,
}

impl Role {
    pub fn from_text(text: &str) -> Option<Self> {
        serde_json::from_value(Value::from(text)).ok()
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::View => "view",
            Self::Moderate => "moderate",
            Self::Admin => "admin",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Power {
    Start,
    Stop,
    Restart,
    /// Without waiting for the world to be saved.
    Kill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlayerDeed {
    Message,
    Kick,
    Ban,
    Pardon,
    Allow,
    Disallow,
    Op,
    Deop,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subscription {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Rule {
    Switch(bool),
    Number(i32),
}

/// What is looked for on Modrinth. Nothing else can be installed from a phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Mods or plugins, whichever that server uses.
    Mod,
    Datapack,
}

/// How a server starts. Java's own arguments are not here on purpose: they can
/// run any program on the PC, so they are only written there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Start {
    pub ram_mb: i64,
    pub preset: String,
    pub cpu_cores: Option<u16>,
    pub reserve_ram: bool,
    pub auto_start: bool,
    pub restart_on_crash: bool,
    pub sleep_after: u32,
    /// What players read while it sleeps, in the language of the phone.
    pub sleep_texts: Option<[String; 3]>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "camelCase", deny_unknown_fields)]
pub enum Request {
    /// Everything about the servers. Later changes arrive on their own.
    Servers,
    Usage {
        server: i64,
    },
    Players {
        server: i64,
    },
    Backups {
        server: i64,
    },
    /// What the console has shown, and from now on what it shows.
    Console {
        server: i64,
    },
    LeaveConsole,
    Power {
        server: i64,
        action: Power,
    },
    Player {
        server: i64,
        action: PlayerDeed,
        name: String,
        #[serde(default)]
        text: String,
    },
    Command {
        server: i64,
        text: String,
    },
    CreateBackup {
        server: i64,
    },
    RestoreBackup {
        server: i64,
        file: String,
    },
    DeleteBackup {
        server: i64,
        file: String,
    },
    LockBackup {
        server: i64,
        file: String,
        locked: bool,
    },
    /// Whether only the allowed players can join.
    Whitelist {
        server: i64,
        on: bool,
    },
    Properties {
        server: i64,
    },
    SaveProperties {
        server: i64,
        changes: BTreeMap<String, String>,
    },
    Gamerules {
        server: i64,
    },
    SaveGamerules {
        server: i64,
        changes: BTreeMap<String, Rule>,
    },
    Startup {
        server: i64,
    },
    SaveStartup {
        server: i64,
        startup: Start,
    },
    Tasks {
        server: i64,
    },
    /// Without an `id` it is a new one.
    SaveTask {
        server: i64,
        id: Option<i64>,
        plan: Value,
    },
    DeleteTask {
        server: i64,
        id: i64,
    },
    RunTask {
        server: i64,
        id: i64,
    },
    /// Installed plugins or mods.
    Content {
        server: i64,
    },
    /// Asks Modrinth about each one: it takes a while.
    ContentUpdates {
        server: i64,
    },
    Search {
        server: i64,
        kind: Kind,
        query: String,
        offset: u32,
    },
    Versions {
        server: i64,
        kind: Kind,
        project: String,
    },
    /// Without a version, the newest one that fits.
    Install {
        server: i64,
        project: String,
        version: Option<String>,
    },
    UpdateContent {
        server: i64,
        files: Vec<String>,
    },
    EnableContent {
        server: i64,
        file: String,
        on: bool,
    },
    RemoveContent {
        server: i64,
        file: String,
    },
    Worlds {
        server: i64,
    },
    UseWorld {
        server: i64,
        world: String,
    },
    DeleteWorld {
        server: i64,
        world: String,
    },
    Datapacks {
        server: i64,
        world: String,
    },
    InstallDatapack {
        server: i64,
        world: String,
        project: String,
        version: String,
    },
    RemoveDatapack {
        server: i64,
        world: String,
        file: String,
    },
    /// Notices with the app closed.
    Notices {
        to: Option<Subscription>,
    },
}

impl Request {
    /// The least a phone needs to be allowed to ask this.
    pub fn needs(&self) -> Role {
        use {PlayerDeed as P, Role::*};
        match self {
            Self::Servers
            | Self::Usage { .. }
            | Self::Players { .. }
            | Self::Backups { .. }
            | Self::LeaveConsole
            | Self::Notices { .. } => View,
            Self::Console { .. } | Self::Whitelist { .. } => Moderate,
            Self::Power { action, .. } => match action {
                Power::Start | Power::Stop | Power::Restart => Moderate,
                Power::Kill => Admin,
            },
            Self::Player { action, .. } => match action {
                P::Message | P::Kick | P::Ban | P::Pardon | P::Allow | P::Disallow => Moderate,
                P::Op | P::Deop => Admin,
            },
            Self::Command { .. }
            | Self::CreateBackup { .. }
            | Self::RestoreBackup { .. }
            | Self::DeleteBackup { .. }
            | Self::LockBackup { .. }
            | Self::Properties { .. }
            | Self::SaveProperties { .. }
            | Self::Gamerules { .. }
            | Self::SaveGamerules { .. }
            | Self::Startup { .. }
            | Self::SaveStartup { .. }
            | Self::Tasks { .. }
            | Self::SaveTask { .. }
            | Self::DeleteTask { .. }
            | Self::RunTask { .. }
            | Self::Content { .. }
            | Self::ContentUpdates { .. }
            | Self::Search { .. }
            | Self::Versions { .. }
            | Self::Install { .. }
            | Self::UpdateContent { .. }
            | Self::EnableContent { .. }
            | Self::RemoveContent { .. }
            | Self::Worlds { .. }
            | Self::UseWorld { .. }
            | Self::DeleteWorld { .. }
            | Self::Datapacks { .. }
            | Self::InstallDatapack { .. }
            | Self::RemoveDatapack { .. } => Admin,
        }
    }

    /// Whether it changes something and so stays in the list of actions.
    pub fn is_deed(&self) -> bool {
        matches!(
            self,
            Self::Power { .. }
                | Self::Player { .. }
                | Self::Command { .. }
                | Self::CreateBackup { .. }
                | Self::RestoreBackup { .. }
        )
    }

    pub fn is_sane(&self) -> bool {
        match self {
            Self::Player { name, text, .. } => name.len() <= 64 && text.len() <= 400,
            Self::Command { text, .. } => text.len() <= 1000,
            Self::RestoreBackup { file, .. }
            | Self::DeleteBackup { file, .. }
            | Self::LockBackup { file, .. } => file.len() <= 200,
            Self::SaveProperties { changes, .. } => {
                changes.len() <= 200
                    && changes
                        .iter()
                        .all(|(key, value)| is_plain(key) && !is_secret(key) && value.len() <= 2000)
                    && !changes.values().any(|v| v.contains(char::is_control))
            }
            Self::SaveGamerules { changes, .. } => {
                changes.len() <= 200 && changes.keys().all(|key| is_plain(key))
            }
            Self::SaveStartup { startup, .. } => {
                startup.preset.len() <= 20
                    && startup.sleep_after <= 1440
                    && startup
                        .sleep_texts
                        .iter()
                        .flatten()
                        .all(|text| text.chars().count() <= 200 && !text.contains(char::is_control))
            }
            Self::Search { query, offset, .. } => query.len() <= 200 && *offset <= 10_000,
            Self::Versions { project, .. } => is_id(project),
            Self::Install {
                project, version, ..
            } => is_id(project) && version.as_deref().is_none_or(is_id),
            Self::UpdateContent { files, .. } => {
                files.len() <= 500 && files.iter().all(|file| is_name(file))
            }
            Self::EnableContent { file, .. } | Self::RemoveContent { file, .. } => is_name(file),
            Self::UseWorld { world, .. }
            | Self::DeleteWorld { world, .. }
            | Self::Datapacks { world, .. } => is_name(world),
            Self::InstallDatapack {
                world,
                project,
                version,
                ..
            } => is_name(world) && is_id(project) && is_id(version),
            Self::RemoveDatapack { world, file, .. } => is_name(world) && is_name(file),
            Self::SaveTask { plan, .. } => plan.to_string().len() <= 4000,
            Self::Notices { to: Some(s) } => {
                s.endpoint.len() <= 1000 && s.p256dh.len() <= 200 && s.auth.len() <= 100
            }
            _ => true,
        }
    }
}

/// Names of settings and rules: nothing that means something else in a file or
/// in the console.
fn is_plain(key: &str) -> bool {
    (1..=100).contains(&key.len())
        && key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.:".contains(&c))
}

/// Modrinth's identifiers, which end up in an address.
fn is_id(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && text
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

/// The name of a file or folder, never a way to another one.
fn is_name(text: &str) -> bool {
    (1..=255).contains(&text.len())
        && !text.contains("..")
        && text != "."
        && !text.contains(|c: char| c.is_control() || c == '/' || c == '\\')
}

/// Settings that neither leave the PC nor are changed from outside.
pub fn is_secret(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    ["password", "secret", "token", "keystore"]
        .iter()
        .any(|word| key.contains(word))
}

/// From the phone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Up {
    Hello,
    Ping,
    Ask {
        id: u32,
        request: Request,
    },
    /// Asked for something this Fogat does not know.
    #[serde(skip)]
    Unknown {
        id: u32,
    },
}

impl Up {
    /// A newer app may ask for things that do not exist here: they get an
    /// answer instead of ending the session.
    pub fn read(message: &[u8]) -> Option<Self> {
        #[derive(Deserialize)]
        #[serde(tag = "type", rename_all = "camelCase")]
        enum Other {
            Ask { id: u32 },
        }
        serde_json::from_slice(message).ok().or_else(|| {
            let Other::Ask { id } = serde_json::from_slice(message).ok()?;
            Some(Self::Unknown { id })
        })
    }
}

/// From the PC.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Down {
    /// A new phone has to wait for the person at the PC.
    Waiting,
    Refused,
    /// This phone is no longer allowed.
    Removed,
    #[serde(rename_all = "camelCase")]
    Welcome {
        role: Role,
        pc: String,
        push_key: String,
        #[serde(default)]
        features: u32,
    },
    Role {
        role: Role,
    },
    Pong,
    Answer {
        id: u32,
        ok: bool,
        /// What was asked for, or the text of the problem.
        value: Value,
    },
    Servers {
        servers: Value,
    },
    Console {
        server: i64,
        lines: Vec<Value>,
    },
    Notice {
        notice: Notice,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub kind: NoticeKind,
    /// Name of the server, if it is about one.
    pub server: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoticeKind {
    Crashed,
    Restarting,
    GaveUp,
    LowMemory,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Option<Request> {
        serde_json::from_str(text).ok()
    }

    #[test]
    fn roles_include_the_ones_before() {
        assert!(Role::View < Role::Moderate && Role::Moderate < Role::Admin);
        for role in [Role::View, Role::Moderate, Role::Admin] {
            assert_eq!(Role::from_text(role.text()), Some(role));
        }
        assert_eq!(Role::from_text("root"), None);
    }

    #[test]
    fn each_request_needs_its_role() {
        for (text, role) in [
            (r#"{"do":"servers"}"#, Role::View),
            (r#"{"do":"backups","server":1}"#, Role::View),
            (r#"{"do":"console","server":1}"#, Role::Moderate),
            (
                r#"{"do":"power","server":1,"action":"stop"}"#,
                Role::Moderate,
            ),
            (r#"{"do":"power","server":1,"action":"kill"}"#, Role::Admin),
            (
                r#"{"do":"player","server":1,"action":"ban","name":"A"}"#,
                Role::Moderate,
            ),
            (
                r#"{"do":"player","server":1,"action":"op","name":"A"}"#,
                Role::Admin,
            ),
            (r#"{"do":"command","server":1,"text":"stop"}"#, Role::Admin),
            (r#"{"do":"createBackup","server":1}"#, Role::Admin),
            (r#"{"do":"whitelist","server":1,"on":true}"#, Role::Moderate),
            (r#"{"do":"properties","server":1}"#, Role::Admin),
            (
                r#"{"do":"saveGamerules","server":1,"changes":{"pvp":true,"x":3}}"#,
                Role::Admin,
            ),
            (r#"{"do":"tasks","server":1}"#, Role::Admin),
            (r#"{"do":"runTask","server":1,"id":2}"#, Role::Admin),
            (
                r#"{"do":"restoreBackup","server":1,"file":"a.zip"}"#,
                Role::Admin,
            ),
        ] {
            assert_eq!(read(text).map(|r| r.needs()), Some(role), "{text}");
        }
    }

    #[test]
    fn unknown_things_are_not_requests() {
        for bad in [
            r#"{"do":"shell","text":"ls"}"#,
            r#"{"do":"power","server":1,"action":"format"}"#,
            r#"{"do":"command","server":"1","text":"x"}"#,
            r#"{"do":"backups","server":1,"path":"/"}"#,
            // Java's arguments are never taken from a phone.
            r#"{"do":"saveStartup","server":1,"startup":{"ramMb":2048,"preset":"none","cpuCores":null,"reserveRam":false,"autoStart":false,"restartOnCrash":false,"sleepAfter":0,"sleepTexts":null,"javaArgs":"-XX:OnError=x"}}"#,
            r#"{"do":"saveGamerules","server":1,"changes":{"pvp":"true\nstop"}}"#,
            "[]",
        ] {
            assert_eq!(read(bad), None, "{bad}");
        }
        let long = Request::Command {
            server: 1,
            text: "a".repeat(1001),
        };
        assert!(!long.is_sane());
    }

    #[test]
    fn settings_only_have_plain_names_and_no_secrets() {
        let save = |key: &str, value: &str| Request::SaveProperties {
            server: 1,
            changes: [(key.to_string(), value.to_string())].into(),
        };
        assert!(save("max-players", "20").is_sane());
        assert!(save("query.port", "25565").is_sane());
        for (key, value) in [
            ("rcon.password", "x"),
            ("management-server-secret", "x"),
            ("motd", "a\nrcon.password=x"),
            ("a=b", "x"),
            ("a\nb", "x"),
            ("", "x"),
        ] {
            assert!(!save(key, value).is_sane(), "{key:?}");
        }
        let rule = Request::SaveGamerules {
            server: 1,
            changes: [("pvp true\nstop".to_string(), Rule::Switch(true))].into(),
        };
        assert!(!rule.is_sane());
    }

    #[test]
    fn content_only_has_names_and_identifiers() {
        let remove = |file: &str| Request::RemoveContent {
            server: 1,
            file: file.to_string(),
        };
        assert!(remove("Essentials X-2.21 [beta].jar").is_sane());
        for bad in ["", ".", "..", "../a.jar", "a/b.jar", "a\\b.jar", "a\nb"] {
            assert!(!remove(bad).is_sane(), "{bad:?}");
        }
        let install = |project: &str, version: Option<&str>| Request::Install {
            server: 1,
            project: project.to_string(),
            version: version.map(str::to_string),
        };
        assert!(install("AANobbMI", None).is_sane());
        assert!(!install("a/../b", None).is_sane());
        assert!(!install("AANobbMI", Some("x?y=1")).is_sane());
        assert_eq!(install("a", None).needs(), Role::Admin);
        // Not from any address: only from Modrinth.
        let link = r#"{"do":"install","server":1,"project":"a","version":null,"url":"https://x"}"#;
        assert_eq!(read(link), None);
    }

    #[test]
    fn something_newer_gets_an_answer() {
        let ask = r#"{"type":"ask","id":7,"request":{"do":"fly","server":1}}"#;
        assert_eq!(Up::read(ask.as_bytes()), Some(Up::Unknown { id: 7 }));
        assert_eq!(Up::read(b"{\"type\":\"ping\"}"), Some(Up::Ping));
        for bad in [&b"{}"[..], b"no", b"{\"type\":\"ask\"}"] {
            assert_eq!(Up::read(bad), None);
        }
    }
}
