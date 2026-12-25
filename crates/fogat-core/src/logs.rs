//! Fogat's own error log. Anything that looks like a key, token or pairing
//! code is removed before it is written.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const MAX_BYTES: u64 = 1024 * 1024;
static LOG: OnceLock<Mutex<PathBuf>> = OnceLock::new();

/// Sets the folder for `fogat.log`. Until then nothing is written.
pub fn init(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let _ = LOG.set(Mutex::new(dir.join("fogat.log")));
}

pub fn error(message: &str) {
    write("ERROR", message);
}

pub fn info(message: &str) {
    write("INFO", message);
}

fn write(level: &str, message: &str) {
    let Some(Ok(path)) = LOG.get().map(|m| m.lock()) else {
        return;
    };
    if std::fs::metadata(&*path).is_ok_and(|m| m.len() > MAX_BYTES) {
        let _ = std::fs::rename(&*path, path.with_extension("old.log"));
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&*path)
    {
        let _ = writeln!(
            file,
            "{} {level} {}",
            crate::players::current_date(),
            redact(message).replace(['\n', '\r'], " ")
        );
    }
}

const SENSITIVE: &[&str] = &[
    "secret",
    "token",
    "password",
    "authorization",
    "agent-key",
    "bearer",
    "api_key",
    "apikey",
    "claim",
];

/// Hides values that follow a sensitive word and any long key-like string.
pub fn redact(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut hide_next = false;
    let mut word = String::new();
    let mut flush = |word: &mut String, output: &mut String| {
        if word.is_empty() {
            return;
        }
        let lower = word.to_ascii_lowercase();
        let sensitive = SENSITIVE.iter().any(|s| lower.contains(s));
        let digits = word.chars().filter(|c| c.is_ascii_digit()).count();
        let key_like = word.len() >= 24 && digits >= 4;
        if key_like || (hide_next && !sensitive) {
            output.push_str("[hidden]");
            hide_next = false;
        } else {
            output.push_str(word);
            hide_next = sensitive;
        }
        word.clear();
    };
    for c in text.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') {
            word.push(c);
        } else {
            flush(&mut word, &mut output);
            output.push(c);
        }
    }
    flush(&mut word, &mut output);
    output
}

#[cfg(test)]
mod tests {
    use super::redact;

    #[test]
    fn hides_keys_and_keeps_normal_errors() {
        let text = redact("Authorization: Agent-Key abc123 failed");
        assert!(!text.contains("abc123"), "{text}");
        let text = redact("open https://playit.gg/claim/a1b2c3d4e5 now");
        assert!(!text.contains("a1b2c3d4e5"), "{text}");
        let text = redact("key 0123456789abcdef0123456789abcdef");
        assert!(!text.contains("0123456789abcdef"), "{text}");
        let plain = "Could not read /srv/one/server.properties: denied";
        assert_eq!(redact(plain), plain);
    }
}
