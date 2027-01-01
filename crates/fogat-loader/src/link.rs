//! Android does not let apps give a second name to a file, and there are
//! servers that save their worlds that way: they write a file apart and then
//! give it its real name, if nobody has it. Here the same is done with what
//! Android does allow.
//!
//! It all runs in the middle of the other program, whose memory is not known:
//! only direct calls to the system, without anything of the standard library.

use std::arch::asm;

#[cfg(target_arch = "aarch64")]
pub unsafe fn call(number: i64, with: [u64; 6]) -> i64 {
    let result: i64;
    asm!("svc #0", in("x8") number, inlateout("x0") with[0] => result, in("x1") with[1],
        in("x2") with[2], in("x3") with[3], in("x4") with[4], in("x5") with[5], options(nostack));
    result
}

#[cfg(target_arch = "x86_64")]
pub unsafe fn call(number: i64, with: [u64; 6]) -> i64 {
    let result: i64;
    asm!("syscall", inlateout("rax") number => result, in("rdi") with[0], in("rsi") with[1],
        in("rdx") with[2], in("r10") with[3], in("r8") with[4], in("r9") with[5],
        out("rcx") _, out("r11") _, options(nostack));
    result
}

const FAILED: i64 = -(libc::EACCES as i64);
const EXISTS: i64 = -(libc::EEXIST as i64);
const LONGEST: usize = libc::PATH_MAX as usize;
const WHILE: &[u8] = b".fogat-link\0";
const NO_REPLACE: u64 = 1;

/// A name of a file, and the folder it starts from.
#[derive(Clone, Copy)]
pub struct Place {
    pub folder: u64,
    pub name: *const u8,
}

unsafe fn length(name: *const u8) -> usize {
    let mut at = 0;
    while at < LONGEST && name.add(at).read_volatile() != 0 {
        at += 1;
    }
    at
}

/// Without taking the place of another one.
unsafe fn rename(from: Place, to: Place) -> i64 {
    let with = [
        from.folder,
        from.name as u64,
        to.folder,
        to.name as u64,
        NO_REPLACE,
        0,
    ];
    let done = call(libc::SYS_renameat2, with);
    if done != -i64::from(libc::ENOSYS) && done != -i64::from(libc::EINVAL) {
        return done;
    }
    // An old system, which only knows how to take the place.
    let there = [to.folder, to.name as u64, libc::F_OK as u64, 0, 0, 0];
    if call(libc::SYS_faccessat, there) == 0 {
        return EXISTS;
    }
    call(libc::SYS_renameat, with)
}

unsafe fn open(at: Place, flags: libc::c_int) -> i64 {
    let flags = (flags | libc::O_CLOEXEC | libc::O_NOFOLLOW) as u64;
    call(
        libc::SYS_openat,
        [at.folder, at.name as u64, flags, 0o600, 0, 0],
    )
}

unsafe fn close(file: i64) {
    call(libc::SYS_close, [file as u64, 0, 0, 0, 0, 0]);
}

/// All of `from` in a new file `to`, and on the disk.
unsafe fn copy(from: Place, to: Place) -> i64 {
    let source = open(from, libc::O_RDONLY);
    if source < 0 {
        return source;
    }
    let target = open(to, libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC);
    if target < 0 {
        close(source);
        return target;
    }
    let mut moved;
    loop {
        moved = call(
            libc::SYS_sendfile,
            [target as u64, source as u64, 0, 1 << 20, 0, 0],
        );
        if moved <= 0 && moved != -i64::from(libc::EINTR) {
            break;
        }
    }
    if moved == 0 {
        moved = call(libc::SYS_fsync, [target as u64, 0, 0, 0, 0, 0]);
    }
    close(source);
    close(target);
    moved
}

/// What `linkat` would answer.
pub unsafe fn link(from: Place, to: Place) -> i64 {
    let size = length(from.name);
    let end = length(to.name);
    if size == 0 || end == 0 || end + WHILE.len() > LONGEST {
        return FAILED;
    }
    let temporary = b".tmp";
    let mut is_temporary = size > temporary.len();
    for (at, letter) in temporary.iter().enumerate() {
        is_temporary = is_temporary && from.name.add(size - temporary.len() + at).read() == *letter;
    }
    if is_temporary {
        // Its other name is about to go. It has to be the same file, not a
        // copy: the program may still have it open and go on writing.
        let done = rename(from, to);
        if done == 0 {
            // For when it deletes the other name.
            let left = open(from, libc::O_WRONLY | libc::O_CREAT);
            if left >= 0 {
                close(left);
            }
        }
        return done;
    }
    // Both names stay: the first one is not touched, not even for a moment.
    let mut name = [0_u8; LONGEST];
    for (at, letter) in name.iter_mut().enumerate() {
        if at < end {
            *letter = to.name.add(at).read();
        } else if at < end + WHILE.len() {
            *letter = WHILE[at - end];
        }
    }
    let apart = Place {
        folder: to.folder,
        name: name.as_ptr(),
    };
    let mut done = copy(from, apart);
    if done == 0 {
        done = rename(apart, to);
    }
    if done != 0 {
        call(
            libc::SYS_unlinkat,
            [apart.folder, apart.name as u64, 0, 0, 0, 0],
        );
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;
    use std::io::Write;
    use std::path::Path;

    fn link_files(from: &Path, to: &Path) -> i64 {
        let [from, to] = [from, to].map(|p| CString::new(p.to_str().unwrap()).unwrap());
        let here = |name: &CString| Place {
            folder: libc::AT_FDCWD as u64,
            name: name.as_ptr().cast(),
        };
        unsafe { link(here(&from), here(&to)) }
    }

    #[test]
    fn saves_without_second_names() {
        let dir = std::env::temp_dir().join(format!("fogat-link-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (new, real) = (dir.join("r.0.0.swr.1.tmp"), dir.join("r.0.0.swr"));
        let mut open = std::fs::File::create(&new).unwrap();
        open.write_all(b"one ").unwrap();
        assert_eq!(link_files(&new, &real), 0);
        // What is written later in the same file arrives too.
        open.write_all(b"two").unwrap();
        std::fs::remove_file(&new).unwrap();
        assert_eq!(std::fs::read(&real).unwrap(), b"one two");
        // Nobody loses a place that was taken.
        std::fs::write(&new, b"other").unwrap();
        assert_eq!(link_files(&new, &real), EXISTS);
        assert_eq!(std::fs::read(&new).unwrap(), b"other");
        // Both stay, and they are two files.
        let (level, old) = (dir.join("level.dat"), dir.join("level.dat_old"));
        let text = vec![7_u8; 3_000_000];
        std::fs::write(&level, &text).unwrap();
        assert_eq!(link_files(&level, &old), 0);
        std::fs::write(&level, b"new").unwrap();
        assert_eq!(std::fs::read(&old).unwrap(), text);
        assert_eq!(link_files(&level, &old), EXISTS);
        assert_eq!(
            link_files(&dir.join("none"), &dir.join("x")),
            -i64::from(libc::ENOENT)
        );
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 4);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
