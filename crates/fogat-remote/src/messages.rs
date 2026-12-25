//! What a phone may ask and what the PC tells it, as JSON inside the channel.

use serde::{Deserialize, Serialize};
use serde_json::Value;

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
            Self::Console { .. } => Moderate,
            Self::Power { action, .. } => match action {
                Power::Start | Power::Stop | Power::Restart => Moderate,
                Power::Kill => Admin,
            },
            Self::Player { action, .. } => match action {
                P::Message | P::Kick | P::Ban | P::Pardon | P::Allow | P::Disallow => Moderate,
                P::Op | P::Deop => Admin,
            },
            Self::Command { .. } | Self::CreateBackup { .. } | Self::RestoreBackup { .. } => Admin,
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
            Self::RestoreBackup { file, .. } => file.len() <= 200,
            Self::Notices { to: Some(s) } => {
                s.endpoint.len() <= 1000 && s.p256dh.len() <= 200 && s.auth.len() <= 100
            }
            _ => true,
        }
    }
}

/// From the phone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Up {
    Hello,
    Ping,
    Ask { id: u32, request: Request },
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
}
