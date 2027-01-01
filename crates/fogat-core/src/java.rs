//! Java for running servers: detect a compatible installation or download
//! Temurin (Adoptium) of the major version Minecraft requires, verifying
//! the SHA-256 checksum published by Adoptium.

use crate::downloads::{download_file, http_client};
use crate::mcjars::ProgressCallback;
use crate::CoreError;
use serde_json::Value;
use std::path::{Path, PathBuf};

fn java_binary(dir: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        dir.join("bin").join("java.exe")
    }
    #[cfg(not(windows))]
    {
        dir.join("bin").join("java")
    }
}

/// The program that comes inside the phone app. Android only lets an app run
/// what was installed with it, so that program is who loads a downloaded Java.
#[cfg(target_os = "android")]
static RUNNER: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Asks the phone's program for a Java. The folder of that Java goes after it.
#[cfg(target_os = "android")]
pub const JAVA_ARGUMENT: &str = "--fogat-java";

/// Asks it for a downloaded program, which goes after it.
#[cfg(target_os = "android")]
pub const PROGRAM_ARGUMENT: &str = "--fogat-program";

/// Where the app says which servers of names the phone uses now, in a file
/// like `/etc/resolv.conf`. Android has none.
#[cfg(target_os = "android")]
pub const NAMES: &str = "FOGAT_NAMES";

#[cfg(target_os = "android")]
pub fn set_runner(program: PathBuf) {
    let _ = RUNNER.set(program);
}

#[cfg(target_os = "android")]
pub fn runner() -> Result<PathBuf, CoreError> {
    let missing = || CoreError::message("The app is not complete. Install it again.".to_string());
    RUNNER.get().cloned().ok_or_else(missing)
}

/// Starts `program`: a server's own one, or the `bin/java` of a Java.
#[cfg(not(target_os = "android"))]
pub(crate) fn command(program: &Path) -> std::process::Command {
    std::process::Command::new(program)
}

#[cfg(target_os = "android")]
pub(crate) fn command(program: &Path) -> std::process::Command {
    let alone = crate::soulshale::is_program(program)
        || crate::horizon::is_program(program)
        || crate::box64::is_program(program);
    if let (true, Some(runner)) = (alone, RUNNER.get()) {
        let mut command = std::process::Command::new(runner);
        command.arg(PROGRAM_ARGUMENT).arg(program);
        // Apps have no /tmp, and its own folder is the only one sure to be there.
        if let Some(folder) = program.parent() {
            command.env("TMPDIR", folder).env("HOME", folder);
        }
        if crate::horizon::is_program(program) {
            crate::horizon::make_room(&mut command);
        }
        return command;
    }
    let home = program.parent().and_then(Path::parent);
    let (Some(home), Some(runner)) = (home, RUNNER.get()) else {
        return std::process::Command::new(program);
    };
    // Apps have no /tmp. Beside the folder with all the Javas.
    let temp = home.ancestors().nth(2).unwrap_or(home).join("tmp");
    let _ = std::fs::create_dir_all(&temp);
    let mut option = std::ffi::OsString::from("-Djava.io.tmpdir=");
    option.push(&temp);
    let mut command = std::process::Command::new(runner);
    command
        .arg(JAVA_ARGUMENT)
        .arg(home)
        .arg(option)
        // These builds call themselves "internal", and Paper refuses that.
        .arg("-DPaper.IgnoreJavaVersion=true")
        .env("TMPDIR", &temp)
        .env("HOME", &temp);
    command
}

/// What `java -version` prints, or the file every Java has with the same.
fn version_text(bin: &Path) -> Option<String> {
    if cfg!(target_os = "android") {
        let text = std::fs::read_to_string(bin.parent()?.parent()?.join("release")).ok()?;
        return text
            .lines()
            .find(|line| line.starts_with("JAVA_VERSION="))
            .map(str::to_string);
    }
    let output = std::process::Command::new(bin)
        .arg("-version")
        .output()
        .ok()?;
    Some(format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    ))
}

