//! The other servers for Bedrock, for real: they are downloaded, started, told
//! things and copied. `cargo test --test other_bedrock -- --ignored <which>`
//! Chorus: `FOGAT_CHORUS`, its program, to try one not published yet. Endstone only for who has accepted
//! Mojang's terms (`BEDROCK_TERMS=accepted`), and on a Mac also `FOGAT_MACHINE`
//! and `FOGAT_LINUX`, like `phase4_bedrock`.
use fogat_core::players::{self, PlayerList};
use fogat_core::processes::ProcessManager;
use fogat_core::{altay, backups, bds, bedrock_plugins, chorus, endstone, properties, worlds};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(60);

fn place(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fogat-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn console(manager: &ProcessManager) -> String {
    let lines = manager.history(1);
    lines.iter().map(|l| l.text.clone() + "\n").collect()
}

fn begin(dir: &Path, program: &Path, runs: &Path, arguments: &[String]) -> ProcessManager {
    let manager = ProcessManager::within(place("records"), Arc::new(|_, _| {}));
    manager
        .start_with(1, dir, program, runs, arguments)
        .unwrap();
    let from = Instant::now();
    while !manager.status(1).ready {
        assert!(
            manager.is_running(1) && from.elapsed() < LIMIT,
            "it did not start:\n{}",
            console(&manager)
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("ready in {:?}", from.elapsed());
    manager
}

/// Waits for the console to say something.
fn said(manager: &ProcessManager, text: &str) {
    let from = Instant::now();
    while !console(manager).contains(text) {
        assert!(
            from.elapsed() < Duration::from_secs(10),
            "no {text:?}:\n{}",
            console(manager)
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn end(manager: &ProcessManager, dir: &Path) {
    assert!(manager.stop(1, LIMIT).unwrap(), "{}", console(manager));
    println!("{}", console(manager));
    assert_eq!(manager.status(1).crashed_at, None);
    assert!(worlds::list_worlds(dir).unwrap()[0].active);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore]
fn altay_runs() {
    let dir = place("altay");
    let version = altay::versions().unwrap().remove(0);
    altay::install(&dir, &version, &mut |line| println!("{line}")).unwrap();
    altay::first_settings(&dir, "My server", 19210).unwrap();
    bedrock_plugins::install(&dir, altay::KIND, "altay:worlds", &[], &mut |_| {}).unwrap();
    let (php, arguments) = altay::launch(&dir).unwrap();
    let manager = begin(&dir, &dir.join(altay::PROGRAM), &php, &arguments);
    assert!(std::net::TcpStream::connect(("127.0.0.1", 19210)).is_ok());
    assert!(!console(&manager).contains("opcache"));
    let command = altay::live_command(PlayerList::Ops, true, "Un Nombre", None).unwrap();
    manager.send_command(1, &command).unwrap();
    said(&manager, "Opped Un Nombre");
    manager.send_command(1, "plugins").unwrap();
    said(&manager, "Plugins (1)");
    let ops = players::read_list(&dir, PlayerList::Ops).unwrap();
    assert_eq!(ops[0].name, "un nombre");
    let backup = manager
        .with_saving_paused(1, LIMIT, || {
            backups::create_backup(&dir, "manual", &mut |_| {})
        })
        .unwrap();
    println!("{backup:?}");
    assert!(dir.join("worlds/world/level.dat").is_file());
    let map = properties::read_properties(&dir).unwrap();
    assert_eq!(map["online-mode"], "true");
    end(&manager, &dir);
}

#[test]
#[ignore]
fn chorus_runs() {
    let dir = place("chorus");
    let program = dir.join("chorus");
    if let Some(own) = std::env::var_os("FOGAT_CHORUS") {
        std::fs::copy(own, &program).unwrap();
    } else {
        let versions = chorus::versions().unwrap();
        println!("{versions:?}");
        chorus::install(&dir, &versions[0], &mut |line| println!("{line}")).unwrap();
    }
    chorus::first_settings(&dir, "My server", 19220).unwrap();
    players::add(&dir, PlayerList::Ops, "Un Nombre", None).unwrap();
    let manager = begin(&dir, &program, &program, &[]);
    assert!(std::net::TcpStream::connect(("127.0.0.1", 19220)).is_ok());
    manager.send_command(1, "list").unwrap();
    said(&manager, "There are 0/20");
    let backup = manager
        .with_bedrock_saving_paused(1, LIMIT, |sizes| {
            println!("{sizes:?}");
            assert!(sizes.keys().any(|k| k.ends_with("/db/CURRENT")));
            backups::create_backup_of(&dir, "manual", &sizes, &mut |_| {})
        })
        .unwrap();
    println!("{backup:?}");
    said(&manager, "Changes to the world are resumed.");
    let rules = fogat_core::gamerules::read(&dir).unwrap();
    println!("{} rules", rules.rules.len());
    end(&manager, &dir);
}

#[test]
#[ignore]
fn endstone_runs() {
    if std::env::var("BEDROCK_TERMS").as_deref() != Ok("accepted") {
        return println!("skipped: the terms are not accepted");
    }
    // `FOGAT_ENDSTONE`: one already installed, which is deleted at the end.
    let dir = std::env::var_os("FOGAT_ENDSTONE").map_or_else(|| place("endstone"), PathBuf::from);
    if !endstone::is_here(&dir) {
        let version = endstone::versions().unwrap().remove(0);
        assert!(endstone::install(&dir, &version, &mut |_| {}).is_err());
        properties::write_eula(&dir, true).unwrap();
        endstone::install(&dir, &version, &mut |line| println!("{line}")).unwrap();
    }
    bds::first_settings(&dir, "My server", 19230).unwrap();
    for plugin in ["endstone:endstone-tps", "endstone:endstone-sidebar"] {
        bedrock_plugins::install(&dir, endstone::KIND, plugin, &[], &mut |_| {}).unwrap();
    }
    let (python, arguments) = endstone::launch(&dir).unwrap();
    #[cfg(target_os = "macos")]
    let (python, arguments) = {
        let _ = (python, arguments);
        let path_in = |name: &str| PathBuf::from(std::env::var_os(name).expect(name));
        let shared = path_in("FOGAT_LINUX");
        fogat_core::small_linux::ensure(&shared, &mut |_| {}).unwrap();
        (
            path_in("FOGAT_MACHINE"),
            fogat_core::small_linux::arguments(&shared, &dir, 19230),
        )
    };
    let program = dir.join(bds::program(&dir).unwrap());
    let manager = begin(&dir, &program, &python, &arguments);
    manager.send_command(1, "plugins").unwrap();
    said(&manager, "Plugins (2)");
    manager.send_command(1, "list").unwrap();
    said(&manager, "0/");
    let backup = manager
        .with_bedrock_saving_paused(1, LIMIT, |sizes| {
            backups::create_backup_of(&dir, "manual", &sizes, &mut |_| {})
        })
        .unwrap();
    println!("{backup:?}");
    end(&manager, &dir);
}

/// The oldest version that works on this device, and then the newest over it.
#[test]
#[ignore]
fn an_older_bedrock_runs() {
    if std::env::var("BEDROCK_TERMS").as_deref() != Ok("accepted") {
        return println!("skipped: the terms are not accepted");
    }
    let dir = place("older");
    let versions = bds::versions().unwrap();
    properties::write_eula(&dir, true).unwrap();
    for (round, version) in [versions.last(), versions.first()].into_iter().enumerate() {
        let version = version.unwrap();
        bds::install(&dir, version, &mut |_| {}).unwrap();
        if round == 0 {
            bds::first_settings(&dir, "My server", 19240).unwrap();
        }
        let program = dir.join(bds::program(&dir).unwrap());
        #[cfg(not(target_os = "macos"))]
        let (runs, arguments) = (program.clone(), Vec::new());
        #[cfg(target_os = "macos")]
        let (runs, arguments) = {
            let path_in = |name: &str| PathBuf::from(std::env::var_os(name).expect(name));
            let shared = path_in("FOGAT_LINUX");
            fogat_core::small_linux::ensure(&shared, &mut |_| {}).unwrap();
            (
                path_in("FOGAT_MACHINE"),
                fogat_core::small_linux::arguments(&shared, &dir, 19240),
            )
        };
        let manager = begin(&dir, &program, &runs, &arguments);
        said(&manager, &format!("Version: {version}"));
        assert!(manager.stop(1, LIMIT).unwrap());
        println!("{version} works");
    }
    assert_eq!(properties::server_port(&dir), 19240);
    std::fs::remove_dir_all(dir).unwrap();
}
