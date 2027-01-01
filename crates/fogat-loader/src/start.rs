//! Puts a program in memory and jumps to it. From then on, nothing of this
//! one is used any more, except the answer to what Android forbids.

use crate::elf::{self, Part, Program};
use crate::{link, Without, NAMES};
use libc::{c_int, c_void};
use std::convert::Infallible;
use std::ffi::OsString;
use std::fs::File;
use std::io::{Error, Read, Result};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr::null_mut;

#[cfg(target_arch = "aarch64")]
const MACHINE: u16 = 183;
#[cfg(target_arch = "x86_64")]
const MACHINE: u16 = 62;

/// Where programs look for the servers of names. Android does not have it, so
/// it is changed for a file that is already open. They have the same length.
/// Some programs put a zero after it and others do not.
const LOOKED: &[u8] = b"/etc/resolv.conf";
const GIVEN: &[u8] = b"/proc/self/fd/99";
const _: () = assert!(LOOKED.len() == GIVEN.len() && NAMES == 99);

/// `MAP_FIXED_NOREPLACE`, which the library of Android does not name.
const ONLY_IF_FREE: c_int = 0x10_0000;

fn wrong(what: &'static str) -> Error {
    Error::new(std::io::ErrorKind::InvalidData, what)
}

/// Becomes `program`, which only returns from here if it cannot start.
/// `arguments` does not include its name.
pub fn run(program: &Path, arguments: &[OsString], without: Without) -> Result<Infallible> {
    let mut file = File::open(program)?;
    let size = file.metadata()?.len();
    let mut start = Vec::new();
    (&mut file).take(64 * 1024).read_to_end(&mut start)?;
    let found = elf::read(&start, size, MACHINE).map_err(wrong)?;
    let words = first_words(program, arguments, &found)?;
    let base = place(&file, &found)?;
    if let Some(names) = without.names {
        give_names(names, &found, base)?;
    }
    forget_signals()?;
    if without.links {
        take_links()?;
    }
    let words = words.finish(&found, base);
    // SAFETY: the program is whole in memory, and `words` is what it expects
    // on its stack. Nothing here is used again.
    unsafe { jump(&words, base.wrapping_add(found.entry)) }
}

fn page() -> u64 {
    // SAFETY: it only asks.
    u64::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).unwrap_or(4096)
}

fn map(
    at: u64,
    length: u64,
    protection: c_int,
    flags: c_int,
    file: Option<(&File, u64)>,
) -> Result<u64> {
    let (descriptor, offset) = file.map_or((-1, 0), |(file, offset)| (file.as_raw_fd(), offset));
    let offset = libc::off_t::try_from(offset).map_err(|_| wrong("the program is damaged"))?;
    let flags = flags
        | libc::MAP_PRIVATE
        | if file.is_none() {
            libc::MAP_ANONYMOUS
        } else {
            0
        };
    // SAFETY: a fixed place is only used inside what was reserved before for
    // the program, and otherwise the system chooses a free one.
    let got = unsafe {
        libc::mmap(
            at as *mut c_void,
            length as usize,
            protection,
            flags,
            descriptor,
            offset,
        )
    };
    if got == libc::MAP_FAILED {
        return Err(Error::last_os_error());
    }
    Ok(got as u64)
}

fn protection(part: &Part) -> c_int {
    let of = |yes, what| if yes { what } else { 0 };
    of(part.read, libc::PROT_READ)
        | of(part.write, libc::PROT_WRITE)
        | of(part.execute, libc::PROT_EXEC)
}

/// Returns what to add to each of its addresses.
fn place(file: &File, program: &Program) -> Result<u64> {
    let page = page();
    let down = |at: u64| at & !(page - 1);
    let up = |at: u64| down(at + page - 1);
    let (Some(first), Some(last)) = (program.parts.first(), program.parts.last()) else {
        return Err(wrong("the program is damaged"));
    };
    let (from, to) = (down(first.address), up(last.address + last.memory));
    // All of it at once, so that nothing else can be in the middle. An old
    // Android does not know the last flag, and takes the place as advice.
    let (wanted, flag) = if program.moves {
        (0, 0)
    } else {
        (from, ONLY_IF_FREE)
    };
    let got = map(
        wanted,
        to - from,
        libc::PROT_NONE,
        flag | libc::MAP_NORESERVE,
        None,
    )?;
    if !program.moves && got != from {
        return Err(wrong("its place in memory is taken"));
    }
    let base = got.wrapping_sub(from);
    let mut end = got;
    for part in &program.parts {
        let address = base.wrapping_add(part.address);
        // With bigger pages than it was made for, two parts would share one.
        if part.address % page != part.offset % page || down(address) < end {
            return Err(wrong(
                "the program is not made for the memory of this phone",
            ));
        }
        let before = address - down(address);
        let filled = address + part.file;
        end = up(address + part.memory);
        if part.file > 0 {
            let from = Some((file, part.offset - before));
            map(
                down(address),
                before + part.file,
                protection(part),
                libc::MAP_FIXED,
                from,
            )?;
        }
        let zeros = if part.file > 0 {
            up(filled)
        } else {
            down(address)
        };
        if part.file > 0 && part.memory > part.file && part.write {
            let rest = zeros.min(address + part.memory) - filled;
            // SAFETY: the end of the last page with something of the file,
            // just mapped for writing.
            unsafe { std::ptr::write_bytes(filled as *mut u8, 0, rest as usize) };
        }
        if end > zeros {
            map(zeros, end - zeros, protection(part), libc::MAP_FIXED, None)?;
        }
    }
    Ok(base)
}

