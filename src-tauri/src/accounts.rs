//! Accounts: official Microsoft/Xbox sign-in for Minecraft Java Edition and
//! local offline profiles.
//!
//! The Microsoft flow is the standard public-client device-code flow:
//!   Microsoft OAuth -> Xbox Live -> XSTS -> Minecraft Services.
//! No password is ever seen or stored by NOCTURNE, and licensing is not
//! bypassed: an account without Minecraft ownership is reported as such.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use tauri::AppHandle;

use crate::error::{AppError, Result};
use crate::paths;

const DEVICE_CODE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const XBL_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_LOGIN_URL: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_ENTITLEMENTS_URL: &str = "https://api.minecraftservices.com/entitlements/mcstore";
const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
const SCOPE: &str = "XboxLive.signin offline_access";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Account {
    pub id: String,
    /// "microsoft" | "elyby" | "offline"
    pub kind: String,
    pub name: String,
    pub uuid: String,
    pub avatar: Option<String>,
    /// "classic" | "slim"
    pub skin_model: String,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    /// Stable Ely.by Yggdrasil client token used when refreshing its session.
    pub client_token: Option<String>,
    pub xuid: Option<String>,
    /// Unix seconds at which the Minecraft access token expires.
    pub expires_at: Option<i64>,
    pub owns_minecraft: Option<bool>,
    pub added_at: String,
    pub last_used: Option<String>,
}

impl Default for Account {
    fn default() -> Self {
        let now = chrono::Utc::now().to_rfc3339();
        Self {
            id: String::new(),
            kind: "offline".into(),
            name: String::new(),
            uuid: String::new(),
            avatar: None,
            skin_model: "classic".into(),
            access_token: None,
            refresh_token: None,
            client_token: None,
            xuid: None,
            expires_at: None,
            owns_minecraft: None,
            added_at: now,
            last_used: None,
        }
    }
}

/// What the frontend is allowed to see: everything except secrets.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub uuid: String,
    pub avatar: Option<String>,
    pub skin_model: String,
    pub owns_minecraft: Option<bool>,
    pub signed_in: bool,
    pub added_at: String,
    pub last_used: Option<String>,
}

