//! Bedrock players in a Java server: Geyser translates what they send and
//! Floodgate lets them in without a Java account.

use crate::content::{self, InstallOutcome};
use crate::downloads::{download_file, http_client_with_timeout};
use crate::mcjars::ProgressCallback;
use crate::modrinth::{self, VersionInfo};
use crate::{properties, soulshale, CoreError, InstalledModRecord};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const GEYSER: &str = "wKkoqHrH";
const FLOODGATE: &str = "bWrNNfkb";
const VIAVERSION: &str = "P1OZGk5p";
/// The one that consoles and phones try on their own.
const FIRST_PORT: u16 = 19132;
/// Fogat's agent, which brings the players that come through xero.lol.
const OWN_PROXY: &str = "127.0.0.1";

struct Platform {
    folder: &'static str,
    config: &'static str,
    loader: &'static str,
    /// How the files of each project start, in lowercase.
    geyser: &'static str,
    floodgate: &'static str,
}

fn platform(kind: &str) -> Option<Platform> {
    Some(match kind {
        "Paper" | "Purpur" | "Leaf" | "Spigot" => Platform {
            folder: "plugins",
            config: "plugins/Geyser-Spigot",
            loader: "paper",
            geyser: "geyser-spigot",
            floodgate: "floodgate-spigot",
        },
        "Fabric" => Platform {
            folder: "mods",
            config: "config/Geyser-Fabric",
            loader: "fabric",
            geyser: "geyser-fabric",
            floodgate: "floodgate-fabric",
        },
        "NeoForge" => Platform {
            folder: "mods",
            config: "config/Geyser-NeoForge",
            loader: "neoforge",
            geyser: "geyser-neoforge",
            floodgate: "floodgate-neoforge",
        },
        _ => return None,
    })
}

/// `1.20.5` as numbers. Snapshots have none.
fn numbers(version: &str) -> Option<Vec<u32>> {
    version.split('.').map(|n| n.parse().ok()).collect()
}

/// Why this server can never have Bedrock players, without asking anyone.
pub fn problem(kind: &str, version: &str) -> Option<String> {
    if platform(kind).is_none() {
        return Some(
            "Bedrock players can only join Paper, Purpur, Fabric and NeoForge servers.".into(),
        );
    }
    (numbers(version).is_none_or(|v| v < vec![1, 20, 5]))
        .then(|| "Bedrock players need a server with Minecraft 1.20.5 or newer.".into())
}

/// Files in the content folder that start like this, on or off.
fn files_of(server_dir: &Path, folder: &str, start: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(server_dir.join(folder)) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|name| content::is_content(name) && name.to_ascii_lowercase().starts_with(start))
        .collect()
}

pub fn is_enabled(server_dir: &Path) -> bool {
    ["Paper", "Leaf", "Spigot", "Fabric", "NeoForge"]
        .iter()
        .filter_map(|kind| platform(kind))
        .any(|p| {
            files_of(server_dir, p.folder, p.geyser)
                .iter()
                .any(|name| content::is_enabled(name))
        })
}

/// Moves Geyser to another port, whether it is on or off.
pub(crate) fn move_port(server_dir: &Path, port: u16) -> Result<(), CoreError> {
    for parent in ["plugins", "config"] {
        let Ok(entries) = std::fs::read_dir(server_dir.join(parent)) else {
            continue;
        };
        for entry in entries.flatten() {
            if !entry.file_name().to_string_lossy().starts_with("Geyser-") {
                continue;
            }
            let folder = entry.path();
            let Ok(config) = std::fs::read_to_string(folder.join("config.yml")) else {
                continue;
            };
            if port_in(&config).is_some() {
                let config = with_port(&config, port);
                properties::write_atomically(&folder, "config.yml", &config)?;
            }
        }
    }
    Ok(())
}

pub(crate) fn configured_port(server_dir: &Path) -> Option<u16> {
    let found = ["plugins", "config"].iter().find_map(|parent| {
        let entries = std::fs::read_dir(server_dir.join(parent)).ok()?;
        entries.flatten().find_map(|e| {
            let named = e.file_name().to_string_lossy().starts_with("Geyser-");
            named.then(|| std::fs::read_to_string(e.path().join("config.yml")).ok())?
        })
    })?;
    port_in(&found)
}

