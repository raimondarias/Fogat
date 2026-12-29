//! What each server used during the last day: one row every ten seconds. Where
//! there is none, it was off or Fogat was closed.

use crate::usage::UsageSample;
use crate::{CoreError, Database};
use rusqlite::params;
use serde::Serialize;
use std::collections::HashMap;

// `metrics` had a row per minute and was never in a release.
pub(crate) const TABLES: &str = "CREATE TABLE IF NOT EXISTS usage_history (
    server_id INTEGER NOT NULL,
    at INTEGER NOT NULL,
    cpu_avg REAL NOT NULL,
    cpu_max REAL NOT NULL,
    memory_avg REAL NOT NULL,
    memory_max INTEGER NOT NULL,
    players INTEGER NOT NULL,
    storage_mb INTEGER,
    PRIMARY KEY (server_id, at)
) WITHOUT ROWID;
DROP TABLE IF EXISTS metrics;";

const STEP: i64 = 10;
const KEEP_SECONDS: i64 = 24 * 3600;
/// Up to here each row is given; what is older goes minute by minute.
const FINE_SECONDS: i64 = 3600;
/// The disk is written once in this time, with everything since the last one.
const WRITE_SECONDS: i64 = 60;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    /// Its start, in seconds since 1970.
    pub at: i64,
    /// How long the server was on in it.
    pub seconds: i64,
    pub cpu: f64,
    pub cpu_max: f64,
    /// In MB, as everything below.
    pub memory: f64,
    pub memory_max: f64,
    pub players: u32,
    pub storage: Option<u64>,
}

struct Open {
    at: i64,
    samples: u32,
    cpu_sum: f64,
    cpu_max: f32,
    memory_sum: u64,
    memory_max: u64,
    players: u32,
    storage: Option<u64>,
}

impl Open {
    fn row(&self) -> Row {
        let samples = f64::from(self.samples.max(1));
        Row {
            at: self.at,
            seconds: STEP,
            cpu: self.cpu_sum / samples,
            cpu_max: f64::from(self.cpu_max),
            memory: self.memory_sum as f64 / samples,
            memory_max: self.memory_max as f64,
            players: self.players,
            storage: self.storage,
        }
    }
}

/// Gathers the samples until they are written.
#[derive(Default)]
pub struct Recorder {
    open: HashMap<i64, Open>,
    /// When the last sample of each server was taken.
    last: HashMap<i64, i64>,
    waiting: Vec<(i64, Row)>,
    written_at: i64,
}

impl Recorder {
    /// A sample already counted is ignored.
    pub fn add(
        &mut self,
        server_id: i64,
        sample: &UsageSample,
        players: usize,
        storage: Option<u64>,
    ) {
        if self
            .last
            .insert(server_id, sample.at)
            .is_some_and(|last| last >= sample.at)
        {
            return;
        }
        let at = sample.at - sample.at.rem_euclid(STEP);
        if let Some(open) = self.open.get(&server_id).filter(|open| open.at != at) {
            self.waiting.push((server_id, open.row()));
            self.open.remove(&server_id);
        }
        let open = self.open.entry(server_id).or_insert(Open {
            at,
            samples: 0,
            cpu_sum: 0.0,
            cpu_max: 0.0,
            memory_sum: 0,
            memory_max: 0,
            players: 0,
            storage: None,
        });
        open.samples += 1;
        open.cpu_sum += f64::from(sample.cpu);
        open.cpu_max = open.cpu_max.max(sample.cpu);
        open.memory_sum += sample.memory_mb;
        open.memory_max = open.memory_max.max(sample.memory_mb);
        open.players = open.players.max(u32::try_from(players).unwrap_or(u32::MAX));
        open.storage = storage.or(open.storage);
    }

    /// What has to be written at `now`; nothing most of the times.
    pub fn due(&mut self, now: i64) -> Vec<(i64, Row)> {
        let waiting = &mut self.waiting;
        self.open.retain(|&id, open| {
            let over = open.at + STEP <= now;
            if over {
                waiting.push((id, open.row()));
            }
            !over
        });
        if (0..WRITE_SECONDS).contains(&(now - self.written_at)) {
            return Vec::new();
        }
        self.written_at = now;
        std::mem::take(waiting)
    }