/// The program reads the names of the sites from `names`.
fn give_names(names: &Path, program: &Program, base: u64) -> Result<()> {
    let file = File::open(names)?;
    // SAFETY: a number that nothing of this process uses, which has just started.
    if unsafe { libc::dup2(file.as_raw_fd(), NAMES) } < 0 {
        return Err(Error::last_os_error());
    }
    let page = page();
    // Only where there is no code: Android does not let it be changed. Whoever
    // has it there needs the change in its file (see `box64.rs` of the core).
    for part in program
        .parts
        .iter()
        .filter(|part| part.read && !part.execute)
    {
        let start = base.wrapping_add(part.address);
        // SAFETY: the part is in memory, at least as long as in the file.
        let bytes = unsafe { std::slice::from_raw_parts(start as *const u8, part.file as usize) };
        let places: Vec<u64> = bytes
            .windows(LOOKED.len())
            .enumerate()
            .filter(|(_, text)| *text == LOOKED)
            .map(|(at, _)| start + at as u64)
            .collect();
        for at in places {
            let from = at & !(page - 1);
            let length = (at + LOOKED.len() as u64 - from) as usize;
            let open = |protection| {
                // SAFETY: whole pages of the program, which is not running yet.
                match unsafe { libc::mprotect(from as *mut c_void, length, protection) } {
                    0 => Ok(()),
                    _ => Err(Error::last_os_error()),
                }
            };
            open(libc::PROT_READ | libc::PROT_WRITE)?;
            // SAFETY: the same length, in a page that can be written now.
            unsafe { std::ptr::copy_nonoverlapping(GIVEN.as_ptr(), at as *mut u8, GIVEN.len()) };
            open(protection(part))?;
        }
    }
    Ok(())
}

/// What Android forbids to an app would end the program. It is told instead
/// that this system does not have it, which programs are ready for. Giving a
/// second name to a file is done in another way. It runs in the middle of the
/// other program: it can use nothing but this.
unsafe extern "C" fn forbidden(_: c_int, _: *mut libc::siginfo_t, context: *mut c_void) {
    let context = context.cast::<libc::ucontext_t>();
    #[cfg(target_arch = "aarch64")]
    let (number, with) = {
        let all = &(*context).uc_mcontext.regs;
        (all[8] as i64, [all[0], all[1], all[2], all[3]])
    };
    #[cfg(target_arch = "x86_64")]
    let (number, with) = {
        let all = &(*context).uc_mcontext.gregs;
        let one = |which: c_int| all[which as usize] as u64;
        let with = [libc::REG_RDI, libc::REG_RSI, libc::REG_RDX, libc::REG_R10].map(one);
        (all[libc::REG_RAX as usize], with)
    };
    let here = |folder, name| link::Place {
        folder,
        name: name as *const u8,
    };
    let answer = match number {
        libc::SYS_linkat => link::link(here(with[0], with[1]), here(with[2], with[3])),
        _ => -i64::from(libc::ENOSYS),
    };
    #[cfg(target_arch = "aarch64")]
    {
        (*context).uc_mcontext.regs[0] = answer as u64;
    }
    #[cfg(target_arch = "x86_64")]
    {
        (*context).uc_mcontext.gregs[libc::REG_RAX as usize] = answer;
    }
}

/// From now on, giving a second name to a file comes here. The system would
/// only say no.
fn take_links() -> Result<()> {
    // The instructions of the filter, by their number: not every system names
    // them in its library.
    const READ_CALL: u16 = 0x20;
    const IS: u16 = 0x15;
    const ANSWER: u16 = 0x06;
    let line = |code, jf, k| libc::sock_filter { code, jt: 0, jf, k };
    let mut lines = [
        line(READ_CALL, 0, 0),
        line(IS, 1, libc::SYS_linkat as u32),
        line(ANSWER, 0, libc::SECCOMP_RET_TRAP),
        line(ANSWER, 0, libc::SECCOMP_RET_ALLOW),
    ];
    let filter = libc::sock_fprog {
        len: lines.len() as u16,
        filter: lines.as_mut_ptr(),
    };
    // SAFETY: the system copies the filter before answering.
    let done = unsafe {
        libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0
            && libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &filter) == 0
    };
    if done {
        Ok(())
    } else {
        Err(Error::last_os_error())
    }
}

