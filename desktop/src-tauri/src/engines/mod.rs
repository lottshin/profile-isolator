//! Declarative engine definitions and config/auth helpers for all supported AI CLIs:
//! Codex CLI, Claude Code, Gemini CLI, OpenCode, and Qwen Code.

pub mod claude;
pub mod codex;
pub mod dotenv;
pub mod gemini;
pub mod opencode;
pub mod qwen;
pub mod secrets;

use crate::config::paths::{join_rel_path, strip_verbatim_prefix};
use crate::error::{AppError, AppResult};
use crate::models::{EngineInfo, FileValidation};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct ConfigSummary {
    pub model: String,
    pub provider: String,
    pub provider_name: String,
    pub base_url: String,
    pub has_catalog: bool,
}

/// Return all registered engines in canonical UI display order:
/// `["codex", "claude", "gemini", "opencode", "qwen"]`.
pub fn engines() -> Vec<EngineInfo> {
    vec![
        EngineInfo {
            key: "codex".into(),
            label: "Codex".into(),
            home_env: "CODEX_HOME".into(),
            profiles_root_env: "CODEX_PROFILES_ROOT".into(),
            shared_home_env: "CODEX_SHARED_HOME".into(),
            profiles_dir_name: "CodexProfiles".into(),
            default_home_name: ".codex".into(),
            primary_file: "config.toml".into(),
            secondary_file: "auth.json".into(),
            primary_label: "config.toml".into(),
            secondary_label: "auth.json".into(),
            command_names: vec!["codex".into()],
            session_dirs: vec!["sessions".into(), "archived_sessions".into()],
            // NOTE: only share append-mostly *index* files. NEVER share state_5.sqlite
            // (or its -shm/-wal/-journal) or .codex-global-state.json: per-profile runtime state
            // must remain strictly isolated across profiles.
            session_files: vec!["session_index.jsonl".into(), "history.jsonl".into()],
            resume_cmd: "codex resume".into(),
            resume_all_cmd: "codex resume --all".into(),
            extra_env_vars: vec![],
            supports_project_view: true,
            supports_sandbox_relocate: true,
        },
        EngineInfo {
            key: "claude".into(),
            label: "Claude Code".into(),
            home_env: "CLAUDE_CONFIG_DIR".into(),
            profiles_root_env: "CLAUDE_PROFILES_ROOT".into(),
            shared_home_env: "CLAUDE_SHARED_HOME".into(),
            profiles_dir_name: "ClaudeProfiles".into(),
            default_home_name: ".claude".into(),
            primary_file: "settings.json".into(),
            secondary_file: ".credentials.json".into(),
            primary_label: "settings.json".into(),
            secondary_label: ".credentials.json".into(),
            command_names: vec!["claude".into()],
            session_dirs: vec!["projects".into(), "todos".into()],
            session_files: vec![],
            resume_cmd: "claude --resume".into(),
            resume_all_cmd: "claude --continue".into(),
            extra_env_vars: vec![],
            supports_project_view: false,
            supports_sandbox_relocate: false,
        },
        EngineInfo {
            key: "gemini".into(),
            label: "Gemini CLI".into(),
            home_env: "GEMINI_CLI_HOME".into(),
            profiles_root_env: "GEMINI_PROFILES_ROOT".into(),
            shared_home_env: "GEMINI_SHARED_HOME".into(),
            profiles_dir_name: "GeminiProfiles".into(),
            default_home_name: ".gemini".into(),
            primary_file: ".gemini/settings.json".into(),
            secondary_file: ".gemini/.env".into(),
            primary_label: ".gemini/settings.json".into(),
            secondary_label: ".gemini/.env".into(),
            command_names: vec!["gemini".into()],
            session_dirs: vec![".gemini/tmp".into()],
            session_files: vec![],
            resume_cmd: "gemini --resume".into(),
            resume_all_cmd: "gemini --resume latest".into(),
            extra_env_vars: vec![],
            supports_project_view: false,
            supports_sandbox_relocate: false,
        },
        EngineInfo {
            key: "opencode".into(),
            label: "OpenCode".into(),
            home_env: "OPENCODE_CONFIG_DIR".into(),
            profiles_root_env: "OPENCODE_PROFILES_ROOT".into(),
            shared_home_env: "OPENCODE_SHARED_HOME".into(),
            profiles_dir_name: "OpenCodeProfiles".into(),
            default_home_name: ".config/opencode".into(),
            primary_file: "opencode.json".into(),
            secondary_file: "data/opencode/auth.json".into(),
            primary_label: "opencode.json".into(),
            secondary_label: "data/opencode/auth.json".into(),
            command_names: vec!["opencode".into()],
            // OpenCode stores sessions in SQLite (`opencode.db`), which MUST stay per-profile.
            session_dirs: vec![],
            session_files: vec![],
            resume_cmd: "opencode --continue".into(),
            resume_all_cmd: "opencode session list".into(),
            extra_env_vars: vec![
                "XDG_CONFIG_HOME".into(),
                "XDG_DATA_HOME".into(),
                "XDG_STATE_HOME".into(),
                "XDG_CACHE_HOME".into(),
            ],
            supports_project_view: false,
            supports_sandbox_relocate: false,
        },
        EngineInfo {
            key: "qwen".into(),
            label: "Qwen Code".into(),
            home_env: "QWEN_HOME".into(),
            profiles_root_env: "QWEN_PROFILES_ROOT".into(),
            shared_home_env: "QWEN_SHARED_HOME".into(),
            profiles_dir_name: "QwenProfiles".into(),
            default_home_name: ".qwen".into(),
            primary_file: "settings.json".into(),
            secondary_file: ".env".into(),
            primary_label: "settings.json".into(),
            secondary_label: ".env".into(),
            command_names: vec!["qwen".into()],
            session_dirs: vec!["tmp".into()],
            session_files: vec![],
            resume_cmd: "qwen --resume".into(),
            resume_all_cmd: "qwen --continue".into(),
            extra_env_vars: vec![],
            supports_project_view: false,
            supports_sandbox_relocate: false,
        },
    ]
}

