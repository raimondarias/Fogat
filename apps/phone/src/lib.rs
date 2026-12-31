//! Fogat for Android phones that host the servers themselves.

#[cfg(target_os = "android")]
#[tauri::mobile_entry_point]
fn run() {
    fogat_desktop::phone::run(tauri::generate_context!());
}
