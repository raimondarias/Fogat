//! Moving a server to XeroHost, where it is on all day. The panel is reached
//! with a key that the person makes there.
//!
//! Nothing is deleted on either side. The files go to a folder of their own on
//! the hosting and only when all of them are there do they take the place of
//! what it had, which is kept in another folder.

use crate::mcjars::ProgressCallback;
use crate::{backups, content, geyser, message_text, properties, soulshale, CoreError};
use reqwest::blocking::{multipart, Client, RequestBuilder, Response};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const PANEL: &str = "https://panel.xerohost.net";
/// Where the files wait until all of them have arrived.
const ARRIVING: &str = "fogat-upload";
/// What the hosting had, with the date behind.
const BEFORE: &str = "before-fogat-";
/// The first start of a big server takes a while.
const OPENING: Duration = Duration::from_secs(6 * 60);
/// Waits before sending a part again when the connection is cut.
const AGAIN: [Duration; 3] = [
    Duration::from_secs(2),
    Duration::from_secs(10),
    Duration::from_secs(30),
];
/// The setting of a server there with the jar it starts.
const JAR_SETTING: &str = "SERVER_JARFILE";
/// Hostings and what stands before them refuse files over 100 MB.
const PART: u64 = 90 * 1024 * 1024;
/// At the root of a server: made again by its software, or only for this PC.
const LEFT_HERE: &[&str] = &[
    "backups",
    "logs",
    "cache",
    "crash-reports",
    "libraries",
    "versions",
    ".fogat",
    ".fabric",
    ".mixin.out",
    ".cache",
    "run.sh",
    "run.bat",
    "user_jvm_args.txt",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostedServer {
    pub id: String,
    pub name: String,
    /// What it is set up to run, as the panel calls it.
    pub software: String,
    pub address: String,
    /// In MB; 0 is without limit.
    pub memory_mb: u64,
    pub disk_mb: u64,
    #[serde(skip)]
    port: u16,
}

/// What a server there has now, before deciding what to do with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Contents {
    pub names: Vec<String>,
    pub size: u64,
    pub on: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Moved {
    pub server: HostedServer,
    /// The folder there with what it had, unless it was deleted.
    pub kept: Option<String>,
    /// Whether it was seen to open there.
    pub open: bool,
}

/// What to do with the files the hosting has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Existing {
    /// All of them to a folder.
    Keep,
    /// The ones with the same name give way and the others stay. Worlds are
    /// replaced whole: two of them mixed would be a broken one.
    Replace,
    /// All of them, once the new are in their place.
    Erase,
}

/// What is sent.
pub struct Move<'a> {
    pub dir: &'a Path,
    pub kind: &'a str,
    pub version: &'a str,
    pub now: i64,
    pub existing: Existing,
}

/// The software when the hosting does not have it to install: it goes with
/// the files, as a jar.
struct Brought {
    /// What the server there starts.
    name: String,
    /// The setting with that name has to change.
    rename: bool,
    /// Its command does not start that jar: the one it should have.
    command: Option<String>,
}

pub struct Panel {
    client: Client,
    base: String,
    key: String,
}

impl Panel {
    pub fn new(key: &str) -> Result<Self, CoreError> {
        Self::at(PANEL, key)
    }

