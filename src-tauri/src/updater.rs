//! Updater. NOCTURNE reads a small JSON manifest that you host yourself (for
//! example as a release asset), verifies the SHA-256 of what it downloads, and
//! only then offers to run the installer.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::AppHandle;

use crate::error::{AppError, Result};
use crate::paths;
use crate::settings::Settings;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateManifest {
    pub version: String,
    pub notes: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub configured: bool,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub notes: Option<String>,
    pub size: Option<u64>,
    pub message: String,
}

fn parts(version: &str) -> Vec<u32> {
    version
        .trim_start_matches('v')
        .split(['.', '-', '+'])
        .map(|part| part.parse::<u32>().unwrap_or(0))
        .collect()
}

fn is_newer(candidate: &str, current: &str) -> bool {
    let a = parts(candidate);
    let b = parts(current);
    for index in 0..a.len().max(b.len()) {
        let left = a.get(index).copied().unwrap_or(0);
        let right = b.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

/// Updates are only ever fetched over TLS: a plain HTTP manifest could be
/// rewritten in transit together with its checksum.
fn require_https(url: &str, what: &str) -> Result<()> {
    if url.trim().to_ascii_lowercase().starts_with("https://") {
        Ok(())
    } else {
        Err(AppError::msg(format!(
            "{what} must start with https:// so it cannot be altered in transit"
        )))
    }
}

/// A checksum is mandatory: an update that cannot be verified is not run.
fn expected_sha256(manifest: &UpdateManifest) -> Result<String> {
    let value = manifest.sha256.trim().to_ascii_lowercase();
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(AppError::msg(
            "The update manifest has no valid SHA-256 checksum, so the download was refused",
        ));
    }
    Ok(value)
}

pub async fn check(client: &reqwest::Client, settings: &Settings) -> Result<UpdateStatus> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let Some(url) = settings
        .updater_manifest_url
        .as_ref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    else {
        return Ok(UpdateStatus {
            configured: false,
            current_version: current,
            latest_version: None,
            update_available: false,
            notes: None,
            size: None,
            message:
                "No update source is configured. Add a manifest URL in Settings -> Advanced to enable updates."
                    .into(),
        });
    };

    require_https(url, "The update manifest URL")?;

    let response = client.get(url).send().await?;
    if !response.status().is_success() {
        return Err(AppError::msg(format!(
            "The update manifest could not be read ({})",
            response.status()
        )));
    }
    let manifest: UpdateManifest = response.json().await?;
    if manifest.version.trim().is_empty() || manifest.url.trim().is_empty() {
        return Err(AppError::msg("The update manifest is missing a version or a download URL"));
    }
    require_https(&manifest.url, "The update download URL")?;
    let available = is_newer(&manifest.version, &current);
    Ok(UpdateStatus {
        configured: true,
        current_version: current,
        latest_version: Some(manifest.version.clone()),
        update_available: available,
        notes: Some(manifest.notes),
        size: Some(manifest.size),
        message: if available {
            format!("NOCTURNE {} is available", manifest.version)
        } else {
            "NOCTURNE is up to date".into()
        },
    })
}

fn sha256_of(path: &std::path::Path) -> Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 128 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Downloads, verifies and starts the installer. Returns the installer path.
pub async fn download_and_run(
    app: &AppHandle,
    client: &reqwest::Client,
    settings: &Settings,
) -> Result<PathBuf> {
    let status = check(client, settings).await?;
    if !status.configured {
        return Err(AppError::msg(status.message));
    }
    if !status.update_available {
        return Err(AppError::msg("There is no newer version to install"));
    }
    let url = settings
        .updater_manifest_url
        .clone()
        .unwrap_or_default();
    require_https(url.trim(), "The update manifest URL")?;
    let response = client.get(url).send().await?;
    let manifest: UpdateManifest = response.json().await?;
    require_https(&manifest.url, "The update download URL")?;
    let expected = expected_sha256(&manifest)?;

    let directory = paths::app_data_dir(app)?.join("updates");
    paths::ensure_dir(&directory)?;
    let file_name = manifest
        .url
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or("nocturne-update.exe")
        .to_string();
    let target = paths::join_child(&directory, &file_name)?;

    let bytes = client.get(&manifest.url).send().await?.bytes().await?;
    if manifest.size > 0 && bytes.len() as u64 != manifest.size {
        return Err(AppError::msg(
            "The downloaded update is not the size the manifest published, so it was discarded",
        ));
    }
    let actual = {
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    if actual != expected {
        return Err(AppError::msg(
            "The downloaded update failed its integrity check and was discarded",
        ));
    }
    paths::write_atomic(&target, &bytes)?;

    // Belt and braces: verify what actually landed on disk.
    if sha256_of(&target)? != expected {
        let _ = std::fs::remove_file(&target);
        return Err(AppError::msg(
            "The saved update did not match its checksum after writing, so it was removed",
        ));
    }

    std::process::Command::new(&target)
        .spawn()
        .map_err(|e| AppError::msg(format!("The installer could not be started: {e}")))?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::{expected_sha256, is_newer, require_https, UpdateManifest};

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("v0.1.10", "0.1.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
    }

    #[test]
    fn refuses_plain_http_sources() {
        assert!(require_https("https://example.org/updates.json", "The manifest").is_ok());
        assert!(require_https("http://example.org/updates.json", "The manifest").is_err());
        assert!(require_https("file:///C:/updates.json", "The manifest").is_err());
    }

    #[test]
    fn refuses_a_manifest_without_a_usable_checksum() {
        let mut manifest = UpdateManifest::default();
        assert!(expected_sha256(&manifest).is_err());
        manifest.sha256 = "not-a-checksum".into();
        assert!(expected_sha256(&manifest).is_err());
        manifest.sha256 = "A".repeat(64);
        assert_eq!(expected_sha256(&manifest).unwrap(), "a".repeat(64));
    }
}
