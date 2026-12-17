//! Shared IPC data transfer objects serialized as camelCase JSON.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInfo {
    pub key: String,
    pub label: String,
    pub home_env: String,
    pub profiles_root_env: String,
    pub shared_home_env: String,
    pub profiles_dir_name: String,
    pub default_home_name: String,
    pub primary_file: String,
    pub secondary_file: String,
    pub primary_label: String,
    pub secondary_label: String,
    pub command_names: Vec<String>,
    pub session_dirs: Vec<String>,
    pub session_files: Vec<String>,
    pub resume_cmd: String,
    pub resume_all_cmd: String,
    #[serde(default)]
    pub extra_env_vars: Vec<String>,
    #[serde(default)]
    pub supports_project_view: bool,
    #[serde(default)]
    pub supports_sandbox_relocate: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSummary {
    pub name: String,
    pub path: String,
    pub model: String,
    pub provider: String,
    pub provider_name: String,
    pub base_url: String,
    pub has_config: bool,
    pub has_auth: bool,
    pub has_catalog: bool,
    pub is_active: bool,
    pub sessions_shared: bool,
    pub sessions_share_target: String,
    pub session_mode: String,
    pub project_view_cwd: Option<String>,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub extra_env_count: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileMeta {
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub extra_env: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IsolatorSettings {
    /// Override for this engine's profiles root (legacy / per-engine override).
    #[serde(default)]
    pub profiles_root: Option<String>,
    /// If set, each profile's `.sandbox-bin` links to
    /// `{sandboxCacheRoot}/{profileName}/.sandbox-bin`.
    #[serde(default)]
    pub sandbox_cache_root: Option<String>,
}

fn default_true() -> bool {
    true
}

/// Global preferences shared across engines.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GlobalSettings {
    #[serde(default)]
    pub profiles_base: Option<String>,
    #[serde(default)]
    pub terminal: Option<String>,
    #[serde(default)]
    pub custom_terminal_cmd: Option<String>,
    #[serde(default = "default_true")]
    pub scrub_conflicting_env: bool,
    #[serde(default)]
    pub close_to_tray: bool,
}

impl Default for GlobalSettings {
    fn default() -> Self {
        Self {
            profiles_base: None,
            terminal: None,
            custom_terminal_cmd: None,
            scrub_conflicting_env: true,
            close_to_tray: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheEntry {
    pub name: String,
    pub path: String,
    pub bytes: u64,
    pub is_junction: bool,
    pub link_kind: Option<String>,
    pub target: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileCacheInfo {
    pub profile: String,
    pub profile_path: String,
    pub local_bytes: u64,
    pub entries: Vec<CacheEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheReport {
    pub engine: String,
    pub profiles_root: String,
    pub sandbox_cache_root: Option<String>,
    pub total_local_bytes: u64,
    pub profiles: Vec<ProfileCacheInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfo {
    pub os: String,
    pub os_label: String,
    pub arch: String,
    pub path_sep: String,
    pub home_dir: String,
    pub custom_titlebar: bool,
    pub link_kind: String,
    pub modifier_key: String,
    pub file_manager_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CliStatus {
    pub engine: String,
    pub command: String,
    pub available: bool,
    pub resolved_path: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalInfo {
    pub id: String,
    pub label: String,
    pub available: bool,
    pub path: Option<String>,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileValidation {
    pub valid: bool,
    pub format: String,
    pub error: Option<String>,
    pub line: Option<usize>,
    pub column: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchResult {
    pub ok: bool,
    pub engine: String,
    pub profile: String,
    pub work_dir: String,
    pub run_cli: bool,
    pub session_mode: String,
    pub session_count: Option<usize>,
    pub session_cached: bool,
    pub terminal_used: String,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppAbout {
    pub name: String,
    pub version: String,
    pub description: String,
    pub repo: String,
    pub releases: String,
    pub license: String,
    pub platform: String,
    pub os_label: String,
    pub arch: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ConflictingEnvVar {
    pub engine: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IsolationFinding {
    pub severity: String, // "warn" | "info"
    pub category: String, // "env_conflict" | "project_override" | "keyring" | "cross_volume" | "gitignore"
    pub engine: String,   // engine key or "all"
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IsolationAudit {
    pub scrub_enabled: bool,
    pub conflicting_env_vars: Vec<ConflictingEnvVar>,
    pub findings: Vec<IsolationFinding>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionTestResult {
    pub ok: bool,
    pub status_code: Option<u16>,
    pub latency_ms: u64,
    pub endpoint: String,
    pub message: String,
    pub model_count: Option<usize>,
    pub model_found: Option<bool>,
    #[serde(default)]
    pub models: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CliInstallInfo {
    pub binary_name: String,
    pub bundled_path: Option<String>,
    pub on_path: bool,
    pub path_location: Option<String>,
    pub install_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InstructionStatus {
    pub file_name: String,
    pub profile_path: String,
    pub default_path: String,
    pub mode: String, // "shared" | "isolated" | "missing"
    pub link_kind: Option<String>,
    pub profile_exists: bool,
    pub default_exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct McpServerEntry {
    pub name: String,
    pub transport: String,
    pub detail: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct McpSourceInfo {
    pub kind: String, // "default" | "profile"
    pub profile: Option<String>,
    pub label: String,
    pub servers: Vec<McpServerEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileAssetsStatus {
    pub engine: String,
    pub profile: String,
    pub instruction: InstructionStatus,
    pub mcp_config_file: String,
    pub mcp_section_key: String,
    pub supports_mcp_toggle: bool,
    pub mcp_servers: Vec<McpServerEntry>,
    pub mcp_parse_error: Option<String>,
    pub mcp_sources: Vec<McpSourceInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct McpSyncResult {
    pub added: usize,
    pub updated: usize,
    pub total: usize,
    pub status: ProfileAssetsStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_url: String,
    pub published_at: Option<String>,
    pub upgrade_command: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupConflict {
    pub engine: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupExportResult {
    pub path: String,
    pub mode: String, // "redacted" | "encrypted"
    pub profile_count: usize,
    pub engine_counts: std::collections::HashMap<String, usize>,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInspectResult {
    pub path: String,
    pub mode: String, // "redacted" | "encrypted"
    pub needs_passphrase: bool,
    pub exported_at: Option<String>,
    pub app_version: Option<String>,
    pub profile_count: usize,
    pub engine_counts: std::collections::HashMap<String, usize>,
    pub conflicts: Vec<BackupConflict>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupImportResult {
    pub imported: usize,
    pub overwritten: usize,
    pub skipped: usize,
    pub engine_counts: std::collections::HashMap<String, usize>,
}
