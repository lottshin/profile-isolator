//! Secret masking and safe file writing (with Unix 0600 permissions for credential files).

use super::dotenv::{
    find_dotenv_masked_overwrite, has_masked_dotenv_secret, has_real_dotenv_secret,
    is_masked_dotenv_value, is_secret_env_key, mask_dotenv_secrets,
    merge_dotenv_preserving_secrets, strip_masked_dotenv_secrets,
};
use super::opencode::strip_jsonc;
use crate::error::AppResult;
use crate::platform::fs_link::write_file_atomic;
use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;

static RE_JSON_SECRETS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)("(?:[A-Z0-9_]*(?:API_KEY|APIKEY|AUTH_TOKEN|ACCESS_KEY|SECRET_KEY|TOKEN|SECRET|PASSWORD|PASSWD|PASSPHRASE)|accessToken|refreshToken|apiKey|api_key|apikey|auth_token|bearer_token|token|secret|password|passwd|passphrase|authorization|x-api-key|x-goog-api-key|cookie|key|access|refresh)"\s*:\s*")([^"]{4})[^"]*(")"#,
    )
    .unwrap()
});

static RE_TOML_SECRETS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?im)^(\s*(?:(?:api_key|openai_api_key|apikey|auth_token|bearer_token|authorization|x-api-key|x-goog-api-key|cookie|passwd|passphrase)|"(?:api_key|openai_api_key|apikey|auth_token|bearer_token|authorization|x-api-key|x-goog-api-key|cookie|passwd|passphrase)")\s*=\s*")([^"]{4})[^"]*(")"#,
    )
    .unwrap()
});

