//! Modrinth integration: search, compatible version lookup and installation of
//! mods, resource packs, shaders and modpacks, with dependency handling.

use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use futures_util::stream::{self, StreamExt};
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModrinthPackDetails {
    pub version_id: String,
    pub name: String,
    pub summary: Option<String>,
    pub minecraft_version: String,
    pub loader: String,
    pub loader_version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledModrinthPack {
    pub name: String,
    pub files_count: usize,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PackManifest {
    format_version: u32,
    game: String,
    name: String,
    summary: Option<String>,
    files: Vec<PackFile>,
    dependencies: HashMap<String, String>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PackFile {
    path: String,
    hashes: HashMap<String, String>,
    env: Option<PackFileEnvironment>,
    downloads: Vec<String>,
    file_size: u64,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PackFileEnvironment {
    client: Option<String>,
}

fn facet(
    project_type: &str,
    mc_version: Option<&str>,
    loader: Option<&str>,
    category: Option<&str>,
) -> String {
    let mut groups: Vec<serde_json::Value> = Vec::new();
    groups.push(serde_json::json!([format!("project_type:{project_type}")]));
    if let Some(version) = mc_version.filter(|v| !v.trim().is_empty()) {
        groups.push(serde_json::json!([format!("versions:{version}")]));
    }
    if let Some(loader) = loader.filter(|l| !l.trim().is_empty() && *l != "vanilla") {
        groups.push(serde_json::json!([format!("categories:{loader}")]));
    }
    if let Some(category) = category.filter(|value| !value.trim().is_empty()) {
        groups.push(serde_json::json!([format!("categories:{category}")]));
    }
    serde_json::to_string(&groups).unwrap_or_else(|_| "[]".to_string())
}

pub async fn search(
    client: &reqwest::Client,
    project_type: &str,
    query: &str,
    mc_version: Option<&str>,
    loader: Option<&str>,
    category: Option<&str>,
    limit: u64,
    offset: u64,
) -> Result<SearchResponse> {
    let url = format!(
        "{API}/search?query={}&facets={}&index=relevance&limit={}&offset={}",
        urlencoding(query),
        urlencoding(&facet(project_type, mc_version, loader, category)),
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
    // Project facets only describe broad support; verify that each mod has a
    // downloadable version for the selected game version and loader.
    if project_type == "mod" {
        if let Some(version) = mc_version.filter(|value| !value.trim().is_empty()) {
            let Some(loader) = loader
                .filter(|value| !value.trim().is_empty() && *value != "vanilla")
            else {
                parsed.hits.clear();
                parsed.total_hits = 0;
                return Ok(parsed);
            };
            let checks = stream::iter(parsed.hits.into_iter().map(|hit| {
                let client = client.clone();
                let version = version.to_string();
                let loader = loader.to_string();
                async move {
                    let compatible = versions(
                        &client,
                        &hit.project_id,
                        Some(version.as_str()),
                        Some(loader.as_str()),
                    )
                    .await
                    .map(|versions| {
                        versions.iter().any(|candidate| {
                            has_compatible_file(
                                candidate,
                                Some(version.as_str()),
                                Some(loader.as_str()),
                            )
                        })
                    })
                    .unwrap_or(false);
                    (hit, compatible)
                }
            }))
            .buffer_unordered(8)
            .collect::<Vec<_>>()
            .await;
            parsed.hits = checks
                .into_iter()
                .filter_map(|(hit, compatible)| compatible.then_some(hit))
                .collect();
        }
    }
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
        .find(|file| file.primary && !file.url.trim().is_empty())
        .or_else(|| version.files.iter().find(|file| !file.url.trim().is_empty()))
}

fn has_compatible_file(
    version: &ModrinthVersion,
    mc_version: Option<&str>,
    loader: Option<&str>,
) -> bool {
    let game_matches = mc_version.map_or(true, |selected| {
        version.game_versions.iter().any(|value| value == selected)
    });
    let loader_matches = loader.map_or(true, |selected| {
        version
            .loaders
            .iter()
            .any(|value| value.eq_ignore_ascii_case(selected))
    });
    game_matches
        && loader_matches
        && version.files.iter().any(|file| !file.url.trim().is_empty())
}

async fn best_version(
    client: &reqwest::Client,
    project_id: &str,
    mc_version: Option<&str>,
    loader: Option<&str>,
) -> Result<Option<ModrinthVersion>> {
    let list = versions(client, project_id, mc_version, loader).await?;
    let compatible_loader = loader.filter(|value| *value != "vanilla");
    for version in &list {
        if has_compatible_file(version, mc_version, compatible_loader) {
            if let Some(file) = primary_file(version) {
                if !file.url.is_empty() {
                    return Ok(Some(version.clone()));
                }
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
    // Mods routinely list the same dependency twice (once by version, once by
    // project); asking Modrinth about it again would only be a wasted request.
    let mut seen_versions: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut seen_projects: std::collections::HashSet<String> =
        std::collections::HashSet::new();
    if !version.id.is_empty() {
        seen_versions.insert(version.id.clone());
    }
    if !version.project_id.is_empty() {
        seen_projects.insert(version.project_id.clone());
    }
    for dependency in &version.dependencies {
        if dependency.dependency_type != "required" || budget == 0 {
            continue;
        }
        if let Some(version_id) = &dependency.version_id {
            if !seen_versions.insert(version_id.clone()) {
                continue;
            }
        }
        if let Some(project_id) = &dependency.project_id {
            if !seen_projects.insert(project_id.clone()) {
                continue;
            }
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



const MAX_MRPACK_BYTES: u64 = 96 * 1024 * 1024;
const MAX_MRPACK_MANIFEST_BYTES: u64 = 8 * 1024 * 1024;

fn is_allowed_download_url(raw: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(raw) else {
        return false;
    };
    if url.scheme() != "https" {
        return false;
    }
    let host = url.host_str().unwrap_or_default();
    host == "cdn.modrinth.com"
        || host == "github.com"
        || host == "raw.githubusercontent.com"
        || host == "gitlab.com"
        || host.ends_with(".githubusercontent.com")
        || host.ends_with(".gitlabusercontent.com")
}

fn modpack_file(version: &ModrinthVersion) -> Option<&ModrinthFile> {
    version
        .files
        .iter()
        .find(|file| file.primary && file.filename.to_ascii_lowercase().ends_with(".mrpack"))
        .or_else(|| {
            version
                .files
                .iter()
                .find(|file| file.filename.to_ascii_lowercase().ends_with(".mrpack"))
        })
}

async fn fetch_pack_archive(
    client: &reqwest::Client,
    version: &ModrinthVersion,
) -> Result<(ModrinthFile, Vec<u8>)> {
    let file = modpack_file(version)
        .cloned()
        .ok_or_else(|| AppError::msg("This Modrinth version has no .mrpack file"))?;
    if !is_allowed_download_url(&file.url) {
        return Err(AppError::msg("The modpack download URL is not an approved HTTPS host"));
    }
    if file.size > MAX_MRPACK_BYTES {
        return Err(AppError::msg("The modpack archive is unexpectedly large"));
    }
    let response = client.get(&file.url).send().await?;
    if !response.status().is_success() {
        return Err(AppError::msg(format!("Modpack download failed ({})", response.status())));
    }
    if response.content_length().is_some_and(|size| size > MAX_MRPACK_BYTES) {
        return Err(AppError::msg("The modpack archive is unexpectedly large"));
    }
    let bytes = response.bytes().await?;
    if bytes.len() as u64 > MAX_MRPACK_BYTES || (file.size > 0 && bytes.len() as u64 != file.size) {
        return Err(AppError::msg("The modpack archive size did not match its metadata"));
    }
    let expected = file
        .hashes
        .get("sha1")
        .ok_or_else(|| AppError::msg("The modpack archive has no SHA-1 checksum"))?;
    use sha1::{Digest, Sha1};
    let actual = format!("{:x}", Sha1::digest(bytes.as_ref()));
    if !actual.eq_ignore_ascii_case(expected) {
        return Err(AppError::msg("The modpack archive failed its SHA-1 check"));
    }
    Ok((file, bytes.to_vec()))
}

fn parse_pack_manifest(bytes: &[u8]) -> Result<PackManifest> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec()))?;
    let entry = archive
        .by_name("modrinth.index.json")
        .map_err(|_| AppError::msg("The .mrpack archive has no modrinth.index.json"))?;
    if entry.size() > MAX_MRPACK_MANIFEST_BYTES {
        return Err(AppError::msg("The modpack manifest is unexpectedly large"));
    }
    let mut contents = Vec::new();
    let mut limited = entry.take(MAX_MRPACK_MANIFEST_BYTES + 1);
    limited.read_to_end(&mut contents)?;
    if contents.len() as u64 > MAX_MRPACK_MANIFEST_BYTES {
        return Err(AppError::msg("The modpack manifest is unexpectedly large"));
    }
    let manifest: PackManifest = serde_json::from_slice(&contents)?;
    if manifest.format_version != 1 || manifest.game != "minecraft" {
        return Err(AppError::msg("This modpack uses an unsupported Modrinth format"));
    }
    Ok(manifest)
}

fn pack_runtime(manifest: &PackManifest) -> Result<(String, String, Option<String>)> {
    let minecraft = manifest
        .dependencies
        .get("minecraft")
        .filter(|version| !version.trim().is_empty())
        .cloned()
        .ok_or_else(|| AppError::msg("The modpack manifest does not specify a Minecraft version"))?;
    let loaders = [
        ("fabric-loader", "fabric"),
        ("quilt-loader", "quilt"),
        ("forge", "forge"),
        ("neoforge", "neoforge"),
    ];
    if manifest.dependencies.keys().any(|dependency| {
        dependency != "minecraft" && !loaders.iter().any(|(known, _)| known == dependency)
    }) {
        return Err(AppError::msg("This modpack requires an unsupported game dependency"));
    }
    let mut selected: Option<(&str, &str)> = None;
    for (dependency, loader) in loaders {
        if let Some(version) = manifest.dependencies.get(dependency) {
            if selected.is_some() {
                return Err(AppError::msg("The modpack requests more than one mod loader"));
            }
            selected = Some((loader, version));
        }
    }
    let (loader, loader_version) = match selected {
        Some((loader, version)) => (loader.to_string(), Some(version.to_string())),
        None => ("vanilla".to_string(), None),
    };
    Ok((minecraft, loader, loader_version))
}

pub async fn pack_details(
    client: &reqwest::Client,
    project_id: &str,
    mc_version: &str,
    loader_filter: Option<&str>,
) -> Result<ModrinthPackDetails> {
    let versions = versions(client, project_id, Some(mc_version), loader_filter).await?;
    for version in versions {
        if modpack_file(&version).is_none() {
            continue;
        }
        let (_, bytes) = fetch_pack_archive(client, &version).await?;
        let manifest = parse_pack_manifest(&bytes)?;
        let (minecraft, loader, loader_version) = pack_runtime(&manifest)?;
        if minecraft != mc_version {
            continue;
        }
        if let Some(expected_loader) = loader_filter.filter(|value| *value != "vanilla") {
            if loader != expected_loader {
                continue;
            }
        }
        return Ok(ModrinthPackDetails {
            version_id: version.id,
            name: if manifest.name.trim().is_empty() {
                version.name
            } else {
                manifest.name
            },
            summary: manifest.summary,
            minecraft_version: minecraft,
            loader,
            loader_version,
        });
    }
    Err(AppError::msg("No compatible .mrpack version was found for this Minecraft profile"))
}

pub struct PackInstallRequest<'a> {
    pub app: &'a AppHandle,
    pub settings: &'a Settings,
    pub client: &'a reqwest::Client,
    pub project_id: &'a str,
    pub version_id: &'a str,
    pub mc_version: &'a str,
    pub loader: &'a str,
    pub loader_version: Option<&'a str>,
    pub target: PathBuf,
    pub task_id: &'a str,
    pub cancel: Arc<AtomicBool>,
}

fn safe_pack_path(raw: &str) -> Result<PathBuf> {
    if raw.trim().is_empty() || raw.contains('\\') || raw.contains(':') || raw.starts_with('/') {
        return Err(AppError::msg("The modpack contains an unsafe file path"));
    }
    let mut relative = PathBuf::new();
    for component in Path::new(raw).components() {
        match component {
            Component::Normal(part) => relative.push(part),
            _ => return Err(AppError::msg("The modpack contains an unsafe file path")),
        }
    }
    if relative.as_os_str().is_empty() {
        return Err(AppError::msg("The modpack contains an empty file path"));
    }
    Ok(relative)
}

fn collect_client_overrides(
    archive: &mut zip::ZipArchive<Cursor<Vec<u8>>>,
    target: &Path,
    occupied: &HashSet<PathBuf>,
) -> Result<Vec<(usize, PathBuf, bool)>> {
    let mut entries: HashMap<PathBuf, (usize, bool, bool)> = HashMap::new();
    for index in 0..archive.len() {
        let (name, is_dir, is_symlink) = {
            let entry = archive.by_index(index)?;
            (
                entry.name().to_string(),
                entry.is_dir(),
                entry
                    .unix_mode()
                    .is_some_and(|mode| mode & 0o170000 == 0o120000),
            )
        };
        if is_symlink {
            return Err(AppError::msg("The modpack contains a symbolic link"));
        }
        let (relative_name, client_layer) = if let Some(name) = name.strip_prefix("client-overrides/") {
            (name, true)
        } else if let Some(name) = name.strip_prefix("overrides/") {
            (name, false)
        } else {
            continue;
        };
        if relative_name.is_empty() {
            continue;
        }
        let relative = safe_pack_path(relative_name)?;
        let destination = paths::ensure_within(target, &relative)?;
        if !is_dir && !occupied.contains(&relative) && destination.exists() {
            return Err(AppError::msg(format!(
                "The modpack would replace an existing file: {}. Install into a new profile.",
                relative.display()
            )));
        }
        if is_dir && destination.exists() && !destination.is_dir() && !occupied.contains(&relative) {
            return Err(AppError::msg("A modpack directory conflicts with an existing file"));
        }

        match entries.get(&relative) {
            Some((_, previous_is_dir, previous_client_layer)) => {
                if *previous_is_dir != is_dir {
                    return Err(AppError::msg("A modpack file conflicts with a directory"));
                }
                if !is_dir && *previous_client_layer == client_layer {
                    return Err(AppError::msg("The modpack contains duplicate destination paths"));
                }
                if client_layer && !*previous_client_layer {
                    entries.insert(relative, (index, is_dir, client_layer));
                }
            }
            None => {
                entries.insert(relative, (index, is_dir, client_layer));
            }
        }
    }

    for (relative, (_, is_dir, _)) in &entries {
        for ancestor in relative.ancestors().skip(1) {
            if occupied.contains(ancestor)
                || entries
                    .get(ancestor)
                    .is_some_and(|(_, ancestor_is_dir, _)| !*ancestor_is_dir)
            {
                return Err(AppError::msg("A modpack file conflicts with a directory"));
            }
        }
        if !*is_dir
            && (occupied.iter().any(|other| other != relative && other.starts_with(relative))
                || entries
                    .keys()
                    .any(|other| other != relative && other.starts_with(relative)))
        {
            return Err(AppError::msg("A modpack file conflicts with a directory"));
        }
        if *is_dir && occupied.contains(relative) {
            return Err(AppError::msg("A modpack directory conflicts with a file"));
        }
    }

    Ok(entries
        .into_iter()
        .map(|(relative, (index, is_dir, _))| (index, relative, is_dir))
        .collect())
}

fn extract_client_overrides(
    archive: &mut zip::ZipArchive<Cursor<Vec<u8>>>,
    target: &Path,
    entries: &[(usize, PathBuf, bool)],
) -> Result<()> {
    for (index, relative, is_dir) in entries {
        let destination = paths::ensure_within(target, relative)?;
        if *is_dir {
            std::fs::create_dir_all(destination)?;
            continue;
        }
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut source = archive.by_index(*index)?;
        let mut output = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(destination)?;
        std::io::copy(&mut source, &mut output)?;
    }
    Ok(())
}

pub async fn install_pack(request: PackInstallRequest<'_>) -> Result<InstalledModrinthPack> {
    let available = versions(
        request.client,
        request.project_id,
        Some(request.mc_version),
        (request.loader != "vanilla").then_some(request.loader),
    )
    .await?;
    let version = available
        .into_iter()
        .find(|version| version.id == request.version_id)
        .ok_or_else(|| AppError::msg("The selected modpack version is no longer available"))?;
    let (_, bytes) = fetch_pack_archive(request.client, &version).await?;
    let manifest = parse_pack_manifest(&bytes)?;
    let (minecraft, loader, loader_version) = pack_runtime(&manifest)?;
    if minecraft != request.mc_version
        || loader != request.loader
        || loader_version.as_deref() != request.loader_version
    {
        return Err(AppError::msg(
            "The modpack's Minecraft or loader version does not match the new profile",
        ));
    }

    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut occupied = HashSet::new();
    let mut items = Vec::new();
    for file in &manifest.files {
        if file
            .env
            .as_ref()
            .and_then(|env| env.client.as_deref())
            == Some("unsupported")
        {
            continue;
        }
        let relative = safe_pack_path(&file.path)?;
        if !occupied.insert(relative.clone()) {
            return Err(AppError::msg("The modpack contains duplicate destination paths"));
        }
        let destination = paths::ensure_within(&request.target, &relative)?;
        if destination.exists() {
            return Err(AppError::msg(format!(
                "The modpack would replace an existing file: {}. Install into a new profile.",
                relative.display()
            )));
        }
        let sha1 = file
            .hashes
            .get("sha1")
            .filter(|hash| hash.len() == 40 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .map(|hash| hash.to_ascii_lowercase())
            .ok_or_else(|| AppError::msg("A modpack file is missing its SHA-1 checksum"))?;
        let url = file
            .downloads
            .iter()
            .find(|url| is_allowed_download_url(url))
            .ok_or_else(|| AppError::msg("A modpack file has no approved HTTPS download URL"))?;
        items.push(
            DownloadItem::new(url.clone(), destination, relative.to_string_lossy().to_string())
                .with_sha1(Some(sha1))
                .with_size(Some(file.file_size)),
        );
    }
    let override_entries = collect_client_overrides(&mut archive, &request.target, &occupied)?;
    let mut file_count = occupied.len();
    for (_, relative, is_dir) in &override_entries {
        if !*is_dir && !occupied.contains(relative) {
            file_count += 1;
        }
    }
    let package_label = if manifest.name.trim().is_empty() {
        version.name
    } else {
        manifest.name
    };

    if !items.is_empty() {
        let mut opts = DownloadOpts::new(request.task_id, "download");
        opts.concurrency = request.settings.concurrent_downloads.min(4);
        opts.retries = request.settings.download_retries;
        download_all(
            request.app,
            request.client.clone(),
            items,
            opts,
            request.cancel,
        )
        .await?;
    }
    extract_client_overrides(&mut archive, &request.target, &override_entries)?;

    Ok(InstalledModrinthPack {
        name: package_label,
        files_count: file_count,
    })
}

#[cfg(test)]
mod modrinth_tests {
    use super::{has_compatible_file, safe_pack_path, ModrinthFile, ModrinthVersion};
    use std::path::Path;

    #[test]
    fn verifies_actual_game_loader_and_file_compatibility() {
        let version = ModrinthVersion {
            game_versions: vec!["1.16.5".into()],
            loaders: vec!["fabric".into()],
            files: vec![ModrinthFile {
                url: "https://cdn.modrinth.com/sodium.jar".into(),
                filename: "sodium.jar".into(),
                primary: true,
                ..ModrinthFile::default()
            }],
            ..ModrinthVersion::default()
        };
        assert!(has_compatible_file(&version, Some("1.16.5"), Some("fabric")));
        assert!(!has_compatible_file(&version, Some("1.20.1"), Some("fabric")));
        assert!(!has_compatible_file(&version, Some("1.16.5"), Some("forge")));
    }

    #[test]
    fn accepts_nested_relative_modpack_paths() {
        assert_eq!(
            safe_pack_path("mods/example.jar").unwrap(),
            Path::new("mods").join("example.jar")
        );
    }

    #[test]
    fn rejects_absolute_and_parent_modpack_paths() {
        assert!(safe_pack_path("../outside.jar").is_err());
        assert!(safe_pack_path("C:/outside.jar").is_err());
        assert!(safe_pack_path("/outside.jar").is_err());
        assert!(safe_pack_path("mods\\outside.jar").is_err());
    }
}
