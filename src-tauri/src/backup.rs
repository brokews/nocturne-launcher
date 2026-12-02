//! Backups: zipped copies of a profile's settings and content folders, with
//! retention, restore and safe extraction.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::AppHandle;

use crate::error::{AppError, Result};
use crate::paths;
use crate::profiles::Profile;
use crate::settings::Settings;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub file_name: String,
    pub path: String,
    pub size: u64,
    pub created_at: Option<String>,
    pub profile_name: String,
}

fn archive_options() -> zip::write::SimpleFileOptions {
    zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)
}

fn add_file(
    zip: &mut zip::ZipWriter<std::fs::File>,
    root: &Path,
    file: &Path,
    total: &mut u64,
) -> Result<()> {
    let relative = file
        .strip_prefix(root)
        .map_err(|_| AppError::msg("A file outside the profile directory was skipped"))?;
    let name = relative.to_string_lossy().replace('\\', "/");
    let bytes = std::fs::read(file)?;
    zip.start_file(name, archive_options())?;
    zip.write_all(&bytes)?;
    *total += bytes.len() as u64;
    Ok(())
}

fn add_tree(
    zip: &mut zip::ZipWriter<std::fs::File>,
    root: &Path,
    current: &Path,
    budget: &mut u32,
    total: &mut u64,
) -> Result<()> {
    if *budget == 0 {
        return Ok(());
    }
    let Ok(entries) = std::fs::read_dir(current) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        if *budget == 0 {
            return Ok(());
        }
        *budget -= 1;
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            add_tree(zip, root, &path, budget, total)?;
        } else if meta.is_file() {
            // Skip anything enormous (world files can be gigabytes).
            if meta.len() > 512 * 1024 * 1024 {
                continue;
            }
            add_file(zip, root, &path, total)?;
        }
    }
    Ok(())
}

fn write_archive(
    target: &Path,
    game_dir: &Path,
    include_saves: bool,
    profile: &Profile,
) -> Result<u64> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = std::fs::File::create(target)?;
    let mut zip = zip::ZipWriter::new(file);
    let mut total = 0u64;
    let mut budget: u32 = 40_000;

    let mut folders = vec!["mods", "config", "resourcepacks", "shaderpacks", "defaultconfigs"];
    if include_saves {
        folders.push("saves");
    }
    for folder in folders {
        let dir = game_dir.join(folder);
        if dir.is_dir() {
            add_tree(&mut zip, game_dir, &dir, &mut budget, &mut total)?;
        }
    }
    for file in ["options.txt", "servers.dat", "optionsof.txt", "usercache.json"] {
        let path = game_dir.join(file);
        if path.is_file() {
            add_file(&mut zip, game_dir, &path, &mut total)?;
        }
    }

    // A small manifest so a restore can explain what it came from.
    let manifest = serde_json::json!({
        "profile": profile.name,
        "mcVersion": profile.mc_version,
        "loader": profile.loader,
        "loaderVersion": profile.loader_version,
        "createdAt": chrono::Utc::now().to_rfc3339(),
        "createdBy": format!("NOCTURNE {}", env!("CARGO_PKG_VERSION")),
    });
    zip.start_file("nocturne-backup.json", archive_options())?;
    zip.write_all(serde_json::to_string_pretty(&manifest)?.as_bytes())?;

    zip.finish()?;
    Ok(total)
}

pub fn list(app: &AppHandle, settings: &Settings) -> Vec<BackupEntry> {
    let Ok(dir) = paths::backups_dir(app, settings) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(file_name) = path.file_name().map(|n| n.to_string_lossy().to_string()) else {
            continue;
        };
        if !file_name.ends_with(".zip") {
            continue;
        }
        let meta = entry.metadata().ok();
        let created_at = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .map(|time| {
                let datetime: chrono::DateTime<chrono::Utc> = time.into();
                datetime.to_rfc3339()
            });
        let profile_name = file_name
            .split('-')
            .next()
            .unwrap_or("profile")
            .to_string();
        out.push(BackupEntry {
            file_name,
            path: path.to_string_lossy().to_string(),
            size: meta.map(|m| m.len()).unwrap_or(0),
            created_at,
            profile_name,
        });
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    out
}

