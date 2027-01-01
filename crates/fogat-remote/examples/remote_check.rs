//! Goes through a real relay with a PC and some phones, both here.
//! `cargo run -p fogat-remote --example remote_check -- http://127.0.0.1:7490`

use fogat_remote::invite::Invite;
use fogat_remote::messages::{Down, Request, Role, Up};
use fogat_remote::noise::{self, Calling, Pair, Session};
use fogat_remote::pc::{Asking, AskingGuest, By, Device, Doing, GuestDevice, Host, Keys, Remote};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

struct Pc {
    asking: mpsc::UnboundedSender<Vec<Asking>>,
    ran: Mutex<Vec<Request>>,
}

impl Host for Pc {
    fn pc_name(&self) -> String {
        "Test PC".into()
    }
    fn run(&self, _: By, request: Request) -> Doing<Result<Value, String>> {
        self.ran.lock().unwrap().push(request.clone());
        Box::pin(async move {
            match request {
                Request::Usage { .. } => Ok(json!("x".repeat(200_000))),
                Request::Power { .. } => {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    Ok(json!(true))
                }
                _ => Ok(json!([])),
            }
        })
    }
    fn asking(&self, who: Vec<Asking>) {
        let _ = self.asking.send(who);
    }
    fn add(&self, name: String, key: String, role: Role) -> Result<Device, String> {
        Ok(Device {
            id: 1,
            name,
            key,
            role,
            notices: None,
        })
    }
    fn seen(&self, _: i64) {}
    fn add_guest_device(
        &self,
        _: &AskingGuest,
        _: String,
        _: String,
    ) -> Result<GuestDevice, String> {
        Err("No guests here.".into())
    }
    fn guest_seen(&self, _: i64) {}
    fn use_link(&self, _: &AskingGuest, _: &str) -> Result<bool, String> {
        Ok(false)
    }
}

struct Phone {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    session: Session,
}

type R<T> = Result<T, Box<dyn std::error::Error>>;

async fn dial(site: &str, invite: &Invite, pair: &Pair, pairing: bool) -> R<Phone> {
    let url = format!("{}/relay/phone", site.replacen("http", "ws", 1));
    let (mut socket, _) = tokio_tungstenite::connect_async(url).await?;
    socket
        .send(Message::Text(invite.room.as_str().into()))
        .await?;
    let first = timeout(Duration::from_secs(5), socket.next())
        .await?
        .ok_or("closed")??;
    if first.to_text()? != "open" {
        return Err("offline".into());
    }
    let code = pairing.then_some(&invite.code);
    let (calling, hello) = Calling::start(&pair.private, &invite.pc, &invite.room, code, "Phone")
        .map_err(|_| "start")?;
    socket.send(Message::Binary(hello.into())).await?;
    let answer = loop {
        match timeout(Duration::from_secs(5), socket.next())
            .await?
            .ok_or("closed")??
        {
            Message::Binary(b) => break b,
            Message::Close(_) => return Err("closed".into()),
            _ => {}
        }
    };
    let session = calling.finish(&answer).map_err(|_| "finish")?;
    let mut phone = Phone { socket, session };
    phone.say(&Up::Hello).await?;
    Ok(phone)
}

impl Phone {
    async fn say(&mut self, what: &Up) -> R<()> {
        for p in self
            .session
            .seal(&serde_json::to_vec(what)?)
            .map_err(|_| "seal")?
        {
            self.socket.send(Message::Binary(p.into())).await?;
        }
        Ok(())
    }
    async fn hear(&mut self) -> R<Down> {
        loop {
            let next = timeout(Duration::from_secs(8), self.socket.next()).await?;
            match next.ok_or("closed")?? {
                Message::Binary(b) => {
                    if let Some(m) = self.session.open(&b, 1 << 20).map_err(|_| "open")? {
                        return Ok(serde_json::from_slice(&m)?);
                    }
                }
                Message::Close(_) => return Err("closed".into()),
                _ => {}
            }
        }
    }
    async fn ask(&mut self, request: Request) -> R<(bool, Value)> {
        self.say(&Up::Ask { id: 7, request }).await?;
        loop {
            if let Down::Answer { id: 7, ok, value } = self.hear().await? {
                return Ok((ok, value));
            }
        }
    }
}

fn check(what: &str, good: bool) {
    println!("{} {what}", if good { "ok  " } else { "FAIL" });
    if !good {
        std::process::exit(1);
    }
}

async fn until(what: &str, test: impl Fn() -> bool) {
    let since = Instant::now();
    while !test() && since.elapsed() < Duration::from_secs(10) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    check(what, test());
}

