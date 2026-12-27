//! Messages between Fogat and an edge server: a length and JSON.

use crate::ports::Opening;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::io::{Error, ErrorKind, Result};
use std::net::IpAddr;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const VERSION: u32 = 1;
const LONGEST: usize = 256 * 1024;

/// From Fogat, on the first stream it opens.
#[derive(Debug, Serialize, Deserialize)]
pub enum ToEdge {
    /// `proof` signs `keys::connection_text` for this very connection.
    Hello {
        version: u32,
        pass: String,
        proof: String,
    },
    /// A newer pass, before the current one ends or after the names change.
    Renew { pass: String },
    /// The names whose servers are running now; replaces the previous list.
    Active {
        names: Vec<String>,
        /// Those of them with a map to show.
        #[serde(default)]
        maps: Vec<String>,
        #[serde(default)]
        ports: Vec<Opening>,
    },
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FromEdge {
    Welcome,
    Refused { reason: Refusal },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Refusal {
    /// This Fogat is too old or too new.
    Version,
    Pass,
}

/// From an edge server, at the start of each stream it opens.
#[derive(Debug, Serialize, Deserialize)]
pub enum Open {
    /// Everything after this message is the player's own connection.
    Java {
        name: String,
        player: IpAddr,
    },
    BedrockStatus {
        name: String,
    },
    BedrockJoin {
        name: String,
        player: IpAddr,
        id: String,
        offer: String,
    },
    /// A connection to one of the PC's own ports, as in `Java`.
    Port {
        port: u16,
        player: IpAddr,
    },
    /// A file of the map. It answers with `MapReply` and then the file.
    Map {
        name: String,
        path: String,
        /// Whether it may come compressed.
        gzip: bool,
        /// The version the browser already has.
        etag: Option<String>,
    },
    /// What a friend needs to join. It answers with `Reply`, 404 if it is not
    /// shared.
    Invite {
        name: String,
    },
    /// A picture of its page. It answers with `MapReply` and then the picture.
    InviteImage {
        name: String,
        image: String,
    },
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct MapReply {
    pub status: u16,
    pub length: Option<u64>,
    pub gzip: bool,
    pub etag: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Reply {
    pub status: u16,
    pub body: String,
}

pub async fn write<T: Serialize>(to: &mut (impl AsyncWrite + Unpin), message: &T) -> Result<()> {
    let body = serde_json::to_vec(message)?;
    if body.len() > LONGEST {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut all = (body.len() as u32).to_be_bytes().to_vec();
    all.extend(body);
    to.write_all(&all).await
}

pub async fn read<T: DeserializeOwned>(from: &mut (impl AsyncRead + Unpin)) -> Result<T> {
    let length = from.read_u32().await? as usize;
    if length > LONGEST {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut body = vec![0; length];
    from.read_exact(&mut body).await?;
    serde_json::from_slice(&body).map_err(|e| Error::new(ErrorKind::InvalidData, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn messages_travel_and_huge_ones_are_refused() {
        let mut wire = Vec::new();
        write(
            &mut wire,
            &ToEdge::Active {
                names: vec!["mine".into()],
                maps: Vec::new(),
                ports: Vec::new(),
            },
        )
        .await
        .unwrap();
        assert!(
            matches!(read(&mut wire.as_slice()).await.unwrap(), ToEdge::Active { names, .. } if names == ["mine"])
        );
        let old = br#"{"Active":{"names":["mine"]}}"#;
        assert!(serde_json::from_slice::<ToEdge>(old).is_ok());
        assert!(read::<ToEdge>(&mut [0xff_u8; 8].as_slice()).await.is_err());
    }
}
