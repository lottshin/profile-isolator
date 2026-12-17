//! Secret masking and safe file writing (with Unix 0600 permissions for credential files).

use super::dotenv::{
    find_dotenv_masked_overwrite, has_masked_dotenv_secret, has_real_dotenv_secret,
    is_masked_dotenv_value, mask_dotenv_secrets,
};
use crate::error::AppResult;
use crate::platform::fs_link::write_file_atomic;
use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;

static RE_JSON_SECRETS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)("(?:[A-Z0-9_]*(?:API_KEY|AUTH_TOKEN|ACCESS_KEY|SECRET_KEY|TOKEN|SECRET|PASSWORD)|accessToken|refreshToken|apiKey|api_key|auth_token|bearer_token|token|secret|password|key|access|refresh)"\s*:\s*")([^"]{4})[^"]*(")"#,
    )
    .unwrap()
});

static RE_TOML_SECRETS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?im)^(\s*(?:api_key|openai_api_key|auth_token|bearer_token)\s*=\s*")([^"]{4})[^"]*(")"#,
    )
    .unwrap()
});

/// Mask API keys and OAuth tokens in JSON/TOML/`.env` configuration text while retaining a 4-char prefix.
pub fn mask_secret(_engine_key: &str, text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let out = RE_JSON_SECRETS.replace_all(text, r#"$1$2...$3"#);
    let out = RE_TOML_SECRETS.replace_all(&out, r#"$1$2...$3"#);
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
}