/// The port where a Java server waits for Bedrock players, when it takes them:
/// with Geyser, or by itself.
pub fn bedrock_port(server_dir: &Path) -> Option<u16> {
    if soulshale::program(server_dir).is_some() {
        return soulshale::bedrock_port(server_dir);
    }
    configured_port(server_dir).filter(|_| is_enabled(server_dir))
}

/// `port` inside the `bedrock` block. With the Java server's own port Geyser
/// cannot listen for the current game versions, so there is none to offer.
fn port_in(config: &str) -> Option<u16> {
    if get(config, &["bedrock", "clone-remote-port"]).as_deref() == Some("true") {
        return None;
    }
    get(config, &["bedrock", "port"])?
        .parse()
        .ok()
        .filter(|p| *p > 0)
}

// ---- Geyser's YAML: only its keys are touched, never its comments ----

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn is_text(line: &str) -> bool {
    !line.trim().is_empty() && !line.trim_start().starts_with('#')
}

/// Lines `(start, end)` that belong to the key found at `at`.
fn inside(lines: &[String], at: usize) -> (usize, usize) {
    let depth = indent(&lines[at]);
    let end = (at + 1..lines.len())
        .find(|&i| {
            is_text(&lines[i])
                && (indent(&lines[i]) < depth
                    || (indent(&lines[i]) == depth && !lines[i].trim_start().starts_with("- ")))
        })
        .unwrap_or(lines.len());
    (at + 1, end)
}

/// Follows the keys as far as they exist: how many, and the last one's line.
fn find(lines: &[String], path: &[&str]) -> (usize, Option<usize>) {
    let (mut range, mut last) = ((0, lines.len()), None);
    for (found, key) in path.iter().enumerate() {
        let depth = (range.0..range.1)
            .find(|&i| is_text(&lines[i]))
            .map(|i| indent(&lines[i]));
        let at = (range.0..range.1).find(|&i| {
            is_text(&lines[i])
                && Some(indent(&lines[i])) == depth
                && lines[i]
                    .trim_start()
                    .strip_prefix(key)
                    .is_some_and(|rest| rest.starts_with(':'))
        });
        let Some(at) = at else { return (found, last) };
        range = inside(lines, at);
        last = Some(at);
    }
    (path.len(), last)
}

fn split(config: &str) -> Vec<String> {
    config.lines().map(str::to_string).collect()
}

/// A value, without its comment. A list comes with one item per line.
fn get(config: &str, path: &[&str]) -> Option<String> {
    let lines = split(config);
    let (found, at) = find(&lines, path);
    let at = at.filter(|_| found == path.len())?;
    let value = lines[at].split_once(':')?.1;
    let value = value.split(" #").next().unwrap_or_default().trim();
    if !value.is_empty() {
        return Some(value.to_string());
    }
    let (start, end) = inside(&lines, at);
    let items: Vec<&str> = lines[start..end]
        .iter()
        .filter(|l| is_text(l))
        .map(|l| l.trim())
        .collect();
    Some(items.join("\n"))
}

fn set(config: &str, path: &[&str], value: &str) -> String {
    let mut lines = split(config);
    let (found, at) = find(&lines, path);
    match at {
        Some(at) if found == path.len() => {
            let (start, end) = inside(&lines, at);
            // What follows its last item are comments about the next key.
            let used = (start..end).rev().find(|&i| is_text(&lines[i]));
            if let Some(last) = used {
                lines.drain(start..=last);
            }
            let key = lines[at].split(':').next().unwrap_or_default().to_string();
            lines[at] = format!("{key}: {value}");
        }
        _ => {
            let (start, mut depth) = match at {
                Some(at) => {
                    let (start, end) = inside(&lines, at);
                    let child = (start..end).find(|&i| is_text(&lines[i]));
                    let depth = child.map_or(indent(&lines[at]) + 2, |i| indent(&lines[i]));
                    (start, depth)
                }
                None => (lines.len(), 0),
            };
            let mut new = Vec::new();
            for (i, key) in path[found..].iter().enumerate() {
                let end = if found + i + 1 == path.len() {
                    format!(" {value}")
                } else {
                    String::new()
                };
                new.push(format!("{}{key}:{end}", " ".repeat(depth)));
                depth += 2;
            }
            lines.splice(start..start, new);
        }
    }
    lines.join("\n") + "\n"
}

