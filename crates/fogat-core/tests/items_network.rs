//! Downloads the real pictures: `cargo test --test items_network -- --ignored`.
//! `FOGAT_ITEMS` keeps them (and a sheet to look at) in that folder.

use fogat_core::items::Items;
use std::path::PathBuf;

fn check(version: &str) {
    let temp = tempfile::tempdir().unwrap();
    let cache = std::env::var_os("FOGAT_ITEMS").map_or(temp.path().to_path_buf(), PathBuf::from);
    let mut items = Items::open(&cache, version, "es", &mut |_| {}).unwrap();
    assert_eq!(items.name("minecraft:stone").as_deref(), Some("Piedra"));
    let all = items.all();
    assert!(all.len() > 1200, "{}", all.len());
    let out = cache.join(format!("icons-{version}"));
    std::fs::create_dir_all(&out).unwrap();
    let mut missing = Vec::new();
    for item in &all {
        match items.icon(&item.id) {
            Some(png) => std::fs::write(out.join(format!("{}.png", &item.id[10..])), png).unwrap(),
            None => missing.push(item.id.clone()),
        }
    }
    println!(
        "{version}: {} items, without a picture: {missing:?}",
        all.len()
    );
    assert!(missing.len() < 20);
}

#[test]
#[ignore = "downloads from Mojang"]
fn items_of_an_older_version() {
    check("1.21.1");
}

#[test]
#[ignore = "downloads from Mojang"]
fn items_of_the_newest_version() {
    check("26.4.1");
}
