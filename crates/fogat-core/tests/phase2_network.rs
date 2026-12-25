//! Prueba de red de la Fase 2 (ignorada por defecto): descarga un Paper real
//! vía mcjars.app, instala el Java que pide esa versión y arranca el servidor
//! hasta el aviso del EULA. No acepta el EULA: ningún servidor de prueba
//! queda aceptado por este test.
#[test]
#[ignore = "requiere red y descarga Java + Paper (lento)"]
fn paper_starts_until_the_eula_notice() {
    use fogat_core::downloads;
    use fogat_core::java;
    use fogat_core::mcjars;
    use fogat_core::processes::ProcessManager;
    use fogat_core::properties;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    let base = std::env::temp_dir().join(format!("fogat-fase2-{}", std::process::id()));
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

    let lineas: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let lineas_sink = Arc::clone(&lineas);
    let pm = ProcessManager::new(Arc::new(move |_id, line| {
        println!("[console] {}", line.text);
        if let Ok(mut todas) = lineas_sink.lock() {
            todas.push(line.text);
        }
    }));
    pm.start(1, &server_dir, &jar, &java_bin, 2048)
        .expect("server start");

    let start_idx = Instant::now();
    let mut proceso_salio = false;
    while start_idx.elapsed() < Duration::from_secs(120) {
        if !pm.is_running(1) {
            proceso_salio = true;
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

    let text = lineas.lock().expect("líneas").join("\n");
    assert!(
        text.to_lowercase().contains("eula"),
        "the console should mention the EULA; process_exited={proceso_salio}, output:\n{text}"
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
    let pm = ProcessManager::new(Arc::new(|_, _| {}));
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
    for (preset, reserve_ram) in [(Preset::G1, true), (Preset::Zgc, false)] {
        let startup = Startup {
            preset,
            reserve_ram,
            java_args: "-Dfogat.test=\"a b\"".to_string(),
            ..Startup::default()
        };
        let arguments = startup
            .arguments(1024, 21, &jar.to_string_lossy())
            .expect("valid arguments");
        let pm = ProcessManager::new(Arc::new(|_, _| {}));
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
