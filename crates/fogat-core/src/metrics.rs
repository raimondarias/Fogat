//! What each server used, minute by minute, for the last thirty days. A minute
//! without a row is one in which it was off or Fogat was closed.

use crate::usage::UsageSample;
use crate::{CoreError, Database};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub(crate) const TABLES: &str = "CREATE TABLE IF NOT EXISTS metrics (
    server_id INTEGER NOT NULL,
    at INTEGER NOT NULL,
    cpu_avg REAL NOT NULL,
    cpu_max REAL NOT NULL,
    memory_avg REAL NOT NULL,
    memory_max INTEGER NOT NULL,
    players INTEGER NOT NULL,
    storage_mb INTEGER,
    PRIMARY KEY (server_id, at)
) WITHOUT ROWID;";

const KEEP_SECONDS: i64 = 30 * 24 * 3600;
/// Most stretches a chart is given.
const MAX_POINTS: i64 = 300;

/// One minute of one server.
#[derive(Debug, Clone, PartialEq)]
pub struct MetricRow {
    pub server_id: i64,
    /// Start of the minute, in seconds since 1970.
    pub at: i64,
    pub cpu_avg: f64,
    pub cpu_max: f64,
    pub memory_avg: f64,
    pub memory_max: u64,
    pub players: u32,
    pub storage_mb: Option<u64>,
}

struct Open {
    at: i64,
    last: i64,
    samples: u32,
    cpu_sum: f64,
    cpu_max: f32,
    memory_sum: u64,
    memory_max: u64,
    players: u32,
}

impl Open {
    fn row(&self, server_id: i64) -> MetricRow {
        let samples = f64::from(self.samples.max(1));
        MetricRow {
            server_id,
            at: self.at,
            cpu_avg: self.cpu_sum / samples,
            cpu_max: f64::from(self.cpu_max),
            memory_avg: self.memory_sum as f64 / samples,
            memory_max: self.memory_max,
            players: self.players,
            storage_mb: None,
        }
    }
}

/// Gathers the samples of the minute under way.
#[derive(Default)]
pub struct Minutes {
    open: HashMap<i64, Open>,
    done: Vec<MetricRow>,
}

impl Minutes {
    /// A sample already counted is ignored.
    pub fn add(&mut self, server_id: i64, sample: &UsageSample, players: usize) {
        let at = sample.at - sample.at.rem_euclid(60);
        if let Some(open) = self.open.get(&server_id) {
            if sample.at <= open.last {
                return;
            }
            if open.at != at {
                self.done.push(open.row(server_id));
                self.open.remove(&server_id);
            }
        }
        let open = self.open.entry(server_id).or_insert(Open {
            at,
            last: sample.at,
            samples: 0,
            cpu_sum: 0.0,
            cpu_max: 0.0,
            memory_sum: 0,
            memory_max: 0,
            players: 0,
        });
        open.last = sample.at;
        open.samples += 1;
        open.cpu_sum += f64::from(sample.cpu);
        open.cpu_max = open.cpu_max.max(sample.cpu);
        open.memory_sum += sample.memory_mb;
        open.memory_max = open.memory_max.max(sample.memory_mb);
        open.players = open.players.max(u32::try_from(players).unwrap_or(u32::MAX));
    }

