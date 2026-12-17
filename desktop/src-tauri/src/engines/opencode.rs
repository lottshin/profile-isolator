//! OpenCode configuration parsing (JSON / JSONC), validation, and stubs.
//!
//! OpenCode isolates config via `OPENCODE_CONFIG_DIR` (`opencode.json`) and
//! credentials + SQLite DB via `XDG_DATA_HOME` (`data/opencode/auth.json`, `data/opencode/opencode.db`).

use super::claude::url_host;
use super::ConfigSummary;
use crate::models::FileValidation;

/// Strip JSONC `//` line comments, `/* ... */` block comments, and trailing commas
/// outside quoted string literals (preserving newlines for accurate error lines).
pub fn strip_jsonc(input: &str) -> String {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut no_comments = String::with_capacity(len);
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;

    while i < len {
        let ch = input[i..].chars().next().unwrap();
        let ch_len = ch.len_utf8();

        if in_string {
            no_comments.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            i += ch_len;
            continue;
        }

        if ch == '"' {
            in_string = true;
            no_comments.push(ch);
            i += ch_len;
            continue;
        }

        if ch == '/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        if ch == '/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i < len {
                if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    i += 2;
                    break;
                }
                if bytes[i] == b'\n' {
                    no_comments.push('\n');
                }
                i += 1;
            }
            continue;
        }

        no_comments.push(ch);
        i += ch_len;
    }

    // Second pass: strip trailing commas before `}` or `]` outside strings
    let nb = no_comments.as_bytes();
    let nlen = nb.len();
    let mut out = String::with_capacity(nlen);
    let mut j = 0;
    in_string = false;
    escaped = false;

    while j < nlen {
        let ch = no_comments[j..].chars().next().unwrap();
        let ch_len = ch.len_utf8();

        if in_string {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            j += ch_len;
            continue;
        }

        if ch == '"' {
            in_string = true;
            out.push(ch);
            j += ch_len;
            continue;
        }

        if ch == ',' {
            let mut k = j + 1;
            while k < nlen && nb[k].is_ascii_whitespace() {
                k += 1;
            }
            if k < nlen && (nb[k] == b'}' || nb[k] == b']') {
                j += 1;
                continue;
            }
        }

        out.push(ch);
        j += ch_len;
    }

    out
}

/// Validate OpenCode JSON/JSONC syntax and return `format: "json"`.
pub fn validate_jsonc(content: &str) -> FileValidation {
    let cleaned = strip_jsonc(content);
    match serde_json::from_str::<serde_json::Value>(&cleaned) {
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

/// Extract model, provider, base URL, and auth availability for OpenCode.
pub fn summarize_opencode(config_text: &str, auth_text: &str) -> (ConfigSummary, bool) {
    let mut model = String::new();
    let mut provider = String::new();
    let mut provider_name = String::new();
    let mut base_url = String::new();
    let mut config_has_api_key = false;

    let cleaned = strip_jsonc(config_text);
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&cleaned) {
        model = v
            .get("model")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();

        let model_prefix = model
            .split_once('/')
            .map(|(p, _)| p.trim().to_string())
            .unwrap_or_default();

        if let Some(providers) = v.get("provider").and_then(|p| p.as_object()) {
            let selected = if !model_prefix.is_empty() && providers.contains_key(&model_prefix) {
                providers.get(&model_prefix).map(|val| (&model_prefix, val))
            } else {
                providers.iter().next()
            };

            if let Some((pkey, pval)) = selected {
                provider = pkey.clone();
                provider_name = pval
                    .get("name")
                    .and_then(|x| x.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| pkey.clone());

                if let Some(opts) = pval.get("options") {
                    base_url = opts
                        .get("baseURL")
                        .or_else(|| opts.get("baseUrl"))
                        .or_else(|| opts.get("base_url"))
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                }
            }
        }

        if provider.is_empty() && !model_prefix.is_empty() {
            provider = model_prefix;
            provider_name = provider.clone();
        }
        if provider.is_empty() && !base_url.is_empty() {
            let host = url_host(&base_url);
            provider = host.clone();
            provider_name = host;
        }

        config_has_api_key = json_contains_api_key(&v);
    }

    let auth_has_secret = serde_json::from_str::<serde_json::Value>(auth_text)
        .map(|v| json_auth_has_credential(&v))
        .unwrap_or(false);

    let has_auth = auth_has_secret || config_has_api_key;

    (
        ConfigSummary {
            model,
            provider,
            provider_name,
            base_url,
            has_catalog: false,
        },
        has_auth,
    )
}

fn is_unmasked_non_empty(s: &str) -> bool {
    let t = s.trim();
    !t.is_empty() && !super::dotenv::is_masked_dotenv_value(t)
}

fn json_contains_api_key(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Object(map) => {
            for (k, val) in map {
                if (k.eq_ignore_ascii_case("apiKey") || k.eq_ignore_ascii_case("api_key"))
                    && val.as_str().is_some_and(is_unmasked_non_empty)
                {
                    return true;
                }
                if json_contains_api_key(val) {
                    return true;
                }
            }
            false
        }
        serde_json::Value::Array(arr) => arr.iter().any(json_contains_api_key),
        _ => false,
    }
}

