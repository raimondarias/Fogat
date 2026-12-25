//! How a server starts: memory, Java options and what is added after the jar.
//! Everything is a list of arguments given straight to Java; there is never a
//! shell in between, so nothing written here can run another program.

use crate::{message_text, CoreError, Database};
use serde::{Deserialize, Serialize};

const MAX_TEXT: usize = 4000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Preset {
    /// What Java does by default.
    #[default]
    None,
    /// G1 tuned for Minecraft (the widely known "Aikar's flags").
    G1,
    /// Very short pauses in exchange for more memory and processor.
    Zgc,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Startup {
    pub preset: Preset,
    /// Takes all the memory when starting instead of growing little by little.
    pub reserve_ram: bool,
    /// Processor cores Java works with; all of them when it is not set.
    pub cpu_cores: Option<u16>,
    pub java_args: String,
    pub server_args: String,
    /// Java chosen by the person; otherwise the one its version needs.
    pub java_major: Option<i64>,
    pub auto_start: bool,
    pub restart_on_crash: bool,
}

/// Without `AlwaysPreTouch`: it takes the whole memory at once, which on a
/// home PC is only wanted when the person asks for it (`reserve_ram`).
const G1_COMMON: &[&str] = &[
    "-XX:+UseG1GC",
    "-XX:+ParallelRefProcEnabled",
    "-XX:MaxGCPauseMillis=200",
    "-XX:+UnlockExperimentalVMOptions",
    "-XX:+DisableExplicitGC",
    "-XX:G1HeapWastePercent=5",
    "-XX:G1MixedGCCountTarget=4",
    "-XX:G1MixedGCLiveThresholdPercent=90",
    "-XX:G1RSetUpdatingPauseTimePercent=5",
    "-XX:SurvivorRatio=32",
    "-XX:+PerfDisableSharedMem",
    "-XX:MaxTenuringThreshold=1",
];
const G1_SMALL: &[&str] = &[
    "-XX:G1NewSizePercent=30",
    "-XX:G1MaxNewSizePercent=40",
    "-XX:G1HeapRegionSize=8M",
    "-XX:G1ReservePercent=20",
    "-XX:InitiatingHeapOccupancyPercent=15",
];
const G1_LARGE: &[&str] = &[
    "-XX:G1NewSizePercent=40",
    "-XX:G1MaxNewSizePercent=50",
    "-XX:G1HeapRegionSize=16M",
    "-XX:G1ReservePercent=15",
    "-XX:InitiatingHeapOccupancyPercent=20",
];
const LARGE_MB: i64 = 12 * 1024;

impl Startup {
    /// Options that go before `-jar`.
    pub fn java_options(&self, ram_mb: i64, java_major: i64) -> Result<Vec<String>, CoreError> {
        let mut options = Vec::new();
        if self.reserve_ram {
            options.push(format!("-Xms{ram_mb}M"));
        }
        options.push(format!("-Xmx{ram_mb}M"));
        if let Some(cores) = self.cpu_cores {
            if cores == 0 {
                return Err(message_text(
                    "The server needs at least one processor core.",
                ));
            }
            // Works on every system. Java sizes its own threads for this many
            // cores; it is not a wall the system enforces.
            options.push(format!("-XX:ActiveProcessorCount={cores}"));
        }
        let mut add = |list: &[&str]| options.extend(list.iter().map(|o| o.to_string()));
        match self.preset {
            Preset::None => {}
            Preset::G1 => {
                add(G1_COMMON);
                add(if ram_mb >= LARGE_MB {
                    G1_LARGE
                } else {
                    G1_SMALL
                });
            }
            Preset::Zgc => {
                if java_major < 17 {
                    return Err(message_text(
                        "Low pauses (ZGC) needs Java 17 or newer. Choose another optimization.",
                    ));
                }
                add(&["-XX:+UseZGC"]);
                // The generational mode is optional in these and the only one later.
                if (21..24).contains(&java_major) {
                    add(&["-XX:+ZGenerational"]);
                }
            }
        }
        let extra = split_arguments(&self.java_args)?;
        check_java_options(&extra)?;
        options.extend(extra);
        Ok(options)
    }

    /// Everything after the `java` program.
    pub fn arguments(
        &self,
        ram_mb: i64,
        java_major: i64,
        jar: &str,
    ) -> Result<Vec<String>, CoreError> {
        let mut arguments = self.java_options(ram_mb, java_major)?;
        arguments.extend(["-jar".to_string(), jar.to_string(), "nogui".to_string()]);
        arguments.extend(
            split_arguments(&self.server_args)?
                .into_iter()
                .filter(|a| a != "nogui" && a != "--nogui"),
        );
        Ok(arguments)
    }
}

/// Splits like a terminal would, honoring quotes and nothing else: variables,
/// pipes and the like are plain text.
pub fn split_arguments(text: &str) -> Result<Vec<String>, CoreError> {
    if text.len() > MAX_TEXT {
        return Err(message_text("The arguments are too long."));
    }
    if text.contains('\0') {
        return Err(message_text("The arguments have an invalid character."));
    }
    let mut arguments = Vec::new();
    let mut current: Option<String> = None;
    let mut quote: Option<char> = None;
    for c in text.chars() {
        match quote {
            Some(open) if c == open => quote = None,
            Some(_) => current.get_or_insert_with(String::new).push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                current.get_or_insert_with(String::new);
            }
            None if c.is_whitespace() => arguments.extend(current.take()),
            None => current.get_or_insert_with(String::new).push(c),
        }
    }
    if quote.is_some() {
        return Err(message_text("A quotation mark is missing its pair."));
    }
    arguments.extend(current);
    Ok(arguments)
}

