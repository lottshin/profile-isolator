//! Codex CLI configuration parsing, sanitization, TOML validation, and stubs.

use super::ConfigSummary;
use crate::models::FileValidation;
use regex::Regex;
use std::sync::LazyLock;

static RE_MODEL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*model\s*=\s*"([^"]+)""#).unwrap());
static RE_PROVIDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*model_provider\s*=\s*"([^"]+)""#).unwrap());
static RE_BASE_URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*base_url\s*=\s*"([^"]+)""#).unwrap());
static RE_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*name\s*=\s*"([^"]+)""#).unwrap());
static RE_CATALOG_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*model_catalog_json\s*=").unwrap());
static RE_CRED_STORE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*cli_auth_credentials_store\s*=\s*"([^"]+)""#).unwrap());

fn re_first(re: &Regex, text: &str) -> String {
    re.captures(text)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_default()
}

/// Extract `cli_auth_credentials_store` from Codex `config.toml` if configured.
pub fn read_credentials_store(text: &str) -> Option<String> {
    if let Ok(val) = toml::from_str::<toml::Value>(text) {
        if let Some(s) = val
            .get("cli_auth_credentials_store")
            .and_then(|v| v.as_str())
        {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
        return None;
    }
    let fallback = re_first(&RE_CRED_STORE, text);
    if fallback.is_empty() {
        None
    } else {
        Some(fallback)
    }
}

/// Extract model, provider, provider display name, and base URL from Codex `config.toml`.
/// Uses structured TOML parsing when valid, falling back to regex so work-in-progress edits stay readable.
pub fn summarize_codex(text: &str) -> ConfigSummary {
    let has_catalog = text.contains("model_catalog_json");
    if let Ok(val) = toml::from_str::<toml::Value>(text) {
        let model = val
            .get("model")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let provider = val
            .get("model_provider")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let provider_table = val
            .get("model_providers")
            .and_then(|v| v.as_table())
            .and_then(|tbl| {
                if !provider.is_empty() {
                    tbl.get(&provider)
                        .and_then(|v| v.as_table())
                        .or_else(|| tbl.values().find_map(|v| v.as_table()))
                } else {
                    tbl.values().find_map(|v| v.as_table())
                }
            });

        let provider_name = provider_table
            .and_then(|t| t.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let base_url = provider_table
            .and_then(|t| t.get("base_url"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        return ConfigSummary {
            model,
            provider,
            provider_name,
            base_url,
            has_catalog,
        };
    }

    ConfigSummary {
        model: re_first(&RE_MODEL, text),
        provider: re_first(&RE_PROVIDER, text),
        provider_name: re_first(&RE_NAME, text),
        base_url: re_first(&RE_BASE_URL, text),
        has_catalog,
    }
}

/// Strip `model_catalog_json = ...` lines from Codex `config.toml`.
pub fn sanitize_codex(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        if RE_CATALOG_LINE.is_match(line) {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(line);
    }
    if text.ends_with('\n') && !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Validate TOML syntax and compute 1-based line/column for errors.
pub fn validate_toml(content: &str) -> FileValidation {
    match toml::from_str::<toml::Value>(content) {
        Ok(_) => FileValidation {
            valid: true,
            format: "toml".into(),
            error: None,
            line: None,
            column: None,
        },
        Err(err) => {
            let (line, column) = err
                .span()
                .map(|span| byte_offset_to_line_col(content, span.start))
                .map(|(l, c)| (Some(l), Some(c)))
                .unwrap_or((None, None));
            FileValidation {
                valid: false,
                format: "toml".into(),
                error: Some(err.message().to_string()),
                line,
                column,
            }
        }
    }
}

fn byte_offset_to_line_col(text: &str, offset: usize) -> (usize, usize) {
    let clamped = offset.min(text.len());
    let prefix = &text[..clamped];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
    let last_nl = prefix.rfind('\n').map(|i| i + 1).unwrap_or(0);
    let col = prefix[last_nl..].chars().count() + 1;
    (line, col)
}

pub fn stub_primary() -> String {
    r#"# Codex profile config - edit me
cli_auth_credentials_store = "file"

# model_provider = "custom"
# model = "gpt-5.4"
# model_reasoning_effort = "high"
#
# [model_providers.custom]
# name = "MyProvider"
# wire_api = "responses"
# base_url = "https://api.example.com/v1"
# requires_openai_auth = true
"#
    .into()
}

pub fn stub_secondary() -> String {
    "{\n  \"OPENAI_API_KEY\": \"sk-REPLACE_ME\"\n}\n".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarize_parses_structured_toml_with_multiple_providers() {
        let cfg = r#"
model_provider = "openrouter"
model = "gpt-5.4"

[model_providers.other]
name = "Other"
base_url = "https://other.invalid/v1"

[model_providers.openrouter]
name = "OpenRouter"
base_url = "https://openrouter.ai/api/v1"
"#;
        let s = summarize_codex(cfg);
        assert_eq!(s.model, "gpt-5.4");
        assert_eq!(s.provider, "openrouter");
        assert_eq!(s.provider_name, "OpenRouter");
        assert_eq!(s.base_url, "https://openrouter.ai/api/v1");
        assert!(!s.has_catalog);
    }

    #[test]
    fn sanitize_codex_strips_model_catalog_json() {
        let raw = "model = \"gpt-5.4\"\n  model_catalog_json = \"/tmp/cat.json\"\nwire_api = \"responses\"\n";
        let cleaned = sanitize_codex(raw);
        assert!(!cleaned.contains("model_catalog_json"));
        assert_eq!(cleaned, "model = \"gpt-5.4\"\nwire_api = \"responses\"\n");
    }

    #[test]
    fn validate_toml_reports_valid_and_error_location() {
        assert!(validate_toml("model = \"gpt-5.4\"\n").valid);
        let bad = validate_toml("model = \"gpt-5.4\"\nbad = [1, 2\n");
        assert!(!bad.valid);
        assert_eq!(bad.format, "toml");
        assert!(bad.error.is_some());
        assert!(bad.line.is_some());
    }

    #[test]
    fn stub_primary_enforces_file_credentials_store() {
        let stub = stub_primary();
        assert!(validate_toml(&stub).valid);
        assert_eq!(read_credentials_store(&stub).as_deref(), Some("file"));
        assert_eq!(
            read_credentials_store("cli_auth_credentials_store = \"keyring\"\n").as_deref(),
            Some("keyring")
        );
        assert_eq!(
            read_credentials_store("cli_auth_credentials_store = \"auto\"\n").as_deref(),
            Some("auto")
        );
        assert_eq!(read_credentials_store("model = \"gpt-5.4\"\n"), None);
    }
}
