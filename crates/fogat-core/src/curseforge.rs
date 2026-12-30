//! CurseForge content through Fogat's own catalog, which keeps the API key on
//! the server. Nothing here talks to CurseForge directly: every request is
//! signed with this PC's key, and the catalog only answers what was asked.

use crate::mcjars::ProgressCallback;
use crate::modrinth::{
    ContentKind, Dependency, Filters, ModFile, ModHashes, ProjectSummary, SearchPage, Sort,
    VersionInfo,
};
use crate::CoreError;
use fogat_protocol::keys;
use reqwest::blocking::{Client, Response};
use reqwest::Method;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use sha1::Digest as _;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

pub const CATALOG: &str = "https://catalog.xero.lol";

/// What CurseForge gives at once, and how far a search goes.
const PAGE: u32 = 50;
const MOST_RESULTS: u32 = 10_000;

pub fn project_id(id: u32) -> String {
    format!("cf:{id}")
}

pub fn version_id(project: u32, file: u32) -> String {
    format!("cf:{project}:{file}")
}

pub fn is_curseforge(id: &str) -> bool {
    id.starts_with("cf:")
}

/// Parses `cf:<number>`.
pub fn parse_project(id: &str) -> Option<u32> {
    let rest = id.strip_prefix("cf:")?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    rest.parse().ok()
}

