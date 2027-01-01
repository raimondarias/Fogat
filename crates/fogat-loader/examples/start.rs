//! To try it on Linux, with the same that Android forbids:
//!
//!   start [--forbid 291,435] [--names <file>] [--no-links] <program> [arguments]

#[cfg(target_os = "linux")]
fn main() {
    let mut all: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let mut option = |name: &str| {
        let at = all.iter().position(|one| one == name)?;
        all.remove(at);
        Some(all.remove(at))
    };
    if let Some(calls) = option("--forbid") {
        let calls = calls.to_string_lossy();
        forbid(
            &calls
                .split(',')
                .filter_map(|n| n.parse().ok())
                .collect::<Vec<u32>>(),
        );
    }
    let names = option("--names").map(std::path::PathBuf::from);
    let links = all.first().is_some_and(|one| one == "--no-links");
    if links {
        all.remove(0);
    }
    let program = all.remove(0);
    let without = fogat_loader::Without {
        names: names.as_deref(),
        links,
    };
    let Err(why) = fogat_loader::run(program.as_ref(), &all, without);
    eprintln!("{why}");
    std::process::exit(71);
}

/// A filter like the one every app of Android has.
#[cfg(target_os = "linux")]
fn forbid(calls: &[u32]) {
    let line = |code: u32, jt, jf, k| libc::sock_filter {
        code: code as u16,
        jt,
        jf,
        k,
    };
    let mut lines = vec![line(libc::BPF_LD | libc::BPF_W | libc::BPF_ABS, 0, 0, 0)];
    for call in calls {
        lines.push(line(
            libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K,
            0,
            1,
            *call,
        ));
        lines.push(line(
            libc::BPF_RET | libc::BPF_K,
            0,
            0,
            libc::SECCOMP_RET_TRAP,
        ));
    }
    lines.push(line(
        libc::BPF_RET | libc::BPF_K,
        0,
        0,
        libc::SECCOMP_RET_ALLOW,
    ));
    let filter = libc::sock_fprog {
        len: lines.len() as u16,
        filter: lines.as_mut_ptr(),
    };
    // SAFETY: the filter lives until the system has copied it.
    unsafe {
        assert_eq!(libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0), 0);
        assert_eq!(
            libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &filter),
            0
        );
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {}
