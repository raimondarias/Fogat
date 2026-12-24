//! Fogat core: server data and settings in SQLite, server download and
//! installation (mcjars.app), Java, processes and player lists.
//! It does not depend on Tauri: it can be tested and used without a window.

pub mod backups;
pub mod content;
pub mod downloads;
pub mod import;
pub mod java;
pub mod mcjars;
pub mod modrinth;
pub mod players;
pub mod processes;
pub mod properties;
pub mod system;

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
pub const SERVER_KINDS: &[&str] = &[
    "Vanilla", "Paper", "Purpur", "Fabric", "Forge", "NeoForge", "Quilt",
];

pub const LANGUAGES: &[&str] = &["es", "en"];
pub const THEMES: &[&str] = &["dark", "light"];

#[derive(Debug)]
pub enum CoreError {
    Message(String),
    Database(rusqlite::Error),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::Message(msg) => write!(f, "{msg}"),
            CoreError::Database(err) => write!(f, "Could not save data: {err}"),
        }
    }
}

impl std::error::Error for CoreError {}

impl From<rusqlite::Error> for CoreError {
    fn from(err: rusqlite::Error) -> Self {
        CoreError::Database(err)
    }
}

impl CoreError {
    pub fn message(text: String) -> Self {
        CoreError::Message(text)
    }
}

fn message_text(text: &str) -> CoreError {
    CoreError::Message(text.to_string())
}

