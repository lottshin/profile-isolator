//! Qwen Code configuration parsing and stubs.
//!
//! Qwen Code resolves `$QWEN_HOME/settings.json`, `$QWEN_HOME/.env`,
//! and `$QWEN_HOME/oauth_creds.json`.

use super::claude::url_host;
use super::dotenv::parse_dotenv;
use super::ConfigSummary;

/// Extract model, provider, base URL, and auth availability for Qwen Code.
pub fn summarize_qwen(
    settings_text: &str,
    env_text: &str,
    has_oauth: bool,
) -> (ConfigSummary, bool) {
    let env_map = parse_dotenv(env_text);

    let mut model = String::new();
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(settings_text) {
        model = v
            .get("model")
            .and_then(|m| {
                m.get("name")
                    .and_then(|x| x.as_str())
                    .or_else(|| m.as_str())
            })
            .unwrap_or("")
            .trim()
            .to_string();
    }
    if model.is_empty() {
        model = env_map
            .get("OPENAI_MODEL")
            .filter(|s| !s.trim().is_empty())
            .or_else(|| env_map.get("QWEN_MODEL").filter(|s| !s.trim().is_empty()))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
    }

    let base_url = env_map
        .get("OPENAI_BASE_URL")
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            env_map
                .get("DASHSCOPE_BASE_URL")
                .filter(|s| !s.trim().is_empty())
        })
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    let host = url_host(&base_url);
    let provider = if host.is_empty() {
        "DashScope / Qwen".to_string()
    } else {
        host
    };

    let is_real = |v: &String| {
        let t = v.trim();
        !t.is_empty() && !super::dotenv::is_masked_dotenv_value(t)
    };
    let has_env_key = env_map.get("OPENAI_API_KEY").is_some_and(is_real)
        || env_map.get("DASHSCOPE_API_KEY").is_some_and(is_real)
        || env_map.get("QWEN_API_KEY").is_some_and(is_real);
    let has_auth = has_oauth || has_env_key;

    (
        ConfigSummary {
            model,
            provider: provider.clone(),
            provider_name: provider,
            base_url,
            has_catalog: false,
        },
        has_auth,
    )
}

pub fn stub_primary() -> String {
    "{\n  \"model\": {\n    \"name\": \"qwen3-coder-plus\"\n  }\n}\n".into()
}

pub fn stub_secondary() -> String {
    "DASHSCOPE_API_KEY=\n# OPENAI_API_KEY=\n# OPENAI_BASE_URL=\n".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarize_qwen_reads_settings_and_env() {
        let settings = r#"{ "model": { "name": "qwen3-coder-plus" } }"#;
        let env = "DASHSCOPE_API_KEY=sk-dash-12345\nOPENAI_BASE_URL=https://dashscope.aliyuncs.com/compatible-mode/v1\n";
        let (summary, has_auth) = summarize_qwen(settings, env, false);
        assert_eq!(summary.model, "qwen3-coder-plus");
        assert_eq!(
            summary.base_url,
            "https://dashscope.aliyuncs.com/compatible-mode/v1"
        );
        assert_eq!(summary.provider, "dashscope.aliyuncs.com");
        assert!(has_auth);
    }

    #[test]
    fn summarize_qwen_falls_back_to_env_model_and_oauth() {
        let settings = "{}";
        let env = "OPENAI_MODEL=qwen3-coder-flash\nDASHSCOPE_API_KEY=\n";
        let (summary, has_auth_no_oauth) = summarize_qwen(settings, env, false);
        assert_eq!(summary.model, "qwen3-coder-flash");
        assert_eq!(summary.provider, "DashScope / Qwen");
        assert!(!has_auth_no_oauth);

        let (_, has_auth_oauth) = summarize_qwen(settings, env, true);
        assert!(has_auth_oauth);
    }

    #[test]
    fn summarize_qwen_detects_qwen_api_key_and_dashscope_base_url() {
        let settings = r#"{ "model": "qwen-max" }"#;
        let env = "QWEN_API_KEY=qw-secret-999\nDASHSCOPE_BASE_URL=https://dashscope-intl.aliyuncs.com/compatible-mode/v1\n";
        let (summary, has_auth) = summarize_qwen(settings, env, false);
        assert_eq!(summary.model, "qwen-max");
        assert_eq!(summary.provider, "dashscope-intl.aliyuncs.com");
        assert!(has_auth);
    }
}
