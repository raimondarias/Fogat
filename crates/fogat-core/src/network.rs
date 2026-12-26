//! What a server opens besides the game: its web map and its voice chat. Both
//! are set up before their first start, so nobody has to start twice.

use crate::{content, properties, CoreError};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Map {
    BlueMap,
    Dynmap,
}

pub const MAPS: [Map; 2] = [Map::BlueMap, Map::Dynmap];
/// Simple Voice Chat, in Modrinth.
pub const VOICE_PROJECT: &str = "9eGKb6K1";
const VOICE_PORT: u16 = 24454;
const VOICE_FILE: &str = "voicechat-server.properties";

impl Map {
    /// In Modrinth.
    pub fn project(self) -> &'static str {
        match self {
            Self::BlueMap => "swbUV1cr",
            Self::Dynmap => "fRQREgAc",
        }
    }

    fn file_start(self) -> &'static str {
        match self {
            Self::BlueMap => "bluemap",
            Self::Dynmap => "dynmap",
        }
    }

    fn first_port(self) -> u16 {
        match self {
            Self::BlueMap => 8100,
            Self::Dynmap => 8123,
        }
    }

    fn folder(self, dir: &Path, content: &str) -> PathBuf {
        match (self, content) {
            (Self::BlueMap, "plugins") => dir.join("plugins/BlueMap"),
            (Self::BlueMap, _) => dir.join("config/bluemap"),
            (Self::Dynmap, "plugins") => dir.join("plugins/dynmap"),
            (Self::Dynmap, _) => dir.join("dynmap"),
        }
    }

    fn file(self) -> &'static str {
        match self {
            Self::BlueMap => "webserver.conf",
            Self::Dynmap => "configuration.txt",
        }
    }

    fn port_key(self) -> &'static str {
        match self {
            Self::BlueMap => "port",
            Self::Dynmap => "webserver-port",
        }
    }
}

/// A plugin or mod in use, and the folder it is in.
struct Found {
    folder: &'static str,
    jar: PathBuf,
}

fn find(dir: &Path, start: &str) -> Option<Found> {
    ["plugins", "mods"].into_iter().find_map(|folder| {
        let entries = std::fs::read_dir(dir.join(folder)).ok()?;
        entries.flatten().find_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            // Add-ons are called like `BlueMap-Something` too
            let rest = name.to_ascii_lowercase().strip_prefix(start)?.to_string();
            let own = [
                "", "paper", "spigot", "bukkit", "fabric", "forge", "neoforge",
            ];
            let mut words = rest.split(['-', '_', '.', '+']).filter(|w| !w.is_empty());
            let next = words.next().unwrap_or("");
            let fits = (rest.starts_with(['-', '_', '.', '+']) || rest.is_empty())
                && (own.contains(&next)
                    || next == "jar"
                    || next
                        .trim_start_matches('v')
                        .starts_with(|c: char| c.is_ascii_digit()));
            (fits && content::is_content(&name) && content::is_enabled(&name)).then(|| Found {
                folder,
                jar: entry.path(),
            })
        })
    })
}

/// The value of `key`, written as `key: value` or `key = value`.
fn value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let rest = line.trim().strip_prefix(key)?.trim_start();
        let value = rest.strip_prefix([':', '='])?.trim();
        Some(value.trim_matches(['"', '\'']).to_string())
    })
}

/// Changes only that line, or adds it.
fn with(text: &str, key: &str, value: &str) -> String {
    let line = format!("{key}: {value}");
    let mut done = false;
    let mut out: Vec<&str> = Vec::new();
    for old in text.lines() {
        let rest = old.strip_prefix(key).map(str::trim_start);
        if !rest.is_some_and(|r| r.starts_with([':', '='])) {
            out.push(old);
        } else if !done {
            done = true;
            out.push(&line);
        }
    }
    if !done {
        out.push(&line);
    }
    out.join("\n") + "\n"
}

fn read(path: &Path) -> Result<Option<String>, CoreError> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(CoreError::message(format!(
            "Could not read {}: {err}",
            path.display()
        ))),
    }
}