/// Clear reasons instead of a server that closes right after starting.
fn check_java_options(options: &[String]) -> Result<(), CoreError> {
    const OWN: &[&str] = &[
        "-jar",
        "-cp",
        "-classpath",
        "--class-path",
        "-m",
        "--module",
    ];
    let mut takes_value = false;
    for option in options {
        if option.starts_with("-Xmx") || option.starts_with("-Xms") {
            return Err(message_text(
                "The memory is set with its own option, not in the Java arguments.",
            ));
        }
        if OWN.contains(&option.as_str()) {
            return Err(message_text(&format!(
                "{option} cannot be used here: Fogat already chooses the server file."
            )));
        }
        if !takes_value && !option.starts_with('-') && !option.starts_with('@') {
            return Err(message_text(&format!(
                "\"{option}\" is not a Java option: they start with a hyphen. If it is for the server, write it in its own field."
            )));
        }
        // `--add-opens java.base/java.lang=ALL-UNNAMED` comes in two pieces.
        takes_value = option.starts_with("--") && !option.contains('=');
    }
    Ok(())
}

fn key(server_id: i64) -> String {
    format!("startup_{server_id}")
}

impl Database {
    pub fn startup(&self, server_id: i64) -> Result<Startup, CoreError> {
        Ok(self
            .get_meta(&key(server_id))?
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default())
    }

    pub fn save_startup(
        &self,
        server_id: i64,
        ram_mb: i64,
        startup: &Startup,
    ) -> Result<(), CoreError> {
        let record = self
            .server_by_id(server_id)?
            .ok_or_else(|| message_text("That server was not found."))?;
        let major = startup.java_major.or(record.java_major).unwrap_or(21);
        startup.arguments(ram_mb, major, "server.jar")?;
        let text = serde_json::to_string(startup)
            .map_err(|err| message_text(&format!("Could not save the startup options: {err}")))?;
        self.update_server_ram(server_id, ram_mb)?;
        self.set_meta(&key(server_id), &text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_java(text: &str) -> Startup {
        Startup {
            java_args: text.to_string(),
            ..Startup::default()
        }
    }

    #[test]
    fn default_command_is_the_usual_one() {
        assert_eq!(
            Startup::default()
                .arguments(2048, 21, "server.jar")
                .unwrap(),
            ["-Xmx2048M", "-jar", "server.jar", "nogui"]
        );
    }

    #[test]
    fn cores_are_only_limited_when_asked() {
        let limited = |cores| Startup {
            cpu_cores: cores,
            ..Startup::default()
        };
        assert_eq!(
            limited(Some(2)).java_options(2048, 21).unwrap(),
            ["-Xmx2048M", "-XX:ActiveProcessorCount=2"]
        );
        assert_eq!(limited(None).java_options(2048, 21).unwrap().len(), 1);
        assert!(limited(Some(0)).java_options(2048, 21).is_err());
        // Saved before this option existed.
        let old: Startup = serde_json::from_str(r#"{"preset":"g1"}"#).unwrap();
        assert_eq!(old.cpu_cores, None);
    }

    #[test]
    fn quotes_group_and_nothing_is_expanded() {
        assert_eq!(
            split_arguments(r#" -Da="x y"  '-Db=$HOME; rm' "" "#).unwrap(),
            ["-Da=x y", "-Db=$HOME; rm", ""]
        );
        assert!(split_arguments("-Da=\"x").is_err());
    }

    #[test]
    fn presets_follow_memory_and_java() {
        let g1 = Startup {
            preset: Preset::G1,
            reserve_ram: true,
            ..Startup::default()
        };
        let small = g1.java_options(4096, 21).unwrap();
        assert_eq!(small[..2], ["-Xms4096M", "-Xmx4096M"]);
        assert!(small.contains(&"-XX:G1HeapRegionSize=8M".to_string()));
        let large = g1.java_options(16384, 21).unwrap();
        assert!(large.contains(&"-XX:G1HeapRegionSize=16M".to_string()));

        let zgc = Startup {
            preset: Preset::Zgc,
            ..Startup::default()
        };
        assert!(zgc.java_options(4096, 8).is_err());
        assert_eq!(zgc.java_options(4096, 21).unwrap().len(), 3);
        assert_eq!(zgc.java_options(4096, 25).unwrap().len(), 2);
    }

    #[test]
    fn rejects_what_would_break_the_start() {
        for text in ["-Xmx8G", "-jar otro.jar", "nogui", "-Da=b suelto"] {
            assert!(
                with_java(text).arguments(2048, 21, "s.jar").is_err(),
                "{text}"
            );
        }
        for text in [
            "-Da=b",
            "--add-opens java.base/java.lang=ALL-UNNAMED",
            "@args.txt",
        ] {
            assert!(
                with_java(text).arguments(2048, 21, "s.jar").is_ok(),
                "{text}"
            );
        }
    }
}
