use super::*;

// Small profiles written by hand in the format of spark.

fn number(field: u64, mut value: u64) -> Vec<u8> {
    let mut out = vec![(field << 3) as u8];
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        out.push(if value == 0 { byte } else { byte | 0x80 });
        if value == 0 {
            return out;
        }
    }
}

fn double(field: u64, value: f64) -> Vec<u8> {
    let mut out = vec![(field << 3 | 1) as u8];
    out.extend(value.to_le_bytes());
    out
}

fn part(field: u64, bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![(field << 3 | 2) as u8];
    out.extend(&number(0, bytes.len() as u64)[1..]);
    out.extend(bytes);
    out
}

fn text(field: u64, value: &str) -> Vec<u8> {
    part(field, value.as_bytes())
}

fn node(class: &str, method: &str, time: f64, children: &[u8]) -> Vec<u8> {
    let inside = [
        text(3, class),
        text(4, method),
        text(7, "()V"),
        part(8, &time.to_le_bytes()),
        part(9, children),
    ];
    part(3, &inside.concat())
}

struct Case {
    tps: f64,
    median: f64,
    p95: f64,
    collecting: f64,
    process: f64,
    system: f64,
    world: Vec<u8>,
}

const CALM: Case = Case {
    tps: 20.0,
    median: 10.0,
    p95: 20.0,
    collecting: 0.0,
    process: 0.2,
    system: 0.3,
    world: Vec::new(),
};

/// A hundred ticks with a plugin, cows and the wait for the next tick.
fn profile(case: &Case) -> Vec<u8> {
    let collection = |name: &str, time: f64| {
        let about = [double(2, time), double(3, 1000.0)].concat();
        part(2, &[text(1, name), part(2, &about)].concat())
    };
    let last = [double(2, 90.0), double(4, case.median), double(5, case.p95)].concat();
    let platform = [
        collection("G1 Young Generation", case.collecting * 1000.0),
        collection("G1 Concurrent GC", 900.0),
        part(4, &[double(1, case.tps), number(4, 20)].concat()),
        part(5, &[part(1, &last), number(3, 50)].concat()),
        number(7, 2),
        part(8, &case.world),
    ]
    .concat();
    let processor = [
        part(2, &double(1, case.process)),
        part(3, &double(1, case.system)),
    ]
    .concat();
    let about = [
        part(8, &platform),
        part(9, &part(1, &processor)),
        number(12, 100),
    ]
    .concat();
    let thread = [
        text(1, "Server thread"),
        node("com.example.Slow", "tick", 3000.0, &[]),
        node("net.minecraft.world.entity.Cow", "aiStep", 700.0, &[]),
        node(
            "net.minecraft.server.level.ServerLevel",
            "tickNonPassenger",
            800.0,
            &[1],
        ),
        node(
            "java.util.concurrent.locks.LockSupport",
            "parkNanos",
            1000.0,
            &[],
        ),
        node(
            "net.minecraft.server.MinecraftServer",
            "runServer",
            5000.0,
            &[0, 2, 3],
        ),
        part(5, &[4]),
    ]
    .concat();
    let source = [text(1, "com.example.Slow"), text(2, "SlowPlugin")].concat();
    [part(1, &about), part(2, &thread), part(3, &source)].concat()
}

#[test]
fn the_time_goes_to_whoever_spends_it() {
    let report = analyse(&profile(&CALM)).unwrap();
    assert_eq!(report.verdict, Verdict::Good);
    assert!(report.causes.is_empty());
    assert_eq!(report.players, 2);
    assert_eq!(
        report.sources,
        [SourceShare {
            name: "SlowPlugin".into(),
            ms: 30.0
        }]
    );
    let of = |area| report.areas.iter().find(|a| a.area == area).unwrap().ms;
    assert_eq!(of(Area::Entities), 8.0);
    // 5000 less the plugin, the cows and the wait, which is nobody's.
    assert_eq!(of(Area::Other), 2.0);
}

#[test]
fn a_slow_server_says_why() {
    let slow = analyse(&profile(&Case { tps: 15.0, ..CALM })).unwrap();
    assert_eq!(slow.verdict, Verdict::Slow);
    assert_eq!(
        slow.causes,
        [
            Cause::Source {
                name: "SlowPlugin".into(),
                ms: 30.0
            },
            Cause::Area {
                area: Area::Entities,
                ms: 8.0
            },
        ]
    );
    let uneven = analyse(&profile(&Case { p95: 70.0, ..CALM })).unwrap();
    assert_eq!(uneven.verdict, Verdict::Uneven);
}

#[test]
fn memory_and_other_programs_go_first() {
    let report = analyse(&profile(&Case {
        tps: 12.0,
        collecting: 0.25,
        process: 0.3,
        system: 0.95,
        ..CALM
    }))
    .unwrap();
    // The collections that do not stop the server are not counted.
    assert_eq!(report.causes[0], Cause::Memory { percent: 25.0 });
    assert!(matches!(report.causes[1], Cause::Computer { others } if (others - 65.0).abs() < 0.01));
}

#[test]
fn crowds_are_found_also_at_negative_places() {
    let chunk = |x: i64, count: u64| {
        let cows = [text(1, "minecraft:cow"), number(2, count)].concat();
        part(
            2,
            &[
                number(1, x as u64),
                number(2, 6),
                number(3, count),
                part(4, &cows),
            ]
            .concat(),
        )
    };
    let region = [chunk(-3, 400), chunk(1, 49)].concat();
    let world = [text(1, "world"), part(3, &region)].concat();
    let report = analyse(&profile(&Case {
        world: [number(1, 449), part(3, &world)].concat(),
        ..CALM
    }))
    .unwrap();
    assert_eq!(report.entities, 449);
    assert_eq!(
        report.crowds,
        [Crowd {
            world: "world".into(),
            x: -40,
            z: 104,
            count: 400,
            most: vec![("minecraft:cow".into(), 400)],
        }]
    );
}

#[test]
fn a_damaged_profile_is_refused_without_breaking() {
    let whole = profile(&CALM);
    assert!(analyse(&[]).is_err());
    for length in 0..whole.len() {
        let _ = analyse(&whole[..length]);
    }
    for at in 0..whole.len() {
        let mut bad = whole.clone();
        bad[at] ^= 0xff;
        let _ = analyse(&bad);
    }
}

#[test]
fn a_loop_in_the_file_ends() {
    let thread = [
        text(1, "Server thread"),
        node("a.B", "c", 100.0, &[1]),
        node("a.B", "d", 100.0, &[0, 200]),
        part(5, &[0, 0]),
    ]
    .concat();
    let bytes = [part(1, &number(12, 10)), part(2, &thread)].concat();
    assert!(analyse(&bytes).is_ok());
}

fn jar(path: &Path, content: &[u8]) {
    use std::io::Write;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    zip.start_file(
        "me/lucko/spark/common/command/modules/SamplerModule.class",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(content).unwrap();
    zip.finish().unwrap();
}

#[test]
fn a_spark_that_would_publish_is_not_used() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(support(dir.path(), "Fabric"), Support::Install);
    assert_eq!(support(dir.path(), "Vanilla"), Support::Unavailable);
    jar(
        &dir.path().join("libraries/me/lucko/spark-paper/1/s.jar"),
        b"..save-to-file..",
    );
    assert_eq!(support(dir.path(), "Paper"), Support::Ready);
    jar(&dir.path().join("plugins/spark.jar"), b"nothing");
    assert_eq!(support(dir.path(), "Paper"), Support::Outdated);
}
