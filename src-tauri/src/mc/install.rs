//! Version installation: builds the exact file plan for a version (client,
//! libraries, natives, assets), downloads it with verification, and can verify
//! or repair an existing installation.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::error::{AppError, Result};
use crate::mc::download::{download_all, DownloadItem, DownloadOpts};
use crate::mc::manifest;
use crate::mc::version_json::{self, AssetIndexRef, VersionJson};
use crate::paths;
use crate::settings::Settings;

#[derive(Debug, Clone)]
pub struct NativesJob {
    pub archive: PathBuf,
    pub exclusions: Vec<String>,
}

#[derive(Debug, Default)]
pub struct InstallPlan {
    pub version_id: String,
    pub resolved: VersionJson,
    pub items: Vec<DownloadItem>,
    pub natives: Vec<NativesJob>,
    pub asset_index_path: Option<PathBuf>,
    pub asset_index_id: Option<String>,
    pub virtual_assets: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub version_id: String,
    pub files: u64,
    pub natives_dir: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyReport {
    pub checked: u64,
    pub broken: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledVersion {
    pub id: String,
    pub kind: String,
    pub mc_version: Option<String>,
    pub loader: Option<String>,
    pub loader_version: Option<String>,
    /// True only when the game jar this version launches is actually on disk.
    /// A version JSON on its own is metadata, not an installation.
    pub complete: bool,
    pub size_bytes: u64,
    pub modified_at: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct AssetIndexFile {
    objects: HashMap<String, AssetObject>,
    #[serde(rename = "virtual")]
    virtual_assets: bool,
    #[serde(rename = "map_to_resources")]
    map_to_resources: bool,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
struct AssetObject {
    hash: String,
    size: u64,
}

pub fn version_dir(mc_root: &Path, version_id: &str) -> PathBuf {
    mc_root
        .join("versions")
        .join(paths::sanitize_segment(version_id))
}

pub fn version_json_path(mc_root: &Path, version_id: &str) -> PathBuf {
    version_dir(mc_root, version_id).join(format!("{}.json", paths::sanitize_segment(version_id)))
}

pub fn natives_dir(mc_root: &Path, version_id: &str) -> PathBuf {
    version_dir(mc_root, version_id).join("natives")
}

fn jar_path(mc_root: &Path, version_id: &str) -> PathBuf {
    version_dir(mc_root, version_id).join(format!("{}.jar", paths::sanitize_segment(version_id)))
}

/// The game jar of a version, or of the closest version it inherits from.
/// Fabric, Quilt, Forge and NeoForge profiles normally have no jar of their
/// own: their classpath must use the Minecraft jar of the parent version.
pub fn client_jar(mc_root: &Path, chain: &[VersionJson]) -> Option<PathBuf> {
    for json in chain.iter().rev() {
        if json.id.is_empty() {
            continue;
        }
        let jar = jar_path(mc_root, &json.id);
        if jar.is_file() {
            return Some(jar);
        }
    }
    None
}

/// The same lookup using only the files on disk, so a version that is not
/// installed can be reported without touching the network.
pub fn installed_jar(mc_root: &Path, version_id: &str) -> Option<PathBuf> {
    let mut current = version_id.to_string();
    for _ in 0..5 {
        let jar = jar_path(mc_root, &current);
        if jar.is_file() {
            return Some(jar);
        }
        let json = paths::read_json::<VersionJson>(&version_json_path(mc_root, &current)).ok()?;
        match json.inherits_from.filter(|parent| !parent.is_empty()) {
            Some(parent) => current = parent,
            None => return None,
        }
    }
    None
}

/// Two libraries can resolve to the same file; downloading it twice at once
/// would have both writers fighting over one target, so identical destinations
/// are kept once, preferring the entry that carries a checksum.
pub fn dedupe_items(items: Vec<DownloadItem>) -> Vec<DownloadItem> {
    let mut index: HashMap<PathBuf, usize> = HashMap::new();
    let mut out: Vec<DownloadItem> = Vec::with_capacity(items.len());
    for item in items {
        match index.get(&item.dest) {
            Some(&position) => {
                if out[position].sha1.is_none() && item.sha1.is_some() {
                    out[position] = item;
                }
            }
            None => {
                index.insert(item.dest.clone(), out.len());
                out.push(item);
            }
        }
    }
    out
}

/// Loads a version JSON from disk, downloading and caching it if needed.
pub async fn load_version_json(
    app: &AppHandle,
    settings: &Settings,
    client: &reqwest::Client,
    version_id: &str,
) -> Result<VersionJson> {
    let mc_root = paths::minecraft_root(app, settings)?;
    let local = version_json_path(&mc_root, version_id);
    if local.exists() {
        if let Ok(json) = paths::read_json::<VersionJson>(&local) {
            if !json.id.is_empty() {
                return Ok(json);
            }
        }
    }
    let summary = manifest::summary_for(app, client, version_id).await?;
    let json = manifest::fetch_version_json(client, &summary.url).await?;
    paths::ensure_dir(&version_dir(&mc_root, version_id))?;
    paths::write_json(&local, &json)?;
    Ok(json)
}

/// Walks `inheritsFrom` up to four levels and returns the chain oldest first.
pub async fn resolve_chain(
    app: &AppHandle,
    settings: &Settings,
    client: &reqwest::Client,
    version_id: &str,
) -> Result<Vec<VersionJson>> {
    let mut chain: Vec<VersionJson> = Vec::new();
    let mut current = version_id.to_string();
    for _ in 0..5 {
        let json = load_version_json(app, settings, client, &current).await?;
        let parent = json.inherits_from.clone();
        chain.push(json);
        match parent {
            Some(parent) if !parent.is_empty() => current = parent,
            _ => break,
        }
    }
    chain.reverse();
    Ok(chain)
}

fn asset_objects_items(
    mc_root: &Path,
    index: &AssetIndexFile,
) -> Vec<DownloadItem> {
    let mut items = Vec::with_capacity(index.objects.len());
    for object in index.objects.values() {
        if object.hash.len() < 4 {
            continue;
        }
        let prefix = &object.hash[..2];
        let dest = mc_root
            .join("assets")
            .join("objects")
            .join(prefix)
            .join(&object.hash);
        let url = format!("https://resources.download.minecraft.net/{prefix}/{}", object.hash);
        items.push(
            DownloadItem::new(url, dest, object.hash.clone())
                .with_sha1(Some(object.hash.clone()))
                .with_size(Some(object.size)),
        );
    }
    items
}

/// Builds the complete file list for a version.
pub async fn build_plan(
    app: &AppHandle,
    settings: &Settings,
    client: &reqwest::Client,
    task_id: &str,
    version_id: &str,
    cancel: Arc<AtomicBool>,
) -> Result<InstallPlan> {
    let mc_root = paths::minecraft_root(app, settings)?;
    let chain = resolve_chain(app, settings, client, version_id).await?;
    let resolved = version_json::resolve(&chain);
    let vdir = version_dir(&mc_root, version_id);
    paths::ensure_dir(&vdir)?;

    let features = version_json::features();
    let mut items: Vec<DownloadItem> = Vec::new();
    let mut natives: Vec<NativesJob> = Vec::new();

    // Game client jar.
    if let Some(client_download) = resolved.downloads.get("client") {
        if !client_download.url.is_empty() {
            items.push(
                DownloadItem::new(
                    client_download.url.clone(),
                    vdir.join(format!("{}.jar", paths::sanitize_segment(version_id))),
                    "game client",
                )
                .with_sha1(client_download.sha1.clone())
                .with_size(client_download.size),
            );
        }
    }

    // Log4j configuration.
    if let Some(logging) = resolved.logging.as_ref().and_then(|l| l.client.as_ref()) {
        if !logging.file.url.is_empty() {
            let name = logging
                .file
                .path
                .clone()
                .unwrap_or_else(|| format!("{}.xml", logging.log_type));
            let dest = mc_root
                .join("assets")
                .join("log_configs")
                .join(paths::sanitize_segment(&name));
            items.push(
                DownloadItem::new(logging.file.url.clone(), dest, "logging config")
                    .with_sha1(logging.file.sha1.clone())
                    .with_size(logging.file.size),
            );
        }
    }

    let libraries_root = mc_root.join("libraries");

    for library in &resolved.libraries {
        if !version_json::rules_allow(&library.rules, &features) {
            continue;
        }
        match &library.downloads {
            Some(downloads) => {
                if let Some(artifact) = &downloads.artifact {
                    if !artifact.url.is_empty() {
                        let relative = artifact
                            .path
                            .clone()
                            .or_else(|| version_json::maven_path(&library.name))
                            .ok_or_else(|| {
                                AppError::msg(format!(
                                    "Cannot work out the file path of library {}",
                                    library.name
                                ))
                            })?;
                        let dest = paths::ensure_within(&libraries_root, Path::new(&relative))?;
                        items.push(
                            DownloadItem::new(artifact.url.clone(), dest, library.name.clone())
                                .with_sha1(artifact.sha1.clone())
                                .with_size(artifact.size),
                        );
                    }
                } else if let (Some(base), Some(relative)) =
                    (&library.url, version_json::maven_path(&library.name))
                {
                    if !base.is_empty() {
                        let dest = paths::ensure_within(&libraries_root, Path::new(&relative))?;
                        let url = format!("{}/{}", base.trim_end_matches('/'), relative);
                        items.push(
                            DownloadItem::new(url, dest, library.name.clone())
                                .with_sha1(library.sha1.clone())
                                .with_size(library.size),
                        );
                    }
                }
                if let Some(template) = library.natives.get("windows") {
                    let classifier = version_json::natives_classifier(template);
                    if let Some(artifact) = downloads.classifiers.get(&classifier) {
                        if !artifact.url.is_empty() {
                            let relative = artifact
                                .path
                                .clone()
                                .or_else(|| version_json::maven_path(&library.name))
                                .unwrap_or_else(|| {
                                    format!("{}/{}.jar", library.name.replace(':', "/"), classifier)
                                });
                            let dest = paths::ensure_within(&libraries_root, Path::new(&relative))?;
                            items.push(
                                DownloadItem::new(
                                    artifact.url.clone(),
                                    dest.clone(),
                                    format!("{} natives", library.name),
                                )
                                .with_sha1(artifact.sha1.clone())
                                .with_size(artifact.size),
                            );
                            natives.push(NativesJob {
                                archive: dest,
                                exclusions: library
                                    .extract
                                    .as_ref()
                                    .map(|extract| extract.exclude.clone())
                                    .unwrap_or_default(),
                            });
                        }
                    }
                }
            }
            None => {
                // Loader libraries often only carry `name` plus a maven base url.
                if let (Some(base), Some(relative)) =
                    (&library.url, version_json::maven_path(&library.name))
                {
                    if !base.is_empty() {
                        let dest = paths::ensure_within(&libraries_root, Path::new(&relative))?;
                        let url = format!("{}/{}", base.trim_end_matches('/'), relative);
                        items.push(
                            DownloadItem::new(url, dest, library.name.clone())
                                .with_sha1(library.sha1.clone())
                                .with_size(library.size),
                        );
                    }
                }
            }
        }
    }

    // Asset index and every asset object it lists.
    let mut asset_index_path = None;
    let mut asset_index_id = None;
    let mut virtual_assets = false;
    if let Some(index) = resolved.asset_index.as_ref() {
        if !index.url.is_empty() {
            let (dest, parsed) = fetch_asset_index(app, settings, client, task_id, &mc_root, index, cancel.clone()).await?;
            items.extend(asset_objects_items(&mc_root, &parsed));
            virtual_assets = parsed.virtual_assets || parsed.map_to_resources;
            asset_index_path = Some(dest);
            asset_index_id = Some(index.id.clone());
        }
    }

    Ok(InstallPlan {
        version_id: version_id.to_string(),
        resolved,
        items: dedupe_items(items),
        natives,
        asset_index_path,
        asset_index_id,
        virtual_assets,
    })
}

async fn fetch_asset_index(
    app: &AppHandle,
    settings: &Settings,
    client: &reqwest::Client,
    task_id: &str,
    mc_root: &Path,
    index: &AssetIndexRef,
    cancel: Arc<AtomicBool>,
) -> Result<(PathBuf, AssetIndexFile)> {
    let dest = mc_root
        .join("assets")
        .join("indexes")
        .join(format!("{}.json", paths::sanitize_segment(&index.id)));

    let needs_download = !dest.exists()
        || match (index.size, std::fs::metadata(&dest)) {
            (Some(expected), Ok(meta)) => meta.len() != expected,
            _ => false,
        };

    if needs_download {
        let item = DownloadItem::new(index.url.clone(), dest.clone(), "asset index")
            .with_sha1(index.sha1.clone())
            .with_size(index.size);
        let mut opts = DownloadOpts::new(task_id, "install");
        opts.concurrency = 2;
        opts.retries = settings.download_retries;
        download_all(app, client.clone(), vec![item], opts, cancel).await?;
    }

    let text = std::fs::read_to_string(&dest)?;
    let parsed: AssetIndexFile = serde_json::from_str(&text)?;
    Ok((dest, parsed))
}

/// Extracts native libraries, refusing any archive entry that would escape the
/// target directory.
fn extract_natives(job: &NativesJob, target: &Path) -> Result<()> {
    let file = std::fs::File::open(&job.archive)?;
    let mut archive = zip::ZipArchive::new(file)?;
    paths::ensure_dir(target)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let Some(relative) = entry.enclosed_name() else {
            continue;
        };
        let name = relative.to_string_lossy().replace('\\', "/");
        if entry.is_dir() {
            continue;
        }
        if job
            .exclusions
            .iter()
            .any(|exclusion| name.starts_with(exclusion.trim_end_matches('/')))
        {
            continue;
        }
        let out_path = paths::ensure_within(target, &relative)?;
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = std::fs::File::create(&out_path)?;
        std::io::copy(&mut entry, &mut out)?;
    }
    Ok(())
}

/// Legacy asset indexes (pre-1.7) expect assets in a flat `virtual` folder.
fn materialize_virtual_assets(mc_root: &Path, index_id: &str, objects: &AssetIndexFile) -> Result<()> {
    let target = mc_root.join("assets").join("virtual").join(paths::sanitize_segment(index_id));
    for (name, object) in &objects.objects {
        if object.hash.len() < 4 {
            continue;
        }
        let source = mc_root
            .join("assets")
            .join("objects")
            .join(&object.hash[..2])
            .join(&object.hash);
        if !source.exists() {
            continue;
        }
        let dest = paths::ensure_within(&target, Path::new(name))?;
        if dest.exists() {
            continue;
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let _ = std::fs::copy(&source, &dest);
    }
    Ok(())
}

pub async fn install_version(
    app: &AppHandle,
    settings: &Settings,
    client: &reqwest::Client,
    task_id: &str,
    version_id: &str,
    cancel: Arc<AtomicBool>,
) -> Result<InstallResult> {
    let mc_root = paths::minecraft_root(app, settings)?;
    let plan = build_plan(app, settings, client, task_id, version_id, cancel.clone()).await?;

    let mut opts = DownloadOpts::new(task_id, "install");
    opts.concurrency = settings.concurrent_downloads;
    opts.retries = settings.download_retries;
    let files = plan.items.len() as u64;
    download_all(app, client.clone(), plan.items, opts, cancel.clone()).await?;

    // Persist the resolved JSON so launching never needs the network.
    paths::write_json(
        &version_json_path(&mc_root, version_id),
        &plan.resolved,
    )?;

    let target = natives_dir(&mc_root, version_id);
    let natives = plan.natives.clone();
    // The closure gets its own copy so `target` is still available below.
    let extract_into = target.clone();
    tokio::task::spawn_blocking(move || -> Result<()> {
        // Natives from an older version of the same install would otherwise
        // stay behind and be loaded next to the new ones.
        let _ = std::fs::remove_dir_all(&extract_into);
        for job in &natives {
            if job.archive.exists() {
                extract_natives(job, &extract_into)?;
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| AppError::msg(format!("Extracting natives failed: {e}")))??;

    if plan.virtual_assets {
        if let (Some(index_id), Some(index_path)) = (&plan.asset_index_id, &plan.asset_index_path) {
            if let Ok(text) = std::fs::read_to_string(index_path) {
                if let Ok(parsed) = serde_json::from_str::<AssetIndexFile>(&text) {
                    let _ = materialize_virtual_assets(&mc_root, index_id, &parsed);
                }
            }
        }
    }

    Ok(InstallResult {
        version_id: version_id.to_string(),
        files,
        natives_dir: target.to_string_lossy().to_string(),
    })
}

/// Full checksum verification of an installed version.
pub async fn verify_version(
    app: &AppHandle,
    settings: &Settings,
    client: &reqwest::Client,
    task_id: &str,
    version_id: &str,
) -> Result<VerifyReport> {
    let cancel = Arc::new(AtomicBool::new(false));
    let plan = build_plan(app, settings, client, task_id, version_id, cancel).await?;
    let mut broken = Vec::new();
    let mut checked = 0u64;
    for item in &plan.items {
        let Some(expected) = &item.sha1 else {
            continue;
        };
        checked += 1;
        if !item.dest.exists() {
            broken.push(item.dest.to_string_lossy().to_string());
            continue;
        }
        let actual = crate::mc::download::sha1_of_file(&item.dest).await?;
        if &actual != expected {
            broken.push(item.dest.to_string_lossy().to_string());
        }
    }
    Ok(VerifyReport { checked, broken })
}

fn dir_size(path: &Path, budget: &mut u32) -> u64 {
    if *budget == 0 {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0;
    for entry in entries.flatten() {
        *budget = budget.saturating_sub(1);
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            total += dir_size(&entry.path(), budget);
        } else {
            total += meta.len();
        }
    }
    total
}

pub fn installed_versions(mc_root: &Path) -> Vec<InstalledVersion> {
    let versions_root = mc_root.join("versions");
    let Ok(entries) = std::fs::read_dir(&versions_root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(id) = path.file_name().map(|n| n.to_string_lossy().to_string()) else {
            continue;
        };
        let json_path = path.join(format!("{id}.json"));
        if !json_path.exists() {
            continue;
        }
        let Ok(json) = paths::read_json::<VersionJson>(&json_path) else {
            continue;
        };
        let (loader, loader_version) = classify(&id, &json);
        let complete = installed_jar(mc_root, &id).is_some();
        let mut budget = 4000;
        let size_bytes = dir_size(&path, &mut budget);
        let modified_at = std::fs::metadata(&json_path)
            .and_then(|meta| meta.modified())
            .ok()
            .map(|time| {
                let datetime: chrono::DateTime<chrono::Utc> = time.into();
                datetime.to_rfc3339()
            });
        out.push(InstalledVersion {
            id,
            kind: json.version_type.clone(),
            mc_version: json
                .inherits_from
                .clone()
                .or_else(|| Some(json.id.clone())),
            loader,
            loader_version,
            complete,
            size_bytes,
            modified_at,
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

fn classify(id: &str, json: &VersionJson) -> (Option<String>, Option<String>) {
    if id.to_ascii_lowercase().contains("optifine")
        || json
            .libraries
            .iter()
            .any(|library| library.name.to_ascii_lowercase().contains("optifine"))
    {
        return (Some("optifine".into()), None);
    }
    // Loader ids put the marker either at the front (neoforge-21.1.80) or after
    // the game version (1.20.1-forge-47.2.0, fabric-loader-0.16.9-1.21.4).
    let lower = id.to_ascii_lowercase();
    for (marker, loader) in [
        ("fabric-loader-", "fabric"),
        ("quilt-loader-", "quilt"),
        ("neoforge-", "neoforge"),
        ("forge-", "forge"),
    ] {
        if let Some(position) = lower.find(marker) {
            let rest = &id[position + marker.len()..];
            let version = rest
                .split(['-', '+'])
                .next()
                .map(|value| value.to_string())
                .filter(|value| !value.is_empty());
            return (Some(loader.to_string()), version);
        }
    }
    if json.main_class.contains("fabric") {
        return (Some("fabric".into()), None);
    }
    if json.main_class.contains("quilt") {
        return (Some("quilt".into()), None);
    }
    if json.main_class.contains("forge") {
        return (Some("forge".into()), None);
    }
    (None, None)
}

#[cfg(test)]
mod tests {
    use super::{
        classify, client_jar, dedupe_items, extract_natives, installed_jar, installed_versions,
        version_dir, NativesJob,
    };
    use crate::mc::download::DownloadItem;
    use crate::mc::version_json::VersionJson;
    use std::path::PathBuf;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "nocturne-install-{tag}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("create temp root");
        dir
    }

    fn download(url: &str, dest: PathBuf, sha1: Option<&str>) -> DownloadItem {
        DownloadItem::new(url, dest, "test").with_sha1(sha1.map(|value| value.to_string()))
    }

    fn version(id: &str, inherits: Option<&str>) -> VersionJson {
        VersionJson {
            id: id.to_string(),
            inherits_from: inherits.map(|parent| parent.to_string()),
            main_class: "net.minecraft.client.main.Main".into(),
            ..VersionJson::default()
        }
    }

    #[test]
    fn keeps_one_download_per_destination_and_prefers_checksums() {
        let shared = PathBuf::from("libraries/net/example/lib.jar");
        let items = vec![
            download("https://one/lib.jar", shared.clone(), None),
            download("https://two/lib.jar", shared.clone(), Some("abc123")),
            download(
                "https://three/other.jar",
                PathBuf::from("libraries/net/example/other.jar"),
                None,
            ),
        ];
        let deduped = dedupe_items(items);
        assert_eq!(deduped.len(), 2);
        let kept = deduped
            .iter()
            .find(|item| item.dest == shared)
            .expect("shared destination kept once");
        assert_eq!(kept.url, "https://two/lib.jar");
        assert_eq!(kept.sha1.as_deref(), Some("abc123"));
    }

    #[test]
    fn loader_version_uses_the_inherited_minecraft_jar() {
        let root = temp_root("inherited");
        let vanilla = version_dir(&root, "1.21.4");
        std::fs::create_dir_all(&vanilla).unwrap();
        std::fs::write(vanilla.join("1.21.4.jar"), b"jar").unwrap();

        let chain = vec![
            version("1.21.4", None),
            version("fabric-loader-0.16.9-1.21.4", Some("1.21.4")),
        ];
        let jar = client_jar(&root, &chain).expect("the parent jar is used");
        assert_eq!(jar.file_name().unwrap(), "1.21.4.jar");
    }

    #[test]
    fn own_jar_wins_over_the_parent_jar() {
        let root = temp_root("own");
        for id in ["1.20.1", "1.20.1-forge-47.2.0"] {
            let dir = version_dir(&root, id);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(format!("{id}.jar")), b"jar").unwrap();
        }
        let chain = vec![
            version("1.20.1", None),
            version("1.20.1-forge-47.2.0", Some("1.20.1")),
        ];
        let jar = client_jar(&root, &chain).expect("own jar");
        assert_eq!(jar.file_name().unwrap(), "1.20.1-forge-47.2.0.jar");
    }

    #[test]
    fn metadata_without_a_jar_is_not_an_installation() {
        let root = temp_root("partial");
        let dir = version_dir(&root, "1.20.1");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("1.20.1.json"),
            br#"{"id":"1.20.1","type":"release","mainClass":"net.minecraft.client.main.Main"}"#,
        )
        .unwrap();

        let listed = installed_versions(&root);
        assert_eq!(listed.len(), 1);
        assert!(!listed[0].complete, "a JSON alone is not an installation");

        std::fs::write(dir.join("1.20.1.jar"), b"jar").unwrap();
        let listed = installed_versions(&root);
        assert!(listed[0].complete);
    }

    #[test]
    fn installed_jar_follows_inherits_from_without_the_network() {
        let root = temp_root("offline");
        let parent = version_dir(&root, "1.21.4");
        std::fs::create_dir_all(&parent).unwrap();
        std::fs::write(parent.join("1.21.4.jar"), b"jar").unwrap();
        std::fs::write(
            parent.join("1.21.4.json"),
            br#"{"id":"1.21.4","type":"release","mainClass":"net.minecraft.client.main.Main"}"#,
        )
        .unwrap();

        let child = version_dir(&root, "quilt-loader-0.27.0-1.21.4");
        std::fs::create_dir_all(&child).unwrap();
        std::fs::write(
            child.join("quilt-loader-0.27.0-1.21.4.json"),
            br#"{"id":"quilt-loader-0.27.0-1.21.4","inheritsFrom":"1.21.4","mainClass":"org.quiltmc.loader.impl.launch.knot.KnotClient"}"#,
        )
        .unwrap();

        let jar = installed_jar(&root, "quilt-loader-0.27.0-1.21.4").expect("parent jar found");
        assert_eq!(jar.file_name().unwrap(), "1.21.4.jar");
        assert!(installed_versions(&root)
            .iter()
            .find(|entry| entry.id == "quilt-loader-0.27.0-1.21.4")
            .map(|entry| entry.complete)
            .unwrap_or(false));
        assert!(installed_jar(&root, "1.16.5").is_none());
    }

    #[test]
    fn natives_are_extracted_into_the_target_directory() {
        let root = temp_root("natives");
        let archive = root.join("natives.zip");
        {
            let file = std::fs::File::create(&archive).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            zip.start_file("lwjgl.dll", zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut zip, b"native").unwrap();
            zip.finish().unwrap();
        }
        let target = root.join("out");
        extract_natives(
            &NativesJob {
                archive,
                exclusions: Vec::new(),
            },
            &target,
        )
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(target.join("lwjgl.dll")).unwrap(),
            "native"
        );
    }

    #[test]
    fn natives_respect_extraction_exclusions() {
        let root = temp_root("exclude");
        let archive = root.join("natives.zip");
        {
            let file = std::fs::File::create(&archive).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            for name in ["lwjgl.dll", "META-INF/MANIFEST.MF"] {
                zip.start_file(name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                std::io::Write::write_all(&mut zip, b"x").unwrap();
            }
            zip.finish().unwrap();
        }
        let target = root.join("out");
        extract_natives(
            &NativesJob {
                archive,
                exclusions: vec!["META-INF/".into()],
            },
            &target,
        )
        .unwrap();
        assert!(target.join("lwjgl.dll").is_file());
        assert!(!target.join("META-INF/MANIFEST.MF").exists());
    }

    #[test]
    fn recognises_loader_ids_in_both_layouts() {
        let json = VersionJson::default();
        assert_eq!(
            classify("fabric-loader-0.16.9-1.21.4", &json),
            (Some("fabric".into()), Some("0.16.9".into()))
        );
        assert_eq!(
            classify("1.20.1-forge-47.2.0", &json),
            (Some("forge".into()), Some("47.2.0".into()))
        );
        assert_eq!(
            classify("neoforge-21.1.80", &json),
            (Some("neoforge".into()), Some("21.1.80".into()))
        );
        assert_eq!(
            classify("OptiFine_1.20.1_HD_U_I6", &json),
            (Some("optifine".into()), None)
        );
        assert_eq!(classify("1.21.4", &json), (None, None));
    }
}
