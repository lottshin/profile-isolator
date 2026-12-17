//! `.env` parsing, syntax validation, and secret masking helpers (used by Gemini CLI & Qwen Code).

use crate::models::FileValidation;
use std::collections::HashMap;

/// Parse `.env` key-value pairs into a map (last definition wins).
/// Supports `#` comments, optional `export ` prefix, double/single quotes, and inline comments.
pub fn parse_dotenv(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let body = strip_export_prefix(trimmed);
        let Some((raw_key, raw_val)) = body.split_once('=') else {
            continue;
        };
        let key = raw_key.trim();
        if !is_valid_env_key(key) {
            continue;
        }
        let val = parse_env_value(raw_val.trim());
        map.insert(key.to_string(), val);
    }
    map
}

fn strip_export_prefix(trimmed: &str) -> &str {
    if let Some(rest) = trimmed.strip_prefix("export") {
        if rest.starts_with(' ') || rest.starts_with('\t') {
            return rest.trim_start();
        }
    }
    trimmed
}

/// Validate POSIX / dotenv variable identifier syntax: `[A-Za-z_][A-Za-z0-9_]*`.
pub fn is_valid_env_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn parse_env_value(val: &str) -> String {
    if val.is_empty() {
        return String::new();
    }
    if let Some(inner) = val.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
            } else if c == '"' {
                break;
            } else {
                out.push(c);
            }
        }
        return out;
    }
    if let Some(inner) = val.strip_prefix('\'') {
        if let Some(end) = inner.find('\'') {
            return inner[..end].to_string();
        }
        return inner.to_string();
    }
    strip_unquoted_inline_comment(val).trim().to_string()
}

fn strip_unquoted_inline_comment(val: &str) -> &str {
    let bytes = val.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b'#' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            return &val[..i];
        }
    }
    val
}

/// Validate `.env` syntax: non-comment lines must contain `=`, have a valid identifier key,
/// and have balanced quotes.
pub fn validate_dotenv(content: &str) -> FileValidation {
    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let line_no_cr = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let leading_ws = line_no_cr.len() - line_no_cr.trim_start().len();
        let trimmed = line_no_cr.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        let after_export = strip_export_prefix(trimmed);
        let export_offset = trimmed.len() - after_export.len();
        let key_col = line_no_cr[..leading_ws + export_offset].chars().count() + 1;

        let Some(eq_idx) = after_export.find('=') else {
            return FileValidation {
                valid: false,
                format: "env".into(),
                error: Some("Expected KEY=VALUE assignment (missing '=')".into()),
                line: Some(line_no),
                column: Some(key_col),
            };
        };

        let raw_key = &after_export[..eq_idx];
        let key = raw_key.trim();
        if key.is_empty() {
            return FileValidation {
                valid: false,
                format: "env".into(),
                error: Some("Empty variable name before '='".into()),
                line: Some(line_no),
                column: Some(key_col),
            };
        }
        if !is_valid_env_key(key) {
            return FileValidation {
                valid: false,
                format: "env".into(),
                error: Some(format!("Invalid variable name '{key}'")),
                line: Some(line_no),
                column: Some(key_col),
            };
        }

        let raw_val = &after_export[eq_idx + 1..];
        let val_leading_ws = raw_val.len() - raw_val.trim_start().len();
        let val = raw_val.trim();
        let val_col = line_no_cr[..leading_ws + export_offset + eq_idx + 1 + val_leading_ws]
            .chars()
            .count()
            + 1;

        if let Some(err_msg) = validate_env_value_quotes(val) {
            return FileValidation {
                valid: false,
                format: "env".into(),
                error: Some(err_msg.into()),
                line: Some(line_no),
                column: Some(val_col),
            };
        }
    }

    FileValidation {
        valid: true,
        format: "env".into(),
        error: None,
        line: None,
        column: None,
    }
}

fn validate_env_value_quotes(val: &str) -> Option<&'static str> {
    if val.is_empty() {
        return None;
    }

    if let Some(rest) = val.strip_prefix('"') {
        let mut escaped = false;
        let mut close_idx = None;
        for (i, c) in rest.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if c == '\\' {
                escaped = true;
            } else if c == '"' {
                close_idx = Some(i);
                break;
            }
        }
        let Some(end) = close_idx else {
            return Some("Unclosed double-quoted value");
        };
        let trailing = rest[end + 1..].trim();
        if !trailing.is_empty() && !trailing.starts_with('#') {
            return Some("Unexpected characters after closing double quote");
        }
        return None;
    }

    if let Some(rest) = val.strip_prefix('\'') {
        let Some(end) = rest.find('\'') else {
            return Some("Unclosed single-quoted value");
        };
        let trailing = rest[end + 1..].trim();
        if !trailing.is_empty() && !trailing.starts_with('#') {
            return Some("Unexpected characters after closing single quote");
        }
        return None;
    }

    // Unquoted value: check for unbalanced quotes before any inline comment
    let value_part = strip_unquoted_inline_comment(val);
    let mut dq_odd = false;
    let mut sq_odd = false;
    let mut escaped = false;
    for c in value_part.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            '"' => dq_odd = !dq_odd,
            '\'' => sq_odd = !sq_odd,
            _ => {}
        }
    }
    if dq_odd || sq_odd {
        return Some("Unbalanced quotes in value");
    }
    None
}

