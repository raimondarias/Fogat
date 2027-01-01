//! Horizon: Minecraft Java Edition rewritten in Rust by its own project
//! (LGPL 3.0), which also hosts servers. It brings nothing of Mojang's: it
//! reads the files of the person's own copy of the game, prepared once on each
//! PC. Its builds come out every day.

use crate::content::Staging;
use crate::downloads::{cancelled, download_file, http_client_with_timeout, stopped, unzip_to};
use crate::mcjars::ProgressCallback;
use crate::{own, properties, CoreError};
use serde::Deserialize;
use sha1::{Digest, Sha1};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use toml_edit::{value, DocumentMut, Item, Table};

pub const KIND: &str = "Horizon";
const SERVER: &str = if cfg!(windows) {
    "horizon-server.exe"
} else {
    "horizon-server"
};
const GAME: &str = if cfg!(windows) {
    "horizon-client.exe"
} else {
    "horizon-client"
};
const PREPARE: &str = if cfg!(windows) {
    "horizon-prepare.exe"
} else {
    "horizon-prepare"
};
/// What has to be in a build. The files of the game never come from a phone.
const PROGRAMS: &[&str] = if cfg!(target_os = "android") {
    &[SERVER, GAME]
} else {
    &[SERVER, GAME, PREPARE]
};
/// Its project makes none for a phone: this is theirs, from their sources, made
/// by `scripts/horizon/build.sh`. It reads the files with the name beside it.
mod phone {
    pub const MINECRAFT: &str = "26.4.1";
    pub const DATE: &str = "2026-12-31";
    pub const FILES: &str = "files-26.4.1-7-6";
    pub const URL: &str = "https://github.com/raimondarias/Fogat/releases/download/horizon-phone-1/fogat-horizon-arm64.tar.gz";
    pub const SIZE: u64 = 77881899;
    pub const SHA256: &str = "b6d41502933caa7474a822306d72e910a2f1d5cd796c3952f82a52f5f89d6016";
}
/// Android does not let a server open the other program it needs. It opens the
/// one of Fogat, which finds here which one it has to be.
#[cfg(target_os = "android")]
pub const ENGINE: &str = "FOGAT_ENGINE";
/// Horizon refuses to start with less. It is only set apart, not used.
#[cfg(target_os = "android")]
const STACK: u64 = 160 * 1024 * 1024;
const RELEASE: &str = "https://api.github.com/repos/horizon-rust/horizon/releases/tags/nightly";
const DOWNLOADS: &str = "https://github.com/horizon-rust/horizon/releases/download/";
const DESCRIPTIONS: &str = "https://piston-meta.mojang.com/v1/packages/";
const SETTINGS: &str = "server.toml";
/// Which of the prepared files this server uses, inside its own folder.
const FILES: &str = "files.txt";
/// Two installations at once would step on each other in the shared folder.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Whether this program is it, and not a Java.
pub(crate) fn is_program(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == SERVER)
}

fn home(server_dir: &Path) -> PathBuf {
    server_dir.join(own::HORIZON)
}

/// The program of a server that has it, from its folder.
pub fn program(server_dir: &Path) -> Option<String> {
    home(server_dir)
        .join(SERVER)
        .is_file()
        .then(|| format!("{}/{SERVER}", own::HORIZON))
}

/// A folder that Horizon has used, even without its program.
pub(crate) fn was_here(server_dir: &Path) -> bool {
    program(server_dir).is_some()
        || (server_dir.join(SETTINGS).is_file() && server_dir.join(".horizon").is_dir())
}

/// How its file for this PC is called.
fn platform() -> Option<&'static str> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "horizon-windows-x64.zip",
        ("windows", "aarch64") => "horizon-windows-arm64.zip",
        ("macos", "x86_64") => "horizon-macos-x64.zip",
        ("macos", "aarch64") => "horizon-macos-arm64.zip",
        ("linux", "x86_64") => "horizon-server-linux-x86_64.tar.gz",
        ("android", "aarch64") => "fogat-horizon-arm64.tar.gz",
        _ => return None,
    })
}

