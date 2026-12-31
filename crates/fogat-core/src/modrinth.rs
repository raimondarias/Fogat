//! Modrinth API client (v2): project search and version listings with
//! download files and hashes, used to install mods and plugins.

use crate::CoreError;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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
    pub follows: i64,
    pub author: String,
    pub updated: Option<String>,
    pub categories: Vec<String>,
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
    pub project_id: String,
    pub version_number: String,
    /// `release`, `beta` or `alpha`.
    #[serde(default)]
    pub version_type: String,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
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
    /// Some versions come both as a mod and as a datapack: the file that fits.
    pub fn file_ending_in(&self, extension: &str) -> Result<&ModFile, CoreError> {
        let fits = |f: &&ModFile| f.filename.to_ascii_lowercase().ends_with(extension);
        self.files
            .iter()
            .filter(fits)
            .find(|f| f.primary)
            .or_else(|| self.files.iter().find(fits))
            .ok_or_else(|| {
                CoreError::message(format!(
                    "Version {} has no downloadable file.",
                    self.version_number
                ))
            })
    }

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
    #[serde(default)]
    total_hits: u32,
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
    #[serde(default)]
    follows: i64,
    #[serde(default)]
    author: String,
    #[serde(default)]
    date_modified: Option<String>,
    #[serde(default)]
    display_categories: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ProjectInfo {
    id: String,
    title: String,
    #[serde(default)]
    icon_url: Option<String>,
}

fn client() -> Result<reqwest::blocking::Client, CoreError> {
    crate::downloads::http_client_with_timeout(60)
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

/// Answers kept for a while: going back a page or opening the same versions
/// again is immediate.
const KEPT_FOR: Duration = Duration::from_secs(300);
const KEPT_ANSWERS: usize = 60;

/// Reads from Modrinth, or from what it answered a moment ago.
fn get<T: serde::de::DeserializeOwned>(
    url: &str,
    query: &[(&str, &str)],
    que: &str,
) -> Result<T, CoreError> {
    static ANSWERS: Mutex<Vec<(String, Instant, Arc<str>)>> = Mutex::new(Vec::new());
    let url = reqwest::Url::parse_with_params(url, query)
        .map_err(|err| CoreError::message(format!("Invalid Modrinth URL: {err}")))?;
    let read = |text: &str| {
        serde_json::from_str(text)
            .map_err(|err| CoreError::message(format!("Invalid response from Modrinth: {err}")))
    };
    let kept = ANSWERS.lock().ok().and_then(|mut answers| {
        answers.retain(|(_, at, _)| at.elapsed() < KEPT_FOR);
        answers
            .iter()
            .find(|(key, _, _)| key == url.as_str())
            .map(|(_, _, text)| Arc::clone(text))
    });
    if let Some(text) = kept {
        return read(&text);
    }
    let resp = client()?
        .get(url.clone())
        .send()
        .map_err(|err| CoreError::message(format!("Could not reach Modrinth: {err}")))?;
    let text: Arc<str> = fallible(resp, que)?
        .text()
        .map_err(|err| CoreError::message(format!("Could not reach Modrinth: {err}")))?
        .into();
    let value = read(&text)?;
    if let Ok(mut answers) = ANSWERS.lock() {
        if answers.len() >= KEPT_ANSWERS {
            answers.remove(0);
        }
        answers.push((url.to_string(), Instant::now(), text));
    }
    Ok(value)
}

/// What is being looked for. Plugins and mods share a kind: the loader tells
/// them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ContentKind {
    /// In a server that has only one of the two, mods and plugins are the same.
    Mod,
    Plugin,
    Modpack,
    Datapack,
    /// Maps to play, for Java or for Bedrock: only on CurseForge.
    World,
    /// Behaviour and resource packs of Bedrock: only on CurseForge.
    Addon,
    Texture,
}

/// Whether the players need it too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    ServerOnly,
    Both,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    #[default]
    Relevance,
    Downloads,
    Follows,
    Newest,
    Updated,
}