fn java_major_of(bin: &Path) -> Option<i64> {
    let text = version_text(bin)?;
    for line in text.lines() {
        if let Some(start_idx) = line.find('"') {
            if let Some(fin) = line[start_idx + 1..].find('"') {
                let version = &line[start_idx + 1..start_idx + 1 + fin];
                let mayor: String = version.chars().take_while(|c| c.is_ascii_digit()).collect();
                if let Ok(n) = mayor.parse::<i64>() {
                    // Old 1.8/1.7 scheme: the real major is the second number.
                    if let Some(rest) = version.strip_prefix("1.") {
                        let second_part: String =
                            rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                        if let Ok(n2) = second_part.parse::<i64>() {
                            return Some(n2);
                        }
                    }
                    return Some(n);
                }
            }
        }
    }
    None
}

fn valid_candidate(bin: &Path, major: i64) -> Option<PathBuf> {
    if bin.is_file() && java_major_of(bin) == Some(major) {
        Some(bin.to_path_buf())
    } else {
        None
    }
}

/// True when `dir` contains a `bin/java` of exactly the requested major.
pub fn is_valid_path(dir: &Path, major: i64) -> bool {
    valid_candidate(&java_binary(dir), major).is_some()
}

/// Validates a user-configured Java directory for a major version and
/// returns it. Used when a path is saved from Settings.
pub fn validate_java_path(dir: &Path, major: i64) -> Result<PathBuf, CoreError> {
    let bin = java_binary(dir);
    if !bin.is_file() {
        return Err(CoreError::message(format!(
            "No java executable was found in {} (expected bin/java).",
            dir.display()
        )));
    }
    match java_major_of(&bin) {
        Some(found) if found == major => Ok(dir.to_path_buf()),
        Some(found) => Err(CoreError::message(format!(
            "The Java in {} is version {found}, but version {major} is required.",
            dir.display()
        ))),
        None => Err(CoreError::message(format!(
            "Could not read the version of the Java in {}.",
            dir.display()
        ))),
    }
}