/// What Geyser needs for Floodgate and for players that come through Fogat.
/// It fills in the rest of the file by itself.
fn configure(config: &str, port: u16) -> String {
    let mut text = set(config, &["bedrock", "port"], &port.to_string());
    if get(&text, &["bedrock", "clone-remote-port"]).is_some() {
        text = set(&text, &["bedrock", "clone-remote-port"], "false");
    }
    text = set(&text, &["java", "auth-type"], "floodgate");
    let proxies = ["advanced", "bedrock", "signaling-trusted-proxies"];
    let current = get(&text, &proxies).unwrap_or_default();
    let mut list: Vec<&str> = current
        .split([',', '\n'])
        .map(|item| item.trim_matches(|c: char| c.is_whitespace() || "[]-\"'".contains(c)))
        .filter(|item| !item.is_empty())
        .collect();
    if !list.contains(&OWN_PROXY) {
        list.push(OWN_PROXY);
        text = set(&text, &proxies, &serde_json::json!(list).to_string());
    }
    set(
        &text,
        &["advanced", "bedrock", "prefer-signaling-proxy-address"],
        "true",
    )
}

/// Whether a file of the server, named with `/`, is Geyser's settings.
pub(crate) fn is_config(name: &str) -> bool {
    let parts: Vec<&str> = name.split('/').collect();
    matches!(parts[..], ["plugins" | "config", folder, "config.yml"] if folder.starts_with("Geyser-"))
}

/// The settings for another machine, where the proxy of this PC is not used.
pub(crate) fn with_port(config: &str, port: u16) -> String {
    let mut text = set(config, &["bedrock", "port"], &port.to_string());
    if get(&text, &["bedrock", "clone-remote-port"]).is_some() {
        text = set(&text, &["bedrock", "clone-remote-port"], "false");
    }
    text
}

/// A port that no server of this PC has and nobody is using.
fn choose_port(current: Option<u16>, taken: &[u16]) -> Result<u16, CoreError> {
    let free = |port: &u16| {
        !taken.contains(port)
            && std::net::TcpListener::bind(("0.0.0.0", *port)).is_ok()
            && std::net::UdpSocket::bind(("0.0.0.0", *port)).is_ok()
    };
    current
        .into_iter()
        .chain(FIRST_PORT..FIRST_PORT + 200)
        .find(free)
        .ok_or_else(|| {
            CoreError::message("There is no free port for Bedrock players on this PC.".into())
        })
}

/// Versions of what is installed, chosen before anything changes.
struct Choice {
    geyser: VersionInfo,
    /// In plugin servers it comes from GeyserMC instead of Modrinth.
    floodgate: Option<VersionInfo>,
    /// Lets the newest Java version in, which is what Geyser plays as.
    viaversion: Option<VersionInfo>,
}

fn choose(kind: &str, version: &str, loader: &str) -> Result<Choice, CoreError> {
    let not_yet = || {
        CoreError::message(format!(
            "Geyser does not support Minecraft {version} yet. Try again in a few days."
        ))
    };
    let geyser = modrinth::all_versions(GEYSER, &[loader])?
        .into_iter()
        .next()
        .ok_or_else(not_yet)?;
    let newest = geyser
        .game_versions
        .iter()
        .max_by_key(|v| numbers(v))
        .cloned()
        .ok_or_else(not_yet)?;
    let is_newest = geyser.game_versions.iter().any(|v| v == version);
    if numbers(version) > numbers(&newest) {
        return Err(not_yet());
    }
    if loader != "paper" {
        // An older Geyser would install, but today's Bedrock could not join.
        if !is_newest {
            return Err(CoreError::message(format!(
                "On {kind}, Bedrock players need Minecraft {newest}. Change the version of this server or use Paper."
            )));
        }
        let floodgate = modrinth::project_versions(FLOODGATE, version, &[loader])?
            .into_iter()
            .next()
            .ok_or_else(not_yet)?;
        return Ok(Choice {
            geyser,
            floodgate: Some(floodgate),
            viaversion: None,
        });
    }
    let viaversion = if version == newest {
        None
    } else {
        let mut fitting = modrinth::project_versions(VIAVERSION, &newest, &[loader])?;
        let stable = fitting.iter().position(|v| v.version_type == "release");
        if fitting.is_empty() {
            return Err(not_yet());
        }
        Some(fitting.swap_remove(stable.unwrap_or(0)))
    };
    Ok(Choice {
        geyser,
        floodgate: None,
        viaversion,
    })
}

