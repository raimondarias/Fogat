//! The phones allowed to control this PC and what they have done.

use crate::{CoreError, Database};
use rusqlite::{params, Row};
use serde::Serialize;

/// Actions kept in the list. The oldest ones go away.
const LOG_ROWS: i64 = 500;

pub(crate) const TABLES: &str = "CREATE TABLE IF NOT EXISTS remote_devices (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        public_key TEXT NOT NULL UNIQUE,
        role TEXT NOT NULL,
        created INTEGER NOT NULL,
        last_seen INTEGER,
        notices TEXT
    );
    CREATE TABLE IF NOT EXISTS far_devices (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        phone INTEGER NOT NULL UNIQUE,
        room TEXT NOT NULL,
        public_key TEXT NOT NULL,
        created INTEGER NOT NULL,
        last_seen INTEGER
    );
    CREATE TABLE IF NOT EXISTS far_hosts (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        room TEXT NOT NULL UNIQUE,
        public_key TEXT NOT NULL,
        name TEXT NOT NULL
    );
    CREATE TABLE IF NOT EXISTS remote_log (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL,
        device TEXT NOT NULL,
        server TEXT NOT NULL,
        action TEXT NOT NULL,
        detail TEXT NOT NULL,
        ok INTEGER NOT NULL
    );";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Phone {
    pub id: i64,
    pub name: String,
    #[serde(skip)]
    pub public_key: String,
    pub role: String,
    /// Seconds since 1970, like the next one.
    pub created: i64,
    pub last_seen: Option<i64>,
    /// Where its notices go, as the phone gave it.
    #[serde(skip)]
    pub notices: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Deed {
    pub at: i64,
    pub device: String,
    pub server: String,
    pub action: String,
    pub detail: String,
    pub ok: bool,
}

/// A phone that also has servers, and lets this PC handle them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FarDevice {
    pub id: i64,
    /// The one it is paired as.
    pub name: String,
    /// Where it is and its key, as it gave them.
    pub room: String,
    pub public_key: String,
    pub created: i64,
    pub last_seen: Option<i64>,
}

/// The PC of somebody who shares a server with the person of this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FarHost {
    pub id: i64,
    pub room: String,
    pub public_key: String,
    pub name: String,
}

fn phone(row: &Row<'_>) -> rusqlite::Result<Phone> {
    Ok(Phone {
        id: row.get(0)?,
        name: row.get(1)?,
        public_key: row.get(2)?,
        role: row.get(3)?,
        created: row.get(4)?,
        last_seen: row.get(5)?,
        notices: row.get(6)?,
    })
}

