//! Phase 3 live checks (ignored by default): Modrinth search and compatible
//! version listing must return usable data through the real API.
#[test]
#[ignore = "requires network access to api.modrinth.com"]
fn modrinth_search_and_versions() {
    use fogat_core::modrinth;

    let results = modrinth::search("essentialsx", 5).expect("Modrinth search");
    assert!(!results.is_empty(), "search returned no projects");
    let project = results
        .iter()
        .find(|p| p.slug == "essentialsx")
        .expect("EssentialsX in the results");

    let versions =
        modrinth::project_versions(&project.project_id, "1.21.4", &["paper"]).expect("versions");
    assert!(!versions.is_empty(), "no Paper 1.21.4 versions");
    let primary = versions[0].primary_file().expect("primary file");
    assert!(primary.filename.ends_with(".jar"), "primary file is a jar");
    assert!(
        primary.hashes.sha1.is_some() || primary.hashes.sha512.is_some(),
        "Modrinth publishes a checksum for the file"
    );
}
