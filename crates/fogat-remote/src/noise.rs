//! The encrypted channel, with the `snow` library (the Noise protocol).
//!
//! The phone always speaks first and already knows the PC's key, from the QR.
//! The first time it also mixes in the one-use code of that QR; afterwards its
//! own key is enough, if the PC still accepts it. Each message is numbered by
//! Noise, so a repeated, lost or reordered one ends the session.

use snow::{params::NoiseParams, Builder, HandshakeState, TransportState};

const PAIRING: &str = "Noise_IKpsk1_25519_ChaChaPoly_BLAKE2s";
const RETURNING: &str = "Noise_IK_25519_ChaChaPoly_BLAKE2s";
/// Bytes of a message in each sealed piece.
const PIECE: usize = 32 * 1024;
const TAG: usize = 16;

/// The channel is not to be trusted any more. It never says why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Broken;

impl From<snow::Error> for Broken {
    fn from(_: snow::Error) -> Self {
        Self
    }
}

pub type Key = [u8; 32];

pub struct Pair {
    pub private: Key,
    pub public: Key,
}

fn params(pairing: bool) -> Result<NoiseParams, Broken> {
    Ok(if pairing { PAIRING } else { RETURNING }.parse()?)
}

/// A new key of its own for a PC or a phone.
pub fn new_pair() -> Result<Pair, Broken> {
    let made = Builder::new(params(false)?).generate_keypair()?;
    Ok(Pair {
        private: made.private.try_into().map_err(|_| Broken)?,
        public: made.public.try_into().map_err(|_| Broken)?,
    })
}

fn build(
    mine: &Key,
    theirs: Option<&Key>,
    room: &str,
    code: Option<&Key>,
) -> Result<HandshakeState, Broken> {
    let prologue = format!("fogat-remote-v1\n{room}");
    let mut builder = Builder::new(params(code.is_some())?)
        .local_private_key(mine)?
        .prologue(prologue.as_bytes())?;
    if let Some(code) = code {
        builder = builder.psk(1, code)?;
    }
    Ok(match theirs {
        Some(key) => builder.remote_public_key(key)?.build_initiator()?,
        None => builder.build_responder()?,
    })
}

/// The phone's side, waiting for the PC's answer.
pub struct Calling(HandshakeState);

impl Calling {
    /// Returns also the first message for the PC.
    pub fn start(
        mine: &Key,
        pc: &Key,
        room: &str,
        code: Option<&Key>,
        name: &str,
    ) -> Result<(Self, Vec<u8>), Broken> {
        let mut state = build(mine, Some(pc), room, code)?;
        let mut out = vec![0; name.len() + 256];
        let used = state.write_message(name.as_bytes(), &mut out[1..])?;
        out[0] = u8::from(code.is_some());
        out.truncate(used + 1);
        Ok((Self(state), out))
    }

    pub fn finish(mut self, answer: &[u8]) -> Result<Session, Broken> {
        let mut payload = vec![0; answer.len()];
        self.0.read_message(answer, &mut payload)?;
        Session::new(self.0)
    }
}

/// Someone who called and proved to have a key. The PC decides what to do.
pub struct Caller {
    pub key: Key,
    /// What the phone calls itself. Only the phone says so.
    pub name: String,
    pub answer: Vec<u8>,
    pub session: Session,
}

/// Whether a first message wants to pair, instead of being a known phone.
pub fn is_pairing(first: &[u8]) -> bool {
    first.first() == Some(&1)
}

/// The PC's side. `code` is the one of the QR on screen, for a new phone.
pub fn answer(mine: &Key, room: &str, code: Option<&Key>, first: &[u8]) -> Result<Caller, Broken> {
    let (kind, message) = first.split_first().ok_or(Broken)?;
    if usize::from(*kind) != usize::from(code.is_some()) {
        return Err(Broken);
    }
    let mut state = build(mine, None, room, code)?;
    let mut payload = vec![0; message.len()];
    let used = state.read_message(message, &mut payload)?;
    payload.truncate(used);
    let key = state.get_remote_static().ok_or(Broken)?;
    let key = key.try_into().map_err(|_| Broken)?;
    let mut answer = vec![0; 256];
    let used = state.write_message(&[], &mut answer)?;
    answer.truncate(used);
    Ok(Caller {
        key,
        name: String::from_utf8(payload).map_err(|_| Broken)?,
        answer,
        session: Session::new(state)?,
    })
}

pub struct Session {
    state: TransportState,
    partial: Vec<u8>,
    number: String,
}

impl Session {
    fn new(state: HandshakeState) -> Result<Self, Broken> {
        let hash = state.get_handshake_hash();
        let first = hash.first_chunk::<4>().ok_or(Broken)?;
        let number = u32::from_be_bytes(*first) % 1_000_000;
        Ok(Self {
            number: format!("{:03} {:03}", number / 1000, number % 1000),
            state: state.into_transport_mode()?,
            partial: Vec::new(),
        })
    }

    /// The same on both sides only when nobody is in the middle.
    pub fn number(&self) -> &str {
        &self.number
    }

