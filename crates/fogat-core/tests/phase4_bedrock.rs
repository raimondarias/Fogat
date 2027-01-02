//! Mojang's Bedrock server from download to restore, only for who has accepted
//! Mojang's terms:
//! `BEDROCK_TERMS=accepted cargo test --test phase4_bedrock -- --ignored`
//! On a Mac also with `FOGAT_MACHINE`, the example `machine` of fogat-linux
//! already signed (`cargo run -p fogat-linux --example machine` does it), and
//! `FOGAT_LINUX`, a folder where to keep its Linux.
use fogat_core::players::{self, PlayerList};
use fogat_core::processes::ProcessManager;
use fogat_core::{addons, backups, bds, properties, worlds};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(60);

#[cfg(target_os = "macos")]
fn path_in(name: &str) -> std::path::PathBuf {
    std::env::var_os(name).expect(name).into()
}

fn start(manager: &ProcessManager, id: i64, dir: &Path) {
    let program = dir.join(bds::program(dir).unwrap());
    #[cfg(not(target_os = "macos"))]
    let (runs, arguments) = (program.clone(), Vec::new());
    #[cfg(target_os = "macos")]
    let (runs, arguments) = {
        let (machine, shared) = (path_in("FOGAT_MACHINE"), path_in("FOGAT_LINUX"));
        fogat_core::small_linux::ensure(&shared, &mut |_| {}).unwrap();
        let port = properties::server_port(dir);
        (
            machine,
            fogat_core::small_linux::arguments(&shared, dir, port),
        )
    };
    manager
        .start_with(id, dir, &program, &runs, &arguments)
        .unwrap();
    let from = Instant::now();
    while !manager.status(id).ready {
        assert!(
            manager.is_running(id) && from.elapsed() < LIMIT,
            "it did not start: {:#?}",
            manager.history(id)
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("ready in {:?}", from.elapsed());
}

fn console(manager: &ProcessManager) -> String {
    let lines = manager.history(1).into_iter().map(|l| l.text);
    lines.collect::<Vec<_>>().join("\n")
}

#[test]
#[ignore]
fn official_bedrock_server() {
    if std::env::var("BEDROCK_TERMS").as_deref() != Ok("accepted") {
        return println!("skipped: the terms are not accepted");
    }
    let dir = std::env::temp_dir().join(format!("fogat-official-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut progress = |_| {};
    let from = Instant::now();
    let step = |name: &str| println!("{:?} {name}", from.elapsed());
    let version = bds::versions().unwrap().remove(0);
    assert!(
        bds::install(&dir, &version, &mut progress).is_err(),
        "without terms"
    );
    properties::write_eula(&dir, true).unwrap();
    bds::install(&dir, &version, &mut progress).unwrap();
    step(&version);
    bds::first_settings(&dir, "My server; test", 19150).unwrap();

    let manager = ProcessManager::within(records(), Arc::new(|_, _| {}));
    // An add-on added before the world exists.
    let source = dir.join("mine.mcpack");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&source).unwrap());
    zip.start_file("manifest.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    std::io::Write::write_all(
        &mut zip,
        br#"{ "format_version": 2, "header": { "name": "My rules", "description": "d", "uuid": "11111111-2222-3333-4444-555555555555", "version": [1,0,0], "min_engine_version": [1,20,0] },
        "modules": [ { "type": "data", "uuid": "11111111-2222-3333-4444-555555555556", "version": [1,0,0] } ] }"#,
    )
    .unwrap();
    zip.finish().unwrap();
    let world = properties::level_name(&dir);
    addons::add(&dir, &world, &source).unwrap();
    assert_eq!(addons::list(&dir, &world).unwrap().len(), 1);

    start(&manager, 1, &dir);
    assert!(
        console(&manager).contains("My rules"),
        "{}",
        console(&manager)
    );
    assert!(std::net::TcpStream::connect(("127.0.0.1", 19150)).is_ok());

    players::add(&dir, PlayerList::Whitelist, "My Name", None).unwrap();
    manager
        .send_command(1, bds::reload_command(PlayerList::Whitelist).unwrap())
        .unwrap();
    manager.send_command(1, "allowlist list").unwrap();

    let backup = manager
        .with_bedrock_saving_paused(1, LIMIT, |sizes| {
            assert!(
                sizes.keys().any(|k| k.ends_with("/db/CURRENT")),
                "{sizes:?}"
            );
            backups::create_backup_of(&dir, "manual", &sizes, &mut |_| {})
        })
        .unwrap();
    step("copied");
    std::thread::sleep(Duration::from_secs(1));
    let said = console(&manager);
    assert!(said.contains("\"name\":\"My Name\""), "{said}");
    assert!(said.contains("Changes to the world are resumed"), "{said}");
    assert!(manager.stop(1, LIMIT).unwrap());
    step("stopped");
    assert_eq!(manager.status(1).crashed_at, None);
    assert!(worlds::list_worlds(&dir).unwrap()[0].active);

    // An update keeps everything, and what was copied opens again.
    bds::install(&dir, &version, &mut progress).unwrap();
    assert_eq!(properties::server_port(&dir), 19150);
    step("updated");
    let old = backups::restore_backup(&dir, &backup.file_name).unwrap();
    std::fs::remove_dir_all(old).unwrap();
    step("restored");
    start(&manager, 1, &dir);
    let said = console(&manager);
    assert!(!said.to_lowercase().contains("corrupt"), "{said}");
    assert!(said.contains("My rules"));

    // Another one at the same time, on the next port.
    let other = dir.with_extension("other");
    std::fs::create_dir_all(&other).unwrap();
    properties::write_eula(&other, true).unwrap();
    bds::install(&other, &version, &mut progress).unwrap();
    bds::first_settings(&other, "Otro", 19151).unwrap();
    start(&manager, 2, &other);
    let said = manager.history(2).into_iter().map(|l| l.text);
    println!("{}", said.collect::<Vec<_>>().join("\n"));
    assert!(manager.stop(2, LIMIT).unwrap());
    std::fs::remove_dir_all(&other).unwrap();
    assert!(manager.stop(1, LIMIT).unwrap());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Where the running servers of this test are noted down.
fn records() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("fogat-phase4-bedrock-{}", std::process::id()))
}