#[derive(Deserialize)]
struct Release {
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
    /// `sha256:…`, computed by GitHub.
    digest: Option<String>,
}

#[derive(Deserialize)]
struct Sdk {
    build: SdkBuild,
}

#[derive(Deserialize)]
struct SdkBuild {
    game: String,
    date: String,
}

struct Build {
    minecraft: String,
    date: String,
    url: String,
    size: u64,
    sha256: String,
}

fn no_answer(err: impl std::fmt::Display) -> CoreError {
    CoreError::message(format!("Could not find Horizon on GitHub: {err}"))
}

pub(crate) fn not_ready(err: impl std::fmt::Display) -> CoreError {
    CoreError::message(format!("Could not prepare the server: {err}"))
}

/// Its address and hash; without a hash it is not downloaded.
fn asset_of<'a>(release: &'a Release, name: &str) -> Option<(&'a Asset, String)> {
    let asset = release.assets.iter().find(|asset| asset.name == name)?;
    let hash = asset.digest.as_deref()?.strip_prefix("sha256:")?;
    let valid = hash.len() == 64
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
        && asset.browser_download_url.starts_with(DOWNLOADS);
    valid.then(|| (asset, hash.to_ascii_lowercase()))
}

/// A word of theirs that ends up in a path or on the screen.
fn is_plain(text: &str) -> bool {
    !text.is_empty()
        && text.len() < 40
        && !text.starts_with('.')
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
}

/// The files of the game that a phone still has to get from a PC.
#[cfg(target_os = "android")]
pub fn missing_files(shared: &Path) -> Option<&'static str> {
    (!shared.join(phone::FILES).is_dir()).then_some(phone::FILES)
}

fn newest() -> Result<Build, CoreError> {
    let platform = platform().ok_or_else(|| {
        CoreError::message("Horizon does not work on the processor of this PC.".to_string())
    })?;
    if cfg!(target_os = "android") {
        return Ok(Build {
            minecraft: phone::MINECRAFT.to_string(),
            date: phone::DATE.to_string(),
            url: phone::URL.to_string(),
            size: phone::SIZE,
            sha256: phone::SHA256.to_string(),
        });
    }
    let client = http_client_with_timeout(30)?;
    let release: Release = client
        .get(RELEASE)
        .header("Accept", "application/vnd.github+json")
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(no_answer)?;
    let (asset, sha256) = asset_of(&release, platform).ok_or_else(|| no_answer(platform))?;
    let (sdk, _) = asset_of(&release, "sdk.json").ok_or_else(|| no_answer("sdk.json"))?;
    let sdk: Sdk = client
        .get(&sdk.browser_download_url)
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(no_answer)?;
    if !is_plain(&sdk.build.game) || !is_plain(&sdk.build.date) {
        return Err(no_answer("sdk.json"));
    }
    Ok(Build {
        minecraft: sdk.build.game,
        date: sdk.build.date,
        url: asset.browser_download_url.clone(),
        size: asset.size,
        sha256,
    })
}

/// The only version of Minecraft it is made for. `shared` is where Fogat keeps
/// what all its Horizon servers use.
pub fn versions(shared: &Path) -> Result<Vec<String>, CoreError> {
    let version = newest()?.minecraft;
    if !has_files_for(shared, &version) && copies_of(&version).is_empty() {
        return Err(no_copy(&version));
    }
    Ok(vec![version])
}

fn no_copy(version: &str) -> CoreError {
    if cfg!(target_os = "android") {
        return CoreError::message(
            "This phone does not have the files of the game yet. Get them from your PC."
                .to_string(),
        );
    }
    CoreError::message(format!(
        "Horizon uses the files of your own copy of Minecraft. Open Minecraft {version} once in your launcher on this PC and try again."
    ))
}

// ---- The person's own copy of the game ----

#[derive(Clone)]
struct GameCopy {
    client: PathBuf,
    libraries: PathBuf,
    assets: PathBuf,
}

