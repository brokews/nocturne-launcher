//! Ely.by Yggdrasil authentication and the Authlib Injector used by its sessions.
//!
//! Passwords are sent only to Ely.by over HTTPS during sign-in. The launcher
//! stores the returned access token and client token, never the password.

use std::path::PathBuf;

use serde_json::Value;
use sha2::{Digest, Sha256};
use tauri::AppHandle;

use crate::accounts::Account;
use crate::error::{AppError, Result};
use crate::paths;

const AUTHENTICATE_URL: &str = "https://authserver.ely.by/auth/authenticate";
const REFRESH_URL: &str = "https://authserver.ely.by/auth/refresh";
const AUTHLIB_INJECTOR_URL: &str = "https://github.com/yushijinhun/authlib-injector/releases/download/v1.2.8/authlib-injector-1.2.8.jar";
const AUTHLIB_INJECTOR_SHA256: &str = "9c7f4343e6c82034958ffb48c14a2cb0c85928be7283103ce17da00c6d5a7b10";
const AUTHLIB_INJECTOR_FILE: &str = "authlib-injector-1.2.8.jar";

#[derive(Debug)]
struct ElyProfile {
    access_token: String,
    name: String,
    uuid: String,
}

fn parse_profile(body: &Value) -> Result<ElyProfile> {
    let access_token = body["accessToken"]
        .as_str()
        .filter(|token| !token.is_empty())
        .ok_or_else(|| AppError::msg("Ely.by did not return an access token"))?
        .to_string();
    let profile = body
        .get("selectedProfile")
        .filter(|profile| !profile.is_null())
        .or_else(|| body["availableProfiles"].as_array().and_then(|items| items.first()))
        .ok_or_else(|| AppError::msg("Ely.by did not return a Minecraft profile"))?;
    let uuid = profile["id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or_else(|| AppError::msg("Ely.by returned a profile without an id"))?
        .replace('-', "")
        .to_lowercase();
    if uuid.len() != 32 || !uuid.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(AppError::msg("Ely.by returned an invalid Minecraft profile id"));
    }
    let name = profile["name"]
        .as_str()
        .filter(|name| !name.is_empty())
        .ok_or_else(|| AppError::msg("Ely.by returned a profile without a player name"))?
        .to_string();
    Ok(ElyProfile {
        access_token,
        name,
        uuid,
    })
}

fn service_error(status: reqwest::StatusCode, body: &Value) -> AppError {
    let detail = body["errorMessage"]
        .as_str()
        .or_else(|| body["error"].as_str())
        .unwrap_or("No details returned")
        .to_string();
    if detail.to_lowercase().contains("two factor auth") {
        AppError::msg(
            "This Ely.by account requires a two-factor code. Enter the current authenticator code and try again.",
        )
    } else if status == reqwest::StatusCode::UNAUTHORIZED {
        AppError::msg("Ely.by rejected the credentials or two-factor code. Check them and try again.")
    } else {
        AppError::msg(format!("Ely.by authentication failed ({status}): {detail}"))
    }
}

fn checked_totp(totp: &str) -> Result<Option<&str>> {
    let totp = totp.trim();
    if totp.is_empty() {
        return Ok(None);
    }
    if !(6..=8).contains(&totp.len()) || !totp.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(AppError::msg("A two-factor code must contain 6 to 8 digits"));
    }
    Ok(Some(totp))
}

pub async fn login(
    client: &reqwest::Client,
    username: &str,
    password: &str,
    totp: &str,
) -> Result<Account> {
    let username = username.trim();
    if username.is_empty() || password.is_empty() {
        return Err(AppError::msg("Enter your Ely.by e-mail or username and password"));
    }
    let totp = checked_totp(totp)?;
    let client_token = uuid::Uuid::new_v4().to_string();
    let mut request_password = password.to_string();
    if let Some(code) = totp {
        request_password.push(':');
        request_password.push_str(code);
    }
    let response = client
        .post(AUTHENTICATE_URL)
        .json(&serde_json::json!({
            "username": username,
            "password": request_password,
            "clientToken": client_token,
            "requestUser": true
        }))
        .send()
        .await?;
    let status = response.status();
    let body: Value = response.json().await.unwrap_or_default();
    if !status.is_success() {
        return Err(service_error(status, &body));
    }
    let profile = parse_profile(&body)?;
    let returned_client_token = body["clientToken"]
        .as_str()
        .filter(|token| !token.is_empty())
        .unwrap_or(&client_token)
        .to_string();

    Ok(Account {
        id: uuid::Uuid::new_v4().to_string(),
        kind: "elyby".into(),
        name: profile.name,
        uuid: profile.uuid,
        access_token: Some(profile.access_token),
        client_token: Some(returned_client_token),
        owns_minecraft: None,
        added_at: chrono::Utc::now().to_rfc3339(),
        ..Default::default()
    })
}

