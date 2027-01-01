//! A server whose `server.jar` is brought by the person. It behaves like the
//! software it is made from, but Fogat never downloads another over it.

use crate::CoreError;
use std::io::Read as _;
use std::path::Path;

/// What the record of such a server says as its variant.
pub const VARIANT: &str = "custom";
pub const FILE: &str = "server.jar";
/// What one can be made from: the software that is a single file.
pub const KINDS: &[&str] = &[
    "Vanilla", "Paper", "Purpur", "Leaf", "Spigot", "Folia", "Sponge", "Fabric",
];
/// Far above what any of the small files read here takes.
const LARGEST_TEXT: u64 = 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JarInfo {
    /// The software it is made from; nothing if it could not be told.
    pub kind: Option<&'static str>,
    pub version: Option<String>,
}

pub fn is_own(variant: Option<&str>) -> bool {
    variant == Some(VARIANT)
}

/// What a file the person chose is, without running any of it.
pub fn inspect(path: &Path) -> Result<JarInfo, CoreError> {
    let invalid = || CoreError::message("That file is not a valid .jar.".to_string());
    let alone = || {
        CoreError::message(
            "That .jar cannot be started by itself: it is a plugin, a mod or a library."
                .to_string(),
        )
    };
    let file = std::fs::File::open(path)
        .map_err(|err| CoreError::message(format!("Failed to read {}: {err}", path.display())))?;
    let mut jar = zip::ZipArchive::new(file).map_err(|_| invalid())?;
    let mut text = |name: &str| -> Option<String> {
        let mut text = String::new();
        let entry = jar.by_name(name).ok()?;
        entry.take(LARGEST_TEXT).read_to_string(&mut text).ok()?;
        Some(text)
    };
    let manifest = text("META-INF/MANIFEST.MF").ok_or_else(invalid)?;
    let Some(main) = value_of(&manifest, "Main-Class:") else {
        return Err(alone());
    };
    let main = main.to_ascii_lowercase();
    let from = |names: &[&str]| names.iter().any(|name| main.contains(name));
    if from(&["velocitypowered", "bungee", "waterfall"]) {
        return Err(CoreError::message(
            "That .jar is a proxy, not a Minecraft server.".to_string(),
        ));
    }
    if from(&["minecraftforge", "neoforged", "cpw.mods", "quiltmc"]) {
        return Err(CoreError::message(
            "Forge, NeoForge and Quilt do not start from a single .jar. Choose them in the list of Java servers."
                .to_string(),
        ));
    }
    let launcher = text("install.properties");
    // Their installer, and the one that needs its libraries next to it.
    if from(&["fabricmc"]) && launcher.is_none() {
        return Err(alone());
    }
    let bundled = text("META-INF/versions.list");
    let patched = text("patch.properties");
    let about = text("version.json");
    let kind = if from(&["fabricmc"]) {
        Some("Fabric")
    } else if from(&["spongepowered"]) {
        Some("Sponge")
    } else if let Some(list) = &bundled {
        made_from(list)
    } else if patched.is_some() || from(&["paperclip"]) {
        Some("Paper")
    } else if from(&["bukkit"]) {
        Some("Spigot")
    } else if from(&["net.minecraft"]) {
        Some("Vanilla")
    } else {
        None
    };
    let version = about
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|about| about.get("id")?.as_str().map(str::to_string))
        .or_else(|| launcher.and_then(|text| value_of(&text, "game-version=")))
        .or_else(|| patched.and_then(|text| value_of(&text, "version=")))
        .or_else(|| {
            let second = bundled?.lines().next()?.split('\t').nth(1)?.to_string();
            Some(second)
        })
        .or_else(|| {
            // Sponge only says it here: `1.21.4-14.0.1`.
            let whole = value_of(&manifest, "Implementation-Version:")?;
            (kind == Some("Sponge")).then(|| whole.split('-').next().map(str::to_string))?
        })
        .filter(|version| is_version(version));
    Ok(JarInfo { kind, version })
}

fn value_of(text: &str, key: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix(key))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn is_version(text: &str) -> bool {
    text.contains('.') && text.len() <= 20 && text.bytes().all(|b| b.is_ascii_digit() || b == b'.')
}

/// The file inside is called after who made it: `1.21.4/paper-1.21.4.jar`.
fn made_from(list: &str) -> Option<&'static str> {
    let path = list.lines().next()?.split('\t').nth(2)?;
    let name = path.rsplit('/').next()?.to_ascii_lowercase();
    Some(match name.split('-').next()? {
        "server" => "Vanilla",
        "purpur" => "Purpur",
        "leaf" => "Leaf",
        "folia" => "Folia",
        "spigot" | "craftbukkit" => "Spigot",
        // The rest that come like this are forks of it.
        _ => "Paper",
    })
}

