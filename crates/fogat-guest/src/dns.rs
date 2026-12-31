//! Every name the server asks for gets an address of its own that stays inside
//! this Linux. Whoever connects to it is taken to that name by Fogat.

use std::collections::HashMap;
use std::net::{Ipv4Addr, UdpSocket};
use std::sync::Mutex;

const A: u16 = 1;

#[derive(Default)]
struct Names {
    of: HashMap<String, Ipv4Addr>,
    at: HashMap<Ipv4Addr, String>,
}

pub struct Dns(Mutex<Names>);

impl Dns {
    pub fn new() -> Self {
        Self(Mutex::new(Names::default()))
    }

    pub fn name_of(&self, address: Ipv4Addr) -> Option<String> {
        self.0.lock().ok()?.at.get(&address).cloned()
    }

    fn address_of(&self, name: &str) -> Option<Ipv4Addr> {
        let mut names = self.0.lock().ok()?;
        if let Some(address) = names.of.get(name) {
            return Some(*address);
        }
        // 127.64.0.1 and on.
        let next = u32::try_from(names.of.len()).ok()? + 1;
        if next > 0xffff {
            return None;
        }
        let address = Ipv4Addr::from(0x7f40_0000 + next);
        names.of.insert(name.to_string(), address);
        names.at.insert(address, name.to_string());
        Some(address)
    }

    pub fn serve(&self, socket: &UdpSocket) {
        let mut buffer = [0u8; 1500];
        while let Ok((length, from)) = socket.recv_from(&mut buffer) {
            if let Some(answer) = self.answer(&buffer[..length]) {
                let _ = socket.send_to(&answer, from);
            }
        }
    }

    fn answer(&self, question: &[u8]) -> Option<Vec<u8>> {
        let (name, end) = name_in(question)?;
        let kind = u16::from_be_bytes([*question.get(end)?, *question.get(end + 1)?]);
        let asked = question.get(12..end + 4)?;
        // Only the ones of version 4: the others have no answer, without error.
        let address = (kind == A).then(|| self.address_of(&name)).flatten();
        let mut out = Vec::with_capacity(asked.len() + 28);
        out.extend_from_slice(&question[..2]);
        out.extend_from_slice(&[0x81, 0x80, 0, 1, 0, u8::from(address.is_some()), 0, 0, 0, 0]);
        out.extend_from_slice(asked);
        if let Some(address) = address {
            out.extend_from_slice(&[0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4]);
            out.extend_from_slice(&address.octets());
        }
        Some(out)
    }
}

/// The name asked for, and where it ends.
fn name_in(question: &[u8]) -> Option<(String, usize)> {
    let mut at = 12;
    let mut name = String::new();
    loop {
        let length = usize::from(*question.get(at)?);
        at += 1;
        if length == 0 {
            break;
        }
        if length > 63 || name.len() > 250 {
            return None;
        }
        if !name.is_empty() {
            name.push('.');
        }
        for byte in question.get(at..at + length)? {
            if !(byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')) {
                return None;
            }
            name.push(char::from(byte.to_ascii_lowercase()));
        }
        at += length;
    }
    (!name.is_empty()).then_some((name, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(name: &str, kind: u8) -> Vec<u8> {
        let mut out = vec![7, 9, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        for part in name.split('.') {
            out.push(part.len() as u8);
            out.extend_from_slice(part.as_bytes());
        }
        out.extend_from_slice(&[0, 0, kind, 0, 1]);
        out
    }

    #[test]
    fn each_name_has_its_address() {
        let dns = Dns::new();
        let first = dns.answer(&ask("Login.live.com", 1)).unwrap();
        assert_eq!(first[..2], [7, 9]);
        assert_eq!(first[first.len() - 4..], [127, 64, 0, 1]);
        let again = dns.answer(&ask("login.live.com", 1)).unwrap();
        assert_eq!(again[again.len() - 4..], [127, 64, 0, 1]);
        let other = dns.answer(&ask("example.com", 1)).unwrap();
        assert_eq!(other[other.len() - 4..], [127, 64, 0, 2]);
        assert_eq!(dns.name_of([127, 64, 0, 2].into()).unwrap(), "example.com");
        // Version 6: no error and no answer.
        assert_eq!(dns.answer(&ask("example.com", 28)).unwrap()[7], 0);
        assert!(dns.answer(&ask("exa mple.com", 1)).is_none());
        assert!(dns.answer(&[1, 2, 3]).is_none());
    }
}