    /// Another address is only for tests, on this same PC.
    #[doc(hidden)]
    pub fn at(base: &str, key: &str) -> Result<Self, CoreError> {
        let key = key.trim();
        let plain = key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if key.len() < 20 || key.len() > 200 || !plain {
            return Err(message_text(
                "That is not a key of the XeroHost panel. Copy it whole.",
            ));
        }
        let client = Client::builder()
            .user_agent("Fogat")
            .https_only(!base.starts_with("http://127.0.0.1"))
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(180))
            .build()
            .map_err(unreachable)?;
        Ok(Self {
            client,
            base: format!("{base}/api/client"),
            key: key.to_string(),
        })
    }

    fn send(&self, make: impl Fn() -> RequestBuilder) -> Result<Response, CoreError> {
        for _ in 0..5 {
            let answer = make().send().map_err(unreachable)?;
            if answer.status().as_u16() != 429 {
                return understood(answer);
            }
            let wait = answer
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok()?.parse().ok())
                .unwrap_or(10_u64);
            std::thread::sleep(Duration::from_secs(wait.clamp(1, 60)));
        }
        Err(message_text(
            "The XeroHost panel asks to slow down. Try again in a few minutes.",
        ))
    }

    fn call(&self, method: Method, path: &str, body: Option<Value>) -> Result<Value, CoreError> {
        let answer = self.send(|| {
            let request = self
                .client
                .request(method.clone(), format!("{}{path}", self.base))
                .bearer_auth(&self.key)
                .header("Accept", "application/json");
            match &body {
                Some(body) => request.json(body),
                None => request,
            }
        })?;
        let text = answer.text().map_err(unreachable)?;
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text).map_err(|_| {
            message_text("The XeroHost panel answered something that Fogat does not understand.")
        })
    }

    fn get(&self, path: &str) -> Result<Value, CoreError> {
        self.call(Method::GET, path, None)
    }

    fn post(&self, path: &str, body: Value) -> Result<Value, CoreError> {
        self.call(Method::POST, path, Some(body))
    }

    /// The person's servers that can be used now.
    pub fn servers(&self) -> Result<Vec<HostedServer>, CoreError> {
        let mut found = Vec::new();
        for page in 1..=20 {
            let answer = self.get(&format!("?per_page=50&page={page}"))?;
            let list = answer["data"].as_array().cloned().unwrap_or_default();
            found.extend(list.iter().filter_map(|one| hosted(inside(one))));
            let pages = answer["meta"]["pagination"]["total_pages"]
                .as_u64()
                .unwrap_or(1);
            if page >= pages {
                break;
            }
        }
        Ok(found)
    }

    fn server(&self, id: &str) -> Result<HostedServer, CoreError> {
        let answer = self.get(&path_of(id, "")?)?;
        hosted(inside(&answer)).ok_or_else(|| {
            message_text("That XeroHost server cannot be used now. Look at it in the panel.")
        })
    }

    pub fn contents(&self, id: &str) -> Result<Contents, CoreError> {
        let mut names = self.old_names(id)?;
        names.sort_by_key(|name| name.to_lowercase());
        let answer = self.get(&path_of(id, "/resources")?)?;
        let now = inside(&answer);
        Ok(Contents {
            names,
            size: now["resources"]["disk_bytes"].as_u64().unwrap_or_default(),
            on: now["current_state"].as_str() != Some("offline"),
        })
    }

    /// What is at its root, without what Fogat put aside or is uploading.
    fn old_names(&self, id: &str) -> Result<Vec<String>, CoreError> {
        let ours = |n: &String| n == ARRIVING || n == ".trash" || n.starts_with(BEFORE);
        let mut names = self.names(id, "/")?;
        names.retain(|name| !ours(name));
        Ok(names)
    }

    /// Copies the whole server there and turns it on. Returns where to join.
    pub fn receive(
        &self,
        id: &str,
        what: &Move<'_>,
        cancel: &Arc<AtomicBool>,
        progress: ProgressCallback<'_>,
    ) -> Result<Moved, CoreError> {
        if what.kind == crate::horizon::KIND {
            return Err(message_text(
                "XeroHost cannot run Horizon yet. Change the software of the server first: its worlds are the ones of Minecraft.",
            ));
        }
        let server = self.server(id)?;
        let fork = what.kind.to_ascii_lowercase();
        progress("Looking at the server on XeroHost…".into());
        let mut build = if what.kind == soulshale::KIND {
            Build {
                id: 0,
                // Its own does not matter; this one, for the plugins in Java.
                java: 25,
                image: None,
                brought: Some(self.jar_of(id)?),
            }
        } else {
            self.build_of(id, &fork, what.version)?
        };
        build.image = self.image_for(id, build.java)?;
        let mut files = files_to_send(what.dir)?;
        let staging = content::Staging::new(what.dir)?;
        if let Some(brought) = &build.brought {
            let path = staging.path.join("software.jar");
            soulshale::for_hosting(what.dir, what.version, &path, progress)?;
            stop_if(cancel)?;
            files.push(Sent {
                size: path.metadata().map_err(unreadable)?.len(),
                path,
                name: brought.name.clone(),
            });
        }
        let total: u64 = files.iter().map(|f| f.size).sum();
        self.check_room(&server, total)?;
        self.stop(id, progress)?;

        self.remove(id, &[ARRIVING.into()])?;
        self.post(
            &path_of(id, "/files/create-folder")?,
            json!({ "root": "/", "name": ARRIVING }),
        )?;
        let replace = what.existing == Existing::Replace;
        let sent = self.send_files(
            id,
            &server,
            what.dir,
            &staging.path,
            &files,
            !replace,
            cancel,
            progress,
        );
        let packed = match sent {
            Ok(packed) => packed,
            Err(err) => {
                // Until here, the hosting still has what it had.
                let _ = self.remove(id, &[ARRIVING.into()]);
                return Err(err);
            }
        };

        progress("Putting everything in its place…".into());
        let kept = format!("{BEFORE}{}", backups::stamp_of(what.now));
        let had = if replace {
            self.replace(id, what.dir, &kept, &fork, &build, &packed, progress)
                .map_err(|err| {
                    CoreError::message(format!(
                        "{err} Some files were already replaced: upload it again to finish. If it had a world with the same name, it is in its folder {kept}."
                    ))
                })?
        } else {
            self.take_place(id, &kept, &fork, &build, progress)
            .map_err(|err| {
                CoreError::message(format!(
                    "{err} What the hosting had is in its folder {kept}, and your files in {ARRIVING}."
                ))
            })?
        };
        progress("Starting it on XeroHost…".into());
        self.post(&path_of(id, "/power")?, json!({ "signal": "start" }))?;
        let open = self.opens(id, cancel);
        // Last of all: until here it was the way back. If it does not open or it
        // cannot be deleted, it stays and the person is told where.
        let erased = had
            && open
            && what.existing != Existing::Keep
            && self.remove(id, std::slice::from_ref(&kept)).is_ok();
        Ok(Moved {
            server,
            kept: (had && !erased).then_some(kept),
            open,
        })
    }

    /// Waits until the server there has loaded its world. The files are already
    /// in their place, so nothing here is a failure of the move.
    fn opens(&self, id: &str, cancel: &AtomicBool) -> bool {
        let from = Instant::now();
        let mut began = false;
        while from.elapsed() < OPENING && !cancel.load(Ordering::SeqCst) {
            match self.state(id).unwrap_or_default().as_str() {
                "running" => return true,
                "starting" => began = true,
                // It takes a moment to begin; after that, it closed by itself.
                "offline" if began || from.elapsed() > Duration::from_secs(30) => return false,
                _ => {}
            }
            std::thread::sleep(Duration::from_secs(3));
        }
        false
    }

    /// Returns whether the hosting had something, now in `kept`.
    fn take_place(
        &self,
        id: &str,
        kept: &str,
        fork: &str,
        build: &Build,
        progress: ProgressCallback<'_>,
    ) -> Result<bool, CoreError> {
        let old = self.old_names(id)?;
        self.set_aside(id, &old, kept)?;
        progress("Installing the same software on XeroHost…".into());
        self.install(id, fork, build)?;
        let mine = self.names(id, &format!("/{ARRIVING}"))?;
        // The installation may have left some of its own.
        let made: Vec<String> = self
            .names(id, "/")?
            .into_iter()
            .filter(|n| mine.contains(n))
            .collect();
        self.remove(id, &made)?;
        self.rename(id, &mine, |n| (format!("{ARRIVING}/{n}"), n.to_string()))?;
        self.remove(id, &[ARRIVING.into()])?;
        Ok(!old.is_empty())
    }

    /// Over what the hosting has. Returns whether a world of it is in `kept`.
    #[allow(clippy::too_many_arguments)]
    fn replace(
        &self,
        id: &str,
        dir: &Path,
        kept: &str,
        fork: &str,
        build: &Build,
        packed: &[String],
        progress: ProgressCallback<'_>,
    ) -> Result<bool, CoreError> {
        let mut worlds = self.old_names(id)?;
        worlds.retain(|name| dir.join(name).join("level.dat").is_file());
        self.set_aside(id, &worlds, kept)?;
        progress("Installing the same software on XeroHost…".into());
        self.install(id, fork, build)?;
        progress("Putting everything in its place…".into());
        for name in packed {
            self.post(
                &path_of(id, "/files/decompress")?,
                json!({ "root": "/", "file": format!("{ARRIVING}/{name}") }),
            )?;
        }
        self.remove(id, &[ARRIVING.into()])?;
        Ok(!worlds.is_empty())
    }

    fn set_aside(&self, id: &str, names: &[String], kept: &str) -> Result<(), CoreError> {
        if names.is_empty() {
            return Ok(());
        }
        self.post(
            &path_of(id, "/files/create-folder")?,
            json!({ "root": "/", "name": kept }),
        )?;
        self.rename(id, names, |n| (n.to_string(), format!("{kept}/{n}")))
    }

    fn names(&self, id: &str, folder: &str) -> Result<Vec<String>, CoreError> {
        let folder = folder.replace('/', "%2F");
        let answer = self.get(&path_of(id, &format!("/files/list?directory={folder}"))?)?;
        Ok(answer["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|one| inside(one)["name"].as_str().map(String::from))
            .collect())
    }

    fn remove(&self, id: &str, names: &[String]) -> Result<(), CoreError> {
        if names.is_empty() {
            return Ok(());
        }
        self.post(
            &path_of(id, "/files/delete")?,
            json!({ "root": "/", "files": names }),
        )
        .map(|_| ())
    }

    fn rename(
        &self,
        id: &str,
        names: &[String],
        way: impl Fn(&str) -> (String, String),
    ) -> Result<(), CoreError> {
        for some in names.chunks(50) {
            let files: Vec<Value> = some
                .iter()
                .map(|n| way(n))
                .map(|(from, to)| json!({ "from": from, "to": to }))
                .collect();
            self.call(
                Method::PUT,
                &path_of(id, "/files/rename")?,
                Some(json!({ "root": "/", "files": files })),
            )?;
        }
        Ok(())
    }

    fn check_room(&self, server: &HostedServer, total: u64) -> Result<(), CoreError> {
        if server.disk_mb == 0 {
            return Ok(());
        }
        let answer = self.get(&path_of(&server.id, "/resources")?)?;
        let used = inside(&answer)["resources"]["disk_bytes"]
            .as_u64()
            .unwrap_or_default();
        // The files, one part still packed and the software.
        let needed = (used + total + PART + 300 * 1024 * 1024) / 1024 / 1024;
        if needed > server.disk_mb {
            return Err(CoreError::message(format!(
                "It does not fit on that XeroHost server: it has {} MB and {needed} would be needed.",
                server.disk_mb
            )));
        }
        Ok(())
    }

    fn state(&self, id: &str) -> Result<String, CoreError> {
        let answer = self.get(&path_of(id, "/resources")?)?;
        Ok(inside(&answer)["current_state"]
            .as_str()
            .unwrap_or_default()
            .to_string())
    }

    fn stop(&self, id: &str, progress: ProgressCallback<'_>) -> Result<(), CoreError> {
        if self.state(id)? == "offline" {
            return Ok(());
        }
        progress("Stopping the server on XeroHost…".into());
        self.post(&path_of(id, "/power")?, json!({ "signal": "stop" }))?;
        let from = Instant::now();
        while from.elapsed() < Duration::from_secs(120) {
            std::thread::sleep(Duration::from_secs(2));
            if self.state(id)? == "offline" {
                return Ok(());
            }
        }
        Err(message_text(
            "The server on XeroHost does not stop. Stop it in the panel and try again.",
        ))
    }

    /// The newest stable build of the same software for the same Minecraft.
    fn build_of(&self, id: &str, fork: &str, version: &str) -> Result<Build, CoreError> {
        let path = format!("/minecraft-versions/builds?fork={fork}&minecraftVersion={version}");
        let answer = self.get(&path_of(id, &path)?)?;
        let list = answer["builds"].as_array().cloned().unwrap_or_default();
        let stable = |b: &&Value| b["experimental"].as_bool() != Some(true);
        list.iter()
            .find(stable)
            .or_else(|| list.first())
            .and_then(|build| {
                let id = &build["id"];
                Some(Build {
                    id: id.as_u64().or_else(|| id.as_str()?.parse().ok())?,
                    java: build["javaVersion"].as_u64().unwrap_or_default(),
                    image: None,
                    brought: None,
                })
            })
            .ok_or_else(|| {
                CoreError::message(format!(
                    "XeroHost does not have {fork} for Minecraft {version}."
                ))
            })
    }

    fn install(&self, id: &str, fork: &str, build: &Build) -> Result<(), CoreError> {
        match &build.brought {
            Some(brought) => self.prepare_for(id, brought)?,
            None => self.install_theirs(id, fork, build)?,
        }
        if let Some(image) = &build.image {
            self.call(
                Method::PUT,
                &path_of(id, "/settings/docker-image")?,
                Some(json!({ "docker_image": image })),
            )?;
        }
        Ok(())
    }

    /// Which jar the server there starts, and what has to change for it to
    /// start one that is only a file.
    fn jar_of(&self, id: &str) -> Result<Brought, CoreError> {
        let startup = self.get(&path_of(id, "/startup")?)?;
        let variable = startup["data"]
            .as_array()
            .into_iter()
            .flatten()
            .map(inside)
            .find(|one| one["env_variable"].as_str() == Some(JAR_SETTING))
            .ok_or_else(|| {
                message_text("That XeroHost server cannot be used now. Look at it in the panel.")
            })?;
        let now = variable["server_value"].as_str().unwrap_or_default();
        let plain = now.len() > 4
            && now.ends_with(".jar")
            && !now.starts_with('.')
            && now
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
        let meta = &startup["meta"];
        let starts_it = |command: &&str| command.contains(&format!("-jar {{{{{JAR_SETTING}}}}}"));
        let from_meta = |key: &str| meta[key].as_str().filter(|one| starts_it(one));
        let rendered = meta["startup_command"].as_str().unwrap_or_default();
        let command = if from_meta("raw_startup_command").is_some() {
            None
        } else if let Some(one) =
            from_meta("egg_startup_command").or_else(|| from_meta("startup_command"))
        {
            Some(one.to_string())
        } else if plain && rendered.contains(&format!("-jar {now}")) {
            // It already starts this very jar; nothing has to change.
            None
        } else {
            return Err(message_text(
                "That XeroHost server cannot be used now. Look at it in the panel.",
            ));
        };
        Ok(Brought {
            name: if plain { now } else { "server.jar" }.to_string(),
            rename: !plain,
            command,
        })
    }

    fn prepare_for(&self, id: &str, brought: &Brought) -> Result<(), CoreError> {
        if brought.rename {
            self.call(
                Method::PUT,
                &path_of(id, "/startup/variable")?,
                Some(json!({ "key": JAR_SETTING, "value": brought.name })),
            )?;
        }
        if let Some(command) = &brought.command {
            self.call(
                Method::PUT,
                &path_of(id, "/startup")?,
                Some(json!({ "startup": command })),
            )?;
        }
        Ok(())
    }

    fn install_theirs(&self, id: &str, fork: &str, build: &Build) -> Result<(), CoreError> {
        // The licence goes in the person's own files, if they accepted it.
        self.post(
            &path_of(id, "/minecraft-versions/install")?,
            json!({ "build": build.id, "delete_files": false, "accept_eula": false }),
        )?;
        let from = Instant::now();
        loop {
            std::thread::sleep(Duration::from_secs(if from.elapsed().as_secs() < 6 {
                1
            } else {
                4
            }));
            let answer = self.get(&path_of(id, "/minecraft-versions/status")?)?;
            let seen = &answer["detected"];
            let same_build = match &seen["buildId"] {
                Value::String(text) => *text == build.id.to_string(),
                other => other.as_u64() == Some(build.id),
            };
            if same_build
                && seen["fork"]
                    .as_str()
                    .is_some_and(|f| f.eq_ignore_ascii_case(fork))
            {
                break;
            }
            if from.elapsed() > Duration::from_secs(300) {
                return Err(message_text(
                    "XeroHost is taking too long to install the software.",
                ));
            }
        }
        Ok(())
    }

    fn image_for(&self, id: &str, java: u64) -> Result<Option<String>, CoreError> {
        if java == 0 {
            return Ok(None);
        }
        let server = self.get(&path_of(id, "")?)?;
        let current = inside(&server)["docker_image"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let startup = self.get(&path_of(id, "/startup")?)?;
        let listed = &startup["meta"]["docker_images"];
        let pairs: Vec<(String, String)> = if let Some(map) = listed.as_object() {
            map.iter()
                .filter_map(|(name, image)| {
                    image.as_str().map(|one| (name.clone(), one.to_string()))
                })
                .collect()
        } else if let Some(names) = listed.as_array() {
            // The panel lists the image names here; the addresses they mean
            // are on the eggs a server can switch to.
            let available = match self.get(&path_of(id, "/egg/available")?) {
                Ok(found) => found,
                Err(_) => Value::Null,
            };
            images_of(&available)
                .into_iter()
                .filter(|(name, _)| names.iter().any(|one| one.as_str() == Some(name.as_str())))
                .collect()
        } else {
            Vec::new()
        };
        let wanted = format!("Java {java}");
        let fits = |name: &str| name == wanted || name.starts_with(&format!("{wanted} "));
        let in_use = pairs
            .iter()
            .any(|(name, image)| fits(name) && image == &current);
        if in_use {
            return Ok(None);
        }
        let image = pairs
            .iter()
            .filter(|(name, _)| fits(name))
            .min_by_key(|(name, _)| !name.contains("Temurin"))
            .map(|(_, image)| image.clone());
        match image {
            Some(image) => Ok(Some(image)),
            None => Err(CoreError::message(format!(
                "That XeroHost server does not offer Java {java}."
            ))),
        }
    }

    /// Returns the names of the packages, which stay there if not unpacked.
    #[allow(clippy::too_many_arguments)]
    fn send_files(
        &self,
        id: &str,
        server: &HostedServer,
        dir: &Path,
        staging: &Path,
        files: &[Sent],
        unpack: bool,
        cancel: &Arc<AtomicBool>,
        progress: ProgressCallback<'_>,
    ) -> Result<Vec<String>, CoreError> {
        let total: u64 = files.iter().map(|f| f.size).sum::<u64>().max(1);
        let mut done = 0;
        let mut packed = Vec::new();
        for (number, part) in parts(files).into_iter().enumerate() {
            stop_if(cancel)?;
            let size: u64 = part.iter().map(|f| f.size).sum();
            let name = format!("fogat-{}.zip", number + 1);
            let path = staging.join(&name);
            pack(dir, part, server.port, &path)?;
            self.upload(id, &path, &name, cancel, &mut |sent| {
                let now = done + (size as f64 * sent) as u64;
                progress(format!("Uploading to XeroHost… {}%", now * 100 / total));
            })?;
            stop_if(cancel)?;
            if unpack {
                self.post(
                    &path_of(id, "/files/decompress")?,
                    json!({ "root": format!("/{ARRIVING}"), "file": name }),
                )?;
                self.remove(id, &[format!("{ARRIVING}/{name}")])?;
            }
            let _ = std::fs::remove_file(&path);
            done += size;
            packed.push(name);
        }
        Ok(packed)
    }

    /// A cut in the middle of a long upload does not lose what is already there.
    fn upload(
        &self,
        id: &str,
        path: &Path,
        name: &str,
        cancel: &Arc<AtomicBool>,
        told: &mut dyn FnMut(f64),
    ) -> Result<(), CoreError> {
        for wait in AGAIN {
            match self.upload_once(id, path, name, cancel, told) {
                Err(Cut::Connection(err)) => crate::logs::error(&err.to_string()),
                Err(Cut::Final(err)) => return Err(err),
                Ok(()) => return Ok(()),
            }
            let from = Instant::now();
            while from.elapsed() < wait {
                stop_if(cancel)?;
                std::thread::sleep(Duration::from_millis(200));
            }
        }
        self.upload_once(id, path, name, cancel, told)
            .map_err(|cut| match cut {
                Cut::Connection(err) | Cut::Final(err) => err,
            })
    }

    fn upload_once(
        &self,
        id: &str,
        path: &Path,
        name: &str,
        cancel: &Arc<AtomicBool>,
        told: &mut dyn FnMut(f64),
    ) -> Result<(), Cut> {
        let answer = self.get(&path_of(id, "/files/upload")?)?;
        let address = inside(&answer)["url"].as_str().unwrap_or_default();
        let mut address = reqwest::Url::parse(address)
            .map_err(|_| message_text("The XeroHost panel did not say where to upload."))?;
        address
            .query_pairs_mut()
            .append_pair("directory", &format!("/{ARRIVING}"));
        let size = std::fs::metadata(path).map_err(unreadable)?.len();
        let sent = Arc::new(AtomicU64::new(0));
        let file = Counted {
            file: std::fs::File::open(path).map_err(unreadable)?,
            sent: Arc::clone(&sent),
            cancel: Arc::clone(cancel),
        };
        let part = multipart::Part::reader_with_length(file, size).file_name(name.to_string());
        let request = self
            .client
            .post(address)
            .timeout(Duration::from_secs(3 * 3600))
            .multipart(multipart::Form::new().part("files", part));
        let answer = std::thread::scope(|scope| {
            let sending = scope.spawn(move || request.send());
            while !sending.is_finished() {
                std::thread::sleep(Duration::from_millis(200));
                told(sent.load(Ordering::Relaxed) as f64 / size.max(1) as f64);
            }
            sending.join()
        });
        stop_if(cancel)?;
        let answer = answer
            .map_err(|_| message_text("The upload to XeroHost was cut off."))?
            .map_err(|err| Cut::Connection(unreachable(err)))?;
        if answer.status().as_u16() == 413 {
            return Err(Cut::Final(message_text(
                "XeroHost does not accept files that big. Look for very large ones in the server.",
            )));
        }
        let its_fault = answer.status().is_server_error();
        understood(answer).map(|_| ()).map_err(|err| {
            if its_fault {
                Cut::Connection(err)
            } else {
                Cut::Final(err)
            }
        })
    }
}

/// Why an upload failed: only the first is worth trying again.
enum Cut {
    Connection(CoreError),
    Final(CoreError),
}

impl From<CoreError> for Cut {
    fn from(err: CoreError) -> Self {
        Self::Final(err)
    }
}

struct Build {
    id: u64,
    java: u64,
    /// The one with its Java, when the server has another now.
    image: Option<String>,
    brought: Option<Brought>,
}

/// Panels wrap what they say in `attributes`.
fn inside(one: &Value) -> &Value {
    if one["attributes"].is_object() {
        &one["attributes"]
    } else {
        one
    }
}

/// Every image name and its address on the eggs a server can switch to.
/// The first egg that offers a name wins.
fn images_of(available: &Value) -> Vec<(String, String)> {
    let eggs = available["data"]["eggs"]
        .as_array()
        .or_else(|| available["eggs"].as_array())
        .cloned()
        .unwrap_or_default();
    let mut out: Vec<(String, String)> = Vec::new();
    for egg in &eggs {
        if let Some(map) = egg["docker_images"].as_object() {
            for (name, image) in map {
                if let Some(image) = image.as_str() {
                    if !out.iter().any(|(one, _)| one == name) {
                        out.push((name.clone(), image.to_string()));
                    }
                }
            }
        }
    }
    out
}

fn hosted(one: &Value) -> Option<HostedServer> {
    let busy = ["is_suspended", "is_installing", "is_transferring"]
        .iter()
        .any(|state| one[*state].as_bool() == Some(true));
    let places = &one["relationships"]["allocations"]["data"];
    let place = places
        .as_array()?
        .iter()
        .map(inside)
        .find(|a| a["is_default"].as_bool() == Some(true))?;
    let port = u16::try_from(place["port"].as_u64()?).ok()?;
    let host = place["ip_alias"].as_str().or(place["ip"].as_str())?;
    (!busy).then_some(HostedServer {
        id: one["identifier"].as_str()?.to_string(),
        name: one["name"].as_str()?.to_string(),
        software: one["egg_name"].as_str().unwrap_or_default().to_string(),
        address: if port == 25565 {
            host.to_string()
        } else {
            format!("{host}:{port}")
        },
        memory_mb: one["limits"]["memory"].as_u64().unwrap_or_default(),
        disk_mb: one["limits"]["disk"].as_u64().unwrap_or_default(),
        port,
    })
}

fn path_of(id: &str, rest: &str) -> Result<String, CoreError> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(message_text(
            "That XeroHost server cannot be used now. Look at it in the panel.",
        ));
    }
    Ok(format!("/servers/{id}{rest}"))
}