static RE_URL_CREDENTIALS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)([a-z][a-z0-9+.-]*://)([^/\s?#]+)@").unwrap());

/// Variant of `RE_URL_CREDENTIALS` that stops at quotes/backticks so redacting free-form
/// JSON/TOML/dotenv text never spans across adjacent string literals.
static RE_TEXT_URL_CREDENTIALS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)([a-z][a-z0-9+.-]*://)([^/\s?#"'`]+)@"#).unwrap());

/// Returns `true` if `val` contains an embedded `scheme://userinfo@host` authority.
pub fn has_url_credentials(val: &str) -> bool {
    RE_URL_CREDENTIALS.is_match(val)
}

/// Replace `scheme://user:pass@host` (or `scheme://user@host`) with `scheme://***:***@host`.
pub fn redact_url_credentials(val: &str) -> String {
    RE_URL_CREDENTIALS
        .replace_all(val, "${1}***:***@")
        .into_owned()
}

/// Strip query string and fragment and redact embedded `userinfo@` credentials for safe display.
pub fn sanitize_url_for_display(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let without_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    redact_url_credentials(without_query)
}

/// Returns `true` if an environment variable should be treated as sensitive (secret name or URL with credentials).
pub fn is_sensitive_env_entry(key: &str, val: &str) -> bool {
    is_secret_env_key(key) || has_url_credentials(val)
}

/// Returns `true` if `val` is a masked secret placeholder or contains redacted URL credentials.
pub fn is_redacted_env_value(val: &str) -> bool {
    is_masked_dotenv_value(val) || val.contains("://***:***@")
}

/// Mask a single secret environment variable value with a 4-char prefix (or bullets if 4 chars or shorter).
pub fn mask_env_secret_value(val: &str) -> String {
    let trimmed = val.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if is_masked_dotenv_value(trimmed) {
        return trimmed.to_string();
    }
    if trimmed.chars().count() <= 4 {
        "••••••••".to_string()
    } else {
        let p4: String = trimmed.chars().take(4).collect();
        format!("{p4}...")
    }
}

/// Mask API keys, OAuth tokens, and embedded URL credentials in JSON/TOML/`.env` configuration text
/// while retaining a 4-char prefix for key values and keeping JSON/TOML structure valid.
pub fn mask_secret(_engine_key: &str, text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let out = RE_JSON_SECRETS.replace_all(text, r#"$1$2...$3"#);
    let out = RE_TOML_SECRETS.replace_all(&out, r#"$1$2...$3"#);
    let out = RE_TEXT_URL_CREDENTIALS.replace_all(&out, "${1}***:***@");
    mask_dotenv_secrets(&out)
}

/// Check whether `incoming` replaces a real secret present in `existing` with its
/// `mask_secret` placeholder (`<prefix4>...`).
///
/// Returns `Some(placeholder)` if an accidental masked overwrite is detected, preventing
/// callers from clobbering real API keys/tokens with masked preview text.
pub fn find_masked_secret_overwrite(existing: &str, incoming: &str) -> Option<String> {
    if existing.is_empty() || incoming.is_empty() {
        return None;
    }

    // Check JSON secret fields
    for cap in RE_JSON_SECRETS.captures_iter(existing) {
        let Some(full) = cap.get(0) else { continue };
        let Some(head) = cap.get(1) else { continue };
        let Some(prefix) = cap.get(2) else { continue };
        let Some(tail) = cap.get(3) else { continue };
        let masked_pair = format!("{}{}...{}", head.as_str(), prefix.as_str(), tail.as_str());
        // Only guard when the existing value was NOT already a masked placeholder
        if full.as_str() != masked_pair && incoming.contains(&masked_pair) {
            return Some(format!("{}...", prefix.as_str()));
        }
    }

    // Check TOML secret fields
    for cap in RE_TOML_SECRETS.captures_iter(existing) {
        let Some(full) = cap.get(0) else { continue };
        let Some(head) = cap.get(1) else { continue };
        let Some(prefix) = cap.get(2) else { continue };
        let Some(tail) = cap.get(3) else { continue };
        let masked_pair = format!("{}{}...{}", head.as_str(), prefix.as_str(), tail.as_str());
        if full.as_str() != masked_pair && incoming.contains(&masked_pair) {
            return Some(format!("{}...", prefix.as_str()));
        }
    }

    // Check `.env` secret fields
    if let Some(placeholder) = find_dotenv_masked_overwrite(existing, incoming) {
        return Some(placeholder);
    }

    None
}

fn any_regex_secret_matching(text: &str, pred: fn(&str) -> bool) -> bool {
    for re in [&*RE_JSON_SECRETS, &*RE_TOML_SECRETS] {
        for cap in re.captures_iter(text) {
            let (Some(prefix), Some(tail)) = (cap.get(2), cap.get(3)) else {
                continue;
            };
            let val = &text[prefix.start()..tail.start()];
            if pred(val) {
                return true;
            }
        }
    }
    false
}

/// Returns `true` if `text` contains any secret field set to a masked placeholder (`<4 chars>...`
/// or `••••••••`), regardless of which 4-character prefix it carries.
pub fn has_masked_secret_placeholder(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    any_regex_secret_matching(text, is_masked_dotenv_value) || has_masked_dotenv_secret(text)
}

/// Returns `true` if `text` contains any secret field holding a non-empty, unmasked value.
pub fn has_real_secret(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    let is_real = |val: &str| {
        let trimmed = val.trim();
        !trimmed.is_empty() && !is_masked_dotenv_value(trimmed)
    };
    any_regex_secret_matching(text, is_real) || has_real_dotenv_secret(text)
}

pub fn is_json_secret_key(key: &str) -> bool {
    is_secret_env_key(key)
        || matches!(
            key.trim().to_ascii_lowercase().as_str(),
            "accesstoken"
                | "refreshtoken"
                | "apikey"
                | "api_key"
                | "auth_token"
                | "bearer_token"
                | "authorization"
                | "x-api-key"
                | "x-goog-api-key"
                | "cookie"
                | "token"
                | "secret"
                | "password"
                | "passwd"
                | "passphrase"
                | "key"
                | "access"
                | "refresh"
        )
}

fn is_real_secret_str(val: &str) -> bool {
    let trimmed = val.trim();
    !trimmed.is_empty() && trimmed != "sk-REPLACE_ME" && !is_masked_dotenv_value(trimmed)
}

fn strip_masked_json_value(val: &mut serde_json::Value, parent_key: Option<&str>) -> bool {
    let mut changed = false;
    let remove_when_masked = matches!(parent_key, Some("env" | "options"));
    match val {
        serde_json::Value::Object(map) => {
            let mut to_remove = Vec::new();
            for (k, child) in map.iter_mut() {
                if let serde_json::Value::String(s) = child {
                    if is_json_secret_key(k) && is_masked_dotenv_value(s) {
                        if remove_when_masked {
                            to_remove.push(k.clone());
                        } else {
                            s.clear();
                        }
                        changed = true;
                        continue;
                    }
                }
                if strip_masked_json_value(child, Some(k.as_str())) {
                    changed = true;
                }
            }
            for k in to_remove {
                map.remove(&k);
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                if strip_masked_json_value(item, None) {
                    changed = true;
                }
            }
        }
        _ => {}
    }
    changed
}

fn json_object_has_real_secret(val: &serde_json::Value) -> bool {
    match val {
        serde_json::Value::Object(map) => map.iter().any(|(k, v)| match v {
            serde_json::Value::String(s) => is_json_secret_key(k) && is_real_secret_str(s),
            serde_json::Value::Object(_) | serde_json::Value::Array(_) => {
                json_object_has_real_secret(v)
            }
            _ => false,
        }),
        serde_json::Value::Array(arr) => arr.iter().any(json_object_has_real_secret),
        _ => false,
    }
}

fn restore_real_json_secrets(existing: &serde_json::Value, incoming: &mut serde_json::Value) {
    let (serde_json::Value::Object(ex_map), serde_json::Value::Object(inc_map)) =
        (existing, incoming)
    else {
        return;
    };

    for (k, ex_child) in ex_map {
        match ex_child {
            serde_json::Value::String(s) if is_json_secret_key(k) && is_real_secret_str(s) => {
                let inc_already_real = inc_map
                    .get(k)
                    .and_then(|v| v.as_str())
                    .is_some_and(is_real_secret_str);
                if !inc_already_real {
                    inc_map.insert(k.clone(), serde_json::Value::String(s.clone()));
                }
            }
            serde_json::Value::Object(_) if json_object_has_real_secret(ex_child) => {
                if let Some(inc_child) = inc_map.get_mut(k) {
                    if inc_child.is_object() {
                        restore_real_json_secrets(ex_child, inc_child);
                    }
                } else if k == "env" {
                    let mut env_obj = serde_json::Value::Object(serde_json::Map::new());
                    restore_real_json_secrets(ex_child, &mut env_obj);
                    inc_map.insert(k.clone(), env_obj);
                }
            }
            _ => {}
        }
    }
}

/// Strip masked secret placeholders (`<4 chars>...` / `••••••••`) from redacted backup content
/// before writing a new profile to disk so unconfigured profiles never display fake keys or false
/// `Configured` status.
pub fn strip_masked_secrets(engine_key: &str, which: &str, text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    if matches!(engine_key, "gemini" | "qwen") && which != "config" {
        return strip_masked_dotenv_secrets(text);
    }
    if engine_key == "codex" && which == "config" {
        return RE_TOML_SECRETS
            .replace_all(text, |caps: &regex::Captures<'_>| {
                let full = &caps[0];
                let head = &caps[1];
                let tail = &caps[3];
                let val_start = caps.get(2).map_or(0, |m| m.start()) - caps.get(0).unwrap().start();
                let val_end = caps.get(3).map_or(0, |m| m.start()) - caps.get(0).unwrap().start();
                if is_masked_dotenv_value(&full[val_start..val_end]) {
                    format!("{head}{tail}")
                } else {
                    full.to_string()
                }
            })
            .into_owned();
    }

    let cleaned = strip_jsonc(text);
    if let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&cleaned) {
        if strip_masked_json_value(&mut val, None) {
            if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                return format!("{pretty}\n");
            }
        }
        return text.to_string();
    }

    RE_JSON_SECRETS
        .replace_all(text, |caps: &regex::Captures<'_>| {
            let full = &caps[0];
            let head = &caps[1];
            let tail = &caps[3];
            let val_start = caps.get(2).map_or(0, |m| m.start()) - caps.get(0).unwrap().start();
            let val_end = caps.get(3).map_or(0, |m| m.start()) - caps.get(0).unwrap().start();
            if is_masked_dotenv_value(&full[val_start..val_end]) {
                format!("{head}{tail}")
            } else {
                full.to_string()
            }
        })
        .into_owned()
}

