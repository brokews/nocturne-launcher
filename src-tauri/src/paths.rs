//! Path resolution and the guards that keep file operations inside the
//! directories NOCTURNE is allowed to touch.

use std::path::{Component, Path, PathBuf};

use tauri::{AppHandle, Manager};

use crate::error::{AppError, Result};
use crate::settings::Settings;

/// Lexically resolves `.` and `..` without touching the file system, so the
/// check works for paths that do not exist yet.
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Fails unless `candidate` stays inside `base`. Used for every path that
/// comes from a profile, an archive entry or the frontend.
pub fn ensure_within(base: &Path, candidate: &Path) -> Result<PathBuf> {
    let base_norm = normalize(base);
    let joined = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        base_norm.join(candidate)
    };
    let candidate_norm = normalize(&joined);
    if candidate_norm.starts_with(&base_norm) {
        Ok(candidate_norm)
    } else {
        Err(AppError::msg(format!(
            "Refusing to touch a path outside the managed directory: {}",
            candidate_norm.display()
        )))
    }
}

pub fn app_data_dir(app: &AppHandle) -> Result<PathBuf> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::msg(format!("Cannot resolve the NOCTURNE data directory: {e}")))?;
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn cache_dir(app: &AppHandle) -> Result<PathBuf> {
    let dir = app_data_dir(app)?.join("cache");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn logs_dir(app: &AppHandle) -> Result<PathBuf> {
    let dir = app_data_dir(app)?.join("logs");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn profiles_dir(app: &AppHandle) -> Result<PathBuf> {
    let dir = app_data_dir(app)?.join("profiles");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn backgrounds_dir(app: &AppHandle) -> Result<PathBuf> {
    let dir = app_data_dir(app)?.join("backgrounds");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn skins_dir(app: &AppHandle) -> Result<PathBuf> {
    let dir = app_data_dir(app)?.join("skins");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Default backups location: next to the launcher data, but overridable.
pub fn backups_dir(app: &AppHandle, settings: &Settings) -> Result<PathBuf> {
    let dir = match settings.backups.dir.as_ref().filter(|d| !d.trim().is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => app_data_dir(app)?.join("backups"),
    };
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// The Minecraft root. Defaults to `%APPDATA%\.minecraft`, the same place the
/// official launcher uses, so existing installations are picked up.
pub fn minecraft_root(app: &AppHandle, settings: &Settings) -> Result<PathBuf> {
    let dir = match settings
        .minecraft_dir
        .as_ref()
        .filter(|d| !d.trim().is_empty())
    {
        Some(dir) => PathBuf::from(dir),
        None => {
            let data = app
                .path()
                .data_dir()
                .map_err(|e| AppError::msg(format!("Cannot resolve %APPDATA%: {e}")))?;
            data.join(".minecraft")
        }
    };
    Ok(dir)
}

pub fn ensure_dir(path: &Path) -> Result<()> {
    if !path.exists() {
        std::fs::create_dir_all(path)?;
    }
    Ok(())
}

/// Writes a file atomically: a temporary file is flushed and then moved over
/// the target, so an interrupted write cannot corrupt settings.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        ensure_dir(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    if path.exists() {
        // Windows cannot rename over an existing file.
        std::fs::remove_file(path)?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let bytes = std::fs::read(path)?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(value)?;
    write_atomic(path, &bytes)
}

/// Turns an arbitrary user string into a safe single path segment.
pub fn sanitize_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
            out.push(ch);
        } else {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('.').to_string();
    if trimmed.is_empty() {
        "unnamed".to_string()
    } else {
        trimmed
    }
}