fn write(folder: &Path, name: &str, text: &str) -> Result<(), CoreError> {
    std::fs::create_dir_all(folder)
        .map_err(|err| CoreError::message(format!("Failed to write the file: {err}")))?;
    properties::write_atomically(folder, name, text)
}

/// The settings Dynmap comes with: it only writes them when there are none.
fn settings_inside(jar: &Path) -> Option<String> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(jar).ok()?).ok()?;
    let mut text = String::new();
    zip.by_name("configuration.txt")
        .ok()?
        .take(1024 * 1024)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapState {
    pub kind: Map,
    /// Where it answers in this PC.
    pub port: u16,
    /// BlueMap draws nothing until somebody accepts Minecraft's EULA for the
    /// textures it downloads. It is the one the server already asks for.
    pub needs_consent: bool,
}

/// Whether BlueMap was told that it may download the textures.
fn downloads(folder: &Path) -> bool {
    let core = read(&folder.join("core.conf")).ok().flatten();
    core.and_then(|t| value(&t, "accept-download")).as_deref() == Some("true")
}

/// The web map of a server, if it has one in use.
pub fn map(dir: &Path) -> Option<MapState> {
    MAPS.into_iter().find_map(|kind| {
        let found = find(dir, kind.file_start())?;
        let folder = kind.folder(dir, found.folder);
        let text = read(&folder.join(kind.file())).ok()?.unwrap_or_default();
        Some(MapState {
            kind,
            port: value(&text, kind.port_key())
                .and_then(|v| v.parse().ok())
                .unwrap_or(kind.first_port()),
            needs_consent: kind == Map::BlueMap
                && !downloads(&folder)
                && properties::eula_accepted(dir) != Some(true),
        })
    })
}

fn free(first: u16, used: &[u16]) -> Result<u16, CoreError> {
    (first..=u16::MAX)
        .find(|p| !used.contains(p) && std::net::TcpListener::bind(("127.0.0.1", *p)).is_ok())
        .ok_or_else(|| CoreError::message("There is no free port on this PC.".to_string()))
}

/// Leaves the map ready to be shared: it only answers inside this PC, in a
/// port that no other server has. `consent` is what the person said about the
/// textures, if they had not accepted Minecraft's EULA for the server; without
/// either nothing is accepted for them.
pub fn prepare_map(dir: &Path, used: &[u16], consent: bool) -> Result<MapState, CoreError> {
    let state = map(dir)
        .ok_or_else(|| CoreError::message("This server has no web map installed.".to_string()))?;
    let kind = state.kind;
    let found = find(dir, kind.file_start())
        .ok_or_else(|| CoreError::message("This server has no web map installed.".to_string()))?;
    let folder = kind.folder(dir, found.folder);
    let port = if used.contains(&state.port) {
        free(kind.first_port(), used)?
    } else {
        state.port
    };
    let text = read(&folder.join(kind.file()))?;
    let text = match kind {
        Map::BlueMap => {
            if (consent || !state.needs_consent) && !downloads(&folder) {
                let core = read(&folder.join("core.conf"))?.unwrap_or_default();
                write(
                    &folder,
                    "core.conf",
                    &with(&core, "accept-download", "true"),
                )?;
            }
            let text = text.unwrap_or_else(|| "webroot: \"bluemap/web\"\n".to_string());
            let text = with(&text, "enabled", "true");
            let text = with(&text, "ip", "\"127.0.0.1\"");
            // Through the network it asks every little while instead
            with(&text, "sse-enabled", "false")
        }
        Map::Dynmap => {
            let text = text
                .or_else(|| settings_inside(&found.jar))
                .ok_or_else(|| {
                    CoreError::message(
                        "Start the server once so that Dynmap creates its settings.".to_string(),
                    )
                })?;
            let text = with(&text, "disable-webserver", "false");
            with(&text, "webserver-bindaddress", "127.0.0.1")
        }
    };
    let text = with(&text, kind.port_key(), &port.to_string());
    write(&folder, kind.file(), &text)?;
    map(dir).ok_or_else(|| CoreError::message("This server has no web map installed.".to_string()))
}