/// Resolve the content to write when overwriting an existing profile file during a `"redacted"`
/// backup import.
///
/// - For mixed config+secret files (Claude `settings.json`, OpenCode `opencode.json`, Gemini/Qwen
///   `.env`), updates non-secret settings (such as `Model` and `Base URL`) while restoring all
///   real secret values from `existing`.
/// - For pure credential files (`auth.json`, `.credentials.json`), returns `None` when `existing`
///   already holds real credentials so exact formatting and OAuth tokens stay untouched.
pub fn merge_redacted_secrets(
    engine_key: &str,
    which: &str,
    existing: &str,
    incoming: &str,
) -> Option<String> {
    if !has_real_secret(existing) {
        return Some(strip_masked_secrets(engine_key, which, incoming));
    }

    if matches!(engine_key, "gemini" | "qwen") && which != "config" {
        return Some(merge_dotenv_preserving_secrets(existing, incoming));
    }

    if matches!(engine_key, "claude" | "opencode") && which == "config" {
        let ex_clean = strip_jsonc(existing);
        let inc_clean = strip_jsonc(incoming);
        let (Ok(ex_val), Ok(mut inc_val)) = (
            serde_json::from_str::<serde_json::Value>(&ex_clean),
            serde_json::from_str::<serde_json::Value>(&inc_clean),
        ) else {
            return None;
        };
        if !ex_val.is_object() || !inc_val.is_object() {
            return None;
        }
        // Restore matching real secrets in-place first (preserving original key order),
        // then strip any remaining un-restored masked placeholders.
        restore_real_json_secrets(&ex_val, &mut inc_val);
        strip_masked_json_value(&mut inc_val, None);
        return serde_json::to_string_pretty(&inc_val)
            .ok()
            .map(|s| format!("{s}\n"));
    }

    if has_masked_secret_placeholder(incoming) || !has_real_secret(incoming) {
        return None;
    }
    Some(incoming.to_string())
}

