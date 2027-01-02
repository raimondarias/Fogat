//! What a friend needs to join a server, as the invitation page shows it.
//!
//! Anybody can change their own Fogat, so nothing here is trusted: whoever
//! receives one tidies it, and the page only ever shows it as text.

use crate::design::{self, Design};
use serde::{Deserialize, Serialize};

/// The page, below the domain. It is static: it asks for the rest.
pub const PAGE: &str = "join";
pub const MOST_MODS: usize = 1000;
const LONGEST_TEXT: usize = 80;
const LONGEST_ADDRESS: usize = 260;
const KINDS: &[&str] = &[
    "Vanilla",
    "Paper",
    "Purpur",
    "Leaf",
    "Arclight",
    "Spigot",
    "Folia",
    "Sponge",
    "Fabric",
    "Quilt",
    "Forge",
    "NeoForge",
    "Soulshale",
    "Horizon",
    "Bedrock",
    "Endstone",
    "Altay",
    "Chorus",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Invitation {
    pub name: String,
    pub kind: String,
    /// Of Minecraft.
    pub version: String,
    /// The exact loader that the server runs.
    pub loader: Option<String>,
    /// Addresses to join, with their port when it is not the usual one.
    pub java: Option<String>,
    pub bedrock: Option<String>,
    /// Versions on Modrinth.
    pub mods: Vec<String>,
    /// The ones that are not there, by name: they cannot be downloaded.
    pub others: Vec<String>,
    /// How its owner wants the page to look; nothing for the usual one.
    #[serde(
        deserialize_with = "design::lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub design: Option<Design>,
    /// Who is playing now, only if the page shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub players: Option<Players>,
    /// Whether there is a web map at `/map/`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub map: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Players {
    pub online: u32,
    /// Nothing when it is not known.
    #[serde(default)]
    pub most: Option<u32>,
}

fn text(raw: &str) -> String {
    design::clean(raw, LONGEST_TEXT, false)
}

fn is_version(raw: &str) -> bool {
    (1..=64).contains(&raw.len())
        && raw
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-+_ ".contains(&c))
}

fn is_address(raw: &str) -> bool {
    (1..=LONGEST_ADDRESS).contains(&raw.len())
        && raw
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-:[]".contains(&c))
}

/// How Modrinth names a version.
pub fn is_mod_id(raw: &str) -> bool {
    (6..=16).contains(&raw.len()) && raw.bytes().all(|c| c.is_ascii_alphanumeric())
}

impl Invitation {
    /// Only what has the form it should; nothing if it makes no sense.
    pub fn tidy(mut self) -> Option<Self> {
        if !KINDS.contains(&self.kind.as_str()) || !is_version(&self.version) {
            return None;
        }
        self.name = text(&self.name);
        self.loader = self.loader.filter(|v| is_version(v));
        self.java = self.java.filter(|a| is_address(a));
        self.bedrock = self.bedrock.filter(|a| is_address(a));
        self.mods.retain(|id| is_mod_id(id));
        self.mods.truncate(MOST_MODS);
        self.others.truncate(MOST_MODS);
        for other in &mut self.others {
            *other = text(other);
        }
        self.others.retain(|other| !other.is_empty());
        self.design = self.design.map(Design::tidy);
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_has_the_right_form_passes() {
        let raw = Invitation {
            name: "  My\n \u{202e}server ".into(),
            kind: "Fabric".into(),
            version: "1.21.1".into(),
            loader: Some("0.16.9\"><script>".into()),
            java: Some("mine.xero.lol".into()),
            bedrock: Some("javascript:alert(1)//".into()),
            mods: vec!["AANobbMI".into(), "../../x".into(), "".into()],
            others: vec!["\u{200b}".into(), "x".repeat(300)],
            ..Invitation::default()
        };
        let clean = raw.clone().tidy().unwrap();
        assert_eq!(clean.name, "My server");
        assert_eq!(clean.loader, None);
        assert_eq!(clean.java.as_deref(), Some("mine.xero.lol"));
        assert_eq!(clean.bedrock, None);
        assert_eq!(clean.mods, ["AANobbMI"]);
        assert_eq!(clean.others, ["x".repeat(80)]);
        let other = Invitation {
            kind: "Bank".into(),
            ..raw
        };
        assert_eq!(other.tidy(), None);
        for kind in ["Leaf", "Arclight", "Spigot", "Folia", "Sponge"] {
            let one = Invitation {
                kind: kind.into(),
                version: "1.21.4".into(),
                ..Invitation::default()
            };
            assert!(one.tidy().is_some(), "{kind}");
        }
    }

    #[test]
    fn a_design_from_the_future_does_not_spoil_the_invitation() {
        let raw =
            r#"{"kind":"Paper","version":"1.21.1","java":"a.xero.lol","design":{"blocks":7}}"#;
        let clean = serde_json::from_str::<Invitation>(raw)
            .unwrap()
            .tidy()
            .unwrap();
        assert_eq!(clean.design, None);
        assert_eq!(clean.java.as_deref(), Some("a.xero.lol"));
        // Older pages and launchers get what they always got.
        let text = serde_json::to_string(&clean).unwrap();
        assert!(!text.contains("design") && !text.contains("map") && !text.contains("players"));
    }
}
