//! Updating mods and plugins without fear: what was there is put aside, the
//! server is opened with the new versions and, if it does not open, the ones
//! to blame go back to where they were.
//!
//! What was there is kept with a note of it, so that a Fogat that closes
//! halfway can still undo it when it opens again.

use crate::processes::ProcessManager;
use crate::{own, repair, soulshale_plugins, CoreError, InstalledModRecord};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

const NOTE: &str = "note.json";
const BEFORE: &str = "before";
const AFTER: &str = "after";
const SETTINGS: &str = "settings";
const FOLDERS: [&str; 3] = ["mods", "plugins", "plugins/wasm"];

/// A new version may rewrite its settings in a way the old one cannot read.
/// Only what a person could write by hand: data of plugins stays as it is.
const WRITTEN: &[&str] = &[
    "yml",
    "yaml",
    "toml",
    "json",
    "json5",
    "jsonc",
    "conf",
    "cfg",
    "hocon",
    "properties",
    "ini",
];
const LARGEST_SETTING: u64 = 512 * 1024;
const MOST_SETTINGS: usize = 5000;
const DEEPEST: usize = 6;

/// More openings than these and the rest is left as it was.
const MOST_OPENINGS: usize = 16;

// ---- What was there ----

/// Size and time: a new version always differs in one of them.
type Stamp = (u64, u128);
type Listing = BTreeMap<String, Stamp>;

/// What one update brought: its own file and the ones it needed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    pub title: String,
    /// Paths from the server's folder, always with `/`.
    removed: BTreeSet<String>,
    added: BTreeSet<String>,
    rows_removed: BTreeSet<String>,
    rows: Vec<InstalledModRecord>,
}

#[derive(Serialize, Deserialize)]
struct Note {
    files: BTreeSet<String>,
    rows: Vec<InstalledModRecord>,
}

pub struct Shelf {
    server: PathBuf,
    kind: String,
    note: Note,
    /// How the folders and rows are after the last change.
    seen: Listing,
    rows: Vec<InstalledModRecord>,
    pub changes: Vec<Change>,
}

fn failed(what: &str, err: impl std::fmt::Display) -> CoreError {
    CoreError::message(format!("Could not save {what}: {err}"))
}

fn place(server: &Path) -> PathBuf {
    server.join(own::UPDATE)
}

/// Whether an update was left halfway.
pub fn is_pending(server: &Path) -> bool {
    place(server).join(NOTE).is_file()
}

/// Deletes what was kept: the server stays as it is now.
pub fn forget(server: &Path) {
    let place = place(server);
    // The note first: without it, the rest means nothing.
    let _ = std::fs::remove_file(place.join(NOTE));
    let _ = std::fs::remove_dir_all(&place);
    let _ = std::fs::remove_dir(server.join(own::DIR));
}

/// Undoes an update that was left halfway. Returns the content list to keep.
pub fn undo(server: &Path, kind: &str) -> Result<Vec<InstalledModRecord>, CoreError> {
    let text = std::fs::read_to_string(place(server).join(NOTE))
        .map_err(|err| CoreError::message(format!("Could not read a server file: {err}")))?;
    let note: Note = serde_json::from_str(&text)
        .map_err(|err| CoreError::message(format!("Could not read a server file: {err}")))?;
    let rows = note.rows.clone();
    let wanted = note
        .files
        .iter()
        .map(|file| (file.clone(), place(server).join(BEFORE).join(file)))
        .collect();
    arrange(server, kind, &wanted)?;
    settings_back(server)?;
    forget(server);
    Ok(rows)
}

fn stamp(meta: &std::fs::Metadata) -> Stamp {
    let time = meta
        .modified()
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos());
    (meta.len(), time)
}

fn listing(server: &Path, kind: &str) -> Listing {
    let mut found = Listing::new();
    for folder in FOLDERS {
        for entry in std::fs::read_dir(server.join(folder))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(meta) = std::fs::metadata(entry.path()) else {
                continue;
            };
            if !meta.is_file() || !soulshale_plugins::is_content_of(kind, folder, &name) {
                continue;
            }
            found.insert(format!("{folder}/{name}"), stamp(&meta));
        }
    }
    found
}

/// The same file in two places, without taking twice the space if it can be.
fn keep(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if to.exists() {
        std::fs::remove_file(to)?;
    }
    if std::fs::hard_link(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to).map(|_| ())
}

