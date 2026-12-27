use super::*;

fn row(file: &str, version: &str) -> InstalledModRecord {
    InstalledModRecord {
        file_name: file.into(),
        project_id: Some(file.split('-').next().unwrap().into()),
        version_id: Some(version.into()),
        title: None,
    }
}

struct Fixture {
    _temp: tempfile::TempDir,
    server: PathBuf,
}

impl Fixture {
    fn new(files: &[(&str, &str)]) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let server = temp.path().to_path_buf();
        let fixture = Self {
            _temp: temp,
            server,
        };
        for (file, text) in files {
            fixture.write(file, text);
        }
        fixture
    }

    /// The way downloads arrive: a new file that takes the place of the old one.
    fn write(&self, file: &str, text: &str) {
        let to = self.server.join(file);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        let arriving = to.with_extension("arriving");
        std::fs::write(&arriving, text).unwrap();
        std::fs::rename(arriving, to).unwrap();
    }

    fn remove(&self, file: &str) {
        std::fs::remove_file(self.server.join(file)).unwrap();
    }

    fn mods(&self) -> Vec<(String, String)> {
        let mut found: Vec<_> = std::fs::read_dir(self.server.join("mods"))
            .unwrap()
            .flatten()
            .map(|e| {
                (
                    e.file_name().to_string_lossy().into_owned(),
                    std::fs::read_to_string(e.path()).unwrap(),
                )
            })
            .collect();
        found.sort();
        found
    }
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(a, b)| ((*a).into(), (*b).into()))
        .collect()
}

#[test]
fn each_change_goes_in_and_out_by_itself() {
    let f = Fixture::new(&[
        ("mods/a-1.jar", "a1"),
        ("mods/b.jar", "b1"),
        ("mods/byhand.jar", "hand"),
        ("mods/off.jar.disabled", "off"),
        ("config/a.toml", "x = 1"),
        ("world/level.dat", "world"),
    ]);
    let rows = vec![row("a-1.jar", "1"), row("b.jar", "1")];
    let mut shelf = Shelf::open(&f.server, "Fabric", rows.clone()).unwrap();

    f.write("mods/a-2.jar", "a2");
    f.write("mods/lib-1.jar", "lib");
    f.remove("mods/a-1.jar");
    let after_a = vec![
        row("b.jar", "1"),
        row("a-2.jar", "2"),
        row("lib-1.jar", "1"),
    ];
    shelf.note_change("A", after_a.clone()).unwrap();
    // The same name for the new version.
    f.write("mods/b.jar", "b2!");
    let after_b = vec![
        row("a-2.jar", "2"),
        row("lib-1.jar", "1"),
        row("b.jar", "2"),
    ];
    shelf.note_change("B", after_b).unwrap();
    // Something that was already done.
    shelf.note_change("C", shelf.rows.clone()).unwrap();
    assert_eq!(shelf.changes.len(), 2);

    // What a new version did to its settings.
    f.write("config/a.toml", "x = 1\nnew = 2");
    let kept = shelf.put(&[1]).unwrap();
    assert_eq!(kept, [row("a-1.jar", "1"), row("b.jar", "2")]);
    assert_eq!(
        f.mods(),
        pairs(&[
            ("a-1.jar", "a1"),
            ("b.jar", "b2!"),
            ("byhand.jar", "hand"),
            ("off.jar.disabled", "off")
        ])
    );
    let config = || std::fs::read_to_string(f.server.join("config/a.toml")).unwrap();
    assert_eq!(config(), "x = 1");

    let kept = shelf.put(&[0]).unwrap();
    assert_eq!(kept, after_a);
    assert_eq!(f.mods()[0], ("a-2.jar".into(), "a2".into()));
    assert_eq!(f.mods()[1], ("b.jar".into(), "b1".into()));

    assert_eq!(shelf.put(&[]).unwrap(), rows);
    assert_eq!(f.mods().len(), 4);
    assert_eq!(shelf.owners(&["lib-1.jar".into()]), BTreeSet::from([0]));
    forget(&f.server);
    assert!(!f.server.join(".fogat").exists());
    assert_eq!(
        std::fs::read_to_string(f.server.join("world/level.dat")).unwrap(),
        "world"
    );
}

