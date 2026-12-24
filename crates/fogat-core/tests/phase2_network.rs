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
    downloads::ejecutar_pasos(&build.installation, &server_dir, &mut |m| {
        println!("[install] {m}")
    })
    .expect("Paper installation");
    let jar = server_dir.join("server.jar");
    assert!(jar.is_file(), "server.jar after installing");

    let lineas: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let lineas_sink = Arc::clone(&lineas);
    let pm = ProcessManager::new(Arc::new(move |_id, line| {
        println!("[console] {line}");
        if let Ok(mut todas) = lineas_sink.lock() {
            todas.push(line);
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
