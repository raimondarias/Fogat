//! Fogat core: server data and settings in SQLite, server download and
//! installation (mcjars.app), Java, processes and player lists.
//! It does not depend on Tauri: it can be tested and used without a window.

pub mod addons;
pub mod altay;
pub mod backups;
pub mod bds;
mod bedrock_builds;
pub mod bedrock_db;
pub mod bedrock_plugins;
// Its paths are not those of Windows, so it is not tried there either.
#[cfg(any(target_os = "android", all(test, unix)))]
pub mod box64;
pub mod chorus;
pub mod content;
pub mod curseforge;
pub mod diagnosis;
pub mod discord;
pub mod downloads;
pub mod endstone;
pub mod files;
pub mod game_files;
pub mod gamerules;
pub mod geyser;
pub mod guests;
pub mod horizon;
pub mod hosting;
pub mod import;
pub mod invite;
pub mod items;
pub mod java;
pub mod keeper;
pub mod logs;
pub mod mcjars;
pub mod metrics;
pub mod moderation;
pub mod modrinth;
mod nbt;
pub mod network;
pub mod own;
pub mod own_jar;
pub mod page;
mod picture;
pub mod playerdata;
pub mod players;
pub mod processes;
pub mod properties;
pub mod reach;
pub mod remote;
pub mod repair;
pub mod schedules;
pub mod skins;
pub mod sleep;
#[cfg(target_os = "macos")]
pub mod small_linux;
pub mod software;
pub mod soulshale;
pub mod soulshale_plugins;
pub mod startup;
pub mod storage;
pub mod system;
pub mod trash;
pub mod trial;
pub mod usage;
pub mod worlds;

pub use picture::data_url as image_url;

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
pub const SERVER_KINDS: &[&str] = &[
    "Vanilla",
    "Paper",
    "Purpur",
    "Leaf",
    "Arclight",
    "Spigot",
    "Folia",
    "Sponge",
    "Fabric",
    "Forge",
    "NeoForge",
    "Quilt",
    "Soulshale",
    "Horizon",
    "Bedrock",
    "Endstone",
    "Altay",
    "Chorus",
];

pub const LANGUAGES: &[&str] = &[
    "en", "es", "pt", "fr", "de", "it", "nl", "sv", "pl", "cs", "ro", "hu", "el", "ru", "uk", "tr",
    "ar", "id", "vi", "zh", "zh-TW", "ja", "ko",
];
pub const THEMES: &[&str] = &["dark", "light", "black", "system"];
pub const DENSITIES: &[&str] = &["comfortable", "compact"];
pub const INTERFACE_SIZES: &[&str] = &["normal", "small", "large"];
pub const CLOSE_ACTIONS: &[&str] = &["ask", "background", "stop"];
/// Whether the welcome tour has not been seen, was finished, or was skipped.
pub const WELCOME_TOURS: &[&str] = &["pending", "done", "skipped"];
const DEFAULT_ACCENT: &str = "fogat";

/// A name of the palette, which belongs to the interface, or `#rrggbb`.
fn is_accent(value: &str) -> bool {
    match value.strip_prefix('#') {
        Some(hex) => hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
        None => (2..=20).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_lowercase()),
    }
}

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

/// Whether a version like `1.21.4` or `26.1` is that one or a later one. A
/// snapshot, which has no such numbers, is taken as new.
pub fn version_at_least(version: &str, major: u32, minor: u32) -> bool {
    let mut parts = version
        .split(['.', '-'])
        .map(|part| part.parse::<u32>().ok());
    match (parts.next().flatten(), parts.next().flatten()) {
        (Some(a), b) => (a, b.unwrap_or(0)) >= (major, minor),
        _ => true,
    }
}

fn message_text(text: &str) -> CoreError {
    CoreError::Message(text.to_string())
}

fn validate_new(input: &NewServer) -> Result<(&str, &str, Option<String>), CoreError> {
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
    let variant = match input.variant.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(wanted) => {
            if wanted == own_jar::VARIANT {
                if !own_jar::KINDS.contains(&input.kind.as_str()) {
                    return Err(message_text(
                        "This software cannot be started from a .jar of your own.",
                    ));
                }
                return Ok((name, checked_rest(input)?, Some(wanted.to_string())));
            }
            if !input.kind.eq_ignore_ascii_case("arclight") {
                return Err(message_text(
                    "Only Arclight servers choose a software type.",
                ));
            }
            let lower = wanted.to_ascii_lowercase();
            if !["forge", "neoforge", "fabric"].contains(&lower.as_str()) {
                return Err(message_text(
                    "Arclight comes in Forge, NeoForge and Fabric versions.",
                ));
            }
            Some(lower)
        }
    };
    Ok((name, checked_rest(input)?, variant))
}

