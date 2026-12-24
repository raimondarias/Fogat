//! mcjars.app client (API v3 for builds and v1 for the Java version).
//! A single source for the server JARs of the seven supported types.

use crate::CoreError;
use serde::Deserialize;

const API_V3: &str = "https://versions.mcjars.app/api/v3";
const API_V1: &str = "https://versions.mcjars.app/api/v1";

pub type ProgressCallback<'a> = &'a mut (dyn FnMut(String) + Send);

#[derive(Debug, Clone, Deserialize)]
pub struct Build {
    pub uuid: String,
    pub name: String,
    #[serde(default)]
    pub installation: Vec<Vec<InstallationStep>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum InstallationStep {
    Download {
        url: String,
        file: String,
        size: u64,
    },
    Unzip {
        file: String,
        location: String,
    },
    Remove {
        location: String,
    },
}

#[derive(Debug, Deserialize)]
struct LatestResponse {
    build: Build,
}

#[derive(Debug, Deserialize)]
struct VersionsResponse {
    versions: VersionsPage,
}

#[derive(Debug, Deserialize)]
struct VersionsPage {
    data: Vec<VersionEntry>,
}

#[derive(Debug, Deserialize)]
struct VersionEntry {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    supported: bool,
}

#[derive(Debug, Deserialize)]
struct VersionInfoResponse {
    version: VersionInfo,
}

#[derive(Debug, Deserialize)]
struct VersionInfo {
    java: Option<i64>,
}

fn client() -> Result<reqwest::blocking::Client, CoreError> {
    reqwest::blocking::Client::builder()
        .user_agent("Fogat/0.1 (+https://github.com/raimondarias/Fogat)")
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|err| CoreError::message(format!("Failed to prepare the connection: {err}")))
}

fn slug(kind: &str) -> String {
    kind.to_lowercase()
}

/// Latest published build of a type for a Minecraft version.
pub fn latest_build(kind: &str, version: &str) -> Result<Build, CoreError> {
    let url = format!(
        "{}/builds/types/{}/versions/{}/latest",
        API_V3,
        slug(kind),
        version
    );
    let resp = client()?
        .get(&url)
        .send()
        .map_err(|err| CoreError::message(format!("Failed to contact mcjars.app: {err}")))?;
    if !resp.status().is_success() {
        return Err(CoreError::message(format!(
            "mcjars.app has no {kind} build for Minecraft {version} (HTTP {}).",
            resp.status()
        )));
    }
    let data: LatestResponse = resp
        .json()
        .map_err(|err| CoreError::message(format!("Invalid response from mcjars.app: {err}")))?;
    if data.build.installation.is_empty() {
        return Err(CoreError::message(format!(
            "The {kind} build for Minecraft {version} has no installation steps."
        )));
    }
    Ok(data.build)
}

/// Minecraft versions with a build of this type, from newest to oldest.
pub fn list_versions(kind: &str) -> Result<Vec<String>, CoreError> {
    let url = format!("{}/builds/types/{}/versions", API_V3, slug(kind));
    let resp = client()?
        .get(&url)
        .send()
        .map_err(|err| CoreError::message(format!("Failed to contact mcjars.app: {err}")))?;
    if !resp.status().is_success() {
        return Err(CoreError::message(format!(
            "mcjars.app did not return versions of {kind} (HTTP {}).",
            resp.status()
        )));
    }
    let data: VersionsResponse = resp
        .json()
        .map_err(|err| CoreError::message(format!("Invalid response from mcjars.app: {err}")))?;
    let versions: Vec<String> = data
        .versions
        .data
        .into_iter()
        .filter(|v| v.supported && v.kind.eq_ignore_ascii_case("release"))
        .map(|v| v.id)
        .collect();
    if versions.is_empty() {
        return Err(CoreError::message(format!(
            "mcjars.app does not list any published versions of {kind}."
        )));
    }
    Ok(versions)
}

/// Major Java version required by a Minecraft version (according to mcjars.app).
pub fn required_java(version: &str) -> Result<i64, CoreError> {
    let url = format!("{}/version/{}", API_V1, version);
    let resp = client()?
        .get(&url)
        .send()
        .map_err(|err| CoreError::message(format!("Failed to contact mcjars.app: {err}")))?;
    if !resp.status().is_success() {
        return Err(CoreError::message(format!(
            "mcjars.app does not know Minecraft version {version} (HTTP {}).",
            resp.status()
        )));
    }
    let data: VersionInfoResponse = resp
        .json()
        .map_err(|err| CoreError::message(format!("Invalid response from mcjars.app: {err}")))?;
    data.version
        .java
        .filter(|major| *major >= 8)
        .ok_or_else(|| {
            CoreError::message(format!(
                "Could not determine which Java version Minecraft {version} requires."
            ))
        })
}
