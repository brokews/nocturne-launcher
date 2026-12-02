//! Shared application state managed by Tauri.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::Serialize;
use tauri::AppHandle;

use crate::accounts::{self, AccountStore};
use crate::logs::LogStore;
use crate::profiles::{self, ProfileStore};
use crate::progress::TaskRegistry;
use crate::settings::{self, Settings};

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSession {
    pub profile_id: String,
    pub profile_name: String,
    pub pid: u32,
    pub started_at: i64,
    pub log_path: String,
}

pub struct AppState {
    pub settings: Mutex<Settings>,
    pub profiles: Mutex<ProfileStore>,
    pub accounts: Mutex<AccountStore>,
    pub tasks: TaskRegistry,
    pub logs: Arc<LogStore>,
    pub http: reqwest::Client,
    pub child: Arc<tokio::sync::Mutex<Option<tokio::process::Child>>>,
    pub session: Arc<Mutex<Option<GameSession>>>,
}

impl AppState {
    pub fn new(app: &AppHandle) -> Self {
        let http = reqwest::Client::builder()
            .user_agent(concat!("NOCTURNE/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(120))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        Self {
            settings: Mutex::new(settings::load(app)),
            profiles: Mutex::new(profiles::load(app)),
            accounts: Mutex::new(accounts::load(app)),
            tasks: TaskRegistry::new(),
            logs: Arc::new(LogStore::new()),
            http,
            child: Arc::new(tokio::sync::Mutex::new(None)),
            session: Arc::new(Mutex::new(None)),
        }
    }

    pub fn settings_snapshot(&self) -> Settings {
        lock(&self.settings).clone()
    }

    pub fn save_settings(&self, app: &AppHandle) -> Result<(), crate::error::AppError> {
        let snapshot = lock(&self.settings).clone();
        settings::save(app, &snapshot)
    }

    pub fn save_profiles(&self, app: &AppHandle) -> Result<(), crate::error::AppError> {
        let snapshot = lock(&self.profiles).clone();
        profiles::save(app, &snapshot)
    }

    pub fn save_accounts(&self, app: &AppHandle) -> Result<(), crate::error::AppError> {
        let snapshot = lock(&self.accounts).clone();
        accounts::save(app, &snapshot)
    }

    pub fn active_profile(&self) -> Option<crate::profiles::Profile> {
        let store = lock(&self.profiles);
        let id = store
            .active
            .clone()
            .or_else(|| store.profiles.first().map(|p| p.id.clone()))?;
        store.profiles.iter().find(|p| p.id == id).cloned()
    }

    pub fn active_account(&self, preferred: Option<&str>) -> Option<crate::accounts::Account> {
        let store = lock(&self.accounts);
        let id = preferred
            .map(|s| s.to_string())
            .or_else(|| store.active.clone())?;
        store.accounts.iter().find(|a| a.id == id).cloned()
    }

    pub fn is_game_running(&self) -> bool {
        lock(&self.session).is_some()
    }
}
