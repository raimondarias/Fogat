//! Android does not let an app run what it downloads, but it does let it load
//! it, as it happens with any library. This does by hand what the system does
//! to start a program: puts it in memory, prepares what it expects to find and
//! jumps to its beginning. Only for programs of Linux that need nothing else
//! (static ones), and from a process with one thread and nothing left to do.

#[cfg(any(target_os = "linux", target_os = "android", test))]
#[cfg_attr(not(any(target_os = "linux", target_os = "android")), allow(dead_code))]
mod elf;
#[cfg(any(target_os = "linux", target_os = "android"))]
mod link;
#[cfg(any(target_os = "linux", target_os = "android"))]
mod start;
#[cfg(any(target_os = "linux", target_os = "android"))]
pub use start::run;

/// What programs expect and is not here.
#[derive(Debug, Clone, Copy, Default)]
pub struct Without<'a> {
    /// A file to read instead of `/etc/resolv.conf`.
    pub names: Option<&'a std::path::Path>,
    /// The system does not let files have two names.
    pub links: bool,
}

/// What the program finds open, with the servers of names.
pub const NAMES: i32 = 99;