impl Sort {
    fn index(self) -> &'static str {
        match self {
            Sort::Relevance => "relevance",
            Sort::Downloads => "downloads",
            Sort::Follows => "follows",
            Sort::Newest => "newest",
            Sort::Updated => "updated",
        }
    }
}

/// Filters of a search. Empty ones do not filter.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Filters {
    pub query: String,
    pub categories: Vec<String>,
    pub loaders: Vec<String>,
    pub game_version: Option<String>,
    pub side: Option<Side>,
    pub sort: Sort,
    /// Projects left out, for the ones already installed.
    pub hide: Vec<String>,
    pub limit: u32,
    pub offset: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SearchPage {
    pub hits: Vec<ProjectSummary>,
    pub total: u32,
}

/// Searches content that can run on a server.
pub fn search(kind: ContentKind, filters: &Filters) -> Result<SearchPage, CoreError> {
    let data: SearchResponse = get(
        &format!("{API}/search"),
        &[
            ("query", filters.query.trim()),
            ("limit", &filters.limit.clamp(1, 100).to_string()),
            ("offset", &filters.offset.to_string()),
            ("facets", &facets(kind, filters)?),
            ("index", filters.sort.index()),
        ],
        "search results",
    )?;
    Ok(SearchPage {
        total: data.total_hits,
        hits: data
            .hits
            .into_iter()
            .map(|hit| ProjectSummary {
                project_id: hit.project_id,
                slug: hit.slug,
                title: hit.title,
                author: hit.author,
                description: hit.description.unwrap_or_default(),
                icon_url: hit.icon_url,
                downloads: hit.downloads,
                follows: hit.follows,
                updated: hit.date_modified,
                categories: hit.display_categories,
            })
            .collect(),
    })
}

/// Groups are combined with "and"; what is inside each one, with "or".
fn facets(kind: ContentKind, filters: &Filters) -> Result<String, CoreError> {
    let any = |name: &str, values: &[String]| -> Vec<String> {
        values.iter().map(|v| format!("{name}:{v}")).collect()
    };
    let plain = |text: &String| {
        text.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_. ".contains(c))
    };
    let mut values = filters
        .categories
        .iter()
        .chain(&filters.loaders)
        .chain(&filters.hide)
        .chain(&filters.game_version);
    if !values.all(plain) {
        return Err(CoreError::message("That filter is not valid.".to_string()));
    }
    let types: &[&str] = match kind {
        ContentKind::Mod | ContentKind::Plugin => &["project_type:mod", "project_type:plugin"],
        ContentKind::Modpack => &["project_type:modpack"],
        ContentKind::Datapack => &["project_type:datapack"],
        ContentKind::World | ContentKind::Addon | ContentKind::Texture => {
            return Err(CoreError::message("That filter is not valid.".to_string()))
        }
    };
    let mut groups = vec![types.iter().map(|t| t.to_string()).collect::<Vec<_>>()];
    groups.push(match filters.side {
        // Whoever made a modpack for servers says so; the rest would not open.
        _ if kind == ContentKind::Modpack => {
            vec!["server_side:required".into(), "server_side:optional".into()]
        }
        Some(Side::Both) => vec!["server_side:required".into(), "server_side:optional".into()],
        _ => vec![
            "server_side:required".into(),
            "server_side:optional".into(),
            // Not declared by its author.
            "server_side:unknown".into(),
        ],
    });
    match filters.side {
        Some(Side::ServerOnly) => groups.push(vec![
            "client_side:unsupported".into(),
            "client_side:optional".into(),
        ]),
        Some(Side::Both) => groups.push(vec!["client_side:required".into()]),
        None => {}
    }
    groups.push(any("categories", &filters.loaders));
    // Each category narrows the search, as on Modrinth.
    groups.extend(
        filters
            .categories
            .iter()
            .map(|c| vec![format!("categories:{c}")]),
    );
    if let Some(version) = &filters.game_version {
        groups.push(vec![format!("versions:{version}")]);
    }
    groups.extend(
        filters
            .hide
            .iter()
            .map(|id| vec![format!("project_id!={id}")]),
    );
    groups.retain(|group| !group.is_empty());
    Ok(serde_json::json!(groups).to_string())
}