    /// One message, in the pieces it takes.
    pub fn seal(&mut self, message: &[u8]) -> Result<Vec<Vec<u8>>, Broken> {
        let pieces = message.len().div_ceil(PIECE).max(1);
        let mut out = Vec::with_capacity(pieces);
        for i in 0..pieces {
            let end = ((i + 1) * PIECE).min(message.len());
            let mut plain = vec![u8::from(i + 1 < pieces)];
            plain.extend_from_slice(&message[i * PIECE..end]);
            let mut sealed = vec![0; plain.len() + TAG];
            let used = self.state.write_message(&plain, &mut sealed)?;
            sealed.truncate(used);
            out.push(sealed);
        }
        Ok(out)
    }

    /// A whole message once its last piece arrives.
    pub fn open(&mut self, sealed: &[u8], most: usize) -> Result<Option<Vec<u8>>, Broken> {
        let mut plain = vec![0; sealed.len()];
        let used = self.state.read_message(sealed, &mut plain)?;
        let (more, data) = plain[..used].split_first().ok_or(Broken)?;
        if self.partial.len() + data.len() > most {
            return Err(Broken);
        }
        self.partial.extend_from_slice(data);
        match more {
            0 => Ok(Some(std::mem::take(&mut self.partial))),
            1 => Ok(None),
            _ => Err(Broken),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: &str = "room";

    fn joined(code: Option<&Key>) -> (Session, Caller, Pair) {
        let (pc, phone) = (new_pair().unwrap(), new_pair().unwrap());
        let (calling, first) =
            Calling::start(&phone.private, &pc.public, ROOM, code, "My phone").unwrap();
        let caller = answer(&pc.private, ROOM, code, &first).unwrap();
        (calling.finish(&caller.answer).unwrap(), caller, phone)
    }

    #[test]
    fn both_sides_agree_and_the_pc_knows_who_calls() {
        for code in [None, Some(&[9; 32])] {
            let (mut phone, mut caller, pair) = joined(code);
            assert_eq!(caller.key, pair.public);
            assert_eq!(caller.name, "My phone");
            assert_eq!(phone.number(), caller.session.number());
            for size in [0, 5, PIECE, PIECE + 1, PIECE * 3] {
                let text = vec![7; size];
                let pieces = phone.seal(&text).unwrap();
                let mut got = None;
                for piece in &pieces {
                    assert!(got.is_none());
                    assert!(!piece.windows(5).any(|w| w == [7; 5]));
                    got = caller.session.open(piece, 1 << 20).unwrap();
                }
                assert_eq!(got, Some(text));
            }
        }
    }

    #[test]
    fn a_wrong_code_key_or_room_gets_nowhere() {
        let (pc, phone) = (new_pair().unwrap(), new_pair().unwrap());
        let call = |key: &Key, room: &str, code: Option<&Key>| {
            Calling::start(&phone.private, key, room, code, "x")
                .unwrap()
                .1
        };
        let good = call(&pc.public, ROOM, Some(&[1; 32]));
        assert!(answer(&pc.private, ROOM, Some(&[1; 32]), &good).is_ok());
        assert!(answer(&pc.private, ROOM, Some(&[2; 32]), &good).is_err());
        assert!(answer(&pc.private, "other", Some(&[1; 32]), &good).is_err());
        assert!(answer(&phone.private, ROOM, Some(&[1; 32]), &good).is_err());
        // Neither kind passes for the other.
        assert!(answer(&pc.private, ROOM, None, &good).is_err());
        let known = call(&pc.public, ROOM, None);
        assert!(answer(&pc.private, ROOM, Some(&[1; 32]), &known).is_err());
        for bad in [&[][..], &[0], &[1], &known[..known.len() - 1]] {
            assert!(answer(&pc.private, ROOM, None, bad).is_err());
        }
    }

    #[test]
    fn repeated_changed_or_reordered_messages_are_refused() {
        let (mut phone, mut caller, _) = joined(None);
        let mut one = |t: &[u8]| phone.seal(t).unwrap().remove(0);
        let (a, b, c) = (one(b"a"), one(b"b"), one(b"c"));
        assert_eq!(caller.session.open(&a, 9), Ok(Some(b"a".to_vec())));
        assert_eq!(caller.session.open(&a, 9), Err(Broken));
        assert_eq!(caller.session.open(&c, 9), Err(Broken));
        let mut changed = b.clone();
        changed[1] ^= 1;
        assert_eq!(caller.session.open(&changed, 9), Err(Broken));
    }

    #[test]
    fn a_repeated_first_message_does_not_open_the_old_session() {
        let (pc, phone) = (new_pair().unwrap(), new_pair().unwrap());
        let (calling, first) = Calling::start(&phone.private, &pc.public, ROOM, None, "x").unwrap();
        let real = answer(&pc.private, ROOM, None, &first).unwrap();
        let mut session = calling.finish(&real.answer).unwrap();
        let order = session.seal(b"stop").unwrap().remove(0);
        let mut again = answer(&pc.private, ROOM, None, &first).unwrap();
        assert_eq!(again.session.open(&order, 99), Err(Broken));
    }

    #[test]
    fn endless_messages_are_cut() {
        let (mut phone, mut caller, _) = joined(None);
        let pieces = phone.seal(&vec![0; PIECE * 2]).unwrap();
        assert_eq!(caller.session.open(&pieces[0], PIECE), Ok(None));
        assert_eq!(caller.session.open(&pieces[1], PIECE), Err(Broken));
    }
}