/// Copies the chosen file into the server, in place of the one it had.
pub fn bring(path: &Path, server_dir: &Path) -> Result<(), CoreError> {
    inspect(path)?;
    let problem = |err: std::io::Error| {
        CoreError::message(format!("Could not copy the .jar to the server: {err}"))
    };
    std::fs::create_dir_all(server_dir).map_err(problem)?;
    let target = server_dir.join(FILE);
    let same = |one: &Path| one.canonicalize().ok();
    if same(path).is_some() && same(path) == same(&target) {
        return Ok(());
    }
    let part = server_dir.join("server.jar.part");
    let copied = std::fs::copy(path, &part).and_then(|_| std::fs::rename(&part, &target));
    if copied.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    copied.map_err(problem)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    fn jar(dir: &Path, files: &[(&str, &str)]) -> std::path::PathBuf {
        let path = dir.join("mine.jar");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (name, text) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    #[test]
    fn each_software_is_recognised() {
        let dir = tempfile::tempdir().unwrap();
        let clip = "Main-Class: io.papermc.paperclip.Main\r\n";
        let list = |name: &str| format!("aa\t1.21.4\t1.21.4/{name}-1.21.4.jar\n");
        let cases = [
            (clip, "META-INF/versions.list", list("paper"), "Paper"),
            (clip, "META-INF/versions.list", list("purpur"), "Purpur"),
            (clip, "META-INF/versions.list", list("myfork"), "Paper"),
            (
                "Main-Class: net.minecraft.bundler.Main\n",
                "META-INF/versions.list",
                list("server"),
                "Vanilla",
            ),
            (
                "Main-Class: net.fabricmc.installer.ServerLauncher\n",
                "install.properties",
                "fabric-loader-version=0.16.0\ngame-version=1.21.4\n".into(),
                "Fabric",
            ),
            (
                clip,
                "patch.properties",
                "patch=a\nversion=1.21.4\n".into(),
                "Paper",
            ),
        ];
        for (manifest, name, text, kind) in cases {
            let path = jar(
                dir.path(),
                &[("META-INF/MANIFEST.MF", manifest), (name, &text)],
            );
            let info = inspect(&path).unwrap();
            assert_eq!(info.kind, Some(kind), "{name}");
            assert_eq!(info.version.as_deref(), Some("1.21.4"), "{name}");
        }
    }

    /// FOGAT_JARS: a folder with real ones, called `Kind-version.jar`, or
    /// `no-….jar` for those that must be refused.
    #[test]
    #[ignore = "needs real files"]
    fn real_ones_are_recognised() {
        for entry in std::fs::read_dir(std::env::var("FOGAT_JARS").unwrap()).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_stem().unwrap().to_string_lossy().to_string();
            let (kind, version) = name.split_once('-').unwrap();
            let found = inspect(&path);
            println!("{name}: {found:?}");
            match found {
                Ok(info) => {
                    assert_eq!(info.kind, Some(kind));
                    assert_eq!(info.version.as_deref(), Some(version));
                }
                Err(_) => assert_eq!(kind, "no"),
            }
        }
    }

    #[test]
    fn what_is_not_a_server_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        for manifest in [
            "Manifest-Version: 1.0\n",
            "Main-Class: com.velocitypowered.proxy.Velocity\n",
            "Main-Class: net.minecraftforge.installer.SimpleInstaller\n",
            "Main-Class: org.quiltmc.loader.impl.launch.server.QuiltServerLauncher\n",
            "Main-Class: net.fabricmc.installer.Main\n",
        ] {
            let path = jar(dir.path(), &[("META-INF/MANIFEST.MF", manifest)]);
            assert!(inspect(&path).is_err(), "{manifest}");
            assert!(bring(&path, &dir.path().join("server")).is_err());
        }
        let text = dir.path().join("notes.jar");
        std::fs::write(&text, "hello").unwrap();
        assert!(inspect(&text).is_err());
        assert!(!dir.path().join("server").exists());
    }

    #[test]
    fn an_unknown_one_is_brought_whole() {
        let dir = tempfile::tempdir().unwrap();
        let path = jar(
            dir.path(),
            &[("META-INF/MANIFEST.MF", "Main-Class: my.own.Server\n")],
        );
        assert_eq!(inspect(&path).unwrap(), JarInfo::default());
        let server = dir.path().join("server");
        bring(&path, &server).unwrap();
        let target = server.join(FILE);
        assert_eq!(
            std::fs::read(&target).unwrap(),
            std::fs::read(&path).unwrap()
        );
        // Choosing the very one it has does not empty it.
        bring(&target, &server).unwrap();
        assert!(target.metadata().unwrap().len() > 0);
        assert!(!server.join("server.jar.part").exists());
    }
}
