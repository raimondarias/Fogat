//! Full cycle with a real server, on a temporary copy. It needs a server whose
//! EULA a person has already accepted: this test never accepts it.
//!
//! FOGAT_TEST_SERVER=/path/to/server FOGAT_TEST_JDK=/path/to/jdk \
//!   cargo test -p fogat-core --test real_server -- --ignored
use fogat_core::players::{self, PlayerList};
use fogat_core::processes::ProcessManager;
use fogat_core::startup::{Preset, Startup};
use fogat_core::usage::UsageMonitor;
use fogat_core::{backups, import, properties};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn wait(what: &str, seconds: u64, mut done: impl FnMut() -> bool) {
    let started_at = Instant::now();
    while !done() {
        assert!(
            started_at.elapsed() < Duration::from_secs(seconds),
            "timed out: {what}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[test]
#[ignore = "needs FOGAT_TEST_SERVER (EULA accepted by a person) and FOGAT_TEST_JDK"]
fn runs_backs_up_and_restores() {
    let source = PathBuf::from(std::env::var_os("FOGAT_TEST_SERVER").expect("FOGAT_TEST_SERVER"));
    let jdk = PathBuf::from(std::env::var_os("FOGAT_TEST_JDK").expect("FOGAT_TEST_JDK"));
    assert_eq!(
        properties::eula_accepted(&source),
        Some(true),
        "a person must accept the EULA first"
    );
    let base = std::env::temp_dir().join(format!("fogat-real-{}", std::process::id()));
    let dir = import::import_folder(&source, &base, "copy").expect("copy");
    let info = import::inspect_folder(&dir).expect("inspect");
    println!("detected: {info:?}");
    let mut map = properties::read_properties(&dir).expect("properties");
    map.insert("server-port".into(), "25731".into());
    map.insert("server-ip".into(), "127.0.0.1".into());
    map.insert("white-list".into(), "false".into());
    properties::write_properties(&dir, &map).expect("write properties");

    let jar = dir.join(import::detect_jar(&dir).expect("jar"));
    let java = jdk.join(if cfg!(windows) {
        "bin/java.exe"
    } else {
        "bin/java"
    });
    let pm = ProcessManager::within(records(), Arc::new(|_, _| {}));
    let launch = |dir: &Path| {
        let started_at = Instant::now();
        // Optimized, to know that a whole world also loads that way.
        let startup = Startup {
            preset: Preset::G1,
            ..Startup::default()
        };
        let arguments = startup
            .arguments(2048, 21, &jar.to_string_lossy())
            .expect("arguments");
        pm.start_with(1, dir, &jar, &java, &arguments)
            .expect("start");
        wait("server ready", 240, || {
            assert!(pm.is_running(1), "it stopped: {:?}", pm.history(1));
            pm.status(1).ready
        });
        println!("ready in {:?}", started_at.elapsed());
    };
    launch(&dir);

    let backup = pm
        .with_saving_paused(1, Duration::from_secs(60), || {
            backups::create_backup(&dir, "manual", &mut |_| {})
        })
        .unwrap_or_else(|err| {
            let lines: Vec<String> = pm.history(1).into_iter().map(|l| l.text).collect();
            let tail = lines[lines.len().saturating_sub(25)..].join("\n");
            let _ = pm.kill(1);
            panic!("backup while running: {err}\n{tail}");
        });
    println!("backup: {backup:?}");

    // Lists through the console: the server itself writes the files.
    for (list, name) in [(PlayerList::Whitelist, "Notch"), (PlayerList::Ops, "Notch")] {
        let command = players::live_command(list, true, name, None).expect("command");
        pm.send_command(1, &command).expect("send");
        wait("list applied", 20, || {
            players::read_list(&dir, list).is_ok_and(|l| players::contains(&l, name))
        });
    }
    pm.send_command(1, "whitelist on").expect("send");
    wait("whitelist saved in server.properties", 20, || {
        properties::read_properties(&dir)
            .is_ok_and(|m| m.get("white-list").map(String::as_str) == Some("true"))
    });

    assert!(pm.stop_all(Duration::from_secs(90)), "polite stop");
    std::fs::remove_file(dir.join("world/level.dat")).expect("break the world on purpose");
    let old = backups::restore_backup(&dir, &backup.file_name).expect("restore");
    std::fs::remove_dir_all(old).expect("previous state");
    assert!(dir.join("world/level.dat").is_file());
    assert_eq!(backups::list_backups(&dir).expect("list").len(), 1);

    assert!(pm.new_crashes().is_empty(), "stopping is not a crash");

    launch(&dir);
    let process = pm.process_info(1).expect("running");
    let usage = UsageMonitor::default();
    for _ in 0..3 {
        usage.sample(&[(1, process.pid, None)]).expect("sample");
        std::thread::sleep(Duration::from_secs(1));
    }
    let samples = usage.history(1, process.pid);
    println!("usage: {samples:?}, limit {:?}", process.memory_limit_mb);
    assert!(samples.iter().all(|s| s.memory_mb > 300));
    assert!(samples.iter().any(|s| s.cpu > 0.0));
    assert_eq!(process.memory_limit_mb, Some(2048));

    // Someone else ends it: Fogat has to notice.
    if cfg!(unix) {
        std::process::Command::new("kill")
            .args(["-9", &process.pid.to_string()])
            .status()
            .expect("kill");
        wait("the crash is noticed", 10, || {
            pm.status(1).crashed_at.is_some()
        });
        assert_eq!(pm.new_crashes(), [1]);
        launch(&dir);
        assert_eq!(pm.status(1).crashed_at, None, "starting forgets it");
    }
    assert!(pm.stop_all(Duration::from_secs(90)));
    std::fs::remove_dir_all(&base).expect("clean up");
}

/// Where the running servers of this test are noted down.
fn records() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("fogat-real-server-{}", std::process::id()))
}
