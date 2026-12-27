//! How long a backup takes: `FOGAT_SERVER=<a copy of a server> cargo test
//! --release --test backup_speed -- --ignored --nocapture`.

#[test]
#[ignore = "needs a copy of a server"]
fn how_long_it_takes() {
    let dir = std::path::PathBuf::from(std::env::var("FOGAT_SERVER").unwrap());
    let start = std::time::Instant::now();
    let made = fogat_core::backups::create_backup(&dir, "manual", &mut |_| {}).unwrap();
    println!(
        "{:.1} s, {} MB",
        start.elapsed().as_secs_f64(),
        made.size_bytes / 1_000_000
    );
    fogat_core::backups::delete_backup(&dir, &made.file_name).unwrap();
}
