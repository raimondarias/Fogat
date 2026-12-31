//! What goes between the players and the server.

use fogat_protocol::sdp;
use std::io::{BufRead, Read, Write};
use std::net::SocketAddr;

const LONGEST: usize = 1 << 20;

fn wrong(what: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, what)
}

fn line(from: &mut impl BufRead) -> std::io::Result<String> {
    let mut text = Vec::new();
    from.take(16 * 1024).read_until(b'\n', &mut text)?;
    String::from_utf8(text).map_err(|_| wrong("not text"))
}

fn chunked(from: &mut impl BufRead) -> std::io::Result<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let size = line(from)?;
        let size = size.trim().split(';').next().unwrap_or_default();
        let size = usize::from_str_radix(size, 16).map_err(|_| wrong("chunk"))?;
        if body.len() + size > LONGEST {
            return Err(wrong("too long"));
        }
        if size == 0 {
            while !line(from)?.trim().is_empty() {}
            return Ok(body);
        }
        let start = body.len();
        body.resize(start + size, 0);
        from.read_exact(&mut body[start..])?;
        line(from)?;
    }
}

/// Copies the answers of the server to a player. The server says that the game
/// goes on at the address it has inside; the player has to go on to `at`, the
/// one where it already found it.
pub fn replies(
    from: &mut impl BufRead,
    to: &mut impl Write,
    at: SocketAddr,
) -> std::io::Result<()> {
    loop {
        let first = line(from)?;
        if first.is_empty() {
            return Ok(());
        }
        let (mut head, mut length, mut in_chunks) = (first.clone(), None, false);
        let mut describes = false;
        loop {
            let one = line(from)?;
            if one.trim().is_empty() {
                break;
            }
            if head.len() + one.len() > LONGEST {
                return Err(wrong("too long"));
            }
            let (name, value) = one.split_once(':').ok_or_else(|| wrong("header"))?;
            let value = value.trim().to_ascii_lowercase();
            match name.trim().to_ascii_lowercase().as_str() {
                "content-length" => {
                    length = Some(value.parse::<usize>().map_err(|_| wrong("length"))?);
                    continue;
                }
                "transfer-encoding" if value == "chunked" => {
                    in_chunks = true;
                    continue;
                }
                "content-type" => describes = value.starts_with("application/sdp"),
                _ => {}
            }
            head += &one;
        }
        let status = first.split_whitespace().nth(1).unwrap_or_default();
        let empty = status.starts_with('1') || matches!(status, "204" | "304");
        let mut body = if in_chunks {
            chunked(from)?
        } else if let Some(length) = length {
            if length > LONGEST {
                return Err(wrong("too long"));
            }
            let mut body = vec![0; length];
            from.read_exact(&mut body)?;
            body
        } else {
            to.write_all(head.as_bytes())?;
            to.write_all(b"\r\n")?;
            to.flush()?;
            if empty && status != "101" {
                continue;
            }
            // Until it closes, or something that is no longer HTTP.
            return std::io::copy(from, to).map(|_| ());
        };
        // Some servers do not say what it is.
        if describes || body.starts_with(b"v=0") {
            if let Ok(text) = std::str::from_utf8(&body) {
                body = sdp::with_address(text, at).into_bytes();
            }
        }
        to.write_all(format!("{head}Content-Length: {}\r\n\r\n", body.len()).as_bytes())?;
        to.write_all(&body)?;
        to.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn through(said: &str) -> std::io::Result<String> {
        let mut out = Vec::new();
        let at = "192.168.1.5:19140".parse().unwrap();
        replies(&mut said.as_bytes(), &mut out, at)?;
        Ok(String::from_utf8(out).unwrap())
    }

    #[test]
    fn only_the_address_of_the_game_changes() {
        let body = "v=0\r\na=fingerprint:sha-256 AA\r\nm=application 19132 UDP/DTLS/SCTP webrtc-datachannel\r\nc=IN IP4 10.0.0.2\r\na=candidate:1 1 UDP 5 10.0.0.2 19132 typ host\r\n";
        let plain = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/sdp\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let parts = format!(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Type: application/sdp\r\n\r\n5\r\n{}\r\n{:x}\r\n{}\r\n0\r\n\r\n",
            &body[..5],
            body.len() - 5,
            &body[5..]
        );
        for said in [&plain, &parts] {
            let heard = through(said).unwrap();
            assert!(!heard.contains("10.0.0.2"), "{heard}");
            assert!(heard.contains("192.168.1.5 19140 typ host"), "{heard}");
            assert!(heard.contains("sha-256 AA"), "{heard}");
            let (head, body) = heard.split_once("\r\n\r\n").unwrap();
            assert!(head.ends_with(&format!("Content-Length: {}", body.len())));
        }
        // The next one of the same connection too.
        let two = through(&format!("{plain}{plain}")).unwrap();
        assert_eq!(two.matches("192.168.1.5 19140").count(), 2);
    }

    #[test]
    fn the_rest_goes_as_it_is() {
        let status = "HTTP/1.1 200 OK\r\nX: 1\r\nContent-Length: 2\r\n\r\nhi";
        assert_eq!(through(status).unwrap(), status);
        let until_the_end = "HTTP/1.1 200 OK\r\nX: 1\r\n\r\nall of this";
        assert_eq!(through(until_the_end).unwrap(), until_the_end);
        let none = "HTTP/1.1 204 No Content\r\n\r\n";
        assert_eq!(
            through(&format!("{none}{status}")).unwrap(),
            format!("{none}{status}")
        );
        assert!(through("HTTP/1.1 200 OK\r\nContent-Length: 99999999\r\n\r\n").is_err());
        assert_eq!(through("").unwrap(), "");
    }
}