/// Where the launchers keep the game, each with its usual folder.
fn launchers() -> Vec<PathBuf> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let mut all = Vec::new();
    let mut data = Vec::new();
    if cfg!(windows) {
        if let Some(roaming) = var("APPDATA") {
            all.push(roaming.join(".minecraft"));
            data.push(roaming);
        }
        if let Some(user) = var("USERPROFILE") {
            all.push(user.join("curseforge/minecraft/Install"));
        }
    } else if let Some(user) = var("HOME") {
        if cfg!(target_os = "macos") {
            let support = user.join("Library").join("Application Support");
            all.push(support.join("minecraft"));
            all.push(user.join("Documents/curseforge/minecraft/Install"));
            data.push(support);
        } else {
            all.push(user.join(".minecraft"));
            all.push(user.join(".var/app/com.mojang.Minecraft/.minecraft"));
            data.push(var("XDG_DATA_HOME").unwrap_or_else(|| user.join(".local/share")));
            data.push(user.join(".var/app/org.prismlauncher.PrismLauncher/data"));
        }
    }
    for base in data {
        for name in ["Orbiont/meta", "ModrinthApp/meta", "PrismLauncher"] {
            all.push(base.join(name));
        }
    }
    all
}

fn copy_in(launcher: &Path, version: &str) -> Option<GameCopy> {
    let prism = format!("com/mojang/minecraft/{version}/minecraft-{version}-client.jar");
    let client = [
        launcher.join(format!("versions/{version}/{version}.jar")),
        launcher.join("libraries").join(prism),
    ]
    .into_iter()
    .find(|jar| jar.is_file())?;
    let copy = GameCopy {
        client,
        libraries: launcher.join("libraries"),
        assets: launcher.join("assets"),
    };
    (copy.libraries.is_dir() && copy.assets.is_dir()).then_some(copy)
}

fn copies_of(version: &str) -> Vec<GameCopy> {
    launchers()
        .iter()
        .filter_map(|launcher| copy_in(launcher, version))
        .collect()
}

fn sha1_of(bytes: &[u8]) -> String {
    format!("{:x}", Sha1::digest(bytes))
}

#[derive(Deserialize)]
struct Lock {
    minecraft: Accepted,
}

/// Mojang has described the same version more than once, each time with other
/// libraries. These are the ones a build knows.
#[derive(Deserialize)]
struct Accepted {
    manifest_sha1: String,
    #[serde(default)]
    accepted_manifest_sha1: Vec<String>,
}

#[derive(Deserialize)]
struct Description {
    downloads: Jars,
    libraries: Vec<Library>,
}

#[derive(Deserialize)]
struct Library {
    downloads: Option<LibraryFiles>,
}

#[derive(Deserialize)]
struct LibraryFiles {
    artifact: Option<Artifact>,
}

#[derive(Deserialize)]
struct Artifact {
    path: String,
}

#[derive(Clone, Deserialize)]
struct Jars {
    client: Jar,
    server: Jar,
}

#[derive(Clone, Deserialize)]
struct Jar {
    sha1: String,
    size: u64,
    url: String,
}

