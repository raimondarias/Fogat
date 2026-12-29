//! Tasks a server does by itself: restart every morning, a message every
//! hour... They only run while Fogat is open.

use crate::{message_text, CoreError, Database};
use chrono::{Datelike, Local, Timelike};
use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

/// How late a task can still run if the PC was busy or asleep.
const GRACE_MINUTES: i64 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Restart,
    Start,
    Stop,
    Backup,
    Command,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum When {
    /// `minute` counts from midnight; `days` go from 0 (Monday) to 6.
    Daily {
        minute: i64,
        days: Vec<u32>,
    },
    Every {
        minutes: i64,
    },
}

/// What the person writes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub action: Action,
    pub when: When,
    #[serde(default)]
    pub command: String,
    /// Said in the chat one minute before stopping or restarting.
    #[serde(default)]
    pub warning: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub id: i64,
    pub server_id: i64,
    pub plan: Plan,
    /// When it last ran, or when it was saved if it never did.
    pub since: i64,
    pub last_run: Option<i64>,
    /// Why the last time did not work.
    pub last_error: Option<String>,
}

/// The clock on the wall.
#[derive(Debug, Clone, Copy)]
pub struct Moment {
    pub epoch: i64,
    pub weekday: u32,
    pub minute: i64,
}

impl Moment {
    pub fn now() -> Self {
        let now = Local::now();
        Self {
            epoch: now.timestamp(),
            weekday: now.weekday().num_days_from_monday(),
            minute: i64::from(now.hour() * 60 + now.minute()),
        }
    }
}

impl Plan {
    fn validate(&self) -> Result<(), CoreError> {
        match &self.when {
            When::Daily { minute, days } => {
                if !(0..1440).contains(minute) {
                    return Err(message_text("Enter a valid time."));
                }
                if days.is_empty() || days.iter().any(|day| *day > 6) {
                    return Err(message_text("Choose at least one day."));
                }
            }
            When::Every { minutes } => {
                if !(5..=10_080).contains(minutes) {
                    return Err(message_text(
                        "The interval must be between 5 minutes and 7 days.",
                    ));
                }
            }
        }
        if self.action == Action::Command && self.command.trim().is_empty() {
            return Err(message_text("Enter the command to run."));
        }
        for text in [&self.command, &self.warning] {
            if text.chars().any(char::is_control) || text.chars().count() > 250 {
                return Err(message_text(
                    "Commands and messages must be a single line of up to 250 characters.",
                ));
            }
        }
        Ok(())
    }
}

impl Schedule {
    pub fn is_due(&self, now: Moment) -> bool {
        if !self.plan.enabled {
            return false;
        }
        match &self.plan.when {
            When::Every { minutes } => now.epoch - self.since >= minutes * 60,
            When::Daily { minute, days } => {
                let late = now.minute - minute;
                let planned = now.epoch - now.epoch.rem_euclid(60) - late * 60;
                (0..GRACE_MINUTES).contains(&late)
                    && days.contains(&now.weekday)
                    && self.since < planned
            }
        }
    }
}

const COLUMNS: &str = "id, server_id, plan, since, last_run, last_error";

type RawSchedule = (i64, i64, String, i64, Option<i64>, Option<String>);

fn raw(row: &Row<'_>) -> rusqlite::Result<RawSchedule> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
    ))
}

fn parse((id, server_id, plan, since, last_run, last_error): RawSchedule) -> Option<Schedule> {
    Some(Schedule {
        id,
        server_id,
        plan: serde_json::from_str(&plan).ok()?,
        since,
        last_run,
        last_error,
    })
}

impl Database {
    /// All of them, or only those of one server.
    pub fn schedules(&self, server_id: Option<i64>) -> Result<Vec<Schedule>, CoreError> {
        let mut stmt = self.connection.prepare(&format!(
            "SELECT {COLUMNS} FROM schedules WHERE ?1 IS NULL OR server_id = ?1 ORDER BY id"
        ))?;
        let rows = stmt.query_map(params![server_id], raw)?;
        Ok(rows
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter_map(parse)
            .collect())
    }

    pub fn schedule(&self, id: i64) -> Result<Schedule, CoreError> {
        self.connection
            .prepare(&format!("SELECT {COLUMNS} FROM schedules WHERE id = ?1"))?
            .query_row(params![id], raw)
            .optional()?
            .and_then(parse)
            .ok_or_else(|| message_text("That task no longer exists."))
    }