pub async fn refresh(client: &reqwest::Client, account: &mut Account) -> Result<()> {
    let access_token = account
        .access_token
        .as_deref()
        .filter(|token| !token.is_empty())
        .ok_or_else(|| AppError::msg("This Ely.by account has no stored session. Sign in again."))?;
    let client_token = account
        .client_token
        .as_deref()
        .filter(|token| !token.is_empty())
        .ok_or_else(|| AppError::msg("This Ely.by account has no client token. Sign in again."))?;
    let response = client
        .post(REFRESH_URL)
        .json(&serde_json::json!({
            "accessToken": access_token,
            "clientToken": client_token,
            "requestUser": true
        }))
        .send()
        .await?;
    let status = response.status();
    let body: Value = response.json().await.unwrap_or_default();
    if !status.is_success() {
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(AppError::msg(
                "The Ely.by session has expired or is no longer valid. Sign in again.",
            ));
        }
        return Err(service_error(status, &body));
    }
    let profile = parse_profile(&body)?;
    account.access_token = Some(profile.access_token);
    account.client_token = Some(
        body["clientToken"]
            .as_str()
            .filter(|token| !token.is_empty())
            .unwrap_or(client_token)
            .to_string(),
    );
    account.name = profile.name;
    account.uuid = profile.uuid;
    account.expires_at = None;
    account.owns_minecraft = None;
    Ok(())
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub async fn ensure_authlib_injector(app: &AppHandle, client: &reqwest::Client) -> Result<PathBuf> {
    let path = paths::cache_dir(app)?.join(AUTHLIB_INJECTOR_FILE);
    if let Ok(existing) = tokio::fs::read(&path).await {
        if sha256(&existing) == AUTHLIB_INJECTOR_SHA256 {
            return Ok(path);
        }
        let _ = tokio::fs::remove_file(&path).await;
    }

    let response = client.get(AUTHLIB_INJECTOR_URL).send().await?;
    if !response.status().is_success() {
        return Err(AppError::msg(format!(
            "Could not download Authlib Injector ({})",
            response.status()
        )));
    }
    let bytes = response.bytes().await?;
    if bytes.len() > 5 * 1024 * 1024 || sha256(&bytes) != AUTHLIB_INJECTOR_SHA256 {
        return Err(AppError::msg(
            "Authlib Injector failed its SHA-256 verification and was discarded",
        ));
    }
    paths::write_atomic(&path, &bytes)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::{checked_totp, parse_profile};

    #[test]
    fn parses_elyby_profile_and_normalizes_uuid() {
        let response = serde_json::json!({
            "accessToken": "session-token",
            "selectedProfile": {
                "id": "12345678-1234-abcd-9876-1234567890ab",
                "name": "Player"
            }
        });
        let profile = parse_profile(&response).unwrap();
        assert_eq!(profile.access_token, "session-token");
        assert_eq!(profile.name, "Player");
        assert_eq!(profile.uuid, "123456781234abcd98761234567890ab");
    }

    #[test]
    fn rejects_invalid_elyby_profile_data() {
        assert!(parse_profile(&serde_json::json!({"accessToken": "token"})).is_err());
        assert!(parse_profile(&serde_json::json!({
            "accessToken": "token",
            "selectedProfile": {"id": "not-a-uuid", "name": "Player"}
        }))
        .is_err());
    }

    #[test]
    fn validates_optional_two_factor_code() {
        assert_eq!(checked_totp("").unwrap(), None);
        assert_eq!(checked_totp("123456").unwrap(), Some("123456"));
        assert!(checked_totp("12a456").is_err());
        assert!(checked_totp("12345").is_err());
    }
}
