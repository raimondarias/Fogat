fn main() {
    // Only the Android app has a page to carry.
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "android") {
        tauri_build::build()
    }
}
