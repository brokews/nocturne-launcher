//! Version manifest: the list of every Minecraft version Mojang publishes,
//! cached for a while so the launcher stays light when idle.

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::error::{AppError, Result};
use crate::paths;
use crate::mc::version_json::VersionJson;

pub const VERSION_MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const CACHE_TTL_SECS: i64 = 1800;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct LatestVersions {
    pub release: String,
    pub snapshot: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct VersionSummary {
    pub id: String,
    #[serde(rename = "type")]
    pub version_type: String,
    pub url: String,
    pub sha1: Option<String>,
    pub release_time: Option<String>,
    pub time: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct VersionManifest {
    pub latest: LatestVersions,
    pub versions: Vec<VersionSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CachedManifest {
    fetched_at: i64,
    manifest: VersionManifest,
}

fn cache_path(app: &AppHandle) -> Result<PathBuf> {
    Ok(paths::cache_dir(app)?.join("version_manifest.json"))
}

pub async fn fetch(app: &AppHandle, client: &reqwest::Client) -> Result<VersionManifest> {
    let path = cache_path(app)?;
    if path.exists() {
        if let Ok(cached) = paths::read_json::<CachedManifest>(&path) {
            let age = chrono::Utc::now().timestamp() - cached.fetched_at;
            if age < CACHE_TTL_SECS && !cached.manifest.versions.is_empty() {
                return Ok(cached.manifest);
            }
        }
    }

    let response = client.get(VERSION_MANIFEST_URL).send().await?;
    if !response.status().is_success() {
        return Err(AppError::msg(format!(
            "Mojang version list unavailable ({})",
            response.status()
        )));
    }
    let manifest: VersionManifest = response.json().await?;
    if manifest.versions.is_empty() {
        return Err(AppError::msg("Mojang returned an empty version list"));
    }
    let _ = paths::write_json(
        &path,
        &CachedManifest {
            fetched_at: chrono::Utc::now().timestamp(),
            manifest: manifest.clone(),
        },
    );
    Ok(manifest)
}

/// Reads the cached manifest without touching the network (used for offline UI).
pub fn cached(app: &AppHandle) -> Option<VersionManifest> {
    let path = cache_path(app).ok()?;
    let cached = paths::read_json::<CachedManifest>(&path).ok()?;
    Some(cached.manifest)
}

pub async fn summary_for(app: &AppHandle, client: &reqwest::Client, version_id: &str) -> Result<VersionSummary> {
    let manifest = fetch(app, client).await?;
    manifest
        .versions
        .into_iter()
        .find(|version| version.id == version_id)
        .ok_or_else(|| AppError::msg(format!("Minecraft version {version_id} was not found")))
}

/// Fetches and parses one version JSON from Mojang.
pub async fn fetch_version_json(client: &reqwest::Client, url: &str) -> Result<VersionJson> {
    let response = client.get(url).send().await?;
    if !response.status().is_success() {
        return Err(AppError::msg(format!(
            "Version metadata unavailable ({})",
            response.status()
        )));
    }
    let bytes = response.bytes().await?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// Waits between retries without blocking the runtime.
pub async fn pause(seconds: u64) {
    tokio::time::sleep(Duration::from_secs(seconds)).await;
}
