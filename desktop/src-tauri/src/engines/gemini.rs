//! Gemini CLI configuration parsing and stubs.
//!
//! Gemini CLI resolves `$GEMINI_CLI_HOME/.gemini/settings.json`,
//! `$GEMINI_CLI_HOME/.gemini/.env`, and `$GEMINI_CLI_HOME/.gemini/oauth_creds.json`.

use super::claude::url_host;
use super::dotenv::parse_dotenv;
use super::ConfigSummary;

/// Extract model, provider, base URL, and auth availability for Gemini CLI.
pub fn summarize_gemini(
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
            .get("GEMINI_MODEL")
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
    }

    let base_url = env_map
        .get("GOOGLE_GEMINI_BASE_URL")
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            env_map
                .get("GEMINI_BASE_URL")
                .filter(|s| !s.trim().is_empty())
        })
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    let host = url_host(&base_url);
    let provider = if host.is_empty() {
        "Google Gemini".to_string()
    } else {
        host
    };

    let is_real = |v: &String| {
        let t = v.trim();
        !t.is_empty() && !super::dotenv::is_masked_dotenv_value(t)
    };
    let has_env_key = env_map.get("GEMINI_API_KEY").is_some_and(is_real)
        || env_map.get("GOOGLE_API_KEY").is_some_and(is_real);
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
    "{\n  \"model\": {\n    \"name\": \"gemini-2.5-pro\"\n  }\n}\n".into()
}

pub fn stub_secondary() -> String {
    "GEMINI_API_KEY=\n# GOOGLE_GEMINI_BASE_URL=\n".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarize_gemini_reads_settings_and_env() {
        let settings = r#"{ "model": { "name": "gemini-2.5-pro" } }"#;
        let env =
            "GEMINI_API_KEY=AIzaSy123456\nGOOGLE_GEMINI_BASE_URL=https://proxy.gemini.dev/v1beta\n";
        let (summary, has_auth) = summarize_gemini(settings, env, false);
        assert_eq!(summary.model, "gemini-2.5-pro");
        assert_eq!(summary.base_url, "https://proxy.gemini.dev/v1beta");
        assert_eq!(summary.provider, "proxy.gemini.dev");
        assert!(has_auth);
    }

    #[test]
    fn summarize_gemini_falls_back_to_env_model_and_oauth() {
        let settings = "{}";
        let env = "GEMINI_MODEL=gemini-2.5-flash\nGEMINI_API_KEY=\n";
        let (summary, has_auth_no_oauth) = summarize_gemini(settings, env, false);
        assert_eq!(summary.model, "gemini-2.5-flash");
        assert_eq!(summary.provider, "Google Gemini");
        assert!(!has_auth_no_oauth);

        let (_, has_auth_oauth) = summarize_gemini(settings, env, true);
        assert!(has_auth_oauth);
    }

    #[test]
    fn summarize_gemini_accepts_string_model_and_google_api_key() {
        let settings = r#"{ "model": "gemini-2.5-flash" }"#;
        let env = "GOOGLE_API_KEY=AIzaSyGoogleKey\n";
        let (summary, has_auth) = summarize_gemini(settings, env, false);
        assert_eq!(summary.model, "gemini-2.5-flash");
        assert_eq!(summary.provider, "Google Gemini");
        assert!(has_auth);
    }
}
