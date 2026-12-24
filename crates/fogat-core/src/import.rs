//! Import an existing server by copying its folder, without touching the original.

use crate::CoreError;
use std::path::{Path, PathBuf};

fn slug(name: &str) -> String {
    let mut slug: String = name
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    while slug.contains("--") {
        slug = slug.replace("--", "-");
    }
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        "server".to_string()
    } else {
        slug
    }
}

/// Copies `source` into `base` under a unique name derived from
/// `base_name`. Does not modify the original. Must be called from a
/// blocking thread (the disk copy can take a while).
pub fn import_folder(source: &Path, base: &Path, base_name: &str) -> Result<PathBuf, CoreError> {
    if !source.is_dir() {
        return Err(CoreError::message(format!(
            "The server folder does not exist or is not a folder: {}",
            source.display()
        )));
    }
    std::fs::create_dir_all(base)
        .map_err(|err| CoreError::message(format!("Failed to create the servers folder: {err}")))?;
    let canonical_source = source
        .canonicalize()
        .map_err(|err| CoreError::message(format!("Failed to read the specified folder: {err}")))?;
    let mut destination = base.join(slug(base_name));
    let mut suffix = 2;
    while destination.exists() {
        destination = base.join(format!("{}-{suffix}", slug(base_name)));
        suffix += 1;
    }
    if let Ok(canonical_destination) = destination.canonicalize() {
        if canonical_destination == canonical_source
            || canonical_destination.starts_with(&canonical_source)
        {
            return Err(CoreError::message(
                "The destination folder ends up inside the folder you want to import.".to_string(),
            ));
        }
    }
    copy_recursively(&canonical_source, &destination, true)?;
    Ok(destination)
}

fn copy_recursively(source: &Path, destination: &Path, is_root: bool) -> Result<(), CoreError> {
    std::fs::create_dir_all(destination).map_err(|err| {
        CoreError::message(format!("Failed to create the destination folder: {err}"))
    })?;
    let entries = std::fs::read_dir(source)
        .map_err(|err| CoreError::message(format!("Failed to read a server folder: {err}")))?;
    for entry in entries {
        let entry = entry
            .map_err(|err| CoreError::message(format!("Failed to read a server folder: {err}")))?;
        let path = entry.path();
        let name = entry.file_name();
        // Logs add nothing to the imported server and are usually large.
        if is_root && name == "logs" {
            continue;
        }
        let entry_destination = destination.join(&name);
        let file_type = entry
            .file_type()
            .map_err(|err| CoreError::message(format!("Failed to read a server file: {err}")))?;
        if file_type.is_dir() {
            copy_recursively(&path, &entry_destination, false)?;
        } else if file_type.is_file() {
            std::fs::copy(&path, &entry_destination).map_err(|err| {
                CoreError::message(format!("Failed to copy {}: {err}", path.display()))
            })?;
        }
        // Symbolic links and other special types are deliberately skipped.
    }
    Ok(())
}

/// Server jar to use in an already installed/imported folder.
pub fn detect_jar(dir: &Path) -> Option<String> {
    let preferred = dir.join("server.jar");
    if preferred.is_file() {
        return Some("server.jar".to_string());
    }
    let mut candidates: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_file()
                && name.to_lowercase().ends_with(".jar")
                && !name.to_lowercase().contains("installer")
            {
                candidates.push(name);
            }
        }
    }
    candidates.sort();
    candidates.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_basic() {
        assert_eq!(slug("My Server 1"), "my-server-1");
        assert_eq!(slug("  "), "server");
        assert_eq!(slug("Hello!"), "hello");
    }
}
