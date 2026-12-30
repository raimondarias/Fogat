//! Other people who may use some of the servers. What each one may do is only
//! decided by what is written here.

use crate::{CoreError, Database};
use rusqlite::params;
use serde::Serialize;

pub(crate) const TABLES: &str = "CREATE TABLE IF NOT EXISTS guests (
        server_id INTEGER NOT NULL,
        person TEXT NOT NULL,
        name TEXT,
        may TEXT NOT NULL,
        until INTEGER,
        created INTEGER NOT NULL,
        PRIMARY KEY (server_id, person)
    );
    CREATE TABLE IF NOT EXISTS guest_devices (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        person TEXT NOT NULL,
        name TEXT NOT NULL,
        label TEXT NOT NULL,
        public_key TEXT NOT NULL UNIQUE,
        created INTEGER NOT NULL,
        last_seen INTEGER
    );
    CREATE TABLE IF NOT EXISTS guest_log (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        server_id INTEGER NOT NULL,
        at INTEGER NOT NULL,
        name TEXT NOT NULL,
        action TEXT NOT NULL,
        detail TEXT NOT NULL,
        ok INTEGER NOT NULL
    );";

/// Actions kept in the list. The oldest ones go away.
const LOG_ROWS: i64 = 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestRow {
    pub server: i64,
    /// Their Discord id.
    pub person: String,
    /// Known once they answer.
    pub name: Option<String>,
    pub may: Vec<String>,
    /// Seconds since 1970, like the next one.
    pub until: Option<i64>,
    pub created: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestDeviceRow {
    pub id: i64,
    pub person: String,
    pub name: String,
    /// What the browser calls itself.
    pub label: String,
    #[serde(skip)]
    pub public_key: String,
    pub created: i64,
    pub last_seen: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestDeed {
    pub at: i64,
    pub name: String,
    pub action: String,
    pub detail: String,
    pub ok: bool,
}

/// Devices of people who can no longer use anything.
const ORPHANS: &str = "DELETE FROM guest_devices WHERE person NOT IN (SELECT person FROM guests)";

impl Database {
    pub fn guests(&self) -> Result<Vec<GuestRow>, CoreError> {
        let mut stmt = self.connection.prepare(
            "SELECT server_id, person, name, may, until, created FROM guests
             ORDER BY created, person",
        )?;
        let rows = stmt.query_map([], |row| {
            let may: String = row.get(3)?;
            Ok(GuestRow {
                server: row.get(0)?,
                person: row.get(1)?,
                name: row.get(2)?,
                may: may
                    .split(',')
                    .filter(|m| !m.is_empty())
                    .map(String::from)
                    .collect(),
                until: row.get(4)?,
                created: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn save_guest(
        &self,
        server: i64,
        person: &str,
        may: &[&str],
        until: Option<i64>,
        now: i64,
    ) -> Result<(), CoreError> {
        self.connection.execute(
            "INSERT INTO guests (server_id, person, may, until, created) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (server_id, person) DO UPDATE SET may = excluded.may, until = excluded.until",
            params![server, person, may.join(","), until, now],
        )?;
        Ok(())
    }

    pub fn name_guest(&self, person: &str, name: &str) -> Result<(), CoreError> {
        self.connection.execute(
            "UPDATE guests SET name = ?2 WHERE person = ?1",
            params![person, name],
        )?;
        Ok(())
    }

    pub fn remove_guest(&self, server: i64, person: &str) -> Result<(), CoreError> {
        let tx = self.connection.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM guests WHERE server_id = ?1 AND person = ?2",
            params![server, person],
        )?;
        tx.execute(ORPHANS, [])?;
        Ok(tx.commit()?)
    }

    pub fn guest_devices(&self) -> Result<Vec<GuestDeviceRow>, CoreError> {
        let mut stmt = self.connection.prepare(
            "SELECT id, person, name, label, public_key, created, last_seen
             FROM guest_devices ORDER BY id",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(GuestDeviceRow {
                id: row.get(0)?,
                person: row.get(1)?,
                name: row.get(2)?,
                label: row.get(3)?,
                public_key: row.get(4)?,
                created: row.get(5)?,
                last_seen: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Accepts a device. A key never changes hands.
    pub fn add_guest_device(
        &self,
        person: &str,
        name: &str,
        label: &str,
        public_key: &str,
        now: i64,
    ) -> Result<GuestDeviceRow, CoreError> {
        self.connection.execute(
            "INSERT INTO guest_devices (person, name, label, public_key, created)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![person, name, label, public_key, now],
        )?;
        let id = self.connection.last_insert_rowid();
        self.name_guest(person, name)?;
        let all = self.guest_devices()?;
        all.into_iter()
            .find(|d| d.id == id)
            .ok_or_else(|| CoreError::message("That device is no longer in the list.".to_string()))
    }

    pub fn remove_guest_device(&self, id: i64) -> Result<(), CoreError> {
        self.connection
            .execute("DELETE FROM guest_devices WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn log_guest(&self, server: i64, deed: &GuestDeed) -> Result<(), CoreError> {
        self.connection.execute(
            "INSERT INTO guest_log (server_id, at, name, action, detail, ok)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                server,
                deed.at,
                deed.name,
                deed.action,
                deed.detail,
                deed.ok
            ],
        )?;
        self.connection.execute(
            "DELETE FROM guest_log WHERE id <= (SELECT MAX(id) FROM guest_log) - ?1",
            params![LOG_ROWS],
        )?;
        Ok(())
    }

    /// The newest first.
    pub fn guest_deeds(&self, server: i64, most: u32) -> Result<Vec<GuestDeed>, CoreError> {
        let mut stmt = self.connection.prepare(
            "SELECT at, name, action, detail, ok FROM guest_log
             WHERE server_id = ?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![server, most], |row| {
            Ok(GuestDeed {
                at: row.get(0)?,
                name: row.get(1)?,
                action: row.get(2)?,
                detail: row.get(3)?,
                ok: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn set_guest_seen(&self, id: i64, now: i64) -> Result<(), CoreError> {
        self.connection.execute(
            "UPDATE guest_devices SET last_seen = ?2 WHERE id = ?1",
            params![id, now],
        )?;
        Ok(())
    }
}

/// With the server they were for.
pub(crate) fn forget_server(tx: &rusqlite::Transaction<'_>, id: i64) -> rusqlite::Result<()> {
    tx.execute("DELETE FROM guests WHERE server_id = ?1", params![id])?;
    tx.execute("DELETE FROM guest_log WHERE server_id = ?1", params![id])?;
    tx.execute(ORPHANS, [])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_go_with_the_last_server_of_their_person() {
        let dir = std::env::temp_dir().join(format!("fogat-guests-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Database::open(&dir.join("db.sqlite"), String::new()).unwrap();
        db.save_guest(1, "ana", &["power", "console"], None, 5)
            .unwrap();
        db.save_guest(2, "ana", &[], Some(9), 6).unwrap();
        db.save_guest(1, "ana", &["power"], None, 7).unwrap();
        db.add_guest_device("ana", "Ana", "Firefox", "key", 8)
            .unwrap();
        assert!(db.add_guest_device("leo", "Leo", "x", "key", 8).is_err());
        let all = db.guests().unwrap();
        assert_eq!(
            (all.len(), all[0].may.as_slice()),
            (2, &["power".to_string()][..])
        );
        assert_eq!(
            (all[1].until, all[1].name.as_deref()),
            (Some(9), Some("Ana"))
        );
        assert!(all[1].may.is_empty());
        let mut deed = GuestDeed {
            at: 1,
            name: "Ana".into(),
            action: "start".into(),
            detail: String::new(),
            ok: true,
        };
        db.log_guest(1, &deed).unwrap();
        deed.at = 2;
        db.log_guest(1, &deed).unwrap();
        assert_eq!(db.guest_deeds(1, 1).unwrap(), [deed]);
        assert!(db.guest_deeds(2, 9).unwrap().is_empty());
        db.remove_guest(1, "ana").unwrap();
        assert_eq!(db.guest_devices().unwrap().len(), 1);
        db.delete_server(2).unwrap();
        assert!(db.guests().unwrap().is_empty() && db.guest_devices().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