fn validate_new(input: &NewServer) -> Result<(&str, &str), CoreError> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(message_text("The server name cannot be empty."));
    }
    if !SERVER_KINDS.contains(&input.kind.as_str()) {
        return Err(message_text(&format!(
            "Invalid server type: {}.",
            input.kind
        )));
    }
    let version = input.version.trim();
    if version.is_empty() {
        return Err(message_text("The version cannot be empty."));
    }
    if !(1..=1_048_576).contains(&input.ram_mb) {
        return Err(message_text("RAM must be between 1 and 1048576 MB."));
    }
    Ok((name, version))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerRecord {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub version: String,
    pub ram_mb: i64,
    pub created_at: String,
    pub dir_path: String,
    pub jar_name: Option<String>,
    pub installed: bool,
    pub java_major: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewServer {
    pub name: String,
    pub kind: String,
    pub version: String,
    pub ram_mb: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub language: String,
    pub theme: String,
    pub servers_dir: String,
    pub backups_interval_hours: i64,
    pub backups_limit_mb: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledModRecord {
    pub file_name: String,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub title: Option<String>,
}

pub struct Database {
    connection: Connection,
    default_servers_dir: String,
}

impl Database {
    /// Abre (o crea) la base de datos en `path` y aplica el esquema.
    pub fn open(path: &Path, default_servers_dir: String) -> Result<Self, CoreError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|err| {
                    message_text(&format!("Could not create the data folder: {err}"))
                })?;
            }
        }
        let connection = Connection::open(path)?;
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS servers (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                kind TEXT NOT NULL,
                version TEXT NOT NULL,
                ram_mb INTEGER NOT NULL CHECK (ram_mb > 0),
                created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
                dir_path TEXT NOT NULL DEFAULT '',
                jar_name TEXT,
                installed INTEGER NOT NULL DEFAULT 0,
                java_major INTEGER
            );
            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS installed_mods (
                server_id INTEGER NOT NULL,
                file_name TEXT NOT NULL,
                project_id TEXT,
                version_id TEXT,
                title TEXT,
                PRIMARY KEY (server_id, file_name)
            );",
        )?;
        migrate_columns(&connection)?;
        Ok(Self {
            connection,
            default_servers_dir,
        })
    }

    pub fn list_servers(&self) -> Result<Vec<ServerRecord>, CoreError> {
        let mut stmt = self.connection.prepare(
            "SELECT id, name, kind, version, ram_mb, created_at, dir_path, jar_name, installed, java_major FROM servers ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], server_from_row)?;
        let mut servers = Vec::new();
        for row in rows {
            servers.push(row?);
        }
        Ok(servers)
    }

    pub fn create_server(&self, input: &NewServer) -> Result<ServerRecord, CoreError> {
        let (name, version) = validate_new(input)?;
        let folder = PathBuf::from(self.get_settings()?.servers_dir);
        self.connection.execute(
            "INSERT INTO servers (name, kind, version, ram_mb) VALUES (?1, ?2, ?3, ?4)",
            params![name, input.kind, version, input.ram_mb],
        )?;
        let id = self.connection.last_insert_rowid();
        let dir_path = folder.join(format!("server-{id}"));
        self.connection.execute(
            "UPDATE servers SET dir_path = ?1 WHERE id = ?2",
            params![dir_path.to_string_lossy(), id],
        )?;
        self.get_server(id)?
            .ok_or_else(|| message_text("The server was saved but could not be read back."))
    }

    pub fn register_imported(
        &self,
        input: &NewServer,
        dir_path: &Path,
        jar_name: Option<&str>,
        java_major: Option<i64>,
    ) -> Result<ServerRecord, CoreError> {
        let (name, version) = validate_new(input)?;
        self.connection.execute(
            "INSERT INTO servers (name, kind, version, ram_mb, dir_path, jar_name, installed, java_major)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                name,
                input.kind,
                version,
                input.ram_mb,
                dir_path.to_string_lossy(),
                jar_name,
                if jar_name.is_some() { 1 } else { 0 },
                java_major
            ],
        )?;
        let id = self.connection.last_insert_rowid();
        self.get_server(id)?
            .ok_or_else(|| message_text("The server was saved but could not be read back."))
    }

    pub fn mark_installed(
        &self,
        id: i64,
        dir_path: &str,
        jar_name: &str,
        java_major: i64,
    ) -> Result<ServerRecord, CoreError> {
        self.connection.execute(
            "UPDATE servers SET dir_path = ?1, jar_name = ?2, installed = 1, java_major = ?3 WHERE id = ?4",
            params![dir_path, jar_name, java_major, id],
        )?;
        self.get_server(id)?
            .ok_or_else(|| message_text("The server to mark as installed was not found."))
    }

    pub fn update_server_ram(&self, id: i64, ram_mb: i64) -> Result<ServerRecord, CoreError> {
        if !(1..=1_048_576).contains(&ram_mb) {
            return Err(message_text("RAM must be between 1 and 1048576 MB."));
        }
        let changed = self.connection.execute(
            "UPDATE servers SET ram_mb = ?1 WHERE id = ?2",
            params![ram_mb, id],
        )?;
        if changed == 0 {
            return Err(message_text("That server was not found."));
        }
        self.get_server(id)?
            .ok_or_else(|| message_text("The server was saved but could not be read back."))
    }

    pub fn server_by_id(&self, id: i64) -> Result<Option<ServerRecord>, CoreError> {
        self.get_server(id)
    }

    fn get_server(&self, id: i64) -> Result<Option<ServerRecord>, CoreError> {
        let mut stmt = self.connection.prepare(
            "SELECT id, name, kind, version, ram_mb, created_at, dir_path, jar_name, installed, java_major FROM servers WHERE id = ?1",
        )?;
        let row = stmt.query_row(params![id], server_from_row).optional()?;
        Ok(row)
    }

    pub fn get_settings(&self) -> Result<Settings, CoreError> {
        let mut stmt = self.connection.prepare("SELECT key, value FROM settings")?;
        let rows = stmt.query_map([], |row: &Row<'_>| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut map: HashMap<String, String> = HashMap::new();
        for row in rows {
            let (key, value) = row?;
            map.insert(key, value);
        }
        let language = map
            .get("language")
            .filter(|v| LANGUAGES.contains(&v.as_str()))
            .cloned()
            .unwrap_or_else(|| "en".to_string());
        let theme = map
            .get("theme")
            .filter(|v| THEMES.contains(&v.as_str()))
            .cloned()
            .unwrap_or_else(|| "dark".to_string());
        let servers_dir = map
            .get("servers_dir")
            .cloned()
            .unwrap_or_else(|| self.default_servers_dir.clone());
        let backups_interval_hours = map
            .get("backups_interval_hours")
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v >= 0)
            .unwrap_or(0);
        let backups_limit_mb = map
            .get("backups_limit_mb")
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v >= 0)
            .unwrap_or(2048);
        Ok(Settings {
            language,
            theme,
            servers_dir,
            backups_interval_hours,
            backups_limit_mb,
        })
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<Settings, CoreError> {
        if !LANGUAGES.contains(&settings.language.as_str()) {
            return Err(message_text("Invalid language."));
        }
        if !THEMES.contains(&settings.theme.as_str()) {
            return Err(message_text("Invalid theme."));
        }
        let servers_dir = settings.servers_dir.trim();
        if servers_dir.is_empty() {
            return Err(message_text("The servers folder cannot be empty."));
        }
        if settings.backups_interval_hours < 0 || settings.backups_limit_mb < 0 {
            return Err(message_text("Backup values cannot be negative."));
        }
        let interval = settings.backups_interval_hours.to_string();
        let limit = settings.backups_limit_mb.to_string();
        for (key, value) in [
            ("language", settings.language.as_str()),
            ("theme", settings.theme.as_str()),
            ("servers_dir", servers_dir),
            ("backups_interval_hours", interval.as_str()),
            ("backups_limit_mb", limit.as_str()),
        ] {
            self.connection.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )?;
        }
        self.get_settings()
    }

    /// User-configured JDK directory for a major version, if saved.
    pub fn get_java_path(&self, major: i64) -> Result<Option<PathBuf>, CoreError> {
        let key = format!("java_{major}");
        let mut stmt = self
            .connection
            .prepare("SELECT value FROM settings WHERE key = ?1")?;
        let value = stmt
            .query_row(params![key], |row| row.get::<_, String>(0))
            .optional()?;
        Ok(value
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .map(PathBuf::from))
    }

    /// Saves (or clears, with `None`) the configured JDK directory for a
    /// major version. A non-empty path is validated before saving.
    pub fn set_java_path(
        &self,
        major: i64,
        dir: Option<&Path>,
    ) -> Result<Option<PathBuf>, CoreError> {
        let key = format!("java_{major}");
        match dir {
            None => {
                self.connection
                    .execute("DELETE FROM settings WHERE key = ?1", params![key])?;
                Ok(None)
            }
            Some(path) => {
                let validated = crate::java::validate_java_path(path, major)?;
                self.connection.execute(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![key, validated.to_string_lossy()],
                )?;
                Ok(Some(validated))
            }
        }
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>, CoreError> {
        let mut stmt = self
            .connection
            .prepare("SELECT value FROM settings WHERE key = ?1")?;
        let value = stmt
            .query_row(params![key], |row| row.get::<_, String>(0))
            .optional()?;
        Ok(value)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), CoreError> {
        self.connection.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn add_installed_mod(
        &self,
        server_id: i64,
        record: &InstalledModRecord,
    ) -> Result<(), CoreError> {
        self.connection.execute(
            "INSERT INTO installed_mods (server_id, file_name, project_id, version_id, title)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(server_id, file_name) DO UPDATE SET
                project_id = excluded.project_id,
                version_id = excluded.version_id,
                title = excluded.title",
            params![
                server_id,
                record.file_name,
                record.project_id,
                record.version_id,
                record.title
            ],
        )?;
        Ok(())
    }

    pub fn list_installed_mods(
        &self,
        server_id: i64,
    ) -> Result<Vec<InstalledModRecord>, CoreError> {
        let mut stmt = self.connection.prepare(
            "SELECT file_name, project_id, version_id, title FROM installed_mods WHERE server_id = ?1 ORDER BY file_name ASC",
        )?;
        let rows = stmt.query_map(params![server_id], |row| {
            Ok(InstalledModRecord {
                file_name: row.get(0)?,
                project_id: row.get(1)?,
                version_id: row.get(2)?,
                title: row.get(3)?,
            })
        })?;
        let mut mods = Vec::new();
        for row in rows {
            mods.push(row?);
        }
        Ok(mods)
    }

    pub fn delete_installed_mod(&self, server_id: i64, file_name: &str) -> Result<(), CoreError> {
        self.connection.execute(
            "DELETE FROM installed_mods WHERE server_id = ?1 AND file_name = ?2",
            params![server_id, file_name],
        )?;
        Ok(())
    }
}

fn migrate_columns(connection: &Connection) -> Result<(), CoreError> {
    let mut stmt = connection.prepare("PRAGMA table_info(servers)")?;
    let existing: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<Vec<_>, _>>()?;
    for (column, definition) in [
        ("dir_path", "TEXT NOT NULL DEFAULT ''"),
        ("jar_name", "TEXT"),
        ("installed", "INTEGER NOT NULL DEFAULT 0"),
        ("java_major", "INTEGER"),
    ] {
        if !existing.iter().any(|c| c == column) {
            connection.execute(
                &format!("ALTER TABLE servers ADD COLUMN {column} {definition}"),
                [],
            )?;
        }
    }
    Ok(())
}

fn server_from_row(row: &Row<'_>) -> Result<ServerRecord, rusqlite::Error> {
    Ok(ServerRecord {
        id: row.get(0)?,
        name: row.get(1)?,
        kind: row.get(2)?,
        version: row.get(3)?,
        ram_mb: row.get(4)?,
        created_at: row.get(5)?,
        dir_path: row.get(6)?,
        jar_name: row.get(7)?,
        installed: row.get::<_, i64>(8)? != 0,
        java_major: row.get(9)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_database() -> Database {
        let unique = format!(
            "fogat-core-test-{}-{}.db",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let path = std::env::temp_dir().join(unique);
        let _ = std::fs::remove_file(&path);
        Database::open(&path, "/tmp/fogat-servers".to_string()).unwrap()
    }

    fn sample_input(name: &str) -> NewServer {
        NewServer {
            name: name.to_string(),
            kind: "Paper".to_string(),
            version: "1.21.4".to_string(),
            ram_mb: 2048,
        }
    }

    #[test]
    fn create_and_list_a_server() {
        let db = temp_database();
        assert!(db.list_servers().unwrap().is_empty());
        let created = db.create_server(&sample_input(" My server ")).unwrap();
        assert_eq!(created.name, "My server");
        assert_eq!(created.kind, "Paper");
        assert_eq!(created.ram_mb, 2048);
        let list = db.list_servers().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, created.id);
    }

    #[test]
    fn validates_input() {
        let db = temp_database();
        let mut bad = sample_input("");
        assert!(db.create_server(&bad).is_err());
        bad = sample_input("x");
        bad.kind = "Invented".to_string();
        assert!(db.create_server(&bad).is_err());
        bad = sample_input("x");
        bad.version = "  ".to_string();
        assert!(db.create_server(&bad).is_err());
        bad = sample_input("x");
        bad.ram_mb = 0;
        assert!(db.create_server(&bad).is_err());
        assert!(db.list_servers().unwrap().is_empty());
    }

    #[test]
    fn settings_persist_and_validate() {
        let db = temp_database();
        let initial = db.get_settings().unwrap();
        assert_eq!(initial.language, "en");
        assert_eq!(initial.theme, "dark");
        assert_eq!(initial.servers_dir, "/tmp/fogat-servers");
        assert_eq!(initial.backups_interval_hours, 0);
        assert_eq!(initial.backups_limit_mb, 2048);
        let saved = db
            .save_settings(&Settings {
                language: "es".to_string(),
                theme: "light".to_string(),
                servers_dir: "/data/servers".to_string(),
                backups_interval_hours: 24,
                backups_limit_mb: 1024,
            })
            .unwrap();
        assert_eq!(saved.language, "es");
        assert_eq!(db.get_settings().unwrap(), saved);
        let invalid = Settings {
            language: "xx".to_string(),
            theme: "dark".to_string(),
            servers_dir: "/data".to_string(),
            backups_interval_hours: 0,
            backups_limit_mb: 2048,
        };
        assert!(db.save_settings(&invalid).is_err());
    }
}