/// Finds a Java of the requested major: the user-configured directory
/// first, then Fogat-managed, then the system (java_home on macOS,
/// /usr/lib/jvm on Linux) or PATH.
pub fn find_java(major: i64, managed_base: &Path, configured: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = configured {
        if let Some(bin) = valid_candidate(&java_binary(dir), major) {
            return Some(bin);
        }
    }
    let managed_bin = java_binary(&managed_base.join(format!("temurin-{major}")));
    if let Some(bin) = valid_candidate(&managed_bin, major) {
        return Some(bin);
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(output) = std::process::Command::new("/usr/libexec/java_home")
            .args(["-v", &major.to_string()])
            .output()
        {
            if output.status.success() {
                let home_dir = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if let Some(bin) = valid_candidate(&java_binary(Path::new(&home_dir)), major) {
                    return Some(bin);
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        if let Ok(entries) = std::fs::read_dir("/usr/lib/jvm") {
            for entry in entries.flatten() {
                if let Some(bin) = valid_candidate(&java_binary(&entry.path()), major) {
                    return Some(bin);
                }
            }
        }
    }

    #[cfg(windows)]
    {
        for base in [
            r"C:\Program Files\Eclipse Adoptium",
            r"C:\Program Files\Java",
        ] {
            if let Ok(entries) = std::fs::read_dir(base) {
                for entry in entries.flatten() {
                    if let Some(bin) = valid_candidate(&java_binary(&entry.path()), major) {
                        return Some(bin);
                    }
                }
            }
        }
    }

    let finder_cmd = if cfg!(windows) { "where" } else { "which" };
    if let Ok(output) = std::process::Command::new(finder_cmd).arg("java").output() {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            if let Some(line) = text.lines().next() {
                let bin = PathBuf::from(line.trim());
                if let Some(bin) = valid_candidate(&bin, major) {
                    return Some(bin);
                }
            }
        }
    }
    None
}

fn platform_params() -> Result<(&'static str, &'static str), CoreError> {
    let os = if cfg!(target_os = "macos") {
        "mac"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    };
    let arch = if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else if cfg!(target_arch = "x86_64") {
        "x64"
    } else {
        return Err(CoreError::message(
            "This architecture has no automatic Adoptium Java download.".to_string(),
        ));
    };
    Ok((os, arch))
}

/// Nobody official publishes Java for Android. These are the builds of OpenJDK
/// (GPL-2.0 with the Classpath exception) that Amethyst uses on phones.
#[cfg(target_os = "android")]
fn android_download(major: i64) -> Result<DescargaJdk, CoreError> {
    let (_, arch) = platform_params()?;
    let release: Value = http_client()?
        .get("https://api.github.com/repos/AngelAuraMC/angelauramc-openjdk-build/releases/tags/download")
        .send()
        .and_then(|resp| resp.error_for_status())
        .and_then(|resp| resp.json())
        .map_err(|err| CoreError::message(format!("Could not look for Java: {err}")))?;
    pick_android_asset(&release, major, arch)
        .ok_or_else(|| CoreError::message(format!("There is no Java {major} for this phone.")))
}

#[cfg(any(target_os = "android", test))]
fn pick_android_asset(release: &Value, major: i64, arch: &str) -> Option<DescargaJdk> {
    let arch = match arch {
        "aarch64" => "arm64",
        "x64" => "x86_64",
        _ => return None,
    };
    let wanted = format!("jre{major}-android-{arch}.tar.xz");
    let assets = release.get("assets")?.as_array()?;
    asset_of(assets.iter().find(|a| a["name"] == wanted.as_str())?)
}

struct DescargaJdk {
    url: String,
    checksum: String,
    size: u64,
}

/// Temurin's own releases on GitHub, for when Adoptium's API is down. Only
/// used if GitHub publishes the SHA-256 of the file.
#[cfg(not(target_os = "android"))]
fn github_download(major: i64) -> Result<DescargaJdk, CoreError> {
    let (os, arch) = platform_params()?;
    let release: Value = http_client()?
        .get(format!(
            "https://api.github.com/repos/adoptium/temurin{major}-binaries/releases/latest"
        ))
        .send()
        .and_then(|resp| resp.error_for_status())
        .and_then(|resp| resp.json())
        .map_err(|err| CoreError::message(format!("Could not query Adoptium for Java: {err}")))?;
    pick_github_asset(&release, os, arch).ok_or_else(|| {
        CoreError::message("Adoptium published no Java package for this platform.".to_string())
    })
}

#[cfg(not(target_os = "android"))]
fn pick_github_asset(release: &Value, os: &str, arch: &str) -> Option<DescargaJdk> {
    let wanted = format!("-jdk_{arch}_{os}_hotspot_");
    let extension = if os == "windows" { ".zip" } else { ".tar.gz" };
    release.get("assets")?.as_array()?.iter().find_map(|asset| {
        let name = asset.get("name")?.as_str()?;
        if !name.contains(&wanted) || !name.ends_with(extension) {
            return None;
        }
        asset_of(asset)
    })
}

/// None without a checksum: then it is not to be trusted.
fn asset_of(asset: &Value) -> Option<DescargaJdk> {
    Some(DescargaJdk {
        url: asset.get("browser_download_url")?.as_str()?.to_string(),
        checksum: asset
            .get("digest")?
            .as_str()?
            .strip_prefix("sha256:")?
            .to_string(),
        size: asset.get("size")?.as_u64()?,
    })
}

#[cfg(not(target_os = "android"))]
fn adoptium_download(major: i64) -> Result<DescargaJdk, CoreError> {
    let (os, arch) = platform_params()?;
    let url = format!(
        "https://api.adoptium.net/v3/assets/feature_releases/{major}/ga?architecture={arch}&image_type=jdk&jvm_impl=hotspot&os={os}&project=jdk"
    );
    let resp = http_client()?
        .get(&url)
        .send()
        .map_err(|err| CoreError::message(format!("Could not query Adoptium for Java: {err}")))?;
    if !resp.status().is_success() {
        return Err(CoreError::message(format!(
            "Adoptium did not return Java {major} for this platform (HTTP {}).",
            resp.status()
        )));
    }
    let download_data: Value = resp
        .json()
        .map_err(|err| CoreError::message(format!("Invalid response from Adoptium: {err}")))?;
    let package = download_data
        .as_array()
        .and_then(|list| list.first())
        .and_then(|release| release.get("binaries"))
        .and_then(|binaries| binaries.as_array())
        .and_then(|list| list.first())
        .and_then(|binary| binary.get("package"))
        .ok_or_else(|| {
            CoreError::message("Adoptium published no Java package for this platform.".to_string())
        })?;
    let text = |key: &str| {
        package
            .get(key)
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    };
    let url = text("link")
        .ok_or_else(|| CoreError::message("Adoptium gave no download link.".to_string()))?;
    let checksum = text("checksum").unwrap_or_default();
    let size = package.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
    Ok(DescargaJdk {
        url,
        checksum,
        size,
    })
}

fn find_java_binary(dir: &Path, depth: usize) -> Option<PathBuf> {
    let bin = java_binary(dir);
    if bin.is_file() {
        return Some(bin);
    }
    if depth == 0 {
        return None;
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Some(found) = find_java_binary(&path, depth - 1) {
                    return Some(found);
                }
            }
        }
    }
    None
}

