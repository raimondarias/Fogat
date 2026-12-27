//! Soulshale: a Java Edition server written in Rust by its own project
//! (Apache 2.0). It is one program that needs no Java, reads the same files as
//! the official server and is still a beta.

use crate::content::Staging;
use crate::downloads::{download_file, http_client_with_timeout};
use crate::mcjars::ProgressCallback;
use crate::{properties, CoreError};
use serde::Deserialize;
use std::path::Path;

pub const KIND: &str = "Soulshale";
/// Fogat's name for it, the same after every update.
const PROGRAM: &str = if cfg!(windows) {
    "soulshale.exe"
} else {
    "soulshale"
};
const RELEASES: &str = "https://api.github.com/repos/hthoene/soulshale/releases?per_page=100";
const DOWNLOADS: &str = "https://github.com/hthoene/soulshale/releases/download/";
pub(crate) const SETTINGS: &str = "soulshale.toml";
/// The worlds stay in Minecraft's own format: its own one is smaller, but
/// neither Fogat nor the game nor other servers could open it. Its plugins are
/// off until someone adds one: those of a server that was Paper are Java ones,
/// and make it download more programs.
const FIRST_SETTINGS: &str = "\
profile = \"balanced\"

[storage]
world-format = \"anvil\"

[plugins]
enabled = false
";

/// Whether this program is it, and not a Java.
pub(crate) fn is_program(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == PROGRAM)
}

/// The program of a server that has it.
pub fn program(server_dir: &Path) -> Option<&'static str> {
    server_dir.join(PROGRAM).is_file().then_some(PROGRAM)
}

/// The one for hostings, which know how to start a jar: it is a small Java
/// program with the real one inside. Theirs are all of this kind.
const HOSTING: &str = "linux-x86_64.jar";
/// What loads the plugins that are not its own. It is of one system and is
/// downloaded again where it is missing.
const LOADERS: [&str; 2] = ["plugins/wasm", "plugins/openbukkit"];
const VOICE: &str = "plugins/soulshale-voice/config.toml";

/// How its files for this PC end.
fn platform() -> Option<&'static str> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "windows-x86_64.exe",
        ("macos", "x86_64") => "macos-x86_64",
        ("macos", "aarch64") => "macos-aarch64",
        // The others cannot load plugins without downloading these.
        ("linux", "x86_64") => "linux-x86_64-gnu",
        ("linux", "aarch64") => "linux-aarch64-gnu",
        _ => return None,
    })
}

/// Why this PC cannot run it, if it cannot.
pub fn problem() -> Option<&'static str> {
    platform()
        .is_none()
        .then_some("Soulshale does not work on the processor of this PC.")
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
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

/// What has to be downloaded for one version of Minecraft.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Build {
    minecraft: String,
    /// Its own version, such as `0.1.0-beta.39`.
    version: String,
    url: String,
    size: u64,
    sha256: String,
}

fn no_answer(err: impl std::fmt::Display) -> CoreError {
    CoreError::message(format!("Could not find Soulshale on GitHub: {err}"))
}

/// The newest build of every version of Minecraft, in the order they came out.
/// Tags are `v0.1.0-beta.39+mc26.4.1`; the ones for testing are `dev-…`.
/// With `only`, the ones of that version of its own.
fn builds_in(releases: &[Release], platform: &str, only: Option<&str>) -> Vec<Build> {
    let mut builds: Vec<Build> = Vec::new();
    for release in releases.iter().filter(|r| !r.draft) {
        let Some((version, minecraft)) = release
            .tag_name
            .strip_prefix('v')
            .and_then(|tag| tag.split_once("+mc"))
        else {
            continue;
        };
        let valid = |text: &str| {
            !text.is_empty()
                && text
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        };
        if !valid(version)
            || !valid(minecraft)
            || only.is_some_and(|only| only != version)
            || builds.iter().any(|build| build.minecraft == minecraft)
        {
            continue;
        }
        let name = format!("soulshale-{version}-mc{minecraft}-{platform}");
        let Some(asset) = release.assets.iter().find(|asset| asset.name == name) else {
            continue;
        };
        // Without its hash it is not downloaded.
        let sha256 = asset
            .digest
            .as_deref()
            .and_then(|digest| digest.strip_prefix("sha256:"))
            .filter(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()));
        if let (Some(sha256), true) = (sha256, asset.browser_download_url.starts_with(DOWNLOADS)) {
            builds.push(Build {
                minecraft: minecraft.to_string(),
                version: version.to_string(),
                url: asset.browser_download_url.clone(),
                size: asset.size,
                sha256: sha256.to_ascii_lowercase(),
            });
        }
    }
    builds
}