/// Atomically write UTF-8 text to a file, creating parent directories if needed.
pub fn write_text(path: &Path, content: &str) -> AppResult<()> {
    write_file_atomic(path, content.as_bytes(), false)
}

/// Atomically write UTF-8 text containing secrets, enforcing owner-only (`0600`) permissions on Unix.
pub fn write_secret_text(path: &Path, content: &str) -> AppResult<()> {
    write_file_atomic(path, content.as_bytes(), true)
}

/// Restrict file permissions to `0600` (rw-------) on Unix systems.
pub fn restrict_file_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o600);
            let _ = std::fs::set_permissions(path, perms);
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_json_and_toml_secrets() {
        let json =
            r#"{"OPENAI_API_KEY": "sk-proj-1234567890", "ANTHROPIC_AUTH_TOKEN": "tok-abcdef"}"#;
        let masked = mask_secret("codex", json);
        assert!(masked.contains(r#""OPENAI_API_KEY": "sk-p...""#));
        assert!(masked.contains(r#""ANTHROPIC_AUTH_TOKEN": "tok-...""#));
        assert!(!masked.contains("1234567890"));
        assert!(!masked.contains("abcdef"));

        let toml = "api_key = \"sk-secret-9999\"\nmodel = \"gpt-5.4\"\n";
        let masked_toml = mask_secret("codex", toml);
        assert!(masked_toml.contains("api_key = \"sk-s...\""));
        assert!(masked_toml.contains("model = \"gpt-5.4\""));
    }

    #[test]
    fn detects_masked_placeholder_overwrite_without_false_positives() {
        let existing = r#"{"OPENAI_API_KEY": "sk-proj-1234567890", "model": "gpt-5.4"}"#;
        let masked = mask_secret("codex", existing);
        assert_eq!(
            find_masked_secret_overwrite(existing, &masked).as_deref(),
            Some("sk-p...")
        );

        // Editing an unrelated field inside a masked buffer is still caught
        let edited_masked = masked.replace("gpt-5.4", "gpt-5.5");
        assert!(find_masked_secret_overwrite(existing, &edited_masked).is_some());

        // Legitimate new API key is allowed
        let real_update = r#"{"OPENAI_API_KEY": "sk-proj-NEWKEY9999", "model": "gpt-5.4"}"#;
        assert!(find_masked_secret_overwrite(existing, real_update).is_none());

        // Clearing the key is allowed
        let cleared = r#"{"OPENAI_API_KEY": "", "model": "gpt-5.4"}"#;
        assert!(find_masked_secret_overwrite(existing, cleared).is_none());
    }

    #[test]
    fn masks_dotenv_and_opencode_secrets_and_blocks_overwrite() {
        let env = "GEMINI_API_KEY=AIzaSySecret123456\nGOOGLE_GEMINI_BASE_URL=https://proxy.dev\n";
        let masked_env = mask_secret("gemini", env);
        assert!(masked_env.contains("GEMINI_API_KEY=AIza..."));
        assert!(masked_env.contains("GOOGLE_GEMINI_BASE_URL=https://proxy.dev"));
        assert!(!masked_env.contains("Secret123456"));
        assert_eq!(
            find_masked_secret_overwrite(env, &masked_env).as_deref(),
            Some("AIza...")
        );

        let oc_auth = r#"{"anthropic":{"type":"api","key":"sk-ant-987654321"},"openai":{"type":"oauth","access":"eyJhbGci12345"}}"#;
        let masked_oc = mask_secret("opencode", oc_auth);
        assert!(masked_oc.contains(r#""key":"sk-a...""#));
        assert!(masked_oc.contains(r#""access":"eyJh...""#));
        assert!(!masked_oc.contains("987654321"));
        assert!(!masked_oc.contains("Gci12345"));
        assert!(find_masked_secret_overwrite(oc_auth, &masked_oc).is_some());
    }

    #[test]
    fn strips_and_merges_redacted_json_and_dotenv_secrets() {
        let codex_masked = "{\n  \"OPENAI_API_KEY\": \"sk-l...\"\n}\n";
        assert_eq!(
            strip_masked_secrets("codex", "auth", codex_masked),
            "{\n  \"OPENAI_API_KEY\": \"\"\n}\n"
        );

        let claude_existing = serde_json::json!({
            "env": {
                "ANTHROPIC_BASE_URL": "https://old.proxy.dev",
                "ANTHROPIC_AUTH_TOKEN": "sk-ant-real-token-999",
                "ANTHROPIC_MODEL": "claude-3-5-sonnet"
            }
        })
        .to_string();
        let claude_incoming = serde_json::json!({
            "env": {
                "ANTHROPIC_BASE_URL": "https://new.proxy.dev",
                "ANTHROPIC_AUTH_TOKEN": "sk-a...",
                "ANTHROPIC_MODEL": "claude-sonnet-4-6"
            }
        })
        .to_string();

        // Stripping for a new profile drops masked ANTHROPIC_AUTH_TOKEN while keeping URL + model
        let stripped_claude: serde_json::Value =
            serde_json::from_str(&strip_masked_secrets("claude", "config", &claude_incoming))
                .unwrap();
        assert!(stripped_claude["env"].get("ANTHROPIC_AUTH_TOKEN").is_none());
        assert_eq!(
            stripped_claude["env"]["ANTHROPIC_BASE_URL"],
            "https://new.proxy.dev"
        );
        assert_eq!(
            stripped_claude["env"]["ANTHROPIC_MODEL"],
            "claude-sonnet-4-6"
        );

        // Merging onto an existing profile updates URL + model AND keeps real ANTHROPIC_AUTH_TOKEN
        let merged_claude: serde_json::Value = serde_json::from_str(
            &merge_redacted_secrets("claude", "config", &claude_existing, &claude_incoming)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            merged_claude["env"]["ANTHROPIC_AUTH_TOKEN"],
            "sk-ant-real-token-999"
        );
        assert_eq!(
            merged_claude["env"]["ANTHROPIC_BASE_URL"],
            "https://new.proxy.dev"
        );
        assert_eq!(merged_claude["env"]["ANTHROPIC_MODEL"], "claude-sonnet-4-6");
    }

    #[cfg(unix)]
    #[test]
    fn write_secret_sets_0600_on_unix() {
        use crate::test_support::TempDir;
        use std::os::unix::fs::PermissionsExt;

        let tmp = TempDir::new("secret-perms");
        let p = tmp.path().join("auth.json");
        write_secret_text(&p, "{}\n").unwrap();
        let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn masks_short_env_secrets_headers_and_url_credentials_safely() {
        assert_eq!(mask_env_secret_value(""), "");
        assert_eq!(mask_env_secret_value("   "), "");
        assert_eq!(mask_env_secret_value("ab"), "••••••••");
        assert_eq!(mask_env_secret_value("abcd"), "••••••••");
        assert_eq!(mask_env_secret_value("  abcd  "), "••••••••");
        assert_eq!(mask_env_secret_value(" sk-real-123"), "sk-r...");
        assert_eq!(mask_env_secret_value("••••••••"), "••••••••");
        assert_eq!(mask_env_secret_value("sk-r..."), "sk-r...");

        let json = r#"{"headers":{"Authorization":"Bearer sk-secret-12345","X-API-Key":"xk-secret-999","X-Goog-Api-Key":"AIzaSecret999","Cookie":"sid=secretcookie"},"url":"https://alice:pw@mcp.example.com/sse"}"#;
        let masked_json = mask_secret("claude", json);
        let parsed: serde_json::Value = serde_json::from_str(&masked_json).unwrap();
        assert_eq!(parsed["headers"]["Authorization"], "Bear...");
        assert_eq!(parsed["headers"]["X-API-Key"], "xk-s...");
        assert_eq!(parsed["headers"]["X-Goog-Api-Key"], "AIza...");
        assert_eq!(parsed["headers"]["Cookie"], "sid=...");
        assert_eq!(parsed["url"], "https://***:***@mcp.example.com/sse");
        assert!(!masked_json.contains("sk-secret-12345"));
        assert!(!masked_json.contains("pw@"));

        // Minified JSON with URL followed by an email field must stay valid JSON
        let minified = r#"{"url":"https://example.com","email":"alice@example.com"}"#;
        let masked_min = mask_secret("claude", minified);
        assert_eq!(masked_min, minified);
        assert!(serde_json::from_str::<serde_json::Value>(&masked_min).is_ok());

        let toml = "[mcp_servers.a.http_headers]\nAuthorization = \"Bearer tok-9999\"\n\"X-API-Key\" = \"key-8888\"\nurl = \"https://bob:pass@mcp.example.com\"\n";
        let masked_toml = mask_secret("codex", toml);
        assert!(masked_toml.contains("Authorization = \"Bear...\""));
        assert!(masked_toml.contains("\"X-API-Key\" = \"key-...\""));
        assert!(masked_toml.contains("url = \"https://***:***@mcp.example.com\""));
        assert!(toml::from_str::<toml::Table>(&masked_toml).is_ok());

        assert_eq!(
            sanitize_url_for_display("https://u:p@api.example.com/v1?api_key=leak#frag"),
            "https://***:***@api.example.com/v1"
        );
        assert!(is_json_secret_key("Authorization"));
        assert!(is_json_secret_key("X-API-Key"));
        assert!(is_json_secret_key("X-Goog-Api-Key"));
    }
}