/// Mojang's own descriptions of a version: launchers keep them changed.
fn descriptions(programs: &Path, version: &str) -> Result<Vec<(Vec<u8>, Description)>, CoreError> {
    let lock = std::fs::read(programs.join("research-lock.json")).map_err(not_ready)?;
    let accepted = serde_json::from_slice::<Lock>(&lock)
        .map_err(not_ready)?
        .minecraft;
    let failed = |err: String| {
        CoreError::message(format!(
            "Could not ask Mojang about Minecraft {version}: {err}"
        ))
    };
    let client = http_client_with_timeout(30)?;
    std::iter::once(accepted.manifest_sha1)
        .chain(accepted.accepted_manifest_sha1)
        .filter(|hash| hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(|hash| {
            let text = client
                .get(format!("{DESCRIPTIONS}{hash}/{version}.json"))
                .send()
                .and_then(|r| r.error_for_status())
                .and_then(|r| r.bytes())
                .map_err(|err| failed(err.to_string()))?;
            if sha1_of(&text) != hash {
                return Err(failed("SHA-1".to_string()));
            }
            let known = serde_json::from_slice(&text).map_err(|err| failed(err.to_string()))?;
            Ok((text.to_vec(), known))
        })
        .collect()
}

/// How many of its libraries a copy does not have. Some are of other systems.
fn missing_in(copy: &GameCopy, described: &Description) -> usize {
    described
        .libraries
        .iter()
        .filter_map(|library| library.downloads.as_ref()?.artifact.as_ref())
        .filter(|artifact| !copy.libraries.join(&artifact.path).is_file())
        .count()
}

// ---- What all the servers share ----

/// What a build says about itself.
#[derive(Deserialize)]
struct Abilities {
    minecraft: String,
    java_major: i64,
    schema: u32,
    output_version: u32,
}

#[cfg(target_os = "android")]
fn quiet(program: &Path) -> Command {
    crate::java::command(program)
}

/// What it needs from the system before it starts.
#[cfg(target_os = "android")]
pub(crate) fn make_room(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    let more = || {
        let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: it only fills that, and then reads it.
        unsafe {
            if libc::getrlimit(libc::RLIMIT_STACK, &mut limit) == 0 && limit.rlim_cur < STACK {
                limit.rlim_cur = limit.rlim_max.min(STACK);
                libc::setrlimit(libc::RLIMIT_STACK, &limit);
            }
        }
        // If it is not enough, Horizon says it better.
        Ok(())
    };
    // SAFETY: between the two programs it only makes those two calls.
    unsafe { command.pre_exec(more) };
}

#[cfg(not(target_os = "android"))]
fn quiet(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn abilities(program_dir: &Path) -> Result<Abilities, CoreError> {
    if cfg!(target_os = "android") {
        return phone_abilities().ok_or_else(|| not_ready(phone::FILES));
    }
    let output = quiet(&program_dir.join(PREPARE))
        .arg("--launch-api")
        .arg("--root")
        .arg(program_dir)
        .output()
        .map_err(not_ready)?;
    serde_json::from_slice(&output.stdout).map_err(not_ready)
}

/// Nobody asks it there: it comes without the program that would answer.
fn phone_abilities() -> Option<Abilities> {
    let mut words = phone::FILES.rsplit('-');
    Some(Abilities {
        output_version: words.next()?.parse().ok()?,
        schema: words.next()?.parse().ok()?,
        minecraft: words.next()?.to_string(),
        java_major: 0,
    })
}

/// The prepared files that a build reads: another one may need others.
fn files_name(of: &Abilities) -> String {
    format!("files-{}-{}-{}", of.minecraft, of.schema, of.output_version)
}

/// The name of such a folder, as somebody else says it.
pub(crate) fn is_files_name(name: &str) -> bool {
    is_plain(name) && name.starts_with("files-")
}

fn has_files_for(shared: &Path, version: &str) -> bool {
    if cfg!(target_os = "android") {
        return shared.join(phone::FILES).is_dir();
    }
    let start = format!("files-{version}-");
    std::fs::read_dir(shared).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().starts_with(&start))
    })
}

pub(crate) fn untar(archive: &Path, to: &Path) -> Result<(), CoreError> {
    let file = std::fs::File::open(archive).map_err(not_ready)?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
    std::fs::create_dir_all(to).map_err(not_ready)?;
    for entry in tar.entries().map_err(not_ready)? {
        // It says no to the ones that would end up outside.
        let inside = entry.and_then(|mut entry| entry.unpack_in(to));
        if !inside.map_err(not_ready)? {
            return Err(not_ready("tar"));
        }
    }
    Ok(())
}

/// The folder with the programs, which the archive has inside another one.
fn programs_in(unpacked: &Path) -> Option<PathBuf> {
    let inside = std::fs::read_dir(unpacked).ok()?.flatten();
    std::iter::once(unpacked.to_path_buf())
        .chain(inside.map(|entry| entry.path()))
        .find(|dir| PROGRAMS.iter().all(|name| dir.join(name).is_file()))
}