/// A new program starts without what the previous one wanted to hear.
fn forget_signals() -> Result<()> {
    // SAFETY: zeros are a valid value, and the functions only get those.
    unsafe {
        let mut nothing: libc::sigaction = std::mem::zeroed();
        nothing.sa_sigaction = libc::SIG_DFL;
        for signal in 1..32 {
            libc::sigaction(signal, &nothing, null_mut());
        }
        let mut answer: libc::sigaction = std::mem::zeroed();
        answer.sa_sigaction = forbidden as *const () as usize;
        answer.sa_flags = libc::SA_SIGINFO | libc::SA_NODEFER | libc::SA_RESTART;
        if libc::sigaction(libc::SIGSYS, &answer, null_mut()) != 0 {
            return Err(Error::last_os_error());
        }
        let mut none: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut none);
        libc::sigprocmask(libc::SIG_SETMASK, &none, null_mut());
    }
    Ok(())
}

/// What a program finds on its stack: how many arguments, each one, what is in
/// the environment, and what the system says about itself.
struct Words {
    before: Vec<u64>,
    system: Vec<(u64, u64)>,
}

fn first_words(program: &Path, arguments: &[OsString], found: &Program) -> Result<Words> {
    let environment: Vec<Vec<u8>> = std::env::vars_os()
        .map(|(key, value)| [key.as_bytes(), b"=", value.as_bytes()].concat())
        .collect();
    let arguments =
        std::iter::once(program.as_os_str()).chain(arguments.iter().map(|a| a.as_os_str()));
    let arguments: Vec<Vec<u8>> = arguments.map(|a| a.as_bytes().to_vec()).collect();
    let length: usize = arguments
        .iter()
        .chain(&environment)
        .map(|text| text.len() + 1)
        .sum();
    // Out of the memory of this program: that of Android writes its own marks
    // on the addresses, and another one does not expect them.
    let texts = map(
        0,
        length as u64,
        libc::PROT_READ | libc::PROT_WRITE,
        0,
        None,
    )?;
    let mut at = texts;
    let mut keep = |text: &Vec<u8>| {
        let here = at;
        // SAFETY: there is room for all of them and their zeros, which are
        // already there.
        unsafe { std::ptr::copy_nonoverlapping(text.as_ptr(), at as *mut u8, text.len()) };
        at += text.len() as u64 + 1;
        here
    };
    let mut before = vec![arguments.len() as u64];
    before.extend(arguments.iter().map(&mut keep));
    before.push(0);
    before.extend(environment.iter().map(&mut keep));
    before.push(0);
    let own = std::fs::read("/proc/self/auxv")?;
    let name = before[1];
    let words = own
        .as_chunks::<8>()
        .0
        .iter()
        .map(|word| u64::from_ne_bytes(*word));
    let words: Vec<u64> = words.collect();
    let system = words
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[key, value]| (*key, *value))
        .take_while(|(key, _)| *key != libc::AT_NULL)
        .map(|(key, value)| match key as libc::c_ulong {
            libc::AT_PHNUM => (key, found.count),
            libc::AT_BASE => (key, 0),
            libc::AT_EXECFN => (key, name),
            _ => (key, value),
        })
        .collect();
    Ok(Words { before, system })
}

impl Words {
    fn finish(self, found: &Program, base: u64) -> Vec<u64> {
        let mut all = self.before;
        for (key, value) in self.system {
            let value = match key as libc::c_ulong {
                libc::AT_PHDR => base.wrapping_add(found.table),
                libc::AT_ENTRY => base.wrapping_add(found.entry),
                _ => value,
            };
            all.extend([key, value]);
        }
        all.extend([libc::AT_NULL, 0]);
        // The stack always starts at a multiple of 16.
        if all.len() % 2 != 0 {
            all.push(0);
        }
        all
    }
}

#[cfg(target_arch = "aarch64")]
unsafe fn jump(words: &[u64], entry: u64) -> ! {
    std::arch::asm!(
        "mov x9, sp",
        "sub x9, x9, x2, lsl #3",
        "and x9, x9, #0xfffffffffffffff0",
        "mov sp, x9",
        "2:",
        "ldr x10, [x1], #8",
        "str x10, [x9], #8",
        "subs x2, x2, #1",
        "b.ne 2b",
        "mov x0, xzr",
        "mov x29, xzr",
        "mov x30, xzr",
        "br x3",
        in("x1") words.as_ptr(),
        in("x2") words.len(),
        in("x3") entry,
        options(noreturn)
    )
}

#[cfg(target_arch = "x86_64")]
unsafe fn jump(words: &[u64], entry: u64) -> ! {
    std::arch::asm!(
        "lea rax, [rcx * 8]",
        "sub rsp, rax",
        "and rsp, -16",
        "mov rdi, rsp",
        "cld",
        "rep movsq",
        "xor edx, edx",
        "xor ebp, ebp",
        "jmp r8",
        in("rsi") words.as_ptr(),
        in("rcx") words.len(),
        in("r8") entry,
        options(noreturn)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_forbidden_gets_an_answer() {
        forget_signals().unwrap();
        // SAFETY: a signal to this same thread, which arrives before going on.
        let answer = unsafe {
            let (process, thread) = (libc::getpid() as u64, libc::gettid() as u64);
            link::call(
                libc::SYS_tgkill,
                [process, thread, libc::SIGSYS as u64, 0, 0, 0],
            )
        };
        assert_eq!(answer, -i64::from(libc::ENOSYS));
    }
}
