//! What a Bedrock player carries, read while Mojang's server runs. Only for
//! who has accepted Mojang's terms, with a copy of a server somebody has
//! played in (`FOGAT_BEDROCK_DIR`, a copy: it is started and then deleted):
//! `BEDROCK_TERMS=accepted cargo test --test bedrock_players -- --ignored`
//! On a Mac also `FOGAT_MACHINE` and `FOGAT_LINUX`, like `phase4_bedrock`.
use fogat_core::processes::ProcessManager;
use fogat_core::{bds, playerdata, players, properties};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(60);

fn path_in(name: &str) -> PathBuf {
    std::env::var_os(name).expect(name).into()
}

#[test]
#[ignore]
fn what_they_carry_is_read_with_the_server_on() {
    if std::env::var("BEDROCK_TERMS").as_deref() != Ok("accepted") {
        return println!("skipped: the terms are not accepted");
    }
    let dir = path_in("FOGAT_BEDROCK_DIR");
    let mut settings = properties::read_properties(&dir).unwrap();
    settings.insert("server-port".to_string(), "19170".to_string());
    settings.insert("server-portv6".to_string(), "19171".to_string());
    properties::write_properties(&dir, &settings).unwrap();
    let xuid = players::known_players(&dir, &[])
        .into_iter()
        .find_map(|player| player.uuid)
        .unwrap();
    let before = playerdata::read(&dir, &xuid).unwrap().unwrap();
    println!("off: {:?}", before.inventory);

    let records = std::env::temp_dir().join(format!("fogat-carried-{}", std::process::id()));
    let manager = ProcessManager::within(records.clone(), Arc::new(|_, _| {}));
    let program = dir.join(bds::program(&dir).unwrap());
    #[cfg(not(target_os = "macos"))]
    let (runs, arguments) = (program.clone(), Vec::new());
    #[cfg(target_os = "macos")]
    let (runs, arguments) = {
        let shared = path_in("FOGAT_LINUX");
        fogat_core::small_linux::ensure(&shared, &mut |_| {}).unwrap();
        (
            path_in("FOGAT_MACHINE"),
            fogat_core::small_linux::arguments(&shared, &dir, 19170),
        )
    };
    manager
        .start_with(1, &dir, &program, &runs, &arguments)
        .unwrap();
    let from = Instant::now();
    while !manager.status(1).ready {
        assert!(
            manager.is_running(1) && from.elapsed() < LIMIT,
            "it did not start: {:#?}",
            manager.history(1)
        );
        std::thread::sleep(Duration::from_millis(100));
    }

    let held = || {
        manager.with_bedrock_saving_paused(1, LIMIT, |sizes| {
            let world = format!("{}/db/CURRENT", properties::level_name(&dir));
            assert!(sizes.contains_key(&world), "{sizes:?}");
            let state = playerdata::read_bedrock(&dir, &xuid, Some(&sizes))?;
            Ok((sizes.len(), state.unwrap()))
        })
    };
    // Two at once, as a backup and somebody looking would be.
    let (one, two) = std::thread::scope(|scope| {
        let other = scope.spawn(held);
        let from = Instant::now();
        let one = held().unwrap();
        println!("held {} files, read in {:?}", one.0, from.elapsed());
        (one.1, other.join().unwrap().unwrap().1)
    });
    for now in [&one, &two] {
        assert_eq!(now.inventory, before.inventory);
        assert_eq!(now.position, before.position);
    }
    assert_eq!(
        playerdata::read(&dir, &xuid).unwrap().unwrap().inventory,
        before.inventory
    );

    // The console understands how an item is taken away.
    let slot = playerdata::bedrock_slot_name("inventory", 0).unwrap();
    let command = players::empty_bedrock_slot_command("Somebody", &slot).unwrap();
    manager.send_command(1, &command).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    let said: Vec<String> = manager.history(1).into_iter().map(|l| l.text).collect();
    let said = said.join("\n");
    println!("{}", said.split("Somebody").last().unwrap_or_default());
    assert!(!said.contains("Syntax error"), "{said}");
    assert!(manager.stop(1, LIMIT).unwrap());
    std::fs::remove_dir_all(&dir).unwrap();
    let _ = std::fs::remove_dir_all(records);
}
