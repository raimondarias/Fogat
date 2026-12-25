//! How a PC and the relay talk. The relay joins a PC with its phones and only
//! moves sealed bytes: it learns identifiers, sizes and times, nothing else.
//!
//! PC: the relay sends a nonce, the PC signs it and then both exchange frames.
//! Phone: it sends the PC's room, gets `OPEN` or `OFFLINE`, and from there
//! every binary message is for that PC.

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use bytes::{BufMut, Bytes, BytesMut};
use ring::digest::{digest, SHA256};
use serde::{Deserialize, Serialize};

pub const PC_PATH: &str = "/relay/pc";
pub const PHONE_PATH: &str = "/relay/phone";
pub const OPEN: &str = "open";
pub const OFFLINE: &str = "offline";
/// The largest message, before its frame.
pub const LARGEST: usize = 34 * 1024;
/// Phones connected to one PC at the same time.
pub const PHONES: usize = 16;

/// Where phones find a PC. It comes from its key, so nobody can take another's.
pub fn room_of(public: &str) -> String {
    B64.encode(&digest(&SHA256, format!("fogat-room-v1\n{public}").as_bytes()).as_ref()[..16])
}

pub fn is_room(text: &str) -> bool {
    text.len() == 22 && B64.decode(text).is_ok_and(|r| r.len() == 16)
}

/// What a PC signs to prove, on one connection, that the room is its own.
pub fn hello_text(host: &str, nonce: &str) -> Vec<u8> {
    format!("fogat-relay-v1\n{host}\n{nonce}").into_bytes()
}

#[derive(Serialize, Deserialize)]
pub struct Hello {
    pub key: String,
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    /// A phone arrived.
    Opened(u32),
    Data(u32, Bytes),
    /// The phone left, or the PC sends it away.
    Closed(u32),
}

impl Frame {
    pub fn seal(&self) -> Bytes {
        let (kind, channel, data) = match self {
            Self::Opened(c) => (1, c, &Bytes::new()),
            Self::Data(c, d) => (2, c, d),
            Self::Closed(c) => (3, c, &Bytes::new()),
        };
        let mut out = BytesMut::with_capacity(5 + data.len());
        out.put_u8(kind);
        out.put_u32(*channel);
        out.put_slice(data);
        out.freeze()
    }

    pub fn open(mut raw: Bytes) -> Option<Self> {
        if raw.len() < 5 || raw.len() > LARGEST + 5 {
            return None;
        }
        let data = raw.split_off(5);
        let channel = u32::from_be_bytes([raw[1], raw[2], raw[3], raw[4]]);
        match raw[0] {
            1 if data.is_empty() => Some(Self::Opened(channel)),
            2 => Some(Self::Data(channel, data)),
            3 if data.is_empty() => Some(Self::Closed(channel)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_survive_the_trip_and_bad_ones_do_not() {
        for f in [
            Frame::Opened(7),
            Frame::Data(u32::MAX, Bytes::from_static(b"hello")),
            Frame::Closed(0),
        ] {
            assert_eq!(Frame::open(f.seal()), Some(f));
        }
        for bad in [&b""[..], b"\x02\0\0\0", b"\x01\0\0\0\0x", b"\x09\0\0\0\0"] {
            assert_eq!(Frame::open(Bytes::copy_from_slice(bad)), None);
        }
        assert_eq!(Frame::open(vec![2; LARGEST + 6].into()), None);
    }

    #[test]
    fn each_key_has_its_room() {
        let (a, b) = (room_of("a"), room_of("b"));
        assert!(is_room(&a) && a != b);
        assert!(!is_room("") && !is_room(&"*".repeat(22)));
    }
}