    /// What is not written yet from `after` on, with the row under way.
    fn pending(&self, server_id: i64, after: i64) -> impl Iterator<Item = Row> + '_ {
        self.waiting
            .iter()
            .filter(move |(id, _)| *id == server_id)
            .map(|(_, row)| row.clone())
            .chain(self.open.get(&server_id).map(Open::row))
            .filter(move |row| row.at >= after)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct History {
    /// Whether this is the whole day; otherwise, only what is new.
    pub whole: bool,
    pub rows: Vec<Row>,
}

impl Database {
    /// Writes them in one transaction. Those of a removed server are dropped.
    pub fn record_metrics(&self, rows: &[(i64, Row)]) -> Result<(), CoreError> {
        if rows.is_empty() {
            return Ok(());
        }
        let tx = self.connection.unchecked_transaction()?;
        {
            let mut insert = tx.prepare_cached(
                "INSERT OR REPLACE INTO usage_history
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8
                 WHERE EXISTS (SELECT 1 FROM servers WHERE id = ?1)",
            )?;
            for (server_id, row) in rows {
                insert.execute(params![
                    server_id,
                    row.at,
                    row.cpu,
                    row.cpu_max,
                    row.memory,
                    row.memory_max,
                    row.players,
                    row.storage.map(|mb| i64::try_from(mb).unwrap_or(i64::MAX)),
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn prune_metrics(&self, now: i64) -> Result<(), CoreError> {
        self.connection.execute(
            "DELETE FROM usage_history WHERE at < ?1",
            params![now - KEEP_SECONDS - 60],
        )?;
        Ok(())
    }

    /// The last day, or what there is from the row at `after` on, that one
    /// included because it may have been under way.
    pub fn metrics_history(
        &self,
        recorder: &Recorder,
        server_id: i64,
        after: Option<i64>,
        now: i64,
    ) -> Result<History, CoreError> {
        let minute = |at: i64| at - at.rem_euclid(60);
        let fine = minute(now - FINE_SECONDS);
        // After a long time without asking it is simpler to begin again.
        let after = after.filter(|&after| after >= fine && after <= now);
        let from = after.unwrap_or(minute(now - KEEP_SECONDS));
        let mut statement = self.connection.prepare_cached(
            "SELECT CASE WHEN at < ?3 THEN at - at % 60 ELSE at END AS slot, count(*),
                    AVG(cpu_avg), MAX(cpu_max), AVG(memory_avg), MAX(memory_max),
                    MAX(players), MAX(storage_mb)
             FROM usage_history WHERE server_id = ?1 AND at >= ?2
             GROUP BY slot ORDER BY slot",
        )?;
        let found = statement.query_map(params![server_id, from, fine], |row| {
            Ok(Row {
                at: row.get(0)?,
                seconds: row.get::<_, i64>(1)? * STEP,
                cpu: row.get(2)?,
                cpu_max: row.get(3)?,
                memory: row.get(4)?,
                memory_max: row.get(5)?,
                players: row.get(6)?,
                storage: row
                    .get::<_, Option<i64>>(7)?
                    .and_then(|mb| u64::try_from(mb).ok()),
            })
        })?;
        let mut rows = found.collect::<Result<Vec<Row>, _>>()?;
        rows.extend(recorder.pending(server_id, from));
        for row in &mut rows {
            // More digits only make the message longer.
            for value in [&mut row.cpu, &mut row.cpu_max, &mut row.memory] {
                *value = (*value * 10.0).round() / 10.0;
            }
        }
        Ok(History {
            whole: after.is_none(),
            rows,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NewServer;

    fn database() -> (tempfile::TempDir, Database, i64) {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(
            &dir.path().join("fogat.db"),
            dir.path().to_string_lossy().into_owned(),
        )
        .unwrap();
        let id = db
            .create_server(&NewServer {
                name: "A".into(),
                kind: "Paper".into(),
                version: "1.21.4".into(),
                ram_mb: 2048,
                variant: None,
            })
            .unwrap()
            .id;
        (dir, db, id)
    }

    fn row(at: i64, cpu: f64) -> Row {
        Row {
            at,
            seconds: STEP,
            cpu,
            cpu_max: cpu + 10.0,
            memory: 1000.0,
            memory_max: 1200.0,
            players: 2,
            storage: None,
        }
    }

    fn sample(at: i64, cpu: f32, memory_mb: u64) -> UsageSample {
        UsageSample { at, cpu, memory_mb }
    }

    #[test]
    fn a_row_is_the_average_and_peak_of_its_samples() {
        let mut recorder = Recorder::default();
        recorder.add(1, &sample(1000, 10.0, 100), 1, None);
        recorder.add(1, &sample(1002, 30.0, 300), 3, Some(7));
        recorder.add(1, &sample(1002, 90.0, 900), 9, None);
        assert!(recorder.due(1005).is_empty(), "still under way");
        recorder.add(1, &sample(1011, 50.0, 500), 0, None);
        let done = recorder.due(1065);
        assert_eq!(done.len(), 2, "also the one that stopped");
        let first = &done[0].1;
        assert_eq!((first.at, first.cpu, first.cpu_max), (1000, 20.0, 30.0));
        assert_eq!(
            (first.memory, first.memory_max, first.players, first.storage),
            (200.0, 300.0, 3, Some(7))
        );
        recorder.add(1, &sample(1011, 50.0, 500), 0, None);
        assert!(recorder.due(5000).is_empty(), "that sample was counted");
    }

    #[test]
    fn writes_once_a_minute() {
        let mut recorder = Recorder::default();
        assert!(recorder.due(6000).is_empty());
        recorder.add(1, &sample(6001, 1.0, 1), 0, None);
        assert!(recorder.due(6030).is_empty(), "waits");
        assert_eq!(recorder.pending(1, 0).count(), 1, "but it is known");
        assert_eq!(recorder.due(6060).len(), 1);
        assert_eq!(recorder.pending(1, 0).count(), 0);
    }

    #[test]
    fn gives_the_day_once_and_then_what_is_new() {
        let (_dir, db, id) = database();
        let now = 3_000_000;
        let (old, recent) = (2_990_040, now - 20);
        db.record_metrics(&[
            (id, row(now - KEEP_SECONDS - 600, 99.0)),
            (id, row(old, 10.0)),
            (id, row(old + 10, 30.0)),
            (id, row(recent - 10, 40.0)),
            (id, row(recent, 50.0)),
            (id + 1, row(recent, 99.0)),
        ])
        .unwrap();
        let mut recorder = Recorder::default();
        recorder.add(id, &sample(now - 9, 60.0, 5), 0, None);
        let day = db.metrics_history(&recorder, id, None, now).unwrap();
        assert!(day.whole);
        let places: Vec<_> = day
            .rows
            .iter()
            .map(|r| (r.at, r.seconds, r.cpu, r.cpu_max))
            .collect();
        assert_eq!(
            places,
            [
                (old, 20, 20.0, 40.0),
                (recent - 10, 10, 40.0, 50.0),
                (recent, 10, 50.0, 60.0),
                (now - 10, 10, 60.0, 60.0),
            ]
        );
        recorder.add(id, &sample(now - 7, 80.0, 5), 0, None);
        let news = db
            .metrics_history(&recorder, id, Some(now - 10), now)
            .unwrap();
        assert!(!news.whole);
        assert_eq!(news.rows.len(), 1);
        assert_eq!(news.rows[0].cpu, 70.0, "the one under way, up to date");
        let late = db.metrics_history(&recorder, id, Some(old), now).unwrap();
        assert!(late.whole, "too long ago");
    }

    #[test]
    fn keeps_one_day_and_forgets_removed_servers() {
        let (_dir, db, id) = database();
        let now = 10_000_000;
        db.record_metrics(&[
            (id, row(now - KEEP_SECONDS - 120, 1.0)),
            (id, row(now - 60, 2.0)),
        ])
        .unwrap();
        db.prune_metrics(now).unwrap();
        let count = || -> i64 {
            db.connection
                .query_row("SELECT COUNT(*) FROM usage_history", [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(count(), 1);
        db.delete_server(id).unwrap();
        assert_eq!(count(), 0);
        db.record_metrics(&[(id, row(now, 3.0))]).unwrap();
        assert_eq!(count(), 0, "written after it was removed");
    }
}
