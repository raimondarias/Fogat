fn main() {
    // Older versions of macOS do not have it, and Fogat has to open there too.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg=-Wl,-weak_framework,Virtualization");
    }
    tauri_build::build()
}
