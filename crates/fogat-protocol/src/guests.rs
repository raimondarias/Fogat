//! People who may use one server of somebody else's PC. auth.xero.lol only says
//! who is calling; the PC keeps what each person may do and decides it.

use crate::keys::{verify, Key};
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};

/// Only to introduce a new device, right after it was asked for.
pub const BADGE_SECONDS: u64 = 300;
/// The public key of auth.xero.lol, which signs the badges.
pub const ISSUER: &str = "I2cHLQ8iKOjYChgRastkyZXqbNAf1a8v7yeA3iWQjA0";
const MARK: &str = "fogat-guest-v1";

/// Says that whoever has this key signed in as this person, for one PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Badge {
    /// Their Discord id.
    pub person: String,
    pub name: String,
    /// The public key their browser made for this PC.
    pub key: String,
    pub room: String,
    pub expires: u64,
}

impl Badge {
    pub fn seal(&self, issuer: &Key) -> Option<String> {
        let body = B64.encode(serde_json::to_vec(self).ok()?);
        let signature = issuer.sign(format!("{MARK}\n{body}").as_bytes());
        Some(format!("{body}.{signature}"))
    }

    pub fn open(text: &str, issuer: &str, now: u64) -> Option<Self> {
        let (body, signature) = text.split_once('.')?;
        if !verify(issuer, format!("{MARK}\n{body}").as_bytes(), signature) {
            return None;
        }
        let badge: Self = serde_json::from_slice(&B64.decode(body).ok()?).ok()?;
        (badge.expires > now && is_person(&badge.person)).then_some(badge)
    }
}

/// The shape of a Discord id.
pub fn is_person(id: &str) -> bool {
    (15..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::Pass;

    fn key() -> Key {
        Key::from_text(&Key::generate().unwrap()).unwrap()
    }

    #[test]
    fn a_badge_only_opens_untouched_and_in_time() {
        let (issuer, other) = (key(), key());
        let badge = Badge {
            person: "123456789012345678".into(),
            name: "ana".into(),
            key: "k".into(),
            room: "r".into(),
            expires: 100,
        };
        let text = badge.seal(&issuer).unwrap();
        assert_eq!(Badge::open(&text, &issuer.public(), 99), Some(badge));
        assert_eq!(Badge::open(&text, &issuer.public(), 100), None);
        assert_eq!(Badge::open(&text, &other.public(), 99), None);
        let (body, _) = text.split_once('.').unwrap();
        // The same words signed as something else are not a badge.
        let signed = issuer.sign(format!("fogat-pass-v1\n{body}").as_bytes());
        assert_eq!(
            Badge::open(&format!("{body}.{signed}"), &issuer.public(), 99),
            None
        );
        assert_eq!(Pass::open(&text, &issuer.public(), 99), None);
    }

    #[test]
    fn a_person_is_a_discord_id() {
        assert!(is_person("123456789012345678"));
        for bad in ["", "1234", "12345678901234567a", "123456789012345678901"] {
            assert!(!is_person(bad), "{bad}");
        }
    }
}