/// Without the address, which carries a permission to upload.
fn unreachable(err: reqwest::Error) -> CoreError {
    CoreError::message(format!("Could not reach XeroHost: {}", err.without_url()))
}

fn unreadable(err: std::io::Error) -> CoreError {
    CoreError::message(format!("Could not read a server file: {err}"))
}

fn understood(answer: Response) -> Result<Response, CoreError> {
    let status = answer.status();
    if status.is_success() {
        return Ok(answer);
    }
    Err(match status.as_u16() {
        401 => message_text("The XeroHost panel does not accept that key. Make another one."),
        403 | 404 => {
            message_text("That key is not allowed to do this on the chosen XeroHost server.")
        }
        code => {
            let body: Value = answer.json().unwrap_or_default();
            let why = body["errors"][0]["detail"]
                .as_str()
                .or(body["error"].as_str())
                .unwrap_or_default();
            let why: String = why.chars().take(200).collect();
            CoreError::message(format!("XeroHost could not do it ({code}). {why}"))
        }
    })
}

fn stop_if(cancel: &AtomicBool) -> Result<(), CoreError> {
    if cancel.load(Ordering::SeqCst) {
        return Err(message_text(
            "Cancelled. The hosting still has what it had.",
        ));
    }
    Ok(())
}

struct Counted {
    file: std::fs::File,
    sent: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
}