/// Downloads a build unless it is already here. Returns its folder.
fn fetch(
    build: &Build,
    shared: &Path,
    work: &Path,
    progress: ProgressCallback<'_>,
) -> Result<PathBuf, CoreError> {
    let ours = shared.join(format!("program-{}", &build.sha256[..12]));
    if ours.is_dir() {
        return Ok(ours);
    }
    progress(format!("Downloading Horizon {}…", build.date));
    let zipped = build.url.ends_with(".zip");
    let archive = work.join(if zipped { "build.zip" } else { "build.tar.gz" });
    download_file(
        &build.url,
        &archive,
        build.size,
        Some(&build.sha256),
        None,
        None,
        progress,
    )?;
    let unpacked = work.join("unpacked");
    if zipped {
        unzip_to(&archive, &unpacked)?;
    } else {
        untar(&archive, &unpacked)?;
    }
    let programs = programs_in(&unpacked).ok_or_else(|| not_ready(SERVER))?;
    // Only for those who develop it.
    let _ = std::fs::remove_dir_all(programs.join("tools"));
    #[cfg(unix)]
    for name in PROGRAMS {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(programs.join(name), std::fs::Permissions::from_mode(0o755))
            .map_err(not_ready)?;
    }
    std::fs::rename(&programs, &ours).map_err(not_ready)?;
    Ok(ours)
}

/// Finds or downloads the Java of a version, and returns its program.
pub type FindJava<'a> = dyn Fn(i64, ProgressCallback<'_>) -> Result<PathBuf, CoreError> + 'a;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Said {
    fraction: Option<f64>,
    error: Option<String>,
}

/// Prepares the files of the game from the person's copy, into `to`.
fn prepare(
    programs: &Path,
    needs: &Abilities,
    to: &Path,
    work: &Path,
    java: &FindJava<'_>,
    progress: ProgressCallback<'_>,
) -> Result<(), CoreError> {
    let version = &needs.minecraft;
    let copies = copies_of(version);
    if copies.is_empty() {
        return Err(no_copy(version));
    }
    let java = java(needs.java_major, progress)?;
    let java_home = java
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| not_ready("Java"))?;
    // The copy and the description that have the most in common. A copy that
    // was changed, by a mod for example, is not the game.
    let mut best: Option<(usize, GameCopy, Vec<u8>, Jars)> = None;
    let known = descriptions(programs, version)?;
    let hashes: Vec<_> = copies
        .iter()
        .map(|copy| crate::content::sha1_of(&copy.client).unwrap_or_default())
        .collect();
    for (text, described) in known {
        for (copy, hash) in copies.iter().zip(&hashes) {
            let missing = missing_in(copy, &described);
            let better = best.as_ref().is_none_or(|(least, ..)| missing < *least);
            if *hash == described.downloads.client.sha1 && better {
                let jars = described.downloads.clone();
                best = Some((missing, copy.clone(), text.clone(), jars));
            }
        }
    }
    let (_, copy, text, jars) = best.ok_or_else(|| no_copy(version))?;
    let described = work.join("version.json");
    std::fs::write(&described, text).map_err(not_ready)?;
    let server_jar = work.join("server.jar");
    progress(format!("Getting {} for Minecraft {version}…", "Vanilla"));
    download_file(
        &jars.server.url,
        &server_jar,
        jars.server.size,
        None,
        Some(&jars.server.sha1),
        None,
        progress,
    )?;

    progress("Preparing the files of the game…".to_string());
    let half = work.join("files");
    let mut child = quiet(&programs.join(PREPARE))
        .args(["--prepare", "--progress", "json", "--root"])
        .arg(programs)
        .arg("--output")
        .arg(&half)
        .arg("--server-jar")
        .arg(&server_jar)
        .arg("--version-json")
        .arg(&described)
        .arg("--client-jar")
        .arg(&copy.client)
        .arg("--libraries-dir")
        .arg(&copy.libraries)
        .arg("--assets-dir")
        .arg(&copy.assets)
        .arg("--java-home")
        .arg(java_home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(not_ready)?;
    let mut problem = None;
    if let Some(output) = child.stdout.take() {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if stopped() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(cancelled());
            }
            let said: Said = serde_json::from_str(&line).unwrap_or_default();
            if let Some(done) = said.fraction {
                let percentage = (done.clamp(0.0, 1.0) * 100.0) as u32;
                progress(format!("Preparing the files of the game… {percentage}%"));
            }
            problem = said.error.or(problem);
        }
    }
    let ended = child.wait().map_err(not_ready)?;
    if !ended.success() {
        let problem = problem.unwrap_or_else(|| ended.to_string());
        return Err(CoreError::message(format!(
            "Could not prepare the files of Minecraft {version}: {problem}"
        )));
    }
    std::fs::rename(&half, to).map_err(not_ready)
}

