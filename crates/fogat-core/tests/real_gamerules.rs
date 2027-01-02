//! Game rules with a real server, on a temporary copy. It needs one whose EULA
//! a person has already accepted: this test never accepts it.
//!
//! FOGAT_TEST_SERVER=/path/to/server FOGAT_TEST_JDK=/path/to/jdk \
//!   cargo test -p fogat-core --test real_gamerules -- --ignored
//!
//! With FOGAT_TEST_JAR it runs that server program instead, with a new world.
//! For Bedrock: BEDROCK_TERMS=accepted, and no FOGAT_TEST_SERVER.
use fogat_core::gamerules::{self, GameRules, RuleValue};
use fogat_core::processes::ProcessManager;
use fogat_core::startup::Startup;
use fogat_core::{bds, import, properties};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(240);

fn start(manager: &ProcessManager, dir: &Path) {
    if bds::is_bedrock(dir) {
        let program = dir.join(bds::program(dir).unwrap());
        manager.start_with(1, dir, &program, &program, &[]).unwrap();
    } else {
        let jar = dir.join(import::detect_jar(dir).unwrap());
        let java = PathBuf::from(std::env::var_os("FOGAT_TEST_JDK").unwrap()).join("bin/java");
        let arguments = Startup::default()
            .arguments(1536, 21, &jar.to_string_lossy())
            .unwrap();
        manager.start_with(1, dir, &jar, &java, &arguments).unwrap();
    }
    let from = Instant::now();
    while !manager.status(1).ready {
        assert!(
            manager.is_running(1) && from.elapsed() < LIMIT,
            "it did not start: {:#?}",
            manager.history(1)
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Changes every rule that is safe to, and says to what.
fn others(rules: &GameRules) -> BTreeMap<String, RuleValue> {
    let mut changes = BTreeMap::new();
    for rule in &rules.rules {
        let value = match rule.value {
            RuleValue::Switch(on) => RuleValue::Switch(!on),
            RuleValue::Number(number) => RuleValue::Number(number + 1),
        };
        changes.insert(rule.id.clone(), value);
    }
    changes
}

fn now(rules: &GameRules) -> BTreeMap<String, RuleValue> {
    let rules = rules.rules.iter();
    rules.map(|rule| (rule.id.clone(), rule.value)).collect()
}

fn holders(dir: &Path, base: &Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            holders(&path, base, found);
        } else if ["level.dat", "game_rules.dat"].contains(&&*entry.file_name().to_string_lossy()) {
            found.push(path.strip_prefix(base).unwrap().display().to_string());
        }
    }
}

#[test]
#[ignore = "needs a real server whose EULA a person accepted"]
fn rules_change_on_and_off() {
    let base = tempfile::tempdir().unwrap();
    let dir = if let Some(source) = std::env::var_os("FOGAT_TEST_SERVER") {
        let source = PathBuf::from(source);
        assert_eq!(properties::eula_accepted(&source), Some(true));
        if let Some(jar) = std::env::var_os("FOGAT_TEST_JAR") {
            let dir = base.path().join("copy");
            std::fs::create_dir_all(&dir).unwrap();
            for file in ["eula.txt", "server.properties"] {
                std::fs::copy(source.join(file), dir.join(file)).unwrap();
            }
            std::fs::copy(jar, dir.join("server.jar")).unwrap();
            dir
        } else {
            import::import_folder(&source, base.path(), "copy").unwrap()
        }
    } else {
        assert_eq!(std::env::var("BEDROCK_TERMS").as_deref(), Ok("accepted"));
        let dir = base.path().join("copy");
        std::fs::create_dir_all(&dir).unwrap();
        properties::write_eula(&dir, true).unwrap();
        bds::install(&dir, &bds::versions().unwrap()[0], &mut |_| {}).unwrap();
        bds::first_settings(&dir, "Rules", 19160).unwrap();
        dir
    };
    if !bds::is_bedrock(&dir) {
        let port = std::env::var("FOGAT_TEST_PORT").unwrap_or("25741".into());
        let mut map = properties::read_properties(&dir).unwrap();
        map.insert("server-port".into(), port);
        map.insert("server-ip".into(), "127.0.0.1".into());
        properties::write_properties(&dir, &map).unwrap();
    }

    let manager = ProcessManager::within(records(), Arc::new(|_, _| {}));
    start(&manager, &dir);
    let first = gamerules::read_live(&manager, 1, &dir).unwrap();
    let mut found = Vec::new();
    holders(&dir, &dir, &mut found);
    println!("{} rules; {found:#?}", first.rules.len());
    assert!(first.rules.len() > 20, "{first:#?}");

    // The lowest limit of commands can be undone.
    for limit in first.rules.iter().filter(|r| {
        r.id.to_lowercase().contains("maxcommandchain") || r.id.contains("max_command_sequence")
    }) {
        for value in [RuleValue::Number(1), limit.value] {
            let one = BTreeMap::from([(limit.id.clone(), value)]);
            let now = gamerules::save_live(&manager, 1, &dir, &one).unwrap();
            assert!(now
                .rules
                .iter()
                .any(|r| r.id == limit.id && r.value == value));
        }
    }

    // On, one at a time only to know which one fails.
    let wanted = others(&first);
    if gamerules::save_live(&manager, 1, &dir, &wanted).is_err() {
        for (id, value) in &wanted {
            let one = BTreeMap::from([(id.clone(), *value)]);
            if let Err(err) = gamerules::save_live(&manager, 1, &dir, &one) {
                println!("REFUSED {id} = {value}: {err}");
            }
        }
    }
    let live = gamerules::read_live(&manager, 1, &dir).unwrap();
    assert!(manager.stop(1, LIMIT).unwrap());
    assert_eq!(now(&gamerules::read(&dir).unwrap()), now(&live));

    // Off: back to the first ones, and the server takes them.
    gamerules::save(&dir, &now(&first)).unwrap();
    start(&manager, &dir);
    let after = gamerules::read_live(&manager, 1, &dir).unwrap();
    assert!(manager.stop(1, LIMIT).unwrap());
    for (id, value) in now(&first) {
        assert_eq!(now(&after).get(&id), Some(&value), "{id}");
    }
    println!(
        "changed on: {}; back off: all",
        now(&live)
            .iter()
            .filter(|(id, v)| wanted[*id] == **v)
            .count()
    );
}

/// Where the running servers of this test are noted down.
fn records() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("fogat-real-gamerules-{}", std::process::id()))
}
