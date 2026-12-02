//! Modrinth integration: search, compatible version lookup and installation of
//! mods, resource packs, shaders and modpacks, with dependency handling.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::error::{AppError, Result};
use crate::mc::download::{download_all, DownloadItem, DownloadOpts};
use crate::paths;
use crate::settings::Settings;

const API: &str = "https://api.modrinth.com/v2";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
pub struct ModrinthHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub author: Option<String>,
    pub categories: Vec<String>,
    pub client_side: Option<String>,
    pub server_side: Option<String>,
    pub downloads: u64,
    pub follows: u64,
    pub icon_url: Option<String>,
    pub project_type: String,
    pub versions: Vec<String>,
    pub gallery: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
pub struct SearchResponse {
    pub hits: Vec<ModrinthHit>,
    pub offset: u64,
    pub limit: u64,
    pub total_hits: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
pub struct ModrinthFile {
    pub url: String,
    pub filename: String,
    pub primary: bool,
    pub size: u64,
    pub hashes: std::collections::HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
pub struct ModrinthDependency {
    pub version_id: Option<String>,
    pub project_id: Option<String>,
    pub file_name: Option<String>,
    pub dependency_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
pub struct ModrinthVersion {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub version_number: String,
    pub version_type: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub downloads: u64,
    pub date_published: String,
    pub files: Vec<ModrinthFile>,
    pub dependencies: Vec<ModrinthDependency>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledFromModrinth {
    pub files: Vec<String>,
    pub skipped_dependencies: Vec<String>,
}

fn facet(project_type: &str, mc_version: Option<&str>, loader: Option<&str>) -> String {
    let mut groups: Vec<serde_json::Value> = Vec::new();
    groups.push(serde_json::json!([format!("project_type:{project_type}")]));
    if let Some(version) = mc_version.filter(|v| !v.trim().is_empty()) {
        groups.push(serde_json::json!([format!("versions:{version}")]));
    }
    if let Some(loader) = loader.filter(|l| !l.trim().is_empty() && *l != "vanilla") {
        groups.push(serde_json::json!([format!("categories:{loader}")]));
    }
    serde_json::to_string(&groups).unwrap_or_else(|_| "[]".to_string())
}

pub async fn search(
    client: &reqwest::Client,
    project_type: &str,
    query: &str,
    mc_version: Option<&str>,
    loader: Option<&str>,
    limit: u64,
    offset: u64,
) -> Result<SearchResponse> {
    let url = format!(
        "{API}/search?query={}&facets={}&index=relevance&limit={}&offset={}",
        urlencoding(query),
        urlencoding(&facet(project_type, mc_version, loader)),
        limit.clamp(1, 50),
        offset
    );
    let response = client.get(&url).send().await?;
    if !response.status().is_success() {
        return Err(AppError::msg(format!(
            "Modrinth search failed ({})",
            response.status()
        )));
    }
    let mut parsed: SearchResponse = response.json().await?;
    // Modrinth omits gallery entries in search results for some types.
    for hit in &mut parsed.hits {
        hit.gallery.retain(|url| !url.is_empty());
    }
    Ok(parsed)
}

pub async fn versions(
    client: &reqwest::Client,
    project_id: &str,
    mc_version: Option<&str>,
    loader: Option<&str>,
) -> Result<Vec<ModrinthVersion>> {
    let mut url = format!("{API}/project/{project_id}/version");
    let mut filters: Vec<String> = Vec::new();
    if let Some(version) = mc_version.filter(|v| !v.trim().is_empty()) {
        filters.push(format!(
            "game_versions={}",
            urlencoding(&serde_json::json!([version]).to_string())
        ));
    }
    if let Some(loader) = loader.filter(|l| !l.trim().is_empty() && *l != "vanilla") {
        filters.push(format!(
            "loaders={}",
            urlencoding(&serde_json::json!([loader]).to_string())
        ));
    }
    if !filters.is_empty() {
        url.push('?');
        url.push_str(&filters.join("&"));
    }
    let response = client.get(&url).send().await?;
    if !response.status().is_success() {
        return Err(AppError::msg(format!(
            "Modrinth returned no versions ({})",
            response.status()
        )));
    }
    Ok(response.json().await?)
}

fn urlencoding(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn primary_file(version: &ModrinthVersion) -> Option<&ModrinthFile> {
    version
        .files
        .iter()
        .find(|file| file.primary)
        .or_else(|| version.files.first())
}

async fn best_version(
    client: &reqwest::Client,
    project_id: &str,
    mc_version: Option<&str>,
    loader: Option<&str>,
) -> Result<Option<ModrinthVersion>> {
    let list = versions(client, project_id, mc_version, loader).await?;
    for version in &list {
        if let Some(file) = primary_file(version) {
            if !file.url.is_empty() {
                return Ok(Some(version.clone()));
            }
        }
    }
    Ok(None)
}

pub struct InstallRequest<'a> {
    pub app: &'a AppHandle,
    pub settings: &'a Settings,
    pub client: &'a reqwest::Client,
    pub project_id: &'a str,
    pub mc_version: Option<&'a str>,
    pub loader: Option<&'a str>,
    pub target: PathBuf,
    pub task_id: &'a str,
}

pub async fn install(request: InstallRequest<'_>) -> Result<InstalledFromModrinth> {
    let version = best_version(
        request.client,
        request.project_id,
        request.mc_version,
        request.loader,
    )
    .await?
    .ok_or_else(|| {
        AppError::msg(
            "No file of this project matches the selected Minecraft version and loader",
        )
    })?;

    let mut items: Vec<DownloadItem> = Vec::new();
    let mut names: Vec<String> = Vec::new();

    if let Some(file) = primary_file(&version) {
        let dest = paths::ensure_within(&request.target, Path::new(&file.filename))?;
        items.push(
            DownloadItem::new(file.url.clone(), dest, file.filename.clone())
                .with_sha1(file.hashes.get("sha1").cloned())
                .with_size(Some(file.size)),
        );
        names.push(file.filename.clone());
    }

    // Required dependencies, one level deep, which covers the vast majority of
    // real mods (an API plus a library).
    let mut skipped: Vec<String> = Vec::new();
    let mut budget = 6;
    for dependency in &version.dependencies {
        if dependency.dependency_type != "required" || budget == 0 {
            continue;
        }
        let resolved = match &dependency.version_id {
            Some(version_id) => {
                let url = format!("{API}/version/{version_id}");
                match request.client.get(&url).send().await {
                    Ok(response) if response.status().is_success() => {
                        response.json::<ModrinthVersion>().await.ok()
                    }
                    _ => None,
                }
            }
            None => match &dependency.project_id {
                Some(project_id) => best_version(
                    request.client,
                    project_id,
                    request.mc_version,
                    request.loader,
                )
                .await?,
                None => None,
            },
        };
        match resolved.as_ref().and_then(primary_file) {
            Some(file) => {
                let dest = paths::ensure_within(&request.target, Path::new(&file.filename))?;
                if !dest.exists() {
                    items.push(
                        DownloadItem::new(file.url.clone(), dest, file.filename.clone())
                            .with_sha1(file.hashes.get("sha1").cloned())
                            .with_size(Some(file.size)),
                    );
                    names.push(file.filename.clone());
                }
                budget -= 1;
            }
            None => {
                if let Some(project) = &dependency.project_id {
                    skipped.push(project.clone());
                }
            }
        }
    }

    let mut opts = DownloadOpts::new(request.task_id, "download");
    opts.concurrency = request.settings.concurrent_downloads.min(4);
    opts.retries = request.settings.download_retries;
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    if !items.is_empty() {
        download_all(request.app, request.client.clone(), items, opts, cancel).await?;
    }

    Ok(InstalledFromModrinth {
        files: names,
        skipped_dependencies: skipped,
    })
}
