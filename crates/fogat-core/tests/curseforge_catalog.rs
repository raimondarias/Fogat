//! The CurseForge side of Fogat talks to its catalog with signed requests and
//! streams downloads through it. These tests use a catalog on this PC.

use fogat_core::curseforge::{self, Catalog};
use fogat_core::modrinth::{ContentKind, Filters, Sort};
use fogat_protocol::keys;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

const BODY: &[u8] = b"hello";
const SHA1: &str = "aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d";

struct Fake {
    bad_hash: bool,
    seen: Mutex<Vec<String>>,
}

fn serve(fake: &Fake, mut stream: TcpStream) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut first = String::new();
    if reader.read_line(&mut first).unwrap_or(0) == 0 {
        return;
    }
    let mut length = 0usize;
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        let (name, value) = line.split_once(':').unwrap();
        headers.push((name.to_ascii_lowercase(), value.trim().to_string()));
        if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().unwrap();
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let mut parts = first.split(' ');
    let method = parts.next().unwrap().to_string();
    let path = parts.next().unwrap().to_string();
    let get = |name: &str| {
        headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
            .unwrap_or("")
    };
    let text = keys::request_text(
        &method,
        &path,
        get("x-fogat-time").parse().unwrap_or(0),
        &body,
    );
    let signed = keys::verify(get("x-fogat-device"), &text, get("x-fogat-signature"));
    fake.seen.lock().unwrap().push(format!("{method} {path}"));
    let (status, answer): (u16, Vec<u8>) = if !signed {
        (401, br#"{"error":"signature"}"#.to_vec())
    } else if method == "GET" && path == "/v1/curseforge/download/42/100" {
        let mut bytes = BODY.to_vec();
        if fake.bad_hash {
            bytes = b"HELLO".to_vec();
        }
        (200, bytes)
    } else {
        let asked: Value = serde_json::from_slice(&body).unwrap_or_default();
        let version = |name: &str| {
            json!({
                "id": "cf:42:100",
                "projectId": "cf:42",
                "versionNumber": name,
                "versionType": "release",
                "gameVersions": ["1.21.1"],
                "loaders": ["fabric"],
                "datePublished": "2026-01-01T00:00:00Z",
                "downloads": 5,
                "files": [{
                    "url": "cf:42:100",
                    "filename": "sodium.jar",
                    "primary": true,
                    "size": BODY.len(),
                    "hashes": {"sha1": SHA1, "sha256": null, "sha512": null}
                }],
                "dependencies": []
            })
        };
        let value = match path.as_str() {
            "/v1/curseforge/search" => json!({
                "hits": [{
                    "projectId": "cf:42", "slug": "sodium", "title": "Sodium",
                    "description": "Faster", "iconUrl": null, "downloads": 10,
                    "follows": 0, "author": "me", "updated": null,
                    "categories": ["fabric"]
                }],
                "total": 1
            }),
            "/v1/curseforge/versions" => {
                assert_eq!(asked["projectId"], 42);
                if let Some(file) = asked["fileId"].as_u64() {
                    assert_eq!(file, 100);
                }
                json!({ "versions": [version("1.0")] })
            }
            "/v1/curseforge/mods" => json!({
                "mods": [{ "id": 42, "name": "Sodium", "iconUrl": null }]
            }),
            _ => json!({ "error": "notfound" }),
        };
        let status = if path == "/v1/curseforge/search" {
            assert_eq!(asked["kind"], "mod");
            assert_eq!(asked["loaders"][0], "fabric");
            assert_eq!(asked["sort"], "downloads");
            200
        } else if path == "/v1/curseforge/versions" || path == "/v1/curseforge/mods" {
            200
        } else {
            404
        };
        (status, value.to_string().into_bytes())
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        answer.len()
    );
    let _ = stream.write_all(&answer);
}

fn make_catalog(bad_hash: bool) -> (tempfile::TempDir, Catalog) {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let shared = Arc::new(Fake {
        bad_hash,
        seen: Mutex::default(),
    });
    let other = Arc::clone(&shared);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            serve(&other, stream);
        }
    });
    let key = keys::Key::from_text(&keys::Key::generate().unwrap()).unwrap();
    let catalog = Catalog::at(&base, key).unwrap();
    drop(shared);
    (dir, catalog)
}

#[test]
fn search_versions_and_icons() {
    let (_dir, catalog) = make_catalog(false);
    let filters = Filters {
        query: "sodium".into(),
        loaders: vec!["fabric".into()],
        sort: Sort::Downloads,
        limit: 20,
        ..Filters::default()
    };
    let page = catalog.search(ContentKind::Mod, false, &filters).unwrap();
    assert_eq!((page.total, page.hits.len()), (1, 1));
    assert_eq!(page.hits[0].project_id, "cf:42");
    assert_eq!(page.hits[0].title, "Sodium");

    let versions = catalog
        .versions("cf:42", Some("1.21.1"), &["fabric"], None)
        .unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].id, "cf:42:100");
    assert_eq!(versions[0].files[0].filename, "sodium.jar");
    assert_eq!(versions[0].files[0].hashes.sha1.as_deref(), Some(SHA1));

    let file = catalog.file("cf:42", "cf:42:100").unwrap();
    assert_eq!(file.version_number, "1.0");
    assert_eq!(catalog.project_title("cf:42").as_deref(), Some("Sodium"));
}

#[test]
fn downloads_are_checked_and_wrong_hash_is_discarded() {
    let (dir, catalog) = make_catalog(false);
    let dest = dir.path().join("mods/sodium.jar");
    catalog
        .download(
            "cf:42:100",
            &dest,
            BODY.len() as u64,
            Some(SHA1),
            &mut |_| {},
        )
        .unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), BODY);

    let (_dir, wrong) = make_catalog(true);
    let bad = dir.path().join("mods/bad.jar");
    let err = wrong
        .download(
            "cf:42:100",
            &bad,
            BODY.len() as u64,
            Some(SHA1),
            &mut |_| {},
        )
        .unwrap_err();
    assert!(err.to_string().contains("SHA-1"));
    assert!(!bad.exists() && !bad.with_extension("part").exists());
}

#[test]
fn a_cancelled_download_leaves_nothing() {
    let (dir, catalog) = make_catalog(false);
    let dest = dir.path().join("pack.zip");
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let get = || {
        catalog.download(
            "cf:42:100",
            &dest,
            BODY.len() as u64,
            Some(SHA1),
            &mut |_| {},
        )
    };
    let err = fogat_core::downloads::stoppable(&stop, get).unwrap_err();
    assert!(err.to_string().contains("cancelled"));
    assert!(!dest.exists() && !dest.with_extension("part").exists());
    // Only while it was asked for.
    get().unwrap();
    assert!(dest.exists());
}

#[test]
fn ids_are_validated_before_asking() {
    let (_dir, catalog) = make_catalog(false);
    assert!(catalog.versions("nope", None, &[], None).is_err());
    assert!(catalog
        .download("cf:1", std::path::Path::new("/tmp/x"), 0, None, &mut |_| {})
        .is_err());
    assert_eq!(curseforge::parse_version("cf:42:100"), Some((42, 100)));
}
