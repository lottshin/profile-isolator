//! Tauri IPC command handlers delegating to modular core services.
//! Heavy filesystem / process operations run off the UI thread via `spawn_blocking`.

use crate::cli_companion::cli_install_info;
use crate::config::paths::PathResolver;
use crate::config::{
    get_profiles_base, load_global_settings, load_settings, set_close_to_tray,
    set_scrub_conflicting_env, set_terminal_preference,
};
use crate::diagnostics::{app_about, doctor_report, isolation_audit};
use crate::engines::secrets::mask_secret;
use crate::engines::{engines, get_engine, validate_file};
use crate::error::AppResult;
use crate::models::{
    AppAbout, BackupExportResult, BackupImportResult, BackupInspectResult, CacheReport,
    CliInstallInfo, CliStatus, ConnectionTestResult, EngineInfo, FileValidation, GlobalSettings,
    IsolationAudit, IsolatorSettings, LaunchResult, McpSyncResult, PlatformInfo,
    ProfileAssetsStatus, ProfileMeta, ProfileSummary, TerminalInfo, UpdateInfo,
};
use crate::network::{check_update, test_connection};
use crate::platform::cli::all_cli_statuses;
use crate::platform::opener::{open_path, pick_folder};
use crate::platform::platform_info;
use crate::platform::terminal::list_terminals;
use crate::profiles::{
    copy_profile, create_profile, delete_profile, get_profile_assets, get_profile_meta,
    launch_profile, list_profiles, read_profile_file, remove_mcp_server, rename_profile,
    save_profile_file, set_instruction_shared, set_profile_meta, set_profile_order,
    sync_mcp_servers, toggle_mcp_server,
};
use crate::sessions::{
    enable_shared_sessions, enable_shared_sessions_all, session_share_status, set_session_policy,
};
use crate::storage::backup::{export_backup, import_backup, inspect_backup};
use crate::storage::migrate::{set_profiles_base, set_profiles_root};
use crate::storage::{
    cache_report, clean_all_profile_caches, clean_profile_cache, set_sandbox_cache_root,
};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

async fn blocking<F, T>(f: F) -> Result<T, String>
where
    F: FnOnce() -> AppResult<T> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| format!("Task join error: {e}"))?
        .map_err(|e| e.to_string())
}

async fn blocking_infallible<F, T>(f: F) -> Result<T, String>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| format!("Task join error: {e}"))
}

#[tauri::command]
pub fn cmd_engines() -> Vec<EngineInfo> {
    engines()
}

#[tauri::command]
pub fn cmd_platform_info() -> PlatformInfo {
    platform_info()
}

#[tauri::command]
pub async fn cmd_cli_status(refresh: Option<bool>) -> Result<HashMap<String, CliStatus>, String> {
    let do_refresh = refresh.unwrap_or(false);
    blocking_infallible(move || all_cli_statuses(do_refresh)).await
}

#[tauri::command]
pub async fn cmd_list_terminals() -> Result<Vec<TerminalInfo>, String> {
    blocking_infallible(list_terminals).await
}

#[tauri::command]
pub fn cmd_get_global_settings() -> Result<GlobalSettings, String> {
    load_global_settings().map_err(Into::into)
}

#[tauri::command]
pub fn cmd_set_terminal_preference(
    terminal: Option<String>,
    custom_terminal_cmd: Option<String>,
) -> Result<GlobalSettings, String> {
    set_terminal_preference(terminal, custom_terminal_cmd).map_err(Into::into)
}

#[tauri::command]
pub fn cmd_set_scrub_env(enabled: bool) -> Result<GlobalSettings, String> {
    set_scrub_conflicting_env(enabled).map_err(Into::into)
}

#[tauri::command]
pub fn cmd_set_close_to_tray(enabled: bool) -> Result<GlobalSettings, String> {
    set_close_to_tray(enabled).map_err(Into::into)
}

#[tauri::command]
pub fn cmd_validate_dir(path: String) -> bool {
    let trimmed = path.trim();
    !trimmed.is_empty() && Path::new(trimmed).is_dir()
}

#[tauri::command]
pub fn cmd_validate_file(
    engine: String,
    which: String,
    content: String,
) -> Result<FileValidation, String> {
    validate_file(&engine, &which, &content).map_err(Into::into)
}

#[tauri::command]
pub async fn cmd_list_profiles(engine: String) -> Result<Vec<ProfileSummary>, String> {
    blocking(move || list_profiles(&engine)).await
}

#[tauri::command]
pub fn cmd_ensure_root(engine: String) -> Result<String, String> {
    let e = get_engine(&engine).map_err(String::from)?;
    let root = PathResolver::system()
        .ensure_root(&e)
        .map_err(String::from)?;
    Ok(root.display().to_string())
}

#[tauri::command]
pub fn cmd_profiles_root(engine: String) -> Result<String, String> {
    let e = get_engine(&engine).map_err(String::from)?;
    Ok(PathResolver::system()
        .profiles_root(&e)
        .display()
        .to_string())
}

