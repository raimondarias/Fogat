//! The design of a server's invitation page and its pictures, in a folder of
//! their own inside Fogat's data.

use crate::{properties, CoreError};
use base64::{engine::general_purpose::STANDARD, Engine};
use fogat_protocol::design::{self, Design, LARGEST_IMAGE};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const FILE: &str = "design.json";
/// With the ones that were added and are not saved yet.
const MOST_IMAGES: usize = 200;

pub fn load(dir: &Path) -> Option<Design> {
    let text = std::fs::read_to_string(dir.join(FILE)).ok()?;
    serde_json::from_str::<Design>(&text).ok().map(Design::tidy)
}

/// Saves the design as it will be seen, and forgets the pictures it no longer
/// has.
pub fn save(dir: &Path, wanted: Design) -> Result<Design, CoreError> {
    let wanted = wanted.tidy();
    if let Some(lost) = wanted.images().iter().find(|i| !dir.join(i).is_file()) {
        return Err(CoreError::message(format!(
            "A picture of the page is missing: {lost}"
        )));
    }
    std::fs::create_dir_all(dir)
        .map_err(|err| CoreError::message(format!("Could not create the folder: {err}")))?;
    let text = serde_json::to_string_pretty(&wanted)
        .map_err(|err| CoreError::message(format!("Could not save the page: {err}")))?;
    properties::write_atomically(dir, FILE, &text)?;
    let used = wanted.images();
    for (name, path) in images(dir) {
        if !used.contains(&name.as_str()) {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(wanted)
}

/// The page goes back to the usual one.
pub fn forget(dir: &Path) -> Result<(), CoreError> {
    match std::fs::remove_dir_all(dir) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(CoreError::message(format!(
            "Could not remove the page: {err}"
        ))),
        _ => Ok(()),
    }
}

fn images(dir: &Path) -> Vec<(String, PathBuf)> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(name, _)| design::is_image(name))
        .collect()
}

/// Keeps a PNG or a JPEG and says how to call it.
pub fn add_image(dir: &Path, bytes: &[u8]) -> Result<String, CoreError> {
    if bytes.len() > LARGEST_IMAGE {
        return Err(CoreError::message("The picture is too large.".to_string()));
    }
    let sum: String = Sha256::digest(bytes)
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect();
    let name = ["png", "jpg"]
        .into_iter()
        .map(|kind| format!("{sum}.{kind}"))
        .find(|name| design::image_type(name, bytes).is_some())
        .ok_or_else(|| CoreError::message("The picture has to be a PNG or a JPEG.".to_string()))?;
    let path = dir.join(&name);
    if path.is_file() {
        return Ok(name);
    }
    if images(dir).len() >= MOST_IMAGES {
        return Err(CoreError::message(
            "There are too many pictures. Save the page and try again.".to_string(),
        ));
    }
    let failed = |err| CoreError::message(format!("Could not save the picture: {err}"));
    std::fs::create_dir_all(dir).map_err(failed)?;
    let temporary = dir.join(format!("{name}.tmp-fogat"));
    std::fs::write(&temporary, bytes).map_err(failed)?;
    std::fs::rename(&temporary, &path).map_err(|err| {
        let _ = std::fs::remove_file(&temporary);
        failed(err)
    })?;
    Ok(name)
}

/// The same from base64, as the interface sends it.
pub fn add_encoded_image(dir: &Path, data: &str) -> Result<String, CoreError> {
    let bytes = STANDARD
        .decode(data)
        .map_err(|_| CoreError::message("The picture could not be read.".to_string()))?;
    add_image(dir, &bytes)
}

/// A picture as an address that the interface can show.
pub fn image_url(dir: &Path, name: &str) -> Result<String, CoreError> {
    let (bytes, kind) = image(dir, name)
        .ok_or_else(|| CoreError::message("The picture could not be read.".to_string()))?;
    Ok(format!("data:{kind};base64,{}", STANDARD.encode(bytes)))
}

/// A picture and its type.
pub fn image(dir: &Path, name: &str) -> Option<(Vec<u8>, &'static str)> {
    if !design::is_image(name) {
        return None;
    }
    let path = dir.join(name);
    if std::fs::metadata(&path).ok()?.len() > LARGEST_IMAGE as u64 {
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    let kind = design::image_type(name, &bytes)?;
    (bytes.len() <= LARGEST_IMAGE).then_some((bytes, kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_keeps_only_the_pictures_it_shows() {
        let base = tempfile::tempdir().unwrap();
        let dir = base.path().join("7");
        assert_eq!(load(&dir), None);
        let logo = add_image(&dir, b"\x89PNG\r\n\x1a\nlogo").unwrap();
        let other = add_image(&dir, b"\xff\xd8\xffother").unwrap();
        assert_eq!(add_image(&dir, b"\x89PNG\r\n\x1a\nlogo").unwrap(), logo);
        assert!(other.ends_with(".jpg"));
        assert!(add_image(&dir, b"<svg onload=alert(1)>").is_err());
        assert!(add_image(&dir, &vec![0xff; LARGEST_IMAGE + 1]).is_err());

        let design = Design {
            logo: logo.clone(),
            title: "Mine".into(),
            ..Design::default()
        };
        assert_eq!(save(&dir, design.clone()).unwrap(), design);
        assert_eq!(load(&dir), Some(design.clone()));
        assert_eq!(image(&dir, &logo).unwrap().1, "image/png");
        assert_eq!(image(&dir, &other), None);
        assert_eq!(image(&dir, "../7/design.json"), None);
        let lost = Design {
            banner: other,
            ..design
        };
        assert!(save(&dir, lost).is_err());

        forget(&dir).unwrap();
        forget(&dir).unwrap();
        assert_eq!(load(&dir), None);
    }
}