fn releases() -> Result<Vec<Release>, CoreError> {
    http_client_with_timeout(30)?
        .get(RELEASES)
        .header("Accept", "application/vnd.github+json")
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(no_answer)
}

fn builds() -> Result<Vec<Build>, CoreError> {
    let platform =
        platform().ok_or_else(|| CoreError::message(problem().unwrap_or_default().to_string()))?;
    let builds = builds_in(&releases()?, platform, None);
    if builds.is_empty() {
        return Err(no_answer("-"));
    }
    Ok(builds)
}

/// The versions of Minecraft it has, newest first.
pub fn versions() -> Result<Vec<String>, CoreError> {
    Ok(builds()?.into_iter().map(|build| build.minecraft).collect())
}

/// Installs or updates it. Returns its program.
pub fn install(
    server_dir: &Path,
    minecraft: &str,
    progress: ProgressCallback<'_>,
) -> Result<String, CoreError> {
    progress("Looking for Soulshale…".to_string());
    let build = builds()?
        .into_iter()
        .find(|build| build.minecraft == minecraft)
        .ok_or_else(|| not_for(minecraft))?;
    let staging = Staging::new(server_dir)?;
    let new = staging.path.join(PROGRAM);
    progress(format!("Downloading Soulshale {}…", build.version));
    download_file(
        &build.url,
        &new,
        build.size,
        Some(&build.sha256),
        None,
        None,
        progress,
    )?;
    let not_ready =
        |err: std::io::Error| CoreError::message(format!("Could not prepare the server: {err}"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755))
            .map_err(not_ready)?;
    }
    if !server_dir.join(SETTINGS).exists() {
        properties::write_atomically(server_dir, SETTINGS, FIRST_SETTINGS)?;
    }
    if properties::eula_accepted(server_dir).is_none() {
        properties::write_eula(server_dir, false)?;
    }
    std::fs::rename(&new, server_dir.join(PROGRAM)).map_err(not_ready)?;
    Ok(PROGRAM.to_string())
}

fn not_for(minecraft: &str) -> CoreError {
    CoreError::message(format!(
        "Soulshale is not available for Minecraft {minecraft}."
    ))
}