/// Returns the `java` binary of the requested major version, downloading
/// it from Adoptium (SHA-256 verified) if no compatible one exists.
pub fn ensure_java(
    major: i64,
    managed_base: &Path,
    configured: Option<&Path>,
    mut progress: ProgressCallback<'_>,
) -> Result<PathBuf, CoreError> {
    if let Some(bin) = find_java(major, managed_base, configured) {
        progress(format!("Java {major} is already on this PC."));
        return Ok(bin);
    }
    #[cfg(target_os = "android")]
    let download_data = android_download(major)?;
    #[cfg(not(target_os = "android"))]
    let download_data = adoptium_download(major).or_else(|err| {
        crate::logs::error(&err.to_string());
        github_download(major)
    })?;
    std::fs::create_dir_all(managed_base)
        .map_err(|err| CoreError::message(format!("Could not create the Java folder: {err}")))?;
    let is_zip = cfg!(windows);
    let file_name = if is_zip { "jdk.zip" } else { "jdk.tar" };
    let archive_file = managed_base.join(file_name);
    progress(if cfg!(target_os = "android") {
        format!("Downloading Java {major}…")
    } else {
        format!("Downloading Java {major} (Temurin)…")
    });
    let checksum = if download_data.checksum.is_empty() {
        None
    } else {
        Some(download_data.checksum.as_str())
    };
    download_file(
        &download_data.url,
        &archive_file,
        download_data.size,
        checksum,
        None,
        None,
        &mut progress,
    )?;

    let temp = managed_base.join(format!(".extract-{major}"));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).map_err(|err| {
        CoreError::message(format!("Could not create the temporary Java folder: {err}"))
    })?;
    let extraction = if is_zip {
        extract_zip(&archive_file, &temp)
    } else {
        extract_tar(&archive_file, &temp)
    };
    let _ = std::fs::remove_file(&archive_file);
    extraction?;
    let found_bin = find_java_binary(&temp, 4).ok_or_else(|| {
        CoreError::message("The downloaded Java does not contain the java executable.".to_string())
    })?;
    // Walk up to the JDK root (the folder containing bin/java).
    let root = found_bin
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .ok_or_else(|| {
            CoreError::message("The downloaded Java has an unexpected structure.".to_string())
        })?;
    let dest = managed_base.join(format!("temurin-{major}"));
    let _ = std::fs::remove_dir_all(&dest);
    std::fs::rename(&root, &dest)
        .map_err(|err| CoreError::message(format!("Could not save the downloaded Java: {err}")))?;
    let _ = std::fs::remove_dir_all(&temp);
    let bin = java_binary(&dest);
    if java_major_of(&bin) == Some(major) {
        progress(format!("Java {major} installed."));
        Ok(bin)
    } else {
        Err(CoreError::message(format!(
            "The installed Java is not the requested version {major}."
        )))
    }
}