/// Leaves the content of the server as `wanted`: each file and where its
/// content is kept.
fn arrange(server: &Path, kind: &str, wanted: &BTreeMap<String, PathBuf>) -> Result<(), CoreError> {
    // Nothing is touched if something that is needed is not there.
    if let Some((file, _)) = wanted.iter().find(|(_, from)| !from.is_file()) {
        return Err(CoreError::message(format!(
            "The previous version of {file} is no longer there."
        )));
    }
    let waiting = place(server).join("waiting");
    let here = listing(server, kind);
    let there = |path: &Path| std::fs::metadata(path).ok().map(|meta| stamp(&meta));
    for (file, from) in wanted {
        let to = server.join(file);
        if here.get(file).copied() == there(from) {
            continue;
        }
        keep(from, &waiting).map_err(|err| failed(file, err))?;
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|err| failed(file, err))?;
        }
        std::fs::rename(&waiting, &to).map_err(|err| failed(file, err))?;
    }
    for file in here.keys() {
        if !wanted.contains_key(file) {
            std::fs::remove_file(server.join(file)).map_err(|err| {
                CoreError::message(format!("Could not remove the old version {file}: {err}"))
            })?;
        }
    }
    Ok(())
}

fn written_settings(server: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![(server.join("config"), 0), (server.join("plugins"), 0)];
    while let Some((folder, depth)) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            // Of the entry itself: a link could lead anywhere.
            let Ok(meta) = entry.metadata() else { continue };
            let path = entry.path();
            if meta.is_dir() {
                if depth < DEEPEST {
                    folders.push((path, depth + 1));
                }
                continue;
            }
            let written = path
                .extension()
                .is_some_and(|e| WRITTEN.contains(&e.to_string_lossy().to_lowercase().as_str()));
            if meta.is_file() && written && meta.len() <= LARGEST_SETTING {
                found.push(path);
                if found.len() >= MOST_SETTINGS {
                    return found;
                }
            }
        }
    }
    found
}

fn settings_back(server: &Path) -> Result<(), CoreError> {
    let kept = place(server).join(SETTINGS);
    let mut folders = vec![kept.clone()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let Ok(inside) = path.strip_prefix(&kept) else {
                continue;
            };
            let to = server.join(inside);
            let same = std::fs::read(&path).ok() == std::fs::read(&to).ok();
            if same {
                continue;
            }
            let name = inside.to_string_lossy();
            let waiting = place(server).join("waiting");
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent).map_err(|err| failed(&name, err))?;
            }
            // A copy: the server writes on this file, and the kept one is needed again.
            std::fs::copy(&path, &waiting).map_err(|err| failed(&name, err))?;
            std::fs::rename(&waiting, &to).map_err(|err| failed(&name, err))?;
        }
    }
    Ok(())
}