/// Returns `true` if an environment variable name holds a secret (API key, token, secret, password, etc.).
pub fn is_secret_env_key(key: &str) -> bool {
    const SUBSTRINGS: &[&str] = &[
        "API_KEY",
        "APIKEY",
        "AUTH_TOKEN",
        "ACCESS_KEY",
        "SECRET",
        "TOKEN",
        "PASSWORD",
        "PASSWD",
        "PASSPHRASE",
        "PRIVATE_KEY",
        "CREDENTIAL",
        "AUTHORIZATION",
        "COOKIE",
        "BEARER",
    ];
    let u = key.trim().to_ascii_uppercase();
    SUBSTRINGS.iter().any(|sub| u.contains(sub))
        || u.split('_')
            .any(|seg| matches!(seg, "KEY" | "AUTH" | "PASS" | "JWT" | "PRIVATE"))
}

/// Mask secret `.env` assignment values while preserving line structure, quotes, and comments.
pub fn mask_dotenv_secrets(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(text.len());
    for chunk in text.split_inclusive('\n') {
        let (line_body, newline) = if let Some(s) = chunk.strip_suffix("\r\n") {
            (s, "\r\n")
        } else if let Some(s) = chunk.strip_suffix('\n') {
            (s, "\n")
        } else {
            (chunk, "")
        };
        out.push_str(&mask_dotenv_line(line_body));
        out.push_str(newline);
    }
    out
}

fn mask_dotenv_line(line: &str) -> String {
    let trimmed = line.trim_start();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return line.to_string();
    }
    let leading_len = line.len() - trimmed.len();
    let after_export = strip_export_prefix(trimmed);
    let export_len = trimmed.len() - after_export.len();

    let Some(eq_idx) = after_export.find('=') else {
        return line.to_string();
    };
    let raw_key = &after_export[..eq_idx];
    let key = raw_key.trim();
    if !is_valid_env_key(key) || !is_secret_env_key(key) {
        return line.to_string();
    }

    let prefix_up_to_eq = &line[..leading_len + export_len + eq_idx + 1];
    let raw_val = &after_export[eq_idx + 1..];
    let val_ws_len = raw_val.len() - raw_val.trim_start().len();
    let val_ws = &raw_val[..val_ws_len];
    let val = &raw_val[val_ws_len..];

    if let Some(rest) = val.strip_prefix('"') {
        let mut escaped = false;
        let mut close_idx = None;
        for (i, c) in rest.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if c == '\\' {
                escaped = true;
            } else if c == '"' {
                close_idx = Some(i);
                break;
            }
        }
        if let Some(end) = close_idx {
            let inner = &rest[..end];
            if inner.chars().count() >= 4 {
                let p4: String = inner.chars().take(4).collect();
                let tail = &rest[end..]; // includes closing quote and trailing comment/ws
                return format!("{prefix_up_to_eq}{val_ws}\"{p4}...{tail}");
            }
        }
        return line.to_string();
    }

    if let Some(rest) = val.strip_prefix('\'') {
        if let Some(end) = rest.find('\'') {
            let inner = &rest[..end];
            if inner.chars().count() >= 4 {
                let p4: String = inner.chars().take(4).collect();
                let tail = &rest[end..];
                return format!("{prefix_up_to_eq}{val_ws}'{p4}...{tail}");
            }
        }
        return line.to_string();
    }

    // Unquoted value (preserve optional trailing inline comment)
    let without_comment = strip_unquoted_inline_comment(val);
    let comment_tail = &val[without_comment.len()..];
    let trimmed_val = without_comment.trim_end();
    let ws_before_comment = &without_comment[trimmed_val.len()..];
    if trimmed_val.chars().count() >= 4 {
        let p4: String = trimmed_val.chars().take(4).collect();
        return format!("{prefix_up_to_eq}{val_ws}{p4}...{ws_before_comment}{comment_tail}");
    }
    line.to_string()
}