#[tokio::main]
async fn main() -> R<()> {
    let site = std::env::args().nth(1).ok_or("which relay?")?;
    let (tell, mut asking) = mpsc::unbounded_channel();
    let host = Arc::new(Pc {
        asking: tell,
        ran: Mutex::default(),
    });
    let pc = Remote::new(host.clone(), &site, "");
    let text = Keys::generate().ok_or("keys")?;
    pc.set_keys(Keys::from_text(&text).ok_or("keys")?);
    let running = tokio::spawn({
        let pc = pc.clone();
        async move { pc.run().await }
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    check("without phones there is no connection", !pc.is_online());

    let invite = Invite::read(&pc.invite().ok_or("invite")?).ok_or("link")?;
    until("the PC reaches the relay", || pc.is_online()).await;

    // Pairing
    let pair = noise::new_pair().map_err(|_| "pair")?;
    let stranger = noise::new_pair().map_err(|_| "pair")?;
    let wrong = Invite {
        code: [0; 32],
        ..invite.clone()
    };
    check(
        "another code does not pair",
        dial(&site, &wrong, &stranger, true).await.is_err(),
    );
    let mut phone = dial(&site, &invite, &pair, true).await?;
    check("the phone waits", phone.hear().await? == Down::Waiting);
    let asked = asking
        .recv()
        .await
        .unwrap_or_default()
        .pop()
        .ok_or("nobody asked")?;
    check(
        "both show the same number",
        asked.number == phone.session.number(),
    );
    check(
        "the code works once",
        dial(&site, &invite, &stranger, true).await.is_err(),
    );
    check(
        "nothing before approval",
        host.ran.lock().unwrap().is_empty(),
    );
    pc.decide(asked.id, Some(Role::View));
    let welcome = phone.hear().await?;
    check(
        "welcome",
        matches!(
            welcome,
            Down::Welcome {
                role: Role::View,
                ..
            }
        ),
    );

    // Permissions, always checked by the PC
    let stop = Request::Power {
        server: 1,
        action: fogat_remote::messages::Power::Stop,
    };
    check(
        "a phone that views reads",
        phone.ask(Request::Servers).await?.0,
    );
    check(
        "but does not stop servers",
        !phone.ask(stop.clone()).await?.0,
    );
    check(
        "nor does it get to run",
        !host.ran.lock().unwrap().contains(&stop),
    );
    let (ok, long) = phone.ask(Request::Usage { server: 1 }).await?;
    check(
        "long answers arrive whole",
        ok && long.as_str().map(str::len) == Some(200_000),
    );
    pc.console(1, &[json!("secret")]);
    let mine = Device {
        id: 1,
        name: "Phone".into(),
        key: base64_of(&pair.public),
        role: Role::Moderate,
        notices: None,
    };
    pc.set_devices(vec![mine.clone()]);
    check(
        "a new role arrives at once",
        phone.hear().await?
            == Down::Role {
                role: Role::Moderate,
            },
    );
    check("and now it stops servers", phone.ask(stop.clone()).await?.0);
    phone.ask(Request::Console { server: 1 }).await?;
    pc.console(1, &[json!("line")]);
    pc.console(2, &[json!("other")]);
    let line = Down::Console {
        server: 1,
        lines: vec![json!("line")],
    };
    check(
        "the console it looks at arrives",
        phone.hear().await? == line,
    );

    // Returning without a code
    drop(phone);
    until("leaving is noticed", || pc.connected().is_empty()).await;
    let mut phone = dial(&site, &invite, &pair, false).await?;
    check(
        "it comes back without a code",
        matches!(phone.hear().await?, Down::Welcome { .. }),
    );
    let mut other = dial(&site, &invite, &stranger, false).await?;
    check(
        "a stranger is told no",
        other.hear().await? == Down::Removed,
    );

    // Revoking
    let since = Instant::now();
    phone
        .say(&Up::Ask {
            id: 9,
            request: stop,
        })
        .await?;
    tokio::time::sleep(Duration::from_millis(100)).await;
    pc.set_devices(vec![]);
    check(
        "a removed phone is told",
        phone.hear().await? == Down::Removed,
    );
    println!("     {} ms", since.elapsed().as_millis() - 100);
    check("and cut", phone.hear().await.is_err());
    until("the PC leaves the relay", || !pc.is_online()).await;
    let gone = dial(&site, &invite, &pair, false).await;
    check(
        "PC off: the phone knows",
        gone.err().map(|e| e.to_string()) == Some("offline".into()),
    );

    // Again, refused by the person
    let invite = Invite::read(&pc.invite().ok_or("invite")?).ok_or("link")?;
    until("the PC is back", || pc.is_online()).await;
    let mut phone = dial(&site, &invite, &pair, true).await?;
    phone.hear().await?;
    // Another one with its own QR while the first still waits
    let invite = Invite::read(&pc.invite().ok_or("invite")?).ok_or("link")?;
    let mut second = dial(&site, &invite, &stranger, true).await?;
    second.hear().await?;
    until("two phones wait at once", || pc.asking().len() == 2).await;
    let waiting = pc.asking();
    check(
        "each with its number",
        waiting[1].number == second.session.number(),
    );
    pc.decide(waiting[1].id, Some(Role::Admin));
    let welcome = second.hear().await?;
    check(
        "the second gets in",
        matches!(
            welcome,
            Down::Welcome {
                role: Role::Admin,
                ..
            }
        ),
    );
    pc.decide(waiting[0].id, None);
    check(
        "a refused phone is told",
        phone.hear().await? == Down::Refused,
    );
    check(
        "and the other goes on",
        second.ask(Request::Servers).await?.0,
    );

    // Too many messages
    pc.set_devices(vec![mine]);
    until("the PC is connected", || pc.is_online()).await;
    let mut phone = dial(&site, &invite, &pair, false).await?;
    let mut cut = false;
    for _ in 0..200 {
        cut |= phone.say(&Up::Ping).await.is_err();
    }
    while !cut {
        cut = phone.hear().await.is_err();
    }
    check("a phone that insists too much is cut", cut);
    pc.shut_down();
    timeout(Duration::from_secs(5), running).await??;
    println!("PASS");
    Ok(())
}

fn base64_of(key: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(key)
}
