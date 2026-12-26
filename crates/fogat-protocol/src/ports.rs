//! Ports of the Internet that belong to one server, for what does not say which
//! name it is looking for: voice chats and other mods and plugins.

use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

pub const RANGE: RangeInclusive<u16> = 27000..=27999;
pub const PER_NAME: usize = 3;
/// Paths of these ports carry this mark, and the port before each packet that
/// goes to the PC.
pub const FLOW: u32 = 0x8000_0000;

/// A port and the name it belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Port {
    pub port: u16,
    pub name: String,
}

/// A port that its PC wants open now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opening {
    pub port: u16,
    pub tcp: bool,
    pub udp: bool,
}

pub fn mark(port: u16, data: &[u8]) -> Vec<u8> {
    [&port.to_be_bytes(), data].concat()
}

pub fn unmark(data: &[u8]) -> Option<(u16, &[u8])> {
    let (port, data) = data.split_first_chunk()?;
    Some((u16::from_be_bytes(*port), data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packet_says_its_port() {
        assert_eq!(unmark(&mark(27014, b"hi")), Some((27014, &b"hi"[..])));
        assert_eq!(unmark(&mark(27014, b"")), Some((27014, &b""[..])));
        assert_eq!(unmark(b"x"), None);
    }
}
