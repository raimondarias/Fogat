//! The way from a phone to a PC when Fogat is an app there and not a page: the
//! same conversation with the relay, which the browser would have. What goes
//! inside is already encrypted, and this does not understand it.

use crate::pc::{tls, Failure};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use fogat_protocol::relay;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::error::ProtocolError;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{Error, Message};

const PATIENCE: Duration = Duration::from_secs(15);

/// One message, as the page of the app sends and gets it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Piece {
    Text(String),
    /// In base64.
    Data(String),
}

impl Piece {
    fn seal(self) -> Option<Message> {
        Some(match self {
            Self::Text(text) => Message::Text(text.into()),
            Self::Data(data) => Message::Binary(B64.decode(data).ok()?.into()),
        })
    }
}

/// Talks with the relay until one of the two sides leaves. Letting go of the
/// other end of `out` hangs up. `heard` starts with nothing, once it answers.
pub async fn talk(
    site: &str,
    mut out: mpsc::Receiver<Piece>,
    mut heard: impl FnMut(Option<Piece>) + Send,
) -> Result<(), Failure> {
    let url = format!("{}{}", site.replacen("http", "ws", 1), relay::PHONE_PATH);
    let limits = WebSocketConfig::default()
        .max_message_size(Some(relay::LARGEST + 5))
        .max_frame_size(Some(relay::LARGEST + 5));
    let dial =
        tokio_tungstenite::connect_async_tls_with_config(url, Some(limits), true, Some(tls()?));
    let (socket, _) = timeout(PATIENCE, dial).await??;
    let (mut sink, mut stream) = socket.split();
    heard(None);
    loop {
        tokio::select! {
            piece = out.recv() => {
                let Some(piece) = piece else {
                    let _ = timeout(PATIENCE, sink.close()).await;
                    return Ok(());
                };
                let message = piece.seal().ok_or("not base64")?;
                timeout(PATIENCE, sink.send(message)).await??;
            }
            message = stream.next() => match message.transpose() {
                // The relay says why and leaves, without waiting for a goodbye.
                Err(Error::Protocol(ProtocolError::ResetWithoutClosingHandshake)) => return Ok(()),
                Err(err) => return Err(err.into()),
                Ok(message) => match message {
                Some(Message::Text(text)) => heard(Some(Piece::Text(text.to_string()))),
                Some(Message::Binary(data)) => heard(Some(Piece::Data(B64.encode(data)))),
                Some(Message::Close(_)) | None => return Ok(()),
                Some(_) => {}
                },
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_is_what_the_page_writes() {
        let data: Piece = serde_json::from_str(r#"{"data":"AQI="}"#).unwrap();
        assert_eq!(data.seal(), Some(Message::Binary(vec![1, 2].into())));
        assert_eq!(Piece::Data("?".into()).seal(), None);
        let text = serde_json::to_string(&Piece::Text("open".into())).unwrap();
        assert_eq!(text, r#"{"text":"open"}"#);
    }

    /// With the real relay: nobody is in a room made up here.
    #[tokio::test]
    #[ignore]
    async fn the_relay_answers_the_app() {
        let (say, out) = mpsc::channel(4);
        let mut all = Vec::new();
        say.send(Piece::Text("A".repeat(43))).await.unwrap();
        let talk = talk(crate::pc::SITE, out, |piece| all.push(piece));
        timeout(PATIENCE, talk).await.unwrap().unwrap();
        println!("{all:?}");
        assert_eq!(all[0], None);
        assert!(matches!(&all[1], Some(Piece::Text(text)) if text != relay::OPEN));
    }
}
