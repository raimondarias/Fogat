//! Waits on this PC for the browser to come back from signing in somewhere
//! else. It only listens on 127.0.0.1, at a path nobody else knows, and stops
//! as soon as it has the answer.

use crate::{fail, TunnelError};
use rand::Rng;
use serde::Deserialize;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

/// What the browser shows at the end, already in the person's language.
#[derive(Clone, Default, Deserialize)]
pub struct Page {
    pub done: String,
    pub refused: String,
    pub back: String,
    /// Only on a phone, where the browser covers the app: the way back to it.
    #[serde(default)]
    pub app: Option<String>,
}

/// The address that opens the app on a phone.
const APP: &str = "fogat://open";

pub struct Door {
    listener: TcpListener,
    pub port: u16,
    pub path: String,
}

impl Door {
    pub async fn open() -> Result<Self, TunnelError> {
        let bad = |e: std::io::Error| fail(format!("This PC could not wait for the browser: {e}"));
        let listener = TcpListener::bind("127.0.0.1:0").await.map_err(bad)?;
        let port = listener.local_addr().map_err(bad)?.port();
        let bytes: [u8; 16] = rand::rng().random();
        let path = bytes.iter().map(|b| format!("{b:02x}")).collect();
        Ok(Self {
            listener,
            port,
            path,
        })
    }

    /// The ticket, or `None` if the person said no.
    pub async fn wait(self, page: Page) -> Option<String> {
        let (tell, mut told) = mpsc::channel(4);
        let shared = Arc::new((self.path, page));
        loop {
            tokio::select! {
                answer = told.recv() => return answer.flatten(),
                Ok((stream, _)) = self.listener.accept() => {
                    let (shared, tell) = (Arc::clone(&shared), tell.clone());
                    // Browsers open connections that they do not always use
                    tokio::spawn(async move {
                        let talk = receive(stream, &shared.0, &shared.1);
                        if let Ok(Some(answer)) = tokio::time::timeout(Duration::from_secs(10), talk).await {
                            let _ = tell.send(answer).await;
                        }
                    });
                }
            }
        }
    }
}

/// `None` for anything that is not the awaited visit.
fn read(first: &str, path: &str) -> Option<Option<String>> {
    let target = first.strip_prefix("GET /")?.split(' ').next()?;
    let (at, query) = target.split_once('?')?;
    if at != path {
        return None;
    }
    let ticket = query.split('&').find_map(|p| p.strip_prefix("ticket="));
    match ticket {
        Some(t) if t.len() <= 128 && t.bytes().all(|b| b.is_ascii_hexdigit()) => {
            Some(Some(t.to_string()))
        }
        Some(_) => None,
        None => (query == "refused=1").then_some(None),
    }
}

fn plain(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

async fn receive(mut stream: TcpStream, path: &str, page: &Page) -> Option<Option<String>> {
    let mut head = Vec::new();
    let mut some = [0; 1024];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut some).await.ok()?;
        if n == 0 || head.len() > 16 * 1024 {
            return None;
        }
        head.extend_from_slice(&some[..n]);
    }
    let head = String::from_utf8_lossy(&head);
    let answer = read(head.lines().next()?, path);
    let (status, body) = match &answer {
        None => ("404 Not Found", String::new()),
        Some(ticket) => {
            let title = plain(if ticket.is_some() {
                &page.done
            } else {
                &page.refused
            });
            let back = match &page.app {
                Some(text) => format!("<a href=\"{APP}\">{}</a>", plain(text)),
                None => format!("<p>{}</p>", plain(&page.back)),
            };
            // Goes back by itself where the browser allows it.
            let goes = if page.app.is_some() {
                format!("<meta http-equiv=refresh content=\"0;url={APP}\">")
            } else {
                String::new()
            };
            let text = format!(
                "<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><title>Fogat</title>{goes}\
                 <style>body{{margin:0;min-height:100vh;display:grid;place-content:center;text-align:center;background:#15171b;color:#b9bec8;font:17px system-ui}}\
                 h1{{margin:0 0 8px;color:#fff;font-size:26px}}b{{color:#ff6b1a;font-size:20px}}p{{margin:0}}\
                 a{{margin-top:20px;padding:14px 24px;border-radius:16px;background:#ff6b1a;color:#15171b;font-weight:600;text-decoration:none}}</style>\
                 <main><b>Fogat</b><h1>{title}</h1>{back}</main>"
            );
            ("200 OK", text)
        }
    };
    let reply = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         Referrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    // The answer counts even if the browser has already gone.
    let _ = stream.write_all(reply.as_bytes()).await;
    let _ = stream.shutdown().await;
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn visit(port: u16, path: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        s.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes())
            .await
            .unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).await.unwrap();
        out
    }

    #[tokio::test]
    async fn only_the_awaited_visit_counts() {
        let door = Door::open().await.unwrap();
        let (port, path) = (door.port, door.path.clone());
        let page = Page {
            done: "Listo <b>".into(),
            ..Page::default()
        };
        let waiting = tokio::spawn(door.wait(page));
        // One that says nothing does not hold the others.
        let _idle = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        assert!(visit(port, "/favicon.ico").await.contains("404"));
        assert!(visit(port, "/guess?ticket=aa").await.contains("404"));
        assert!(visit(port, &format!("/{path}?ticket=<x>"))
            .await
            .contains("404"));
        let seen = visit(port, &format!("/{path}?ticket=ab12")).await;
        assert!(seen.contains("Listo &lt;b&gt;"));
        assert!(!seen.contains(APP), "a computer has nowhere to go back to");
        assert_eq!(waiting.await.unwrap().as_deref(), Some("ab12"));

        let door = Door::open().await.unwrap();
        let (port, path) = (door.port, door.path.clone());
        let waiting = tokio::spawn(door.wait(Page::default()));
        visit(port, &format!("/{path}?refused=1")).await;
        assert_eq!(waiting.await.unwrap(), None);
    }
}
