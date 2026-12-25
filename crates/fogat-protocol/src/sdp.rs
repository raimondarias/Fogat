//! Changes only the network addresses of a session description. Fingerprints and the signed
//! identity stay as they are: the game's encryption goes from the player to the server.
use std::net::{IpAddr, SocketAddr};

pub fn value<'a>(sdp: &'a str, key: &str) -> Option<&'a str> {
    sdp.lines().find_map(|l| l.strip_prefix(key)).map(str::trim)
}

/// UDP addresses the server really listens on.
pub fn hosts(sdp: &str) -> Vec<SocketAddr> {
    sdp.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.strip_prefix("a=candidate:")?.split_whitespace().collect();
            if f.len() < 8 || !f[2].eq_ignore_ascii_case("udp") || f[7] != "host" {
                return None;
            }
            Some(SocketAddr::new(f[4].parse().ok()?, f[5].parse().ok()?))
        })
        .collect()
}

/// Leaves `at` as the only address of the description.
pub fn with_address(sdp: &str, at: SocketAddr) -> String {
    let family = if at.is_ipv4() { "IP4" } else { "IP6" };
    let mut out = String::with_capacity(sdp.len());
    let mut placed = false;
    for line in sdp.lines() {
        if line.starts_with("a=candidate:") {
            if !placed {
                out += &format!(
                    "a=candidate:1 1 UDP 2122260223 {} {} typ host\r\n",
                    at.ip(),
                    at.port()
                );
                placed = true;
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("m=application ") {
            let rest = rest.split_once(' ').map_or("", |r| r.1);
            out += &format!("m=application {} {rest}\r\n", at.port());
        } else if line.starts_with("c=IN ") {
            out += &format!("c=IN {family} {}\r\n", at.ip());
        } else {
            out += line;
            out += "\r\n";
        }
    }
    out
}

/// Hides where the player is and makes the server wait for them to come through the edge.
/// 192.0.2.0/24 is reserved for documentation and leads nowhere.
pub fn without_player_address(sdp: &str) -> String {
    with_address(sdp, SocketAddr::new(IpAddr::from([192, 0, 2, 1]), 9))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = "v=0\r\na=fingerprint:sha-256 AA\r\na=identity:signed\r\nm=application 19141 UDP/DTLS/SCTP webrtc-datachannel\r\nc=IN IP4 192.168.1.5\r\na=ice-ufrag:gw+l\r\na=candidate:3 1 UDP 5 fd7a::1 19141 typ host\r\na=candidate:1 1 UDP 4 192.168.1.5 19141 typ host\r\na=end-of-candidates\r\n";

    #[test]
    fn only_addresses_change() {
        let new = with_address(ANSWER, "203.0.113.7:19132".parse().unwrap());
        assert_eq!(hosts(&new), ["203.0.113.7:19132".parse().unwrap()]);
        assert!(!new.contains("192.168.1.5") && !new.contains("fd7a::1"));
        assert!(new.contains(
            "m=application 19132 UDP/DTLS/SCTP webrtc-datachannel\r\nc=IN IP4 203.0.113.7\r\n"
        ));
        for kept in [
            "a=fingerprint:sha-256 AA",
            "a=identity:signed",
            "a=ice-ufrag:gw+l",
            "a=end-of-candidates",
        ] {
            assert!(new.contains(kept), "{kept}");
        }
        assert_eq!(hosts(ANSWER).len(), 2);
        assert_eq!(value(ANSWER, "a=ice-ufrag:"), Some("gw+l"));
    }

    #[test]
    fn the_player_stays_hidden() {
        assert!(!without_player_address(ANSWER).contains("192.168"));
    }
}