    /// Creates a task, or changes the one given.
    pub fn save_schedule(
        &self,
        server_id: i64,
        id: Option<i64>,
        plan: &Plan,
        now: i64,
    ) -> Result<(), CoreError> {
        plan.validate()?;
        let text = serde_json::to_string(plan)
            .map_err(|err| message_text(&format!("Could not save the task: {err}")))?;
        let changed = match id {
            Some(id) => self.connection.execute(
                "UPDATE schedules SET plan = ?1, since = ?2, last_error = NULL WHERE id = ?3 AND server_id = ?4",
                params![text, now, id, server_id],
            )?,
            None => self.connection.execute(
                "INSERT INTO schedules (server_id, plan, since) VALUES (?1, ?2, ?3)",
                params![server_id, text, now],
            )?,
        };
        if changed == 0 {
            return Err(message_text("That task no longer exists."));
        }
        Ok(())
    }

    pub fn delete_schedule(&self, id: i64) -> Result<(), CoreError> {
        self.connection
            .execute("DELETE FROM schedules WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Before running, so that a slow task never runs twice.
    pub fn mark_schedule_run(&self, id: i64, now: i64) -> Result<(), CoreError> {
        self.connection.execute(
            "UPDATE schedules SET since = ?1, last_run = ?1, last_error = NULL WHERE id = ?2",
            params![now, id],
        )?;
        Ok(())
    }

    pub fn set_schedule_error(&self, id: i64, error: &str) -> Result<(), CoreError> {
        self.connection.execute(
            "UPDATE schedules SET last_error = ?1 WHERE id = ?2",
            params![error, id],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(when: When) -> Plan {
        Plan {
            action: Action::Restart,
            when,
            command: String::new(),
            warning: String::new(),
            enabled: true,
        }
    }

    fn schedule(when: When, since: i64) -> Schedule {
        Schedule {
            id: 1,
            server_id: 1,
            plan: plan(when),
            since,
            last_run: None,
            last_error: None,
        }
    }

    #[test]
    fn daily_runs_once_on_its_days() {
        let base = 1_800_000_000 / 60 * 60;
        let at = |minute: i64, weekday| Moment {
            epoch: base + minute * 60 + 20,
            weekday,
            minute,
        };
        let when = || When::Daily {
            minute: 300,
            days: vec![0, 2],
        };
        let task = schedule(when(), base);
        assert!(!task.is_due(at(299, 0)));
        assert!(task.is_due(at(300, 0)));
        assert!(task.is_due(at(303, 0)), "the PC was asleep for a moment");
        assert!(!task.is_due(at(306, 0)), "too late: next time");
        assert!(!task.is_due(at(300, 1)), "not on Tuesday");
        let done = schedule(when(), at(300, 0).epoch);
        assert!(!done.is_due(at(301, 0)), "never twice");
        let mut off = schedule(when(), base);
        off.plan.enabled = false;
        assert!(!off.is_due(at(300, 0)));
    }

    #[test]
    fn interval_counts_from_the_last_time() {
        let task = schedule(When::Every { minutes: 30 }, 1000);
        let at = |epoch| Moment {
            epoch,
            weekday: 0,
            minute: 0,
        };
        assert!(!task.is_due(at(1000 + 29 * 60)));
        assert!(task.is_due(at(1000 + 30 * 60)));
    }

    #[test]
    fn stores_changes_and_forgets_with_its_server() {
        let path = std::env::temp_dir().join(format!("fogat-tasks-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let db = Database::open(&path, "/tmp/x".to_string()).unwrap();
        let server = db
            .create_server(&crate::NewServer {
                name: "A".into(),
                kind: "Paper".into(),
                version: "1.21.4".into(),
                ram_mb: 2048,
                variant: None,
            })
            .unwrap();
        let every = plan(When::Every { minutes: 60 });
        db.save_schedule(server.id, None, &every, 10).unwrap();
        let saved = db.schedules(Some(server.id)).unwrap().remove(0);
        assert_eq!((saved.since, &saved.plan), (10, &every));
        db.mark_schedule_run(saved.id, 99).unwrap();
        db.set_schedule_error(saved.id, "x").unwrap();
        let after = db.schedule(saved.id).unwrap();
        assert_eq!(
            (after.last_run, after.last_error.as_deref()),
            (Some(99), Some("x"))
        );

        let mut command = every.clone();
        command.action = Action::Command;
        assert!(db.save_schedule(server.id, None, &command, 1).is_err());
        command.command = "say a\nstop".into();
        assert!(db.save_schedule(server.id, None, &command, 1).is_err());
        assert!(db
            .save_schedule(server.id, None, &plan(When::Every { minutes: 1 }), 1)
            .is_err());

        db.delete_server(server.id).unwrap();
        assert!(db.schedules(None).unwrap().is_empty());
        let _ = std::fs::remove_file(&path);
    }
}
