//! What the QR code carries. It goes after the `#` of the link, which phones
//! never send to the web server.

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;

#[derive(Clone, PartialEq, Eq)]
pub struct Invite {
    pub room: String,
    /// The PC's public key.
    pub pc: [u8; 32],
    /// Works once and for a short time.
    pub code: [u8; 32],
}

impl Invite {
    pub fn link(&self, site: &str) -> String {
        let (pc, code) = (B64.encode(self.pc), B64.encode(self.code));
        format!("{site}/#1.{}.{pc}.{code}", self.room)
    }

    /// Reads a whole link, or only what follows its `#`.
    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        let mut parts = text.rsplit_once('#').map_or(text, |(_, t)| t).split('.');
        let (version, room) = (parts.next()?, parts.next()?);
        let key = |t: &str| B64.decode(t).ok()?.try_into().ok();
        let (pc, code) = (key(parts.next()?)?, key(parts.next()?)?);
        let valid = version == "1" && parts.next().is_none();
        let valid = valid && B64.decode(room).is_ok_and(|r| r.len() == 16);
        valid.then(|| Self {
            room: room.to_string(),
            pc,
            code,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_read_back_and_a_cut_one_is_not() {
        let invite = Invite {
            room: B64.encode([7; 16]),
            pc: [1; 32],
            code: [2; 32],
        };
        let link = invite.link("https://example.com");
        assert!(Invite::read(&format!(" {link}\n")) == Some(invite.clone()));
        assert!(Invite::read(link.split('#').nth(1).unwrap()) == Some(invite));
        for bad in [&link[..link.len() - 1], "", "#1.a.b.c", "https://x.com/"] {
            assert!(Invite::read(bad).is_none(), "{bad}");
        }
        assert!(Invite::read(&format!("{link}.x")).is_none());
        assert!(Invite::read(&link.replace("#1.", "#2.")).is_none());
    }
}
