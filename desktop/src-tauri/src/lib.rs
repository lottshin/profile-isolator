//! Profile Isolator desktop backend library (Windows, macOS, Linux).

pub mod cli_companion;
pub mod commands;
pub mod config;
pub mod diagnostics;
pub mod engines;
pub mod error;
pub mod models;
pub mod network;
pub mod platform;
pub mod profiles;
pub mod sessions;
pub mod storage;
pub mod tray;

#[cfg(test)]
pub(crate) mod test_support;

use commands::*;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            cmd_engines,
            cmd_platform_info,
            cmd_cli_status,
            cmd_cli_install_info,
            cmd_list_terminals,
            cmd_get_global_settings,
            cmd_set_terminal_preference,
            cmd_set_scrub_env,
            cmd_set_close_to_tray,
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
            cmd_get_profile_meta,
            cmd_set_profile_meta,
            cmd_get_profile_assets,
            cmd_set_instruction_shared,
            cmd_sync_mcp_servers,
            cmd_toggle_mcp_server,
            cmd_remove_mcp_server,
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
            cmd_app_about,
            cmd_test_connection,
            cmd_check_update,
            cmd_export_backup,
            cmd_inspect_backup,
            cmd_import_backup,
            cmd_refresh_tray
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

            let _ = tray::init_tray(app.handle());

            // Warm CLI discovery cache in background so initial Launch and badges are instant
            std::thread::spawn(|| {
                platform::cli::warm_cli_cache();
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main"
                    && window.app_handle().tray_by_id(tray::TRAY_ID).is_some()
                    && config::load_global_settings().is_ok_and(|g| g.close_to_tray)
                {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } = event
            {
                tray::show_main_window(app_handle);
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app_handle, event);
        });
}