impl Database {
    pub fn phones(&self) -> Result<Vec<Phone>, CoreError> {
        let mut stmt = self.connection.prepare(
            "SELECT id, name, public_key, role, created, last_seen, notices
             FROM remote_devices ORDER BY id",
        )?;
        let rows = stmt.query_map([], phone)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Accepts a phone. One that comes back with the same key is not repeated.
    pub fn add_phone(
        &self,
        name: &str,
        public_key: &str,
        role: &str,
        now: i64,
    ) -> Result<Phone, CoreError> {
        self.connection.execute(
            "INSERT INTO remote_devices (name, public_key, role, created) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(public_key) DO UPDATE SET name = excluded.name, role = excluded.role",
            params![name, public_key, role, now],
        )?;
        self.phones()?
            .into_iter()
            .find(|p| p.public_key == public_key)
            .ok_or_else(|| CoreError::message("That phone is no longer in the list.".to_string()))
    }

    pub fn remove_phone(&self, id: i64) -> Result<(), CoreError> {
        self.connection
            .execute("DELETE FROM remote_devices WHERE id = ?1", params![id])?;
        // It works in both directions or in none.
        self.connection
            .execute("DELETE FROM far_devices WHERE phone = ?1", params![id])?;
        Ok(())
    }

    pub fn far_devices(&self) -> Result<Vec<FarDevice>, CoreError> {
        let mut stmt = self.connection.prepare(
            "SELECT f.id, p.name, f.room, f.public_key, f.created, f.last_seen
             FROM far_devices f JOIN remote_devices p ON p.id = f.phone ORDER BY f.id",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(FarDevice {
                id: row.get(0)?,
                name: row.get(1)?,
                room: row.get(2)?,
                public_key: row.get(3)?,
                created: row.get(4)?,
                last_seen: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// One for each phone: the last it gave. It gets another number, so that
    /// whoever followed the one before starts again.
    pub fn add_far_device(
        &self,
        phone: i64,
        room: &str,
        public_key: &str,
        now: i64,
    ) -> Result<(), CoreError> {
        self.connection.execute(
            "INSERT OR REPLACE INTO far_devices (phone, room, public_key, created)
             VALUES (?1, ?2, ?3, ?4)",
            params![phone, room, public_key, now],
        )?;
        Ok(())
    }

    pub fn remove_far_device(&self, id: i64) -> Result<(), CoreError> {
        self.connection
            .execute("DELETE FROM far_devices WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn set_far_seen(&self, id: i64, now: i64) -> Result<(), CoreError> {
        self.connection.execute(
            "UPDATE far_devices SET last_seen = ?2 WHERE id = ?1",
            params![id, now],
        )?;
        Ok(())
    }

    /// The PCs of other people that let this one in.
    pub fn far_hosts(&self) -> Result<Vec<FarHost>, CoreError> {
        let mut stmt = self
            .connection
            .prepare("SELECT id, room, public_key, name FROM far_hosts ORDER BY id")?;
        let rows = stmt.query_map([], |row| {
            Ok(FarHost {
                id: row.get(0)?,
                room: row.get(1)?,
                public_key: row.get(2)?,
                name: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn add_far_host(&self, room: &str, public_key: &str, name: &str) -> Result<(), CoreError> {
        self.connection.execute(
            "INSERT OR REPLACE INTO far_hosts (room, public_key, name) VALUES (?1, ?2, ?3)",
            params![room, public_key, name],
        )?;
        Ok(())
    }

    pub fn remove_far_host(&self, id: i64) -> Result<(), CoreError> {
        self.connection
            .execute("DELETE FROM far_hosts WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Takes away the permission of whoever comes with this key.
    pub fn remove_phone_key(&self, public_key: &str) -> Result<(), CoreError> {
        let of = |p: &Phone| p.public_key == public_key;
        match self.phones()?.into_iter().find(of) {
            Some(phone) => self.remove_phone(phone.id),
            None => Ok(()),
        }
    }

    pub fn set_phone_role(&self, id: i64, role: &str) -> Result<(), CoreError> {
        let changed = self.connection.execute(
            "UPDATE remote_devices SET role = ?2 WHERE id = ?1",
            params![id, role],
        )?;
        if changed == 0 {
            return Err(CoreError::message(
                "That phone is no longer in the list.".to_string(),
            ));
        }
        Ok(())
    }

    /// The name this PC gives it; nobody else sees it.
    pub fn rename_phone(&self, id: i64, name: &str) -> Result<(), CoreError> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
            return Err(CoreError::message("That request is not valid.".to_string()));
        }
        let changed = self.connection.execute(
            "UPDATE remote_devices SET name = ?2 WHERE id = ?1",
            params![id, name],
        )?;
        if changed == 0 {
            return Err(CoreError::message(
                "That phone is no longer in the list.".to_string(),
            ));
        }
        Ok(())
    }

    pub fn set_phone_seen(&self, id: i64, now: i64) -> Result<(), CoreError> {
        self.connection.execute(
            "UPDATE remote_devices SET last_seen = ?2 WHERE id = ?1",
            params![id, now],
        )?;
        Ok(())
    }

    pub fn set_phone_notices(&self, id: i64, to: Option<&str>) -> Result<(), CoreError> {
        self.connection.execute(
            "UPDATE remote_devices SET notices = ?2 WHERE id = ?1",
            params![id, to],
        )?;
        Ok(())
    }

    pub fn log_deed(&self, deed: &Deed) -> Result<(), CoreError> {
        self.connection.execute(
            "INSERT INTO remote_log (at, device, server, action, detail, ok)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                deed.at,
                deed.device,
                deed.server,
                deed.action,
                deed.detail,
                deed.ok
            ],
        )?;
        self.connection.execute(
            "DELETE FROM remote_log WHERE id <= (SELECT MAX(id) FROM remote_log) - ?1",
            params![LOG_ROWS],
        )?;
        Ok(())
    }

    /// The newest first.
    pub fn deeds(&self, most: u32) -> Result<Vec<Deed>, CoreError> {
        let mut stmt = self.connection.prepare(
            "SELECT at, device, server, action, detail, ok
             FROM remote_log ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![most], |row| {
            Ok(Deed {
                at: row.get(0)?,
                device: row.get(1)?,
                server: row.get(2)?,
                action: row.get(3)?,
                detail: row.get(4)?,
                ok: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phones_and_their_actions_are_kept() {
        let path = std::env::temp_dir().join(format!("fogat-phones-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let db = Database::open(&path, "/srv".into()).unwrap();
        let one = db.add_phone("Uno", "k1", "view", 5).unwrap();
        let two = db.add_phone("Dos", "k2", "admin", 6).unwrap();
        // Pairing again does not repeat it.
        assert_eq!(
            db.add_phone("Uno bis", "k1", "admin", 9).unwrap().id,
            one.id
        );
        db.set_phone_seen(one.id, 10).unwrap();
        db.set_phone_notices(one.id, Some("x")).unwrap();
        db.set_phone_role(one.id, "moderate").unwrap();
        db.add_far_device(one.id, "r", "f1", 7).unwrap();
        db.add_far_device(two.id, "s", "f2", 7).unwrap();
        db.add_far_device(one.id, "r2", "f3", 8).unwrap();
        let far = db.far_devices().unwrap();
        assert_eq!(far.len(), 2);
        let first = far.iter().find(|f| f.name == "Uno bis").unwrap();
        assert_eq!((first.room.as_str(), first.last_seen), ("r2", None));
        db.set_far_seen(first.id, 9).unwrap();
        // Whoever is taken away is so in both directions.
        db.remove_phone(two.id).unwrap();
        let far = db.far_devices().unwrap();
        assert_eq!((far.len(), far[0].last_seen), (1, Some(9)));
        db.remove_far_device(far[0].id).unwrap();
        assert!(db.far_devices().unwrap().is_empty());
        db.add_far_host("h", "f4", "Ana").unwrap();
        db.add_far_host("h", "f5", "Ana bis").unwrap();
        let hosts = db.far_hosts().unwrap();
        assert_eq!((hosts.len(), hosts[0].name.as_str()), (1, "Ana bis"));
        db.remove_far_host(hosts[0].id).unwrap();
        assert!(db.far_hosts().unwrap().is_empty());
        db.rename_phone(one.id, "  El mío ").unwrap();
        assert_eq!(db.phones().unwrap()[0].name, "El mío");
        assert!(db.rename_phone(one.id, " ").is_err());
        assert!(db.rename_phone(two.id, "Dos").is_err());
        db.rename_phone(one.id, "Uno bis").unwrap();
        db.add_phone("PC", "k3", "admin", 9).unwrap();
        db.remove_phone_key("k3").unwrap();
        db.remove_phone_key("k3").unwrap();
        let left = db.phones().unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(
            (left[0].name.as_str(), left[0].role.as_str()),
            ("Uno bis", "moderate")
        );
        assert_eq!(
            (left[0].last_seen, left[0].notices.as_deref()),
            (Some(10), Some("x"))
        );
        assert!(db.set_phone_role(two.id, "admin").is_err());
        for at in 0..LOG_ROWS + 5 {
            let deed = Deed {
                at,
                device: "Uno".into(),
                server: "S".into(),
                action: "stop".into(),
                detail: String::new(),
                ok: true,
            };
            db.log_deed(&deed).unwrap();
        }
        let deeds = db.deeds(1000).unwrap();
        assert_eq!(deeds.len() as i64, LOG_ROWS);
        assert_eq!(deeds[0].at, LOG_ROWS + 4);
        drop(db);
        let _ = std::fs::remove_file(&path);
    }
}