/// The same files in another place, without taking the room twice when the
/// disk allows it.
fn link_all(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        let what = entry.file_type()?;
        if what.is_dir() {
            link_all(&entry.path(), &dest)?;
        } else if what.is_file() && std::fs::hard_link(entry.path(), &dest).is_err() {
            std::fs::copy(entry.path(), &dest)?;
        }
    }
    Ok(())
}

/// What one installation needs for a while, and nobody after it.
struct Work(PathBuf);

impl Work {
    fn new(shared: &Path) -> Result<Self, CoreError> {
        let path = shared.join("work");
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).map_err(not_ready)?;
        Ok(Self(path))
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Installs or updates it. Returns its program, from the server's folder.
pub fn install(
    server_dir: &Path,
    minecraft: &str,
    shared: &Path,
    java: &FindJava<'_>,
    progress: ProgressCallback<'_>,
) -> Result<String, CoreError> {
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|broken| broken.into_inner());
    progress("Looking for Horizon…".to_string());
    let build = newest()?;
    if build.minecraft != minecraft {
        return Err(CoreError::message(format!(
            "Horizon is not available for Minecraft {minecraft}."
        )));
    }
    let work = Work::new(shared)?;
    let programs = fetch(&build, shared, &work.0, progress)?;
    let needs = abilities(&programs)?;
    if needs.minecraft != minecraft {
        return Err(not_ready(needs.minecraft));
    }
    let files = files_name(&needs);
    if !shared.join(&files).is_dir() {
        let prepared = prepare(
            &programs,
            &needs,
            &shared.join(&files),
            &work.0,
            java,
            progress,
        );
        // Its drafts, bigger than the result.
        let _ = std::fs::remove_dir_all(programs.join(".local"));
        prepared?;
    }

    let staging = Staging::new(server_dir)?;
    let new = staging.path.join("horizon");
    link_all(&programs, &new).map_err(not_ready)?;
    std::fs::write(new.join(FILES), &files).map_err(not_ready)?;
    if properties::eula_accepted(server_dir).is_none() {
        properties::write_eula(server_dir, false)?;
    }
    let ours = home(server_dir);
    if ours.exists() {
        std::fs::remove_dir_all(&ours).map_err(not_ready)?;
    }
    std::fs::rename(&new, &ours).map_err(not_ready)?;

