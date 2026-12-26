//! Notices of a server in a Discord channel, through a webhook.
//!
//! The address of a webhook is a secret: whoever has it can write in the
//! channel. It is never part of an error, a log or anything that is printed.

use crate::processes::LiveStatus;
use crate::CoreError;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

const HOSTS: &[&str] = &["discord.com", "ptb.discord.com", "canary.discord.com"];
const TIMEOUT: Duration = Duration::from_secs(10);
const LONGEST_WAIT: Duration = Duration::from_secs(10);
/// What Discord takes in one message.
const MOST_CHARS: usize = 2000;
const MOST_WAITING: usize = 50;
const LONGEST_NAME: usize = 60;
const LONGEST_TEXT: usize = 200;

/// A webhook address that has been checked. It cannot be printed.
pub struct Webhook(String);

impl Webhook {
    pub fn parse(text: &str) -> Result<Self, CoreError> {
        let text = text.trim();
        let refused =
            || CoreError::message("That is not the address of a Discord webhook.".to_string());
        // By hand: a URL parser would forgive a user, a port or `..`.
        let (host, path) = text
            .strip_prefix("https://")
            .and_then(|rest| rest.split_once('/'))
            .ok_or_else(refused)?;
        let rest = path
            .strip_prefix("api/webhooks/")
            .or_else(|| path.strip_prefix("api/v10/webhooks/"))
            .ok_or_else(refused)?;
        let (id, token) = rest.split_once('/').ok_or_else(refused)?;
        let id_fits = (1..=25).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit());
        let token_fits = (1..=200).contains(&token.len())
            && token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
        if !HOSTS.contains(&host) || !id_fits || !token_fits {
            return Err(refused());
        }
        Ok(Self(text.to_string()))
    }

    /// Only to keep it in the system's secure storage.
    pub fn secret(&self) -> &str {
        &self.0
    }

    #[cfg(test)]
    fn local(url: String) -> Self {
        Self(url)
    }
}

#[derive(Debug)]
pub enum SendError {
    /// The webhook was deleted in Discord: there is no point in trying again.
    Gone,
    Failed(CoreError),
}

impl std::fmt::Display for SendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Gone => f.write_str(
                "The Discord webhook no longer exists. Create a new one and paste its address.",
            ),
            Self::Failed(err) => err.fmt(f),
        }
    }
}

fn unreachable_because(err: reqwest::Error) -> SendError {
    // Its text would include the address.
    let err = err.without_url();
    SendError::Failed(CoreError::message(format!(
        "Could not reach Discord: {err}"
    )))
}

/// Blocks: call it from a thread of its own.
pub fn send(webhook: &Webhook, content: &str) -> Result<(), SendError> {
    let client = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(TIMEOUT)
        .user_agent("Fogat")
        .https_only(!cfg!(test))
        .build()
        .map_err(unreachable_because)?;
    let body = serde_json::json!({
        "content": content,
        "allowed_mentions": { "parse": [] },
    });
    let mut retried = false;
    loop {
        let response = client
            .post(&webhook.0)
            .json(&body)
            .send()
            .map_err(unreachable_because)?;
        let status = response.status().as_u16();
        if response.status().is_success() {
            return Ok(());
        }
        if status == 401 || status == 404 {
            return Err(SendError::Gone);
        }
        if status != 429 || retried {
            return Err(SendError::Failed(CoreError::message(format!(
                "Discord did not accept the message (error {status})."
            ))));
        }
        retried = true;
        std::thread::sleep(retry_after(response));
    }
}

fn retry_after(response: reqwest::blocking::Response) -> Duration {
    let seconds = response
        .json::<serde_json::Value>()
        .ok()
        .and_then(|body| body.get("retry_after")?.as_f64())
        .unwrap_or(1.0);
    Duration::try_from_secs_f64(seconds)
        .unwrap_or(LONGEST_WAIT)
        .min(LONGEST_WAIT)
}

/// Which things are told. All of them until the person says otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Events {
    pub started: bool,
    pub stopped: bool,
    pub crashed: bool,
    pub joined: bool,
    pub left: bool,
}

