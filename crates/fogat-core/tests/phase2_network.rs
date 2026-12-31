//! Network test of phase 2 (ignored by default): downloads a real Paper from
//! mcjars.app, installs the Java that version asks for and starts the server
//! as far as the EULA notice. It never accepts the EULA.
#[test]
#[ignore = "requires network access; downloads Java and Paper (slow)"]
fn paper_starts_until_the_eula_notice() {
    use fogat_core::downloads;
    use fogat_core::java;
    use fogat_core::mcjars;
    use fogat_core::processes::ProcessManager;
    use fogat_core::properties;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    let base = std::env::temp_dir().join(format!("fogat-phase2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let server_dir = base.join("server");
    let managed = base.join("jdks");

    let build = mcjars::latest_build("Paper", "1.21.4").expect("Paper build on mcjars");
    let major = mcjars::required_java("1.21.4").expect("Java for 1.21.4 on mcjars");
    assert_eq!(major, 21);

    let java_bin = java::ensure_java(major, &managed, None, &mut |m| println!("[java] {m}"))
        .expect("Java 21 available");
    downloads::execute_steps(&build.installation, &server_dir, &mut |m| {
        println!("[install] {m}")
    })
    .expect("Paper installation");
    let jar = server_dir.join("server.jar");
    assert!(jar.is_file(), "server.jar after installing");

    let lines: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let lines_sink = Arc::clone(&lines);
    let pm = ProcessManager::within(
        records(),
        Arc::new(move |_id, line| {
            println!("[console] {}", line.text);
            if let Ok(mut all) = lines_sink.lock() {
                all.push(line.text);
            }
        }),
    );
    pm.start(1, &server_dir, &jar, &java_bin, 2048)
        .expect("server start");

    let start_idx = Instant::now();
    let mut process_exited = false;
    while start_idx.elapsed() < Duration::from_secs(120) {
        if !pm.is_running(1) {
            process_exited = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    if pm.is_running(1) {
        let _ = pm.stop(1, Duration::from_secs(20));
        if pm.is_running(1) {
            let _ = pm.kill(1);
        }
    }
    assert!(!pm.is_running(1), "the server stayed stopped");

    let text = lines.lock().expect("lines").join("\n");
    assert!(
        text.to_lowercase().contains("eula"),
        "the console should mention the EULA; process_exited={process_exited}, output:\n{text}"
    );
    assert_eq!(
        properties::eula_accepted(&server_dir),
        Some(false),
        "without accepting the EULA, eula.txt must stay false"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// Each server type installs from mcjars and its jar starts as far as the EULA
/// notice (never accepted here). `FOGAT_TEST_JDK` points to a Java 21 folder,
/// so it is not downloaded once per type.
fn type_reaches_the_eula_notice(kind: &str) {
    use fogat_core::{downloads, import, java, mcjars, processes::ProcessManager};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    let base = std::env::temp_dir().join(format!("fogat-type-{}-{kind}", std::process::id()));
    let server_dir = base.join("server");
    let jdk = std::env::var_os("FOGAT_TEST_JDK").map(std::path::PathBuf::from);
    let java_bin = java::ensure_java(21, &base.join("jdks"), jdk.as_deref(), &mut |_| {})
        .expect("Java 21 available");
    let build = mcjars::latest_build(kind, "1.21.4").expect("build on mcjars");
    downloads::execute_steps(&build.installation, &server_dir, &mut |_| {}).expect("installation");
    let jar = import::detect_jar(&server_dir).expect("a server jar");
    let pm = ProcessManager::within(records(), Arc::new(|_, _| {}));
    pm.start(1, &server_dir, &server_dir.join(jar), &java_bin, 1024)
        .expect("server start");
    let started_at = Instant::now();
    while pm.is_running(1) && started_at.elapsed() < Duration::from_secs(180) {
        std::thread::sleep(Duration::from_millis(250));
    }
    let _ = pm.kill(1);
    let text: Vec<String> = pm.history(1).into_iter().map(|l| l.text).collect();
    let text = text.join("\n");
    assert!(text.to_lowercase().contains("eula"), "{kind}:\n{text}");
    let _ = std::fs::remove_dir_all(&base);
}

macro_rules! type_tests {
    ($($name:ident => $kind:literal),* $(,)?) => {$(
        #[test]
        #[ignore = "requires network access; downloads a server"]
        fn $name() {
            type_reaches_the_eula_notice($kind);
        }
    )*};
}

type_tests! {
    installs_vanilla => "Vanilla",
    installs_purpur => "Purpur",
    installs_fabric => "Fabric",
    installs_forge => "Forge",
    installs_neoforge => "NeoForge",
    installs_quilt => "Quilt",
}

/// What mcjars answers for the newest version of each type is understood.
#[test]
#[ignore = "requires network access"]
fn every_type_has_a_build_to_install() {
    use fogat_core::mcjars;
    for kind in [
        "Paper", "Leaf", "Purpur", "Spigot", "Folia", "Arclight", "Sponge", "Vanilla", "Fabric",
        "Quilt", "Forge", "NeoForge",
    ] {
        let versions = mcjars::list_versions(kind).unwrap_or_else(|err| panic!("{kind}: {err}"));
        mcjars::latest_build(kind, &versions[0]).unwrap_or_else(|err| panic!("{kind}: {err}"));
        mcjars::required_java(&versions[0]).unwrap_or_else(|err| panic!("{kind}: {err}"));
    }
}

/// Every optimization starts a real server, also in the newest Java.
/// `FOGAT_TEST_JDK` works as in the tests above.
#[test]
#[ignore = "requires network access; downloads a server"]
fn optimizations_start_a_real_server() {
    use fogat_core::startup::{Preset, Startup};
    use fogat_core::{downloads, import, java, mcjars, processes::ProcessManager};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    let base = std::env::temp_dir().join(format!("fogat-presets-{}", std::process::id()));
    let dir = base.join("server");
    let jdk = std::env::var_os("FOGAT_TEST_JDK").map(std::path::PathBuf::from);
    let java_bin = java::ensure_java(21, &base.join("jdks"), jdk.as_deref(), &mut |_| {})
        .expect("Java 21 available");
    let build = mcjars::latest_build("Vanilla", "1.21.4").expect("build on mcjars");
    downloads::execute_steps(&build.installation, &dir, &mut |_| {}).expect("installation");
    let jar = dir.join(import::detect_jar(&dir).expect("a server jar"));
    for (preset, reserve_ram) in Preset::READY
        .into_iter()
        .filter(|preset| *preset != Preset::None)
        .map(|preset| (preset, preset == Preset::G1))
    {
        let startup = Startup {
            preset,
            reserve_ram,
            java_args: "-Dfogat.test=\"a b\"".to_string(),
            ..Startup::default()
        };
        let arguments = startup
            .arguments(1024, 21, &jar.to_string_lossy())
            .expect("valid arguments");
        let pm = ProcessManager::within(records(), Arc::new(|_, _| {}));
        pm.start_with(1, &dir, &jar, &java_bin, &arguments)
            .expect("server start");
        let from = Instant::now();
        while pm.is_running(1) && from.elapsed() < Duration::from_secs(90) {
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = pm.kill(1);
        let text: Vec<String> = pm.history(1).into_iter().map(|l| l.text).collect();
        let text = text.join("\n");
        assert!(text.to_lowercase().contains("eula"), "{preset:?}:\n{text}");
        assert!(!text.contains("Unrecognized"), "{preset:?}:\n{text}");
        assert_eq!(pm.status(1).crashed_at, None, "the EULA notice is no crash");
    }
    let _ = std::fs::remove_dir_all(&base);
}

fn java_installs(major: i64) {
    let base = std::env::temp_dir().join(format!("fogat-java-{}-{major}", std::process::id()));
    let bin = fogat_core::java::ensure_java(major, &base, None, &mut |_| {}).expect("Java");
    assert!(bin.starts_with(&base), "downloaded, not from the system");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
#[ignore = "requires network access; downloads Java 17"]
fn installs_java_17() {
    java_installs(17);
}

#[test]
#[ignore = "requires network access; downloads Java 8"]
fn installs_java_8() {
    java_installs(8);
}

/// Where the running servers of this test are noted down.
fn records() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("fogat-phase2-network-{}", std::process::id()))
}

/// Needs Minecraft installed on this PC, and downloads and prepares for some
/// minutes. FOGAT_HORIZON is a folder to keep what is shared between tries.
#[test]
#[ignore = "needs a copy of Minecraft and downloads 110 MB"]
fn horizon_installs_opens_and_closes() {
    use fogat_core::{horizon, java, properties};
    use std::io::Write;
    use std::process::{Command, Stdio};

    let root = tempfile::tempdir().unwrap();
    let shared = std::env::var_os("FOGAT_HORIZON")
        .map_or_else(|| root.path().join("shared"), std::path::PathBuf::from);
    let server = root.path().join("server");
    std::fs::create_dir(&server).unwrap();
    let version = horizon::versions(&shared).unwrap().remove(0);
    let find = |major: i64, progress: fogat_core::mcjars::ProgressCallback<'_>| {
        java::ensure_java(major, &shared.join("jdks"), None, progress)
    };
    let mut said = Vec::new();
    let program = horizon::install(&server, &version, &shared, &find, &mut |text| {
        said.push(text)
    })
    .unwrap();
    println!("{} steps, last: {:?}", said.len(), said.last());
    properties::write_eula(&server, true).unwrap();
    let mut map = properties::read_properties(&server).unwrap();
    map.insert("server-port".into(), "25633".into());
    map.insert("motd".into(), "Hola §aFogat".into());
    map.insert("online-mode".into(), "false".into());
    properties::write_properties(&server, &map).unwrap();
    horizon::before_start(&server, &shared).unwrap();

    let started = std::time::Instant::now();
    let mut child = Command::new(server.join(&program))
        .arg("run")
        .current_dir(&server)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let output = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut input = child.stdin.take().unwrap();
    let mut opened = false;
    for line in std::io::BufRead::lines(output).map_while(Result::ok) {
        if line.contains("Done (") {
            opened = true;
            println!("{line} after {:?}", started.elapsed());
            std::net::TcpStream::connect(("127.0.0.1", 25633)).unwrap();
            writeln!(input, "stop").unwrap();
        }
    }
    assert!(opened && child.wait().unwrap().success());
    // It wrote them itself: what it says must be what it was told.
    let after = properties::read_properties(&server).unwrap();
    assert_eq!(after.get("server-port").unwrap(), "25633");
    assert_eq!(after.get("motd").unwrap(), "Hola §aFogat");
    horizon::before_start(&server, &shared).unwrap();
}