    // Each server has its own: these are only to not download them again.
    for entry in std::fs::read_dir(shared).map_err(not_ready)?.flatten() {
        let old = entry.file_name().to_string_lossy().starts_with("program-");
        if old && entry.path() != programs {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    Ok(format!("{}/{SERVER}", own::HORIZON))
}

/// Another software takes its place.
pub fn leave(server_dir: &Path) {
    let _ = std::fs::remove_dir_all(home(server_dir));
}

// ---- Its settings ----

/// What it is told besides its settings. Fogat brings the new versions.
pub(crate) const ENVIRONMENT: [(&str, &str); 1] = [("HORIZON_NO_UPDATE_CHECK", "1")];

/// The program that it opens, for the one of Fogat that will be it.
#[cfg(target_os = "android")]
pub(crate) fn engine(server: &Path) -> PathBuf {
    server.with_file_name(GAME)
}

/// Puts in its settings what `server.properties` says, which is what Fogat and
/// everybody else changes: it writes that file from its own at every start.
/// The rest of its settings stay as they are.
pub fn before_start(server_dir: &Path, shared: &Path) -> Result<(), CoreError> {
    let missing =
        || CoreError::message("The server's program is missing; install it again.".to_string());
    let ours = home(server_dir);
    let name = std::fs::read_to_string(ours.join(FILES)).map_err(|_| missing())?;
    let files = shared.join(name.trim());
    if !is_plain(name.trim()) || !files.is_dir() {
        return Err(missing());
    }

    // It knows how to read them better than anybody.
    let draft = ours.join("settings");
    let _ = std::fs::remove_dir_all(&draft);
    std::fs::create_dir_all(&draft).map_err(not_ready)?;
    let said = read_theirs(server_dir, &draft, &ours.join(SERVER));
    let _ = std::fs::remove_dir_all(&draft);
    let theirs = said?;

    let path = server_dir.join(SETTINGS);
    let current = match std::fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => return Err(not_ready(err)),
    };
    let text = merged(current.as_deref(), &theirs, &files)?;
    if current.as_deref() != Some(text.as_str()) {
        properties::write_atomically(server_dir, SETTINGS, &text)?;
    }
    Ok(())
}

fn read_theirs(server_dir: &Path, draft: &Path, program: &Path) -> Result<String, CoreError> {
    let map = properties::read_properties(server_dir)?;
    let list = draft.join("server.properties");
    std::fs::write(&list, properties::text_of(&map)).map_err(not_ready)?;
    let output = quiet(program)
        .arg("--dir")
        .arg(draft)
        .arg("import")
        .arg(&list)
        .stdin(Stdio::null())
        .output()
        .map_err(not_ready)?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(CoreError::message(format!(
            "Horizon does not accept the properties of the server: {said}"
        )));
    }
    std::fs::read_to_string(draft.join(SETTINGS)).map_err(not_ready)
}

fn merged(current: Option<&str>, theirs: &str, files: &Path) -> Result<String, CoreError> {
    let read = |text: &str| {
        text.parse::<DocumentMut>()
            .map_err(|err| not_ready(format!("{SETTINGS}: {err}")))
    };
    let theirs = read(theirs)?;
    let mut settings = match current {
        Some(text) => read(text)?,
        None => {
            let mut new = theirs.clone();
            // Fogat makes the backups, opens it again when it closes by
            // itself and has a panel of its own.
            set(&mut new, "engine", "restart_on_crash", value(false));
            set(&mut new, "backups", "every", value("0"));
            set(&mut new, "panel", "bind", value(""));
            new
        }
    };
    for name in ["server", "world", "properties"] {
        for (key, item) in theirs
            .get(name)
            .and_then(Item::as_table)
            .into_iter()
            .flatten()
        {
            if let Some(new) = item.as_value() {
                set(&mut settings, name, key, value(new.clone()));
            }
        }
    }
    let files = files.to_string_lossy().into_owned();
    set(&mut settings, "engine", "resources", value(files));
    #[cfg(target_os = "android")]
    {
        // Its place changes each time the app is updated.
        let runner = crate::java::runner()?.to_string_lossy().into_owned();
        set(&mut settings, "engine", "path", value(runner));
        set(&mut settings, "engine", "low_memory", value(true));
    }
    Ok(settings.to_string())
}

