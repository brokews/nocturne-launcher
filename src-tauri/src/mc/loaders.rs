//! Mod loaders: Fabric, Quilt (metadata API), Forge and NeoForge (official
//! installer run with Java, exactly like the reference launchers do).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::error::{AppError, Result};
use crate::mc::install;
use crate::paths;
use crate::settings::Settings;

pub const FABRIC_META: &str = "https://meta.fabricmc.net/v2";
pub const QUILT_META: &str = "https://meta.quiltmc.org/v3";
pub const FORGE_PROMOTIONS: &str =
    "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";
pub const FORGE_MAVEN: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge";
pub const NEOFORGE_VERSIONS: &str =
    "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";
pub const NEOFORGE_MAVEN: &str = "https://maven.neoforged.net/releases/net/neoforged/neoforge";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoaderVersion {
    pub version: String,
    pub stable: bool,
}

/// Fabric and Quilt both expose a simple loader list per game version.
async fn fabric_like_versions(
    client: &reqwest::Client,
    base: &str,
    mc_version: &str,
) -> Result<Vec<LoaderVersion>> {
    let url = format!("{base}/versions/loader/{mc_version}");
    let response = client.get(&url).send().await?;
    if !response.status().is_success() {
        // A 400 here means the loader has no build for this game version.
        return Ok(Vec::new());
    }
    let raw: serde_json::Value = response.json().await?;
    let mut out = Vec::new();
    if let Some(list) = raw.as_array() {
        for entry in list {
            if let Some(version) = entry["loader"]["version"].as_str() {
                out.push(LoaderVersion {
                    version: version.to_string(),
                    stable: entry["loader"]["stable"].as_bool().unwrap_or(true),
                });
            }
        }
    }
    Ok(out)
}

pub async fn forge_versions(client: &reqwest::Client, mc_version: &str) -> Result<Vec<LoaderVersion>> {
    let response = client.get(FORGE_PROMOTIONS).send().await?;
    let raw: serde_json::Value = response.json().await?;
    let promos = raw["promos"]
        .as_object()
        .ok_or_else(|| AppError::msg("Forge did not return a version list"))?;
    let mut out = Vec::new();
    for (key, value) in promos {
        let Some((game, channel)) = key.split_once('-') else {
            continue;
        };
        if game != mc_version {
            continue;
        }
        if let Some(version) = value.as_str() {
            out.push(LoaderVersion {
                version: version.to_string(),
                stable: channel == "recommended",
            });
        }
    }
    // Recommended builds first, then newest.
    out.sort_by(|a, b| b.stable.cmp(&a.stable));
    out.dedup_by(|a, b| a.version == b.version);
    Ok(out)
}

pub async fn neoforge_versions(client: &reqwest::Client, mc_version: &str) -> Result<Vec<LoaderVersion>> {
    // NeoForge versions look like 21.1.80 and correspond to 1.21.1.
    let Some((_, minor, _)) = crate::java::parse_mc_version(mc_version) else {
        return Ok(Vec::new());
    };
    let response = client.get(NEOFORGE_VERSIONS).send().await?;
    let raw: serde_json::Value = response.json().await?;
    let mut out = Vec::new();
    if let Some(list) = raw["versions"].as_array() {
        let prefix = format!("{minor}.");
        for entry in list {
            let Some(version) = entry.as_str() else { continue };
            if version.starts_with(&prefix) {
                out.push(LoaderVersion {
                    version: version.to_string(),
                    stable: !version.contains("-beta"),
                });
            }
        }
    }
    out.sort_by(|a, b| b.version.cmp(&a.version));
    Ok(out)
}

pub async fn loader_versions(
    client: &reqwest::Client,
    loader: &str,
    mc_version: &str,
) -> Result<Vec<LoaderVersion>> {
    match loader {
        "fabric" => fabric_like_versions(client, FABRIC_META, mc_version).await,
        "quilt" => fabric_like_versions(client, QUILT_META, mc_version).await,
        "forge" => forge_versions(client, mc_version).await,
        "neoforge" => neoforge_versions(client, mc_version).await,
        _ => Ok(Vec::new()),
    }
}

/// Downloads the generated profile JSON for Fabric/Quilt, saves it as an
/// installable version and returns its id.
async fn install_meta_loader(
    app: &AppHandle,
    settings: &Settings,
    client: &reqwest::Client,
    loader: &str,
    mc_version: &str,
    loader_version: &str,
) -> Result<String> {
    let base = if loader == "quilt" {
        QUILT_META
    } else {
        FABRIC_META
    };
    let url = format!("{base}/versions/loader/{mc_version}/{loader_version}/profile/json");
    let response = client.get(&url).send().await?;
    if !response.status().is_success() {
        return Err(AppError::msg(format!(
            "{loader} {loader_version} is not available for Minecraft {mc_version}"
        )));
    }
    let json: serde_json::Value = response.json().await?;
    let id = json["id"]
        .as_str()
        .ok_or_else(|| AppError::msg("The loader profile had no id"))?
        .to_string();

    let mc_root = paths::minecraft_root(app, settings)?;
    let dir = install::version_dir(&mc_root, &id);
    paths::ensure_dir(&dir)?;
    paths::write_json(&install::version_json_path(&mc_root, &id), &json)?;
    Ok(id)
}