impl Read for Counted {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("cancelled"));
        }
        let count = self.file.read(buffer)?;
        self.sent.fetch_add(count as u64, Ordering::Relaxed);
        Ok(count)
    }
}

struct Sent {
    path: PathBuf,
    /// Inside the server, with `/`.
    name: String,
    size: u64,
}

fn files_to_send(dir: &Path) -> Result<Vec<Sent>, CoreError> {
    let mut paths = Vec::new();
    backups::collect_files(dir, dir, &mut paths)?;
    paths.sort();
    let mut files = Vec::new();
    for path in paths {
        let Ok(relative) = path.strip_prefix(dir) else {
            continue;
        };
        let name = relative.to_string_lossy().replace('\\', "/");
        let root = name.split('/').next().unwrap_or_default();
        // The programs of the server are the ones at its root.
        let program = root == name && name.to_ascii_lowercase().ends_with(".jar");
        if program || LEFT_HERE.contains(&root) || soulshale::only_here(&name) {
            continue;
        }
        let size = path.metadata().map_err(unreadable)?.len();
        files.push(Sent { path, name, size });
    }
    if files.is_empty() {
        return Err(message_text("This server has no files yet. Start it once."));
    }
    Ok(files)
}

/// Groups that fit in one upload. A file bigger than that goes alone.
fn parts(files: &[Sent]) -> Vec<&[Sent]> {
    let mut parts = Vec::new();
    let (mut start, mut size) = (0, 0);
    for (at, file) in files.iter().enumerate() {
        if at > start && size + file.size > PART {
            parts.push(&files[start..at]);
            (start, size) = (at, 0);
        }
        size += file.size;
    }
    parts.push(&files[start..]);
    parts
}