impl Shelf {
    /// Puts aside the content of a stopped server, before changing anything.
    pub fn open(
        server: &Path,
        kind: &str,
        rows: Vec<InstalledModRecord>,
    ) -> Result<Self, CoreError> {
        if is_pending(server) {
            return Err(CoreError::message(
                "The last update was left halfway. Start the server to finish it.".to_string(),
            ));
        }
        forget(server);
        let seen = listing(server, kind);
        let before = place(server).join(BEFORE);
        for file in seen.keys() {
            keep(&server.join(file), &before.join(file)).map_err(|err| failed(file, err))?;
        }
        for path in written_settings(server) {
            let Ok(inside) = path.strip_prefix(server) else {
                continue;
            };
            let to = place(server).join(SETTINGS).join(inside);
            let copied = to
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::copy(&path, &to));
            copied.map_err(|err| failed(&inside.to_string_lossy(), err))?;
        }
        let note = Note {
            files: seen.keys().cloned().collect(),
            rows: rows.clone(),
        };
        std::fs::create_dir_all(place(server)).map_err(|err| failed(NOTE, err))?;
        let text = serde_json::to_string(&note).map_err(|err| failed(NOTE, err))?;
        let waiting = place(server).join("waiting");
        std::fs::write(&waiting, text)
            .and_then(|()| std::fs::rename(&waiting, place(server).join(NOTE)))
            .map_err(|err| failed(NOTE, err))?;
        Ok(Self {
            server: server.to_path_buf(),
            kind: kind.to_string(),
            note,
            seen,
            rows,
            changes: Vec::new(),
        })
    }

    /// Notes what an update has just changed. Nothing if it was already done
    /// by one before it.
    pub fn note_change(
        &mut self,
        title: &str,
        rows: Vec<InstalledModRecord>,
    ) -> Result<(), CoreError> {
        let now = listing(&self.server, &self.kind);
        let mut change = Change {
            title: title.to_string(),
            added: now
                .iter()
                .filter(|(file, stamp)| self.seen.get(*file) != Some(stamp))
                .map(|(file, _)| file.clone())
                .collect(),
            removed: self
                .seen
                .keys()
                .filter(|file| !now.contains_key(*file))
                .cloned()
                .collect(),
            rows_removed: self
                .rows
                .iter()
                .filter(|row| !rows.contains(row))
                .map(|row| row.file_name.clone())
                .collect(),
            rows: rows
                .iter()
                .filter(|row| !self.rows.contains(row))
                .cloned()
                .collect(),
        };
        if change.added.is_empty() && change.removed.is_empty() {
            self.rows = rows;
            return Ok(());
        }
        let after = place(&self.server).join(AFTER);
        for file in &change.added {
            keep(&self.server.join(file), &after.join(file)).map_err(|err| failed(file, err))?;
        }
        // Two that touched the same file cannot be told apart: they go together.
        let (together, apart): (Vec<Change>, Vec<Change>) = std::mem::take(&mut self.changes)
            .into_iter()
            .partition(|other| {
                let of = |c: &Change| c.added.union(&c.removed).cloned().collect::<BTreeSet<_>>();
                !of(other).is_disjoint(&of(&change))
            });
        self.changes = apart;
        for other in together.into_iter().rev() {
            change = joined(other, change);
        }
        self.changes.push(change);
        self.seen = now;
        self.rows = rows;
        Ok(())
    }

    /// Leaves in the server only these changes, with the settings that there
    /// were. Returns the content list that goes with them.
    pub fn put(&self, chosen: &[usize]) -> Result<Vec<InstalledModRecord>, CoreError> {
        let place = place(&self.server);
        let mut files: BTreeMap<String, PathBuf> = self
            .note
            .files
            .iter()
            .map(|file| (file.clone(), place.join(BEFORE).join(file)))
            .collect();
        let mut rows = self.note.rows.clone();
        for change in chosen.iter().filter_map(|index| self.changes.get(*index)) {
            files.retain(|file, _| !change.removed.contains(file));
            for file in &change.added {
                files.insert(file.clone(), place.join(AFTER).join(file));
            }
            rows.retain(|row| {
                !change.rows_removed.contains(&row.file_name)
                    && !change.rows.iter().any(|new| new.file_name == row.file_name)
            });
            rows.extend(change.rows.iter().cloned());
        }
        arrange(&self.server, &self.kind, &files)?;
        settings_back(&self.server)?;
        Ok(rows)
    }

    /// Which of these files belong to each change.
    pub fn owners(&self, file_names: &[String]) -> BTreeSet<usize> {
        let is_named = |file: &String| {
            let name = file.rsplit('/').next().unwrap_or(file);
            file_names.iter().any(|named| named == name)
        };
        self.changes
            .iter()
            .enumerate()
            .filter(|(_, change)| change.added.iter().chain(&change.removed).any(is_named))
            .map(|(index, _)| index)
            .collect()
    }

    pub fn title(&self, change: usize) -> String {
        self.changes
            .get(change)
            .map(|c| c.title.clone())
            .unwrap_or_default()
    }
}

/// Two changes, one after the other, as only one.
fn joined(first: Change, then: Change) -> Change {
    let mut added = first.added;
    added.retain(|file| !then.removed.contains(file));
    added.extend(then.added);
    let mut removed = first.removed;
    removed.extend(then.removed);
    removed.retain(|file| !added.contains(file));
    let mut rows = first.rows;
    rows.retain(|row| {
        !then.rows_removed.contains(&row.file_name)
            && !then.rows.iter().any(|new| new.file_name == row.file_name)
    });
    rows.extend(then.rows);
    let mut rows_removed = first.rows_removed;
    rows_removed.extend(then.rows_removed);
    Change {
        title: format!("{}, {}", first.title, then.title),
        removed,
        added,
        rows_removed,
        rows,
    }
}

// ---- Who is to blame ----

/// How the server opened.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Opening {
    /// The world finished loading and it stayed on.
    pub open: bool,
    /// The changes that its messages point to. With the server open, the ones
    /// that did not load.
    pub named: BTreeSet<usize>,
}

/// It has to stay on for this long after its world is loaded.
const STEADY: Duration = Duration::from_secs(10);
/// Large modpacks take their time, but not this long.
const LONGEST: Duration = Duration::from_secs(20 * 60);

/// The number of the last start of a server that its console remembers.
pub fn last_run(processes: &ProcessManager, id: i64) -> Option<u64> {
    processes.history(id).last().map(|line| line.run)
}

