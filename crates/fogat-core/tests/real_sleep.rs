//! Sleeping and waking a real server, on a temporary copy. Same variables as
//! `real_players.rs`; the EULA has to be accepted already.
use fogat_core::processes::ProcessManager;
use fogat_core::properties;
use fogat_core::sleep::{players_online, SleepTexts, Sleepers};
use fogat_core::startup::Startup;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

fn join(port: u16) -> String {
    // Handshake of 1.21.1 for 127.0.0.1, then the name and an empty identity.
    let mut hello = vec![0x10, 0x00, 0xff, 0x05, 0x09];
    hello.extend(b"127.0.0.1");
    hello.extend(port.to_be_bytes());
    hello.push(2);
    hello[0] = hello.len() as u8 - 1;
    let mut login = vec![0, 0, 4];
    login.extend(b"Alex");
    login.extend([0; 16]);
    login[0] = login.len() as u8 - 1;
    let mut server = TcpStream::connect(("127.0.0.1", port)).unwrap();
    server.write_all(&hello).unwrap();
    server.write_all(&login).unwrap();
    let mut said = Vec::new();
    let _ = server.read_to_end(&mut said);
    String::from_utf8_lossy(&said).into_owned()
}

#[test]
#[ignore = "needs a real server whose EULA a person accepted"]
fn it_sleeps_and_wakes_up() {
    let source = PathBuf::from(std::env::var_os("FOGAT_TEST_SERVER").unwrap());
    assert_eq!(properties::eula_accepted(&source), Some(true));
    let jar = PathBuf::from(std::env::var_os("FOGAT_TEST_JAR").unwrap());
    let java = PathBuf::from(std::env::var_os("FOGAT_TEST_JDK").unwrap()).join("bin/java");
    let port: u16 = std::env::var("FOGAT_TEST_PORT").map_or(25761, |p| p.parse().unwrap());
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    std::fs::copy(source.join("eula.txt"), dir.join("eula.txt")).unwrap();
    std::fs::write(
        dir.join("server.properties"),
        format!(
            "server-port={port}\nonline-mode=false\nwhite-list=false\nlevel-type=minecraft\\:flat\nview-distance=3\n"
        ),
    )
    .unwrap();
    let jar_here = dir.join("server.jar");
    std::fs::copy(&jar, &jar_here).unwrap();
    let manager = ProcessManager::within(records(), Arc::new(|_, _| {}));
    let arguments = Startup::default()
        .arguments(1536, 21, &jar_here.to_string_lossy())
        .unwrap();
    let start = || {
        manager
            .start_with(1, dir, &jar_here, &java, &arguments)
            .unwrap();
        let from = Instant::now();
        while !manager.status(1).ready {
            assert!(manager.is_running(1), "{:#?}", manager.history(1));
            assert!(from.elapsed() < Duration::from_secs(120));
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    start();
    // Its first answer is not ready until a moment after the world is.
    let from = Instant::now();
    while players_online(dir).is_err() {
        assert!(from.elapsed() < Duration::from_secs(15));
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(players_online(dir).unwrap(), 0);
    assert!(manager.stop(1, Duration::from_secs(60)).unwrap());

    let (tell, told) = mpsc::channel();
    let sleepers = Sleepers::new(Arc::new(move |id| tell.send(id).unwrap()));
    sleepers.lay_down(1, dir, SleepTexts::default()).unwrap();
    // Looking at it in the list changes nothing.
    assert_eq!(players_online(dir).unwrap(), 0);
    assert!(told.recv_timeout(Duration::from_millis(300)).is_err());
    assert!(join(port).contains("waking up"));
    assert_eq!(told.recv_timeout(Duration::from_secs(5)).unwrap(), 1);
    sleepers.rouse(1);
    start();
    // Its first answer is not ready until a moment after the world is.
    let from = Instant::now();
    while players_online(dir).is_err() {
        assert!(from.elapsed() < Duration::from_secs(15));
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(players_online(dir).unwrap(), 0);
    assert_eq!(manager.status(1).crashed_at, None);
    assert!(manager.stop(1, Duration::from_secs(60)).unwrap());
}

/// Where the running servers of this test are noted down.
fn records() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("fogat-real-sleep-{}", std::process::id()))
}