/// Detect whether `incoming` replaces any real secret in `existing` `.env` content
/// with its `<prefix4>...` masked placeholder.
pub fn find_dotenv_masked_overwrite(existing: &str, incoming: &str) -> Option<String> {
    let existing_map = parse_dotenv(existing);
    if existing_map.is_empty() {
        return None;
    }
    let incoming_map = parse_dotenv(incoming);
    for (key, orig_val) in &existing_map {
        if !is_secret_env_key(key) {
            continue;
        }
        if orig_val.chars().count() < 4 {
            continue;
        }
        let p4: String = orig_val.chars().take(4).collect();
        let placeholder = format!("{p4}...");
        if orig_val == &placeholder {
            continue;
        }
        if let Some(inc_val) = incoming_map.get(key) {
            if inc_val == &placeholder {
                return Some(placeholder);
            }
        }
    }
    None
}

/// Returns `true` when `val` matches the `<4 chars>...` (or bullet) masked placeholder shape.
pub fn is_masked_dotenv_value(val: &str) -> bool {
    let trimmed = val.trim();
    (trimmed.ends_with("...") && trimmed.chars().count() == 7) || trimmed == "••••••••"
}

/// Returns `true` if `.env` content contains any secret key set to a masked placeholder.
pub fn has_masked_dotenv_secret(text: &str) -> bool {
    parse_dotenv(text)
        .iter()
        .any(|(k, v)| is_secret_env_key(k) && is_masked_dotenv_value(v))
}

/// Returns `true` if `.env` content contains any secret key set to a non-empty, unmasked value.
pub fn has_real_dotenv_secret(text: &str) -> bool {
    parse_dotenv(text).iter().any(|(k, v)| {
        let trimmed = v.trim();
        is_secret_env_key(k) && !trimmed.is_empty() && !is_masked_dotenv_value(trimmed)
    })
}

fn format_dotenv_value(val: &str) -> String {
    if val.is_empty() {
        return String::new();
    }
    if val
        .chars()
        .any(|c| c.is_whitespace() || matches!(c, '#' | '"' | '\'' | '\\'))
    {
        let escaped = val
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
            .replace('\t', "\\t");
        format!("\"{escaped}\"")
    } else {
        val.to_string()
    }
}

fn rewrite_dotenv_secret_line(
    line: &str,
    existing_real: Option<&HashMap<String, String>>,
    seen_keys: Option<&mut std::collections::HashSet<String>>,
) -> String {
    let trimmed = line.trim_start();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return line.to_string();
    }
    let leading_len = line.len() - trimmed.len();
    let after_export = strip_export_prefix(trimmed);
    let export_len = trimmed.len() - after_export.len();

    let Some(eq_idx) = after_export.find('=') else {
        return line.to_string();
    };
    let key = after_export[..eq_idx].trim();
    if !is_valid_env_key(key) || !is_secret_env_key(key) {
        return line.to_string();
    }

    if let Some(seen) = seen_keys {
        seen.insert(key.to_string());
    }

    let prefix_up_to_eq = &line[..leading_len + export_len + eq_idx + 1];
    let raw_val = &after_export[eq_idx + 1..];
    let val_ws_len = raw_val.len() - raw_val.trim_start().len();
    let val_ws = &raw_val[..val_ws_len];
    let parsed_val = parse_env_value(raw_val.trim());

    let incoming_is_real =
        !parsed_val.trim().is_empty() && !is_masked_dotenv_value(parsed_val.trim());
    if incoming_is_real {
        return line.to_string();
    }

    if let Some(real_val) = existing_real.and_then(|m| m.get(key)) {
        return format!("{prefix_up_to_eq}{val_ws}{}", format_dotenv_value(real_val));
    }

    if is_masked_dotenv_value(&parsed_val) {
        return prefix_up_to_eq.to_string();
    }

    line.to_string()
}

/// Clear masked secret placeholders (`<4 chars>...` / `••••••••`) in `.env` text to empty values
/// (`KEY=`) while preserving comments, blank lines, and non-secret variables.
pub fn strip_masked_dotenv_secrets(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(text.len());
    for chunk in text.split_inclusive('\n') {
        let (line_body, newline) = if let Some(s) = chunk.strip_suffix("\r\n") {
            (s, "\r\n")
        } else if let Some(s) = chunk.strip_suffix('\n') {
            (s, "\n")
        } else {
            (chunk, "")
        };
        out.push_str(&rewrite_dotenv_secret_line(line_body, None, None));
        out.push_str(newline);
    }
    out
}

