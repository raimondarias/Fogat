//! Modrinth API client (v2): project search and version listings with
//! download files and hashes, used to install mods and plugins.

use crate::CoreError;
use serde::Deserialize;

const API: &str = "https://api.modrinth.com/v2";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub icon_url: Option<String>,
    pub downloads: i64,
    pub project_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ModFile {
    pub url: String,
    pub filename: String,
    #[serde(default)]
    pub primary: bool,
    pub size: u64,
    #[serde(default)]
    pub hashes: ModHashes,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct ModHashes {
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub sha512: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Dependency {
    #[serde(default)]
    pub version_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    pub dependency_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct VersionInfo {
    pub id: String,
    pub version_number: String,
    #[serde(default)]
    pub date_published: Option<String>,
    #[serde(default)]
    pub downloads: i64,
    #[serde(default)]
    pub files: Vec<ModFile>,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
}

impl VersionInfo {
    pub fn primary_file(&self) -> Result<&ModFile, CoreError> {
        self.files
            .iter()
            .find(|f| f.primary)
            .or_else(|| self.files.first())
            .ok_or_else(|| {
                CoreError::message(format!(
                    "Version {} has no downloadable file.",
                    self.version_number
                ))
            })
    }
}

#[derive(Debug, Deserialize)]
struct SearchResponse {
    hits: Vec<SearchHit>,
}

#[derive(Debug, Deserialize)]
struct SearchHit {
    project_id: String,
    slug: String,
    title: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    icon_url: Option<String>,
    #[serde(default)]
    downloads: i64,
    project_type: String,
}

#[derive(Debug, Deserialize)]
struct ProjectInfo {
    title: String,
}

fn client() -> Result<reqwest::blocking::Client, CoreError> {
    reqwest::blocking::Client::builder()
        .user_agent("Fogat/0.1 (+https://github.com/raimondarias/Fogat)")
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|err| CoreError::message(format!("Could not prepare the connection: {err}")))
}

fn fallible(
    resp: reqwest::blocking::Response,
    que: &str,
) -> Result<reqwest::blocking::Response, CoreError> {
    if resp.status().is_success() {
        Ok(resp)
    } else {
        Err(CoreError::message(format!(
            "Modrinth did not return {que} (HTTP {}).",
            resp.status()
        )))
    }
}

/// Searches mods and plugins by name.
pub fn search(query: &str, limit: u32) -> Result<Vec<ProjectSummary>, CoreError> {
    const FACETS: &str = "[[\"project_type:mod\",\"project_type:plugin\"]]";
    let url = reqwest::Url::parse(&format!("{API}/search"))
        .map_err(|err| CoreError::message(format!("Invalid Modrinth URL: {err}")))?;
    let resp = client()?
        .get(url)
        .query(&[
            ("query", query),
            ("limit", &limit.to_string()),
            ("facets", FACETS),
        ])
        .send()
        .map_err(|err| CoreError::message(format!("Could not reach Modrinth: {err}")))?;
    let data: SearchResponse = fallible(resp, "search results")?
        .json()
        .map_err(|err| CoreError::message(format!("Invalid response from Modrinth: {err}")))?;
    Ok(data
        .hits
        .into_iter()
        .map(|hit| ProjectSummary {
            project_id: hit.project_id,
            slug: hit.slug,
            title: hit.title,
            description: hit.description.unwrap_or_default(),
            icon_url: hit.icon_url,
            downloads: hit.downloads,
            project_type: hit.project_type,
        })
        .collect())
}

/// Versions of a project compatible with a game version and any of the loaders.
pub fn project_versions(
    project_id: &str,
    game_version: &str,
    loaders: &[&str],
) -> Result<Vec<VersionInfo>, CoreError> {
    let loaders_json = serde_json::to_string(loaders).unwrap_or_else(|_| "[]".to_string());
    let game_json = serde_json::to_string(&[game_version]).unwrap_or_else(|_| "[]".to_string());
    let url = reqwest::Url::parse(&format!("{API}/project/{project_id}/version"))
        .map_err(|err| CoreError::message(format!("Invalid Modrinth URL: {err}")))?;
    let resp = client()?
        .get(url)
        .query(&[("loaders", &loaders_json), ("game_versions", &game_json)])
        .send()
        .map_err(|err| CoreError::message(format!("Could not reach Modrinth: {err}")))?;
    let data: Vec<VersionInfo> = fallible(resp, "project versions")?
        .json()
        .map_err(|err| CoreError::message(format!("Invalid response from Modrinth: {err}")))?;
    Ok(data)
}

pub fn version_by_id(version_id: &str) -> Result<VersionInfo, CoreError> {
    let resp = client()?
        .get(format!("{API}/version/{version_id}"))
        .send()
        .map_err(|err| CoreError::message(format!("Could not reach Modrinth: {err}")))?;
    fallible(resp, "the requested version")?
        .json()
        .map_err(|err| CoreError::message(format!("Invalid response from Modrinth: {err}")))
}

pub fn project_title(project_id: &str) -> Option<String> {
    let resp = client()
        .ok()?
        .get(format!("{API}/project/{project_id}"))
        .send()
        .ok()?;
    let info: ProjectInfo = resp.json().ok()?;
    Some(info.title)
}

/// Target folder inside the server and accepted Modrinth loaders for a kind.
/// Paper/Purpur servers also accept Spigot/Bukkit plugins.
pub fn loaders_for_kind(kind: &str) -> Result<(&'static str, Vec<&'static str>), CoreError> {
    match kind {
        "Paper" => Ok(("plugins", vec!["paper", "purpur", "spigot", "bukkit"])),
        "Purpur" => Ok(("plugins", vec!["purpur", "paper", "spigot", "bukkit"])),
        "Fabric" => Ok(("mods", vec!["fabric"])),
        "Forge" => Ok(("mods", vec!["forge"])),
        "NeoForge" => Ok(("mods", vec!["neoforge"])),
        "Quilt" => Ok(("mods", vec!["quilt"])),
        "Vanilla" => Err(CoreError::message(
            "Vanilla servers cannot load mods or plugins. Create a Paper, Fabric or other loader server first.".to_string(),
        )),
        otro => Err(CoreError::message(format!("Unknown server type: {otro}"))),
    }
}
