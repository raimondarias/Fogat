//! Server processes: start the jar with Java, stream the console live and
//! stop by sending `stop` on standard input. Forcing the close
//! (`kill`) is only done when whoever requests it confirms it in the interface.

use crate::CoreError;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type LineSink = Arc<dyn Fn(i64, String) + Send + Sync>;

struct Running {
    child: Child,
    stdin: Option<ChildStdin>,
}

#[derive(Clone)]
pub struct ProcessManager {
    processes: Arc<Mutex<HashMap<i64, Running>>>,
    on_line: LineSink,
}

impl ProcessManager {
    pub fn new(on_line: LineSink) -> Self {
        Self {
            processes: Arc::new(Mutex::new(HashMap::new())),
            on_line,
        }
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, HashMap<i64, Running>>, CoreError> {
        self.processes
            .lock()
            .map_err(|_| CoreError::message("The process manager is locked.".to_string()))
    }

    /// If the process has already finished, removes it from the map. Returns true if still running.
    fn is_still_alive(map: &mut HashMap<i64, Running>, id: i64) -> bool {
        let finished = match map.get_mut(&id) {
            Some(running) => running
                .child
                .try_wait()
                .map(|s| s.is_some())
                .unwrap_or(true),
            None => return false,
        };
        if finished {
            map.remove(&id);
            false
        } else {
            true
        }
    }

    pub fn is_running(&self, id: i64) -> bool {
        match self.lock() {
            Ok(mut map) => Self::is_still_alive(&mut map, id),
            Err(_) => false,
        }
    }

    pub fn start(
        &self,
        id: i64,
        dir: &Path,
        jar: &Path,
        java: &Path,
        ram_mb: i64,
    ) -> Result<(), CoreError> {
        if self.is_running(id) {
            return Err(CoreError::message(
                "This server is already running.".to_string(),
            ));
        }
        if !jar.is_file() {
            return Err(CoreError::message(format!(
                "The server file was not found at {}. Please install it again.",
                jar.display()
            )));
        }
        let mut child = Command::new(java)
            .arg(format!("-Xmx{ram_mb}M"))
            .arg("-jar")
            .arg(jar)
            .arg("nogui")
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|err| CoreError::message(format!("Failed to start the server: {err}")))?;
        let stdin = child.stdin.take();
        if let Some(stdout) = child.stdout.take() {
            let sink = Arc::clone(&self.on_line);
            std::thread::spawn(move || read_lines(stdout, id, sink));
        }
        if let Some(stderr) = child.stderr.take() {
            let sink = Arc::clone(&self.on_line);
            std::thread::spawn(move || read_lines(stderr, id, sink));
        }
        self.lock()?.insert(id, Running { child, stdin });
        Ok(())
    }

    pub fn send_command(&self, id: i64, command: &str) -> Result<(), CoreError> {
        let command = command.trim();
        if command.is_empty() || command.contains('\n') || command.contains('\r') {
            return Err(CoreError::message(
                "Enter a single-line command.".to_string(),
            ));
        }
        let mut map = self.lock()?;
        if !Self::is_still_alive(&mut map, id) {
            return Err(CoreError::message(
                "This server is not running.".to_string(),
            ));
        }
        let running = map
            .get_mut(&id)
            .ok_or_else(|| CoreError::message("This server is not running.".to_string()))?;
        let stdin = running.stdin.as_mut().ok_or_else(|| {
            CoreError::message("This server's console is not responding.".to_string())
        })?;
        writeln!(stdin, "{command}")
            .and_then(|_| stdin.flush())
            .map_err(|err| CoreError::message(format!("Failed to send the command: {err}")))?;
        Ok(())
    }

    /// Polite stop: sends `stop` and waits up to `timeout` without blocking the
    /// other processes (releases the lock between checks).
    pub fn stop(&self, id: i64, timeout: Duration) -> Result<bool, CoreError> {
        if !self.is_running(id) {
            return Ok(false);
        }
        {
            let mut map = self.lock()?;
            if let Some(running) = map.get_mut(&id) {
                if let Some(stdin) = running.stdin.as_mut() {
                    let _ = writeln!(stdin, "stop");
                    let _ = stdin.flush();
                }
            }
        }
        let started_at = Instant::now();
        while started_at.elapsed() < timeout {
            if !self.is_running(id) {
                return Ok(true);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        Ok(true)
    }

    /// Forced close. Should only be called after warning the user.
    pub fn kill(&self, id: i64) -> Result<bool, CoreError> {
        let mut map = self.lock()?;
        if !Self::is_still_alive(&mut map, id) {
            return Ok(false);
        }
        if let Some(mut running) = map.remove(&id) {
            let _ = running.child.kill();
            let _ = running.child.wait();
        }
        Ok(true)
    }

    pub fn running_ids(&self) -> Vec<i64> {
        match self.lock() {
            Ok(mut map) => {
                let ids: Vec<i64> = map.keys().copied().collect();
                ids.into_iter()
                    .filter(|id| Self::is_still_alive(&mut map, *id))
                    .collect()
            }
            Err(_) => Vec::new(),
        }
    }

    pub fn stop_all(&self, timeout_per_server: Duration) {
        for id in self.running_ids() {
            let _ = self.stop(id, timeout_per_server);
            if self.is_running(id) {
                let _ = self.kill(id);
            }
        }
    }
}

fn read_lines(reader_source: impl std::io::Read + Send + 'static, id: i64, sink: LineSink) {
    let reader = BufReader::new(reader_source);
    for line in reader.lines() {
        match line {
            Ok(text) => sink(id, strip_ansi(text.trim_end_matches(['\r', '\n']))),
            Err(_) => break,
        }
    }
}

/// Removes ANSI escape sequences (colors from the server console) so the
/// UI never shows raw `[33m`-style codes.
pub fn strip_ansi(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // CSI sequence: ESC [ params... final byte (@..~)
            if chars.next() == Some('[') {
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            // Any other ESC sequence: drop the ESC and one following char.
            continue;
        }
        output.push(c);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::strip_ansi;

    #[test]
    fn strips_color_codes() {
        assert_eq!(
            strip_ansi("\u{1b}[33m/title: \u{1b}[97mA Mojang command.\u{1b}[0m"),
            "/title: A Mojang command."
        );
        assert_eq!(strip_ansi("plain text"), "plain text");
        assert_eq!(
            strip_ansi("\u{1b}[1;31mERROR\u{1b}[0m: boom"),
            "ERROR: boom"
        );
    }
}
