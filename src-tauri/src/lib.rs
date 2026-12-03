//! NOCTURNE — a Minecraft Java Edition launcher.
//!
//! The Rust side owns everything that touches the system: installation,
//! downloads, verification, Java, launching the game, accounts, backups, logs
//! and the file system. The React side only presents it.

pub mod accounts;
pub mod backup;
pub mod commands;
pub mod diagnostics;
pub mod elyby;
pub mod error;
pub mod java;
pub mod logs;
pub mod mc;
pub mod modrinth;
pub mod mods;
pub mod paths;
pub mod profiles;
pub mod progress;
pub mod secrets;
pub mod settings;
pub mod skins;
pub mod state;
pub mod system;
pub mod updater;

use state::AppState;
use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            app.manage(AppState::new(app.handle()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::system_info,
            commands::get_paths,
            commands::get_settings,
            commands::update_settings,
            commands::reset_settings,
            commands::list_profiles,
            commands::create_profile,
            commands::update_profile,
            commands::delete_profile,
            commands::clone_profile,
            commands::set_active_profile,
            commands::list_accounts,
            commands::add_offline_account,
            commands::add_elyby_account,
            commands::delete_account,
            commands::set_active_account,
            commands::begin_microsoft_login,
            commands::complete_microsoft_login,
            commands::refresh_account,
            commands::version_manifest,
            commands::installed_versions,
            commands::loader_versions,
            commands::install_game,
            commands::verify_game,
            commands::repair_game,
            commands::delete_version,
            commands::launch_game,
            commands::launch_quick,
            commands::stop_game,
            commands::game_status,
            commands::cancel_task,
            commands::detect_java,
            commands::probe_java,
            commands::install_java,
            commands::java_requirement,
            commands::scan_content,
            commands::set_content_enabled,
            commands::delete_content,
            commands::import_content,
            commands::modrinth_search,
            commands::modrinth_versions,
            commands::modrinth_install,
            commands::modrinth_pack_details,
            commands::modrinth_install_pack,
            commands::list_backups,
            commands::create_backup,
            commands::restore_backup,
            commands::delete_backup,
            commands::list_logs,
            commands::read_log,
            commands::live_log,
            commands::clear_live_log,
            commands::export_log,
            commands::analyze_text,
            commands::import_background,
            commands::reset_background,
            commands::get_skin,
            commands::import_skin,
            commands::apply_skin,
            commands::sync_official_skin,
            commands::check_update,
            commands::install_update,
            commands::open_path,
            commands::open_external,
        ])
        .run(tauri::generate_context!())
        .expect("NOCTURNE failed to start");
}
