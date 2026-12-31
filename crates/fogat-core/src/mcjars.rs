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
    /// Arclight builds carry their loader here, as a `-forge`, `-neoforge`
    /// or `-fabric` suffix on the project version. Types without one of their own say null.
    #[serde(default)]
    pub project_version_id: Option<String>,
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
    crate::downloads::http_client_with_timeout(120)
}

fn slug(kind: &str) -> String {
    kind.to_lowercase()
}

/// Builds of a type for a Minecraft version, newest first.
#[derive(Debug, Deserialize)]
struct BuildsResponse {
    builds: BuildsPage,
}

#[derive(Debug, Deserialize)]
struct BuildsPage {
    data: Vec<Build>,
}

/// The newest build of one loader variant (Arclight: forge, neoforge, fabric).
fn pick_variant<'a>(builds: &'a [Build], variant: &str) -> Option<&'a Build> {
    let suffix = format!("-{variant}");
    builds.iter().find(|build| {
        build
            .project_version_id
            .as_deref()
            .is_some_and(|id| id.ends_with(&suffix))
    })
}

/// Latest published build of a type for a Minecraft version. With a variant,
/// the newest build of that variant instead (Arclight only).
pub fn latest_build_for(
    kind: &str,
    version: &str,
    variant: Option<&str>,
) -> Result<Build, CoreError> {
    if let Some(variant) = variant {
        let url = format!(
            "{}/builds/types/{}/versions/{}",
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
        let data: BuildsResponse = resp.json().map_err(|err| {
            CoreError::message(format!("Invalid response from mcjars.app: {err}"))
        })?;
        let build = pick_variant(&data.builds.data, variant).ok_or_else(|| {
            CoreError::message(format!(
                "mcjars.app has no {variant} build of {kind} for Minecraft {version}."
            ))
        })?;
        if build.installation.is_empty() {
            return Err(CoreError::message(format!(
                "The {kind} build for Minecraft {version} has no installation steps."
            )));
        }
        return Ok(build.clone());
    }
    latest_build(kind, version)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn build(project_version_id: &str) -> Build {
        Build {
            uuid: String::new(),
            name: project_version_id.to_string(),
            project_version_id: Some(project_version_id.to_string()),
            installation: Vec::new(),
        }
    }

    #[test]
    fn reads_builds_without_a_project_version() {
        let answer = r#"{"build":{"uuid":"a","name":"64","project_version_id":null,
            "installation":[[{"type":"download","url":"https://a/b.jar","file":"b.jar","size":1}]]}}"#;
        let read: LatestResponse = serde_json::from_str(answer).unwrap();
        assert_eq!(read.build.project_version_id, None);
        assert_eq!(read.build.installation.len(), 1);
    }

    #[test]
    fn picks_the_newest_build_of_each_arclight_variant() {
        let builds = vec![
            build("1.0.2-SNAPSHOT-a-neoforge"),
            build("1.0.2-SNAPSHOT-a-forge"),
            build("1.0.2-SNAPSHOT-a-fabric"),
            build("1.0.2-SNAPSHOT-b-neoforge"),
        ];
        assert_eq!(
            pick_variant(&builds, "neoforge").map(|b| b.name.as_str()),
            Some("1.0.2-SNAPSHOT-a-neoforge")
        );
        assert_eq!(
            pick_variant(&builds, "forge").map(|b| b.name.as_str()),
            Some("1.0.2-SNAPSHOT-a-forge")
        );
        assert_eq!(
            pick_variant(&builds, "fabric").map(|b| b.name.as_str()),
            Some("1.0.2-SNAPSHOT-a-fabric")
        );
        assert!(pick_variant(&builds, "quilt").is_none());
    }
}
