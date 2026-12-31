//! Phase 3 live checks (ignored by default): Modrinth search and compatible
//! version listing must return usable data through the real API.
#[test]
#[ignore = "requires network access to api.modrinth.com"]
fn modrinth_search_and_versions() {
    use fogat_core::modrinth;

    let filters = modrinth::Filters {
        query: "essentialsx".into(),
        loaders: vec!["paper".into()],
        game_version: Some("1.21.4".into()),
        limit: 5,
        ..Default::default()
    };
    let results = modrinth::search(modrinth::ContentKind::Mod, &filters)
        .expect("Modrinth search")
        .hits;
    assert!(!results.is_empty(), "search returned no projects");
    let project = results
        .iter()
        .find(|p| p.slug == "essentialsx")
        .expect("EssentialsX in the results");

    let versions =
        modrinth::project_versions(&project.project_id, "1.21.4", &["paper"]).expect("versions");
    assert!(!versions.is_empty(), "no Paper 1.21.4 versions");
    let primary = versions[0].primary_file().expect("primary file");
    assert!(primary.filename.ends_with(".jar"), "primary file is a jar");
    assert!(
        primary.hashes.sha1.is_some() || primary.hashes.sha512.is_some(),
        "Modrinth publishes a checksum for the file"
    );
}

#[test]
#[ignore = "requires network access to modrinth.com"]
fn installs_updates_and_keeps_one_file_per_project() {
    use fogat_core::{content, modrinth};

    let dir = std::env::temp_dir().join(format!("fogat-modrinth-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp folder");
    // Mod Menu needs Fabric API and Text Placeholder API: real dependencies.
    let versions =
        modrinth::project_versions("mOgUt4GM", "1.21.4", &["fabric"]).expect("Mod Menu versions");
    assert!(versions.len() >= 2, "an old and a new version to compare");
    let old = versions.last().expect("oldest");
    let new = versions.first().expect("newest");
    let first = content::install_version(&dir, "Fabric", old, "1.21.4", None, &[], &mut |_| {})
        .expect("first installation");
    assert!(first.files.len() >= 2, "with its dependencies: {first:?}");
    let second = content::install_version(
        &dir,
        "Fabric",
        new,
        "1.21.4",
        None,
        &first.files,
        &mut |_| {},
    )
    .expect("update");
    let on_disk = std::fs::read_dir(dir.join("mods")).expect("mods").count();
    assert_eq!(
        on_disk,
        first.files.len(),
        "one file per project: {second:?}"
    );
    assert!(!dir.join(content::STAGING_DIR).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "requires network access to api.mojang.com"]
fn finds_a_player_who_never_joined() {
    use fogat_core::players::{self, PlayerList};

    let dir = std::env::temp_dir().join(format!("fogat-mojang-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp folder");
    let entries = players::add(&dir, PlayerList::Whitelist, "Notch", None).expect("known account");
    assert_eq!(
        entries[0].uuid.as_deref(),
        Some("069a79f4-44e9-4726-a5be-fca90e38aaf5")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

use fogat_core::modrinth;

fn fabric_modpacks(offset: u32) -> Vec<modrinth::ProjectSummary> {
    let filters = modrinth::Filters {
        loaders: vec!["fabric".into()],
        game_version: Some("1.21.1".into()),
        sort: modrinth::Sort::Downloads,
        limit: 3,
        offset,
        ..Default::default()
    };
    modrinth::search(modrinth::ContentKind::Modpack, &filters)
        .expect("search")
        .hits
}

#[test]
#[ignore = "real network: Modrinth"]
fn filters_and_installs_a_datapack() {
    use fogat_core::{content, worlds};

    let mut filters = modrinth::Filters {
        categories: vec!["worldgen".into()],
        game_version: Some("1.21.4".into()),
        sort: modrinth::Sort::Downloads,
        limit: 5,
        ..Default::default()
    };
    let search = |filters: &modrinth::Filters| {
        modrinth::search(modrinth::ContentKind::Datapack, filters).expect("search")
    };
    let page = search(&filters);
    assert!(page.total > 5 && page.hits.len() == 5);
    let project = page.hits[0].project_id.clone();
    filters.hide.push(project.clone());
    let without = search(&filters);
    assert_eq!(without.total, page.total - 1);
    assert!(without.hits.iter().all(|hit| hit.project_id != project));

    let dir = std::env::temp_dir().join(format!("fogat-datapack-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp folder");
    let version = modrinth::project_versions(&project, "1.21.4", &["datapack"])
        .expect("versions")
        .remove(0);
    let packs = worlds::datapacks_dir(&dir, "world").expect("folder");
    let outcome =
        content::install_datapack(None, &dir, packs, &version, "1.21.4", &[], &mut |_| {})
            .expect("install");
    let listed = worlds::list_datapacks(&dir, "world").expect("list");
    println!("{listed:?}");
    assert_eq!(listed.len(), outcome.files.len());
    assert!(listed.iter().all(|pack| pack.valid));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "real network: Modrinth"]
fn finds_downloads_and_reads_a_modpack() {
    let found = fabric_modpacks(0);
    assert!(!found.is_empty());
    let second = fabric_modpacks(3);
    assert_ne!(found[0].project_id, second[0].project_id);
    let versions = modrinth::all_versions(&found[0].project_id, &["fabric"]).expect("versions");
    let version = versions
        .iter()
        .find(|v| v.game_versions.contains(&"1.21.1".to_string()))
        .expect("a version that fits");
    let file = version.primary_file().expect("file");
    let dir = std::env::temp_dir().join(format!("fogat-pack-{}", std::process::id()));
    let path = dir.join("pack.mrpack");
    fogat_core::downloads::download_file(
        &file.url,
        &path,
        file.size,
        None,
        file.hashes.sha1.as_deref(),
        None,
        &mut |_| {},
    )
    .expect("download");
    let info = fogat_core::content::inspect_mrpack(&path).expect("inspect");
    println!("{info:?}");
    assert_eq!(info.version, "1.21.1");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
#[ignore = "real network: Modrinth"]
fn recognizes_a_file_by_its_hash() {
    let version = modrinth::project_versions("P7dR8mSH", "1.21.1", &["fabric"])
        .expect("versions")
        .remove(0);
    let sha1 = version
        .primary_file()
        .expect("file")
        .hashes
        .sha1
        .clone()
        .expect("sha1");
    let found = modrinth::versions_by_sha1(std::slice::from_ref(&sha1)).expect("lookup");
    assert_eq!(found[&sha1].project_id, version.project_id);
}

/// What the app does to create a server from a modpack: read which software it
/// needs, install that, add the modpack and start as far as the EULA notice
/// (never accepted here). `FOGAT_TEST_JDK` points to a Java 21 folder.
#[test]
#[ignore = "real network: Modrinth and mcjars; downloads a server"]
fn a_modpack_server_reaches_the_eula_notice() {
    use fogat_core::{content, downloads, import, java, mcjars, processes::ProcessManager};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    let base = std::env::temp_dir().join(format!("fogat-pack-server-{}", std::process::id()));
    let server_dir = base.join("server");
    let path = base.join("pack.mrpack");
    let found = fabric_modpacks(0);
    let versions = modrinth::all_versions(&found[0].project_id, &["fabric"]).expect("versions");
    let version = versions
        .iter()
        .find(|v| v.game_versions.contains(&"1.21.1".to_string()))
        .expect("a version that fits");
    let file = version.primary_file().expect("file");
    downloads::download_file(
        &file.url,
        &path,
        file.size,
        None,
        file.hashes.sha1.as_deref(),
        None,
        &mut |_| {},
    )
    .expect("download");
    let info = content::inspect_mrpack(&path).expect("inspect");

    let build = mcjars::latest_build(&info.kind, &info.version).expect("build on mcjars");
    downloads::execute_steps(&build.installation, &server_dir, &mut |_| {}).expect("installation");
    let outcome =
        content::import_mrpack(&server_dir, &info.kind, &info.version, &path, &mut |_| {})
            .expect("modpack");
    println!("{info:?} {outcome:?}");
    let mods = std::fs::read_dir(server_dir.join("mods"))
        .expect("mods")
        .count();
    assert!(mods > 0, "the modpack brings mods");

    let jdk = std::env::var_os("FOGAT_TEST_JDK").map(std::path::PathBuf::from);
    let java_bin = java::ensure_java(21, &base.join("jdks"), jdk.as_deref(), &mut |_| {})
        .expect("Java 21 available");
    let jar = import::detect_jar(&server_dir).expect("a server jar");
    let pm = ProcessManager::within(records(), Arc::new(|_, _| {}));
    pm.start(1, &server_dir, &server_dir.join(jar), &java_bin, 2048)
        .expect("server start");
    let started_at = Instant::now();
    while pm.is_running(1) && started_at.elapsed() < Duration::from_secs(180) {
        std::thread::sleep(Duration::from_millis(250));
    }
    let _ = pm.kill(1);
    let text: Vec<String> = pm.history(1).into_iter().map(|l| l.text).collect();
    let text = text.join("\n");
    println!("{mods} mods\n{text}");
    assert!(text.to_lowercase().contains("eula"), "{text}");
    let _ = std::fs::remove_dir_all(&base);
}

/// Creates a server from a server pack of CurseForge and opens it.
/// `FOGAT_TEST_PACK` is the zip and `FOGAT_TEST_PACK_FOR` what it needs, such
/// as "NeoForge 1.21.1". It only opens where whoever runs it accepts
/// Minecraft's EULA with `FOGAT_TEST_EULA=accepted`.
#[test]
#[ignore = "real network: mcjars; downloads a server"]
fn a_server_pack_opens() {
    use fogat_core::curseforge::Catalog;
    use fogat_core::{content, downloads, import, java, mcjars, processes::ProcessManager};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    let base = std::env::temp_dir().join(format!("fogat-server-pack-{}", std::process::id()));
    let server_dir = base.join("server");
    let path = std::path::PathBuf::from(std::env::var_os("FOGAT_TEST_PACK").expect("a pack"));
    let needs = std::env::var("FOGAT_TEST_PACK_FOR").expect("what the pack needs");
    let (kind, game) = needs.split_once(' ').expect("kind and version");

    let build = mcjars::latest_build(kind, game).expect("build on mcjars");
    downloads::execute_steps(&build.installation, &server_dir, &mut |_| {}).expect("installation");
    let key = fogat_protocol::keys::Key::generate().expect("key");
    let key = fogat_protocol::keys::Key::from_text(&key).expect("key");
    let catalog = Catalog::new(key).expect("catalog");
    let outcome =
        content::import_modpack(&catalog, &server_dir, kind, game, &path, &[], &mut |_| {})
            .expect("server pack");
    println!("{outcome:?}");
    assert!(!server_dir.join("eula.txt").exists());
    if std::env::var("FOGAT_TEST_EULA").as_deref() == Ok("accepted") {
        std::fs::write(server_dir.join("eula.txt"), "eula=true\n").expect("eula");
    }

    let jdk = std::env::var_os("FOGAT_TEST_JDK").map(std::path::PathBuf::from);
    let java_bin = java::ensure_java(21, &base.join("jdks"), jdk.as_deref(), &mut |_| {})
        .expect("Java 21 available");
    let jar = import::detect_jar(&server_dir).expect("a server jar");
    let pm = ProcessManager::within(records(), Arc::new(|_, _| {}));
    pm.start(1, &server_dir, &server_dir.join(jar), &java_bin, 3072)
        .expect("server start");
    let started_at = Instant::now();
    let mut opened = false;
    while !opened && pm.is_running(1) && started_at.elapsed() < Duration::from_secs(300) {
        std::thread::sleep(Duration::from_millis(500));
        opened = pm
            .history(1)
            .iter()
            .any(|line| line.text.contains("Done ("));
    }
    let _ = pm.kill(1);
    let text: Vec<String> = pm.history(1).into_iter().map(|l| l.text).collect();
    assert!(opened, "{}", text.join("\n"));
    let _ = std::fs::remove_dir_all(&base);
}

/// Where the running servers of this test are noted down.
fn records() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("fogat-phase3-network-{}", std::process::id()))
}