fn voice_folder(dir: &Path) -> Option<PathBuf> {
    let found = find(dir, "voicechat")?;
    Some(match found.folder {
        "plugins" => dir.join("plugins/voicechat"),
        _ => dir.join("config/voicechat"),
    })
}

/// The UDP port of the voice chat, if the server has it in use.
pub fn voice_port(dir: &Path) -> Option<u16> {
    let folder = voice_folder(dir)?;
    let text = read(&folder.join(VOICE_FILE)).ok()?.unwrap_or_default();
    match value(&text, "port").as_deref() {
        // The same number as the game
        Some("-1") => Some(properties::server_port(dir)),
        port => Some(port.and_then(|p| p.parse().ok()).unwrap_or(VOICE_PORT)),
    }
}

fn with_property(text: &str, key: &str, value: &str) -> String {
    with(text, key, value).replace(&format!("{key}: {value}\n"), &format!("{key}={value}\n"))
}

/// Tells players' voice chat where to connect: `host:port`, or nothing for the
/// address they joined with. `wanted` is the number it has on the Internet:
/// with the same one here, its file says what players use and no other server
/// has it.
pub fn prepare_voice(
    dir: &Path,
    address: &str,
    wanted: Option<u16>,
    used: &[u16],
) -> Result<u16, CoreError> {
    let missing = || CoreError::message("This server has no voice chat installed.".to_string());
    let folder = voice_folder(dir).ok_or_else(missing)?;
    let mut port = voice_port(dir).ok_or_else(missing)?;
    let mut text = read(&folder.join(VOICE_FILE))?.unwrap_or_default();
    if let Some(wanted) = wanted.filter(|p| !used.contains(p)) {
        port = wanted;
        text = with_property(&text, "port", &port.to_string());
    } else if port != properties::server_port(dir) && used.contains(&port) {
        port = (VOICE_PORT..=u16::MAX)
            .find(|p| !used.contains(p) && std::net::UdpSocket::bind(("127.0.0.1", *p)).is_ok())
            .ok_or_else(|| CoreError::message("There is no free port on this PC.".to_string()))?;
        text = with_property(&text, "port", &port.to_string());
    }
    write(
        &folder,
        VOICE_FILE,
        &with_property(&text, "voice_host", address),
    )?;
    Ok(port)
}

