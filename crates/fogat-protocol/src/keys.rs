//! The PC's own key and the passes signed for it. The key never leaves the PC:
//! it signs each request and each connection, so a stolen pass is useless.
//! Signatures are Ed25519, from the `ring` library.

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use ring::digest::{digest, SHA256};
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// Seconds a request's clock may differ from the server's.
pub const CLOCK_MARGIN: u64 = 120;
/// Label of the TLS exporter that ties a proof to one connection.
pub const EXPORTER: &[u8] = b"EXPORTER-fogat-edge-v1";

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub struct Key(Ed25519KeyPair);

impl Key {
    /// A new key, as the text to keep in the system's secure storage.
    pub fn generate() -> Option<String> {
        let made = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).ok()?;
        Some(B64.encode(made.as_ref()))
    }

    pub fn from_text(text: &str) -> Option<Self> {
        Ed25519KeyPair::from_pkcs8(&B64.decode(text.trim()).ok()?)
            .ok()
            .map(Self)
    }

    /// Identifies the PC. It is not a secret.
    pub fn public(&self) -> String {
        B64.encode(self.0.public_key().as_ref())
    }

    pub fn sign(&self, what: &[u8]) -> String {
        B64.encode(self.0.sign(what).as_ref())
    }
}

pub fn is_public_key(text: &str) -> bool {
    B64.decode(text).is_ok_and(|k| k.len() == 32)
}

pub fn verify(public: &str, what: &[u8], signature: &str) -> bool {
    match (B64.decode(public), B64.decode(signature)) {
        (Ok(k), Ok(s)) => UnparsedPublicKey::new(&ED25519, k).verify(what, &s).is_ok(),
        _ => false,
    }
}

/// What a PC signs to make a request to auth.xero.lol.
pub fn request_text(method: &str, path: &str, time: u64, body: &[u8]) -> Vec<u8> {
    let body = B64.encode(digest(&SHA256, body).as_ref());
    format!("fogat-request-v1\n{method}\n{path}\n{time}\n{body}").into_bytes()
}

/// What a PC signs to prove, on one connection, that the pass is its own.
pub fn connection_text(exporter: &[u8]) -> Vec<u8> {
    [b"fogat-connection-v1\n", exporter].concat()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pass {
    pub device: String,
    pub names: Vec<String>,
    #[serde(default)]
    pub ports: Vec<crate::ports::Port>,
    pub expires: u64,
}

impl Pass {
    pub fn seal(&self, issuer: &Key) -> Option<String> {
        let body = B64.encode(serde_json::to_vec(self).ok()?);
        let signature = issuer.sign(format!("fogat-pass-v1\n{body}").as_bytes());
        Some(format!("{body}.{signature}"))
    }

    pub fn open(text: &str, issuer: &str, now: u64) -> Option<Self> {
        let (body, signature) = text.split_once('.')?;
        if !verify(
            issuer,
            format!("fogat-pass-v1\n{body}").as_bytes(),
            signature,
        ) {
            return None;
        }
        let pass: Self = serde_json::from_slice(&B64.decode(body).ok()?).ok()?;
        (pass.expires > now).then_some(pass)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> Key {
        Key::from_text(&Key::generate().unwrap()).unwrap()
    }

    #[test]
    fn a_pass_only_opens_untouched_and_in_time() {
        let (issuer, other) = (key(), key());
        let pass = Pass {
            device: other.public(),
            names: vec!["mine".into()],
            ports: Vec::new(),
            expires: 100,
        };
        let text = pass.seal(&issuer).unwrap();
        assert_eq!(Pass::open(&text, &issuer.public(), 99), Some(pass.clone()));
        assert_eq!(Pass::open(&text, &issuer.public(), 100), None);
        assert_eq!(Pass::open(&text, &other.public(), 99), None);
        let mut forged = pass;
        forged.names.push("yours".into());
        let body = B64.encode(serde_json::to_vec(&forged).unwrap());
        let signature = text.split_once('.').unwrap().1;
        assert_eq!(
            Pass::open(&format!("{body}.{signature}"), &issuer.public(), 99),
            None
        );
    }

    /// Passes and lists from before the ports keep working, both ways.
    #[test]
    fn older_passes_have_no_ports() {
        let old: Pass =
            serde_json::from_str(r#"{"device":"a","names":["b"],"expires":1}"#).unwrap();
        assert!(old.ports.is_empty());
    }

    #[test]
    fn a_signed_request_covers_all_of_it() {
        let k = key();
        let s = k.sign(&request_text("POST", "/v1/names", 5, b"a"));
        assert!(verify(
            &k.public(),
            &request_text("POST", "/v1/names", 5, b"a"),
            &s
        ));
        for other in [
            request_text("PUT", "/v1/names", 5, b"a"),
            request_text("POST", "/v1/name", 5, b"a"),
            request_text("POST", "/v1/names", 6, b"a"),
            request_text("POST", "/v1/names", 5, b"b"),
        ] {
            assert!(!verify(&k.public(), &other, &s));
        }
        assert!(!verify("no", b"a", "no"));
    }
}
