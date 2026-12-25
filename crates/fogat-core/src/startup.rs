//! How a server starts: memory, Java options and what is added after the jar.
//! Everything is a list of arguments given straight to Java; there is never a
//! shell in between, so nothing written here can run another program.

use crate::sleep::SleepTexts;
use crate::{message_text, CoreError, Database};
use serde::{Deserialize, Serialize};

const MAX_TEXT: usize = 4000;
const MIN_RAM_MB: i64 = 512;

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
    /// The least memory, for small servers.
    Memory,
    /// Leaves the processor to whoever plays on the same PC.
    Shared,
    /// A handful of mods.
    Mods,
    /// Hundreds of mods.
    Modpack,
    /// Many people at once.
    Players,
    /// The most work done, with longer pauses: making a world beforehand.
    Worldgen,
    /// Written by the person, in `custom`.
    Custom,
}

impl Preset {
    /// All that Fogat writes by itself.
    pub const READY: [Self; 9] = [
        Self::None,
        Self::G1,
        Self::Zgc,
        Self::Memory,
        Self::Shared,
        Self::Mods,
        Self::Modpack,
        Self::Players,
        Self::Worldgen,
    ];
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Startup {
    pub preset: Preset,
    /// Takes all the memory when starting instead of growing little by little.
    pub reserve_ram: bool,
    /// Processor cores Java works with; all of them when it is not set.
    pub cpu_cores: Option<u16>,
    /// Kept while another preset is in use, to be able to come back.
    pub custom: String,
    pub java_args: String,
    pub server_args: String,
    /// Java chosen by the person; otherwise the one its version needs.
    pub java_major: Option<i64>,
    pub auto_start: bool,
    pub restart_on_crash: bool,
    /// Minutes without players until it goes to sleep; 0 is never.
    pub sleep_after: u32,
    pub sleep_texts: SleepTexts,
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

/// What the presets for one situation share; each adds its own.
const G1_BASE: &[&str] = &[
    "-XX:+UseG1GC",
    "-XX:+UnlockExperimentalVMOptions",
    "-XX:+ParallelRefProcEnabled",
    "-XX:+DisableExplicitGC",
    "-XX:+PerfDisableSharedMem",
];
/// Mods keep a lot in memory for good: cleaning starts early and leaves room.
const MODS: &[&str] = &[
    "-XX:MaxGCPauseMillis=130",
    "-XX:G1NewSizePercent=25",
    "-XX:G1ReservePercent=20",
    "-XX:InitiatingHeapOccupancyPercent=20",
    "-XX:G1HeapRegionSize=8M",
    "-XX:ReservedCodeCacheSize=384M",
];
/// Also room for much more compiled code, larger pieces and repeated texts.
const MODPACK: &[&str] = &[
    "-XX:MaxGCPauseMillis=150",
    "-XX:G1NewSizePercent=20",
    "-XX:G1ReservePercent=20",
    "-XX:InitiatingHeapOccupancyPercent=15",
    "-XX:G1MixedGCCountTarget=4",
    "-XX:G1HeapRegionSize=16M",
    "-XX:ReservedCodeCacheSize=512M",
    "-XX:MaxNodeLimit=240000",
    "-XX:NodeLimitFudgeFactor=8000",
    "-XX:+UseStringDeduplication",
];
/// Every player leaves a lot of short-lived data: more room for it.
const PLAYERS: &[&str] = &[
    "-XX:MaxGCPauseMillis=100",
    "-XX:G1NewSizePercent=40",
    "-XX:G1MaxNewSizePercent=60",
    "-XX:G1ReservePercent=15",
    "-XX:InitiatingHeapOccupancyPercent=20",
    "-XX:G1MixedGCCountTarget=4",
    "-XX:SurvivorRatio=32",
    "-XX:MaxTenuringThreshold=1",
];
const SHARED: &[&str] = &[
    "-XX:MaxGCPauseMillis=100",
    "-XX:ParallelGCThreads=2",
    "-XX:ConcGCThreads=1",
];
/// Java closes when it does not know an option, so newer ones are only given
/// to the versions that have them.
const PERIODIC_FROM: i64 = 12;
const SERIAL_DEDUPLICATION_FROM: i64 = 18;
const COMPACT_HEADERS_FROM: i64 = 25;

impl Startup {
    /// Options that go before `-jar`.
    pub fn java_options(&self, ram_mb: i64, java_major: i64) -> Result<Vec<String>, CoreError> {
        let mut options = Vec::new();
        let tuning = self.tuning(ram_mb, java_major)?;
        if self.reserve_ram && !tuning.iter().any(|o| o.starts_with("-Xms")) {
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
        options.extend(tuning);
        let extra = split_arguments(&self.java_args)?;
        check_java_options(&extra)?;
        options.extend(extra);
        Ok(options)
    }

    /// What the chosen optimization adds.
    fn tuning(&self, ram_mb: i64, java_major: i64) -> Result<Vec<String>, CoreError> {
        let mut options = Vec::new();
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
            Preset::Memory => {
                add(&[
                    "-XX:+UseSerialGC",
                    "-XX:MinHeapFreeRatio=10",
                    "-XX:MaxHeapFreeRatio=25",
                ]);
                if java_major >= SERIAL_DEDUPLICATION_FROM {
                    add(&["-XX:+UseStringDeduplication"]);
                }
                if java_major >= COMPACT_HEADERS_FROM {
                    add(&["-XX:+UseCompactObjectHeaders"]);
                }
            }
            Preset::Shared => {
                add(G1_BASE);
                add(SHARED);
                // Gives back every minute what it no longer uses.
                if java_major >= PERIODIC_FROM {
                    add(&["-XX:G1PeriodicGCInterval=60000"]);
                }
            }
            Preset::Mods => {
                add(G1_BASE);
                add(MODS);
            }
            Preset::Modpack => {
                add(G1_BASE);
                add(MODPACK);
                if java_major >= COMPACT_HEADERS_FROM {
                    add(&["-XX:+UseCompactObjectHeaders"]);
                }
            }
            Preset::Players => {
                add(G1_BASE);
                add(PLAYERS);
            }
            Preset::Worldgen => add(&["-XX:+UseParallelGC", "-XX:NewRatio=1"]),
            Preset::Custom => {
                options = split_arguments(&self.custom)?;
                // This one is the person's to choose here.
                let rest: Vec<String> = options
                    .iter()
                    .filter(|o| !o.starts_with("-Xms"))
                    .cloned()
                    .collect();
                check_java_options(&rest)?;
            }
        }
        Ok(options)
    }

    /// The options of the optimization and the extra ones, as one text: where
    /// a custom one starts from.
    pub fn tuning_text(&self, ram_mb: i64, java_major: i64) -> Result<String, CoreError> {
        let mut options = self.tuning(ram_mb, java_major)?;
        options.extend(split_arguments(&self.java_args)?);
        Ok(join_arguments(&options))
    }

    /// Reads a whole command written by the person. What has its own option
    /// goes to it; the rest is a preset as it is, or a custom one.
    pub fn from_command(
        &self,
        text: &str,
        java_major: i64,
        jar: &str,
    ) -> Result<(i64, Self), CoreError> {
        let mut arguments = split_arguments(text)?;
        match arguments.first() {
            Some(first) if first == "java" => {
                arguments.remove(0);
            }
            Some(first) if first.starts_with(['-', '@']) => {}
            _ => return Err(message_text("The command has to start with java.")),
        }
        let at = arguments
            .iter()
            .position(|a| a == "-jar")
            .ok_or_else(|| message_text(&format!("The command needs -jar {jar}.")))?;
        if arguments.get(at + 1).map(String::as_str) != Some(jar) {
            return Err(message_text(&format!(
                "The server file has to be {jar}: Fogat chooses it when installing."
            )));
        }
        let server_args: Vec<String> = arguments
            .split_off(at)
            .into_iter()
            .skip(2)
            .filter(|a| a != "nogui" && a != "--nogui")
            .collect();

        let (mut ram, mut start, mut cores) = (None, None, None);
        let mut rest = Vec::new();
        for argument in arguments {
            if let Some(size) = argument.strip_prefix("-Xmx") {
                ram = Some(megabytes(size)?);
            } else if let Some(size) = argument.strip_prefix("-Xms") {
                start = Some((megabytes(size)?, argument.clone()));
            } else if let Some(count) = argument.strip_prefix("-XX:ActiveProcessorCount=") {
                cores = Some(
                    count
                        .parse::<u16>()
                        .ok()
                        .filter(|c| *c > 0)
                        .ok_or_else(|| {
                            message_text("The server needs at least one processor core.")
                        })?,
                );
            } else {
                rest.push(argument);
            }
        }
        let ram = ram.ok_or_else(|| {
            message_text("The command needs -Xmx, the most memory it can use: -Xmx4G, for example.")
        })?;
        if ram < MIN_RAM_MB {
            return Err(message_text("The server needs at least 512 MB of memory."));
        }
        let mut made = Self {
            reserve_ram: false,
            cpu_cores: cores,
            server_args: join_arguments(&server_args),
            ..self.clone()
        };
        match start {
            Some((start, _)) if start > ram => {
                return Err(message_text("-Xms cannot be more than -Xmx."));
            }
            Some((start, _)) if start == ram => made.reserve_ram = true,
            Some((_, argument)) => rest.insert(0, argument),
            None => {}
        }
        // Untouched, or exactly what another preset writes.
        let same = |startup: &Self| {
            let mut options = startup.tuning(ram, java_major).ok()?;
            options.extend(split_arguments(&startup.java_args).ok()?);
            (options == rest).then(|| startup.clone())
        };
        let presets = Preset::READY.map(|preset| Self {
            preset,
            java_args: String::new(),
            ..made.clone()
        });
        let made = same(&made)
            .or_else(|| presets.iter().find_map(same))
            .unwrap_or_else(|| Self {
                preset: Preset::Custom,
                custom: join_arguments(&rest),
                java_args: String::new(),
                ..made.clone()
            });
        made.arguments(ram, java_major, jar)?;
        Ok((ram, made))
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

/// The opposite of [`split_arguments`].
pub fn join_arguments(arguments: &[String]) -> String {
    let quoted = arguments.iter().map(|argument| {
        let plain = |c: char| !c.is_whitespace() && c != '"' && c != '\'';
        if !argument.is_empty() && argument.chars().all(plain) {
            return argument.clone();
        }
        // There is no escape: a double quote goes between simple ones.
        let parts: Vec<String> = argument.split('"').map(|p| format!("\"{p}\"")).collect();
        parts.join("'\"'")
    });
    quoted.collect::<Vec<_>>().join(" ")
}

/// A size as Java writes them: `4G`, `4096M`, `4194304k` or bytes.
fn megabytes(text: &str) -> Result<i64, CoreError> {
    let digits = text.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let bytes = match text[digits.len()..].to_ascii_lowercase().as_str() {
        "" => Some(1),
        "k" => Some(1 << 10),
        "m" => Some(1 << 20),
        "g" => Some(1 << 30),
        "t" => Some(1 << 40),
        _ => None,
    };
    bytes
        .zip(digits.parse::<i64>().ok())
        .and_then(|(unit, amount)| amount.checked_mul(unit))
        .map(|bytes| bytes >> 20)
        .filter(|mb| *mb > 0)
        .ok_or_else(|| {
            message_text(&format!(
                "\"{text}\" is not an amount of memory: use 4G or 4096M."
            ))
        })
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
        self.update_server_ram(server_id, ram_mb)?;
        self.set_startup(server_id, startup)
    }

    pub(crate) fn set_startup(&self, server_id: i64, startup: &Startup) -> Result<(), CoreError> {
        let text = serde_json::to_string(startup)
            .map_err(|err| message_text(&format!("Could not save the startup options: {err}")))?;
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
    fn every_preset_is_recognized_when_written() {
        for major in [8, 17, 21, 25] {
            for ram in [2048, 16384] {
                for preset in Preset::READY {
                    let startup = Startup {
                        preset,
                        ..Startup::default()
                    };
                    if preset == Preset::Zgc && major < 17 {
                        continue;
                    }
                    let arguments = startup.arguments(ram, major, "server.jar").unwrap();
                    let text = format!("java {}", join_arguments(&arguments));
                    let read = Startup::default().from_command(&text, major, "server.jar");
                    assert_eq!(read.unwrap(), (ram, startup), "Java {major}");
                }
            }
        }
    }

    #[test]
    fn newer_options_are_only_for_newer_java() {
        let has = |preset, major, option: &str| {
            let startup = Startup {
                preset,
                ..Startup::default()
            };
            let options = startup.java_options(4096, major).unwrap();
            options.iter().any(|o| o.contains(option))
        };
        assert!(!has(Preset::Shared, 8, "Periodic") && has(Preset::Shared, 17, "Periodic"));
        assert!(!has(Preset::Memory, 17, "Dedup") && has(Preset::Memory, 21, "Dedup"));
        for preset in [Preset::Memory, Preset::Modpack] {
            assert!(!has(preset, 21, "Compact") && has(preset, 25, "Compact"));
        }
    }

    /// `FOGAT_TEST_JAVAS`: the `java` programs, as `8=/path:21=/path`.
    #[test]
    #[ignore = "requires Java installed"]
    fn real_java_accepts_every_preset() {
        let javas = std::env::var("FOGAT_TEST_JAVAS").expect("FOGAT_TEST_JAVAS");
        for entry in javas.split(':') {
            let (major, program) = entry.split_once('=').expect("major=path");
            let major: i64 = major.parse().expect("a number");
            for preset in Preset::READY {
                let startup = Startup {
                    preset,
                    ..Startup::default()
                };
                for (ram, cores) in [(512, Some(1)), (2048, None), (12288, None)] {
                    let startup = Startup {
                        cpu_cores: cores,
                        ..startup.clone()
                    };
                    let Ok(options) = startup.java_options(ram, major) else {
                        assert!(preset == Preset::Zgc && major < 17);
                        continue;
                    };
                    let run = std::process::Command::new(program)
                        .args(&options)
                        .arg("-version")
                        .output()
                        .expect("Java runs");
                    let text = String::from_utf8_lossy(&run.stderr).to_lowercase()
                        + &String::from_utf8_lossy(&run.stdout).to_lowercase();
                    assert!(
                        run.status.success() && !text.contains("warning"),
                        "{preset:?} on Java {major} with {ram} MB:\n{text}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_written_command_goes_to_its_options() {
        let g1 = Startup {
            preset: Preset::G1,
            java_args: "-Da=b".to_string(),
            server_args: "--forceUpgrade".to_string(),
            java_major: Some(21),
            auto_start: true,
            ..Startup::default()
        };
        let text = |s: &Startup, ram| {
            format!(
                "java {}",
                join_arguments(&s.arguments(ram, 21, "server.jar").unwrap())
            )
        };
        // Written back as it is, nothing changes.
        assert_eq!(
            g1.from_command(&text(&g1, 2048), 21, "server.jar").unwrap(),
            (2048, g1.clone())
        );
        // Only what has its own option.
        let edited =
            text(&g1, 2048).replace("-Xmx2048M", "-Xms3G -Xmx3g -XX:ActiveProcessorCount=2");
        let (ram, made) = g1.from_command(&edited, 21, "server.jar").unwrap();
        assert_eq!(
            (ram, made.preset, made.reserve_ram, made.cpu_cores),
            (3072, Preset::G1, true, Some(2))
        );
        // A flag of the optimization: it is now the person's.
        let edited = text(&g1, 2048).replace("MaxGCPauseMillis=200", "MaxGCPauseMillis=50");
        let (_, made) = g1.from_command(&edited, 21, "server.jar").unwrap();
        assert_eq!((made.preset, made.java_args.as_str()), (Preset::Custom, ""));
        assert!(made.auto_start && made.java_major == Some(21));
        assert_eq!(text(&made, 2048), edited);
        // Going back by hand to a known one.
        let known = text(
            &Startup {
                preset: Preset::Zgc,
                ..Startup::default()
            },
            2048,
        );
        assert_eq!(
            made.from_command(&known, 21, "server.jar")
                .unwrap()
                .1
                .preset,
            Preset::Zgc
        );
        // A different start of the memory stays as written.
        let own = "java -Xmx4G -Xms1G -jar server.jar nogui";
        let (ram, made) = Startup::default()
            .from_command(own, 21, "server.jar")
            .unwrap();
        assert_eq!(
            (ram, made.preset, made.reserve_ram),
            (4096, Preset::Custom, false)
        );
        assert_eq!(
            text(&made, ram),
            "java -Xmx4096M -Xms1G -jar server.jar nogui"
        );
        for bad in [
            "",
            "rm -rf / -jar server.jar",
            "java -Xmx4G server.jar",
            "java -Xmx4G -jar other.jar",
            "java -jar server.jar",
            "java -Xmx4X -jar server.jar",
            "java -Xmx-4G -jar server.jar",
            "java -Xmx100M -jar server.jar",
            "java -Xmx1G -Xms2G -jar server.jar",
            "java -Xmx4G -cp x -jar server.jar",
            "java -Xmx4G loose -jar server.jar",
        ] {
            assert!(
                Startup::default()
                    .from_command(bad, 21, "server.jar")
                    .is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn joining_is_the_opposite_of_splitting() {
        let all = ["-Da=x y", "", "a\"b", "it's", "\"'\" ", "plain"].map(String::from);
        assert_eq!(split_arguments(&join_arguments(&all)).unwrap(), all);
    }

    #[test]
    fn rejects_what_would_break_the_start() {
        for text in ["-Xmx8G", "-jar other.jar", "nogui", "-Da=b loose"] {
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