    /// The minutes that are over at `now`, to be written together.
    pub fn finished(&mut self, now: i64) -> Vec<MetricRow> {
        let current = now - now.rem_euclid(60);
        let done = &mut self.done;
        self.open.retain(|&id, open| {
            let over = open.at < current;
            if over {
                done.push(open.row(id));
            }
            !over
        });
        std::mem::take(done)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Range {
    #[serde(rename = "1h")]
    Hour,
    #[serde(rename = "24h")]
    Day,
    #[serde(rename = "7d")]
    Week,
    #[serde(rename = "30d")]
    Month,
}

impl Range {
    fn seconds(self) -> i64 {
        match self {
            Range::Hour => 3600,
            Range::Day => 24 * 3600,
            Range::Week => 7 * 24 * 3600,
            Range::Month => KEEP_SECONDS,
        }
    }

    /// Whole minutes, so that there are at most `MAX_POINTS` stretches.
    fn stretch(self) -> i64 {
        let minutes = (self.seconds() + MAX_POINTS * 60 - 1) / (MAX_POINTS * 60);
        minutes.max(1) * 60
    }
}

/// Average and peak of a measure over a stretch of time.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize)]
pub struct Measure {
    pub avg: f64,
    pub max: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Values {
    /// Minutes with data, which is how long the server was on.
    pub minutes: i64,
    pub cpu: Measure,
    pub memory: Measure,
    pub players: Measure,
    pub storage: Option<Measure>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    pub at: i64,
    #[serde(flatten)]
    pub values: Values,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct History {
    pub from: i64,
    pub to: i64,
    /// Seconds each point covers. A missing point is a gap.
    pub stretch: i64,
    pub points: Vec<Point>,
    /// `None` without any data in the period.
    pub summary: Option<Values>,
}

/// Adds up the stretches, weighing each by its minutes.
#[derive(Default)]
struct Total {
    minutes: i64,
    stored: i64,
    cpu: Measure,
    memory: Measure,
    players: Measure,
    storage: Measure,
}

impl Total {
    /// `avg` holds the sum until the end.
    fn add(total: &mut Measure, part: Measure, minutes: i64) {
        total.avg += part.avg * minutes as f64;
        total.max = total.max.max(part.max);
    }

    fn include(&mut self, values: &Values, stored: i64) {
        self.minutes += values.minutes;
        Self::add(&mut self.cpu, values.cpu, values.minutes);
        Self::add(&mut self.memory, values.memory, values.minutes);
        Self::add(&mut self.players, values.players, values.minutes);
        if let Some(storage) = values.storage {
            self.stored += stored;
            Self::add(&mut self.storage, storage, stored);
        }
    }

    fn values(self) -> Option<Values> {
        let mean = |measure: Measure, minutes: i64| Measure {
            avg: measure.avg / minutes as f64,
            max: measure.max,
        };
        (self.minutes > 0).then(|| Values {
            minutes: self.minutes,
            cpu: mean(self.cpu, self.minutes),
            memory: mean(self.memory, self.minutes),
            players: mean(self.players, self.minutes),
            storage: (self.stored > 0).then(|| mean(self.storage, self.stored)),
        })
    }
}

/// A row of the grouped query, and how many of its minutes know the storage.
fn stretch_of(row: &rusqlite::Row<'_>) -> rusqlite::Result<(Values, i64)> {
    let measure = |column: usize| -> rusqlite::Result<Measure> {
        Ok(Measure {
            avg: row.get(column)?,
            max: row.get(column + 1)?,
        })
    };
    let storage_avg: Option<f64> = row.get(8)?;
    let storage_max: Option<f64> = row.get(9)?;
    let values = Values {
        minutes: row.get(1)?,
        cpu: measure(2)?,
        memory: measure(4)?,
        players: measure(6)?,
        storage: storage_avg
            .zip(storage_max)
            .map(|(avg, max)| Measure { avg, max }),
    };
    Ok((values, row.get(10)?))
}

impl Database {
    /// Writes them in one transaction. Those of a removed server are dropped.
    pub fn record_metrics(&self, rows: &[MetricRow]) -> Result<(), CoreError> {
        if rows.is_empty() {
            return Ok(());
        }
        let tx = self.connection.unchecked_transaction()?;
        {
            let mut insert = tx.prepare_cached(
                "INSERT OR REPLACE INTO metrics
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8
                 WHERE EXISTS (SELECT 1 FROM servers WHERE id = ?1)",
            )?;
            for row in rows {
                insert.execute(params![
                    row.server_id,
                    row.at,
                    row.cpu_avg,
                    row.cpu_max,
                    row.memory_avg,
                    i64::try_from(row.memory_max).unwrap_or(i64::MAX),
                    row.players,
                    row.storage_mb
                        .map(|mb| i64::try_from(mb).unwrap_or(i64::MAX)),
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn prune_metrics(&self, now: i64) -> Result<(), CoreError> {
        self.connection.execute(
            "DELETE FROM metrics WHERE at < ?1",
            params![now - KEEP_SECONDS],
        )?;
        Ok(())
    }

    pub fn metrics_history(
        &self,
        server_id: i64,
        range: Range,
        now: i64,
    ) -> Result<History, CoreError> {
        let stretch = range.stretch();
        // Aligned, so that the stretches stay the same from one look to the next.
        let to = (now.div_euclid(stretch) + 1) * stretch;
        let count = (range.seconds() + stretch - 1) / stretch;
        let from = to - count * stretch;
        let mut statement = self.connection.prepare_cached(
            "SELECT (at - ?2) / ?4 AS slot, count(*), AVG(cpu_avg), MAX(cpu_max),
                    AVG(memory_avg), MAX(memory_max), AVG(players), MAX(players),
                    AVG(storage_mb), MAX(storage_mb), count(storage_mb)
             FROM metrics WHERE server_id = ?1 AND at >= ?2 AND at < ?3
             GROUP BY slot ORDER BY slot",
        )?;
        let mut rows = statement.query(params![server_id, from, to, stretch])?;
        let mut points = Vec::new();
        let mut total = Total::default();
        while let Some(row) = rows.next()? {
            let slot: i64 = row.get(0)?;
            let (values, stored) = stretch_of(row)?;
            total.include(&values, stored);
            points.push(Point {
                at: from + slot * stretch,
                values,
            });
        }
        let summary = total.values();
        Ok(History {
            from,
            to,
            stretch,
            points,
            summary,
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
            })
            .unwrap()
            .id;
        (dir, db, id)
    }

    fn row(server_id: i64, at: i64, cpu: f64) -> MetricRow {
        MetricRow {
            server_id,
            at,
            cpu_avg: cpu,
            cpu_max: cpu + 10.0,
            memory_avg: 1000.0,
            memory_max: 1200,
            players: 2,
            storage_mb: None,
        }
    }

    #[test]
    fn a_minute_is_the_average_and_peak_of_its_samples() {
        let mut minutes = Minutes::default();
        let sample = |at, cpu, memory_mb| UsageSample { at, cpu, memory_mb };
        minutes.add(1, &sample(120, 10.0, 100), 1);
        minutes.add(1, &sample(122, 30.0, 300), 3);
        minutes.add(1, &sample(122, 90.0, 900), 9);
        assert!(minutes.finished(150).is_empty(), "still under way");
        minutes.add(1, &sample(181, 50.0, 500), 0);
        let done = minutes.finished(181);
        assert_eq!(done.len(), 1);
        assert_eq!(
            (done[0].at, done[0].cpu_avg, done[0].cpu_max),
            (120, 20.0, 30.0)
        );
        assert_eq!(
            (done[0].memory_avg, done[0].memory_max, done[0].players),
            (200.0, 300, 3)
        );
        assert_eq!(minutes.finished(240)[0].at, 180, "one that stopped");
        assert!(minutes.finished(600).is_empty());
    }

    #[test]
    fn stretches_are_whole_minutes_and_at_most_three_hundred() {
        for (range, stretch) in [
            (Range::Hour, 60),
            (Range::Day, 300),
            (Range::Week, 2040),
            (Range::Month, 8640),
        ] {
            assert_eq!(range.stretch(), stretch);
            assert!(range.seconds() / stretch <= MAX_POINTS);
        }
    }

    #[test]
    fn groups_by_stretch_and_leaves_the_gaps() {
        let (_dir, db, id) = database();
        let now = 3_000_000;
        db.record_metrics(&[
            row(id, 2_999_100, 10.0),
            row(id, 2_999_160, 30.0),
            row(id, 2_999_880, 50.0),
            row(id, 2_000_000, 90.0),
            row(id + 1, 2_999_100, 99.0),
        ])
        .unwrap();
        let day = db.metrics_history(id, Range::Day, now).unwrap();
        assert_eq!(day.points.len(), 2, "nothing in between");
        assert_eq!(
            day.points[0].values.cpu,
            Measure {
                avg: 20.0,
                max: 40.0
            }
        );
        assert_eq!(day.points[0].values.minutes, 2);
        assert!(day.points[1].at - day.points[0].at > day.stretch);
        let summary = day.summary.unwrap();
        assert_eq!(
            (summary.minutes, summary.cpu.avg, summary.cpu.max),
            (3, 30.0, 60.0)
        );
        assert_eq!(summary.storage, None);
        let empty = db.metrics_history(id + 5, Range::Month, now).unwrap();
        assert!(empty.points.is_empty() && empty.summary.is_none());
    }

    #[test]
    fn keeps_thirty_days_and_forgets_removed_servers() {
        let (_dir, db, id) = database();
        let now = 10_000_000;
        db.record_metrics(&[
            row(id, now - KEEP_SECONDS - 60, 1.0),
            row(id, now - 60, 2.0),
        ])
        .unwrap();
        db.prune_metrics(now).unwrap();
        let count = || -> i64 {
            db.connection
                .query_row("SELECT COUNT(*) FROM metrics", [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(count(), 1);
        db.delete_server(id).unwrap();
        assert_eq!(count(), 0);
        db.record_metrics(&[row(id, now, 3.0)]).unwrap();
        assert_eq!(count(), 0, "written after it was removed");
    }

    #[test]
    fn thirty_days_of_minutes_are_quick() {
        let (_dir, db, id) = database();
        let now = 10_000_020;
        let rows: Vec<MetricRow> = (0..43_200).map(|i| row(id, now - i * 60, 5.0)).collect();
        db.record_metrics(&rows).unwrap();
        let start = std::time::Instant::now();
        let month = db.metrics_history(id, Range::Month, now).unwrap();
        let took = start.elapsed();
        eprintln!("30 days of minutes: {took:?}");
        assert!(month.points.len() <= 300);
        assert!(took.as_millis() < 500, "{took:?}");
    }
}