impl Default for Events {
    fn default() -> Self {
        Self {
            started: true,
            stopped: true,
            crashed: true,
            joined: true,
            left: true,
        }
    }
}

/// The messages, in the language of the app: the interface sends them, with
/// `{server}` and `{player}` where the names go.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Texts {
    pub started: String,
    pub stopped: String,
    pub crashed: String,
    pub restarting: String,
    pub gave_up: String,
    pub joined: String,
    pub left: String,
    pub test: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Happening {
    Started,
    Stopped,
    Crashed,
    Restarting,
    GaveUp,
    Joined(String),
    Left(String),
}

/// What happened between two looks at a server. Crashes are not told here: the
/// one that decides whether to start it again knows more.
pub fn changes(before: &LiveStatus, now: &LiveStatus) -> Vec<Happening> {
    let mut found = Vec::new();
    let same_start = before.running && now.running && before.started_at == now.started_at;
    if before.running && !same_start && (now.running || now.crashed_at.is_none()) {
        found.push(Happening::Stopped);
    }
    if now.ready && !(same_start && before.ready) {
        found.push(Happening::Started);
    }
    if now.running {
        let were: &[String] = if same_start { &before.players } else { &[] };
        let new = |name: &&String| !were.contains(name);
        found.extend(
            now.players
                .iter()
                .filter(new)
                .cloned()
                .map(Happening::Joined),
        );
        let gone = |name: &&String| !now.players.contains(name);
        found.extend(were.iter().filter(gone).cloned().map(Happening::Left));
    }
    found
}