/// Whether anybody on the Internet may be taken to this port of the PC. The
/// ones of the system, databases and remote control never are.
pub fn may_open(port: u16) -> bool {
    const NEVER: [u16; 14] = [
        1433, 2375, 2376, 3306, 3389, 5432, 5900, 5985, 5986, 6379, 9200, 11211, 25575, 27017,
    ];
    port >= 1024 && !NEVER.contains(&port)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        dir
    }

    #[test]
    fn knows_the_plugin_from_its_add_ons() {
        for (jar, is) in [
            ("bluemap-5.31-paper.jar", true),
            ("BlueMap-5.4-spigot.jar", true),
            ("bluemap.jar", true),
            ("BlueMap-Essentials-1.0.jar", false),
            ("BlueMapTowny.jar", false),
            ("bluemap-5.31-paper.jar.disabled", false),
        ] {
            let dir = server(&[(&format!("plugins/{jar}"), "")]);
            assert_eq!(map(dir.path()).is_some(), is, "{jar}");
        }
        let dir = server(&[("plugins/Dynmap-3.7-beta-8-spigot.jar", "")]);
        assert_eq!(map(dir.path()).unwrap().kind, Map::Dynmap);
        assert_eq!(map(dir.path()).unwrap().port, 8123);
    }

    #[test]
    fn a_new_bluemap_only_answers_here_and_asks_first() {
        let dir = server(&[("plugins/bluemap-5.31-paper.jar", "")]);
        let conf = |f: &str| {
            std::fs::read_to_string(dir.path().join("plugins/BlueMap").join(f)).unwrap_or_default()
        };
        assert!(prepare_map(dir.path(), &[], false).unwrap().needs_consent);
        assert_eq!(conf("core.conf"), "", "nothing accepted for anybody");
        let state = prepare_map(dir.path(), &[8100], true).unwrap();
        assert!(!state.needs_consent && state.port > 8100);
        assert_eq!(conf("core.conf"), "accept-download: true\n");
        assert!(conf("webserver.conf").contains("ip: \"127.0.0.1\"\n"));
        assert!(conf("webserver.conf").contains("sse-enabled: false\n"));
    }

    #[test]
    fn the_eula_of_the_server_is_enough_for_bluemap() {
        let dir = server(&[
            ("plugins/bluemap-5.31-paper.jar", ""),
            ("eula.txt", "eula=true\n"),
        ]);
        assert!(!map(dir.path()).unwrap().needs_consent);
        prepare_map(dir.path(), &[], false).unwrap();
        let core = std::fs::read_to_string(dir.path().join("plugins/BlueMap/core.conf")).unwrap();
        assert_eq!(core, "accept-download: true\n");
    }

    #[test]
    fn the_rest_of_the_settings_stay() {
        let old = "# Port\nport: 8100\nlog: {\n  port: 1\n}\nenabled: false\n";
        let dir = server(&[
            ("mods/bluemap-5.31-fabric.jar", ""),
            ("config/bluemap/webserver.conf", old),
            (
                "config/bluemap/core.conf",
                "# Mine\naccept-download: true\n",
            ),
        ]);
        let state = prepare_map(dir.path(), &[], false).unwrap();
        assert_eq!((state.port, state.needs_consent), (8100, false));
        let now =
            std::fs::read_to_string(dir.path().join("config/bluemap/webserver.conf")).unwrap();
        assert!(now.starts_with("# Port\nport: 8100\nlog: {\n  port: 1\n}\nenabled: true\n"));
    }

    #[test]
    fn dynmap_starts_from_its_own_settings() {
        let dir = server(&[]);
        let plugins = dir.path().join("plugins");
        std::fs::create_dir_all(&plugins).unwrap();
        let jar = std::fs::File::create(plugins.join("Dynmap-3.7-beta-8-spigot.jar")).unwrap();
        let mut zip = zip::ZipWriter::new(jar);
        zip.start_file(
            "configuration.txt",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        let own = b"storage:\n  type: filetree\n#webserver-bindaddress: 0.0.0.0\nwebserver-port: 8123\ndisable-webserver: true\n";
        std::io::Write::write_all(&mut zip, own).unwrap();
        zip.finish().unwrap();
        prepare_map(dir.path(), &[], false).unwrap();
        let now = std::fs::read_to_string(plugins.join("dynmap/configuration.txt")).unwrap();
        assert!(now.starts_with("storage:\n  type: filetree\n"));
        for line in [
            "\nwebserver-bindaddress: 127.0.0.1\n",
            "\nwebserver-port: 8123\n",
            "\ndisable-webserver: false\n",
        ] {
            assert!(now.contains(line), "{line}");
        }
    }

    #[test]
    fn voice_says_where_to_connect() {
        let dir = server(&[
            ("server.properties", "server-port=25570\n"),
            ("plugins/voicechat-bukkit-2.6.28.jar", ""),
            (
                "plugins/voicechat/voicechat-server.properties",
                "port=24454\nvoice_host=\nvoice=1\n",
            ),
        ]);
        let file = dir.path().join("plugins/voicechat").join(VOICE_FILE);
        assert_eq!(
            prepare_voice(dir.path(), "a.xero.lol:27014", Some(27014), &[]).unwrap(),
            27014
        );
        let now = std::fs::read_to_string(&file).unwrap();
        assert_eq!(now, "port=27014\nvoice_host=a.xero.lol:27014\nvoice=1\n");
        assert!(prepare_voice(dir.path(), "", None, &[27014]).unwrap() != 27014);
        assert!(std::fs::read_to_string(&file)
            .unwrap()
            .contains("voice_host=\n"));
        std::fs::write(&file, "port=-1\n").unwrap();
        assert_eq!(voice_port(dir.path()), Some(25570));
    }

    #[test]
    fn some_ports_are_never_opened() {
        assert!(may_open(24454) && may_open(8100));
        for p in [22, 445, 3389, 25575] {
            assert!(!may_open(p), "{p}");
        }
    }
}
