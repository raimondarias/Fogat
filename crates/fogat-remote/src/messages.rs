//! What a phone may ask and what the PC tells it, as JSON inside the channel.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// How much this PC lets a phone do, so that a newer app hides what an older
/// Fogat does not know: 1 adds properties, game rules, startup and tasks; 2,
/// plugins, mods, worlds and datapacks; 3, files, what players carry and new
/// servers; 4, all of it with the server on; 5, the files of the game that
/// Horizon reads, for the servers that the phone itself has; 6, this PC can
/// handle those servers of the phone.
pub const FEATURES: u32 = 6;
/// The longest text of a file, in bytes.
const LONGEST_FILE: usize = 128 * 1024;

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

/// What a guest may do in one server. None includes another, and none reaches
/// the rest of the PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Permission {
    Power,
    /// Reading it.
    Console,
    /// Whoever has it can make themselves an operator.
    Command,
    Players,
    Files,
    /// Plugins and mods: they are programs that run on the PC.
    Content,
    Worlds,
    Backups,
    Settings,
}

/// What a guest may do in a server, until when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    pub server: i64,
    pub may: Vec<Permission>,
    /// Seconds since 1970. Without it, until it is taken away.
    pub until: Option<u64>,
}

impl Grant {
    pub fn is_on(&self, now: u64) -> bool {
        self.until.is_none_or(|until| until > now)
    }
}