/// A name as letters and nothing else for Discord, and not too long.
pub fn escape(name: &str) -> String {
    let mut chars = name.chars().filter(|c| !c.is_control());
    let mut out = String::new();
    for c in chars.by_ref().take(LONGEST_NAME) {
        if "\\*_~`|<>[]()#-:".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    if chars.next().is_some() {
        out.push('…');
    }
    out
}

fn fill(text: &str, server: &str, player: &str) -> String {
    let text: String = text.chars().take(LONGEST_TEXT).collect();
    // Split first, so a name is never read as a place for the other one.
    text.split("{server}")
        .map(|part| part.replace("{player}", &escape(player)))
        .collect::<Vec<_>>()
        .join(&escape(server))
}

/// The line for something that happened, unless it is not wanted.
pub fn line(events: Events, texts: &Texts, server: &str, what: &Happening) -> Option<String> {
    let (wanted, text, player) = match what {
        Happening::Started => (events.started, &texts.started, ""),
        Happening::Stopped => (events.stopped, &texts.stopped, ""),
        Happening::Crashed => (events.crashed, &texts.crashed, ""),
        Happening::Restarting => (events.crashed, &texts.restarting, ""),
        Happening::GaveUp => (events.crashed, &texts.gave_up, ""),
        Happening::Joined(name) => (events.joined, &texts.joined, name.as_str()),
        Happening::Left(name) => (events.left, &texts.left, name.as_str()),
    };
    (wanted && !text.is_empty()).then(|| fill(text, server, player))
}

pub fn test_line(texts: &Texts, server: &str) -> String {
    fill(&texts.test, server, "")
}

#[derive(Default)]
struct Waiting {
    lines: VecDeque<String>,
    sending: bool,
}

impl Waiting {
    /// As many of the oldest lines as fit in one message.
    fn batch(&mut self) -> Option<String> {
        let mut message = self.lines.pop_front()?;
        while let Some(next) = self.lines.front() {
            if message.chars().count() + 1 + next.chars().count() > MOST_CHARS {
                break;
            }
            message.push('\n');
            message.push_str(next);
            self.lines.pop_front();
        }
        Some(message)
    }
}

fn locked(waiting: &Mutex<Waiting>) -> MutexGuard<'_, Waiting> {
    waiting.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The lines of one server that wait to be sent, one message at a time.
#[derive(Clone, Default)]
pub struct Outbox(Arc<Mutex<Waiting>>);

impl Outbox {
    /// Lines that arrive within `pause` go together. `send` runs on a thread
    /// that lives until nothing is left.
    pub fn push(&self, line: String, pause: Duration, send: impl Fn(&str) + Send + 'static) {
        {
            let mut waiting = locked(&self.0);
            if waiting.lines.len() >= MOST_WAITING {
                waiting.lines.pop_front();
            }
            waiting.lines.push_back(line);
            if waiting.sending {
                return;
            }
            waiting.sending = true;
        }
        let waiting = Arc::clone(&self.0);
        std::thread::spawn(move || loop {
            std::thread::sleep(pause);
            let message = {
                let mut waiting = locked(&waiting);
                let message = waiting.batch();
                waiting.sending = message.is_some();
                message
            };
            match message {
                Some(message) => send(&message),
                None => return,
            }
        });
    }

    pub fn clear(&self) {
        locked(&self.0).lines.clear();
    }

    pub fn is_idle(&self) -> bool {
        !locked(&self.0).sending
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;
    use std::time::Instant;

    const TOKEN: &str = "sEcReT-t0ken_x";

    #[test]
    fn only_webhook_addresses_of_discord_pass() {
        for good in [
            "https://discord.com/api/webhooks/123456/abc-DEF_9",
            " https://ptb.discord.com/api/webhooks/1/a\n",
            "https://canary.discord.com/api/v10/webhooks/1/a",
        ] {
            assert!(Webhook::parse(good).is_ok(), "{good}");
        }
        for bad in [
            "",
            "http://discord.com/api/webhooks/1/a",
            "https://discord.com.evil.net/api/webhooks/1/a",
            "https://evil.net/api/webhooks/1/a",
            "https://user@discord.com/api/webhooks/1/a",
            "https://discord.com@evil.net/api/webhooks/1/a",
            "https://discord.com:443/api/webhooks/1/a",
            "https://discord.com/api/webhooks/1/a?wait=true",
            "https://discord.com/api/webhooks/1/a#x",
            "https://discord.com/api/webhooks/abc/a",
            "https://discord.com/api/webhooks/1/",
            "https://discord.com/api/webhooks/1/a/slack",
            "https://discord.com/api/webhooks/1/..",
            "https://discord.com/api/v9/webhooks/1/a",
        ] {
            assert!(Webhook::parse(bad).is_err(), "{bad}");
        }
        let refused = Webhook::parse(&format!("https://evil.net/api/webhooks/1/{TOKEN}"));
        assert!(!refused.err().unwrap().to_string().contains(TOKEN));
    }

    #[test]
    fn names_are_only_letters_and_short() {
        assert_eq!(escape("a_b*c"), "a\\_b\\*c");
        assert_eq!(escape("<@1>\n[x](y)"), r"\<@1\>\[x\]\(y\)");
        assert_eq!(escape(&"a".repeat(80)), format!("{}…", "a".repeat(60)));
        let texts = Texts {
            joined: "{player} joined {server}".into(),
            ..Texts::default()
        };
        let joined = Happening::Joined("{server}".into());
        assert_eq!(
            line(Events::default(), &texts, "{player}", &joined).unwrap(),
            "{server} joined {player}"
        );
        let silent = Events {
            joined: false,
            ..Events::default()
        };
        assert!(line(silent, &texts, "a", &joined).is_none());
    }

    fn on(start: i64, ready: bool, players: &[&str]) -> LiveStatus {
        LiveStatus {
            running: true,
            ready,
            players: players.iter().map(|p| p.to_string()).collect(),
            started_at: Some(start),
            crashed_at: None,
        }
    }

    #[test]
    fn tells_what_changed_and_leaves_crashes_to_others() {
        use Happening::*;
        let off = LiveStatus::default();
        let crashed = LiveStatus {
            crashed_at: Some(9),
            ..LiveStatus::default()
        };
        assert!(changes(&off, &on(1, false, &[])).is_empty());
        assert_eq!(changes(&on(1, false, &[]), &on(1, true, &[])), [Started]);
        assert_eq!(
            changes(&on(1, true, &["a"]), &on(1, true, &["b"])),
            [Joined("b".into()), Left("a".into())]
        );
        assert_eq!(changes(&on(1, true, &["a"]), &off), [Stopped]);
        assert!(changes(&on(1, true, &["a"]), &crashed).is_empty());
        assert_eq!(
            changes(&on(1, true, &[]), &on(2, true, &[])),
            [Stopped, Started]
        );
        assert!(changes(&crashed, &crashed).is_empty());
        assert!(changes(&on(1, true, &["a"]), &on(1, true, &["a"])).is_empty());
    }

    /// Answers each request with the next answer and hands over its body.
    fn fake(answers: Vec<(&'static str, &'static str)>) -> (Webhook, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!(
            "http://{}/api/webhooks/1/{TOKEN}",
            listener.local_addr().unwrap()
        );
        let (tell, heard) = mpsc::channel();
        std::thread::spawn(move || {
            for (status, body) in answers {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    let line = line.to_ascii_lowercase();
                    if let Some(value) = line.strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                }
                let mut request = vec![0; length];
                reader.read_exact(&mut request).unwrap();
                tell.send(String::from_utf8(request).unwrap()).unwrap();
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nlocation: /elsewhere\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        (Webhook::local(url), heard)
    }

    #[test]
    fn sends_without_mentions_and_waits_once() {
        let limited = ("429 Too Many Requests", "{\"retry_after\":0.01}");
        let (hook, heard) = fake(vec![limited, ("204 No Content", "")]);
        send(&hook, "@everyone").unwrap();
        let body: serde_json::Value = serde_json::from_str(&heard.recv().unwrap()).unwrap();
        assert_eq!(body["content"], "@everyone");
        assert_eq!(body["allowed_mentions"], serde_json::json!({"parse": []}));
        assert!(heard.recv().is_ok());

        let (hook, heard) = fake(vec![limited, limited, limited]);
        assert!(send(&hook, "a").is_err());
        assert_eq!(heard.try_iter().count(), 2);
    }

    #[test]
    fn errors_never_say_the_address() {
        for status in ["401 Unauthorized", "404 Not Found"] {
            let (hook, _heard) = fake(vec![(status, "")]);
            assert!(matches!(send(&hook, "a"), Err(SendError::Gone)));
        }
        let (hook, heard) = fake(vec![("302 Found", ""), ("204 No Content", "")]);
        let redirected = send(&hook, "a").err().unwrap().to_string();
        assert_eq!(heard.try_iter().count(), 1);
        let closed = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let hook = Webhook::local(format!("http://{closed}/api/webhooks/1/{TOKEN}"));
        let refused = send(&hook, "a").err().unwrap();
        for text in [redirected, refused.to_string(), format!("{refused:?}")] {
            assert!(!text.contains(TOKEN), "{text}");
        }
    }

    fn wait_for(outbox: &Outbox) {
        let start = Instant::now();
        while !outbox.is_idle() {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn close_lines_go_together_and_the_oldest_give_way() {
        let outbox = Outbox::default();
        let (tell, heard) = mpsc::channel();
        for n in 0..MOST_WAITING + 2 {
            let tell = tell.clone();
            outbox.push(n.to_string(), Duration::from_millis(300), move |message| {
                tell.send(message.to_string()).unwrap();
            });
        }
        wait_for(&outbox);
        let messages: Vec<String> = heard.try_iter().collect();
        assert_eq!(messages.len(), 1);
        assert!(messages[0].starts_with("2\n3\n"));
        assert_eq!(messages[0].lines().count(), MOST_WAITING);

        let mut waiting = Waiting::default();
        waiting.lines.extend(["a".repeat(1500), "b".repeat(1500)]);
        assert_eq!(waiting.batch().unwrap().len(), 1500);
        assert_eq!(waiting.batch().unwrap().len(), 1500);
        assert!(waiting.batch().is_none());
    }
}