/// Waits for a server that has just been started. Returns whether it opened
/// and the files that its console points to. `before` is its last run before
/// this one; `cancelled` is asked all the time.
pub fn watch(
    processes: &ProcessManager,
    id: i64,
    server: &Path,
    before: Option<u64>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(bool, Vec<String>), CoreError> {
    let started = Instant::now();
    let mut ready: Option<Instant> = None;
    let open = loop {
        if cancelled() {
            return Err(CoreError::message("The check was cancelled.".to_string()));
        }
        let status = processes.status(id);
        if !status.running {
            break false;
        }
        if status.ready {
            if ready.get_or_insert_with(Instant::now).elapsed() >= STEADY {
                break true;
            }
        } else if started.elapsed() >= LONGEST {
            return Err(CoreError::message(
                "The server has been starting for 20 minutes and has not opened.".to_string(),
            ));
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    let console: Vec<String> = processes
        .history(id)
        .into_iter()
        .filter(|line| before.is_none_or(|run| line.run > run))
        .map(|line| line.text)
        .collect();
    let console = console.join("\n");
    let files = if open {
        repair::not_loaded(server, &console)
    } else {
        repair::pointed_at(server, &console)
    };
    Ok((open, files))
}

/// Opens the server with some of the changes and says how it went.
pub trait Bench {
    fn open_with(&mut self, chosen: &[usize]) -> Result<Opening, CoreError>;
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verdict {
    pub kept: Vec<usize>,
    pub guilty: Vec<usize>,
    /// Put back without knowing: it was taking too many openings.
    pub unsure: Vec<usize>,
    /// It did not open before the updates either.
    pub broken_before: bool,
    /// What the last opening had, if it opened well with it.
    pub open_with: Option<Vec<usize>>,
}

/// Finds which of `count` changes can stay. Blame is only given to one that
/// makes fail a server that opens without it: what the messages say decides
/// the order of the tests, not the outcome.
pub fn judge(count: usize, bench: &mut dyn Bench) -> Result<Verdict, CoreError> {
    let every: Vec<usize> = (0..count).collect();
    let first = bench.open_with(&every)?;
    let mut verdict = Verdict::default();
    if first.open && first.named.is_empty() {
        verdict.open_with = Some(every.clone());
        verdict.kept = every;
        return Ok(verdict);
    }
    let before = bench.open_with(&[])?;
    if !before.open {
        verdict.broken_before = true;
        return Ok(verdict);
    }
    // What did not load before either is not the fault of its new version.
    let excused = before.named;
    let is_fine = |how: &Opening| how.open && how.named.is_subset(&excused);
    let mut openings = 2;
    verdict.open_with = Some(Vec::new());

    // With these it does not open, so there is no need to try them again.
    let mut known: Vec<Vec<usize>> = Vec::new();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    if is_fine(&first) {
        groups.push(every);
    } else {
        known.push(every.clone());
        split(&mut groups, every, &first.named);
    }
    while let Some(group) = groups.pop() {
        let mut chosen = verdict.kept.clone();
        chosen.extend(&group);
        chosen.sort_unstable();
        let mut named = BTreeSet::new();
        if !known.contains(&chosen) {
            if openings >= MOST_OPENINGS {
                verdict.unsure.extend(group);
                continue;
            }
            let how = bench.open_with(&chosen)?;
            openings += 1;
            if is_fine(&how) {
                verdict.kept.clone_from(&chosen);
                verdict.open_with = Some(chosen);
                continue;
            }
            verdict.open_with = None;
            known.push(chosen);
            named = how.named;
        }
        if group.len() == 1 {
            verdict.guilty.extend(group);
        } else {
            split(&mut groups, group, &named);
        }
    }
    verdict.guilty.sort_unstable();
    verdict.unsure.sort_unstable();
    Ok(verdict)
}

/// The named ones apart from the rest, or in halves; the part to try first
/// goes last.
fn split(groups: &mut Vec<Vec<usize>>, group: Vec<usize>, named: &BTreeSet<usize>) {
    if group.len() < 2 {
        groups.push(group);
        return;
    }
    let (accused, rest): (Vec<usize>, Vec<usize>) =
        group.iter().partition(|index| named.contains(index));
    if accused.is_empty() || rest.is_empty() {
        let half = group.len() / 2;
        groups.push(group[half..].to_vec());
        groups.push(group[..half].to_vec());
    } else {
        groups.push(accused);
        groups.push(rest);
    }
}

#[cfg(test)]
#[path = "trial_tests.rs"]
mod tests;
