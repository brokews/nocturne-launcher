//! Backups: zipped copies of a profile's settings and content folders, with
//! retention, restore and safe extraction.
//!
//! Archives are written and read as streams (a world folder can be large), and
//! every extracted entry is checked so it can never escape the profile folder.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::error::{AppError, Result};
use crate::paths;
use crate::profiles::Profile;
use crate::settings::Settings;

/// The marker that identifies an archive as a NOCTURNE backup.
pub const MANIFEST_NAME: &str = "nocturne-backup.json";
/// Limits that keep a damaged or hostile archive from filling the disk.
const MAX_ENTRIES: usize = 200_000;
const MAX_TOTAL_BYTES: u64 = 40 * 1024 * 1024 * 1024;
const MAX_ENTRY_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_SINGLE_FILE_IN_BACKUP: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub file_name: String,
    pub path: String,
    pub size: u64,
    pub created_at: Option<String>,
    pub profile_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BackupManifest {
    pub profile: String,
    pub profile_id: Option<String>,
    pub mc_version: String,
    pub loader: String,
    pub loader_version: Option<String>,
    pub created_at: String,
    pub created_by: String,
}

fn archive_options() -> zip::write::SimpleFileOptions {
    zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)
}

/// Streams one file into the archive instead of loading it into memory.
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
    // The manifest is written last, so it always describes the finished archive.
    if name == MANIFEST_NAME {
        return Ok(());
    }
    let mut reader = std::io::BufReader::new(std::fs::File::open(file)?);
    zip.start_file(name, archive_options())?;
    let copied = std::io::copy(&mut reader, zip)?;
    *total += copied;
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
            if meta.len() > MAX_SINGLE_FILE_IN_BACKUP {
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

    // A small manifest so a restore can explain what it came from, and so an
    // unrelated ZIP is never mistaken for one of our backups.
    let manifest = BackupManifest {
        profile: profile.name.clone(),
        profile_id: Some(profile.id.clone()),
        mc_version: profile.mc_version.clone(),
        loader: profile.loader.clone(),
        loader_version: profile.loader_version.clone(),
        created_at: chrono::Utc::now().to_rfc3339(),
        created_by: format!("NOCTURNE {}", env!("CARGO_PKG_VERSION")),
    };
    zip.start_file(MANIFEST_NAME, archive_options())?;
    zip.write_all(serde_json::to_string_pretty(&manifest)?.as_bytes())?;

    zip.finish()?;
    Ok(total)
}

fn read_manifest(archive: &mut zip::ZipArchive<std::fs::File>) -> Option<BackupManifest> {
    let mut file = archive.by_name(MANIFEST_NAME).ok()?;
    if file.size() > 64 * 1024 {
        return None;
    }
    let mut text = String::new();
    file.read_to_string(&mut text).ok()?;
    serde_json::from_str(&text).ok()
}

fn file_stem_label(file_name: &str) -> String {
    file_name.split('-').next().unwrap_or("profile").to_string()
}

/// Lists the backups in a folder, reading each archive's manifest for the
/// profile name instead of guessing it from the file name.
pub fn list_in(dir: &Path) -> Vec<BackupEntry> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(file_name) = path.file_name().map(|name| name.to_string_lossy().to_string()) else {
            continue;
        };
        if !file_name.to_ascii_lowercase().ends_with(".zip") {
            continue;
        }
        let meta = entry.metadata().ok();
        let created_at = meta
            .as_ref()
            .and_then(|value| value.modified().ok())
            .map(|time| {
                let datetime: chrono::DateTime<chrono::Utc> = time.into();
                datetime.to_rfc3339()
            });
        let profile_name = std::fs::File::open(&path)
            .ok()
            .and_then(|file| zip::ZipArchive::new(file).ok())
            .and_then(|mut archive| read_manifest(&mut archive))
            .map(|manifest| manifest.profile)
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| file_stem_label(&file_name));
        out.push(BackupEntry {
            file_name,
            path: path.to_string_lossy().to_string(),
            size: meta.map(|value| value.len()).unwrap_or(0),
            created_at,
            profile_name,
        });
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    out
}

pub fn list(app: &AppHandle, settings: &Settings) -> Vec<BackupEntry> {
    match paths::backups_dir(app, settings) {
        Ok(dir) => list_in(&dir),
        Err(_) => Vec::new(),
    }
}

