//! The complete typed command surface exposed to the React frontend.
//! Everything here is real: each command performs the work it describes or
//! returns an error explaining why it could not.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::accounts::{self, Account, AccountView};
use crate::backup;
use crate::diagnostics::{self, Diagnosis};
use crate::error::{AppError, Result};
use crate::java::{self, JavaInfo};
use crate::logs::{self, LogFile};
use crate::mc::install::{self, InstallResult, InstalledVersion, VerifyReport};
use crate::mc::loaders::{self, LoaderVersion};
use crate::mc::manifest::{self, VersionManifest};
use crate::mc::launch;
use crate::modrinth::{
    self, InstalledFromModrinth, InstalledModrinthPack, ModrinthPackDetails, ModrinthVersion,
    SearchResponse,
};
use crate::mods::{self, ContentKindResult};
use crate::paths;
use crate::profiles::{self, Profile, ProfileStore};
use crate::progress::TaskRegistry;
use crate::settings::{Background, Settings};
use crate::skins::{self, SkinInfo};
use crate::state::{lock, AppState};
use crate::system::{self, SystemInfo};
use crate::updater::{self, UpdateStatus};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathsView {
    pub app_data: String,
    pub minecraft: String,
    pub profiles: String,
    pub logs: String,
    pub backups: String,
    pub skins: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameStatus {
    pub running: bool,
    pub session: Option<crate::state::GameSession>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub settings: Settings,
    pub profiles: ProfileStore,
    pub accounts: Vec<AccountView>,
    pub active_account: Option<String>,
    pub system: SystemInfo,
    pub paths: PathsView,
    pub live_log: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateProfileInput {
    pub name: String,
    pub mc_version: String,
    pub loader: String,
    pub loader_version: Option<String>,
    pub icon: Option<String>,
    pub isolated: Option<bool>,
}

fn string_of(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

fn view_paths(app: &AppHandle, settings: &Settings) -> PathsView {
    PathsView {
        app_data: paths::app_data_dir(app).map(|p| string_of(&p)).unwrap_or_default(),
        minecraft: paths::minecraft_root(app, settings).map(|p| string_of(&p)).unwrap_or_default(),
        profiles: profiles::store_path(app).map(|p| string_of(&p)).unwrap_or_default(),
        logs: paths::logs_dir(app).map(|p| string_of(&p)).unwrap_or_default(),
        backups: paths::backups_dir(app, settings).map(|p| string_of(&p)).unwrap_or_default(),
        skins: paths::skins_dir(app).map(|p| string_of(&p)).unwrap_or_default(),
    }
}

#[tauri::command]
pub async fn bootstrap(app: AppHandle, state: State<'_, AppState>) -> Result<Bootstrap> {
    let settings = state.settings_snapshot();

    // First run: create a sensible profile using the newest release.
    let empty = lock(&state.profiles).profiles.is_empty();
    if empty {
        let client = state.http.clone();
        let latest = manifest::fetch(&app, &client).await.ok();
        if let Some(latest) = latest {
            let mut store = lock(&state.profiles);
            if store.profiles.is_empty() {
                let profile = Profile {
                    id: profiles::new_id(),
                    name: "Nocturne".into(),
                    icon: "moon".into(),
                    mc_version: latest.latest.release.clone(),
                    loader: "vanilla".into(),
                    isolated: true,
                    created_at: chrono::Utc::now().to_rfc3339(),
                    ..Default::default()
                };
                store.active = Some(profile.id.clone());
                store.profiles.push(profile);
                drop(store);
                let _ = state.save_profiles(&app);
            }
        }
    }

    let profiles = lock(&state.profiles).clone();
    let accounts_store = lock(&state.accounts).clone();

    Ok(Bootstrap {
        settings: settings.clone(),
        profiles,
        accounts: accounts_store.accounts.iter().map(|a| a.view()).collect(),
        active_account: accounts_store.active,
        system: system::info(),
        paths: view_paths(&app, &settings),
        live_log: state.logs.snapshot(),
    })
}

#[tauri::command]
pub fn system_info() -> SystemInfo {
    system::info()
}

#[tauri::command]
pub fn get_paths(app: AppHandle, state: State<'_, AppState>) -> PathsView {
    view_paths(&app, &state.settings_snapshot())
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings_snapshot()
}

#[tauri::command]
pub fn update_settings(app: AppHandle, state: State<'_, AppState>, settings: Settings) -> Result<Settings> {
    {
        let mut current = lock(&state.settings);
        *current = settings;
        current.clamp();
    }
    state.save_settings(&app)?;
    Ok(state.settings_snapshot())
}

#[tauri::command]
pub fn reset_settings(app: AppHandle, state: State<'_, AppState>) -> Result<Settings> {
    {
        let mut current = lock(&state.settings);
        *current = Settings::default();
    }
    state.save_settings(&app)?;
    Ok(state.settings_snapshot())
}

// ---------------------------------------------------------------------------
// Profiles
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn list_profiles(state: State<'_, AppState>) -> ProfileStore {
    lock(&state.profiles).clone()
}

#[tauri::command]
pub fn create_profile(app: AppHandle, state: State<'_, AppState>, input: CreateProfileInput) -> Result<Profile> {
    let profile = Profile {
        id: profiles::new_id(),
        name: input.name.trim().to_string(),
        icon: input.icon.unwrap_or_else(|| "moon".into()),
        mc_version: input.mc_version,
        loader: input.loader,
        loader_version: input.loader_version,
        isolated: input.isolated.unwrap_or(true),
        created_at: chrono::Utc::now().to_rfc3339(),
        ..Default::default()
    };
    profiles::validate(&profile)?;
    {
        let mut store = lock(&state.profiles);
        store.profiles.push(profile.clone());
        if store.active.is_none() {
            store.active = Some(profile.id.clone());
        }
    }
    state.save_profiles(&app)?;
    Ok(profile)
}

#[tauri::command]
pub fn update_profile(app: AppHandle, state: State<'_, AppState>, profile: Profile) -> Result<Profile> {
    profiles::validate(&profile)?;
    {
        let mut store = lock(&state.profiles);
        let Some(existing) = store.profiles.iter_mut().find(|p| p.id == profile.id) else {
            return Err(AppError::msg("That profile no longer exists"));
        };
        *existing = profile.clone();
    }
    state.save_profiles(&app)?;
    Ok(profile)
}

#[tauri::command]
pub async fn delete_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    delete_files: bool,
) -> Result<()> {
    let removed = {
        let mut store = lock(&state.profiles);
        let index = store
            .profiles
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| AppError::msg("That profile no longer exists"))?;
        let profile = store.profiles.remove(index);
        if store.active.as_deref() == Some(id.as_str()) {
            store.active = store.profiles.first().map(|p| p.id.clone());
        }
        profile
    };
    state.save_profiles(&app)?;

    if delete_files && removed.isolated {
        let root = paths::profiles_dir(&app)?;
        let dir = root.join(paths::sanitize_segment(&removed.id));
        if dir.exists() {
            let target = paths::ensure_within(&root, &dir)?;
            // A game folder can hold tens of thousands of files; it is removed
            // on a blocking thread so the window stays responsive.
            tokio::task::spawn_blocking(move || -> Result<()> {
                std::fs::remove_dir_all(target)?;
                Ok(())
            })
            .await
            .map_err(|e| AppError::msg(format!("Removing the profile folder failed: {e}")))??;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn clone_profile(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<Profile> {
    let source = {
        let store = lock(&state.profiles);
        store
            .profiles
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .ok_or_else(|| AppError::msg("That profile no longer exists"))?
    };
    let mut copy = source.clone();
    copy.id = profiles::new_id();
    copy.name = format!("{} copy", source.name);
    copy.created_at = chrono::Utc::now().to_rfc3339();
    copy.last_played = None;

    // Copy the isolated game directory so mods and configs come along.
    if source.isolated {
        let source_dir = paths::profiles_dir(&app)?.join(paths::sanitize_segment(&source.id));
        let target_dir = paths::profiles_dir(&app)?.join(paths::sanitize_segment(&copy.id));
        if source_dir.exists() {
            tokio::task::spawn_blocking(move || copy_tree_guarded(&source_dir, &target_dir))
                .await
                .map_err(|e| AppError::msg(format!("Copying the profile failed: {e}")))??;
        }
    }

    {
        let mut store = lock(&state.profiles);
        store.profiles.push(copy.clone());
    }
    state.save_profiles(&app)?;
    Ok(copy)
}

struct CopyBudget {
    files_left: u32,
    bytes_left: u64,
}

/// Copies a profile folder with hard limits, and removes the partial copy when
/// a limit is hit: a half-copied profile must never appear in the list.
fn copy_tree_guarded(source: &Path, target: &Path) -> Result<()> {
    let mut budget = CopyBudget {
        files_left: 200_000,
        bytes_left: 8 * 1024 * 1024 * 1024,
    };
    let result = copy_tree(source, target, &mut budget);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(target);
    }
    result
}

fn copy_tree(source: &Path, target: &Path, budget: &mut CopyBudget) -> Result<()> {
    if budget.files_left == 0 {
        return Err(AppError::msg(
            "This profile holds more than 200000 files, which is too many to copy. Remove game caches or copy the folder by hand.",
        ));
    }
    paths::ensure_dir(target)?;
    for entry in std::fs::read_dir(source)?.flatten() {
        let from = entry.path();
        let Some(name) = from.file_name() else { continue };
        // Screenshots are never needed for a working copy of a profile.
        if name.to_string_lossy().eq_ignore_ascii_case("screenshots") {
            continue;
        }
        let to = target.join(name);
        let Ok(meta) = entry.metadata() else { continue };
        budget.files_left = budget.files_left.saturating_sub(1);
        if meta.is_dir() {
            copy_tree(&from, &to, budget)?;
        } else if meta.is_file() {
            if meta.len() > budget.bytes_left {
                return Err(AppError::msg(
                    "This profile is larger than 8 GB, which is too much to copy at once.",
                ));
            }
            budget.bytes_left -= meta.len();
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

#[tauri::command]
pub fn set_active_profile(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<()> {
    {
        let mut store = lock(&state.profiles);
        if !store.profiles.iter().any(|p| p.id == id) {
            return Err(AppError::msg("That profile no longer exists"));
        }
        store.active = Some(id);
    }
    state.save_profiles(&app)
}

// ---------------------------------------------------------------------------
// Accounts
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn list_accounts(state: State<'_, AppState>) -> (Vec<AccountView>, Option<String>) {
    let store = lock(&state.accounts);
    (
        store.accounts.iter().map(|a| a.view()).collect(),
        store.active.clone(),
    )
}

#[tauri::command]
pub fn add_offline_account(app: AppHandle, state: State<'_, AppState>, name: String) -> Result<AccountView> {
    let account = {
        let mut store = lock(&state.accounts);
        accounts::create_offline(&mut store, &name)?
    };
    state.save_accounts(&app)?;
    Ok(account.view())
}

#[tauri::command]
pub async fn add_elyby_account(
    app: AppHandle,
    state: State<'_, AppState>,
    username: String,
    password: String,
    totp: String,
) -> Result<AccountView> {
    let account = crate::elyby::login(&state.http, &username, &password, &totp).await?;
    {
        let mut store = lock(&state.accounts);
        store.accounts.retain(|existing| {
            !(existing.kind == "elyby" && existing.uuid.eq_ignore_ascii_case(&account.uuid))
        });
        store.active = Some(account.id.clone());
        store.accounts.push(account.clone());
    }
    state.save_accounts(&app)?;
    Ok(account.view())
}

#[tauri::command]
pub fn delete_account(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<()> {
    {
        let mut store = lock(&state.accounts);
        store.accounts.retain(|a| a.id != id);
        if store.active.as_deref() == Some(id.as_str()) {
            store.active = store.accounts.first().map(|a| a.id.clone());
        }
    }
    state.save_accounts(&app)?;
    // The stored tokens are useless without the account, so they go with it.
    crate::secrets::delete_account(&id);
    let skin = paths::skins_dir(&app)?.join(format!("{}.png", paths::sanitize_segment(&id)));
    let _ = std::fs::remove_file(skin);
    Ok(())
}

#[tauri::command]
pub fn set_active_account(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<()> {
    {
        let mut store = lock(&state.accounts);
        if !store.accounts.iter().any(|a| a.id == id) {
            return Err(AppError::msg("That account no longer exists"));
        }
        store.active = Some(id);
    }
    state.save_accounts(&app)
}

#[tauri::command]
pub async fn begin_microsoft_login(
    state: State<'_, AppState>,
) -> Result<accounts::DeviceCode> {
    let settings = state.settings_snapshot();
    accounts::begin_login(&state.http, &settings.ms_client_id).await
}

#[tauri::command]
pub async fn complete_microsoft_login(
    app: AppHandle,
    state: State<'_, AppState>,
    device_code: String,
    interval: u64,
    expires_in: u64,
) -> Result<AccountView> {
    let settings = state.settings_snapshot();
    let task_id = format!("login-{}", uuid::Uuid::new_v4());
    let cancel = state.tasks.register(&task_id);
    let tokens = accounts::wait_for_login(
        &state.http,
        &settings.ms_client_id,
        &device_code,
        interval,
        expires_in,
        cancel,
    )
    .await?;
    state.tasks.finish(&task_id);

    let profile = accounts::login_with_ms(&state.http, &tokens.access_token).await?;
    // `None` means the entitlement list could not be read; that is not the same
    // as "does not own Minecraft", so it does not block the account.
    if profile.owns_minecraft == Some(false) {
        return Err(AppError::msg(
            "This Microsoft account does not own Minecraft Java Edition, so it cannot be used to play online.",
        ));
    }

    let account = Account {
        id: uuid::Uuid::new_v4().to_string(),
        kind: "microsoft".into(),
        name: profile.name.clone(),
        uuid: profile.uuid.clone(),
        access_token: Some(profile.access_token),
        refresh_token: Some(tokens.refresh_token),
        xuid: profile.xuid,
        expires_at: Some(profile.expires_at),
        owns_minecraft: profile.owns_minecraft,
        skin_model: if profile.skin_model.is_empty() {
            "classic".into()
        } else {
            profile.skin_model.clone()
        },
        added_at: chrono::Utc::now().to_rfc3339(),
        ..Default::default()
    };

    if let Some(url) = &profile.skin_url {
        let _ = skins::store_downloaded(&app, &account, &state.http, url).await;
    }

    {
        let mut store = lock(&state.accounts);
        store.accounts.retain(|existing| {
            !(existing.kind == "microsoft" && existing.uuid.eq_ignore_ascii_case(&account.uuid))
        });
        store.active = Some(account.id.clone());
        store.accounts.push(account.clone());
    }
    state.save_accounts(&app)?;
    Ok(account.view())
}

#[tauri::command]
pub async fn refresh_account(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<AccountView> {
    let settings = state.settings_snapshot();
    let mut account = {
        let store = lock(&state.accounts);
        store
            .accounts
            .iter()
            .find(|a| a.id == id)
            .cloned()
            .ok_or_else(|| AppError::msg("That account no longer exists"))?
    };
    if account.kind == "elyby" {
        crate::elyby::refresh(&state.http, &mut account).await?;
    } else {
        accounts::ensure_valid(&state.http, &settings.ms_client_id, &mut account).await?;
    }
    {
        let mut store = lock(&state.accounts);
        if let Some(existing) = store.accounts.iter_mut().find(|a| a.id == account.id) {
            *existing = account.clone();
        }
    }
    state.save_accounts(&app)?;
    Ok(account.view())
}

// ---------------------------------------------------------------------------
// Minecraft versions
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn version_manifest(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<VersionManifest> {
    manifest::fetch(&app, &state.http).await
}

#[tauri::command]
pub async fn installed_versions(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<InstalledVersion>> {
    let settings = state.settings_snapshot();
    let mc_root = paths::minecraft_root(&app, &settings)?;
    // Reading hundreds of version folders and their sizes takes long enough to
    // notice, so it runs off the command thread.
    tokio::task::spawn_blocking(move || install::installed_versions(&mc_root))
        .await
        .map_err(|e| AppError::msg(format!("Reading the installed versions failed: {e}")))
}

#[tauri::command]
pub async fn loader_versions(
    state: State<'_, AppState>,
    loader: String,
    mc_version: String,
) -> Result<Vec<LoaderVersion>> {
    loaders::loader_versions(&state.http, &loader, &mc_version).await
}

#[tauri::command]
pub async fn install_game(
    app: AppHandle,
    state: State<'_, AppState>,
    version_id: String,
    loader: String,
    loader_version: Option<String>,
    profile_id: Option<String>,
) -> Result<InstallResult> {
    let settings = state.settings_snapshot();
    let task_id = format!("install-{version_id}");
    let cancel = state.tasks.register(&task_id);

    // A backup before a large change, when one is configured.
    if settings.backups.enabled {
        if let Some(profile) = profile_id
            .as_deref()
            .and_then(|id| lock(&state.profiles).profiles.iter().find(|p| p.id == id).cloned())
        {
            if let Ok(game_dir) = profiles::game_dir(&app, &settings, &profile) {
                if game_dir.exists() {
                    let _ = backup::create(&app, &settings, &profile, &game_dir).await;
                }
            }
        }
    }

    let result = async {
        let target_version = if loader == "vanilla" {
            version_id.clone()
        } else {
            let loader_version = loader_version.clone().ok_or_else(|| {
                AppError::msg("Choose a loader version before installing")
            })?;
            let required = java::required_major_for(&app, &settings, &state.http, &version_id).await;
            let detected = java::detect(&app, &settings, None).await;
            let java_path = detected
                .iter()
                .find(|info| info.major == required || (required >= 16 && info.major > required))
                .map(|info| PathBuf::from(&info.path))
                .ok_or_else(|| {
                    AppError::msg(format!(
                        "Installing this loader needs Java {required}. Install a matching runtime in Settings -> Java first."
                    ))
                })?;
            loaders::install_loader(
                &app,
                &settings,
                &state.http,
                &java_path,
                &loader,
                &version_id,
                &loader_version,
            )
            .await?
        };

        install::install_version(
            &app,
            &settings,
            &state.http,
            &task_id,
            &target_version,
            cancel.clone(),
        )
        .await
    }
    .await;

    state.tasks.finish(&task_id);
    let result = result?;

    // Point the profile at what actually got installed.
    if let Some(profile_id) = profile_id {
        let mut store = lock(&state.profiles);
        if let Some(profile) = store.profiles.iter_mut().find(|p| p.id == profile_id) {
            profile.installed_version = Some(result.version_id.clone());
        }
        drop(store);
        let _ = state.save_profiles(&app);
    }

    Ok(result)
}

#[tauri::command]
pub async fn verify_game(
    app: AppHandle,
    state: State<'_, AppState>,
    version_id: String,
) -> Result<VerifyReport> {
    let settings = state.settings_snapshot();
    install::verify_version(&app, &settings, &state.http, "verify", &version_id).await
}

#[tauri::command]
pub async fn repair_game(
    app: AppHandle,
    state: State<'_, AppState>,
    version_id: String,
) -> Result<InstallResult> {
    let settings = state.settings_snapshot();
    let report = install::verify_version(&app, &settings, &state.http, "verify", &version_id).await?;
    for broken in &report.broken {
        let _ = std::fs::remove_file(broken);
    }
    let task_id = format!("repair-{version_id}");
    let cancel = state.tasks.register(&task_id);
    let result = install::install_version(
        &app,
        &settings,
        &state.http,
        &task_id,
        &version_id,
        cancel,
    )
    .await;
    state.tasks.finish(&task_id);
    result
}

#[tauri::command]
pub async fn delete_version(
    app: AppHandle,
    state: State<'_, AppState>,
    version_id: String,
) -> Result<()> {
    let settings = state.settings_snapshot();
    let mc_root = paths::minecraft_root(&app, &settings)?;
    let dir = install::version_dir(&mc_root, &version_id);
    let target = paths::ensure_within(&mc_root.join("versions"), &dir)?;
    tokio::task::spawn_blocking(move || -> Result<()> {
        if target.exists() {
            std::fs::remove_dir_all(target)?;
        }
        Ok(())
    })
    .await
    .map_err(|e| AppError::msg(format!("Removing the version failed: {e}")))?
}

#[tauri::command]
pub async fn launch_game(
    app: AppHandle,
    state: State<'_, AppState>,
    profile_id: Option<String>,
    server_address: Option<String>,
) -> Result<u32> {
    launch::launch(
        &app,
        &state,
        profile_id.as_deref(),
        server_address.as_deref(),
    )
    .await
}

#[tauri::command]
pub async fn launch_quick(
    app: AppHandle,
    state: State<'_, AppState>,
    version_id: String,
    account_id: Option<String>,
) -> Result<u32> {
    launch::launch_quick(&app, &state, &version_id, account_id.as_deref()).await
}

#[tauri::command]
pub async fn stop_game(state: State<'_, AppState>) -> Result<()> {
    let mut guard = state.child.lock().await;
    if let Some(child) = guard.as_mut() {
        child.kill().await?;
    }
    *guard = None;
    *lock(&state.session) = None;
    Ok(())
}

#[tauri::command]
pub async fn game_status(state: State<'_, AppState>) -> Result<GameStatus> {
    let running = state.child.lock().await.is_some();
    let session = lock(&state.session).clone();
    Ok(GameStatus { running, session })
}

#[tauri::command]
pub fn cancel_task(state: State<'_, AppState>, task_id: String) {
    state.tasks.cancel(&task_id);
}

// ---------------------------------------------------------------------------
// Java
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn detect_java(app: AppHandle, state: State<'_, AppState>) -> Result<Vec<JavaInfo>> {
    let settings = state.settings_snapshot();
    Ok(java::detect(&app, &settings, None).await)
}

#[tauri::command]
pub async fn probe_java(path: String) -> Result<JavaInfo> {
    java::probe(Path::new(&path)).await
}

#[tauri::command]
pub async fn install_java(
    app: AppHandle,
    state: State<'_, AppState>,
    major: u32,
) -> Result<JavaInfo> {
    let settings = state.settings_snapshot();
    let task_id = format!("java-{major}");
    let cancel = state.tasks.register(&task_id);
    let path = java::install_runtime(
        &app,
        &settings,
        &state.http,
        &task_id,
        major,
        cancel,
    )
    .await;
    state.tasks.finish(&task_id);
    java::probe(&path?).await
}

#[tauri::command]
pub async fn java_requirement(
    app: AppHandle,
    state: State<'_, AppState>,
    mc_version: String,
) -> Result<u32> {
    let settings = state.settings_snapshot();
    Ok(java::required_major_for(&app, &settings, &state.http, &mc_version).await)
}

// ---------------------------------------------------------------------------
// Content (mods, resource packs, shaders)
// ---------------------------------------------------------------------------

fn profile_by_id(state: &AppState, profile_id: &str) -> Result<Profile> {
    let store = lock(&state.profiles);
    store
        .profiles
        .iter()
        .find(|p| p.id == profile_id)
        .cloned()
        .ok_or_else(|| AppError::msg("That profile no longer exists"))
}

fn content_dir(app: &AppHandle, settings: &Settings, profile: &Profile, kind: &str) -> Result<PathBuf> {
    let game_dir = profiles::game_dir(app, settings, profile)?;
    let dir = match kind {
        "mods" => mods::mods_dir(&game_dir),
        "resourcepacks" => mods::resourcepacks_dir(&game_dir),
        "shaderpacks" => mods::shaderpacks_dir(&game_dir),
        _ => return Err(AppError::msg("Unknown content kind")),
    };
    Ok(dir)
}

#[tauri::command]
pub async fn scan_content(
    app: AppHandle,
    state: State<'_, AppState>,
    profile_id: String,
    kind: String,
) -> Result<ContentKindResult> {
    let settings = state.settings_snapshot();
    let profile = profile_by_id(&state, &profile_id)?;
    let game_dir = profiles::game_dir(&app, &settings, &profile)?;
    // Reading mod metadata means opening every jar, which is slow enough to be
    // kept off the command thread.
    tokio::task::spawn_blocking(move || mods::scan_kind(&game_dir, &kind))
        .await
        .map_err(|e| AppError::msg(format!("Scanning the content folder failed: {e}")))
}

#[tauri::command]
pub fn set_content_enabled(
    app: AppHandle,
    state: State<'_, AppState>,
    profile_id: String,
    kind: String,
    file_name: String,
    enabled: bool,
) -> Result<()> {
    let settings = state.settings_snapshot();
    let profile = profile_by_id(&state, &profile_id)?;
    let dir = content_dir(&app, &settings, &profile, &kind)?;
    mods::set_enabled(&dir, &file_name, enabled)
}

#[tauri::command]
pub fn delete_content(
    app: AppHandle,
    state: State<'_, AppState>,
    profile_id: String,
    kind: String,
    file_name: String,
) -> Result<()> {
    let settings = state.settings_snapshot();
    let profile = profile_by_id(&state, &profile_id)?;
    let dir = content_dir(&app, &settings, &profile, &kind)?;
    mods::remove(&dir, &file_name)
}

#[tauri::command]
pub async fn import_content(
    app: AppHandle,
    state: State<'_, AppState>,
    profile_id: String,
    kind: String,
    sources: Vec<String>,
) -> Result<Vec<String>> {
    let settings = state.settings_snapshot();
    let profile = profile_by_id(&state, &profile_id)?;
    if kind == "mods" && profile.loader == "vanilla" {
        return Err(AppError::msg(
            "Mods need a mod loader. Create a Fabric, Quilt, Forge or NeoForge profile first.",
        ));
    }
    let dir = content_dir(&app, &settings, &profile, &kind)?;
    tokio::task::spawn_blocking(move || mods::import_files(&dir, &sources))
        .await
        .map_err(|e| AppError::msg(format!("Copying the content files failed: {e}")))?
}

// ---------------------------------------------------------------------------
// Modrinth
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn modrinth_search(
    state: State<'_, AppState>,
    query: String,
    project_type: String,
    mc_version: Option<String>,
    loader: Option<String>,
    category: Option<String>,
    limit: Option<u64>,
    offset: Option<u64>,
) -> Result<SearchResponse> {
    modrinth::search(
        &state.http,
        &project_type,
        &query,
        mc_version.as_deref(),
        loader.as_deref(),
        category.as_deref(),
        limit.unwrap_or(20),
        offset.unwrap_or(0),
    )
    .await
}

#[tauri::command]
pub async fn modrinth_versions(
    state: State<'_, AppState>,
    project_id: String,
    mc_version: Option<String>,
    loader: Option<String>,
) -> Result<Vec<ModrinthVersion>> {
    modrinth::versions(
        &state.http,
        &project_id,
        mc_version.as_deref(),
        loader.as_deref(),
    )
    .await
}

#[tauri::command]
pub async fn modrinth_install(
    app: AppHandle,
    state: State<'_, AppState>,
    profile_id: String,
    project_id: String,
    kind: String,
) -> Result<InstalledFromModrinth> {
    let settings = state.settings_snapshot();
    let profile = profile_by_id(&state, &profile_id)?;
    if kind == "mods" && profile.loader == "vanilla" {
        return Err(AppError::msg(
            "Mods need a mod loader. Create a Fabric, Quilt, Forge or NeoForge profile first.",
        ));
    }
    let target = content_dir(&app, &settings, &profile, &kind)?;
    paths::ensure_dir(&target)?;
    let task_id = format!("modrinth-{project_id}");
    modrinth::install(modrinth::InstallRequest {
        app: &app,
        settings: &settings,
        client: &state.http,
        project_id: &project_id,
        mc_version: Some(profile.mc_version.as_str()),
        loader: Some(profile.loader.as_str()),
        target,
        task_id: &task_id,
    })
    .await
}

#[tauri::command]
pub async fn modrinth_pack_details(
    state: State<'_, AppState>,
    project_id: String,
    mc_version: String,
    loader: Option<String>,
) -> Result<ModrinthPackDetails> {
    modrinth::pack_details(
        &state.http,
        &project_id,
        &mc_version,
        loader.as_deref(),
    )
    .await
}

#[tauri::command]
pub async fn modrinth_install_pack(
    app: AppHandle,
    state: State<'_, AppState>,
    profile_id: String,
    project_id: String,
    version_id: String,
) -> Result<InstalledModrinthPack> {
    let settings = state.settings_snapshot();
    let profile = profile_by_id(&state, &profile_id)?;
    if !profile.isolated {
        return Err(AppError::msg(
            "Modpacks can only be installed into a separate profile",
        ));
    }
    if profile.installed_version.is_none() {
        return Err(AppError::msg(
            "Install the profile's Minecraft version before adding a modpack",
        ));
    }
    let target = profiles::game_dir(&app, &settings, &profile)?;
    paths::ensure_dir(&target)?;
    let task_id = format!("modpack-{profile_id}");
    let cancel = state.tasks.register(&task_id);
    let result = modrinth::install_pack(modrinth::PackInstallRequest {
        app: &app,
        settings: &settings,
        client: &state.http,
        project_id: &project_id,
        version_id: &version_id,
        mc_version: &profile.mc_version,
        loader: &profile.loader,
        loader_version: profile.loader_version.as_deref(),
        target,
        task_id: &task_id,
        cancel,
    })
    .await;
    state.tasks.finish(&task_id);
    result
}

// ---------------------------------------------------------------------------
// Backups
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn list_backups(app: AppHandle, state: State<'_, AppState>) -> Vec<backup::BackupEntry> {
    backup::list(&app, &state.settings_snapshot())
}

#[tauri::command]
pub async fn create_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    profile_id: String,
) -> Result<backup::BackupEntry> {
    let settings = state.settings_snapshot();
    let profile = profile_by_id(&state, &profile_id)?;
    let game_dir = profiles::game_dir(&app, &settings, &profile)?;
    backup::create(&app, &settings, &profile, &game_dir).await
}

#[tauri::command]
pub async fn restore_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    file_name: String,
    profile_id: String,
    overwrite: Option<bool>,
) -> Result<u32> {
    let settings = state.settings_snapshot();
    let profile = profile_by_id(&state, &profile_id)?;
    let game_dir = profiles::game_dir(&app, &settings, &profile)?;
    backup::restore(
        &app,
        &settings,
        &file_name,
        &game_dir,
        overwrite.unwrap_or(false),
    )
    .await
}

#[tauri::command]
pub fn delete_backup(app: AppHandle, state: State<'_, AppState>, file_name: String) -> Result<()> {
    backup::delete(&app, &state.settings_snapshot(), &file_name)
}

// ---------------------------------------------------------------------------
// Logs and diagnostics
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn list_logs(app: AppHandle) -> Result<Vec<LogFile>> {
    logs::list(&app)
}

#[tauri::command]
pub fn read_log(app: AppHandle, name: String) -> Result<String> {
    logs::read(&app, &name)
}

#[tauri::command]
pub fn live_log(state: State<'_, AppState>) -> Vec<String> {
    state.logs.snapshot()
}

#[tauri::command]
pub fn clear_live_log(state: State<'_, AppState>) {
    state.logs.clear();
}

#[tauri::command]
pub fn export_log(app: AppHandle, name: String, contents: String) -> Result<String> {
    let path = logs::save(&app, &name, &contents)?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn analyze_text(text: String) -> Vec<Diagnosis> {
    diagnostics::analyze(&text)
}

// ---------------------------------------------------------------------------
// Backgrounds and skins
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn import_background(
    app: AppHandle,
    state: State<'_, AppState>,
    source: String,
) -> Result<Background> {
    let path = PathBuf::from(&source);
    if !path.is_file() {
        return Err(AppError::msg("That file does not exist"));
    }
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let kind = match extension.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "avif" | "bmp" => "image",
        "gif" => "gif",
        _ => {
            return Err(AppError::msg(
                "Use PNG, JPEG, WebP or GIF for a background",
            ))
        }
    };
    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    if size > 40 * 1024 * 1024 {
        return Err(AppError::msg(
            "That image is larger than 40 MB, which would cost too much memory",
        ));
    }
    let file_name = format!(
        "background-{}.{}",
        uuid::Uuid::new_v4(),
        if extension.is_empty() { "png" } else { &extension }
    );
    let dir = paths::backgrounds_dir(&app)?;
    let target = paths::ensure_within(&dir, Path::new(&file_name))?;
    std::fs::copy(&path, &target)?;

    let mut background = {
        let mut settings = lock(&state.settings);
        // Remove the previous imported file so the folder does not grow.
        if let Some(previous) = settings.appearance.background.path.clone() {
            if previous != target.to_string_lossy() {
                let _ = std::fs::remove_file(&previous);
            }
        }
        settings.appearance.background.kind = kind.to_string();
        settings.appearance.background.path = Some(target.to_string_lossy().to_string());
        settings.appearance.background.clone()
    };

    if kind == "gif" {
        background.scale = 1.0;
    }
    {
        let mut settings = lock(&state.settings);
        settings.appearance.background = background.clone();
    }
    state.save_settings(&app)?;
    Ok(background)
}

#[tauri::command]
pub fn reset_background(app: AppHandle, state: State<'_, AppState>) -> Result<Background> {
    {
        let mut settings = lock(&state.settings);
        if let Some(previous) = settings.appearance.background.path.clone() {
            let _ = std::fs::remove_file(previous);
        }
        settings.appearance.background = Background::default();
    }
    state.save_settings(&app)?;
    Ok(Background::default())
}

#[tauri::command]
pub fn get_skin(app: AppHandle, state: State<'_, AppState>, account_id: String) -> Option<SkinInfo> {
    let account = state
        .active_account(Some(account_id.as_str()))
        .or_else(|| state.active_account(None))?;
    skins::current(&app, &account)
}

#[tauri::command]
pub fn import_skin(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    source: String,
) -> Result<SkinInfo> {
    let account = {
        let store = lock(&state.accounts);
        store
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .cloned()
            .ok_or_else(|| AppError::msg("That account no longer exists"))?
    };
    skins::import(&app, &account, &source)
}

#[tauri::command]
pub async fn apply_skin(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    model: String,
) -> Result<SkinInfo> {
    let settings = state.settings_snapshot();
    let mut account = {
        let store = lock(&state.accounts);
        store
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .cloned()
            .ok_or_else(|| AppError::msg("That account no longer exists"))?
    };
    account.skin_model = if model == "slim" { "slim" } else { "classic" }.to_string();

    let path = skins::skin_path(&app, &account.id)?;
    if !path.exists() {
        return Err(AppError::msg("Choose a skin file first"));
    }

    if account.kind == "microsoft" {
        accounts::ensure_valid(&state.http, &settings.ms_client_id, &mut account).await?;
        skins::upload(&state.http, &account, &path, &account.skin_model).await?;
    }

    {
        let mut store = lock(&state.accounts);
        if let Some(existing) = store.accounts.iter_mut().find(|a| a.id == account.id) {
            existing.skin_model = account.skin_model.clone();
            existing.access_token = account.access_token.clone();
            existing.refresh_token = account.refresh_token.clone();
            existing.expires_at = account.expires_at;
        }
    }
    state.save_accounts(&app)?;
    skins::current(&app, &account)
        .ok_or_else(|| AppError::msg("The skin could not be read back"))
}

#[tauri::command]
pub async fn sync_official_skin(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
) -> Result<Option<SkinInfo>> {
    let settings = state.settings_snapshot();
    let mut account = {
        let store = lock(&state.accounts);
        store
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .cloned()
            .ok_or_else(|| AppError::msg("That account no longer exists"))?
    };
    if account.kind != "microsoft" {
        return Ok(skins::current(&app, &account));
    }
    accounts::ensure_valid(&state.http, &settings.ms_client_id, &mut account).await?;
    let profile = accounts::login_with_ms(&state.http, &account.access_token.clone().unwrap_or_default()).await?;
    let Some(url) = profile.skin_url else {
        return Ok(skins::current(&app, &account));
    };
    let info = skins::store_downloaded(&app, &account, &state.http, &url).await?;
    Ok(Some(info))
}

// ---------------------------------------------------------------------------
// Updater and system integration
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn check_update(state: State<'_, AppState>) -> Result<UpdateStatus> {
    let settings = state.settings_snapshot();
    updater::check(&state.http, &settings).await
}

#[tauri::command]
pub async fn install_update(app: AppHandle, state: State<'_, AppState>) -> Result<String> {
    let settings = state.settings_snapshot();
    let path = updater::download_and_run(&app, &state.http, &settings).await?;
    Ok(path.to_string_lossy().to_string())
}

/// Opens one of the known folders in Windows Explorer. Arbitrary paths are not
/// accepted: only directories NOCTURNE manages itself.
#[tauri::command]
pub fn open_path(
    app: AppHandle,
    state: State<'_, AppState>,
    target: String,
    profile_id: Option<String>,
) -> Result<()> {
    let settings = state.settings_snapshot();
    let mc_root = paths::minecraft_root(&app, &settings)?;

    let profile_dir = || -> Result<PathBuf> {
        let id = profile_id
            .clone()
            .or_else(|| lock(&state.profiles).active.clone())
            .ok_or_else(|| AppError::msg("No profile is selected"))?;
        let profile = profile_by_id(&state, &id)?;
        profiles::game_dir(&app, &settings, &profile)
    };

    let path = match target.as_str() {
        "minecraft" => mc_root.clone(),
        "versions" => mc_root.join("versions"),
        "libraries" => mc_root.join("libraries"),
        "assets" => mc_root.join("assets"),
        "mods" => profile_dir()?.join("mods"),
        "config" => profile_dir()?.join("config"),
        "resourcepacks" => profile_dir()?.join("resourcepacks"),
        "shaderpacks" => profile_dir()?.join("shaderpacks"),
        "screenshots" => profile_dir()?.join("screenshots"),
        "saves" => profile_dir()?.join("saves"),
        "profile" => profile_dir()?,
        "logs" => paths::logs_dir(&app)?,
        "backups" => paths::backups_dir(&app, &settings)?,
        "appData" => paths::app_data_dir(&app)?,
        "skins" => paths::skins_dir(&app)?,
        other => return Err(AppError::msg(format!("Unknown folder: {other}"))),
    };

    paths::ensure_dir(&path)?;
    open_in_explorer(&path)?;
    Ok(())
}

fn open_in_explorer(path: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(path)
            .spawn()
            .map_err(|e| AppError::msg(format!("Explorer could not be opened: {e}")))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(path).spawn().ok();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open").arg(path).spawn().ok();
    }
    Ok(())
}

#[tauri::command]
pub async fn open_external(url: String) -> Result<()> {
    // Only web links are ever opened, never arbitrary commands.
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(AppError::msg("Only web links can be opened"));
    }
    #[cfg(windows)]
    {
        // `cmd /c start` is avoided: rundll32 keeps argument handling simple.
        std::process::Command::new("rundll32")
            .arg("url.dll,FileProtocolHandler")
            .arg(&url)
            .spawn()
            .map_err(|e| AppError::msg(format!("The link could not be opened: {e}")))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(&url).spawn().ok();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open").arg(&url).spawn().ok();
    }
    Ok(())
}

/// Kept for completeness: the task registry is also reachable from commands.
pub fn registry(state: &AppState) -> &TaskRegistry {
    &state.tasks
}
