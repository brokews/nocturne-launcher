//! Persisted user settings. Written atomically to `settings.json` in the
//! application data directory and loaded once at start-up.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::error::Result;
use crate::paths;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Background {
    /// "builtin" | "image" | "gif"
    pub kind: String,
    /// Absolute path of an imported file inside the managed backgrounds folder.
    pub path: Option<String>,
    /// "cover" | "contain" | "fill"
    pub fit: String,
    /// Overlay darkness, 0-90 percent.
    pub dim: u8,
    /// Backdrop blur in pixels, 0-40.
    pub blur: u8,
    /// Extra scaling of the image, 1.0-2.0.
    pub scale: f32,
}

impl Default for Background {
    fn default() -> Self {
        Self {
            kind: "builtin".into(),
            path: None,
            fit: "cover".into(),
            dim: 42,
            blur: 0,
            scale: 1.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Effects {
    pub particles: bool,
    pub fog: bool,
    pub glow: bool,
    pub animations: bool,
    /// 0.0-1.0 multiplier applied to every decorative effect.
    pub intensity: f32,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            particles: true,
            fog: true,
            glow: true,
            animations: true,
            intensity: 0.8,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Appearance {
    pub theme: String,
    /// "violet" | "blue" | "teal" | "crimson" — the single accent colour used
    /// by the interface. The frontend maps it to CSS custom properties.
    pub accent: String,
    /// Panel translucency, 30-95 percent.
    pub panel_opacity: u8,
    /// Liquid Glass blur radius in pixels, 0-40.
    pub glass_blur: u8,
    /// "cozy" | "compact"
    pub density: String,
    pub background: Background,
    pub effects: Effects,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            accent: "violet".into(),
            panel_opacity: 72,
            glass_blur: 14,
            density: "cozy".into(),
            background: Background::default(),
            effects: Effects::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Sounds {
    pub enabled: bool,
    /// 0.0-1.0
    pub volume: f32,
}

impl Default for Sounds {
    fn default() -> Self {
        Self {
            enabled: true,
            volume: 0.45,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BackupSettings {
    pub enabled: bool,
    pub dir: Option<String>,
    /// How many backups per profile are kept.
    pub keep: u32,
    pub on_launch: bool,
    pub interval_hours: u32,
    pub include_saves: bool,
}

impl Default for BackupSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            dir: None,
            keep: 5,
            on_launch: false,
            interval_hours: 24,
            include_saves: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub schema: u32,
    /// "auto" | "en" | "ru"
    pub language: String,
    pub launch_with_windows: bool,
    pub minimize_on_launch: bool,
    pub notifications: bool,
    pub confirm_destructive: bool,

    pub minecraft_dir: Option<String>,
    pub java_path: Option<String>,
    pub min_ram_mb: u32,
    pub max_ram_mb: u32,
    pub jvm_args: String,
    pub extra_game_args: String,

    pub concurrent_downloads: usize,
    pub download_retries: u32,

    pub active_profile: Option<String>,
    pub active_account: Option<String>,

    /// Azure application (public client) id used for Microsoft sign-in.
    pub ms_client_id: Option<String>,
    /// JSON manifest URL used by the updater.
    pub updater_manifest_url: Option<String>,

    pub appearance: Appearance,
    pub sounds: Sounds,
    pub backups: BackupSettings,
    pub reduced_effects: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema: 2,
            language: "auto".into(),
            launch_with_windows: false,
            minimize_on_launch: true,
            notifications: true,
            confirm_destructive: true,

            minecraft_dir: None,
            java_path: None,
            min_ram_mb: 1024,
            max_ram_mb: 4096,
            jvm_args: "-XX:+UseG1GC -XX:+UnlockExperimentalVMOptions -XX:G1NewSizePercent=20 -XX:MaxGCPauseMillis=50".into(),
            extra_game_args: String::new(),

            concurrent_downloads: 6,
            download_retries: 3,

            active_profile: None,
            active_account: None,

            ms_client_id: None,
            updater_manifest_url: None,

            appearance: Appearance::default(),
            sounds: Sounds::default(),
            backups: BackupSettings::default(),
            reduced_effects: false,
        }
    }
}

pub fn settings_path(app: &AppHandle) -> Result<PathBuf> {
    Ok(paths::app_data_dir(app)?.join("settings.json"))
}

pub fn load(app: &AppHandle) -> Settings {
    let Ok(path) = settings_path(app) else {
        return Settings::default();
    };
    if !path.exists() {
        return Settings::default();
    }
    match paths::read_json_recovering::<Settings>(&path) {
        Ok(mut settings) => {
            let needs_migration = settings.schema < 2;
            if needs_migration {
                if settings.appearance.theme == "nocturne" {
                    settings.appearance.theme = "dark".into();
                }
                settings.schema = 2;
            }
            settings.clamp();
            if needs_migration {
                if let Err(err) = save(app, &settings) {
                    eprintln!("settings migration could not be saved ({err})");
                }
            }
            settings
        }
        Err(err) => {
            // A corrupt settings file must not brick the launcher, but the
            // damaged copy is kept in case it can be repaired by hand.
            eprintln!("settings.json could not be read ({err}); using defaults");
            let _ = paths::quarantine(&path);
            Settings::default()
        }
    }
}

pub fn save(app: &AppHandle, settings: &Settings) -> Result<()> {
    let mut copy = settings.clone();
    copy.clamp();
    // Keeps the previous readable copy as settings.json.bak, so one bad write
    // cannot lose Java, RAM and account settings.
    paths::write_json_with_backup(&settings_path(app)?, &copy)
}

impl Settings {
    /// Keeps values inside ranges the rest of the application can rely on.
    pub fn clamp(&mut self) {
        self.concurrent_downloads = self.concurrent_downloads.clamp(1, 16);
        self.download_retries = self.download_retries.min(10);
        self.min_ram_mb = self.min_ram_mb.clamp(256, 65536);
        self.max_ram_mb = self.max_ram_mb.clamp(512, 65536);
        if self.min_ram_mb > self.max_ram_mb {
            self.min_ram_mb = self.max_ram_mb;
        }
        self.appearance.effects.intensity = self.appearance.effects.intensity.clamp(0.0, 1.0);
        // An unknown accent or density would silently fall back to "no colour"
        // in the interface, so they are normalised here instead.
        if !["violet", "blue", "teal", "crimson"].contains(&self.appearance.accent.as_str()) {
            self.appearance.accent = "violet".into();
        }
        if self.appearance.density != "compact" {
            self.appearance.density = "cozy".into();
        }
        self.appearance.panel_opacity = self.appearance.panel_opacity.clamp(30, 95);
        self.appearance.glass_blur = self.appearance.glass_blur.min(40);
        let bg = &mut self.appearance.background;
        bg.dim = bg.dim.min(90);
        bg.blur = bg.blur.min(40);
        bg.scale = bg.scale.clamp(1.0, 2.0);
        if bg.kind != "image" && bg.kind != "gif" {
            bg.kind = "builtin".into();
        }
        self.sounds.volume = self.sounds.volume.clamp(0.0, 1.0);
        self.backups.keep = self.backups.keep.clamp(1, 50);
        self.backups.interval_hours = self.backups.interval_hours.clamp(1, 720);
    }
}