fn extract_tar(archive_file: &Path, dest: &Path) -> Result<(), CoreError> {
    let file_handle = std::fs::File::open(archive_file)
        .map_err(|err| CoreError::message(format!("Could not open the downloaded Java: {err}")))?;
    #[cfg(target_os = "android")]
    let plain = xz2::read::XzDecoder::new(std::io::BufReader::new(file_handle));
    #[cfg(not(target_os = "android"))]
    let plain = flate2::read::GzDecoder::new(file_handle);
    let mut tar = tar::Archive::new(plain);
    for entry in tar
        .entries()
        .map_err(|err| CoreError::message(format!("The downloaded Java is damaged: {err}")))?
    {
        let mut entry = entry
            .map_err(|err| CoreError::message(format!("The downloaded Java is damaged: {err}")))?;
        let rel_path = entry
            .path()
            .map_err(|err| {
                CoreError::message(format!("Unreadable entry in the Java archive: {err}"))
            })?
            .to_path_buf();
        // Reject paths that escape the temporary destination.
        if rel_path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(CoreError::message(
                "The downloaded Java contains a path outside its folder.".to_string(),
            ));
        }
        entry
            .unpack(dest.join(rel_path))
            .map_err(|err| CoreError::message(format!("Could not unpack the Java: {err}")))?;
    }
    Ok(())
}

fn extract_zip(archive_file: &Path, dest: &Path) -> Result<(), CoreError> {
    let file_handle = std::fs::File::open(archive_file)
        .map_err(|err| CoreError::message(format!("Could not open the downloaded Java: {err}")))?;
    let mut zip = zip::ZipArchive::new(file_handle).map_err(|err| {
        CoreError::message(format!("The downloaded Java is not a valid zip: {err}"))
    })?;
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|err| CoreError::message(format!("Unreadable zip entry: {err}")))?;
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            return Err(CoreError::message(
                "The downloaded Java contains a path outside its folder.".to_string(),
            ));
        };
        let output = dest.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&output).map_err(|err| {
                CoreError::message(format!("Could not create a Java folder: {err}"))
            })?;
            continue;
        }
        if let Some(parent) = output.parent() {
            std::fs::create_dir_all(parent).map_err(|err| {
                CoreError::message(format!("Could not create a Java folder: {err}"))
            })?;
        }
        let mut archivo_salida = std::fs::File::create(&output)
            .map_err(|err| CoreError::message(format!("Could not write the Java: {err}")))?;
        std::io::copy(&mut entry, &mut archivo_salida)
            .map_err(|err| CoreError::message(format!("Could not unpack the Java: {err}")))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_asset_needs_a_checksum_and_the_right_platform() {
        let asset = |name: &str, digest: Value| {
            serde_json::json!({
                "name": name, "digest": digest, "size": 5,
                "browser_download_url": format!("https://github.com/{name}")
            })
        };
        let release = serde_json::json!({ "assets": [
            asset("OpenJDK21U-jdk_x64_mac_hotspot_21.pkg", "sha256:aa".into()),
            asset("OpenJDK21U-jdk_aarch64_mac_hotspot_21.tar.gz", "sha256:bb".into()),
            asset("OpenJDK21U-jdk_x64_mac_hotspot_21.tar.gz", "sha256:cc".into()),
            asset("OpenJDK21U-jdk_x64_windows_hotspot_21.zip", Value::Null),
        ]});
        assert_eq!(
            pick_github_asset(&release, "mac", "x64").unwrap().checksum,
            "cc"
        );
        assert!(pick_github_asset(&release, "windows", "x64").is_none());
    }

    #[test]
    fn a_phone_gets_the_java_of_its_processor() {
        let asset = |name: &str, digest: Value| {
            serde_json::json!({
                "name": name, "digest": digest, "size": 5,
                "browser_download_url": format!("https://github.com/{name}")
            })
        };
        let release = serde_json::json!({ "assets": [
            asset("jre21-android-arm.tar.xz", "sha256:aa".into()),
            asset("jre21-android-arm64.tar.xz", "sha256:bb".into()),
            asset("jre25-android-arm64.tar.xz", "sha256:cc".into()),
            asset("jre17-android-arm64.tar.xz", Value::Null),
        ]});
        let sum = |major| pick_android_asset(&release, major, "aarch64").map(|a| a.checksum);
        assert_eq!(sum(21).as_deref(), Some("bb"));
        assert_eq!(sum(25).as_deref(), Some("cc"));
        assert_eq!(sum(17), None, "without a checksum it is not used");
        assert!(pick_android_asset(&release, 21, "x64").is_none());
    }
}
