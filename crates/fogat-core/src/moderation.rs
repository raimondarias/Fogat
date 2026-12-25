//! What has been done to each player from Fogat, and the bans that end by
//! themselves: Minecraft's console cannot give them an end.

use crate::{own, players, CoreError};
use chrono::DateTime;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use std::sync::Mutex;

const FILE: &str = "moderation.json";
/// The end of a ban whose time was over, as an action.
pub const EXPIRED: &str = "expired";
const KEPT: usize = 500;
/// Between Fogat's clock and what Minecraft writes in its list.
const SAME_BAN: i64 = 120;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deed {
    /// Seconds since 1970, as is `until`.
    pub at: i64,
    pub player: String,
    /// `ban`, `pardon`, `kick`, `op`…
    pub action: String,
    /// The reason, the message, the mode…
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<i64>,
    /// The phone it was done from. Nothing: this PC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

fn one_at_a_time() -> Result<std::sync::MutexGuard<'static, ()>, CoreError> {
    static WRITING: Mutex<()> = Mutex::new(());
    WRITING
        .lock()
        .map_err(|_| CoreError::message("Data is locked; try again.".to_string()))
}

/// The newest first.
pub fn history(server_dir: &Path) -> Vec<Deed> {
    let mut all = read(server_dir);
    all.reverse();
    all
}

fn read(server_dir: &Path) -> Vec<Deed> {
    std::fs::read(server_dir.join(own::DIR).join(FILE))
        .ok()
        .and_then(|json| serde_json::from_slice(&json).ok())
        .unwrap_or_default()
}

pub fn note(server_dir: &Path, deed: Deed) -> Result<(), CoreError> {
    let _one = one_at_a_time()?;
    let mut all = read(server_dir);
    all.push(deed);
    if all.len() > KEPT {
        // A ban that has not ended is needed to end it.
        let extra = all.len() - KEPT;
        let waiting: Vec<Deed> = pending(&all).into_iter().cloned().collect();
        let mut index = 0;
        all.retain(|deed| {
            index += 1;
            index > extra || waiting.contains(deed)
        });
    }
    let failed =
        |err: std::io::Error| CoreError::message(format!("Could not save the history: {err}"));
    let json = serde_json::to_vec_pretty(&all).map_err(|err| failed(err.into()))?;
    let path = own::dir(server_dir).map_err(failed)?.join(FILE);
    let temp = path.with_extension("part");
    std::fs::write(&temp, json)
        .and_then(|()| std::fs::rename(&temp, &path))
        .map_err(failed)
}

/// Bans with an end that are the last thing said about their player.
fn pending(all: &[Deed]) -> Vec<&Deed> {
    let about_bans = |deed: &&Deed| matches!(deed.action.as_str(), "ban" | "pardon" | EXPIRED);
    all.iter()
        .enumerate()
        .filter(|(_, deed)| deed.action == "ban" && deed.until.is_some())
        .filter(|(index, deed)| {
            !all[index + 1..]
                .iter()
                .filter(about_bans)
                .any(|later| later.player.eq_ignore_ascii_case(&deed.player))
        })
        .map(|(_, deed)| deed)
        .collect()
}

/// Bans in force with an end: who, and until when.
pub fn temporary(server_dir: &Path) -> Vec<Deed> {
    pending(&read(server_dir)).into_iter().cloned().collect()
}

/// What to do with a ban whose time is over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// It is still on the list.
    Lift(String),
    /// Someone lifted it, or banned them again, without Fogat: only noted.
    Forget(String),
}

pub fn ended(server_dir: &Path, now: i64) -> Vec<Ended> {
    let all = read(server_dir);
    let over: Vec<&Deed> = pending(&all)
        .into_iter()
        .filter(|deed| deed.until.is_some_and(|until| until <= now))
        .collect();
    if over.is_empty() {
        return Vec::new();
    }
    // Not readable right now (Minecraft is writing it): the next round.
    let Some(listed) = banned(server_dir) else {
        return Vec::new();
    };
    over.into_iter()
        .map(|deed| {
            let same = listed.iter().any(|(name, created)| {
                name.eq_ignore_ascii_case(&deed.player)
                    && created.is_none_or(|created| created <= deed.at + SAME_BAN)
            });
            if same {
                Ended::Lift(deed.player.clone())
            } else {
                Ended::Forget(deed.player.clone())
            }
        })
        .collect()
}

/// Who is on Minecraft's list, and since when.
fn banned(server_dir: &Path) -> Option<Vec<(String, Option<i64>)>> {
    let path = server_dir.join(players::PlayerList::BannedPlayers.archive_file());
    if !path.exists() {
        return Some(Vec::new());
    }
    let list: Vec<Value> = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let entries = list.iter().filter_map(|entry| {
        let created = entry
            .get("created")
            .and_then(Value::as_str)
            .and_then(|text| DateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S %z").ok())
            .map(|date| date.timestamp());
        Some((entry.get("name")?.as_str()?.to_string(), created))
    });
    Some(entries.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deed(player: &str, action: &str, at: i64, until: Option<i64>) -> Deed {
        Deed {
            at,
            player: player.to_string(),
            action: action.to_string(),
            detail: String::new(),
            until,
            by: None,
        }
    }

    fn list(dir: &Path, entries: &[(&str, i64)]) {
        let json: Vec<Value> = entries
            .iter()
            .map(|(name, at)| {
                let created = DateTime::from_timestamp(*at, 0).unwrap();
                serde_json::json!({ "name": name, "created": created.format("%Y-%m-%d %H:%M:%S %z").to_string() })
            })
            .collect();
        std::fs::write(
            dir.join("banned-players.json"),
            serde_json::to_string(&json).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn a_ban_is_lifted_when_its_time_is_over() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        note(dir, deed("Alex", "ban", 1000, Some(2000))).unwrap();
        list(dir, &[("Alex", 1001)]);
        assert!(ended(dir, 1999).is_empty());
        assert_eq!(ended(dir, 2000), [Ended::Lift("Alex".to_string())]);
        note(dir, deed("Alex", EXPIRED, 2000, None)).unwrap();
        assert!(ended(dir, 3000).is_empty());
    }

    #[test]
    fn a_later_ban_for_good_is_never_lifted() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        note(dir, deed("Alex", "ban", 1000, Some(2000))).unwrap();
        // From the console: Fogat does not know, but its date says it.
        list(dir, &[("Alex", 1500)]);
        assert_eq!(ended(dir, 5000), [Ended::Forget("Alex".to_string())]);
        // From Fogat.
        note(dir, deed("alex", "ban", 1500, None)).unwrap();
        assert!(ended(dir, 5000).is_empty());
    }

    #[test]
    fn a_long_history_does_not_forget_who_is_waiting() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        note(dir, deed("Alex", "ban", 1, Some(9_000_000))).unwrap();
        for at in 0..KEPT as i64 + 20 {
            note(dir, deed("Steve", "kick", 100 + at, None)).unwrap();
        }
        assert_eq!(temporary(dir).len(), 1);
        assert_eq!(history(dir).len(), KEPT + 1);
        assert_eq!(history(dir)[0].at, 100 + KEPT as i64 + 19);
    }
}
