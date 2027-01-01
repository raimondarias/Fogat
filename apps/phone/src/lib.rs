//! Fogat for Android phones that host the servers themselves.

#[cfg(target_os = "android")]
#[tauri::mobile_entry_point]
fn run() {
    fogat_desktop::phone::run(tauri::generate_context!());
}

/// `begin` of `Ground.kt`.
#[cfg(target_os = "android")]
#[no_mangle]
extern "system" fn Java_net_xerohost_fogat_host_Ground_begin(
    env: jni::JNIEnv,
    class: jni::objects::JClass,
) {
    fogat_desktop::phone::meet(&env, &class);
}