#[tauri::command]
pub fn cmd_shared_home(engine: String) -> Result<String, String> {
    let e = get_engine(&engine).map_err(String::from)?;
    Ok(PathResolver::system()
        .shared_session_home(&e)
        .display()
        .to_string())
}

#[tauri::command]
pub async fn cmd_create_profile(
    app: tauri::AppHandle,
    engine: String,
    name: String,
    from_current: bool,
    force: bool,
) -> Result<String, String> {
    let res = blocking(move || create_profile(&engine, &name, from_current, force)).await?;
    crate::tray::refresh_tray_menu(&app);
    Ok(res)
}

#[tauri::command]
pub async fn cmd_delete_profile(
    app: tauri::AppHandle,
    engine: String,
    name: String,
) -> Result<(), String> {
    blocking(move || delete_profile(&engine, &name)).await?;
    crate::tray::refresh_tray_menu(&app);
    Ok(())
}

#[tauri::command]
pub async fn cmd_copy_profile(
    app: tauri::AppHandle,
    engine: String,
    source_name: String,
    new_name: Option<String>,
) -> Result<String, String> {
    let res = blocking(move || copy_profile(&engine, &source_name, new_name)).await?;
    crate::tray::refresh_tray_menu(&app);
    Ok(res)
}

#[tauri::command]
pub async fn cmd_rename_profile(
    app: tauri::AppHandle,
    engine: String,
    old_name: String,
    new_name: String,
) -> Result<String, String> {
    let res = blocking(move || rename_profile(&engine, &old_name, &new_name)).await?;
    crate::tray::refresh_tray_menu(&app);
    Ok(res)
}

#[tauri::command]
pub fn cmd_set_profile_order(
    app: tauri::AppHandle,
    engine: String,
    names: Vec<String>,
) -> Result<(), String> {
    set_profile_order(&engine, names).map_err(String::from)?;
    crate::tray::refresh_tray_menu(&app);
    Ok(())
}

#[tauri::command]
pub fn cmd_read_file(engine: String, name: String, which: String) -> Result<String, String> {
    read_profile_file(&engine, &name, &which).map_err(Into::into)
}

#[tauri::command]
pub fn cmd_save_file(
    engine: String,
    name: String,
    which: String,
    content: String,
) -> Result<String, String> {
    save_profile_file(&engine, &name, &which, &content).map_err(Into::into)
}

#[tauri::command]
pub fn cmd_mask_secret(engine: String, text: String) -> String {
    mask_secret(&engine, &text)
}

#[tauri::command]
pub async fn cmd_share_sessions(engine: String, name: String) -> Result<serde_json::Value, String> {
    blocking(move || enable_shared_sessions(&engine, &name)).await
}

#[tauri::command]
pub async fn cmd_share_all(engine: String) -> Result<Vec<serde_json::Value>, String> {
    blocking(move || enable_shared_sessions_all(&engine)).await
}

#[tauri::command]
pub async fn cmd_set_session_policy(
    engine: String,
    name: String,
    policy: String,
) -> Result<ProfileSummary, String> {
    blocking(move || set_session_policy(&engine, &name, &policy)).await
}

#[tauri::command]
pub async fn cmd_share_status(engine: String, name: Option<String>) -> Result<String, String> {
    blocking(move || session_share_status(&engine, name)).await
}

#[tauri::command]
pub async fn cmd_doctor(engine: String, name: Option<String>) -> Result<String, String> {
    blocking(move || doctor_report(&engine, name)).await
}

#[tauri::command]
pub async fn cmd_isolation_audit(
    engine: Option<String>,
    work_dir: Option<String>,
) -> Result<IsolationAudit, String> {
    blocking(move || isolation_audit(engine, work_dir)).await
}

#[tauri::command]
pub async fn cmd_launch(
    engine: String,
    name: String,
    work_dir: Option<String>,
    run_cli: bool,
    cli_args: Vec<String>,
    terminal: Option<String>,
) -> Result<LaunchResult, String> {
    blocking(move || launch_profile(&engine, &name, work_dir, run_cli, cli_args, terminal)).await
}

#[tauri::command]
pub fn cmd_open_path(path: String) -> Result<(), String> {
    open_path(&path).map_err(Into::into)
}

#[tauri::command]
pub async fn cmd_pick_folder() -> Result<Option<String>, String> {
    blocking(pick_folder).await
}

#[tauri::command]
pub async fn cmd_cache_report(engine: String) -> Result<CacheReport, String> {
    blocking(move || cache_report(&engine)).await
}

#[tauri::command]
pub async fn cmd_clean_profile_cache(
    engine: String,
    name: String,
    also_clear_relocated: bool,
) -> Result<serde_json::Value, String> {
    blocking(move || clean_profile_cache(&engine, &name, also_clear_relocated)).await
}

#[tauri::command]
pub async fn cmd_clean_all_caches(
    engine: String,
    also_clear_relocated: bool,
) -> Result<serde_json::Value, String> {
    blocking(move || clean_all_profile_caches(&engine, also_clear_relocated)).await
}

#[tauri::command]
pub fn cmd_get_settings(engine: String) -> Result<IsolatorSettings, String> {
    load_settings(&engine).map_err(Into::into)
}