/// The version, once it and the memory are right.
fn checked_rest(input: &NewServer) -> Result<&str, CoreError> {
    let version = input.version.trim();
    if version.is_empty() {
        return Err(message_text("The version cannot be empty."));
    }
    if !(1..=1_048_576).contains(&input.ram_mb) {
        return Err(message_text("RAM must be between 1 and 1048576 MB."));
    }
    Ok(version)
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
    /// Arclight only: `forge`, `neoforge` or `fabric`.
    pub variant: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewServer {
    pub name: String,
    pub kind: String,
    pub version: String,
    pub ram_mb: i64,
    /// Arclight only: `forge`, `neoforge` or `fabric`.
    #[serde(default)]
    pub variant: Option<String>,
}

const DEFAULT_BACKUP_HOURS: i64 = 6;
const MAX_BACKUP_HOURS: i64 = 365 * 24;
const DEFAULT_BACKUPS_KEPT: i64 = 3;
const MAX_BACKUPS_KEPT: i64 = 100;
const MAX_TRASH_DAYS: i64 = 365;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub language: String,
    pub theme: String,
    pub accent: String,
    pub density: String,
    pub interface_size: String,
    pub reduce_motion: bool,
    /// What closing the window does with servers on; see [`CLOSE_ACTIONS`].
    pub close_action: String,
    pub servers_dir: String,
    /// Hours between scheduled backups, or 0 for none.
    pub backups_interval_hours: i64,
    /// How many backups a server keeps, scheduled or not.
    pub backups_kept: i64,
    pub backups_limit_mb: i64,
    /// Days that deleted files stay in the trash; 0 for until it is emptied.
    pub trash_days: i64,
    /// `pending`, `done` or `skipped`: the guided welcome for new people.
    pub welcome_tour: String,
    /// Fewer options on screen, for someone who has never run a server.
    pub simple_mode: bool,
    /// Hides addresses, paths and accounts on screen while streaming.
    pub streamer_mode: bool,
}

impl Settings {
    pub fn backup_limits(&self) -> backups::Limits {
        backups::Limits {
            count: usize::try_from(self.backups_kept).unwrap_or(0),
            size_mb: u64::try_from(self.backups_limit_mb).unwrap_or(0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledModRecord {
    pub file_name: String,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub title: Option<String>,
}

/// What Fogat knows about a server, stored inside each backup so that
/// restoring also brings back the version and the installed content list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerManifest {
    /// Older versions did not write it: the software could not be changed.
    #[serde(default)]
    pub kind: Option<String>,
    /// Older versions did not write it either.
    #[serde(default)]
    pub variant: Option<String>,
    pub version: String,
    pub jar_name: Option<String>,
    pub java_major: Option<i64>,
    pub mods: Vec<InstalledModRecord>,
}

impl ServerManifest {
    pub fn write(&self, dir: &Path) -> Result<(), CoreError> {
        let text = serde_json::to_string_pretty(self)
            .map_err(|err| message_text(&format!("Could not describe the backup: {err}")))?;
        own::tidy(dir)
            .and_then(|()| own::dir(dir))
            .and_then(|own_dir| {
                let temp = own_dir.join("manifest.part");
                std::fs::write(&temp, text)?;
                std::fs::rename(&temp, own_dir.join(own::MANIFEST))
            })
            .map_err(|err| message_text(&format!("Could not describe the backup: {err}")))
    }

    /// Backups of older versions have it loose: [`own::tidy`] goes first.
    pub fn read(dir: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(dir.join(own::DIR).join(own::MANIFEST)).ok()?;
        serde_json::from_str(&text).ok()
    }
}

pub struct Database {
    connection: Connection,
    default_servers_dir: String,
}

impl Database {
    /// Opens (or creates) the database at `path` and applies the schema.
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
                java_major INTEGER,
                variant TEXT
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
            );
            CREATE TABLE IF NOT EXISTS schedules (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                server_id INTEGER NOT NULL,
                plan TEXT NOT NULL,
                since INTEGER NOT NULL,
                last_run INTEGER,
                last_error TEXT
            );",
        )?;
        connection.execute_batch(remote::TABLES)?;
        connection.execute_batch(guests::TABLES)?;
        connection.execute_batch(metrics::TABLES)?;
        migrate_columns(&connection)?;
        Ok(Self {
            connection,
            default_servers_dir,
        })
    }