/// The version of its own that a server has, such as `0.1.0-beta.40`.
fn own_version(server_dir: &Path) -> Option<String> {
    let mut command = std::process::Command::new(server_dir.join(program(server_dir)?));
    command.arg("version").current_dir(server_dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    version_said(&String::from_utf8_lossy(&command.output().ok()?.stdout))
}

fn version_said(said: &str) -> Option<String> {
    let rest = said.trim_start().strip_prefix("Soulshale ")?;
    rest.split_whitespace().next().map(str::to_string)
}

/// Downloads to `jar` the one for a hosting. It is the same version that is
/// here, because some plugins are made for only one; or else the newest.
pub(crate) fn for_hosting(
    server_dir: &Path,
    minecraft: &str,
    jar: &Path,
    progress: ProgressCallback<'_>,
) -> Result<(), CoreError> {
    progress("Looking for Soulshale…".to_string());
    let releases = releases()?;
    let find = |only: Option<&str>| {
        builds_in(&releases, HOSTING, only)
            .into_iter()
            .find(|build| build.minecraft == minecraft)
    };
    let build = own_version(server_dir)
        .and_then(|version| find(Some(&version)))
        .or_else(|| find(None))
        .ok_or_else(|| not_for(minecraft))?;
    progress(format!("Downloading Soulshale {}…", build.version));
    download_file(
        &build.url,
        jar,
        build.size,
        Some(&build.sha256),
        None,
        None,
        progress,
    )
}

/// Whether a file, named from the folder of the server, only works on this PC.
pub(crate) fn only_here(name: &str) -> bool {
    if name == PROGRAM || name.starts_with(".soulshale/") {
        return true;
    }
    name.rsplit_once('/').is_some_and(|(folder, file)| {
        LOADERS.contains(&folder)
            && (file == "plugin.toml"
                || [".dylib", ".so", ".dll"]
                    .iter()
                    .any(|end| file.ends_with(end)))
    })
}

pub(crate) fn is_voice(name: &str) -> bool {
    name == VOICE
}

/// Its voice chat through the port of the game, the only one a hosting opens.
pub(crate) fn voice_on_game_port(text: &str) -> String {
    let mut done = false;
    let lines: Vec<&str> = text
        .lines()
        .map(|line| {
            let port = line
                .split_once('=')
                .is_some_and(|(key, _)| key.trim() == "port");
            if port && !done {
                done = true;
                "port = -1"
            } else {
                line
            }
        })
        .collect();
    lines.join("\n") + "\n"
}

/// Another software takes its place: its program would only confuse.
pub fn leave(server_dir: &Path) {
    let _ = std::fs::remove_file(server_dir.join(PROGRAM));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, digest: Option<&str>, host: &str) -> Release {
        let version = tag.trim_start_matches('v').replace("+mc", "-mc");
        Release {
            tag_name: tag.to_string(),
            draft: false,
            assets: ["linux-x86_64.tar.xz", "linux-x86_64-gnu", "linux-x86_64"]
                .map(|end| Asset {
                    name: format!("soulshale-{version}-{end}"),
                    size: 5,
                    browser_download_url: format!("{host}{tag}/{end}"),
                    digest: digest.map(str::to_string),
                })
                .into(),
        }
    }

    #[test]
    fn takes_the_newest_build_of_each_minecraft() {
        let good = format!("sha256:{}", "a".repeat(64));
        let good = Some(good.as_str());
        let all = [
            release("dev-20261226-0000", good, DOWNLOADS),
            release("v0.1.0-beta.40+mc26.4.1", None, DOWNLOADS),
            release("v0.1.0-beta.39+mc26.4.1", good, DOWNLOADS),
            release("v0.1.0-beta.38+mc26.4.1", good, DOWNLOADS),
            release("v0.1.0-beta.34+mc26.4", good, DOWNLOADS),
            release("v0.1.0-beta.20+mc26.3", good, "https://example.com/"),
            release("v0.1.0-beta.19+mc../..", good, DOWNLOADS),
        ];
        let old = builds_in(&all, "linux-x86_64", Some("0.1.0-beta.38"));
        assert_eq!(old.len(), 1);
        assert_eq!(old[0].version, "0.1.0-beta.38");
        let found = builds_in(&all, "linux-x86_64", None);
        let found: Vec<_> = found
            .iter()
            .map(|b| (b.minecraft.as_str(), b.version.as_str(), b.url.as_str()))
            .collect();
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!((found[0].0, found[0].1), ("26.4.1", "0.1.0-beta.39"));
        assert!(found[0].2.ends_with("/linux-x86_64"));
        assert_eq!((found[1].0, found[1].1), ("26.4", "0.1.0-beta.34"));
        assert!(builds_in(&[release("v1+mc1", good, DOWNLOADS)], "windows", None).is_empty());
    }

    #[test]
    fn a_hosting_gets_what_works_there() {
        assert_eq!(
            version_said("Soulshale 0.1.0-beta.40 (Minecraft 26.4.1, 57dfab0)\nby").as_deref(),
            Some("0.1.0-beta.40")
        );
        assert_eq!(version_said("error"), None);
        for mine in [
            PROGRAM,
            ".soulshale/bin/a",
            "plugins/wasm/plugin.toml",
            "plugins/wasm/libsoulshale_wasm.dylib",
        ] {
            assert!(only_here(mine), "{mine}");
        }
        for sent in [
            "soulshale.toml",
            "plugins/a.soul",
            "plugins/wasm/a.wasm",
            "plugins/wasm/permissions.toml",
            "plugins/wasm/files.toml",
            "plugins/other/plugin.toml",
        ] {
            assert!(!only_here(sent), "{sent}");
        }
        assert_eq!(
            voice_on_game_port("# port = 1\nport = 27957\n[x]\nport = 5\n"),
            "# port = 1\nport = -1\n[x]\nport = 5\n"
        );
    }

    #[test]
    #[ignore = "uses the network"]
    fn downloads_the_one_for_hostings() {
        let dir = tempfile::tempdir().unwrap();
        let version = versions().unwrap().remove(0);
        let jar = dir.path().join("server.jar");
        for_hosting(dir.path(), &version, &jar, &mut |_| {}).unwrap();
        assert!(std::fs::read(&jar).unwrap().starts_with(b"PK"));
    }

    /// Downloads the real one: `cargo test -- --ignored installs_the_real`.
    #[test]
    #[ignore = "uses the network"]
    fn installs_the_real_one() {
        let dir = tempfile::tempdir().unwrap();
        let version = versions().unwrap().remove(0);
        std::fs::write(dir.path().join("eula.txt"), "eula=true\n").unwrap();
        let name = install(dir.path(), &version, &mut |_| {}).unwrap();
        assert_eq!(program(dir.path()), Some(name.as_str()));
        let said = std::process::Command::new(dir.path().join(&name))
            .arg("version")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&said.stdout).into_owned();
        assert!(said.contains(&version), "{said}");
        assert_eq!(properties::eula_accepted(dir.path()), Some(true));
        // An update leaves the person's settings alone.
        std::fs::write(dir.path().join(SETTINGS), "mine = 1\n").unwrap();
        install(dir.path(), &version, &mut |_| {}).unwrap();
        let settings = std::fs::read_to_string(dir.path().join(SETTINGS)).unwrap();
        assert_eq!(settings, "mine = 1\n");
    }
}
