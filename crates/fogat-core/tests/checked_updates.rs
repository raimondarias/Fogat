//! Checked updates with a real server, on a copy without its world. It needs
//! servers whose EULA a person has already accepted.
//!
//! FOGAT_TEST_FABRIC=/path FOGAT_TEST_PAPER=/path FOGAT_TEST_JDK=/path/to/jdk \
//!   cargo test -p fogat-core --test checked_updates -- --ignored
use fogat_core::processes::ProcessManager;
use fogat_core::startup::Startup;
use fogat_core::trial::{self, Bench, Opening, Shelf};
use fogat_core::{properties, CoreError, InstalledModRecord};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

fn jar(path: &Path, inside: &str, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let _ = std::fs::remove_file(path);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    zip.start_file(inside, zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(text.as_bytes()).unwrap();
    zip.finish().unwrap();
}

struct Real {
    pm: ProcessManager,
    dir: PathBuf,
    java: PathBuf,
    shelf: Option<Shelf>,
    openings: Vec<Vec<usize>>,
}

impl Real {
    fn new(source: &str, port: u16) -> (tempfile::TempDir, Self) {
        let source = PathBuf::from(std::env::var_os(source).expect("a server"));
        let jdk = PathBuf::from(std::env::var_os("FOGAT_TEST_JDK").expect("FOGAT_TEST_JDK"));
        assert_eq!(properties::eula_accepted(&source), Some(true));
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("server");
        std::fs::create_dir(&dir).unwrap();
        for name in ["server.jar", "eula.txt", "libraries", "versions", "cache"] {
            if source.join(name).exists() {
                let done = std::process::Command::new("cp")
                    .arg("-R")
                    .arg(source.join(name))
                    .arg(&dir)
                    .status()
                    .unwrap();
                assert!(done.success());
            }
        }
        let settings = format!(
            "server-port={port}\nserver-ip=127.0.0.1\nlevel-type=minecraft\\:flat\nview-distance=3\n"
        );
        std::fs::write(dir.join("server.properties"), settings).unwrap();
        let real = Self {
            pm: ProcessManager::within(temp.path().join("records"), Arc::new(|_, _| {})),
            dir,
            java: jdk.join("bin/java"),
            shelf: None,
            openings: Vec::new(),
        };
        (temp, real)
    }

    fn stop(&self) {
        assert!(self.pm.stop(1, Duration::from_secs(60)).unwrap());
    }
}

impl Bench for Real {
    fn open_with(&mut self, chosen: &[usize]) -> Result<Opening, CoreError> {
        self.stop();
        self.openings.push(chosen.to_vec());
        let shelf = self.shelf.as_ref().unwrap();
        shelf.put(chosen)?;
        let before = trial::last_run(&self.pm, 1);
        let jar = self.dir.join("server.jar");
        let arguments = Startup::default().arguments(1536, 25, &jar.to_string_lossy())?;
        self.pm
            .start_with(1, &self.dir, &jar, &self.java, &arguments)?;
        let (open, files) = trial::watch(&self.pm, 1, &self.dir, before, &|| false)?;
        if !open {
            let lines = self.pm.history(1);
            for line in &lines[lines.len().saturating_sub(12)..] {
                println!("    {}", line.text.chars().take(200).collect::<String>());
            }
        }
        println!("{chosen:?}: open {open}, points to {files:?}");
        Ok(Opening {
            open,
            named: shelf.owners(&files),
        })
    }
}

fn row(file: &str, version: &str) -> InstalledModRecord {
    InstalledModRecord {
        file_name: file.into(),
        project_id: Some(file.into()),
        version_id: Some(version.into()),
        title: None,
    }
}

#[test]
#[ignore = "needs a real Fabric server"]
fn finds_a_mod_that_asks_for_another_and_one_that_breaks() {
    let (_temp, mut real) = Real::new("FOGAT_TEST_FABRIC", 25741);
    let mods = real.dir.join("mods");
    let good = |id: &str, version: &str| {
        format!(r#"{{"schemaVersion":1,"id":"{id}","version":"{version}"}}"#)
    };
    for id in ["alpha", "beta", "gamma"] {
        jar(
            &mods.join(format!("{id}.jar")),
            "fabric.mod.json",
            &good(id, "1.0.0"),
        );
    }
    let rows: Vec<_> = ["alpha.jar", "beta.jar", "gamma.jar"]
        .iter()
        .map(|file| row(file, "1"))
        .collect();
    let mut shelf = Shelf::open(&real.dir, "Fabric", rows.clone()).unwrap();
    let new = [
        ("alpha", good("alpha", "2.0.0")),
        (
            "beta",
            r#"{"schemaVersion":1,"id":"beta","version":"2.0.0","depends":{"something-else":"*"}}"#.to_string(),
        ),
        (
            "gamma",
            r#"{"schemaVersion":1,"id":"gamma","version":"2.0.0","entrypoints":{"main":["not.There"]}}"#.to_string(),
        ),
    ];
    let mut now = rows;
    for (index, (id, text)) in new.iter().enumerate() {
        let file = format!("{id}.jar");
        jar(&mods.join(&file), "fabric.mod.json", text);
        now[index] = row(&file, "2");
        shelf.note_change(id, now.clone()).unwrap();
    }
    real.shelf = Some(shelf);
    let verdict = trial::judge(3, &mut real).unwrap();
    println!("{verdict:?}");
    real.stop();
    assert_eq!((verdict.kept, verdict.guilty), (vec![0], vec![1, 2]));
    assert!(real.openings.len() <= 6, "{:?}", real.openings);
}

#[test]
#[ignore = "needs a real Paper server"]
fn a_plugin_that_no_longer_loads_goes_back() {
    let (_temp, mut real) = Real::new("FOGAT_TEST_PAPER", 25742);
    let plugins = real.dir.join("plugins");
    // Neither loads: the one that never did is not held back for it.
    let plugin = |name: &str| format!("name: {name}\nversion: 1\nmain: not.There\n");
    jar(&plugins.join("Never.jar"), "plugin.yml", &plugin("Never"));
    let mut shelf = Shelf::open(&real.dir, "Paper", vec![row("Never.jar", "1")]).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    jar(
        &plugins.join("Never.jar"),
        "plugin.yml",
        &format!("{}#", plugin("Never")),
    );
    shelf
        .note_change("Never", vec![row("Never.jar", "2")])
        .unwrap();
    jar(&plugins.join("Broke.jar"), "plugin.yml", &plugin("Broke"));
    let rows = vec![row("Never.jar", "2"), row("Broke.jar", "2")];
    shelf.note_change("Broke", rows).unwrap();
    real.shelf = Some(shelf);
    let verdict = trial::judge(2, &mut real).unwrap();
    println!("{verdict:?}");
    real.stop();
    assert_eq!((verdict.kept, verdict.guilty), (vec![0], vec![1]));
}
