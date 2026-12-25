//! Notices for a phone with the app closed, through its browser's own service
//! (Web Push). The text is encrypted for that phone: the service cannot read
//! it, and the relay takes no part.

use crate::messages::Subscription;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_FIXED_SIGNING as ES256};
use std::time::Duration;
use web_push_native::p256::PublicKey;

const HOURS: u64 = 12;
/// The browsers' services. The address comes from the phone, so anything else
/// would let it send requests from this PC to wherever it wants.
const EXACT: &[&str] = &[
    "fcm.googleapis.com",
    "updates.push.services.mozilla.com",
    "web.push.apple.com",
];
const ENDINGS: &[&str] = &[
    ".push.apple.com",
    ".push.services.mozilla.com",
    ".notify.windows.com",
];

/// Identifies this PC to those services.
pub struct Sender(EcdsaKeyPair);

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Sent,
    /// The phone turned the notices off or no longer has the app.
    Gone,
    Failed,
}

impl Sender {
    pub fn generate() -> Option<Vec<u8>> {
        let made = EcdsaKeyPair::generate_pkcs8(&ES256, &SystemRandom::new()).ok()?;
        Some(made.as_ref().to_vec())
    }

    pub fn from_bytes(pkcs8: &[u8]) -> Option<Self> {
        EcdsaKeyPair::from_pkcs8(&ES256, pkcs8, &SystemRandom::new())
            .ok()
            .map(Self)
    }

    pub fn public(&self) -> String {
        B64.encode(self.0.public_key().as_ref())
    }

    /// The signed pass (RFC 8292) for one service.
    fn pass(&self, origin: &str, now: u64) -> Option<String> {
        let head = B64.encode(r#"{"typ":"JWT","alg":"ES256"}"#);
        let claims = serde_json::json!({
            "aud": origin, "exp": now + HOURS * 3600, "sub": "https://xero.lol",
        });
        let text = format!("{head}.{}", B64.encode(claims.to_string()));
        let signature = self.0.sign(&SystemRandom::new(), text.as_bytes()).ok()?;
        let signature = B64.encode(signature.as_ref());
        Some(format!("vapid t={text}.{signature}, k={}", self.public()))
    }

    pub async fn send(&self, to: &Subscription, text: &str) -> Outcome {
        self.try_send(to, text).await.unwrap_or(Outcome::Failed)
    }

    async fn try_send(&self, to: &Subscription, text: &str) -> Option<Outcome> {
        let origin = origin(&to.endpoint)?;
        let body = sealed(to, text)?;
        let client = reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(20))
            .build()
            .ok()?;
        let answer = client
            .post(&to.endpoint)
            .header(
                "Authorization",
                self.pass(&origin, fogat_protocol::keys::now())?,
            )
            .header("Content-Encoding", "aes128gcm")
            .header("Content-Type", "application/octet-stream")
            .header("TTL", (HOURS * 3600).to_string())
            .header("Urgency", "high")
            .body(body)
            .send()
            .await
            .ok()?;
        Some(match answer.status().as_u16() {
            200..=299 => Outcome::Sent,
            404 | 410 => Outcome::Gone,
            _ => Outcome::Failed,
        })
    }
}

fn sealed(to: &Subscription, text: &str) -> Option<Vec<u8>> {
    let key =
        PublicKey::from_sec1_bytes(&B64.decode(to.p256dh.trim_end_matches('=')).ok()?).ok()?;
    let auth = B64
        .decode(to.auth.trim_end_matches('='))
        .ok()?
        .try_into()
        .ok()?;
    web_push_native::encrypt(text.as_bytes().to_vec(), &key, &auth).ok()
}

/// `https://service` of an address, only if it is one of the known services.
fn origin(endpoint: &str) -> Option<String> {
    let url = reqwest::Url::parse(endpoint).ok()?;
    let host = url.host_str()?;
    let known = EXACT.contains(&host) || ENDINGS.iter().any(|e| host.ends_with(e));
    let plain = url.scheme() == "https" && url.port().is_none() && url.username().is_empty();
    (known && plain).then(|| format!("https://{host}"))
}

pub fn is_valid(to: &Subscription) -> bool {
    origin(&to.endpoint).is_some() && sealed(to, "x").is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{UnparsedPublicKey, ECDSA_P256_SHA256_FIXED};
    use web_push_native::p256::elliptic_curve::Generate;
    use web_push_native::p256::SecretKey;

    #[test]
    fn only_the_browsers_services_are_reached() {
        for good in [
            "https://fcm.googleapis.com/fcm/send/abc",
            "https://web.push.apple.com/abc",
            "https://wns2-par02p.notify.windows.com/w/?token=a",
        ] {
            assert!(origin(good).is_some(), "{good}");
        }
        for bad in [
            "http://fcm.googleapis.com/a",
            "https://fcm.googleapis.com:8443/a",
            "https://fcm.googleapis.com.evil.com/a",
            "https://evilpush.apple.com.net/",
            "https://notify.windows.com/",
            "https://a@fcm.googleapis.com/",
            "https://127.0.0.1/",
            "https://router.local/",
            "",
        ] {
            assert!(origin(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn only_that_phone_reads_the_notice() {
        let phone = SecretKey::generate();
        let to = Subscription {
            endpoint: "https://web.push.apple.com/a".into(),
            p256dh: B64.encode(phone.public_key().to_sec1_bytes()),
            auth: B64.encode([5; 16]),
        };
        assert!(is_valid(&to));
        let body = sealed(&to, "hello").unwrap();
        let got = web_push_native::decrypt(body.clone(), &phone, &[5; 16]).unwrap();
        assert_eq!(got, b"hello");
        assert!(web_push_native::decrypt(body, &SecretKey::generate(), &[5; 16]).is_err());
        assert!(!is_valid(&Subscription {
            auth: "x".into(),
            ..to
        }));
    }

    #[test]
    fn the_pass_is_signed_by_this_pc() {
        let sender = Sender::from_bytes(&Sender::generate().unwrap()).unwrap();
        let pass = sender.pass("https://web.push.apple.com", 100).unwrap();
        let (token, key) = pass
            .strip_prefix("vapid t=")
            .unwrap()
            .split_once(", k=")
            .unwrap();
        let (text, signature) = token.rsplit_once('.').unwrap();
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, B64.decode(key).unwrap())
            .verify(text.as_bytes(), &B64.decode(signature).unwrap())
            .unwrap();
        let claims = B64.decode(text.split_once('.').unwrap().1).unwrap();
        let claims: serde_json::Value = serde_json::from_slice(&claims).unwrap();
        assert_eq!(claims["aud"], "https://web.push.apple.com");
        assert_eq!(claims["exp"], 100 + 12 * 3600);
    }
}