/// Runs the official Forge/NeoForge installer with the requested Java runtime.
async fn run_installer(
    app: &AppHandle,
    settings: &Settings,
    client: &reqwest::Client,
    java: &std::path::Path,
    url: &str,
    file_name: &str,
    mc_root: &std::path::Path,
    loader_name: &str,
) -> Result<()> {
    let installer_dir = paths::app_data_dir(app)?.join("installers");
    paths::ensure_dir(&installer_dir)?;
    let installer = installer_dir.join(paths::sanitize_segment(file_name));

    let mut opts = crate::mc::download::DownloadOpts::new("installer", "install");
    opts.concurrency = 1;
    opts.retries = settings.download_retries;
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    crate::mc::download::download_all(
        app,
        client.clone(),
        vec![crate::mc::download::DownloadItem::new(url, installer.clone(), "installer")],
        opts,
        cancel,
    )
    .await?;

    paths::ensure_dir(mc_root)?;

    let mut command = tokio::process::Command::new(java);
    command
        .arg("-jar")
        .arg(&installer)
        .arg("--installClient")
        .arg(mc_root)
        .current_dir(&installer_dir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let output = tokio::time::timeout(std::time::Duration::from_secs(600), command.output())
        .await
        .map_err(|_| AppError::msg(format!("The {loader_name} installer timed out")))?;
    let output = output?;
    if !output.status.success() {
        let log = String::from_utf8_lossy(&output.stderr);
        let tail: String = log.chars().rev().take(1200).collect::<String>().chars().rev().collect();
        return Err(AppError::msg(format!(
            "The {loader_name} installer failed: {}",
            tail.trim()
        )));
    }

    // Clean up the installer after a successful run.
    let _ = std::fs::remove_file(&installer);
    Ok(())
}

/// Installs a loader for a game version and returns the version id to launch.
pub async fn install_loader(
    app: &AppHandle,
    settings: &Settings,
    client: &reqwest::Client,
    java: &std::path::Path,
    loader: &str,
    mc_version: &str,
    loader_version: &str,
) -> Result<String> {
    match loader {
        "vanilla" => Ok(mc_version.to_string()),
        "fabric" | "quilt" => {
            install_meta_loader(app, settings, client, loader, mc_version, loader_version).await
        }
        "forge" => {
            let mc_root = paths::minecraft_root(app, settings)?;
            let full = format!("{mc_version}-{loader_version}");
            let url = format!("{FORGE_MAVEN}/{full}/forge-{full}-installer.jar");
            let id = format!("forge-{full}");
            let file_name = format!("forge-{full}-installer.jar");
            run_installer(app, settings, client, java, &url, &file_name, &mc_root, "Forge").await?;
            // The installer writes versions/<mc>-forge-<loader>/; the reference
            // id is verified on disk so a failure is reported instead of hidden.
            let candidate = install::version_dir(&mc_root, &format!("{mc_version}-forge-{loader_version}"));
            if !candidate.exists() {
                let fallback = install::version_dir(&mc_root, &id);
                if !fallback.exists() {
                    return Err(AppError::msg(
                        "Forge installed but its version folder was not found. Check the Forge log.",
                    ));
                }
                return Ok(id);
            }
            Ok(format!("{mc_version}-forge-{loader_version}"))
        }
        "neoforge" => {
            let mc_root = paths::minecraft_root(app, settings)?;
            let url = format!("{NEOFORGE_MAVEN}/{loader_version}/neoforge-{loader_version}-installer.jar");
            let file_name = format!("neoforge-{loader_version}-installer.jar");
            let id = format!("neoforge-{loader_version}");
            run_installer(app, settings, client, java, &url, &file_name, &mc_root, "NeoForge").await?;
            let candidate = install::version_dir(&mc_root, &id);
            if !candidate.exists() {
                return Err(AppError::msg(
                    "NeoForge installed but its version folder was not found. Check the NeoForge log.",
                ));
            }
            Ok(id)
        }
        other => Err(AppError::msg(format!("Unknown loader: {other}"))),
    }
}

/// Installer jar path helper kept separate so the UI can show what was used.
pub fn installer_cache_dir(app: &AppHandle) -> Result<PathBuf> {
    let dir = paths::app_data_dir(app)?.join("installers");
    paths::ensure_dir(&dir)?;
    Ok(dir)
}