/// Alias for [`engines`] returning all registered engines.
pub fn all_engines() -> Vec<EngineInfo> {
    engines()
}

pub fn get_engine(key: &str) -> AppResult<EngineInfo> {
    engines()
        .into_iter()
        .find(|e| e.key == key)
        .ok_or_else(|| AppError::UnknownEngine(key.to_string()))
}

pub fn summarize_config(engine: &EngineInfo, text: &str) -> ConfigSummary {
    match engine.key.as_str() {
        "codex" => codex::summarize_codex(text),
        "claude" => claude::summarize_claude(text),
        "gemini" => gemini::summarize_gemini(text, "", false).0,
        "opencode" => opencode::summarize_opencode(text, "").0,
        "qwen" => qwen::summarize_qwen(text, "", false).0,
        _ => claude::summarize_claude(text),
    }
}

fn json_has_non_placeholder_credential(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::String(s) => {
            let t = s.trim();
            !t.is_empty() && t != "sk-REPLACE_ME" && !dotenv::is_masked_dotenv_value(t)
        }
        serde_json::Value::Object(map) => map.values().any(json_has_non_placeholder_credential),
        serde_json::Value::Array(arr) => arr.iter().any(json_has_non_placeholder_credential),
        _ => false,
    }
}

fn codex_has_auth(primary_text: &str, secondary: &Path) -> bool {
    if codex::read_credentials_store(primary_text)
        .is_some_and(|mode| !mode.eq_ignore_ascii_case("file"))
    {
        return true;
    }
    fs::read_to_string(secondary)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .is_some_and(|v| json_has_non_placeholder_credential(&v))
}