/// Address of something with an id that comes from outside.
fn address(parts: &[&str]) -> Result<String, CoreError> {
    let mut url = reqwest::Url::parse(API)
        .map_err(|err| CoreError::message(format!("Invalid Modrinth URL: {err}")))?;
    if let Ok(mut path) = url.path_segments_mut() {
        path.extend(parts);
    }
    Ok(url.into())
}

fn list_json(values: &[&str]) -> String {
    serde_json::json!(values).to_string()
}

/// Versions of a project compatible with a game version and any of the loaders.
pub fn project_versions(
    project_id: &str,
    game_version: &str,
    loaders: &[&str],
) -> Result<Vec<VersionInfo>, CoreError> {
    get(
        &address(&["project", project_id, "version"])?,
        &[
            ("loaders", &list_json(loaders)),
            ("game_versions", &list_json(&[game_version])),
            ("include_changelog", "false"),
        ],
        "project versions",
    )
}

/// Every version of a project for any of the loaders, newest first. Asking only
/// for those matters: a popular project has thousands, several megabytes.
pub fn all_versions(project_id: &str, loaders: &[&str]) -> Result<Vec<VersionInfo>, CoreError> {
    get(
        &address(&["project", project_id, "version"])?,
        &[
            ("loaders", &list_json(loaders)),
            ("include_changelog", "false"),
        ],
        "project versions",
    )
}

/// Icons of several projects, by their id. The ones without an icon are missing.
pub fn project_icons(project_ids: &[String]) -> Result<HashMap<String, String>, CoreError> {
    let mut icons = HashMap::new();
    for ids in project_ids.chunks(100) {
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let projects: Vec<ProjectInfo> = get(
            &address(&["projects"])?,
            &[("ids", &list_json(&ids))],
            "the installed projects",
        )?;
        icons.extend(
            projects
                .into_iter()
                .filter_map(|project| Some((project.id, project.icon_url?))),
        );
    }
    Ok(icons)
}

/// Recognizes files by their SHA-1. Only the hashes are sent.
pub fn versions_by_sha1(hashes: &[String]) -> Result<HashMap<String, VersionInfo>, CoreError> {
    let resp = client()?
        .post(format!("{API}/version_files"))
        .json(&serde_json::json!({ "hashes": hashes, "algorithm": "sha1" }))
        .send()
        .map_err(|err| CoreError::message(format!("Could not reach Modrinth: {err}")))?;
    fallible(resp, "the requested version")?
        .json()
        .map_err(|err| CoreError::message(format!("Invalid response from Modrinth: {err}")))
}

pub fn version_by_id(version_id: &str) -> Result<VersionInfo, CoreError> {
    get(
        &address(&["version", version_id])?,
        &[],
        "the requested version",
    )
}

pub fn project_title(project_id: &str) -> Option<String> {
    let info: ProjectInfo = get(
        &address(&["project", project_id]).ok()?,
        &[],
        "the requested version",
    )
    .ok()?;
    Some(info.title)
}

/// Target folder inside the server and accepted Modrinth loaders for a kind.
/// Paper forks also accept Spigot/Bukkit plugins, and Quilt accepts Fabric
/// mods. Sponge plugins live in `mods` and use the `sponge` loader.
pub fn loaders_for_kind(kind: &str) -> Result<(&'static str, Vec<&'static str>), CoreError> {
    match kind {
        // Soulshale runs many of the plugins of Paper, with a Java of its own.
        "Paper" | crate::soulshale::KIND => Ok(("plugins", vec!["paper", "spigot", "bukkit"])),
        "Purpur" => Ok(("plugins", vec!["purpur", "paper", "spigot", "bukkit"])),
        "Leaf" | "Arclight" => Ok(("plugins", vec!["paper", "spigot", "bukkit"])),
        "Spigot" => Ok(("plugins", vec!["spigot", "bukkit"])),
        "Folia" => Ok(("plugins", vec!["folia"])),
        "Sponge" => Ok(("mods", vec!["sponge"])),
        "Fabric" => Ok(("mods", vec!["fabric"])),
        "Forge" => Ok(("mods", vec!["forge"])),
        "NeoForge" => Ok(("mods", vec!["neoforge"])),
        "Quilt" => Ok(("mods", vec!["quilt", "fabric"])),
        crate::horizon::KIND => Err(CoreError::message(
            "Horizon only loads its own mods. Put them in the mods folder from the Files tab.".to_string(),
        )),
        "Vanilla" => Err(CoreError::message(
            "Vanilla servers cannot load mods or plugins. Create a Paper, Fabric or other loader server first.".to_string(),
        )),
        other => Err(CoreError::message(format!("Unknown server type: {other}"))),
    }
}

