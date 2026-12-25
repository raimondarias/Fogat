//! What real loaders say about real mods, asking Modrinth. `FOGAT_TEST_LOGS` is
//! a folder with a server folder and its problem in each `<name>.json`.
use fogat_core::repair::{self, Problem, Repair, Situation};

#[test]
#[ignore]
fn offers_what_is_missing_and_what_is_for_another_version() {
    let base = std::path::PathBuf::from(std::env::var_os("FOGAT_TEST_LOGS").unwrap());
    let now = Situation {
        kind: "Fabric".into(),
        version: "1.21.1".into(),
        ..Situation::default()
    };
    let find = |name: &str| {
        let text = std::fs::read(base.join(format!("{name}.json"))).unwrap();
        let problem: Problem = serde_json::from_slice(&text).unwrap();
        repair::find(&base.join(name), &now, &problem)
    };
    let Some(Repair::Install { missing }) = find("missing") else {
        panic!("nothing to install");
    };
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].title, "Fabric API");
    let Some(Repair::Update { file, title, .. }) = find("old") else {
        panic!("nothing to update");
    };
    assert_eq!(
        (file.as_str(), title.as_str()),
        ("lithium-old.jar", "Lithium")
    );
}