fn claude_has_auth(primary_text: &str, secondary: &Path) -> bool {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(primary_text) {
        if v.get("apiKeyHelper")
            .and_then(|x| x.as_str())
            .is_some_and(|s| !s.trim().is_empty())
        {
            return true;
        }
        if let Some(env) = v.get("env").and_then(|e| e.as_object()) {
            for k in ["ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_API_KEY"] {
                if env.get(k).and_then(|x| x.as_str()).is_some_and(|s| {
                    let t = s.trim();
                    !t.is_empty() && t != "sk-REPLACE_ME" && !dotenv::is_masked_dotenv_value(t)
                }) {
                    return true;
                }
            }
            for k in [
                "CLAUDE_CODE_USE_BEDROCK",
                "CLAUDE_CODE_USE_VERTEX",
                "CLAUDE_CODE_USE_FOUNDRY",
            ] {
                if env.get(k).and_then(|x| x.as_str()).is_some_and(|s| {
                    let t = s.trim();
                    !t.is_empty() && t != "0" && !t.eq_ignore_ascii_case("false")
                }) {
                    return true;
                }
            }
        }
    }
    fs::read_to_string(secondary)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .is_some_and(|v| json_has_non_placeholder_credential(&v))
}

/// Summarize a profile directory using both its primary config, secondary auth/env file,
/// and any engine-specific OAuth credential files. Returns `(summary, has_auth)`.
pub fn summarize_profile(engine: &EngineInfo, dir: &Path) -> (ConfigSummary, bool) {
    let primary = join_rel_path(dir, &engine.primary_file);
    let secondary = join_rel_path(dir, &engine.secondary_file);
    let primary_text = fs::read_to_string(&primary).unwrap_or_default();

    match engine.key.as_str() {
        "codex" => (
            codex::summarize_codex(&primary_text),
            codex_has_auth(&primary_text, &secondary),
        ),
        "claude" => (
            claude::summarize_claude(&primary_text),
            claude_has_auth(&primary_text, &secondary),
        ),
        "gemini" => {
            let env_text = fs::read_to_string(&secondary).unwrap_or_default();
            let has_oauth = join_rel_path(dir, ".gemini/oauth_creds.json").is_file();
            gemini::summarize_gemini(&primary_text, &env_text, has_oauth)
        }
        "opencode" => {
            let auth_text = fs::read_to_string(&secondary).unwrap_or_default();
            opencode::summarize_opencode(&primary_text, &auth_text)
        }
        "qwen" => {
            let env_text = fs::read_to_string(&secondary).unwrap_or_default();
            let has_oauth = dir.join("oauth_creds.json").is_file();
            qwen::summarize_qwen(&primary_text, &env_text, has_oauth)
        }
        _ => (
            claude::summarize_claude(&primary_text),
            claude_has_auth(&primary_text, &secondary),
        ),
    }
}

pub fn stub_primary(engine: &EngineInfo) -> String {
    match engine.key.as_str() {
        "codex" => codex::stub_primary(),
        "claude" => claude::stub_primary(),
        "gemini" => gemini::stub_primary(),
        "opencode" => opencode::stub_primary(),
        "qwen" => qwen::stub_primary(),
        _ => claude::stub_primary(),
    }
}

pub fn stub_secondary(engine: &EngineInfo) -> String {
    match engine.key.as_str() {
        "codex" => codex::stub_secondary(),
        "claude" => claude::stub_secondary(),
        "gemini" => gemini::stub_secondary(),
        "opencode" => opencode::stub_secondary(),
        "qwen" => qwen::stub_secondary(),
        _ => claude::stub_secondary(),
    }
}

/// Whether the target file for this engine typically holds API keys or OAuth tokens.
pub fn is_secret_file(engine: &EngineInfo, which: &str) -> bool {
    if which != "config" {
        return true; // auth.json / .credentials.json / .env / data/opencode/auth.json
    }
    // Claude stores ANTHROPIC_AUTH_TOKEN / ANTHROPIC_API_KEY in settings.json;
    // OpenCode may store provider.*.options.apiKey in opencode.json.
    matches!(engine.key.as_str(), "claude" | "opencode")
}

