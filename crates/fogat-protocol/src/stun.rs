//! The little of STUN (RFC 8489) needed to know whose session a packet belongs to.
use hmac::{Hmac, Mac};
use sha1::Sha1;

const COOKIE: [u8; 4] = [0x21, 0x12, 0xA4, 0x42];

pub fn is_stun(p: &[u8]) -> bool {
    p.len() >= 20 && p[0] < 4 && p[4..8] == COOKIE
}

fn attributes(p: &[u8]) -> impl Iterator<Item = (u16, usize, &[u8])> {
    let end = p.len().min(20 + u16::from_be_bytes([p[2], p[3]]) as usize);
    let mut at = 20;
    std::iter::from_fn(move || {
        let head = p.get(at..at + 4)?;
        let kind = u16::from_be_bytes([head[0], head[1]]);
        let len = u16::from_be_bytes([head[2], head[3]]) as usize;
        if at + 4 + len > end {
            return None;
        }
        let item = (kind, at, &p[at + 4..at + 4 + len]);
        at += 4 + len.div_ceil(4) * 4;
        Some(item)
    })
}

/// The server's ufrag in a binding request: USERNAME is "receiver:sender".
pub fn server_ufrag(p: &[u8]) -> Option<&str> {
    if !is_stun(p) || p[..2] != [0x00, 0x01] {
        return None;
    }
    let (_, _, name) = attributes(p).find(|a| a.0 == 0x0006)?;
    std::str::from_utf8(name).ok()?.split_once(':').map(|n| n.0)
}

/// Checks MESSAGE-INTEGRITY, so nobody can take over a session just by knowing its ufrag.
pub fn is_signed_with(p: &[u8], password: &str) -> bool {
    let Some((_, at, mac)) = attributes(p).find(|a| a.0 == 0x0008) else {
        return false;
    };
    let mut signed = p[..at].to_vec();
    signed[2..4].copy_from_slice(&((at - 20 + 24) as u16).to_be_bytes());
    let Ok(mut check) = Hmac::<Sha1>::new_from_slice(password.as_bytes()) else {
        return false;
    };
    check.update(&signed);
    check.verify_slice(mac).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    // RFC 5769, section 2.1
    const SAMPLE: &str = "000100582112a442b7e7a701bc34d686fa87dfae802200105354554e207465737420636c69656e74002400046e0001ff80290008932ff9b151263b36000600096576746a3a68367659202020000800149aeaa70cbfd8cb56781ef2b5b2d3f249c1b571a280280004e57a3bcf";

    fn sample() -> Vec<u8> {
        (0..SAMPLE.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&SAMPLE[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn reads_the_rfc_sample() {
        let p = sample();
        assert_eq!(server_ufrag(&p), Some("evtj"));
        assert!(is_signed_with(&p, "VOkJxbRl1RmTxUk/WvJxBt"));
        assert!(!is_signed_with(&p, "other"));
    }

    #[test]
    fn broken_packets_never_panic() {
        let p = sample();
        for n in 0..p.len() {
            let _ = server_ufrag(&p[..n]);
            if is_stun(&p[..n]) {
                let _ = is_signed_with(&p[..n], "x");
            }
            let mut q = p.clone();
            q[n] = 0xff;
            let _ = server_ufrag(&q);
            if is_stun(&q) {
                let _ = is_signed_with(&q, "x");
            }
        }
    }
}
