//! Other people who may use some of the servers. What each one may do is only
//! decided by what is written here.

use crate::{CoreError, Database};
use rusqlite::{params, OptionalExtension};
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
    );
    CREATE TABLE IF NOT EXISTS guest_links (
        digest TEXT PRIMARY KEY,
        server_id INTEGER NOT NULL,
        secret TEXT NOT NULL,
        may TEXT NOT NULL,
        until INTEGER,
        expires INTEGER NOT NULL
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

/// An invitation for whoever opens its link first. It is used once.
/// It has no `Debug`: the link gives access.
#[derive(Clone, PartialEq, Eq)]
pub struct GuestLink {
    /// What our servers know it by.
    pub digest: String,
    pub server: i64,
    /// The end of the link.
    pub secret: String,
    pub may: Vec<String>,
    pub until: Option<i64>,
    pub expires: i64,
}

fn words(may: &str) -> Vec<String> {
    may.split(',')
        .filter(|m| !m.is_empty())
        .map(String::from)
        .collect()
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
                may: words(&may),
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

    /// The ones that can still be used.
    pub fn guest_links(&self, now: i64) -> Result<Vec<GuestLink>, CoreError> {
        self.connection
            .execute("DELETE FROM guest_links WHERE expires <= ?1", params![now])?;
        let mut stmt = self.connection.prepare(
            "SELECT digest, server_id, secret, may, until, expires FROM guest_links ORDER BY rowid",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(GuestLink {
                digest: row.get(0)?,
                server: row.get(1)?,
                secret: row.get(2)?,
                may: words(&row.get::<_, String>(3)?),
                until: row.get(4)?,
                expires: row.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn add_guest_link(&self, link: &GuestLink) -> Result<(), CoreError> {
        self.connection.execute(
            "INSERT INTO guest_links (digest, server_id, secret, may, until, expires)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                link.digest,
                link.server,
                link.secret,
                link.may.join(","),
                link.until,
                link.expires
            ],
        )?;
        Ok(())
    }

    pub fn remove_guest_link(&self, digest: &str) -> Result<(), CoreError> {
        self.connection
            .execute("DELETE FROM guest_links WHERE digest = ?1", params![digest])?;
        Ok(())
    }

    /// Whoever brings a link gets what it gives, and it stops working. Gives the
    /// server, or nothing when that link is not good.
    pub fn use_guest_link(
        &self,
        digest: &str,
        secret: &str,
        person: &str,
        name: &str,
        now: i64,
    ) -> Result<Option<i64>, CoreError> {
        let tx = self.connection.unchecked_transaction()?;
        let found = tx
            .query_row(
                "DELETE FROM guest_links
                 WHERE digest = ?1 AND secret = ?2 AND expires > ?3 AND (until IS NULL OR until > ?3)
                 RETURNING server_id, may, until",
                params![digest, secret, now],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<i64>>(2)?,
                    ))
                },
            )
            .optional()?;
        let Some((server, may, until)) = found else {
            return Ok(None);
        };
        tx.execute(
            "INSERT INTO guests (server_id, person, name, may, until, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (server_id, person) DO UPDATE SET
                 name = excluded.name, may = excluded.may, until = excluded.until",
            params![server, person, name, may, until, now],
        )?;
        tx.commit()?;
        Ok(Some(server))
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
    tx.execute("DELETE FROM guest_links WHERE server_id = ?1", params![id])?;
    tx.execute(ORPHANS, [])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_lets_one_person_in_once() {
        let dir = std::env::temp_dir().join(format!("fogat-links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Database::open(&dir.join("db.sqlite"), String::new()).unwrap();
        let link = |digest: &str, until, expires| GuestLink {
            digest: digest.into(),
            server: 1,
            secret: format!("s-{digest}"),
            may: vec!["power".into(), "files".into()],
            until,
            expires,
        };
        for one in [
            link("a", None, 50),
            link("b", Some(20), 50),
            link("c", None, 10),
        ] {
            db.add_guest_link(&one).unwrap();
        }
        let take = |digest: &str, secret: &str, person: &str| {
            db.use_guest_link(digest, secret, person, "Ana", 20)
                .unwrap()
        };
        assert_eq!(take("a", "a", "ana"), None, "what our servers know");
        assert_eq!(take("b", "s-b", "ana"), None, "the access is over");
        assert_eq!(take("c", "s-c", "ana"), None, "the link is over");
        assert!(db.guests().unwrap().is_empty());
        assert_eq!(take("a", "s-a", "ana"), Some(1));
        assert_eq!(take("a", "s-a", "leo"), None, "used");
        let all = db.guests().unwrap();
        assert_eq!((all.len(), all[0].name.as_deref()), (1, Some("Ana")));
        assert_eq!(all[0].may, ["power", "files"]);
        assert_eq!(db.guest_links(20).unwrap().len(), 1);
        db.delete_server(1).unwrap();
        assert!(db.guest_links(0).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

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
