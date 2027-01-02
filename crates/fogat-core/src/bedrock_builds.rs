//! Every published version of the servers for Bedrock Edition, from mcjars.app
//! (API v4: the v3 that Java uses does not have them).

use crate::downloads::http_client_with_timeout;
use crate::CoreError;
use serde::Deserialize;

const API: &str = "https://versions.mcjars.app/api/v4/builds/software";
/// Far more than there are.
const MOST_PAGES: u32 = 8;

#[derive(Deserialize)]
struct Answer {
    versions: Page,
}

#[derive(Deserialize)]
struct Page {
    total: u32,
    per_page: u32,
    data: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    latest: Option<Latest>,
}

#[derive(Deserialize)]
struct Latest {
    artifacts: Vec<Artifact>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Artifact {
    /// Nothing for what works the same everywhere.
    platform: Option<Platform>,
    runtime: Runtime,
    installation: Vec<Vec<Step>>,
}

#[derive(Debug, Clone, Deserialize)]
struct Platform {
    os: String,
    arch: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct Runtime {
    version: Option<serde_json::Value>,
    required_libs: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
struct Step {
    #[serde(rename = "type")]
    kind: String,
    url: Option<String>,
    size: Option<u64>,
    sha256: Option<String>,
}

/// One file to download, which always has its hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Piece {
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

/// What a version needs on this device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Offer {
    /// As mcjars.app calls it: `1.26.71`.
    pub id: String,
    /// Python's or PHP's, if it needs one: `3.13`.
    pub runtime: Option<String>,
    pub pieces: Vec<Piece>,
}

/// The system whose files are used here: a Mac and a phone run the ones of Linux.
const OS: &str = if cfg!(windows) { "windows" } else { "linux" };

/// Whether there is every library it asks for. The small Linux of a Mac and the
/// Box64 of a phone have only what the newest versions need; on a Linux PC the
/// ones of OpenSSL 1 are no longer there.
fn has_libraries(wanted: &[String]) -> bool {
    wanted.iter().all(|name| {
        if cfg!(any(target_os = "macos", target_os = "android")) {
            ["libgcc_s.so", "libstdc++.so", "libpython3"]
                .iter()
                .any(|own| name.starts_with(own))
        } else {
            !name.starts_with("libssl.so.1") && !name.starts_with("libcrypto.so.1")
        }
    })
}

fn offer_of(entry: Entry, from: &[&str]) -> Option<Offer> {
    let artifact = entry.latest?.artifacts.into_iter().find(|one| {
        one.platform.as_ref().is_none_or(|platform| {
            platform.os == OS && platform.arch.as_deref().is_none_or(|arch| arch == "amd64")
        })
    })?;
    if !has_libraries(artifact.runtime.required_libs.as_deref().unwrap_or(&[])) {
        return None;
    }
    let pieces: Option<Vec<Piece>> = artifact
        .installation
        .into_iter()
        .flatten()
        .filter(|step| step.kind == "download")
        .map(|step| {
            let url = step
                .url
                .filter(|url| from.iter().any(|a| url.starts_with(a)))?;
            let sha256 = step
                .sha256
                .filter(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))?;
            Some(Piece {
                url,
                size: step.size.unwrap_or(0),
                sha256: sha256.to_ascii_lowercase(),
            })
        })
        .collect();
    Some(Offer {
        id: entry.id,
        runtime: artifact
            .runtime
            .version
            .and_then(|version| version.as_str().map(str::to_string)),
        pieces: pieces.filter(|pieces| !pieces.is_empty())?,
    })
}

/// The ones that work here, newest first. `from`: how the address of each file
/// has to begin; whatever comes from elsewhere is not offered.
pub(crate) fn offers(software: &str, from: &[&str]) -> Result<Vec<Offer>, CoreError> {
    let wrong =
        |err: reqwest::Error| CoreError::message(format!("Failed to contact mcjars.app: {err}"));
    let client = http_client_with_timeout(30)?;
    let mut all = Vec::new();
    for page in 1..=MOST_PAGES {
        let answer: Answer = client
            .get(format!(
                "{API}/{software}/versions?type=release&fields=artifacts&per_page=100&page={page}"
            ))
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|r| r.json())
            .map_err(wrong)?;
        let Page {
            total,
            per_page,
            data,
        } = answer.versions;
        all.extend(data.into_iter().filter_map(|entry| offer_of(entry, from)));
        if page * per_page.max(1) >= total {
            break;
        }
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(url: &str, hash: &str, library: &str) -> Entry {
        serde_json::from_value(serde_json::json!({
            "id": "1.26.71",
            "latest": { "artifacts": [
                { "platform": { "os": "solaris", "arch": "amd64" }, "runtime": {}, "installation": [] },
                { "platform": { "os": OS, "arch": "amd64" },
                  "runtime": { "type": "python", "version": "3.13", "required_libs": [library] },
                  "installation": [
                    [{ "type": "download", "url": url, "file": "a.zip", "size": 5, "sha256": hash }],
                    [{ "type": "unzip", "file": "a.zip", "location": "." }]
                  ] }
            ] }
        }))
        .unwrap()
    }

    #[test]
    fn only_what_comes_from_where_it_should_is_offered() {
        let good = "A".repeat(64);
        let from = ["https://www.minecraft.net/"];
        let of = |url: &str, hash: &str, library: &str| offer_of(entry(url, hash, library), &from);
        let here = "https://www.minecraft.net/x.zip";
        let offer = of(here, &good, "libgcc_s.so.1").unwrap();
        assert_eq!(offer.runtime.as_deref(), Some("3.13"));
        assert_eq!(offer.pieces[0].sha256, "a".repeat(64));
        assert!(of("https://example.com/x.zip", &good, "libgcc_s.so.1").is_none());
        assert!(of(here, "short", "libgcc_s.so.1").is_none());
        assert!(of(here, &good, "libssl.so.1.1").is_none());
    }
}