fn is_auth_value_field(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "key"
            | "apikey"
            | "api_key"
            | "token"
            | "access"
            | "accesstoken"
            | "access_token"
            | "refresh"
            | "refreshtoken"
            | "refresh_token"
            | "secret"
            | "password"
    ) || lower.ends_with("_key")
        || lower.ends_with("_token")
        || lower.ends_with("_secret")
}

fn json_auth_has_credential(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Object(map) => {
            for (k, val) in map {
                if is_auth_value_field(k) && val.as_str().is_some_and(is_unmasked_non_empty) {
                    return true;
                }
                if json_auth_has_credential(val) {
                    return true;
                }
            }
            false
        }
        serde_json::Value::Array(arr) => arr.iter().any(json_auth_has_credential),
        _ => false,
    }
}

pub fn stub_primary() -> String {
    "{\n  \"$schema\": \"https://opencode.ai/config.json\",\n  \"model\": \"anthropic/claude-sonnet-4-5\"\n}\n".into()
}

pub fn stub_secondary() -> String {
    "{}\n".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_jsonc_preserves_urls_and_strips_comments_and_trailing_commas() {
        let jsonc = r#"{
          // OpenCode schema URL must survive
          "$schema": "https://opencode.ai/config.json",
          /* Block comment */
          "model": "openrouter/anthropic/claude-sonnet-4-5",
          "provider": {
            "openrouter": {
              "options": {
                "baseURL": "https://openrouter.ai/api/v1",
              },
            },
          },
        }"#;
        let v = validate_jsonc(jsonc);
        assert!(v.valid, "expected valid jsonc, got {:?}", v.error);
        assert_eq!(v.format, "json");

        let (s, has_auth) = summarize_opencode(jsonc, "{}");
        assert_eq!(s.model, "openrouter/anthropic/claude-sonnet-4-5");
        assert_eq!(s.provider, "openrouter");
        assert_eq!(s.base_url, "https://openrouter.ai/api/v1");
        assert!(!has_auth);
    }

    #[test]
    fn summarize_opencode_detects_auth_from_auth_json_or_config_apikey() {
        let cfg = r#"{
          "model": "anthropic/claude-sonnet-4-5"
        }"#;
        let auth_api = r#"{ "anthropic": { "type": "api", "key": "sk-ant-123456" } }"#;
        let (s, has_auth) = summarize_opencode(cfg, auth_api);
        assert_eq!(s.model, "anthropic/claude-sonnet-4-5");
        assert_eq!(s.provider, "anthropic");
        assert!(has_auth);

        let auth_empty_key = r#"{ "anthropic": { "type": "api", "key": "" } }"#;
        let (_, has_auth_empty) = summarize_opencode(cfg, auth_empty_key);
        assert!(!has_auth_empty);

        let cfg_with_key = r#"{
          "model": "custom/my-model",
          "provider": {
            "custom": {
              "name": "My Proxy",
              "options": {
                "baseURL": "https://proxy.acme.dev/v1",
                "apiKey": "sk-custom-999"
              }
            }
          }
        }"#;
        let (s2, has_auth2) = summarize_opencode(cfg_with_key, "{}");
        assert_eq!(s2.provider, "custom");
        assert_eq!(s2.provider_name, "My Proxy");
        assert_eq!(s2.base_url, "https://proxy.acme.dev/v1");
        assert!(has_auth2);
    }
}