impl Account {
    pub fn view(&self) -> AccountView {
        AccountView {
            id: self.id.clone(),
            kind: self.kind.clone(),
            name: self.name.clone(),
            uuid: self.uuid.clone(),
            avatar: self.avatar.clone(),
            skin_model: self.skin_model.clone(),
            owns_minecraft: self.owns_minecraft,
            signed_in: self.access_token.is_some(),
            added_at: self.added_at.clone(),
            last_used: self.last_used.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountStore {
    pub accounts: Vec<Account>,
    pub active: Option<String>,
}

pub fn store_path(app: &AppHandle) -> Result<PathBuf> {
    Ok(paths::app_data_dir(app)?.join("accounts.json"))
}

pub fn load(app: &AppHandle) -> AccountStore {
    let Ok(path) = store_path(app) else {
        return AccountStore::default();
    };
    if !path.exists() {
        return AccountStore::default();
    }
    // A damaged accounts.json falls back to the last good copy: losing the
    // account list would mean signing in to everything again.
    let mut store = match paths::read_json_recovering::<AccountStore>(&path) {
        Ok(store) => store,
        Err(err) => {
            eprintln!("accounts.json could not be read ({err}); keeping the file for repair");
            let _ = paths::quarantine(&path);
            AccountStore::default()
        }
    };
    // Tokens live in the Windows Credential Manager; the JSON keeps only the
    // account itself. Anything the store cannot return stays empty, which the
    // interface shows as "sign in again".
    for account in &mut store.accounts {
        for (kind, slot) in [
            ("access", &mut account.access_token),
            ("refresh", &mut account.refresh_token),
            ("client", &mut account.client_token),
        ] {
            if slot.as_deref().map(|value| value.is_empty()).unwrap_or(true) {
                *slot = crate::secrets::load(&account.id, kind);
            }
        }
    }
    store
}

pub fn save(app: &AppHandle, store: &AccountStore) -> Result<()> {
    let mut persisted = store.clone();
    for account in &mut persisted.accounts {
        for (kind, slot) in [
            ("access", &mut account.access_token),
            ("refresh", &mut account.refresh_token),
            ("client", &mut account.client_token),
        ] {
            let Some(secret) = slot.clone().filter(|value| !value.is_empty()) else {
                continue;
            };
            match crate::secrets::store(&account.id, kind, &secret) {
                // The copy in the JSON is only dropped once the token is
                // safely in the credential store.
                Ok(()) => *slot = None,
                Err(err) => eprintln!("the {kind} token stays in accounts.json: {err}"),
            }
        }
    }
    paths::write_json_with_backup(&store_path(app)?, &persisted)
}

/// Vanilla-style offline UUID: md5("OfflinePlayer:<name>") with the RFC 4122
/// version-3 bits set. This is what offline-mode servers derive themselves, so
/// a player keeps the same identity on those servers.
pub fn offline_uuid(name: &str) -> String {
    let mut hasher = md5::Md5::new();
    hasher.update(format!("OfflinePlayer:{name}").as_bytes());
    let mut digest: [u8; 16] = hasher.finalize().into();
    digest[6] = (digest[6] & 0x0f) | 0x30;
    digest[8] = (digest[8] & 0x3f) | 0x80;
    let hex: Vec<String> = digest.iter().map(|b| format!("{b:02x}")).collect();
    hex.join("")
}

pub fn validate_offline_name(name: &str) -> Result<()> {
    let trimmed = name.trim();
    if trimmed.len() < 3 || trimmed.len() > 16 {
        return Err(AppError::msg(
            "An offline player name must be 3 to 16 characters long",
        ));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(AppError::msg(
            "Use only letters, digits and underscore in a player name",
        ));
    }
    Ok(())
}

/// Avatar for offline accounts is derived from the name, like the vanilla
/// launcher does, so no external service is needed.
fn offline_avatar(name: &str) -> String {
    let palette = [
        "#6d2230", "#3f2f4a", "#2e4a44", "#4a3a23", "#2c3d55", "#513043",
    ];
    let digest = {
        let mut hasher = Sha1::new();
        hasher.update(name.as_bytes());
        hasher.finalize()
    };
    let index = (digest[0] as usize) % palette.len();
    palette[index].to_string()
}

pub fn create_offline(store: &mut AccountStore, name: &str) -> Result<Account> {
    validate_offline_name(name)?;
    let trimmed = name.trim();
    if store
        .accounts
        .iter()
        .any(|a| a.kind == "offline" && a.name.eq_ignore_ascii_case(trimmed))
    {
        return Err(AppError::msg("An offline profile with that name already exists"));
    }
    let account = Account {
        id: uuid::Uuid::new_v4().to_string(),
        kind: "offline".into(),
        name: trimmed.to_string(),
        uuid: offline_uuid(trimmed),
        avatar: Some(offline_avatar(trimmed)),
        ..Default::default()
    };
    store.accounts.push(account.clone());
    if store.active.is_none() {
        store.active = Some(account.id.clone());
    }
    Ok(account)
}

// ---------------------------------------------------------------------------
// Microsoft sign-in
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCode {
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
    pub message: String,
    /// One-time code the launcher polls the token endpoint with.
    pub device_code: String,
}

fn client_id_or_error(client_id: &Option<String>) -> Result<String> {
    match client_id.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(id) => Ok(id.to_string()),
        None => Err(AppError::msg(
            "Microsoft sign-in is not configured. Add an Azure application (public client) id in Settings -> Account, then try again.",
        )),
    }
}

pub async fn begin_login(client: &reqwest::Client, client_id: &Option<String>) -> Result<DeviceCode> {
    let client_id = client_id_or_error(client_id)?;
    let response = client
        .post(DEVICE_CODE_URL)
        .form(&[("client_id", client_id.as_str()), ("scope", SCOPE)])
        .send()
        .await?;
    let status = response.status();
    let body: serde_json::Value = response.json().await.unwrap_or_default();
    if !status.is_success() {
        let detail = body
            .get("error_description")
            .and_then(|v| v.as_str())
            .unwrap_or("no details returned");
        return Err(AppError::msg(format!(
            "Microsoft rejected the sign-in request ({status}): {detail}"
        )));
    }
    Ok(DeviceCode {
        user_code: body["user_code"].as_str().unwrap_or_default().to_string(),
        verification_uri: body["verification_uri"]
            .as_str()
            .unwrap_or("https://microsoft.com/link")
            .to_string(),
        expires_in: body["expires_in"].as_u64().unwrap_or(900),
        interval: body["interval"].as_u64().unwrap_or(5),
        message: body["message"].as_str().unwrap_or_default().to_string(),
        device_code: body["device_code"].as_str().unwrap_or_default().to_string(),
    })
}

#[derive(Debug, Clone)]
pub struct MsTokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: i64,
}

/// Polls until the user finishes signing in, the code expires, or the request
/// is cancelled (`cancel` is an atomic flag polled between attempts).
pub async fn wait_for_login(
    client: &reqwest::Client,
    client_id: &Option<String>,
    device_code: &str,
    interval: u64,
    expires_in: u64,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<MsTokens> {
    use std::sync::atomic::Ordering;
    let client_id = client_id_or_error(client_id)?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(expires_in);
    let mut wait = interval.max(1);
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(AppError::Cancelled);
        }
        if std::time::Instant::now() > deadline {
            return Err(AppError::msg("The sign-in code expired. Start again."));
        }
        tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
        let response = client
            .post(TOKEN_URL)
            .form(&[
                ("client_id", client_id.as_str()),
                (
                    "grant_type",
                    "urn:ietf:params:oauth:grant-type:device_code",
                ),
                ("device_code", device_code),
            ])
            .send()
            .await?;
        let status = response.status();
        let body: serde_json::Value = response.json().await.unwrap_or_default();
        if status.is_success() {
            return Ok(MsTokens {
                access_token: body["access_token"].as_str().unwrap_or_default().to_string(),
                refresh_token: body["refresh_token"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
                expires_at: chrono::Utc::now().timestamp()
                    + body["expires_in"].as_i64().unwrap_or(3600),
            });
        }
        match body["error"].as_str().unwrap_or_default() {
            "authorization_pending" => continue,
            "slow_down" => {
                wait += 5;
                continue;
            }
            "authorization_declined" => {
                return Err(AppError::msg("The sign-in was declined on the Microsoft page"))
            }
            "expired_token" => {
                return Err(AppError::msg("The sign-in code expired. Start again."))
            }
            other => {
                let detail = body["error_description"].as_str().unwrap_or(other);
                return Err(AppError::msg(format!("Microsoft sign-in failed: {detail}")));
            }
        }
    }
}

pub async fn refresh(
    client: &reqwest::Client,
    client_id: &Option<String>,
    refresh_token: &str,
) -> Result<MsTokens> {
    let client_id = client_id_or_error(client_id)?;
    let response = client
        .post(TOKEN_URL)
        .form(&[
            ("client_id", client_id.as_str()),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("scope", SCOPE),
        ])
        .send()
        .await?;
    let status = response.status();
    let body: serde_json::Value = response.json().await.unwrap_or_default();
    if !status.is_success() {
        // Only a rejected grant means the session is really gone; anything else
        // (a proxy, an outage) must not send the user back to the sign-in page.
        let error_code = body["error"].as_str().unwrap_or_default();
        if status == reqwest::StatusCode::BAD_REQUEST
            || status == reqwest::StatusCode::UNAUTHORIZED
        {
            if error_code == "invalid_grant" || error_code == "interaction_required" {
                return Err(AppError::msg(
                    "The Microsoft session has expired. Sign in again.",
                ));
            }
        }
        return Err(AppError::msg(format!(
            "Microsoft did not refresh the session ({status}). Check the connection and try again, or sign in again if this repeats."
        )));
    }
    Ok(MsTokens {
        access_token: body["access_token"].as_str().unwrap_or_default().to_string(),
        refresh_token: body["refresh_token"]
            .as_str()
            .unwrap_or(refresh_token)
            .to_string(),
        expires_at: chrono::Utc::now().timestamp() + body["expires_in"].as_i64().unwrap_or(3600),
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McProfile {
    pub name: String,
    pub uuid: String,
    pub access_token: String,
    pub expires_at: i64,
    pub xuid: Option<String>,
    pub skin_url: Option<String>,
    pub skin_model: String,
    /// `None` when the entitlement list could not be read: a network failure is
    /// not evidence that the account has no licence.
    pub owns_minecraft: Option<bool>,
}

/// Reads the entitlement list. Only an answer from the service counts: a
/// network error or an unreadable body returns `None` instead of "not owned".
async fn check_entitlements(client: &reqwest::Client, access_token: &str) -> Option<bool> {
    let response = client
        .get(MC_ENTITLEMENTS_URL)
        .bearer_auth(access_token)
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let value: serde_json::Value = response.json().await.ok()?;
    let items = value["items"].as_array()?;
    Some(items.iter().any(|item| {
        matches!(
            item["name"].as_str(),
            Some("game_minecraft") | Some("product_minecraft")
        )
    }))
}

fn xsts_message(code: i64) -> &'static str {
    match code {
        2148916233 => "This Microsoft account has no Xbox profile. Create one at xbox.com, then try again.",
        2148916235 => "Xbox Live is not available in the region of this account.",
        2148916236 | 2148916237 => "This account needs adult verification on the Xbox website.",
        2148916238 => "This is a child account. An adult in the Microsoft family must add it to a Microsoft family group.",
        _ => "Xbox Live authorisation was refused for this account.",
    }
}

/// Exchanges a Microsoft access token for a Minecraft Java profile.
pub async fn login_with_ms(client: &reqwest::Client, ms_access: &str) -> Result<McProfile> {
    // 1. Xbox Live
    let xbl_body = serde_json::json!({
        "Properties": {
            "AuthMethod": "RPS",
            "SiteName": "user.auth.xboxlive.com",
            "RpsTicket": format!("d={ms_access}")
        },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT"
    });
    let xbl: serde_json::Value = client
        .post(XBL_URL)
        .json(&xbl_body)
        .header("Accept", "application/json")
        .send()
        .await?
        .json()
        .await?;
    let xbl_token = xbl["Token"]
        .as_str()
        .ok_or_else(|| AppError::msg("Xbox Live did not return a token"))?
        .to_string();
    let uhs = xbl["DisplayClaims"]["xui"][0]["uhs"]
        .as_str()
        .ok_or_else(|| AppError::msg("Xbox Live did not return a user hash"))?
        .to_string();

    // 2. XSTS
    let xsts_body = serde_json::json!({
        "Properties": { "SandboxId": "RETAIL", "UserTokens": [xbl_token] },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT"
    });
    let xsts_response = client.post(XSTS_URL).json(&xsts_body).send().await?;
    let xsts_status = xsts_response.status();
    let xsts: serde_json::Value = xsts_response.json().await.unwrap_or_default();
    if !xsts_status.is_success() {
        let code = xsts["XErr"].as_i64().unwrap_or(0);
        return Err(AppError::msg(xsts_message(code)));
    }
    let xsts_token = xsts["Token"]
        .as_str()
        .ok_or_else(|| AppError::msg("XSTS did not return a token"))?;
    let xuid = xsts["DisplayClaims"]["xui"][0]["xid"]
        .as_str()
        .map(|s| s.to_string());

    // 3. Minecraft services
    let login_body = serde_json::json!({
        "identityToken": format!("XBL3.0 x={uhs};{xsts_token}")
    });
    let login_response = client.post(MC_LOGIN_URL).json(&login_body).send().await?;
    let login_status = login_response.status();
    let login: serde_json::Value = login_response.json().await.unwrap_or_default();
    if !login_status.is_success() {
        return Err(AppError::msg(format!(
            "Minecraft services refused the sign-in ({login_status}). The account may not own Minecraft Java Edition, or the sign-in has to be repeated."
        )));
    }
    let access_token = login["access_token"]
        .as_str()
        .ok_or_else(|| AppError::msg("Minecraft services did not return a token"))?
        .to_string();
    let expires_at = chrono::Utc::now().timestamp() + login["expires_in"].as_i64().unwrap_or(86400);

    // 4. Ownership. A failure here says nothing about the licence: the profile
    // request below is the authoritative answer (404 means no Minecraft).
    let owns_minecraft = check_entitlements(client, &access_token).await;

    // 5. Profile (name, uuid, skin)
    let profile_response = client
        .get(MC_PROFILE_URL)
        .bearer_auth(&access_token)
        .send()
        .await?;
    let profile_status = profile_response.status();
    let profile: serde_json::Value = profile_response.json().await.unwrap_or_default();
    if profile_status == reqwest::StatusCode::NOT_FOUND {
        return Err(AppError::msg(
            "This Microsoft account does not own Minecraft Java Edition.",
        ));
    }
    if !profile_status.is_success() {
        return Err(AppError::msg(format!(
            "Minecraft profile request failed ({profile_status})"
        )));
    }

    Ok(McProfile {
        name: profile["name"].as_str().unwrap_or_default().to_string(),
        uuid: profile["id"].as_str().unwrap_or_default().to_string(),
        access_token,
        expires_at,
        xuid,
        skin_url: profile["skins"][0]["url"].as_str().map(|s| s.to_string()),
        skin_model: profile["skins"][0]["variant"]
            .as_str()
            .unwrap_or("CLASSIC")
            .to_lowercase(),
        owns_minecraft,
    })
}

/// Makes sure the account holds a Minecraft token that is still valid.
pub async fn ensure_valid(
    client: &reqwest::Client,
    client_id: &Option<String>,
    account: &mut Account,
) -> Result<()> {
    let now = chrono::Utc::now().timestamp();
    let still_valid = account
        .access_token
        .as_ref()
        .map(|t| !t.is_empty())
        .unwrap_or(false)
        && account
            .expires_at
            .map(|expiry| expiry - 120 > now)
            .unwrap_or(false);
    if still_valid {
        return Ok(());
    }
    let refresh_token = account
        .refresh_token
        .clone()
        .filter(|t| !t.is_empty())
        .ok_or_else(|| AppError::msg("This account has no stored session. Sign in again."))?;
    let tokens = match refresh(client, client_id, &refresh_token).await {
        Ok(tokens) => tokens,
        Err(err) => {
            // A connection problem is not proof that the session expired: keep
            // using the token we already have instead of forcing a new sign-in.
            if matches!(&err, AppError::Http(_)) {
                let usable = account
                    .access_token
                    .as_deref()
                    .map(|token| !token.is_empty())
                    .unwrap_or(false);
                if usable {
                    return Ok(());
                }
                return Err(AppError::msg(
                    "Microsoft could not be reached and this account has no usable session. Check the connection and try again.",
                ));
            }
            return Err(err);
        }
    };
    let profile = login_with_ms(client, &tokens.access_token).await?;
    account.access_token = Some(profile.access_token);
    account.refresh_token = Some(tokens.refresh_token);
    account.expires_at = Some(profile.expires_at);
    account.name = profile.name;
    account.uuid = profile.uuid;
    account.xuid = profile.xuid;
    account.owns_minecraft = profile.owns_minecraft;
    account.skin_model = profile.skin_model;
    Ok(())
}
