//! Game profiles. Each profile owns an isolated game directory, so mods,
//! configs, saves and resource packs of one profile never leak into another.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::error::{AppError, Result};
use crate::paths;
use crate::settings::Settings;

pub const LOADERS: [&str; 5] = ["vanilla", "fabric", "quilt", "forge", "neoforge"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// Icon key rendered by the frontend (`crown`, `skull`, `moon`, ...).
    pub icon: String,
    /// Optional custom background path inside the managed backgrounds folder.
    pub background: Option<String>,
    pub mc_version: String,
    /// "vanilla" | "fabric" | "quilt" | "forge" | "neoforge"
    pub loader: String,
    pub loader_version: Option<String>,
    /// Version directory name produced by the installer, e.g. `fabric-loader-0.16.9-1.21.4`.
    pub installed_version: Option<String>,
    /// Isolated game directory (true) or the shared `.minecraft` (false).
    pub isolated: bool,
    pub java_path: Option<String>,
    pub min_ram_mb: u32,
    pub max_ram_mb: u32,
    pub jvm_args: String,
    pub extra_args: String,
    pub account_id: Option<String>,
    pub created_at: String,
    pub last_played: Option<String>,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            icon: "moon".into(),
            background: None,
            mc_version: String::new(),
            loader: "vanilla".into(),
            loader_version: None,
            installed_version: None,
            isolated: true,
            java_path: None,
            min_ram_mb: 0,
            max_ram_mb: 0,
            jvm_args: String::new(),
            extra_args: String::new(),
            account_id: None,
            created_at: String::new(),
            last_played: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ProfileStore {
    pub profiles: Vec<Profile>,
    pub active: Option<String>,
}

pub fn store_path(app: &AppHandle) -> Result<PathBuf> {
    Ok(paths::app_data_dir(app)?.join("profiles.json"))
}

pub fn load(app: &AppHandle) -> ProfileStore {
    let Ok(path) = store_path(app) else {
        return ProfileStore::default();
    };
    if !path.exists() {
        return ProfileStore::default();
    }
    // A damaged profiles.json falls back to the last good copy instead of
    // making every profile disappear.
    match paths::read_json_recovering::<ProfileStore>(&path) {
        Ok(store) => store,
        Err(err) => {
            eprintln!("profiles.json could not be read ({err}); keeping the file for repair");
            let _ = paths::quarantine(&path);
            ProfileStore::default()
        }
    }
}

pub fn save(app: &AppHandle, store: &ProfileStore) -> Result<()> {
    paths::write_json_with_backup(&store_path(app)?, store)
}

/// Directory that holds this profile's game files.
pub fn game_dir(app: &AppHandle, settings: &Settings, profile: &Profile) -> Result<PathBuf> {
    if profile.isolated {
        let dir = paths::profiles_dir(app)?.join(paths::sanitize_segment(&profile.id));
        paths::ensure_dir(&dir)?;
        Ok(dir)
    } else {
        paths::minecraft_root(app, settings)
    }
}

pub fn validate(profile: &Profile) -> Result<()> {
    if profile.name.trim().is_empty() {
        return Err(AppError::msg("Profile name cannot be empty"));
    }
    if profile.mc_version.trim().is_empty() {
        return Err(AppError::msg("Choose a Minecraft version for this profile"));
    }
    if !LOADERS.contains(&profile.loader.as_str()) {
        return Err(AppError::msg(format!(
            "Unknown mod loader: {}",
            profile.loader
        )));
    }
    Ok(())
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}
