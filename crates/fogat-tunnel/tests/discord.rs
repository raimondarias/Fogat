//! The whole trip against a real `fogat-auth` on this PC and a Discord that is
//! only a few answers. The browser is `curl`, which follows every redirection.

use fogat_tunnel::browser::Page;
use fogat_tunnel::xero::{AccountRequest, DiscordRequest, XeroTunnel};
use fogat_tunnel::{KeyStore, TunnelError};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Memory(Mutex<Option<String>>);

impl KeyStore for Memory {
    fn load(&self) -> Result<Option<String>, TunnelError> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn save(&self, key: &str) -> Result<(), TunnelError> {
        *self.0.lock().unwrap() = Some(key.to_string());
        Ok(())
    }
    fn clear(&self) -> Result<(), TunnelError> {
        *self.0.lock().unwrap() = None;
        Ok(())
    }
}

fn visit(url: &str) -> Result<(), TunnelError> {
    std::process::Command::new("curl")
        .args(["-sSL", "-m", "10", "-o", "/dev/null", url])
        .spawn()
        .map(|_| ())
        .map_err(|e| TunnelError::message(e.to_string()))
}

#[tokio::test]
#[ignore = "needs FOGAT_TEST_AUTH, the address of a fogat-auth"]
async fn an_account_is_made_entered_and_recovered_with_discord() {
    let base = std::env::var("FOGAT_TEST_AUTH").unwrap();
    let pc = || XeroTunnel::new(&base, Arc::new(Memory::default()), None);
    let (a, b) = (pc(), pc());
    let go = |r| a.discord(r, Page::default(), visit);

    assert!(a.overview().await.unwrap().discord);
    let first = go(DiscordRequest::Enter).await.unwrap().unwrap();
    assert_eq!(first.suggestion.as_deref(), Some("ana-lopez"));
    assert!(first.overview.account.is_none());
    let username = "ana-lopez".to_string();
    let made = go(DiscordRequest::Register { username }).await.unwrap();
    let made = made.unwrap();
    assert_eq!(made.codes.len(), 8);
    let account = made.overview.account.unwrap();
    assert_eq!(account.discord.as_deref(), Some("Ana.Lopez"));
    assert!(!account.has_password);
    let error = go(DiscordRequest::Unlink).await.err().unwrap();
    assert!(error.to_string().contains("Create a password"));

    // Another PC, with the same Discord and nothing else.
    let entered = b.discord(DiscordRequest::Enter, Page::default(), visit);
    let account = entered.await.unwrap().unwrap().overview.account.unwrap();
    assert_eq!(account.devices.len(), 2);
    let new_password = "cuatro perros azules".to_string();
    let changed = b.discord(
        DiscordRequest::Password { new_password },
        Page::default(),
        visit,
    );
    let account = changed.await.unwrap().unwrap().overview.account.unwrap();
    assert!(account.has_password);
    let password = "cuatro perros azules".to_string();
    let reply = b
        .account(AccountRequest::DiscordUnlink { password })
        .await
        .unwrap();
    assert!(reply.overview.account.unwrap().discord.is_none());

    // Cancelled while the browser is open, which never comes back here.
    let (reply, ()) = tokio::join!(
        a.discord(DiscordRequest::Enter, Page::default(), |_| Ok(())),
        async {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            a.cancel_discord();
        }
    );
    assert!(reply.unwrap().is_none());
}
