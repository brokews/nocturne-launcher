//! Skins: local storage and preview for every account, and the official
//! Minecraft Services upload for Microsoft accounts that own the game.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::AppHandle;

use crate::accounts::Account;
use crate::error::{AppError, Result};
use crate::paths;

const UPLOAD_URL: &str = "https://api.minecraftservices.com/minecraft/profile/skins";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinInfo {
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub model: String,
    pub updated_at: Option<String>,
}

pub fn skin_path(app: &AppHandle, account_id: &str) -> Result<PathBuf> {
    Ok(paths::skins_dir(app)?.join(format!("{}.png", paths::sanitize_segment(account_id))))
}

fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIGNATURE: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    if bytes.len() < 24 || bytes[..8] != SIGNATURE {
        return None;
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    Some((width, height))
}

fn describe(path: &Path, model: &str) -> Result<SkinInfo> {
    let bytes = std::fs::read(path)?;
    let (width, height) = png_size(&bytes)
        .ok_or_else(|| AppError::msg("The selected file is not a PNG image"))?;
    let updated_at = std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .map(|time| {
            let datetime: chrono::DateTime<chrono::Utc> = time.into();
            datetime.to_rfc3339()
        });
    Ok(SkinInfo {
        path: path.to_string_lossy().to_string(),
        width,
        height,
        model: model.to_string(),
        updated_at,
    })
}

pub fn current(app: &AppHandle, account: &Account) -> Option<SkinInfo> {
    let path = skin_path(app, &account.id).ok()?;
    if !path.exists() {
        return None;
    }
    describe(&path, &account.skin_model).ok()
}

/// Imports a PNG from disk. Only the two layouts Minecraft accepts pass.
pub fn import(app: &AppHandle, account: &Account, source: &str) -> Result<SkinInfo> {
    let source_path = PathBuf::from(source);
    if !source_path.is_file() {
        return Err(AppError::msg("That file does not exist"));
    }
    let bytes = std::fs::read(&source_path)?;
    let (width, height) = png_size(&bytes)
        .ok_or_else(|| AppError::msg("The skin must be a PNG file"))?;
    if !((width == 64 && height == 64) || (width == 64 && height == 32)) {
        return Err(AppError::msg(format!(
            "A skin must be 64x64 or 64x32 pixels; this one is {width}x{height}"
        )));
    }
    let target = skin_path(app, &account.id)?;
    paths::write_atomic(&target, &bytes)?;
    describe(&target, &account.skin_model)
}

pub async fn store_downloaded(
    app: &AppHandle,
    account: &Account,
    client: &reqwest::Client,
    url: &str,
) -> Result<SkinInfo> {
    let response = client.get(url).send().await?;
    if !response.status().is_success() {
        return Err(AppError::msg("The official skin could not be downloaded"));
    }
    let bytes = response.bytes().await?;
    let target = skin_path(app, &account.id)?;
    paths::write_atomic(&target, &bytes)?;
    describe(&target, &account.skin_model)
}

/// Uploads the stored skin to Minecraft. Requires a Microsoft account with a
/// valid session and ownership of the game.
pub async fn upload(
    client: &reqwest::Client,
    account: &Account,
    path: &Path,
    model: &str,
) -> Result<()> {
    if account.kind != "microsoft" {
        return Err(AppError::msg(
            "Offline accounts have no official profile, so a skin can only be previewed locally",
        ));
    }
    let token = account
        .access_token
        .clone()
        .filter(|token| !token.is_empty())
        .ok_or_else(|| AppError::msg("Sign in with Microsoft again to upload a skin"))?;
    let bytes = tokio::fs::read(path).await?;
    let part = reqwest::multipart::Part::bytes(bytes)
        .file_name("skin.png")
        .mime_str("image/png")
        .map_err(|e| AppError::msg(format!("Could not prepare the upload: {e}")))?;
    let form = reqwest::multipart::Form::new()
        .text("variant", model.to_string())
        .part("file", part);

    let response = client
        .post(UPLOAD_URL)
        .bearer_auth(token)
        .multipart(form)
        .send()
        .await?;
    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(AppError::msg(format!(
            "Minecraft refused the skin ({status}). {}",
            body.chars().take(200).collect::<String>()
        )));
    }
    Ok(())
}
