//! Local content management: reads metadata out of installed jars so the mod
//! list shows real names, versions and authors instead of file names.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{AppError, Result};
use crate::paths;

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LocalMod {
    pub file_name: String,
    pub path: String,
    pub name: String,
    pub version: String,
    pub authors: String,
    pub description: String,
    pub enabled: bool,
    pub size: u64,
    /// "fabric" | "forge" | "quilt" | "unknown" — read from the jar itself.
    pub loader: String,
    pub mod_id: String,
}

pub fn mods_dir(game_dir: &Path) -> PathBuf {
    game_dir.join("mods")
}

pub fn resourcepacks_dir(game_dir: &Path) -> PathBuf {
    game_dir.join("resourcepacks")
}

pub fn shaderpacks_dir(game_dir: &Path) -> PathBuf {
    game_dir.join("shaderpacks")
}

fn read_entry(archive: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<String> {
    let mut file = archive.by_name(name).ok()?;
    let mut text = String::new();
    file.read_to_string(&mut text).ok()?;
    Some(text)
}

fn authors_from_json(value: &serde_json::Value) -> String {
    let mut names: Vec<String> = Vec::new();
    if let Some(list) = value.as_array() {
        for entry in list {
            match entry {
                serde_json::Value::String(name) => names.push(name.clone()),
                serde_json::Value::Object(map) => {
                    let name = map
                        .get("name")
                        .and_then(|v| v.as_str())
                        .or_else(|| map.get("login").and_then(|v| v.as_str()));
                    if let Some(name) = name {
                        names.push(name.to_string());
                    }
                }
                _ => {}
            }
        }
    }
    names.join(", ")
}

fn from_fabric_json(text: &str) -> Option<(String, String, String, String, String)> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    Some((
        value["id"].as_str().unwrap_or("unknown").to_string(),
        value["name"].as_str().unwrap_or("Unnamed mod").to_string(),
        value["version"].as_str().unwrap_or("").to_string(),
        authors_from_json(&value["authors"]),
        value["description"].as_str().unwrap_or("").to_string(),
    ))
}

fn toml_value(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            continue;
        }
        let Some((name, value)) = trimmed.split_once('=') else {
            continue;
        };
        if name.trim() != key {
            continue;
        }
        let cleaned = value
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
            .to_string();
        if !cleaned.is_empty() {
            return Some(cleaned);
        }
    }
    None
}

fn from_mods_toml(text: &str) -> Option<(String, String, String, String, String)> {
    Some((
        toml_value(text, "modId").unwrap_or_else(|| "unknown".into()),
        toml_value(text, "displayName").unwrap_or_else(|| "Unnamed mod".into()),
        toml_value(text, "version").unwrap_or_default(),
        toml_value(text, "authors").unwrap_or_default(),
        toml_value(text, "description").unwrap_or_default(),
    ))
}

fn inspect_jar(path: &Path) -> (String, String, String, String, String, String) {
    let fallback = (
        "unknown".to_string(),
        path.file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Unnamed mod".into()),
        String::new(),
        String::new(),
        String::new(),
        "unknown".to_string(),
    );

    let Ok(file) = std::fs::File::open(path) else {
        return fallback;
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return fallback;
    };

    if let Some(text) = read_entry(&mut archive, "fabric.mod.json") {
        if let Some((id, name, version, authors, description)) = from_fabric_json(&text) {
            return (id, name, version, authors, description, "fabric".into());
        }
    }
    for entry in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        if let Some(text) = read_entry(&mut archive, entry) {
            if let Some((id, name, version, authors, description)) = from_mods_toml(&text) {
                return (id, name, version, authors, description, "forge".into());
            }
        }
    }
    for entry in ["quilt.mod.json", "mcmod.info"] {
        if let Some(text) = read_entry(&mut archive, entry) {
            if let Some((id, name, version, authors, description)) = from_fabric_json(&text) {
                return (
                    id,
                    name,
                    version,
                    authors,
                    description,
                    "quilt".into(),
                );
            }
        }
    }
    fallback
}

/// Scans a content directory. `.disabled` files are listed but marked off.
pub fn scan(directory: &Path) -> Vec<LocalMod> {
    let Ok(entries) = std::fs::read_dir(directory) else {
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
        let enabled = !file_name.ends_with(".disabled");
        let is_jar = file_name.ends_with(".jar") || file_name.ends_with(".jar.disabled");
        let is_zip = file_name.ends_with(".zip") || file_name.ends_with(".zip.disabled");
        if !is_jar && !is_zip {
            continue;
        }
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);

        let (mod_id, name, version, authors, description, loader) = if is_jar {
            inspect_jar(&path)
        } else {
            (
                "resourcepack".to_string(),
                file_name
                    .trim_end_matches(".disabled")
                    .trim_end_matches(".zip")
                    .to_string(),
                String::new(),
                String::new(),
                String::new(),
                "pack".to_string(),
            )
        };

        out.push(LocalMod {
            file_name,
            path: path.to_string_lossy().to_string(),
            name,
            version,
            authors,
            description,
            enabled,
            size,
            loader,
            mod_id,
        });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

fn resolve_in(directory: &Path, file_name: &str) -> Result<PathBuf> {
    paths::join_child(directory, file_name)
}

pub fn set_enabled(directory: &Path, file_name: &str, enabled: bool) -> Result<()> {
    let source = resolve_in(directory, file_name)?;
    if !source.is_file() {
        return Err(AppError::msg("That file is no longer there"));
    }
    let base = file_name.trim_end_matches(".disabled");
    let target_name = if enabled {
        base.to_string()
    } else {
        format!("{base}.disabled")
    };
    let target = resolve_in(directory, &target_name)?;
    if target == source {
        return Ok(());
    }
    if target.exists() {
        return Err(AppError::msg(format!(
            "Cannot rename: {} already exists",
            target.display()
        )));
    }
    std::fs::rename(&source, &target)?;
    Ok(())
}

pub fn remove(directory: &Path, file_name: &str) -> Result<()> {
    let path = resolve_in(directory, file_name)?;
    if path.is_file() {
        std::fs::remove_file(&path)?;
    }
    Ok(())
}

pub fn import_files(directory: &Path, sources: &[String]) -> Result<Vec<String>> {
    paths::ensure_dir(directory)?;
    let mut copied = Vec::new();
    for source in sources {
        let from = PathBuf::from(source);
        if !from.is_file() {
            continue;
        }
        let Some(name) = from.file_name().map(|n| n.to_string_lossy().to_string()) else {
            continue;
        };
        // The file keeps its own name, including spaces and non-Latin letters,
        // because the game and Modrinth identify a mod by its file name.
        let safe = paths::safe_file_name(&name)?;
        let target = paths::ensure_within(directory, Path::new(&safe))?;
        if from == target {
            continue;
        }
        std::fs::copy(&from, &target)?;
        copied.push(safe);
    }
    Ok(copied)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentKindResult {
    pub kind: String,
    pub directory: String,
    pub items: Vec<LocalMod>,
}

pub fn scan_kind(game_dir: &Path, kind: &str) -> ContentKindResult {
    let (directory, label) = match kind {
        "resourcepacks" => (resourcepacks_dir(game_dir), "resourcepacks"),
        "shaderpacks" => (shaderpacks_dir(game_dir), "shaderpacks"),
        _ => (mods_dir(game_dir), "mods"),
    };
    let items = scan(&directory);
    ContentKindResult {
        kind: label.to_string(),
        directory: directory.to_string_lossy().to_string(),
        items,
    }
}