/// What a request takes when a guest makes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForGuest {
    /// It is only about their own session, or answered with their servers alone.
    Always,
    /// Every one of these, in this server.
    On(i64, &'static [Permission]),
    /// Only the owner's own phones.
    Never,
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
#[serde(
    tag = "do",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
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
    /// The phone also has servers, and lets this PC handle them: where it is
    /// and its public key. The answer is the key this PC will come with.
    Manage {
        room: String,
        key: String,
    },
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
    Files {
        server: i64,
        /// From the server folder, which is an empty text.
        folder: String,
    },
    ReadFile {
        server: i64,
        path: String,
    },
    /// Only settings: see `reach` in `fogat-core`.
    WriteFile {
        server: i64,
        path: String,
        text: String,
        /// The one it had when it was opened.
        revision: String,
    },
    CreateFile {
        server: i64,
        folder: String,
        name: String,
        is_folder: bool,
    },
    RenameFile {
        server: i64,
        path: String,
        name: String,
    },
    DeleteFile {
        server: i64,
        path: String,
    },
    /// How a player is and what they carry.
    Inventory {
        server: i64,
        name: String,
    },
    /// Names and pictures of items. The first time the PC downloads them.
    Looks {
        server: i64,
        items: Vec<String>,
        enchantments: Vec<String>,
    },
    TakeItem {
        server: i64,
        name: String,
        place: String,
        slot: i64,
        /// What the person saw there.
        item: String,
    },
    /// What this PC can create.
    Creating,
    GameVersions {
        kind: String,
    },
    CreateServer {
        name: String,
        kind: String,
        version: String,
        ram_mb: i64,
        /// Whether the person has just accepted Minecraft's licence.
        eula: bool,
        /// Also lets Bedrock players in, with Geyser.
        #[serde(default)]
        geyser: bool,
    },
    /// Continues with one that could not be installed.
    InstallServer {
        server: i64,
        eula: bool,
    },
    AcceptEula {
        server: i64,
    },
    /// A piece of the files of the game with that name, for a Horizon server
    /// that the phone itself has. They only go to the phones of their owner.
    GameFiles {
        name: String,
        at: u64,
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
            // It gives something to the PC, and takes nothing from it.
            | Self::Manage { .. }
            | Self::Notices { .. } => View,
            Self::Console { .. }
            | Self::Whitelist { .. }
            | Self::Inventory { .. }
            | Self::Looks { .. } => Moderate,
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
            | Self::RemoveDatapack { .. }
            | Self::Files { .. }
            | Self::ReadFile { .. }
            | Self::WriteFile { .. }
            | Self::CreateFile { .. }
            | Self::RenameFile { .. }
            | Self::DeleteFile { .. }
            | Self::TakeItem { .. }
            | Self::Creating
            | Self::GameVersions { .. }
            | Self::CreateServer { .. }
            | Self::InstallServer { .. }
            | Self::GameFiles { .. }
            | Self::AcceptEula { .. } => Admin,
        }
    }

    /// Every request is here by its name: a new one has to be thought about.
    pub fn for_guest(&self) -> ForGuest {
        use {ForGuest::*, Permission as P, PlayerDeed as D};
        match self {
            Self::Servers | Self::LeaveConsole => Always,
            Self::Usage { server } | Self::Players { server } => On(*server, &[]),
            Self::Console { server } => On(*server, &[P::Console]),
            Self::Power { server, .. } => On(*server, &[P::Power]),
            Self::Player { server, action, .. } => match action {
                D::Message | D::Kick | D::Ban | D::Pardon | D::Allow | D::Disallow => {
                    On(*server, &[P::Players])
                }
                // An operator can run any command from inside the game.
                D::Op | D::Deop => On(*server, &[P::Players, P::Command]),
            },
            Self::Whitelist { server, .. }
            | Self::Inventory { server, .. }
            | Self::Looks { server, .. }
            | Self::TakeItem { server, .. } => On(*server, &[P::Players]),
            Self::Command { server, .. } => On(*server, &[P::Command]),
            Self::Backups { server }
            | Self::CreateBackup { server }
            | Self::RestoreBackup { server, .. }
            | Self::DeleteBackup { server, .. }
            | Self::LockBackup { server, .. } => On(*server, &[P::Backups]),
            Self::Properties { server }
            | Self::SaveProperties { server, .. }
            | Self::Gamerules { server }
            | Self::SaveGamerules { server, .. }
            | Self::Tasks { server } => On(*server, &[P::Settings]),
            Self::DeleteTask { server, .. } => On(*server, &[P::Settings]),
            // A task can run any command, and turn the server on and off.
            Self::SaveTask { server, .. } | Self::RunTask { server, .. } => {
                On(*server, &[P::Settings, P::Command, P::Power])
            }
            Self::Search { server, kind, .. } | Self::Versions { server, kind, .. } => match kind {
                Kind::Mod => On(*server, &[P::Content]),
                Kind::Datapack => On(*server, &[P::Worlds]),
            },
            Self::Content { server }
            | Self::ContentUpdates { server }
            | Self::Install { server, .. }
            | Self::UpdateContent { server, .. }
            | Self::EnableContent { server, .. }
            | Self::RemoveContent { server, .. } => On(*server, &[P::Content]),
            Self::Worlds { server }
            | Self::UseWorld { server, .. }
            | Self::DeleteWorld { server, .. }
            | Self::Datapacks { server, .. }
            | Self::InstallDatapack { server, .. }
            | Self::RemoveDatapack { server, .. } => On(*server, &[P::Worlds]),
            Self::Files { server, .. }
            | Self::ReadFile { server, .. }
            | Self::WriteFile { server, .. }
            | Self::CreateFile { server, .. }
            | Self::RenameFile { server, .. }
            | Self::DeleteFile { server, .. } => On(*server, &[P::Files]),
            // The memory and processor are the owner's, and so are the
            // licences, the new servers and the notices about all of them.
            Self::Startup { .. }
            | Self::SaveStartup { .. }
            | Self::Creating
            | Self::GameVersions { .. }
            | Self::CreateServer { .. }
            | Self::InstallServer { .. }
            | Self::AcceptEula { .. }
            | Self::GameFiles { .. }
            | Self::Manage { .. }
            | Self::Notices { .. } => Never,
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
            Self::Manage { room, key } => is_room(room) && read_key(key).is_some(),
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
            Self::GameFiles { name, .. } => is_name(name),
            Self::Files { folder, .. } => folder.is_empty() || is_path(folder),
            Self::ReadFile { path, .. } | Self::DeleteFile { path, .. } => is_path(path),
            Self::WriteFile {
                path,
                text,
                revision,
                ..
            } => is_path(path) && text.len() <= LONGEST_FILE && is_id(revision),
            Self::CreateFile { folder, name, .. } => {
                (folder.is_empty() || is_path(folder)) && is_name(name)
            }
            Self::RenameFile { path, name, .. } => is_path(path) && is_name(name),
            Self::Inventory { name, .. } => name.len() <= 64,
            Self::Looks {
                items,
                enchantments,
                ..
            } => {
                items.len() <= 400
                    && enchantments.len() <= 200
                    && items.iter().chain(enchantments).all(|id| is_item(id))
            }
            Self::TakeItem {
                name, place, item, ..
            } => name.len() <= 64 && is_id(place) && is_item(item),
            Self::GameVersions { kind } => is_id(kind),
            Self::CreateServer {
                name,
                kind,
                version,
                ram_mb,
                ..
            } => {
                !name.trim().is_empty()
                    && name.chars().count() <= 60
                    && !name.contains(char::is_control)
                    && is_id(kind)
                    && is_plain(version)
                    && !version.contains("..")
                    && (512..=1_048_576).contains(ram_mb)
            }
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

/// A way from the server folder, always downwards.
fn is_path(text: &str) -> bool {
    text.len() <= 1000 && text.split('/').all(is_name)
}

/// Like `minecraft:oak_log`; those of a mod can have folders.
fn is_item(id: &str) -> bool {
    !id.contains("..") && id.split('/').all(is_plain)
}

/// The name of a room, as `Keys::room` makes them.
fn is_room(text: &str) -> bool {
    URL_SAFE_NO_PAD.decode(text).is_ok_and(|r| r.len() == 16)
}

pub fn write_key(key: &[u8; 32]) -> String {
    URL_SAFE_NO_PAD.encode(key)
}

/// A public key, as it travels in a message.
pub fn read_key(text: &str) -> Option<[u8; 32]> {
    URL_SAFE_NO_PAD.decode(text).ok()?.try_into().ok()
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
    /// The greeting of a guest's device the PC does not know yet.
    Guest {
        badge: String,
        /// The end of an invitation link made here, with which they enter
        /// without waiting for anybody.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link: Option<String>,
    },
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
        /// Only for a guest: the servers they may use.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        guest: Option<Vec<Grant>>,
    },
    Role {
        role: Role,
    },
    /// What a guest may do has changed.
    Access {
        guest: Vec<Grant>,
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
    fn guests_need_each_permission_in_that_server() {
        use Permission::*;
        for (text, needs) in [
            (r#"{"do":"servers"}"#, ForGuest::Always),
            (r#"{"do":"usage","server":1}"#, ForGuest::On(1, &[])),
            (
                r#"{"do":"console","server":2}"#,
                ForGuest::On(2, &[Console]),
            ),
            (
                r#"{"do":"command","server":1,"text":"op me"}"#,
                ForGuest::On(1, &[Command]),
            ),
            (
                r#"{"do":"player","server":1,"action":"kick","name":"A"}"#,
                ForGuest::On(1, &[Players]),
            ),
            (
                r#"{"do":"player","server":1,"action":"op","name":"A"}"#,
                ForGuest::On(1, &[Players, Command]),
            ),
            (
                r#"{"do":"runTask","server":1,"id":2}"#,
                ForGuest::On(1, &[Settings, Command, Power]),
            ),
            (
                r#"{"do":"search","server":1,"kind":"datapack","query":"","offset":0}"#,
                ForGuest::On(1, &[Worlds]),
            ),
            (r#"{"do":"startup","server":1}"#, ForGuest::Never),
            (r#"{"do":"acceptEula","server":1}"#, ForGuest::Never),
            (r#"{"do":"creating"}"#, ForGuest::Never),
            (r#"{"do":"notices","to":null}"#, ForGuest::Never),
        ] {
            assert_eq!(read(text).map(|r| r.for_guest()), Some(needs), "{text}");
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
    fn files_are_only_reached_downwards() {
        let open = |path: &str| Request::ReadFile {
            server: 1,
            path: path.to_string(),
        };
        assert!(open("plugins/Essentials X/config.yml").is_sane());
        for bad in [
            "",
            "/etc/passwd",
            "../a",
            "a/../b",
            "a//b",
            "a/",
            "a\\b",
            "a\nb",
        ] {
            assert!(!open(bad).is_sane(), "{bad:?}");
        }
        let save = |size: usize| Request::WriteFile {
            server: 1,
            path: "a.yml".to_string(),
            text: "a".repeat(size),
            revision: "abc".to_string(),
        };
        assert!(save(LONGEST_FILE).is_sane() && !save(LONGEST_FILE + 1).is_sane());
        assert_eq!(save(1).needs(), Role::Admin);
        let new = r#"{"do":"createFile","server":1,"folder":"","name":"a.yml","isFolder":false}"#;
        assert!(read(new).is_some_and(|r| r.is_sane()));
    }

    #[test]
    fn a_new_server_says_whether_the_licence_was_accepted() {
        let text = r#"{"do":"createServer","name":"Mine","kind":"Paper","version":"1.21.4","ramMb":2048,"eula":true}"#;
        let new = read(text).unwrap();
        assert!(new.is_sane() && new.needs() == Role::Admin);
        assert_eq!(read(&text.replace(r#","eula":true"#, "")), None);
        for (good, bad) in [
            ("1.21.4", "../../x"),
            ("1.21.4", "1.21?a=b"),
            ("Mine", " "),
            ("2048", "1"),
            ("Paper", "a/b"),
        ] {
            let new = read(&text.replace(good, bad)).unwrap();
            assert!(!new.is_sane(), "{bad}");
        }
    }

    #[test]
    fn items_are_identifiers() {
        let take = |place: &str, item: &str| Request::TakeItem {
            server: 1,
            name: "Alex".to_string(),
            place: place.to_string(),
            slot: 0,
            item: item.to_string(),
        };
        assert!(take("inventory", "minecraft:oak_log").is_sane());
        assert!(take("head", "mod:tools/axe").is_sane());
        assert!(!take("inventory", "a b").is_sane());
        assert!(!take("inventory", "../a").is_sane());
        assert!(!take("a b", "a").is_sane());
        assert_eq!(take("head", "a").needs(), Role::Admin);
        let look = r#"{"do":"inventory","server":1,"name":"Alex"}"#;
        assert_eq!(read(look).map(|r| r.needs()), Some(Role::Moderate));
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