/// The server whose mods an Arclight loads, besides its plugins. `None` for
/// the rest, that load only one of the two.
pub fn mods_of_hybrid(kind: &str, variant: Option<&str>) -> Option<&'static str> {
    match (kind, variant?.to_ascii_lowercase().as_str()) {
        ("Arclight", "fabric") => Some("Fabric"),
        ("Arclight", "forge") => Some("Forge"),
        ("Arclight", "neoforge") => Some("NeoForge"),
        _ => None,
    }
}

/// Whether CurseForge has something for these loaders. Its plugins are the
/// ones of Bukkit: neither Folia nor Sponge runs them.
pub fn is_on_curseforge(loaders: &[&str]) -> bool {
    loaders
        .iter()
        .any(|one| ["bukkit", "fabric", "forge", "neoforge", "quilt"].contains(one))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arclight_has_plugins_and_the_mods_of_its_variant() {
        assert_eq!(
            mods_of_hybrid("Arclight", Some("neoforge")),
            Some("NeoForge")
        );
        assert_eq!(mods_of_hybrid("Arclight", None), None);
        assert_eq!(mods_of_hybrid("Paper", Some("forge")), None);
    }

    #[test]
    fn curseforge_only_for_the_servers_that_run_what_it_has() {
        for (kind, wanted) in [
            ("Paper", true),
            ("Arclight", true),
            ("Quilt", true),
            ("Folia", false),
            ("Sponge", false),
        ] {
            let (_, loaders) = loaders_for_kind(kind).unwrap();
            assert_eq!(is_on_curseforge(&loaders), wanted, "{kind}");
        }
    }

    #[test]
    fn engines_use_their_own_folder_and_loaders() {
        for (kind, folder, loaders) in [
            ("Leaf", "plugins", vec!["paper", "spigot", "bukkit"]),
            ("Spigot", "plugins", vec!["spigot", "bukkit"]),
            ("Folia", "plugins", vec!["folia"]),
            ("Arclight", "plugins", vec!["paper", "spigot", "bukkit"]),
            ("Sponge", "mods", vec!["sponge"]),
        ] {
            assert_eq!(loaders_for_kind(kind).unwrap(), (folder, loaders), "{kind}");
        }
    }

    #[test]
    fn filters_become_facets() {
        let filters = Filters {
            categories: vec!["magic".into(), "food".into()],
            loaders: vec!["paper".into(), "spigot".into()],
            game_version: Some("1.21.4".into()),
            hide: vec!["AANobbMI".into()],
            ..Filters::default()
        };
        let text = facets(ContentKind::Mod, &filters).unwrap();
        // Any loader, but every category.
        assert!(text.contains(r#"["categories:paper","categories:spigot"]"#));
        assert!(text.contains(r#"["categories:magic"],["categories:food"]"#));
        assert!(text.contains("versions:1.21.4") && text.contains("project_id!=AANobbMI"));
        assert!(!text.contains("client_side"));

        let any = facets(ContentKind::Modpack, &Filters::default()).unwrap();
        assert!(any.contains("project_type:modpack") && !any.contains("versions:"));
        assert!(text.contains("server_side:unknown") && !any.contains("server_side:unknown"));
        let bad = Filters {
            hide: vec!["a\"]".into()],
            ..Filters::default()
        };
        assert!(facets(ContentKind::Datapack, &bad).is_err());
    }
}