#[derive(Deserialize)]
struct OfficialBuild {
    version: String,
    build: u32,
    downloads: HashMap<String, OfficialFile>,
}

#[derive(Deserialize)]
struct OfficialFile {
    name: String,
    sha256: String,
}

const FLOODGATE_API: &str = "https://download.geysermc.org/v2/projects/floodgate/versions";

fn latest_floodgate() -> Result<OfficialBuild, CoreError> {
    http_client_with_timeout(30)?
        .get(format!("{FLOODGATE_API}/latest/builds/latest"))
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(|err| CoreError::message(format!("Could not reach GeyserMC: {err}")))
}

/// Floodgate for plugin servers, which its authors only publish on their site.
fn download_floodgate(
    dest_dir: &Path,
    progress: ProgressCallback<'_>,
) -> Result<String, CoreError> {
    let build = latest_floodgate()?;
    let file = build
        .downloads
        .get("spigot")
        .filter(|f| {
            f.name.to_ascii_lowercase().starts_with("floodgate-spigot")
                && !f.name.contains(['/', '\\'])
        })
        .ok_or_else(|| CoreError::message("GeyserMC has no Floodgate for this server.".into()))?;
    progress(format!("Downloading {}…", file.name));
    let mut url = reqwest::Url::parse(FLOODGATE_API)
        .map_err(|err| CoreError::message(format!("Could not reach GeyserMC: {err}")))?;
    if let Ok(mut path) = url.path_segments_mut() {
        path.extend([
            &build.version,
            "builds",
            &build.build.to_string(),
            "downloads",
            "spigot",
        ]);
    }
    download_file(
        url.as_str(),
        &dest_dir.join(&file.name),
        0,
        Some(&file.sha256),
        None,
        None,
        progress,
    )?;
    Ok(file.name.clone())
}

