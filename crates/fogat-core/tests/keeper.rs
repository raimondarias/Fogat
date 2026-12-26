//! A server that outlives whoever started it, with real processes: this same
//! program is Fogat, its keeper and the test. Without the usual test harness,
//! because it has to be able to start itself.

use fogat_core::keeper;
use fogat_core::processes::ProcessManager;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn main() {
    let mut arguments = std::env::args().skip(1);
    match arguments.next().as_deref() {
        Some(keeper::ARGUMENT) => std::process::exit(keeper::run()),
        Some("--start-and-leave") => {
            let dir = PathBuf::from(arguments.next().unwrap());
            start(&manager(&dir), &dir);
            // As in a crash: nothing is closed nor said goodbye to.
            std::process::abort();
        }
        _ if cfg!(unix) => outlives_fogat(),
        _ => {}
    }
}

fn manager(dir: &Path) -> ProcessManager {
    let program = std::env::current_exe().unwrap();
    ProcessManager::new(
        dir.join("running"),
        Arc::new(move |order| keeper::launch(&program, order)),
        Arc::new(|_, _| {}),
    )
}

fn start(manager: &ProcessManager, dir: &Path) {
    manager
        .start(7, dir, &dir.join("server.jar"), &dir.join("java"), 512)
        .unwrap();
}

fn until(what: &str, check: impl Fn() -> bool) {
    let from = Instant::now();
    while !check() {
        assert!(from.elapsed() < Duration::from_secs(20), "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn alive(pid: u32) -> bool {
    let check = Command::new("kill").args(["-0", &pid.to_string()]).output();
    check.unwrap().status.success()
}

fn outlives_fogat() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    std::fs::write(dir.join("server.jar"), "").unwrap();
    let script = r#"#!/bin/sh
echo '[00:00:00 INFO]: Done (1.0s)! For help, type "help"'
printf '\033[33;1m[00:00:00 WARN]: careful\033[m\n'
n=0
(while sleep 0.05; do n=$((n+1)); echo "tick $n"; echo "$n" > ticks; done) &
while read -r line; do
  [ "$line" = stop ] && kill $! && echo saved && exit 0
  [ "$line" = crash ] && kill $! && sleep 1 && exit 3
done
"#;
    std::fs::write(dir.join("java"), script).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(dir.join("java"), mode).unwrap();
    }

    let mut gone = Command::new(std::env::current_exe().unwrap());
    let ended = gone.arg("--start-and-leave").arg(dir).output().unwrap();
    assert!(!ended.status.success());
    until("it goes on alone", || {
        let ticks = std::fs::read_to_string(dir.join("ticks")).unwrap_or_default();
        ticks.trim().parse::<u32>().is_ok_and(|n| n > 10)
    });

    let second = manager(dir);
    assert_eq!(second.find_running(), [7]);
    let pid = second.process_info(7).unwrap().pid;
    assert!(alive(pid) && second.status(7).ready);
    let before = second.history(7);
    assert!(before.len() > 5, "what it said meanwhile is there");
    let careful = before.iter().find(|l| l.text.ends_with("careful")).unwrap();
    assert_eq!(careful.text, "[00:00:00 WARN]: careful");
    let styled = careful.styled.as_deref();
    assert_eq!(styled, Some("\u{1b}[33;1m[00:00:00 WARN]: careful"));
    until("it goes on", || second.history(7).len() > before.len() + 5);
    let lines = second.history(7);
    assert!(lines.windows(2).all(|w| w[1].seq == w[0].seq + 1));
    assert!(second.stop(7, Duration::from_secs(10)).unwrap());
    assert!(!alive(pid));
    assert_eq!(second.history(7).last().unwrap().text, "saved");
    assert_eq!(second.status(7).crashed_at, None);

    // Something that breaks while Fogat is away is told when it is back.
    start(&second, dir);
    second.send_command(7, "crash").unwrap();
    let third = manager(dir);
    assert_eq!(third.find_running(), [7]);
    until("the end is heard", || !third.is_running(7));
    assert_eq!(third.new_crashes(), [7]);

    // And nothing is left behind.
    until("the keepers end", || {
        let all = Command::new("ps").args(["ax", "-o", "command"]).output();
        let all = String::from_utf8_lossy(&all.unwrap().stdout).into_owned();
        let me = std::env::current_exe().unwrap();
        let mine = format!("{} {}", me.display(), keeper::ARGUMENT);
        !all.lines().any(|line| line.contains(&mine))
    });
    let left = std::fs::read_dir(dir.join("running")).unwrap().count();
    assert_eq!(left, 0);

    let wrong = second.start(8, dir, &dir.join("server.jar"), &dir.join("nothing"), 512);
    let text = wrong.unwrap_err().to_string();
    assert!(text.starts_with("Failed to start the server"), "{text}");
    println!("outlives_fogat: ok");
}