#[test]
fn changes_over_the_same_file_go_together() {
    let f = Fixture::new(&[
        ("mods/a.jar", "a1"),
        ("mods/lib.jar", "l1"),
        ("mods/c.jar", "c1"),
    ]);
    let mut shelf = Shelf::open(&f.server, "Fabric", vec![]).unwrap();
    f.write("mods/a.jar", "a22");
    f.write("mods/lib.jar", "l22");
    shelf.note_change("A", vec![]).unwrap();
    f.write("mods/c.jar", "c22");
    shelf.note_change("C", vec![]).unwrap();
    f.write("mods/lib.jar", "l333");
    shelf.note_change("Lib", vec![]).unwrap();
    let titles: Vec<_> = (0..shelf.changes.len()).map(|i| shelf.title(i)).collect();
    assert_eq!(titles, ["C", "A, Lib"]);
    shelf.put(&[]).unwrap();
    assert_eq!(
        f.mods(),
        pairs(&[("a.jar", "a1"), ("c.jar", "c1"), ("lib.jar", "l1")])
    );
    shelf.put(&[1]).unwrap();
    assert_eq!(
        f.mods(),
        pairs(&[("a.jar", "a22"), ("c.jar", "c1"), ("lib.jar", "l333")])
    );
}

#[test]
fn an_update_left_halfway_is_undone_later() {
    let f = Fixture::new(&[("plugins/x-1.jar", "1"), ("plugins/x/config.yml", "old")]);
    let rows = vec![row("x-1.jar", "1")];
    let mut shelf = Shelf::open(&f.server, "Paper", rows.clone()).unwrap();
    f.write("plugins/x-2.jar", "2");
    f.remove("plugins/x-1.jar");
    shelf.note_change("X", vec![row("x-2.jar", "2")]).unwrap();
    f.write("plugins/x/config.yml", "new");
    drop(shelf);

    assert!(is_pending(&f.server));
    assert!(
        Shelf::open(&f.server, "Paper", vec![]).is_err(),
        "it would lose the first"
    );
    assert_eq!(undo(&f.server, "Paper").unwrap(), rows);
    assert!(f.server.join("plugins/x-1.jar").is_file());
    assert!(!f.server.join("plugins/x-2.jar").exists());
    assert_eq!(
        std::fs::read_to_string(f.server.join("plugins/x/config.yml")).unwrap(),
        "old"
    );
    assert!(!is_pending(&f.server));
}

#[test]
fn nothing_is_touched_when_the_kept_files_are_gone() {
    let f = Fixture::new(&[("mods/a.jar", "a1"), ("mods/b.jar", "b1")]);
    let mut shelf = Shelf::open(&f.server, "Fabric", vec![]).unwrap();
    f.write("mods/a.jar", "a22");
    shelf.note_change("A", vec![]).unwrap();
    f.remove(".fogat/update/before/mods/b.jar");
    assert!(shelf.put(&[]).is_err());
    assert_eq!(f.mods(), pairs(&[("a.jar", "a22"), ("b.jar", "b1")]));
}

/// A server that breaks with some of the changes.
struct Pretend<'a> {
    breaks: &'a dyn Fn(&[usize]) -> bool,
    names: &'a dyn Fn(&[usize]) -> Vec<usize>,
    openings: usize,
}

impl Bench for Pretend<'_> {
    fn open_with(&mut self, chosen: &[usize]) -> Result<Opening, CoreError> {
        self.openings += 1;
        Ok(Opening {
            open: !(self.breaks)(chosen),
            named: (self.names)(chosen).into_iter().collect(),
        })
    }
}