/// Parses `cf:<project>:<file>`.
pub fn parse_version(id: &str) -> Option<(u32, u32)> {
    let rest = id.strip_prefix("cf:")?;
    let (project, file) = rest.split_once(':')?;
    let numeric = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !numeric(project) || !numeric(file) {
        return None;
    }
    Some((project.parse().ok()?, file.parse().ok()?))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfSearch {
    #[serde(default)]
    hits: Vec<CfProject>,
    #[serde(default)]
    total: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfProject {
    project_id: String,
    #[serde(default)]
    slug: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    icon_url: Option<String>,
    #[serde(default)]
    downloads: i64,
    #[serde(default)]
    follows: i64,
    #[serde(default)]
    author: String,
    #[serde(default)]
    updated: Option<String>,
    #[serde(default)]
    categories: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfVersion {
    id: String,
    project_id: String,
    #[serde(default)]
    version_number: String,
    #[serde(default)]
    version_type: String,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
    #[serde(default)]
    date_published: Option<String>,
    #[serde(default)]
    downloads: i64,
    #[serde(default)]
    files: Vec<CfFile>,
    #[serde(default)]
    dependencies: Vec<CfDependency>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfFile {
    url: String,
    filename: String,
    #[serde(default)]
    primary: bool,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    hashes: CfHashes,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfHashes {
    #[serde(default)]
    sha1: Option<String>,
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    sha512: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfDependency {
    #[serde(default)]
    project_id: Option<String>,
    #[serde(default)]
    version_id: Option<String>,
    #[serde(default)]
    dependency_type: String,
}

impl From<CfVersion> for VersionInfo {
    fn from(one: CfVersion) -> Self {
        Self {
            id: one.id,
            project_id: one.project_id,
            version_number: one.version_number,
            version_type: one.version_type,
            game_versions: one.game_versions,
            loaders: one.loaders,
            date_published: one.date_published,
            downloads: one.downloads,
            files: one
                .files
                .into_iter()
                .map(|file| ModFile {
                    url: file.url,
                    filename: file.filename,
                    primary: file.primary,
                    size: file.size,
                    hashes: ModHashes {
                        sha1: file.hashes.sha1,
                        sha256: file.hashes.sha256,
                        sha512: file.hashes.sha512,
                    },
                })
                .collect(),
            dependencies: one
                .dependencies
                .into_iter()
                .map(|dep| Dependency {
                    version_id: dep.version_id,
                    project_id: dep.project_id,
                    dependency_type: dep.dependency_type,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfMod {
    #[serde(default)]
    id: u32,
    #[serde(default)]
    name: String,
    #[serde(default)]
    icon_url: Option<String>,
}

pub struct Catalog {
    client: Client,
    base: String,
    key: keys::Key,
}

impl Catalog {
    pub fn new(key: keys::Key) -> Result<Self, CoreError> {
        Self::at(CATALOG, key)
    }

    /// Another address is only for tests on this PC.
    pub fn at(base: &str, key: keys::Key) -> Result<Self, CoreError> {
        let client = Client::builder()
            .user_agent(crate::downloads::USER_AGENT)
            .https_only(!base.starts_with("http://127.0.0.1"))
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(600))
            .build()
            .map_err(|err| {
                CoreError::message(format!("Could not prepare the connection: {err}"))
            })?;
        Ok(Self {
            client,
            base: base.trim_end_matches('/').to_string(),
            key,
        })
    }

    fn signed(&self, method: &str, path: &str, body: &[u8]) -> (String, String, String) {
        let time = keys::now();
        let text = keys::request_text(method, path, time, body);
        (self.key.public(), time.to_string(), self.key.sign(&text))
    }

    fn explain(status: u16, code: &str) -> CoreError {
        let text = match code {
            "nodist" => "The author does not allow downloading this project through other apps.",
            "upstream" | "upstream-busy" => {
                "CurseForge could not complete the request. Try again later."
            }
            "notfound" => "That project or file no longer exists on CurseForge.",
            "slow" => "Too many requests to CurseForge. Wait a moment and try again.",
            "invalid" => "That CurseForge request is not valid.",
            "signature" | "clock" => {
                "Fogat could not sign the request to its catalog. Update the clock or reopen Fogat."
            }
            _ => {
                return CoreError::message(format!(
                    "CurseForge could not complete the request (HTTP {status})."
                ))
            }
        };
        CoreError::message(text.to_string())
    }

    fn request<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<T, CoreError> {
        let body_bytes = match body {
            Some(body) => serde_json::to_vec(body)
                .map_err(|err| CoreError::message(format!("Invalid request: {err}")))?,
            None => Vec::new(),
        };
        let (device, time, signature) = self.signed(method.as_str(), path, &body_bytes);
        let mut request = self
            .client
            .request(method, format!("{}{path}", self.base))
            .header("x-fogat-device", device)
            .header("x-fogat-time", time)
            .header("x-fogat-signature", signature)
            .header("accept", "application/json");
        if body.is_some() {
            request = request
                .header("content-type", "application/json")
                .body(body_bytes);
        }
        let answer = request
            .send()
            .map_err(|err| CoreError::message(format!("Could not reach Fogat's catalog: {err}")))?;
        let status = answer.status();
        let text = answer.text().map_err(|err| {
            CoreError::message(format!("Could not read the catalog answer: {err}"))
        })?;
        if !status.is_success() {
            let code = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|value| value["error"].as_str().map(String::from))
                .unwrap_or_default();
            return Err(Self::explain(status.as_u16(), &code));
        }
        serde_json::from_str(&text)
            .map_err(|err| CoreError::message(format!("Invalid answer from the catalog: {err}")))
    }

    fn versions_raw(&self, body: &Value) -> Result<Vec<CfVersion>, CoreError> {
        let answer: Value = self.request(Method::POST, "/v1/curseforge/versions", Some(body))?;
        let list = if let Some(list) = answer.as_array() {
            list.clone()
        } else if let Some(list) = answer.get("versions").and_then(|v| v.as_array()) {
            list.clone()
        } else if answer.is_object() {
            vec![answer]
        } else {
            Vec::new()
        };
        list.into_iter()
            .map(|one| {
                serde_json::from_value(one).map_err(|err| {
                    CoreError::message(format!("Invalid version from the catalog: {err}"))
                })
            })
            .collect()
    }

    pub fn search(
        &self,
        kind: ContentKind,
        plugin: bool,
        filters: &Filters,
    ) -> Result<SearchPage, CoreError> {
        let kind = match kind {
            ContentKind::Modpack => "modpack",
            ContentKind::Mod => {
                if plugin {
                    "plugin"
                } else {
                    "mod"
                }
            }
            ContentKind::Datapack => {
                return Err(CoreError::message(
                    "CurseForge does not have data packs. Search Modrinth for those.".to_string(),
                ))
            }
        };
        let sort = match filters.sort {
            Sort::Relevance => "relevance",
            Sort::Downloads => "downloads",
            Sort::Follows => "downloads",
            Sort::Newest => "newest",
            Sort::Updated => "updated",
        };
        let ask = |limit: u32, offset: u32| -> Result<CfSearch, CoreError> {
            let body = json!({
                "kind": kind,
                "query": filters.query.trim(),
                "gameVersion": filters.game_version,
                "loaders": filters.loaders,
                "sort": sort,
                "limit": limit,
                "offset": offset.min(MOST_RESULTS - limit),
            });
            self.request(Method::POST, "/v1/curseforge/search", Some(&body))
        };
        let limit = filters.limit.clamp(1, 100);
        let first = limit.min(PAGE);
        let mut answer = ask(first, filters.offset)?;
        // CurseForge gives fifty at most at a time.
        let next = filters.offset.saturating_add(first);
        if limit > first && next < answer.total {
            answer.hits.extend(ask(limit - first, next)?.hits);
        }
        Ok(SearchPage {
            hits: answer
                .hits
                .into_iter()
                .map(|one| ProjectSummary {
                    project_id: one.project_id,
                    slug: one.slug,
                    title: one.title,
                    description: one.description,
                    icon_url: one.icon_url,
                    downloads: one.downloads,
                    follows: one.follows,
                    author: one.author,
                    updated: one.updated,
                    categories: one.categories,
                })
                .collect(),
            total: answer.total.min(MOST_RESULTS),
        })
    }

    pub fn versions(
        &self,
        project_id: &str,
        game_version: Option<&str>,
        loaders: &[&str],
        file_id: Option<&str>,
    ) -> Result<Vec<VersionInfo>, CoreError> {
        let project = parse_project(project_id).ok_or_else(|| {
            CoreError::message("That CurseForge project id is not valid.".to_string())
        })?;
        let file = match file_id {
            Some(id) => Some(parse_version(id).map(|(_, f)| f).ok_or_else(|| {
                CoreError::message("That CurseForge file id is not valid.".to_string())
            })?),
            None => None,
        };
        let body = json!({
            "projectId": project,
            "gameVersion": game_version,
            "loaders": loaders,
            "fileId": file,
        });
        let list = self.versions_raw(&body)?;
        Ok(list.into_iter().map(VersionInfo::from).collect())
    }

    /// Versions of a modpack that its author also prepared for servers; the
    /// file of each one is that server pack.
    pub fn server_packs(
        &self,
        project_id: &str,
        game_version: Option<&str>,
    ) -> Result<Vec<VersionInfo>, CoreError> {
        let project = parse_project(project_id).ok_or_else(|| {
            CoreError::message("That CurseForge project id is not valid.".to_string())
        })?;
        let body = json!({
            "projectId": project,
            "gameVersion": game_version,
            "serverPack": true,
        });
        let list = self.versions_raw(&body)?;
        Ok(list.into_iter().map(VersionInfo::from).collect())
    }

    /// The server pack of one version of a modpack.
    pub fn server_pack(&self, version_id: &str) -> Result<VersionInfo, CoreError> {
        let (project, file) = parse_version(version_id).ok_or_else(|| {
            CoreError::message("That CurseForge file id is not valid.".to_string())
        })?;
        let body = json!({
            "projectId": project,
            "fileId": file,
            "serverPack": true,
        });
        self.versions_raw(&body)?
            .into_iter()
            .next()
            .map(VersionInfo::from)
            .ok_or_else(|| CoreError::message("That CurseForge file no longer exists.".to_string()))
    }

    pub fn file(&self, project_id: &str, version_id: &str) -> Result<VersionInfo, CoreError> {
        let (project, file) = parse_version(version_id).ok_or_else(|| {
            CoreError::message("That CurseForge file id is not valid.".to_string())
        })?;
        if let Some(other) = parse_project(project_id) {
            if other != project {
                return Err(CoreError::message(
                    "That CurseForge file does not belong to the project.".to_string(),
                ));
            }
        }
        let body = json!({
            "projectId": project,
            "fileId": file,
        });
        self.versions_raw(&body)?
            .into_iter()
            .next()
            .map(VersionInfo::from)
            .ok_or_else(|| CoreError::message("That CurseForge file no longer exists.".to_string()))
    }

    fn mods(&self, projects: &[String]) -> Result<Vec<CfMod>, CoreError> {
        let ids: Vec<u32> = projects.iter().filter_map(|id| parse_project(id)).collect();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let answer: Value = self.request(
            Method::POST,
            "/v1/curseforge/mods",
            Some(&json!({ "ids": ids })),
        )?;
        let list = answer
            .get("mods")
            .and_then(|v| v.as_array())
            .cloned()
            .or_else(|| answer.as_array().cloned())
            .unwrap_or_default();
        list.into_iter()
            .map(|one| {
                serde_json::from_value(one).map_err(|err| {
                    CoreError::message(format!("Invalid project from the catalog: {err}"))
                })
            })
            .collect()
    }

    pub fn project_title(&self, project: &str) -> Option<String> {
        self.mods(&[project.to_string()])
            .ok()?
            .into_iter()
            .find(|one| project_id(one.id) == project)
            .map(|one| one.name)
            .filter(|name| !name.trim().is_empty())
    }

    pub fn icons(&self, project_ids: &[String]) -> Result<HashMap<String, String>, CoreError> {
        let mut icons = HashMap::new();
        for one in self.mods(project_ids)? {
            let Some(url) = one.icon_url else { continue };
            let lower = url.to_ascii_lowercase();
            if lower.starts_with("https://")
                && (lower.contains(".forgecdn.net/") || lower.contains(".curseforge.com/"))
            {
                icons.insert(project_id(one.id), url);
            }
        }
        Ok(icons)
    }

    /// Downloads a CurseForge file through the catalog, checking its size and
    /// SHA-1. The API key never reaches this computer.
    pub fn download(
        &self,
        file_url: &str,
        dest: &Path,
        expected_size: u64,
        expected_sha1: Option<&str>,
        progress: ProgressCallback<'_>,
    ) -> Result<(), CoreError> {
        let (project, file) = parse_version(file_url).ok_or_else(|| {
            CoreError::message("That CurseForge download is not valid.".to_string())
        })?;
        let path = format!("/v1/curseforge/download/{project}/{file}");
        let (device, time, signature) = self.signed("GET", &path, &[]);
        let mut resp = self
            .client
            .get(format!("{}{path}", self.base))
            .header("x-fogat-device", device)
            .header("x-fogat-time", time)
            .header("x-fogat-signature", signature)
            .header(reqwest::header::ACCEPT_ENCODING, "identity")
            .send()
            .map_err(|err| CoreError::message(format!("Could not reach Fogat's catalog: {err}")))?;
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().unwrap_or_default();
            let code = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|value| value["error"].as_str().map(String::from))
                .unwrap_or_default();
            return Err(Self::explain(status.as_u16(), &code));
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|err| {
                CoreError::message(format!("Failed to create the destination folder: {err}"))
            })?;
        }
        let temp = dest.with_extension("part");
        let finish = |temp: &Path| {
            std::fs::rename(temp, dest).map_err(|err| {
                let _ = std::fs::remove_file(temp);
                CoreError::message(format!("Failed to save the downloaded file: {err}"))
            })
        };
        let result = self.stream_to(&mut resp, &temp, expected_size, expected_sha1, progress);
        match result {
            Ok(()) => finish(&temp),
            Err(err) => {
                let _ = std::fs::remove_file(&temp);
                Err(err)
            }
        }
    }

    fn stream_to(
        &self,
        resp: &mut Response,
        temp: &Path,
        expected_size: u64,
        expected_sha1: Option<&str>,
        progress: ProgressCallback<'_>,
    ) -> Result<(), CoreError> {
        let total = resp.content_length().unwrap_or(expected_size);
        let mut file = std::fs::File::create(temp).map_err(|err| {
            CoreError::message(format!("Failed to write the temporary file: {err}"))
        })?;
        let mut hasher = expected_sha1.map(|_| sha1::Sha1::new());
        let mut buffer = [0u8; 64 * 1024];
        let mut read_bytes: u64 = 0;
        let mut last_percentage = 0u64;
        loop {
            // Closing the connection, not only ignoring what comes.
            if crate::downloads::stopped() {
                return Err(crate::downloads::cancelled());
            }
            let n = resp.read(&mut buffer).map_err(|err| {
                CoreError::message(format!("The CurseForge download was interrupted: {err}"))
            })?;
            if n == 0 {
                break;
            }
            let chunk = &buffer[..n];
            file.write_all(chunk).map_err(|err| {
                CoreError::message(format!("Failed to write the download: {err}"))
            })?;
            if let Some(hasher) = &mut hasher {
                hasher.update(chunk);
            }
            read_bytes += n as u64;
            if let Some(percentage) = read_bytes
                .checked_mul(100)
                .and_then(|scaled| scaled.checked_div(total))
            {
                if percentage > last_percentage {
                    last_percentage = percentage;
                    progress(format!("Downloading… {percentage}%"));
                }
            }
        }
        file.flush().map_err(|err| {
            CoreError::message(format!("Failed to finish writing the download: {err}"))
        })?;
        if expected_size > 0 && read_bytes != expected_size {
            return Err(CoreError::message(format!(
                "The CurseForge download is incomplete ({read_bytes} of {expected_size} bytes)."
            )));
        }
        if let (Some(expected), Some(hasher)) = (expected_sha1, hasher) {
            let computed = format!("{:x}", hasher.finalize());
            if !computed.eq_ignore_ascii_case(expected) {
                return Err(CoreError::message(
                    "The CurseForge download does not match its published SHA-1 checksum; it has been discarded.".to_string(),
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_strict() {
        assert_eq!(parse_project("cf:123"), Some(123));
        assert_eq!(parse_version("cf:123:456"), Some((123, 456)));
        assert_eq!(parse_project("cf:"), None);
        assert_eq!(parse_project("cf:-1"), None);
        assert_eq!(parse_project("cf:12x"), None);
        assert_eq!(parse_version("cf:12"), None);
        assert_eq!(parse_version("cf:12:4a"), None);
        assert_eq!(parse_version("modrinth"), None);
        assert!(is_curseforge("cf:1") && !is_curseforge("abc"));
    }
}