#[tauri::command]
pub fn cmd_get_profiles_base() -> Result<Option<String>, String> {
    get_profiles_base().map_err(Into::into)
}

#[tauri::command]
pub async fn cmd_set_sandbox_cache_root(
    engine: String,
    root: Option<String>,
    apply_to_existing: bool,
) -> Result<serde_json::Value, String> {
    blocking(move || set_sandbox_cache_root(&engine, root, apply_to_existing)).await
}

#[tauri::command]
pub async fn cmd_set_profiles_root(
    app: tauri::AppHandle,
    engine: String,
    new_root: String,
    leave_junction_at_old: bool,
) -> Result<serde_json::Value, String> {
    let res = blocking(move || set_profiles_root(&engine, new_root, leave_junction_at_old)).await?;
    crate::tray::refresh_tray_menu(&app);
    Ok(res)
}

#[tauri::command]
pub async fn cmd_set_profiles_base(
    app: tauri::AppHandle,
    base: String,
    leave_junction_at_old: bool,
) -> Result<serde_json::Value, String> {
    let res = blocking(move || set_profiles_base(base, leave_junction_at_old)).await?;
    crate::tray::refresh_tray_menu(&app);
    Ok(res)
}

#[tauri::command]
pub fn cmd_app_about() -> AppAbout {
    app_about()
}

#[tauri::command]
pub async fn cmd_test_connection(
    engine: String,
    base_url: Option<String>,
    api_key: Option<String>,
    model: Option<String>,
    profile_name: Option<String>,
    auth_header: Option<String>,
    proxy_env: Option<BTreeMap<String, String>>,
) -> Result<ConnectionTestResult, String> {
    blocking(move || {
        test_connection(
            &engine,
            base_url.as_deref(),
            api_key.as_deref(),
            model.as_deref(),
            profile_name.as_deref(),
            auth_header.as_deref(),
            proxy_env.as_ref(),
        )
    })
    .await
}

#[tauri::command]
pub async fn cmd_check_update() -> Result<UpdateInfo, String> {
    blocking(check_update).await
}

#[tauri::command]
pub async fn cmd_export_backup(
    path: String,
    mode: String,
    passphrase: Option<String>,
) -> Result<BackupExportResult, String> {
    blocking(move || export_backup(&path, &mode, passphrase.as_deref())).await
}

#[tauri::command]
pub async fn cmd_inspect_backup(
    path: String,
    passphrase: Option<String>,
) -> Result<BackupInspectResult, String> {
    blocking(move || inspect_backup(&path, passphrase.as_deref())).await
}

#[tauri::command]
pub async fn cmd_import_backup(
    app: tauri::AppHandle,
    path: String,
    conflict_mode: String,
    passphrase: Option<String>,
) -> Result<BackupImportResult, String> {
    let res = blocking(move || import_backup(&path, passphrase.as_deref(), &conflict_mode)).await?;
    crate::tray::refresh_tray_menu(&app);
    Ok(res)
}

#[tauri::command]
pub fn cmd_refresh_tray(app: tauri::AppHandle) {
    crate::tray::refresh_tray_menu(&app);
}

#[tauri::command]
pub fn cmd_cli_install_info() -> CliInstallInfo {
    cli_install_info()
}

#[tauri::command]
pub async fn cmd_get_profile_meta(engine: String, name: String) -> Result<ProfileMeta, String> {
    blocking(move || get_profile_meta(&engine, &name)).await
}

#[tauri::command]
pub async fn cmd_set_profile_meta(
    engine: String,
    name: String,
    note: String,
    extra_env: BTreeMap<String, String>,
) -> Result<ProfileSummary, String> {
    blocking(move || set_profile_meta(&engine, &name, &note, extra_env)).await
}

#[tauri::command]
pub async fn cmd_get_profile_assets(
    engine: String,
    name: String,
) -> Result<ProfileAssetsStatus, String> {
    blocking(move || get_profile_assets(&engine, &name)).await
}

#[tauri::command]
pub async fn cmd_set_instruction_shared(
    engine: String,
    name: String,
    shared: bool,
) -> Result<ProfileAssetsStatus, String> {
    blocking(move || set_instruction_shared(&engine, &name, shared)).await
}

#[tauri::command]
pub async fn cmd_sync_mcp_servers(
    engine: String,
    name: String,
    source_kind: String,
    source_profile: Option<String>,
    server_names: Option<Vec<String>>,
) -> Result<McpSyncResult, String> {
    blocking(move || sync_mcp_servers(&engine, &name, &source_kind, source_profile, server_names))
        .await
}

#[tauri::command]
pub async fn cmd_toggle_mcp_server(
    engine: String,
    name: String,
    server_name: String,
    enabled: bool,
) -> Result<ProfileAssetsStatus, String> {
    blocking(move || toggle_mcp_server(&engine, &name, &server_name, enabled)).await
}

#[tauri::command]
pub async fn cmd_remove_mcp_server(
    engine: String,
    name: String,
    server_name: String,
) -> Result<ProfileAssetsStatus, String> {
    blocking(move || remove_mcp_server(&engine, &name, &server_name)).await
}
