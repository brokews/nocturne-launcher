//! Log handling: an in-memory ring buffer for the live console, files on disk,
//! and the redaction pass that keeps tokens out of anything we write or show.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use regex::Regex;
use serde::Serialize;
use tauri::AppHandle;

use crate::error::Result;
use crate::paths;

const BUFFER_LIMIT: usize = 4000;

pub struct LogStore {
    lines: Mutex<VecDeque<String>>,
}

impl Default for LogStore {
    fn default() -> Self {
        Self {
            lines: Mutex::new(VecDeque::with_capacity(BUFFER_LIMIT)),
        }
    }
}

impl LogStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&self, line: impl Into<String>) {
        let mut guard = self
            .lines
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.len() >= BUFFER_LIMIT {
            guard.pop_front();
        }
        guard.push_back(line.into());
    }

    pub fn snapshot(&self) -> Vec<String> {
        self.lines
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .cloned()
            .collect()
    }

    pub fn clear(&self) {
        self.lines
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
    }
}

fn token_patterns() -> &'static (Regex, Vec<Regex>) {
    static PATTERNS: OnceLock<(Regex, Vec<Regex>)> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        let keys = Regex::new(
            r#"(?i)("?(?:access[_-]?token|refresh[_-]?token|authorization|bearer|identityToken|client_secret)"?\s*[:=]\s*"?)([^\s",}]{6,})"#,
        )
        .expect("valid redaction regex");
        let patterns = vec![
            // Long opaque strings: session tokens, base64 blobs, JWTs.
            Regex::new(r"eyJ[A-Za-z0-9_\-\.]{20,}").expect("valid jwt regex"),
            Regex::new(r"[A-Za-z0-9_\-]{120,}").expect("valid opaque token regex"),
        ];
        (keys, patterns)
    })
}

/// Removes anything that looks like a credential before a line is stored,
/// streamed to the interface or written to a file.
pub fn redact(line: &str) -> String {
    let (keys, patterns) = token_patterns();
    let mut output = keys.replace_all(line, "$1<hidden>").to_string();
    for pattern in patterns {
        output = pattern.replace_all(&output, "<hidden>").to_string();
    }
    output
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogFile {
    pub name: String,
    pub size: u64,
    pub modified_at: Option<String>,
}

pub fn list(app: &AppHandle) -> Result<Vec<LogFile>> {
    let dir = paths::logs_dir(app)?;
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let Some(name) = path.file_name().map(|n| n.to_string_lossy().to_string()) else {
                continue;
            };
            let modified_at = meta.modified().ok().map(|time| {
                let datetime: chrono::DateTime<chrono::Utc> = time.into();
                datetime.to_rfc3339()
            });
            out.push(LogFile {
                name,
                size: meta.len(),
                modified_at,
            });
        }
    }
    out.sort_by(|a, b| b.modified_at.cmp(&a.modified_at));
    Ok(out)
}

/// Resolves a log file name inside the logs folder, refusing anything that is
/// really a path.
fn log_path(app: &AppHandle, name: &str) -> Result<PathBuf> {
    let dir = paths::logs_dir(app)?;
    paths::join_child(&dir, name)
}

/// Reads a log file by name. Game output is not always valid UTF-8, so the
/// bytes are decoded lossily instead of failing the whole read.
pub fn read(app: &AppHandle, name: &str) -> Result<String> {
    let path = log_path(app, name)?;
    let bytes = std::fs::read(&path)?;
    Ok(redact(&String::from_utf8_lossy(&bytes)))
}

pub fn save(app: &AppHandle, name: &str, contents: &str) -> Result<PathBuf> {
    let path = log_path(app, name)?;
    paths::write_atomic(&path, contents.as_bytes())?;
    Ok(path)
}

pub fn new_game_log_path(app: &AppHandle, profile_name: &str) -> Result<PathBuf> {
    let dir = paths::logs_dir(app)?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let name = format!(
        "game-{}-{stamp}.log",
        paths::sanitize_segment(profile_name)
    );
    Ok(dir.join(name))
}
