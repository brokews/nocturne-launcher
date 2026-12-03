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

/// Writes a file atomically: the bytes go to a temporary file in the same
/// folder, are flushed to the disk, and only then replace the target. An
/// interrupted write can therefore never leave a half-written settings file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        ensure_dir(parent)?;
    }
    let tmp = temporary_sibling(path);
    {
        use std::io::Write;
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    // `std::fs::rename` replaces an existing file on Windows (MoveFileExW with
    // MOVEFILE_REPLACE_EXISTING) and on Unix, so the target is never missing.
    if let Err(first) = std::fs::rename(&tmp, path) {
        // A few Windows configurations (and antivirus filters) refuse the
        // replace; retry once by removing the old file first.
        if path.exists() && std::fs::remove_file(path).is_ok() {
            if let Err(second) = std::fs::rename(&tmp, path) {
                let _ = std::fs::remove_file(&tmp);
                return Err(AppError::Io(second));
            }
            return Ok(());
        }
        let _ = std::fs::remove_file(&tmp);
        return Err(AppError::Io(first));
    }
    Ok(())
}

fn temporary_sibling(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());
    path.with_file_name(format!(".{name}.tmp"))
}

fn sibling_with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());
    path.with_file_name(format!("{name}{suffix}"))
}

/// `<name>.bak` next to the file: the last copy that parsed successfully.
pub fn backup_path(path: &Path) -> PathBuf {
    sibling_with_suffix(path, ".bak")
}

pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let bytes = std::fs::read(path)?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(value)?;
    write_atomic(path, &bytes)
}

/// Writes JSON after keeping the previous readable copy as `<name>.bak`.
pub fn write_json_with_backup<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Ok(previous) = std::fs::read(path) {
        if serde_json::from_slice::<serde_json::Value>(&previous).is_ok() {
            let _ = write_atomic(&backup_path(path), &previous);
        }
    }
    write_json(path, value)
}

/// Reads JSON and, when the file cannot be parsed, falls back to the last good
/// copy instead of silently continuing with empty profiles or accounts.
pub fn read_json_recovering<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    match read_json::<T>(path) {
        Ok(value) => Ok(value),
        Err(first) => {
            let backup = backup_path(path);
            if backup.exists() {
                if let Ok(value) = read_json::<T>(&backup) {
                    quarantine(path);
                    let _ = std::fs::copy(&backup, path);
                    return Ok(value);
                }
            }
            Err(first)
        }
    }
}

/// Moves a damaged file aside so it is never silently overwritten.
pub fn quarantine(path: &Path) -> Option<PathBuf> {
    if !path.exists() {
        return None;
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());
    let target = path.with_file_name(format!("{name}.corrupt-{stamp}"));
    std::fs::rename(path, &target).ok().map(|_| target)
}

/// Turns an arbitrary user string into a safe single path segment. Used for ids
/// and names that NOCTURNE generates itself; user file names go through
/// [`safe_file_name`], which keeps Unicode intact.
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

/// Validates a user-supplied file name as one path segment. Unicode, spaces and
/// dots inside the name are kept: a mod really is called "Мод с пробелом.jar",
/// and renaming it would leave the file the game loads with a different name.
pub fn safe_file_name(input: &str) -> Result<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(AppError::msg("That file name is empty"));
    }
    if trimmed.chars().count() > 180 {
        return Err(AppError::msg("That file name is too long"));
    }
    if trimmed == "." || trimmed == ".." {
        return Err(AppError::msg("That file name is not allowed"));
    }
    if trimmed
        .chars()
        .any(|ch| ch == '/' || ch == '\\' || ch == ':' || ch.is_control())
    {
        return Err(AppError::msg("A file name cannot contain a path separator"));
    }
    const FORBIDDEN: [char; 7] = ['<', '>', '"', '|', '?', '*', '\u{7f}'];
    let mut out = String::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        if FORBIDDEN.contains(&ch) {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    // Windows silently drops a trailing dot or space from a name, which would
    // make the file we ask for different from the file we get.
    let out = out.trim_end_matches(['.', ' ']).to_string();
    if out.is_empty() {
        return Err(AppError::msg("That file name is not allowed"));
    }
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
        "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let stem = out.split('.').next().unwrap_or_default().to_ascii_uppercase();
    if RESERVED.contains(&stem.as_str()) {
        return Ok(format!("_{out}"));
    }
    Ok(out)
}

/// Joins a validated single file name onto a managed directory.
pub fn join_child(directory: &Path, name: &str) -> Result<PathBuf> {
    let safe = safe_file_name(name)?;
    ensure_within(directory, Path::new(&safe))
}

#[cfg(test)]
mod tests {
    use super::{
        ensure_within, quarantine, read_json_recovering, safe_file_name, write_json_with_backup,
    };
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "nocturne-paths-{tag}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn keeps_unicode_spaces_and_dots_in_file_names() {
        assert_eq!(
            safe_file_name("Мод с пробелом.jar").unwrap(),
            "Мод с пробелом.jar"
        );
        assert_eq!(safe_file_name("Pack [1.20] v2.zip").unwrap(), "Pack [1.20] v2.zip");
        assert_eq!(safe_file_name("  padded.jar  ").unwrap(), "padded.jar");
    }

    #[test]
    fn refuses_names_that_are_really_paths() {
        assert!(safe_file_name("").is_err());
        assert!(safe_file_name("..").is_err());
        assert!(safe_file_name("../escape.jar").is_err());
        assert!(safe_file_name("mods/inside.jar").is_err());
        assert!(safe_file_name("C:\\Windows\\evil.jar").is_err());
        assert!(safe_file_name("bad\u{0}name.jar").is_err());
    }

    #[test]
    fn sanitizes_characters_windows_forbids() {
        assert_eq!(safe_file_name("a?b<c>.jar").unwrap(), "a_b_c_.jar");
        assert_eq!(safe_file_name("trailing.dot.").unwrap(), "trailing.dot");
        // Reserved device names get a prefix so the file is really created.
        assert_eq!(safe_file_name("CON.jar").unwrap(), "_CON.jar");
    }

    #[test]
    fn refuses_to_leave_the_managed_directory() {
        let base = temp_dir("within");
        let inside = ensure_within(&base, std::path::Path::new("mods/a.jar")).unwrap();
        assert!(inside.starts_with(&base));
        assert!(ensure_within(&base, std::path::Path::new("../escape.jar")).is_err());
        assert!(ensure_within(&base, std::path::Path::new("mods/../../escape.jar")).is_err());
    }

    #[test]
    fn recovers_the_last_good_copy_after_corruption() {
        let dir = temp_dir("recover");
        let file = dir.join("profiles.json");
        write_json_with_backup(&file, &serde_json::json!({ "generation": 1 })).unwrap();
        write_json_with_backup(&file, &serde_json::json!({ "generation": 2 })).unwrap();
        std::fs::write(&file, b"{ this is not json").unwrap();

        let value: serde_json::Value = read_json_recovering(&file).unwrap();
        assert_eq!(value["generation"], 1);
        // The damaged file is kept next to the good one instead of vanishing.
        let has_corrupt_copy = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().contains(".corrupt-"));
        assert!(has_corrupt_copy);
    }

    #[test]
    fn reports_a_missing_file_instead_of_inventing_one() {
        let dir = temp_dir("missing");
        let file = dir.join("accounts.json");
        let result = read_json_recovering::<serde_json::Value>(&file);
        assert!(result.is_err());
        assert_eq!(quarantine(&file), None);
    }
}