fn sha256_of(path: &Path) -> Result<String, CoreError> {
    use sha2::Digest;
    let failed =
        |err: std::io::Error| CoreError::message(format!("Could not read a server file: {err}"));
    let mut hasher = sha2::Sha256::new();
    std::io::copy(&mut std::fs::File::open(path).map_err(failed)?, &mut hasher).map_err(failed)?;
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Whether `enable` would bring something newer than what is in place.
pub fn has_update(server_dir: &Path, kind: &str, version: &str) -> Result<bool, CoreError> {
    let Some(platform) = platform(kind) else {
        return Ok(false);
    };
    let choice = choose(kind, version, platform.loader)?;
    let folder = server_dir.join(platform.folder);
    // The files are compared, not their names: some never carry the version.
    let in_place = |start: &str, wanted: &VersionInfo| -> Result<bool, CoreError> {
        for name in files_of(server_dir, platform.folder, start) {
            let hash = content::sha1_of(&folder.join(name))?;
            let same = |h: &String| h.eq_ignore_ascii_case(&hash);
            if wanted
                .files
                .iter()
                .any(|f| f.hashes.sha1.as_ref().is_some_and(same))
            {
                return Ok(true);
            }
        }
        Ok(false)
    };
    if !in_place(platform.geyser, &choice.geyser)? {
        return Ok(true);
    }
    if let Some(viaversion) = &choice.viaversion {
        if !in_place("viaversion-", viaversion)? {
            return Ok(true);
        }
    }
    if let Some(floodgate) = &choice.floodgate {
        return Ok(!in_place(platform.floodgate, floodgate)?);
    }
    let build = latest_floodgate()?;
    let Some(file) = build.downloads.get("spigot") else {
        return Ok(false);
    };
    for name in files_of(server_dir, platform.folder, platform.floodgate) {
        if sha256_of(&folder.join(name))?.eq_ignore_ascii_case(&file.sha256) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Installs or updates what Bedrock players need and sets it up. `taken` are
/// the ports of every server of this PC, except this one's own for Bedrock.
/// `save` keeps each file that is in place, whatever happens to the next one.
pub fn enable(
    server_dir: &Path,
    kind: &str,
    version: &str,
    mut installed: Vec<InstalledModRecord>,
    taken: &[u16],
    progress: ProgressCallback<'_>,
    save: &mut dyn FnMut(&InstallOutcome) -> Result<(), CoreError>,
) -> Result<u16, CoreError> {
    if let Some(problem) = problem(kind, version) {
        return Err(CoreError::message(problem));
    }
    let Some(platform) = platform(kind) else {
        return Err(CoreError::message(format!("Unknown server type: {kind}")));
    };
    let port = choose_port(configured_port(server_dir), taken)?;
    progress("Looking for the newest Geyser…".into());
    let choice = choose(kind, version, platform.loader)?;
    let folder = server_dir.join(platform.folder);

    let mut put = |start: &str,
                   version_info: &VersionInfo,
                   progress: ProgressCallback<'_>|
     -> Result<(), CoreError> {
        let mut outcome = content::install_version(
            server_dir,
            kind,
            version_info,
            version,
            None,
            &installed,
            progress,
        )?;
        let new = outcome.files[0].file_name.clone();
        outcome.replaced.extend(remove_others(
            &folder,
            platform.folder,
            server_dir,
            start,
            &new,
        )?);
        installed.retain(|row| {
            !outcome.replaced.contains(&row.file_name)
                && !outcome.files.iter().any(|f| f.file_name == row.file_name)
        });
        installed.extend(outcome.files.iter().cloned());
        save(&outcome)
    };
    if let Some(viaversion) = &choice.viaversion {
        put("viaversion-", viaversion, &mut *progress)?;
    }
    if let Some(floodgate) = &choice.floodgate {
        put(platform.floodgate, floodgate, &mut *progress)?;
    } else {
        let name = download_floodgate(&folder, &mut *progress)?;
        remove_others(
            &folder,
            platform.folder,
            server_dir,
            platform.floodgate,
            &name,
        )?;
    }
    // Geyser goes last: without the rest, Bedrock players could not join.
    let config_dir = server_dir.join(platform.config);
    std::fs::create_dir_all(&config_dir)
        .map_err(|err| CoreError::message(format!("Could not create the content folder: {err}")))?;
    let path = config_dir.join("config.yml");
    let current = if path.exists() {
        std::fs::read_to_string(&path)
            .map_err(|err| CoreError::message(format!("Could not read a server file: {err}")))?
    } else {
        String::new()
    };
    properties::write_atomically(&config_dir, "config.yml", &configure(&current, port))?;
    put(platform.geyser, &choice.geyser, progress)?;
    Ok(port)
}

/// Older copies of the same plugin, which the server would load as well.
fn remove_others(
    folder: &Path,
    folder_name: &str,
    server_dir: &Path,
    start: &str,
    keep: &str,
) -> Result<Vec<String>, CoreError> {
    let mut removed = files_of(server_dir, folder_name, start);
    removed.retain(|name| name != keep);
    for name in &removed {
        std::fs::remove_file(folder.join(name)).map_err(|err| {
            CoreError::message(format!("Could not remove the old version {name}: {err}"))
        })?;
    }
    Ok(removed)
}

/// Turns Geyser and Floodgate off, keeping their files and settings. Returns
/// the old and new name of each. ViaVersion stays: Java players may use it.
pub fn disable(server_dir: &Path, kind: &str) -> Result<Vec<(String, String)>, CoreError> {
    let Some(platform) = platform(kind) else {
        return Ok(Vec::new());
    };
    let mut renamed = Vec::new();
    for start in [platform.geyser, platform.floodgate] {
        for name in files_of(server_dir, platform.folder, start) {
            if !content::is_enabled(&name) {
                continue;
            }
            let path: PathBuf = server_dir.join(platform.folder).join(&name);
            renamed.push((name, content::set_enabled(&path, false)?));
        }
    }
    Ok(renamed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_port_among_others() {
        let config = "# Port\nbedrock:\n  # The port\n  address: 0.0.0.0\n\n  port: 19133 # mine\n  signaling:\n    port: 1\njava:\n  port: 25565\n";
        assert_eq!(port_in(config), Some(19133));
        assert_eq!(
            port_in(&config.replace("  address: 0.0.0.0", "  clone-remote-port: true")),
            None
        );
        assert_eq!(port_in("java:\n  port: 25565\n"), None);
        assert_eq!(port_in("bedrock:\n"), None);
    }

    #[test]
    fn an_empty_config_gets_only_what_is_needed() {
        let text = configure("", 19140);
        assert_eq!(
            text,
            "bedrock:\n  port: 19140\njava:\n  auth-type: floodgate\nadvanced:\n  bedrock:\n    prefer-signaling-proxy-address: true\n    signaling-trusted-proxies: [\"127.0.0.1\"]\n"
        );
        assert_eq!(configure(&text, 19140), text);
    }

    #[test]
    fn a_full_config_keeps_everything_else() {
        let config = "# Head\nbedrock:\n    # About port\n    port: 1 # old\n    clone-remote-port: true\n\njava:\n    # port: 7\n    auth-type: online\n    port: 25565\nadvanced:\n    # About java\n    java:\n        port: 3\n    bedrock:\n        # About proxies\n        signaling-trusted-proxies:\n        - 10.0.0.1\n        - '10.0.0.2'\n\n        # About mtu\n        mtu: 1400\nlast: 1\n";
        let text = configure(config, 19133);
        for kept in [
            "# Head",
            "# About port",
            "# port: 7",
            "# About java",
            "        port: 3",
            "# About proxies",
            "        # About mtu\n        mtu: 1400\n",
            "last: 1",
            "    port: 25565",
        ] {
            assert!(text.contains(kept), "{kept}\n{text}");
        }
        assert_eq!(port_in(&text), Some(19133));
        assert_eq!(
            get(&text, &["java", "auth-type"]).as_deref(),
            Some("floodgate")
        );
        assert_eq!(
            get(&text, &["advanced", "bedrock", "signaling-trusted-proxies"]).as_deref(),
            Some(r#"["10.0.0.1","10.0.0.2","127.0.0.1"]"#)
        );
        assert!(!text.contains("- 10.0.0.1"));
        assert_eq!(configure(&text, 19133), text);
    }

    #[test]
    fn says_which_servers_fit() {
        assert!(problem("Paper", "1.20.4").is_some());
        assert!(problem("Forge", "26.4.1").is_some());
        assert!(problem("Paper", "26w14a").is_some());
        for version in ["1.20.5", "1.21", "26.4.1"] {
            for kind in ["Paper", "Purpur", "Leaf", "Spigot", "Fabric", "NeoForge"] {
                assert_eq!(problem(kind, version), None, "{kind} {version}");
            }
        }
        for kind in ["Folia", "Arclight", "Sponge", "Vanilla"] {
            assert!(problem(kind, "1.21.4").is_some(), "{kind}");
        }
    }

    #[test]
    fn leaf_and_spigot_use_the_spigot_geyser_plugin() {
        for kind in ["Paper", "Purpur", "Leaf", "Spigot"] {
            let found = platform(kind).unwrap();
            assert_eq!(found.loader, "paper", "{kind}");
            assert_eq!(found.folder, "plugins", "{kind}");
            assert_eq!(found.config, "plugins/Geyser-Spigot", "{kind}");
            assert_eq!(found.geyser, "geyser-spigot", "{kind}");
            assert_eq!(found.floodgate, "floodgate-spigot", "{kind}");
        }
        for kind in ["Folia", "Arclight", "Sponge"] {
            assert!(platform(kind).is_none(), "{kind}");
        }
    }

    #[test]
    fn turning_it_off_keeps_the_files() {
        let dir = std::env::temp_dir().join(format!("fogat-geyser-{}", std::process::id()));
        let plugins = dir.join("plugins");
        std::fs::create_dir_all(plugins.join("Geyser-Spigot")).unwrap();
        std::fs::write(
            plugins.join("Geyser-Spigot/config.yml"),
            configure("", 19139),
        )
        .unwrap();
        for name in [
            "Geyser-Spigot.jar",
            "floodgate-spigot.jar",
            "ViaVersion-5.jar",
        ] {
            std::fs::write(plugins.join(name), "").unwrap();
        }
        assert_eq!(bedrock_port(&dir), Some(19139));
        assert_eq!(disable(&dir, "Paper").unwrap().len(), 2);
        assert_eq!(bedrock_port(&dir), None);
        assert!(plugins.join("Geyser-Spigot.jar.disabled").exists());
        assert!(plugins.join("ViaVersion-5.jar").exists());
        assert!(disable(&dir, "Paper").unwrap().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