fn judged(
    count: usize,
    breaks: &dyn Fn(&[usize]) -> bool,
    names: &dyn Fn(&[usize]) -> Vec<usize>,
) -> (Verdict, usize) {
    let mut bench = Pretend {
        breaks,
        names,
        openings: 0,
    };
    let verdict = judge(count, &mut bench).unwrap();
    (verdict, bench.openings)
}

const NOBODY: &dyn Fn(&[usize]) -> Vec<usize> = &|_| vec![];

#[test]
fn all_good_needs_one_opening() {
    let (verdict, openings) = judged(5, &|_| false, NOBODY);
    assert_eq!((verdict.kept.len(), openings), (5, 1));
    assert_eq!(verdict.open_with, Some(vec![0, 1, 2, 3, 4]));
}

#[test]
fn finds_the_guilty_one_with_or_without_a_name() {
    let breaks = |c: &[usize]| c.contains(&6);
    let (verdict, openings) = judged(9, &breaks, &|_| vec![6]);
    assert_eq!(verdict.guilty, [6]);
    assert_eq!(verdict.kept, [0, 1, 2, 3, 4, 5, 7, 8]);
    assert_eq!(openings, 3);
    assert_eq!(verdict.open_with.as_ref(), Some(&verdict.kept));

    let (verdict, openings) = judged(9, &breaks, NOBODY);
    assert_eq!(verdict.guilty, [6]);
    assert_eq!(verdict.kept.len(), 8);
    assert!(openings <= 9, "{openings}");

    let (verdict, openings) = judged(1, &|c| !c.is_empty(), NOBODY);
    assert_eq!((verdict.guilty, openings), (vec![0], 2));
    assert_eq!(verdict.open_with, Some(vec![]));
}

#[test]
fn a_wrong_name_does_not_condemn_the_innocent() {
    let (verdict, _) = judged(6, &|c| c.contains(&1), &|_| vec![4]);
    assert_eq!(verdict.guilty, [1]);
    assert_eq!(verdict.kept, [0, 2, 3, 4, 5]);
    let (verdict, _) = judged(6, &|c| c.contains(&1), &|_| vec![0, 1, 4]);
    assert_eq!(verdict.guilty, [1]);
}

#[test]
fn several_guilty_and_two_that_only_fail_together() {
    let (verdict, _) = judged(8, &|c| c.contains(&2) || c.contains(&5), NOBODY);
    assert_eq!(verdict.guilty, [2, 5]);
    assert_eq!(verdict.kept.len(), 6);
    let (verdict, _) = judged(4, &|c| c.contains(&0) && c.contains(&3), NOBODY);
    assert_eq!(verdict.guilty.len(), 1);
    assert_eq!(verdict.kept.len(), 3);
}

#[test]
fn a_server_that_was_already_broken_blames_nobody() {
    let (verdict, openings) = judged(4, &|_| true, NOBODY);
    assert!(verdict.broken_before && verdict.guilty.is_empty() && verdict.kept.is_empty());
    assert_eq!(openings, 2);
}

#[test]
fn a_plugin_that_never_loaded_is_not_a_reason_to_go_back() {
    let (verdict, _) = judged(3, &|_| false, &|_| vec![1]);
    assert_eq!(verdict.kept, [0, 1, 2]);
    // One that did load and no longer does is.
    let (verdict, _) = judged(3, &|_| false, &|c| {
        c.iter().copied().filter(|i| *i == 1).collect()
    });
    assert_eq!((verdict.guilty, verdict.kept), (vec![1], vec![0, 2]));
}

#[test]
fn gives_up_instead_of_opening_it_for_hours() {
    let (verdict, openings) = judged(60, &|c| c.iter().any(|i| i % 2 == 0), NOBODY);
    assert_eq!(openings, MOST_OPENINGS);
    let all = verdict.kept.len() + verdict.guilty.len() + verdict.unsure.len();
    assert_eq!(all, 60);
    assert!(!verdict.unsure.is_empty());
}
