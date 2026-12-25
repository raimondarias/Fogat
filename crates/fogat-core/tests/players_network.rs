//! Asks Mojang for real skins: `cargo test --test players_network -- --ignored`.

use fogat_core::skins::skin;

#[test]
#[ignore = "asks Mojang"]
fn skins_of_real_players() {
    let temp = tempfile::tempdir().unwrap();
    let cache =
        std::env::var_os("FOGAT_SKINS").map_or(temp.path().into(), std::path::PathBuf::from);
    // A classic one, one with clothes on top and one known only by name.
    for (name, uuid) in [
        ("Notch", Some("069a79f4-44e9-4726-a5be-fca90e38aaf5")),
        ("jeb_", Some("853c80ef-3c37-49fd-aa49-938b674adae6")),
        ("Dinnerbone", None),
    ] {
        let found = skin(&cache, name, uuid).unwrap().unwrap();
        assert!(found.face.starts_with("data:image/png;base64,"));
        // The second time it comes from the disk.
        assert_eq!(skin(&cache, name, uuid).unwrap().unwrap(), found);
    }
    // Made from the name, as in a server without accounts.
    let offline = fogat_core::players::uuid_offline("Notch");
    assert!(skin(&cache, "Notch", Some(&offline)).unwrap().is_some());
}
