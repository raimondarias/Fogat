//! The same encryption the PC runs, for the phone's browser.

use fogat_remote::invite::Invite;
use fogat_remote::noise::{self, Calling, Key};
use wasm_bindgen::prelude::*;

const FROM_PC: usize = 4 << 20;

fn key(bytes: &[u8]) -> Result<Key, JsError> {
    bytes.try_into().map_err(|_| JsError::new("key"))
}

fn broken(_: noise::Broken) -> JsError {
    JsError::new("broken")
}

/// Room, key and code of a QR.
#[wasm_bindgen]
pub struct Read(Invite);

#[wasm_bindgen]
impl Read {
    #[wasm_bindgen(getter)]
    pub fn room(&self) -> String {
        self.0.room.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn pc(&self) -> Vec<u8> {
        self.0.pc.to_vec()
    }
    #[wasm_bindgen(getter)]
    pub fn code(&self) -> Vec<u8> {
        self.0.code.to_vec()
    }
}

#[wasm_bindgen]
pub fn read_invite(text: &str) -> Option<Read> {
    Invite::read(text).map(Read)
}

/// The phone's own private key, made here once.
#[wasm_bindgen]
pub fn new_key() -> Result<Vec<u8>, JsError> {
    Ok(noise::new_pair().map_err(broken)?.private.to_vec())
}

/// The same with its public half, which goes in a guest's badge.
#[wasm_bindgen]
pub struct Pair(noise::Pair);

#[wasm_bindgen]
impl Pair {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Result<Pair, JsError> {
        noise::new_pair().map(Pair).map_err(broken)
    }
    #[wasm_bindgen(getter)]
    pub fn private(&self) -> Vec<u8> {
        self.0.private.to_vec()
    }
    #[wasm_bindgen(getter)]
    pub fn public(&self) -> Vec<u8> {
        self.0.public.to_vec()
    }
}

#[wasm_bindgen]
pub struct Channel {
    calling: Option<Calling>,
    session: Option<noise::Session>,
    first: Vec<u8>,
}

#[wasm_bindgen]
impl Channel {
    #[wasm_bindgen(constructor)]
    pub fn new(
        mine: &[u8],
        pc: &[u8],
        room: &str,
        code: Option<Vec<u8>>,
        name: &str,
    ) -> Result<Channel, JsError> {
        let code = code.map(|c| key(&c)).transpose()?;
        let (calling, first) =
            Calling::start(&key(mine)?, &key(pc)?, room, code.as_ref(), name).map_err(broken)?;
        Ok(Self {
            calling: Some(calling),
            session: None,
            first,
        })
    }

    pub fn first(&self) -> Vec<u8> {
        self.first.clone()
    }

    /// Takes the PC's answer. Returns the number both screens show.
    pub fn finish(&mut self, answer: &[u8]) -> Result<String, JsError> {
        let calling = self.calling.take().ok_or(JsError::new("order"))?;
        let session = calling.finish(answer).map_err(broken)?;
        let number = session.number().to_string();
        self.session = Some(session);
        Ok(number)
    }

    pub fn seal(&mut self, text: &str) -> Result<Vec<js::Piece>, JsError> {
        let session = self.session.as_mut().ok_or(JsError::new("order"))?;
        let pieces = session.seal(text.as_bytes()).map_err(broken)?;
        Ok(pieces.into_iter().map(js::Piece).collect())
    }

    /// The whole message, once its last piece is here.
    pub fn open(&mut self, piece: &[u8]) -> Result<Option<String>, JsError> {
        let session = self.session.as_mut().ok_or(JsError::new("order"))?;
        let message = session.open(piece, FROM_PC).map_err(broken)?;
        message
            .map(|m| String::from_utf8(m).map_err(|_| JsError::new("broken")))
            .transpose()
    }
}

mod js {
    use wasm_bindgen::prelude::*;

    /// One sealed piece, ready to send.
    #[wasm_bindgen]
    pub struct Piece(pub(crate) Vec<u8>);

    #[wasm_bindgen]
    impl Piece {
        pub fn bytes(&self) -> Vec<u8> {
            self.0.clone()
        }
    }
}