/// Host environment variables that can override or leak into an isolated profile for `engine_key`.
pub fn conflicting_env_vars(engine_key: &str) -> &'static [&'static str] {
    match engine_key {
        "codex" => &[
            "OPENAI_API_KEY",
            "OPENAI_BASE_URL",
            "OPENAI_ORG_ID",
            "OPENAI_PROJECT",
            "CODEX_API_KEY",
        ],
        "claude" => &[
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_AUTH_TOKEN",
            "ANTHROPIC_BASE_URL",
            "ANTHROPIC_MODEL",
            "ANTHROPIC_DEFAULT_OPUS_MODEL",
            "ANTHROPIC_DEFAULT_SONNET_MODEL",
            "ANTHROPIC_DEFAULT_HAIKU_MODEL",
            "CLAUDE_CODE_USE_BEDROCK",
            "CLAUDE_CODE_USE_VERTEX",
        ],
        "gemini" => &[
            "GEMINI_API_KEY",
            "GOOGLE_API_KEY",
            "GOOGLE_GEMINI_BASE_URL",
            "GEMINI_BASE_URL",
            "GEMINI_MODEL",
            "GOOGLE_APPLICATION_CREDENTIALS",
            "GEMINI_CLI_SYSTEM_SETTINGS_PATH",
        ],
        "opencode" => &[
            "OPENCODE_CONFIG",
            "OPENCODE_CONFIG_CONTENT",
            "OPENCODE_DB",
            "OPENAI_API_KEY",
            "ANTHROPIC_API_KEY",
            "GEMINI_API_KEY",
            "OPENROUTER_API_KEY",
        ],
        "qwen" => &[
            "DASHSCOPE_API_KEY",
            "DASHSCOPE_BASE_URL",
            "OPENAI_API_KEY",
            "OPENAI_BASE_URL",
            "OPENAI_MODEL",
            "QWEN_API_KEY",
            "QWEN_MODEL",
            "QWEN_CODE_SYSTEM_SETTINGS_PATH",
        ],
        _ => &[],
    }
}

/// Ordered list of environment variables injected when launching a profile for `engine`.
pub fn launch_env_vars(engine: &EngineInfo, profile_dir: &Path) -> Vec<(String, String)> {
    let primary_val = strip_verbatim_prefix(&profile_dir.display().to_string());
    let mut vars = vec![(engine.home_env.clone(), primary_val)];
    if engine.key == "opencode" {
        vars.push((
            "XDG_CONFIG_HOME".to_string(),
            strip_verbatim_prefix(&profile_dir.join("xdg-config").display().to_string()),
        ));
        vars.push((
            "XDG_DATA_HOME".to_string(),
            strip_verbatim_prefix(&profile_dir.join("data").display().to_string()),
        ));
        vars.push((
            "XDG_STATE_HOME".to_string(),
            strip_verbatim_prefix(&profile_dir.join("state").display().to_string()),
        ));
        vars.push((
            "XDG_CACHE_HOME".to_string(),
            strip_verbatim_prefix(&profile_dir.join("cache").display().to_string()),
        ));
    }
    vars
}