/// Creates a backup inside `dir`. Synchronous so it can run on a blocking
/// thread and be tested without a Tauri handle.
pub fn create_in(
    dir: &Path,
    game_dir: &Path,
    profile: &Profile,
    include_saves: bool,
) -> Result<BackupEntry> {
    if !game_dir.is_dir() {
        return Err(AppError::msg(
            "This profile has no game folder to back up yet. Launch it once first.",
        ));
    }
    paths::ensure_dir(dir)?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let base = paths::sanitize_segment(&profile.name);
    let mut file_name = format!("{base}-{stamp}.zip");
    let mut attempt = 1;
    while paths::join_child(dir, &file_name)?.exists() {
        attempt += 1;
        file_name = format!("{base}-{stamp}-{attempt}.zip");
    }
    let target = paths::join_child(dir, &file_name)?;
    let written = write_archive(&target, game_dir, include_saves, profile)?;
    Ok(BackupEntry {
        file_name,
        path: target.to_string_lossy().to_string(),
        size: written,
        created_at: Some(chrono::Utc::now().to_rfc3339()),
        profile_name: profile.name.clone(),
    })
}

pub async fn create(
    app: &AppHandle,
    settings: &Settings,
    profile: &Profile,
    game_dir: &Path,
) -> Result<BackupEntry> {
    let dir = paths::backups_dir(app, settings)?;
    let keep = settings.backups.keep.max(1) as usize;
    let include_saves = settings.backups.include_saves;
    let dir_copy = dir.clone();
    let game_dir = game_dir.to_path_buf();
    let profile_copy = profile.clone();
    let entry = tokio::task::spawn_blocking(move || {
        create_in(&dir_copy, &game_dir, &profile_copy, include_saves)
    })
    .await
    .map_err(|e| AppError::msg(format!("Backup task failed: {e}")))??;
    let _ = prune_in(&dir, keep);
    Ok(entry)
}