fn pack(dir: &Path, files: &[Sent], port: u16, to: &Path) -> Result<(), CoreError> {
    let bad = |err: String| CoreError::message(format!("Could not pack the server: {err}"));
    let output = std::fs::File::create(to).map_err(|e| bad(e.to_string()))?;
    let mut zip = zip::ZipWriter::new(std::io::BufWriter::with_capacity(1 << 20, output));
    for file in files {
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(if backups::is_packed(&file.path) {
                zip::CompressionMethod::Stored
            } else {
                zip::CompressionMethod::Deflated
            })
            .large_file(true)
            .unix_permissions(0o644);
        zip.start_file(file.name.as_str(), options)
            .map_err(|e| bad(e.to_string()))?;
        if let Some(text) = for_there(dir, file, port)? {
            zip.write_all(text.as_bytes())
                .map_err(|e| bad(e.to_string()))?;
            continue;
        }
        let mut source = std::fs::File::open(&file.path).map_err(unreadable)?;
        std::io::copy(&mut source, &mut zip).map_err(|e| bad(e.to_string()))?;
    }
    zip.finish()
        .map_err(|e| bad(e.to_string()))?
        .flush()
        .map_err(|e| bad(e.to_string()))
}

/// Files that say where to listen, which is another place there.
fn for_there(dir: &Path, file: &Sent, port: u16) -> Result<Option<String>, CoreError> {
    if file.name == "server.properties" {
        let mut map = properties::read_properties(dir)?;
        map.insert("server-port".into(), port.to_string());
        map.insert("server-ip".into(), String::new());
        return Ok(Some(properties::text_of(&map)));
    }
    if geyser::is_config(&file.name) {
        let text = std::fs::read_to_string(&file.path).map_err(unreadable)?;
        return Ok(Some(geyser::with_port(&text, port)));
    }
    if file.name == soulshale::SETTINGS {
        return soulshale::settings_there(dir, port).map(Some);
    }
    if soulshale::is_voice(&file.name) {
        let text = std::fs::read_to_string(&file.path).map_err(unreadable)?;
        return Ok(Some(soulshale::voice_on_game_port(&text)));
    }
    Ok(None)
}
