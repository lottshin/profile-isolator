//! Profile Isolator desktop backend library (Windows, macOS, Linux).

pub mod commands;
pub mod config;
pub mod diagnostics;
pub mod engines;
pub mod error;
pub mod models;
pub mod platform;
pub mod profiles;
pub mod sessions;
pub mod storage;

#[cfg(test)]
pub(crate) mod test_support;

use commands::*;
use tauri::{WebviewUrl, WebviewWindowBuilder};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            cmd_engines,
            cmd_platform_info,
            cmd_cli_status,
            cmd_list_terminals,
            cmd_get_global_settings,
            cmd_set_terminal_preference,
            cmd_set_scrub_env,
            cmd_validate_dir,
            cmd_validate_file,
            cmd_list_profiles,
            cmd_ensure_root,
            cmd_profiles_root,
            cmd_shared_home,
            cmd_create_profile,
            cmd_delete_profile,
            cmd_copy_profile,
            cmd_rename_profile,
            cmd_set_profile_order,
            cmd_read_file,
            cmd_save_file,
            cmd_mask_secret,
            cmd_share_sessions,
            cmd_share_all,
            cmd_set_session_policy,
            cmd_share_status,
            cmd_doctor,
            cmd_isolation_audit,
            cmd_launch,
            cmd_open_path,
            cmd_pick_folder,
            cmd_cache_report,
            cmd_clean_profile_cache,
            cmd_clean_all_caches,
            cmd_get_settings,
            cmd_get_profiles_base,
            cmd_set_sandbox_cache_root,
            cmd_set_profiles_root,
            cmd_set_profiles_base,
            cmd_app_about
        ])
        .setup(|app| {
            let mut builder =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .title("Profile Isolator")
                    .inner_size(1200.0, 780.0)
                    .min_inner_size(960.0, 620.0)
                    .resizable(true)
                    .center()
                    .initialization_script(include_str!("webview_init.js"));

            #[cfg(target_os = "macos")]
            {
                builder = builder
                    .decorations(true)
                    .title_bar_style(tauri::TitleBarStyle::Overlay)
                    .hidden_title(true);
            }

            #[cfg(not(target_os = "macos"))]
            {
                builder = builder.decorations(false);
            }

            builder.build()?;

            // Warm CLI discovery cache in background so initial Launch and badges are instant
            std::thread::spawn(|| {
                platform::cli::warm_cli_cache();
            });

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