/// Changes one, with the comment it had beside it.
fn set(settings: &mut DocumentMut, table: &str, key: &str, new: Item) {
    let table = settings
        .entry(table)
        .or_insert_with(|| Item::Table(Table::new()));
    let Some(table) = table.as_table_like_mut() else {
        return;
    };
    match (table.get_mut(key).and_then(Item::as_value_mut), new) {
        (Some(old), Item::Value(mut new)) => {
            *new.decor_mut() = old.decor().clone();
            *old = new;
        }
        (_, new) => {
            table.insert(key, new);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_build_with_its_hash_and_from_its_place() {
        let asset = |name: &str, url: &str, digest: Option<String>| Asset {
            name: name.to_string(),
            size: 1,
            browser_download_url: url.to_string(),
            digest,
        };
        let good = Some(format!("sha256:{}", "A".repeat(64)));
        let release = Release {
            assets: vec![
                asset("good", &format!("{DOWNLOADS}nightly/good"), good.clone()),
                asset("bare", &format!("{DOWNLOADS}nightly/bare"), None),
                asset("far", "https://example.com/far", good),
            ],
        };
        assert_eq!(asset_of(&release, "good").unwrap().1, "a".repeat(64));
        for name in ["bare", "far", "none"] {
            assert!(asset_of(&release, name).is_none(), "{name}");
        }
        assert!(is_plain("26.4.1") && is_plain("files-26.4.1-7-6"));
        for bad in ["", "..", "../a", "a/b", "a b"] {
            assert!(!is_plain(bad), "{bad}");
        }
    }

    #[test]
    fn finds_the_game_of_each_launcher() {
        let root = tempfile::tempdir().unwrap();
        let put = |path: &str| {
            let path = root.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        };
        put("usual/versions/26.4.1/26.4.1.jar");
        assert!(copy_in(&root.path().join("usual"), "26.4.1").is_none());
        put("usual/libraries/a.jar");
        put("usual/assets/indexes/36.json");
        put("prism/libraries/com/mojang/minecraft/26.4.1/minecraft-26.4.1-client.jar");
        put("prism/assets/indexes/36.json");
        for name in ["usual", "prism"] {
            let launcher = root.path().join(name);
            assert!(copy_in(&launcher, "26.4.1").is_some(), "{name}");
            assert!(copy_in(&launcher, "26.4").is_none(), "{name}");
        }
    }

    #[test]
    fn its_settings_follow_the_properties_and_keep_the_rest() {
        let theirs = "[server]\nport = 25570 # where\nmotd = \"Hi\"\n[world]\nname = \"w\"\n[properties]\nspawn-protection = 3\n[engine]\nresources = \"\"\nrestart_on_crash = true\n[backups]\nevery = \"6h\"\n[panel]\nbind = \"127.0.0.1:8130\"\n";
        let first = merged(None, theirs, Path::new("/files")).unwrap();
        for line in [
            "port = 25570 # where",
            "resources = \"/files\"",
            "restart_on_crash = false",
            "every = \"0\"",
            "bind = \"\"",
        ] {
            assert!(first.contains(line), "{line}: {first}");
        }
        let changed = first
            .replace("every = \"0\"", "every = \"1h\"")
            .replace("port = 25570", "port = 1");
        let again = merged(Some(&changed), theirs, Path::new("/other")).unwrap();
        assert!(again.contains("port = 25570 # where"), "{again}");
        assert!(again.contains("every = \"1h\""), "{again}");
        assert!(again.contains("resources = \"/other\""), "{again}");
        assert!(merged(Some("no = = toml"), theirs, Path::new("/f")).is_err());
    }

    #[test]
    fn a_phone_knows_which_files_it_reads() {
        let all = phone_abilities().unwrap();
        assert_eq!(files_name(&all), phone::FILES);
        assert_eq!(all.minecraft, phone::MINECRAFT);
        assert!(is_files_name(phone::FILES));
    }

    #[test]
    fn knows_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!was_here(dir.path()));
        let ours = home(dir.path());
        std::fs::create_dir_all(&ours).unwrap();
        std::fs::write(ours.join(SERVER), "x").unwrap();
        let program = program(dir.path()).unwrap();
        assert!(is_program(&dir.path().join(program)));
        leave(dir.path());
        assert!(!was_here(dir.path()));
        std::fs::write(dir.path().join(SETTINGS), "").unwrap();
        std::fs::create_dir(dir.path().join(".horizon")).unwrap();
        assert!(was_here(dir.path()));
    }
}