/// Merge `incoming` redacted `.env` content with `existing` `.env` content, updating non-secret
/// assignments (such as `GOOGLE_GEMINI_BASE_URL` or `OPENAI_BASE_URL`) while preserving all real
/// secret values from `existing` (including rotated keys and sibling secret variables).
pub fn merge_dotenv_preserving_secrets(existing: &str, incoming: &str) -> String {
    let mut existing_order: Vec<String> = Vec::new();
    let mut existing_real: HashMap<String, String> = HashMap::new();
    for raw_line in existing.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let body = strip_export_prefix(trimmed);
        let Some((raw_key, raw_val)) = body.split_once('=') else {
            continue;
        };
        let key = raw_key.trim();
        if !is_valid_env_key(key) || !is_secret_env_key(key) {
            continue;
        }
        let val = parse_env_value(raw_val.trim());
        if !val.trim().is_empty() && !is_masked_dotenv_value(val.trim()) {
            if !existing_real.contains_key(key) {
                existing_order.push(key.to_string());
            }
            existing_real.insert(key.to_string(), val);
        }
    }

    if existing_real.is_empty() {
        return strip_masked_dotenv_secrets(incoming);
    }

    let mut seen_keys = std::collections::HashSet::new();
    let mut out = String::with_capacity(incoming.len() + 64);
    for chunk in incoming.split_inclusive('\n') {
        let (line_body, newline) = if let Some(s) = chunk.strip_suffix("\r\n") {
            (s, "\r\n")
        } else if let Some(s) = chunk.strip_suffix('\n') {
            (s, "\n")
        } else {
            (chunk, "")
        };
        out.push_str(&rewrite_dotenv_secret_line(
            line_body,
            Some(&existing_real),
            Some(&mut seen_keys),
        ));
        out.push_str(newline);
    }

    for key in existing_order {
        if !seen_keys.contains(&key) {
            if let Some(val) = existing_real.get(&key) {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str(&format!("{key}={}\n", format_dotenv_value(val)));
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_dotenv_handles_quotes_exports_and_comments() {
        let raw = r#"
# Comment line
GEMINI_API_KEY="AIzaSyTest123456"
export GOOGLE_GEMINI_BASE_URL=https://proxy.example.com/v1 # inline comment
GEMINI_MODEL='gemini-2.5-pro'
EMPTY_VAR=
"#;
        let map = parse_dotenv(raw);
        assert_eq!(
            map.get("GEMINI_API_KEY").map(String::as_str),
            Some("AIzaSyTest123456")
        );
        assert_eq!(
            map.get("GOOGLE_GEMINI_BASE_URL").map(String::as_str),
            Some("https://proxy.example.com/v1")
        );
        assert_eq!(
            map.get("GEMINI_MODEL").map(String::as_str),
            Some("gemini-2.5-pro")
        );
        assert_eq!(map.get("EMPTY_VAR").map(String::as_str), Some(""));
    }

    #[test]
    fn validate_dotenv_checks_equals_keys_and_balanced_quotes() {
        assert!(validate_dotenv("GEMINI_API_KEY=\n# comment\nFOO=\"bar\"\n").valid);
        assert_eq!(validate_dotenv("").format, "env");

        let no_eq = validate_dotenv("GEMINI_API_KEY\n");
        assert!(!no_eq.valid);
        assert_eq!(no_eq.format, "env");
        assert_eq!(no_eq.line, Some(1));

        let bad_key = validate_dotenv("123_BAD=value\n");
        assert!(!bad_key.valid);
        assert_eq!(bad_key.line, Some(1));

        let unclosed_dq = validate_dotenv("GEMINI_API_KEY=\"AIzaSy123\n");
        assert!(!unclosed_dq.valid);
        assert_eq!(unclosed_dq.line, Some(1));

        let unclosed_sq = validate_dotenv("A=1\nDASHSCOPE_API_KEY='sk-123\n");
        assert!(!unclosed_sq.valid);
        assert_eq!(unclosed_sq.line, Some(2));

        let unbalanced_unquoted = validate_dotenv("KEY=abc\"def\n");
        assert!(!unbalanced_unquoted.valid);
        assert_eq!(unbalanced_unquoted.line, Some(1));
    }

    #[test]
    fn masks_dotenv_secrets_and_preserves_non_secrets() {
        let raw = "GEMINI_API_KEY=AIzaSy1234567890\nDASHSCOPE_API_KEY=\"sk-dash-9999\"\nexport QWEN_API_KEY='qw-abc-7777'\nGOOGLE_GEMINI_BASE_URL=https://api.example.com\nEMPTY_API_KEY=\n";
        let masked = mask_dotenv_secrets(raw);
        assert!(masked.contains("GEMINI_API_KEY=AIza..."));
        assert!(masked.contains("DASHSCOPE_API_KEY=\"sk-d...\""));
        assert!(masked.contains("export QWEN_API_KEY='qw-a...'"));
        assert!(masked.contains("GOOGLE_GEMINI_BASE_URL=https://api.example.com"));
        assert!(masked.contains("EMPTY_API_KEY="));
        assert!(!masked.contains("567890"));
        assert!(!masked.contains("9999"));
        assert!(!masked.contains("7777"));
    }

    #[test]
    fn detects_dotenv_masked_overwrite() {
        let existing =
            "GEMINI_API_KEY=AIzaSy1234567890\nGOOGLE_GEMINI_BASE_URL=https://old.example.com\n";
        let masked = mask_dotenv_secrets(existing);
        assert_eq!(
            find_dotenv_masked_overwrite(existing, &masked).as_deref(),
            Some("AIza...")
        );

        let edited_url = masked.replace("old.example.com", "new.example.com");
        assert_eq!(
            find_dotenv_masked_overwrite(existing, &edited_url).as_deref(),
            Some("AIza...")
        );

        let rotated =
            "GEMINI_API_KEY=AIzaSyNEWKEY9999\nGOOGLE_GEMINI_BASE_URL=https://old.example.com\n";
        assert!(find_dotenv_masked_overwrite(existing, rotated).is_none());

        let cleared = "GEMINI_API_KEY=\n";
        assert!(find_dotenv_masked_overwrite(existing, cleared).is_none());
    }

    #[test]
    fn strips_and_merges_masked_dotenv_secrets_while_updating_base_url() {
        let incoming = "GEMINI_API_KEY=AIza...\nGOOGLE_GEMINI_BASE_URL=https://new-proxy.gem.dev\n";
        assert_eq!(
            strip_masked_dotenv_secrets(incoming),
            "GEMINI_API_KEY=\nGOOGLE_GEMINI_BASE_URL=https://new-proxy.gem.dev\n"
        );

        let existing =
            "GEMINI_API_KEY=GOOGNewRotated999999\nGOOGLE_GEMINI_BASE_URL=https://old-proxy.gem.dev\n";
        assert_eq!(
            merge_dotenv_preserving_secrets(existing, incoming),
            "GEMINI_API_KEY=GOOGNewRotated999999\nGOOGLE_GEMINI_BASE_URL=https://new-proxy.gem.dev\n"
        );

        let existing_qwen =
            "OPENAI_API_KEY=sk-qwen-real-888\nOPENAI_BASE_URL=https://old.qwen.dev/v1\n";
        let incoming_qwen = "DASHSCOPE_API_KEY=sk-d...\nOPENAI_BASE_URL=https://new.qwen.dev/v1\n";
        let merged_qwen = merge_dotenv_preserving_secrets(existing_qwen, incoming_qwen);
        assert_eq!(
            merged_qwen,
            "DASHSCOPE_API_KEY=\nOPENAI_BASE_URL=https://new.qwen.dev/v1\nOPENAI_API_KEY=sk-qwen-real-888\n"
        );
    }

    #[test]
    fn secret_env_key_and_masked_value_edge_cases() {
        for secret in [
            "OPENAI_API_KEY",
            "OPENAI_API_KEY_2",
            "MY_APIKEY",
            "AUTHORIZATION",
            "SESSION_COOKIE",
            "BEARER_HEADER",
            "DB_PASSWD",
            "SSH_PASSPHRASE",
            "DB_PASS",
            "SERVICE_JWT",
            "GITHUB_AUTH",
            "SIGNING_KEY",
            "PRIVATE_CERT",
            "  my_token  ",
        ] {
            assert!(is_secret_env_key(secret), "expected secret: {secret}");
        }
        for safe in [
            "AUTHOR",
            "MONKEY_PATCH",
            "HOTKEY",
            "KEYBOARD_ID",
            "BYPASS_CACHE",
            "NO_PROXY",
            "HTTPS_PROXY",
            "STATUS_TEXT",
        ] {
            assert!(!is_secret_env_key(safe), "expected non-secret: {safe}");
        }

        assert!(is_masked_dotenv_value("••••••••"));
        assert!(is_masked_dotenv_value("  ••••••••  "));
        assert!(is_masked_dotenv_value("sk-1..."));
        assert!(!is_masked_dotenv_value("••••••••sk-real"));
        assert!(!is_masked_dotenv_value("sk-real••••••••"));
        assert!(!is_masked_dotenv_value("sk-12..."));
    }
}