pub async fn create(
    app: &AppHandle,
    settings: &Settings,
    profile: &Profile,
    game_dir: &Path,
) -> Result<BackupEntry> {
    let dir = paths::backups_dir(app, settings)?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let file_name = format!(
        "{}-{stamp}.zip",
        paths::sanitize_segment(&profile.name)
    );
    let target = paths::ensure_within(&dir, Path::new(&file_name))?;

    let profile_copy = profile.clone();
    let game_dir = game_dir.to_path_buf();
    let target_copy = target.clone();
    let include_saves = settings.backups.include_saves;
    let written = tokio::task::spawn_blocking(move || -> Result<u64> {
        write_archive(&target_copy, &game_dir, include_saves, &profile_copy)
    })
    .await
    .map_err(|e| AppError::msg(format!("Backup task failed: {e}")))??;

    prune(app, settings)?;
    Ok(BackupEntry {
        file_name,
        path: target.to_string_lossy().to_string(),
        size: written,
        created_at: Some(chrono::Utc::now().to_rfc3339()),
        profile_name: profile.name.clone(),
    })
}

/// Extracts a backup into a game directory without ever overwriting existing
/// files and without leaving the profile directory.
pub async fn restore(
    app: &AppHandle,
    settings: &Settings,
    file_name: &str,
    game_dir: &Path,
) -> Result<u32> {
    let dir = paths::backups_dir(app, settings)?;
    let archive_path = paths::ensure_within(&dir, Path::new(&paths::sanitize_segment(file_name)))?;
    if !archive_path.exists() {
        return Err(AppError::msg("That backup no longer exists"));
    }
    let game_dir = game_dir.to_path_buf();

    tokio::task::spawn_blocking(move || -> Result<u32> {
        let file = std::fs::File::open(&archive_path)?;
        let mut archive = zip::ZipArchive::new(file)?;
        let mut restored = 0u32;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index)?;
            let Some(relative) = entry.enclosed_name() else {
                continue;
            };
            if entry.is_dir() {
                continue;
            }
            if relative.to_string_lossy().ends_with(".part") {
                continue;
            }
            let target = paths::ensure_within(&game_dir, &relative)?;
            if target.exists() {
                // Never destroy newer files silently.
                continue;
            }
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut out = std::fs::File::create(&target)?;
            std::io::copy(&mut entry, &mut out)?;
            restored += 1;
        }
        Ok(restored)
    })
    .await
    .map_err(|e| AppError::msg(format!("Restore task failed: {e}")))?
}

pub fn delete(app: &AppHandle, settings: &Settings, file_name: &str) -> Result<()> {
    let dir = paths::backups_dir(app, settings)?;
    let path = paths::ensure_within(&dir, Path::new(&paths::sanitize_segment(file_name)))?;
    if path.exists() {
        std::fs::remove_file(&path)?;
    }
    Ok(())
}

/// Keeps only the newest `settings.backups.keep` archives.
pub fn prune(app: &AppHandle, settings: &Settings) -> Result<u32> {
    let keep = settings.backups.keep.max(1) as usize;
    let entries = list(app, settings);
    if entries.len() <= keep {
        return Ok(0);
    }
    let mut removed = 0u32;
    for entry in entries.into_iter().skip(keep) {
        if std::fs::remove_file(&entry.path).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

pub fn total_size(app: &AppHandle, settings: &Settings) -> u64 {
    list(app, settings).iter().map(|entry| entry.size).sum()
}

pub fn backup_dir(app: &AppHandle, settings: &Settings) -> Result<PathBuf> {
    paths::backups_dir(app, settings)
}
