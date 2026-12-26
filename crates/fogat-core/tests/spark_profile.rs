//! Reads a real spark profile: `FOGAT_PROFILE=<file> cargo test -p fogat-core
//! --test spark_profile -- --ignored --nocapture`.

#[test]
#[ignore = "needs a profile"]
fn reads_a_real_profile() {
    let path = std::env::var("FOGAT_PROFILE").unwrap();
    let start = std::time::Instant::now();
    let report = fogat_core::diagnosis::read_profile(path.as_ref()).unwrap();
    println!("{report:#?}\n{:?}", start.elapsed());
}