    pub fn list_servers(&self) -> Result<Vec<ServerRecord>, CoreError> {
        let mut stmt = self.connection.prepare(
            "SELECT id, name, kind, version, ram_mb, created_at, dir_path, jar_name, installed, java_major, variant FROM servers ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], server_from_row)?;
        let mut servers = Vec::new();
        for row in rows {
            servers.push(row?);
        }
        Ok(servers)
    }

    pub fn create_server(&self, input: &NewServer) -> Result<ServerRecord, CoreError> {
        let (name, version, variant) = validate_new(input)?;
        let folder = PathBuf::from(self.get_settings()?.servers_dir);
        self.connection.execute(
            "INSERT INTO servers (name, kind, version, ram_mb, variant) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![name, input.kind, version, input.ram_mb, variant],
        )?;
        let id = self.connection.last_insert_rowid();
        let dir_path = self.free_folder(&folder, name, None)?;
        self.connection.execute(
            "UPDATE servers SET dir_path = ?1 WHERE id = ?2",
            params![dir_path.to_string_lossy(), id],
        )?;
        self.get_server(id)?
            .ok_or_else(|| message_text("The server was saved but could not be read back."))
    }

    /// A folder for a server with this name that neither the disk nor another
    /// server, maybe not installed yet, already has.
    /// `own`: the server that it is for, if it already has a folder.
    fn free_folder(&self, base: &Path, name: &str, own: Option<i64>) -> Result<PathBuf, CoreError> {
        // On most systems `A` and `a` are the same folder.
        let same = |path: &Path| path.to_string_lossy().to_lowercase();
        let known: Vec<String> = self
            .list_servers()?
            .iter()
            .filter(|server| Some(server.id) != own)
            .map(|server| same(Path::new(&server.dir_path)))
            .collect();
        Ok(import::free_folder(base, name, |path| {
            std::fs::symlink_metadata(path).is_ok() || known.contains(&same(path))
        }))
    }

    /// Gives the folder of a server its name, if Fogat chose that folder. Only
    /// with the server off and nothing else working in it.
    pub fn name_folder(&self, id: i64) -> Result<ServerRecord, CoreError> {
        let record = self
            .get_server(id)?
            .ok_or_else(|| message_text("That server was not found."))?;
        let mut dir = PathBuf::from(&record.dir_path);
        let moving = format!("moving_{id}");
        // Fogat was closed right between moving it and writing it down.
        if !dir.is_dir() {
            match self.get_meta(&moving)?.map(PathBuf::from) {
                Some(moved) if moved.is_dir() => {
                    self.set_folder(id, &moved)?;
                    dir = moved;
                }
                _ => return Ok(record),
            }
        }
        let done = || {
            self.get_server(id)?
                .ok_or_else(|| message_text("That server was not found."))
        };
        let current = dir.file_name().unwrap_or_default().to_string_lossy();
        let Some(base) = dir.parent() else {
            return done();
        };
        let ours = base == Path::new(&self.get_settings()?.servers_dir)
            || current == format!("server-{id}");
        // Someone may have written the whole path in the startup options.
        let written = self
            .get_meta(&format!("startup_{id}"))?
            .is_some_and(|startup| startup.contains(current.as_ref()));
        if !record.installed || !ours || written || import::is_named_after(&current, &record.name) {
            return done();
        }
        let wanted = base.join(import::folder_name(&record.name));
        // Only its capital letters change: what is there is this same folder.
        let itself = dir
            .canonicalize()
            .is_ok_and(|here| wanted.canonicalize().is_ok_and(|there| here == there));
        let target = if itself {
            wanted
        } else {
            self.free_folder(base, &record.name, Some(id))?
        };
        self.set_meta(&moving, &target.to_string_lossy())?;
        std::fs::rename(&dir, &target)
            .map_err(|err| message_text(&format!("Could not rename it: {err}")))?;
        if let Err(err) = self.set_folder(id, &target) {
            let _ = std::fs::rename(&target, &dir);
            return Err(err);
        }
        done()
    }

    fn set_folder(&self, id: i64, dir: &Path) -> Result<(), CoreError> {
        self.connection.execute(
            "UPDATE servers SET dir_path = ?1 WHERE id = ?2",
            params![dir.to_string_lossy(), id],
        )?;
        self.connection.execute(
            "DELETE FROM settings WHERE key = ?1",
            params![format!("moving_{id}")],
        )?;
        Ok(())
    }

    pub fn register_imported(
        &self,
        input: &NewServer,
        dir_path: &Path,
        jar_name: Option<&str>,
        java_major: Option<i64>,
    ) -> Result<ServerRecord, CoreError> {
        let (name, version, variant) = validate_new(input)?;
        self.connection.execute(
            "INSERT INTO servers (name, kind, version, ram_mb, dir_path, jar_name, installed, java_major, variant)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                name,
                input.kind,
                version,
                input.ram_mb,
                dir_path.to_string_lossy(),
                jar_name,
                if jar_name.is_some() { 1 } else { 0 },
                java_major,
                variant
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
        java_major: Option<i64>,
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

    pub fn rename_server(&self, id: i64, name: &str) -> Result<ServerRecord, CoreError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(message_text("The server name cannot be empty."));
        }
        self.connection.execute(
            "UPDATE servers SET name = ?1 WHERE id = ?2",
            params![name, id],
        )?;
        self.get_server(id)?
            .ok_or_else(|| message_text("That server was not found."))
    }

    /// Gives a copy of a server what the original has here: startup options,
    /// content list and scheduled tasks, which stay off. No public address.
    pub fn copy_server_setup(&self, from: i64, to: i64, now: i64) -> Result<(), CoreError> {
        for key in ["startup", "first_kind", "storage_limit"] {
            if let Some(value) = self.get_meta(&format!("{key}_{from}"))? {
                self.set_meta(&format!("{key}_{to}"), &value)?;
            }
        }
        for installed in self.list_installed_mods(from)? {
            self.add_installed_mod(to, &installed)?;
        }
        for schedule in self.schedules(Some(from))? {
            let mut plan = schedule.plan;
            plan.enabled = false;
            self.save_schedule(to, None, &plan, now)?;
        }
        Ok(())
    }

    /// Forgets a server and its content list. Does not touch its files.
    pub fn delete_server(&self, id: i64) -> Result<(), CoreError> {
        let tx = self.connection.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM installed_mods WHERE server_id = ?1",
            params![id],
        )?;
        tx.execute("DELETE FROM schedules WHERE server_id = ?1", params![id])?;
        tx.execute(
            "DELETE FROM usage_history WHERE server_id = ?1",
            params![id],
        )?;
        for key in [
            "last_scheduled",
            "startup",
            "tunnel",
            "public",
            "first_kind",
            "discord",
            "network",
            "storage_limit",
            "storage_size",
            "storage_warned",
        ] {
            tx.execute(
                "DELETE FROM settings WHERE key = ?1",
                params![format!("{key}_{id}")],
            )?;
        }
        guests::forget_server(&tx, id)?;
        tx.execute("DELETE FROM servers WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn set_server_version(
        &self,
        id: i64,
        version: &str,
        jar_name: Option<&str>,
        java_major: Option<i64>,
    ) -> Result<ServerRecord, CoreError> {
        self.connection.execute(
            "UPDATE servers SET version = ?1, jar_name = ?2, java_major = ?3 WHERE id = ?4",
            params![version, jar_name, java_major, id],
        )?;
        self.get_server(id)?
            .ok_or_else(|| message_text("That server was not found."))
    }

    /// Records that the server is now of another software. `new_files` when
    /// nothing of what it had is left.
    pub fn set_software(
        &self,
        id: i64,
        kind: &str,
        version: &str,
        program: &str,
        java_major: Option<i64>,
        new_files: bool,
    ) -> Result<ServerRecord, CoreError> {
        if !SERVER_KINDS.contains(&kind) {
            return Err(message_text(&format!("Unsupported server type: {kind}")));
        }
        let before = self
            .get_server(id)?
            .ok_or_else(|| message_text("That server was not found."))?;
        let tx = self.connection.unchecked_transaction()?;
        // The only software of the backups that do not say theirs.
        let first = format!("first_kind_{id}");
        if self.get_meta(&first)?.is_none() {
            self.set_meta(&first, &before.kind)?;
        }
        self.set_kind(id, kind)?;
        // The .jar that the person brought is not there any more.
        self.set_own_jar(id, false)?;
        // A Java chosen for the previous one may not run the new one.
        let mut startup = self.startup(id)?;
        if startup.java_major.take().is_some() {
            self.set_startup(id, &startup)?;
        }
        if new_files {
            tx.execute(
                "DELETE FROM installed_mods WHERE server_id = ?1",
                params![id],
            )?;
        }
        let record = self.set_server_version(id, version, Some(program), java_major)?;
        tx.commit()?;
        Ok(record)
    }

    fn set_kind(&self, id: i64, kind: &str) -> Result<(), CoreError> {
        self.connection.execute(
            "UPDATE servers SET kind = ?1 WHERE id = ?2",
            params![kind, id],
        )?;
        Ok(())
    }

    /// Whether its `server.jar` is the person's. The variants of other
    /// software are not touched.
    fn set_own_jar(&self, id: i64, own: bool) -> Result<(), CoreError> {
        if own {
            self.connection.execute(
                "UPDATE servers SET variant = ?1 WHERE id = ?2",
                params![own_jar::VARIANT, id],
            )?;
        } else {
            self.connection.execute(
                "UPDATE servers SET variant = NULL WHERE id = ?1 AND variant = ?2",
                params![id, own_jar::VARIANT],
            )?;
        }
        Ok(())
    }

    pub fn manifest(&self, id: i64) -> Result<ServerManifest, CoreError> {
        let record = self
            .get_server(id)?
            .ok_or_else(|| message_text("That server was not found."))?;
        Ok(ServerManifest {
            kind: Some(record.kind),
            variant: record.variant,
            version: record.version,
            jar_name: record.jar_name,
            java_major: record.java_major,
            mods: self.list_installed_mods(id)?,
        })
    }

    /// Brings the database in line with the files of a restored backup.
    pub fn apply_restored(&self, id: i64, dir: &Path) -> Result<(), CoreError> {
        own::tidy(dir)
            .map_err(|err| message_text(&format!("Could not read what the backup says: {err}")))?;
        let tx = self.connection.unchecked_transaction()?;
        let manifest = ServerManifest::read(dir);
        let kind = match manifest.as_ref().and_then(|m| m.kind.clone()) {
            Some(kind) => Some(kind),
            None => self.get_meta(&format!("first_kind_{id}"))?,
        };
        if let Some(kind) = kind.filter(|kind| SERVER_KINDS.contains(&kind.as_str())) {
            self.set_kind(id, &kind)?;
        }
        match manifest {
            Some(manifest) => {
                self.set_own_jar(id, own_jar::is_own(manifest.variant.as_deref()))?;
                self.set_server_version(
                    id,
                    &manifest.version,
                    manifest.jar_name.as_deref(),
                    manifest.java_major,
                )?;
                tx.execute(
                    "DELETE FROM installed_mods WHERE server_id = ?1",
                    params![id],
                )?;
                for record in &manifest.mods {
                    self.add_installed_mod(id, record)?;
                }
            }
            // Backup from an older Fogat: forget files that are not there.
            None => {
                for record in self.list_installed_mods(id)? {
                    let exists = ["mods", "plugins"]
                        .iter()
                        .any(|folder| dir.join(folder).join(&record.file_name).is_file());
                    if !exists {
                        self.delete_installed_mod(id, &record.file_name)?;
                    }
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Records an installation: new files in, replaced files out.
    pub fn record_install(
        &self,
        id: i64,
        files: &[InstalledModRecord],
        replaced: &[String],
    ) -> Result<(), CoreError> {
        let tx = self.connection.unchecked_transaction()?;
        for name in replaced {
            self.delete_installed_mod(id, name)?;
        }
        for record in files {
            self.add_installed_mod(id, record)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn server_by_id(&self, id: i64) -> Result<Option<ServerRecord>, CoreError> {
        self.get_server(id)
    }

    fn get_server(&self, id: i64) -> Result<Option<ServerRecord>, CoreError> {
        let mut stmt = self.connection.prepare(
            "SELECT id, name, kind, version, ram_mb, created_at, dir_path, jar_name, installed, java_major, variant FROM servers WHERE id = ?1",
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
        let one_of = |key: &str, values: &[&str]| {
            map.get(key)
                .filter(|v| values.contains(&v.as_str()))
                .cloned()
                .unwrap_or_else(|| values[0].to_string())
        };
        let density = one_of("density", DENSITIES);
        let interface_size = one_of("interface_size", INTERFACE_SIZES);
        let close_action = one_of("close_action", CLOSE_ACTIONS);
        let welcome_tour = one_of("welcome_tour", WELCOME_TOURS);
        let simple_mode = map.get("simple_mode").is_some_and(|v| v == "true");
        let streamer_mode = map.get("streamer_mode").is_some_and(|v| v == "true");
        let accent = map
            .get("accent")
            .filter(|v| is_accent(v))
            .cloned()
            .unwrap_or_else(|| DEFAULT_ACCENT.to_string());
        let reduce_motion = map.get("reduce_motion").is_some_and(|v| v == "true");
        let servers_dir = map
            .get("servers_dir")
            .cloned()
            .unwrap_or_else(|| self.default_servers_dir.clone());
        let backups_interval_hours = map
            .get("backups_interval_hours")
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| (0..=MAX_BACKUP_HOURS).contains(v))
            .unwrap_or(DEFAULT_BACKUP_HOURS);
        let backups_kept = map
            .get("backups_kept")
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| (1..=MAX_BACKUPS_KEPT).contains(v))
            .unwrap_or(DEFAULT_BACKUPS_KEPT);
        let backups_limit_mb = map
            .get("backups_limit_mb")
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v >= 0)
            .unwrap_or(2048);
        let trash_days = map
            .get("trash_days")
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| (0..=MAX_TRASH_DAYS).contains(v))
            .unwrap_or(3);
        Ok(Settings {
            language,
            theme,
            accent,
            density,
            interface_size,
            reduce_motion,
            close_action,
            servers_dir,
            backups_interval_hours,
            backups_kept,
            backups_limit_mb,
            trash_days,
            welcome_tour,
            simple_mode,
            streamer_mode,
        })
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<Settings, CoreError> {
        if !LANGUAGES.contains(&settings.language.as_str()) {
            return Err(message_text("Invalid language."));
        }
        if !THEMES.contains(&settings.theme.as_str()) {
            return Err(message_text("Invalid theme."));
        }
        if !is_accent(&settings.accent)
            || !DENSITIES.contains(&settings.density.as_str())
            || !INTERFACE_SIZES.contains(&settings.interface_size.as_str())
        {
            return Err(message_text("Invalid appearance."));
        }
        if !CLOSE_ACTIONS.contains(&settings.close_action.as_str()) {
            return Err(message_text("That way of closing is not valid."));
        }
        if !WELCOME_TOURS.contains(&settings.welcome_tour.as_str()) {
            return Err(message_text("That welcome tour state is not valid."));
        }
        let servers_dir = settings.servers_dir.trim();
        if servers_dir.is_empty() {
            return Err(message_text("The servers folder cannot be empty."));
        }
        if !(0..=MAX_BACKUP_HOURS).contains(&settings.backups_interval_hours)
            || !(1..=MAX_BACKUPS_KEPT).contains(&settings.backups_kept)
            || settings.backups_limit_mb < 0
        {
            return Err(message_text("Those backup settings are not valid."));
        }
        if !(0..=MAX_TRASH_DAYS).contains(&settings.trash_days) {
            return Err(message_text("Those days for the trash are not valid."));
        }
        let trash_days = settings.trash_days.to_string();
        let interval = settings.backups_interval_hours.to_string();
        let kept = settings.backups_kept.to_string();
        let limit = settings.backups_limit_mb.to_string();
        for (key, value) in [
            ("language", settings.language.as_str()),
            ("theme", settings.theme.as_str()),
            ("accent", settings.accent.as_str()),
            ("density", settings.density.as_str()),
            ("interface_size", settings.interface_size.as_str()),
            (
                "reduce_motion",
                if settings.reduce_motion {
                    "true"
                } else {
                    "false"
                },
            ),
            ("close_action", settings.close_action.as_str()),
            ("servers_dir", servers_dir),
            ("backups_interval_hours", interval.as_str()),
            ("backups_kept", kept.as_str()),
            ("backups_limit_mb", limit.as_str()),
            ("trash_days", trash_days.as_str()),
            ("welcome_tour", settings.welcome_tour.as_str()),
            (
                "simple_mode",
                if settings.simple_mode {
                    "true"
                } else {
                    "false"
                },
            ),
            (
                "streamer_mode",
                if settings.streamer_mode {
                    "true"
                } else {
                    "false"
                },
            ),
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
        ("variant", "TEXT"),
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
        variant: row.get(10)?,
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
            variant: None,
        }
    }

    #[test]
    fn versions_are_compared_by_their_numbers() {
        assert!(version_at_least("1.17", 1, 17) && version_at_least("26.4.1", 1, 17));
        assert!(version_at_least("1.21-pre1", 1, 17) && version_at_least("25w14a", 1, 17));
        assert!(!version_at_least("1.16.5", 1, 17) && !version_at_least("1.9", 1, 17));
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
    fn folders_follow_the_name_of_their_server() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().join("servers");
        let db = Database::open(
            &root.path().join("fogat.db"),
            base.to_string_lossy().into_owned(),
        )
        .unwrap();
        let at = |id| PathBuf::from(db.get_server(id).unwrap().unwrap().dir_path);
        let one = db.create_server(&sample_input("Lobby")).unwrap().id;
        let two = db.create_server(&sample_input("lobby")).unwrap().id;
        assert_eq!(at(one), base.join("Lobby"));
        assert_eq!(at(two), base.join("lobby (2)"));

        // One of before, with its number.
        let old = base.join(format!("server-{one}"));
        std::fs::create_dir_all(old.join("world")).unwrap();
        db.mark_installed(one, &old.to_string_lossy(), "server.jar", None)
            .unwrap();
        db.name_folder(one).unwrap();
        assert_eq!(at(one), base.join("Lobby"));
        assert!(base.join("Lobby/world").is_dir() && !old.exists());

        // Only its capital letters, and a name that is taken on the disk.
        db.rename_server(one, "LOBBY").unwrap();
        db.name_folder(one).unwrap();
        assert_eq!(at(one), base.join("LOBBY"));
        std::fs::create_dir_all(base.join("Hub")).unwrap();
        db.rename_server(one, "Hub").unwrap();
        db.name_folder(one).unwrap();
        db.name_folder(one).unwrap();
        assert_eq!(at(one), base.join("Hub (2)"));
        assert!(base.join("Hub (2)/world").is_dir());

        // Closed in the middle of the move.
        let moved = base.join("Moved");
        db.set_meta(&format!("moving_{one}"), &moved.to_string_lossy())
            .unwrap();
        std::fs::rename(base.join("Hub (2)"), &moved).unwrap();
        db.rename_server(one, "Moved").unwrap();
        db.name_folder(one).unwrap();
        assert_eq!(at(one), moved);

        // A folder that the person keeps somewhere else stays as it is.
        let own = root.path().join("mine");
        std::fs::create_dir_all(&own).unwrap();
        db.mark_installed(two, &own.to_string_lossy(), "server.jar", None)
            .unwrap();
        db.name_folder(two).unwrap();
        assert_eq!(at(two), own);
    }

    #[test]
    fn restoring_brings_back_version_and_content() {
        let db = temp_database();
        let id = db.create_server(&sample_input("x")).unwrap().id;
        let one = InstalledModRecord {
            file_name: "a-1.jar".to_string(),
            project_id: Some("A".to_string()),
            version_id: Some("1".to_string()),
            title: Some("A".to_string()),
        };
        db.record_install(id, std::slice::from_ref(&one), &[])
            .unwrap();
        let dir = std::env::temp_dir().join(format!("fogat-manifest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        db.manifest(id).unwrap().write(&dir).unwrap();

        let two = InstalledModRecord {
            file_name: "a-2.jar".to_string(),
            ..one.clone()
        };
        db.record_install(id, &[two], &["a-1.jar".to_string()])
            .unwrap();
        db.set_server_version(id, "1.21.5", Some("other.jar"), Some(25))
            .unwrap();

        db.apply_restored(id, &dir).unwrap();
        assert_eq!(db.list_installed_mods(id).unwrap(), [one]);
        assert_eq!(db.server_by_id(id).unwrap().unwrap().version, "1.21.4");

        // The software comes back too, also from a backup that does not say it.
        let kind = || db.server_by_id(id).unwrap().unwrap().kind;
        let first = kind();
        db.set_software(id, "Fabric", "26.4.1", "server.jar", Some(25), true)
            .unwrap();
        assert_eq!(kind(), "Fabric");
        assert!(db.list_installed_mods(id).unwrap().is_empty());
        db.apply_restored(id, &dir).unwrap();
        assert_eq!(kind(), first);
        db.set_software(id, "Quilt", "26.4.1", "server.jar", Some(25), false)
            .unwrap();
        let file = dir.join(".fogat/manifest.json");
        let mut old: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        old.as_object_mut().unwrap().remove("kind");
        std::fs::remove_file(&file).unwrap();
        std::fs::write(dir.join(".fogat-manifest.json"), old.to_string()).unwrap();
        db.apply_restored(id, &dir).unwrap();
        assert_eq!(kind(), first);

        db.delete_server(id).unwrap();
        assert!(db.list_servers().unwrap().is_empty());
        assert!(db.list_installed_mods(id).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_copy_gets_the_setup_with_tasks_off() {
        let db = temp_database();
        let from = db.create_server(&sample_input("A")).unwrap().id;
        let to = db.create_server(&sample_input("B")).unwrap().id;
        db.set_meta(&format!("startup_{from}"), "{}").unwrap();
        db.set_meta(&format!("public_{from}"), "name").unwrap();
        db.set_meta(&format!("tunnel_{from}"), "1").unwrap();
        db.set_meta(&format!("discord_{from}"), "{}").unwrap();
        db.set_storage_limit(from, Some(7)).unwrap();
        let plan = schedules::Plan {
            action: schedules::Action::Restart,
            when: schedules::When::Every { minutes: 60 },
            command: String::new(),
            warning: String::new(),
            enabled: true,
        };
        db.save_schedule(from, None, &plan, 1).unwrap();
        db.copy_server_setup(from, to, 5).unwrap();
        let copied = db.schedules(Some(to)).unwrap();
        assert_eq!(copied.len(), 1);
        assert!(!copied[0].plan.enabled);
        assert!(db.schedules(Some(from)).unwrap()[0].plan.enabled);
        let meta = |key: &str| db.get_meta(&format!("{key}_{to}")).unwrap();
        assert!(meta("startup").is_some());
        assert_eq!(db.storage_limit(to).unwrap(), Some(7));
        assert!(["public", "tunnel", "discord"]
            .iter()
            .all(|key| meta(key).is_none()));
    }

    #[test]
    fn validates_input() {
        let db = temp_database();
        let mut bad = sample_input("");
        assert!(db.create_server(&bad).is_err());
        bad = sample_input("x");
        bad.kind = "Invented".to_string();
        assert!(db.create_server(&bad).is_err());
        for kind in ["Leaf", "Arclight", "Spigot", "Folia", "Sponge"] {
            let mut good = sample_input("x");
            good.kind = kind.to_string();
            assert!(validate_new(&good).is_ok(), "{kind}");
        }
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
        assert_eq!(initial.accent, "fogat");
        assert_eq!(initial.density, "comfortable");
        assert_eq!(initial.servers_dir, "/tmp/fogat-servers");
        assert_eq!(initial.backups_interval_hours, 6);
        assert_eq!(initial.backups_kept, 3);
        assert_eq!(initial.backups_limit_mb, 2048);
        assert_eq!(initial.trash_days, 3);
        let saved = db
            .save_settings(&Settings {
                language: "es".to_string(),
                theme: "light".to_string(),
                accent: "#12ab9f".to_string(),
                density: "compact".to_string(),
                interface_size: "large".to_string(),
                reduce_motion: true,
                close_action: "background".to_string(),
                servers_dir: "/data/servers".to_string(),
                backups_interval_hours: 24,
                backups_kept: 5,
                backups_limit_mb: 1024,
                trash_days: 0,
                welcome_tour: "done".to_string(),
                simple_mode: true,
                streamer_mode: true,
            })
            .unwrap();
        assert_eq!(saved.language, "es");
        assert_eq!(db.get_settings().unwrap(), saved);
        for change in [
            |s: &mut Settings| s.language = "xx".to_string(),
            |s: &mut Settings| s.accent = "red; x".to_string(),
            |s: &mut Settings| s.density = "tiny".to_string(),
            |s: &mut Settings| s.trash_days = -1,
            |s: &mut Settings| s.close_action = "kill".to_string(),
            |s: &mut Settings| s.welcome_tour = "never".to_string(),
        ] {
            let mut invalid = saved.clone();
            change(&mut invalid);
            assert!(db.save_settings(&invalid).is_err());
        }
    }
}
