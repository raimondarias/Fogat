//! The program that travels inside the phone app. Android does not let an app
//! run what it downloads, only what was installed with it, so this one does
//! what needs a process of its own: keeping a server on, being Java, which it
//! loads as a library, and being a server that is a program by itself.

#[cfg(target_os = "android")]
fn main() {
    let all: Vec<_> = std::env::args_os().skip(1).collect();
    let mut arguments = all.iter().cloned();
    let first = arguments.next();
    let is = |what: &str| first.as_deref().is_some_and(|a| a == what);
    let code = if is(fogat_core::keeper::ARGUMENT) {
        if let Ok(program) = std::env::current_exe() {
            fogat_core::java::set_runner(program);
        }
        fogat_core::keeper::run()
    } else if is(fogat_core::java::JAVA_ARGUMENT) {
        java::run(arguments.collect())
    } else if is(fogat_core::java::PROGRAM_ARGUMENT) {
        program(arguments.collect())
    } else if let Some(engine) = std::env::var_os(fogat_core::horizon::ENGINE) {
        // A server that opens another program, and was told that this is it.
        program([vec![engine], all].concat())
    } else {
        64
    };
    std::process::exit(code);
}

#[cfg(not(target_os = "android"))]
fn main() {}

/// `arguments`: the program, and then what it would get.
#[cfg(target_os = "android")]
fn program(arguments: Vec<std::ffi::OsString>) -> i32 {
    let Some((program, rest)) = arguments.split_first() else {
        return 64;
    };
    let names = std::env::var_os(fogat_core::java::NAMES).map(std::path::PathBuf::from);
    let without = fogat_loader::Without {
        names: names.as_deref(),
        links: true,
    };
    let Err(why) = fogat_loader::run(program.as_ref(), rest, without);
    eprintln!("The server could not be started: {why}");
    71
}

#[cfg(target_os = "android")]
mod java {
    use std::ffi::{c_char, c_int, c_uchar, c_void, CStr, CString, OsString};
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    use std::path::Path;
    use std::ptr::null;

    /// `JLI_Launch`, what the `java` program itself calls.
    type Launch = unsafe extern "C" fn(
        c_int,
        *const *const c_char,
        c_int,
        *const *const c_char,
        c_int,
        *const *const c_char,
        *const c_char,
        *const c_char,
        *const c_char,
        *const c_char,
        c_uchar,
        c_uchar,
        c_uchar,
        c_int,
    ) -> c_int;

    fn load(file: &Path) -> Option<*mut c_void> {
        let name = CString::new(file.as_os_str().as_bytes()).ok()?;
        // SAFETY: a library of the Java that Fogat checked when downloading it.
        let library = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL) };
        (!library.is_null()).then_some(library)
    }

    fn trouble() -> String {
        // SAFETY: the text is valid until the next call, and it is copied here.
        unsafe {
            let text = libc::dlerror();
            if text.is_null() {
                String::new()
            } else {
                CStr::from_ptr(text).to_string_lossy().into_owned()
            }
        }
    }

    /// The first one that exists of those places.
    fn pick(home: &Path, places: &[&str]) -> std::path::PathBuf {
        let all = places.iter().map(|place| home.join(place));
        let found = all.clone().find(|file| file.is_file());
        found.unwrap_or_else(|| home.join(places[0]))
    }

    /// Java 8 keeps its libraries in a folder with the name of the processor.
    const ARCH: &str = if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        "amd64"
    };

    /// `arguments`: the folder of Java, and then what `java` would get.
    pub fn run(arguments: Vec<OsString>) -> c_int {
        let Some((home, rest)) = arguments.split_first() else {
            return 64;
        };
        let home = Path::new(home);
        let old = format!("lib/{ARCH}");
        let jli = pick(home, &["lib/libjli.so", &format!("{old}/jli/libjli.so")]);
        let jvm = pick(
            home,
            &["lib/server/libjvm.so", &format!("{old}/server/libjvm.so")],
        );
        // It comes inside the app, next to this program.
        if let Ok(program) = std::env::current_exe() {
            load(&program.with_file_name("libc++_shared.so"));
        }
        let Some(jli) = load(&jli) else {
            eprintln!("Java could not be loaded: {}", trouble());
            return 71;
        };
        if load(&jvm).is_none() {
            eprintln!("Java could not be loaded: {}", trouble());
            return 71;
        }
        // They need each other, and Android does not look for them there.
        for name in ["verify", "java", "net", "nio", "zip"] {
            let file = format!("lib{name}.so");
            load(&pick(
                home,
                &[&format!("lib/{file}"), &format!("{old}/{file}")],
            ));
        }
        // SAFETY: the name ends in zero, and `jli` is an open library.
        let launch = unsafe { libc::dlsym(jli, c"JLI_Launch".as_ptr()) };
        if launch.is_null() {
            return 72;
        }
        // SAFETY: it is that function, whose shape has not changed since Java 8.
        let launch: Launch = unsafe { std::mem::transmute::<*mut c_void, Launch>(launch) };
        let texts: Vec<CString> = std::iter::once(OsString::from("java"))
            .chain(rest.iter().cloned())
            .filter_map(|a| CString::new(a.into_vec()).ok())
            .collect();
        let mut pointers: Vec<*const c_char> = texts.iter().map(|t| t.as_ptr()).collect();
        let count = pointers.len() as c_int;
        pointers.push(null());
        let (one, name, launcher) = (c"1".as_ptr(), c"java".as_ptr(), c"openjdk".as_ptr());
        // SAFETY: every text outlives the call, which lasts as long as Java.
        unsafe {
            launch(
                count,
                pointers.as_ptr(),
                0,
                null(),
                0,
                null(),
                one,
                one,
                name,
                launcher,
                0,
                1,
                0,
                0,
            )
        }
    }
}
