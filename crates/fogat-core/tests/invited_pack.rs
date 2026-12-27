//! The modpack that the invitation page makes, installed by Fogat itself.
//! FOGAT_TEST_PACK is a file made by that page, for Fabric 1.21.1.
use fogat_core::content;

#[test]
#[ignore = "needs FOGAT_TEST_PACK and the network"]
fn fogat_installs_what_the_page_makes() {
    let pack = std::path::PathBuf::from(std::env::var_os("FOGAT_TEST_PACK").unwrap());
    let info = content::inspect_mrpack(&pack).unwrap();
    assert_eq!(
        (info.kind.as_str(), info.version.as_str()),
        ("Fabric", "1.21.1")
    );
    let server = tempfile::tempdir().unwrap();
    let done =
        content::import_mrpack(server.path(), "Fabric", "1.21.1", &pack, &mut |_| {}).unwrap();
    let there = std::fs::read_dir(server.path().join("mods"))
        .unwrap()
        .count();
    assert_eq!((done.downloaded, done.skipped), (there, 0));
    assert!(there > 0);
}
