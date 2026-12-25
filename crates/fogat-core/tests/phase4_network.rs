//! Real downloads of what Bedrock players need. Run with `--ignored`.
use fogat_core::geyser;
use std::path::PathBuf;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fogat-bedrock-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn files(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().to_lowercase())
        .collect();
    names.sort();
    names
}

fn enable(dir: &std::path::Path, kind: &str, version: &str) -> Result<u16, String> {
    let mut rows = Vec::new();
    let port = geyser::enable(
        dir,
        kind,
        version,
        Vec::new(),
        &[19132],
        &mut |_| {},
        &mut |done| {
            rows.extend(done.files.clone());
            Ok(())
        },
    )
    .map_err(|e| e.to_string())?;
    assert!(rows.iter().any(|r| r.project_id.is_some()));
    Ok(port)
}

#[test]
#[ignore]
fn old_paper_gets_viaversion_too_and_updating_leaves_no_copies() {
    let dir = folder("paper");
    let port = enable(&dir, "Paper", "1.21.4").unwrap();
    assert!(port > 19132);
    assert!(!geyser::has_update(&dir, "Paper", "1.21.4").unwrap());
    for name in files(&dir.join("plugins")) {
        let path = dir.join("plugins").join(&name);
        let good = std::fs::read(&path).unwrap();
        std::fs::write(&path, "older").unwrap();
        assert!(
            geyser::has_update(&dir, "Paper", "1.21.4").unwrap(),
            "{name}"
        );
        std::fs::write(&path, good).unwrap();
    }
    std::fs::write(dir.join("plugins/Geyser-Spigot-old.jar"), "").unwrap();
    geyser::disable(&dir, "Paper").unwrap();
    assert_eq!(geyser::bedrock_port(&dir), None);
    assert_eq!(enable(&dir, "Paper", "1.21.4").unwrap(), port);
    let names = files(&dir.join("plugins"));
    assert_eq!(names.len(), 3, "{names:?}");
    assert!(names.iter().any(|n| n.starts_with("viaversion")));
    assert_eq!(geyser::bedrock_port(&dir), Some(port));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore]
fn mods_only_for_the_newest_minecraft() {
    let dir = folder("old-mods");
    let err = enable(&dir, "Fabric", "1.21.4").unwrap_err();
    assert!(err.contains("Bedrock players need Minecraft"), "{err}");
    let newest = err.split("Minecraft ").nth(1).unwrap();
    let newest = newest.split(". ").next().unwrap().to_string();
    for (kind, count) in [("Fabric", 3), ("NeoForge", 2)] {
        let dir = folder(kind);
        enable(&dir, kind, &newest).unwrap();
        let names = files(&dir.join("mods"));
        assert_eq!(names.len(), count, "{names:?}");
        assert!(geyser::bedrock_port(&dir).is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
