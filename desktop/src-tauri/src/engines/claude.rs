//! Claude Code configuration parsing, JSON validation, and stubs.

use super::ConfigSummary;
use crate::models::FileValidation;

/// Extract model and endpoint host from Claude Code `settings.json`.
pub fn summarize_claude(text: &str) -> ConfigSummary {
    let mut model = String::new();
    let mut base = String::new();

    if let Ok(v) = serde_json::from_str::<serde_json::Value>(text) {
        if let Some(env) = v.get("env") {
            model = env
                .get("ANTHROPIC_MODEL")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            if model.is_empty() {
                let name = env
                    .get("ANTHROPIC_DEFAULT_OPUS_MODEL_NAME")
                    .or_else(|| env.get("ANTHROPIC_DEFAULT_SONNET_MODEL_NAME"))
                    .or_else(|| env.get("ANTHROPIC_DEFAULT_HAIKU_MODEL_NAME"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("");
                let id = env
                    .get("ANTHROPIC_DEFAULT_OPUS_MODEL")
                    .or_else(|| env.get("ANTHROPIC_DEFAULT_SONNET_MODEL"))
                    .or_else(|| env.get("ANTHROPIC_DEFAULT_HAIKU_MODEL"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("");
                model = if !name.is_empty() && !id.is_empty() {
                    format!("{name} ({id})")
                } else if !id.is_empty() {
                    id.to_string()
                } else {
                    name.to_string()
                };
            }
            if model.is_empty() {
                model = v
                    .get("model")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();
            }
            base = env
                .get("ANTHROPIC_BASE_URL")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
        } else {
            model = v
                .get("model")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
        }
    }

    let host = url_host(&base);
    ConfigSummary {
        model,
        provider: host.clone(),
        provider_name: host,
        base_url: base,
        has_catalog: false,
    }
}

pub fn url_host(url: &str) -> String {
    if url.is_empty() {
        return String::new();
    }
    let s = url
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    s.split('/').next().unwrap_or("").to_string()
}

/// Validate JSON syntax and return 1-based line and column on error.
pub fn validate_json(content: &str) -> FileValidation {
    match serde_json::from_str::<serde_json::Value>(content) {
        Ok(_) => FileValidation {
            valid: true,
            format: "json".into(),
            error: None,
            line: None,
            column: None,
        },
        Err(err) => FileValidation {
            valid: false,
            format: "json".into(),
            error: Some(err.to_string()),
            line: Some(err.line()),
            column: Some(err.column()),
        },
    }
}

pub fn stub_primary() -> String {
    r#"{
  "env": {
    "ANTHROPIC_BASE_URL": "https://api.example.com",
    "ANTHROPIC_AUTH_TOKEN": "sk-REPLACE_ME",
    "ANTHROPIC_MODEL": "claude-sonnet-4-6"
  }
}
"#
    .into()
}

pub fn stub_secondary() -> String {
    "{}\n".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarize_claude_reads_env_and_fallback_models() {
        let cfg = r#"{
          "env": {
            "ANTHROPIC_BASE_URL": "https://proxy.acme.dev/v1",
            "ANTHROPIC_DEFAULT_SONNET_MODEL": "claude-sonnet-4-6",
            "ANTHROPIC_DEFAULT_SONNET_MODEL_NAME": "Sonnet 4.6"
          }
        }"#;
        let s = summarize_claude(cfg);
        assert_eq!(s.model, "Sonnet 4.6 (claude-sonnet-4-6)");
        assert_eq!(s.provider, "proxy.acme.dev");
        assert_eq!(s.base_url, "https://proxy.acme.dev/v1");
    }

    #[test]
    fn validate_json_detects_syntax_error() {
        assert!(validate_json(r#"{"ok": true}"#).valid);
        let bad = validate_json("{\n  \"a\": 1,\n}");
        assert!(!bad.valid);
        assert_eq!(bad.format, "json");
        assert_eq!(bad.line, Some(3));
    }
}