/// Extracts a backup into a game directory. `overwrite` decides whether files
/// that already exist are replaced; archives that are not NOCTURNE backups are
/// refused, and no entry may leave `game_dir`.
pub fn restore_from(archive: &Path, game_dir: &Path, overwrite: bool) -> Result<u32> {
    if !archive.is_file() {
        return Err(AppError::msg("That backup no longer exists"));
    }
    paths::ensure_dir(game_dir)?;
    let file = std::fs::File::open(archive)?;
    let mut zip = zip::ZipArchive::new(file)?;
    if zip.len() > MAX_ENTRIES {
        return Err(AppError::msg(
            "That archive holds more files than a profile backup can, so it was not restored",
        ));
    }
    if zip.by_name(MANIFEST_NAME).is_err() {
        return Err(AppError::msg(
            "That file is not a NOCTURNE backup: its manifest is missing",
        ));
    }

    let mut restored = 0u32;
    let mut total = 0u64;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let Some(relative) = entry.enclosed_name() else {
            continue;
        };
        if entry.is_dir() {
            continue;
        }
        let name = relative.to_string_lossy().replace('\\', "/");
        if name == MANIFEST_NAME || name.ends_with(".part") {
            continue;
        }
        if entry.size() > MAX_ENTRY_BYTES {
            continue;
        }
        total += entry.size();
        if total > MAX_TOTAL_BYTES {
            return Err(AppError::msg(
                "That archive expands to more data than a profile backup can, so it was stopped",
            ));
        }
        let target = paths::ensure_within(game_dir, &relative)?;
        if target.exists() && !overwrite {
            // Never destroy newer files silently unless the user asked for it.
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
}

pub async fn restore(
    app: &AppHandle,
    settings: &Settings,
    file_name: &str,
    game_dir: &Path,
    overwrite: bool,
) -> Result<u32> {
    let dir = paths::backups_dir(app, settings)?;
    let archive_path = paths::join_child(&dir, file_name)?;
    let game_dir = game_dir.to_path_buf();
    tokio::task::spawn_blocking(move || restore_from(&archive_path, &game_dir, overwrite))
        .await
        .map_err(|e| AppError::msg(format!("Restore task failed: {e}")))?
}

pub fn delete(app: &AppHandle, settings: &Settings, file_name: &str) -> Result<()> {
    let dir = paths::backups_dir(app, settings)?;
    let path = paths::join_child(&dir, file_name)?;
    if path.is_file() {
        std::fs::remove_file(&path)?;
    }
    Ok(())
}

/// Keeps only the newest `keep` archives of each profile, so a busy profile
/// cannot push another profile's backups out of the folder.
pub fn prune_in(dir: &Path, keep: usize) -> Result<u32> {
    let keep = keep.max(1);
    let mut by_profile: HashMap<String, Vec<BackupEntry>> = HashMap::new();
    for entry in list_in(dir) {
        by_profile
            .entry(entry.profile_name.clone())
            .or_default()
            .push(entry);
    }
    let mut removed = 0u32;
    for (_, group) in by_profile {
        // `list_in` returns newest first, so the oldest are at the end.
        for entry in group.into_iter().skip(keep) {
            if std::fs::remove_file(&entry.path).is_ok() {
                removed += 1;
            }
        }
    }
    Ok(removed)
}

pub fn prune(app: &AppHandle, settings: &Settings) -> Result<u32> {
    let dir = paths::backups_dir(app, settings)?;
    prune_in(&dir, settings.backups.keep.max(1) as usize)
}

pub fn total_size(app: &AppHandle, settings: &Settings) -> u64 {
    list(app, settings).iter().map(|entry| entry.size).sum()
}

/// Seconds since the newest backup of this profile, if one exists. Used by the
/// "back up before each launch" and interval settings.
pub fn last_backup_age_seconds(app: &AppHandle, settings: &Settings, profile_name: &str) -> Option<i64> {
    let dir = paths::backups_dir(app, settings).ok()?;
    let entries = list_in(&dir);
    let newest = entries
        .iter()
        .find(|entry| entry.profile_name == profile_name)?;
    let created = newest.created_at.as_deref()?;
    let time = chrono::DateTime::parse_from_rfc3339(created).ok()?;
    Some((chrono::Utc::now() - time.with_timezone(&chrono::Utc)).num_seconds().max(0))
}

pub fn backup_dir(app: &AppHandle, settings: &Settings) -> Result<PathBuf> {
    paths::backups_dir(app, settings)
}

#[cfg(test)]
mod tests {
    use super::{create_in, list_in, prune_in, restore_from};
    use crate::profiles::Profile;
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "nocturne-backup-{tag}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn sample_profile() -> Profile {
        Profile {
            id: "profile-1".into(),
            name: "Test Profile".into(),
            mc_version: "1.21.4".into(),
            ..Profile::default()
        }
    }

    fn populated_game_dir(root: &std::path::Path) -> PathBuf {
        let game = root.join("game");
        std::fs::create_dir_all(game.join("mods")).unwrap();
        std::fs::create_dir_all(game.join("saves").join("world")).unwrap();
        std::fs::write(game.join("mods").join("Мод с пробелом.jar"), b"mod").unwrap();
        std::fs::write(game.join("options.txt"), b"fov:70").unwrap();
        std::fs::write(game.join("saves").join("world").join("level.dat"), b"world").unwrap();
        game
    }

    #[test]
    fn backup_and_restore_round_trip() {
        let root = temp_dir("roundtrip");
        let game = populated_game_dir(&root);
        let backups = root.join("backups");

        let entry = create_in(&backups, &game, &sample_profile(), true).unwrap();
        assert!(entry.file_name.ends_with(".zip"));
        assert!(entry.size > 0, "the archive actually holds data");

        let listed = list_in(&backups);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].profile_name, "Test Profile");

        let target = root.join("restored");
        std::fs::create_dir_all(&target).unwrap();
        let copied = restore_from(&backups.join(&entry.file_name), &target, false).unwrap();
        assert!(copied >= 3, "restored {copied} files");
        assert_eq!(
            std::fs::read_to_string(target.join("mods").join("Мод с пробелом.jar")).unwrap(),
            "mod"
        );
        assert!(target.join("saves").join("world").join("level.dat").is_file());
        assert!(!target.join("nocturne-backup.json").exists());
    }

    #[test]
    fn restore_keeps_existing_files_unless_overwrite_is_asked_for() {
        let root = temp_dir("overwrite");
        let game = populated_game_dir(&root);
        let backups = root.join("backups");
        let entry = create_in(&backups, &game, &sample_profile(), false).unwrap();
        let archive = backups.join(&entry.file_name);

        std::fs::write(game.join("options.txt"), b"fov:90").unwrap();
        restore_from(&archive, &game, false).unwrap();
        assert_eq!(std::fs::read_to_string(game.join("options.txt")).unwrap(), "fov:90");

        let replaced = restore_from(&archive, &game, true).unwrap();
        assert!(replaced >= 1);
        assert_eq!(std::fs::read_to_string(game.join("options.txt")).unwrap(), "fov:70");
    }

    #[test]
    fn refuses_archives_that_are_not_nocturne_backups() {
        let root = temp_dir("foreign");
        let archive = root.join("foreign.zip");
        {
            let file = std::fs::File::create(&archive).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            zip.start_file("notes.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut zip, b"hello").unwrap();
            zip.finish().unwrap();
        }
        let target = root.join("out");
        let error = restore_from(&archive, &target, true).expect_err("not our backup");
        assert!(error.to_string().contains("manifest"));
    }

    #[test]
    fn pruning_keeps_the_newest_backups_per_profile() {
        let root = temp_dir("prune");
        let game = populated_game_dir(&root);
        let backups = root.join("backups");
        for _ in 0..4 {
            create_in(&backups, &game, &sample_profile(), false).unwrap();
        }
        assert_eq!(list_in(&backups).len(), 4);

        let removed = prune_in(&backups, 2).unwrap();
        assert_eq!(removed, 2);
        assert_eq!(list_in(&backups).len(), 2);
    }
}