pub fn validate_file(engine_key: &str, which: &str, content: &str) -> AppResult<FileValidation> {
    let engine = get_engine(engine_key)?;
    let target_file = if which == "config" {
        engine.primary_file.as_str()
    } else {
        engine.secondary_file.as_str()
    };

    if target_file.ends_with(".toml") {
        Ok(codex::validate_toml(content))
    } else if target_file == ".env" || target_file.ends_with("/.env") {
        Ok(dotenv::validate_dotenv(content))
    } else if engine.key == "opencode" && which == "config" {
        Ok(opencode::validate_jsonc(content))
    } else {
        Ok(claude::validate_json(content))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engines_registry_exposes_all_five_in_exact_order() {
        let list = engines();
        let keys: Vec<&str> = list.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, vec!["codex", "claude", "gemini", "opencode", "qwen"]);

        let codex = &list[0];
        assert!(codex.supports_project_view);
        assert!(codex.supports_sandbox_relocate);
        assert_eq!(
            codex.session_files,
            vec!["session_index.jsonl", "history.jsonl"]
        );
        assert!(!codex
            .session_files
            .iter()
            .any(|f| f == ".codex-global-state.json"));

        let gemini = &list[2];
        assert_eq!(gemini.home_env, "GEMINI_CLI_HOME");
        assert_eq!(gemini.primary_file, ".gemini/settings.json");
        assert_eq!(gemini.secondary_file, ".gemini/.env");
        assert_eq!(gemini.session_dirs, vec![".gemini/tmp"]);

        let opencode = &list[3];
        assert_eq!(opencode.home_env, "OPENCODE_CONFIG_DIR");
        assert_eq!(
            opencode.extra_env_vars,
            vec![
                "XDG_CONFIG_HOME",
                "XDG_DATA_HOME",
                "XDG_STATE_HOME",
                "XDG_CACHE_HOME",
            ]
        );
        assert_eq!(opencode.primary_file, "opencode.json");
        assert_eq!(opencode.secondary_file, "data/opencode/auth.json");
        assert!(opencode.session_dirs.is_empty());

        let qwen = &list[4];
        assert_eq!(qwen.home_env, "QWEN_HOME");
        assert_eq!(qwen.primary_file, "settings.json");
        assert_eq!(qwen.secondary_file, ".env");
        assert_eq!(qwen.session_dirs, vec!["tmp"]);
    }

    #[test]
    fn conflicting_env_vars_and_opencode_launch_env_cover_all_engines() {
        assert!(conflicting_env_vars("codex").contains(&"OPENAI_API_KEY"));
        assert!(conflicting_env_vars("codex").contains(&"CODEX_API_KEY"));
        assert!(conflicting_env_vars("claude").contains(&"ANTHROPIC_API_KEY"));
        assert!(conflicting_env_vars("claude").contains(&"CLAUDE_CODE_USE_VERTEX"));
        assert!(conflicting_env_vars("gemini").contains(&"GEMINI_CLI_SYSTEM_SETTINGS_PATH"));
        assert!(conflicting_env_vars("opencode").contains(&"OPENCODE_DB"));
        assert!(conflicting_env_vars("qwen").contains(&"QWEN_CODE_SYSTEM_SETTINGS_PATH"));
        assert!(conflicting_env_vars("unknown").is_empty());

        let opencode = get_engine("opencode").unwrap();
        let prof = Path::new("/tmp/OpenCodeProfiles/zen");
        let vars = launch_env_vars(&opencode, prof);
        assert_eq!(
            vars,
            vec![
                (
                    "OPENCODE_CONFIG_DIR".into(),
                    strip_verbatim_prefix(&prof.display().to_string())
                ),
                (
                    "XDG_CONFIG_HOME".into(),
                    strip_verbatim_prefix(&prof.join("xdg-config").display().to_string())
                ),
                (
                    "XDG_DATA_HOME".into(),
                    strip_verbatim_prefix(&prof.join("data").display().to_string())
                ),
                (
                    "XDG_STATE_HOME".into(),
                    strip_verbatim_prefix(&prof.join("state").display().to_string())
                ),
                (
                    "XDG_CACHE_HOME".into(),
                    strip_verbatim_prefix(&prof.join("cache").display().to_string())
                ),
            ]
        );
    }

    #[test]
    fn validate_file_routes_toml_json_jsonc_and_env() {
        assert_eq!(
            validate_file("codex", "config", "model = \"gpt-5.4\"\n")
                .unwrap()
                .format,
            "toml"
        );
        assert_eq!(
            validate_file("gemini", "config", "{}").unwrap().format,
            "json"
        );
        let gem_env = validate_file("gemini", "auth", "GEMINI_API_KEY=abc\n").unwrap();
        assert!(gem_env.valid);
        assert_eq!(gem_env.format, "env");

        let qwen_env = validate_file("qwen", "auth", "BAD LINE").unwrap();
        assert!(!qwen_env.valid);
        assert_eq!(qwen_env.format, "env");

        let oc_cfg = validate_file(
            "opencode",
            "config",
            "{\n  // comment\n  \"model\": \"anthropic/claude-sonnet-4-5\",\n}\n",
        )
        .unwrap();
        assert!(oc_cfg.valid);
        assert_eq!(oc_cfg.format, "json");
    }
}
