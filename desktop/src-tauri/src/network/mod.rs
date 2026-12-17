//! Outbound HTTP operations: one-click API connection probing and lightweight GitHub update checks.
//!
//! Uses `reqwest` with pure-Rust `rustls-tls` (no OpenSSL system linking) and strict timeouts.
//! API keys are always sent via HTTP headers (never query strings) and never echoed in errors.

use crate::config::paths::{join_rel_path, PathResolver};
use crate::engines::dotenv::parse_dotenv;
use crate::engines::opencode::strip_jsonc;
use crate::engines::{get_engine, summarize_profile};
use crate::error::{AppError, AppResult};
use crate::models::{ConnectionTestResult, EngineInfo, UpdateInfo};
use serde::Deserialize;
use std::error::Error as StdError;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::time::{Duration, Instant};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
const PROBE_TIMEOUT: Duration = Duration::from_secs(8);
const UPDATE_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_PROBE_BODY_BYTES: u64 = 4 * 1024 * 1024;
const ANTHROPIC_VERSION: &str = "2023-06-01";
const RELEASES_API_URL: &str =
    "https://api.github.com/repos/lottshin/profile-isolator/releases/latest";
const RELEASES_FALLBACK_URL: &str = "https://github.com/lottshin/profile-isolator/releases/latest";

const DEFAULT_OPENAI_URL: &str = "https://api.openai.com/v1";
const DEFAULT_QWEN_URL: &str = "https://dashscope.aliyuncs.com/compatible-mode/v1";
const DEFAULT_CLAUDE_URL: &str = "https://api.anthropic.com";
const DEFAULT_GEMINI_URL: &str = "https://generativelanguage.googleapis.com";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProbeAuthStyle {
    Bearer,
    Anthropic,
    Gemini,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: Option<String>,
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

fn user_agent() -> String {
    format!("ProfileIsolator/{}", env!("CARGO_PKG_VERSION"))
}

/// Returns `true` when `value` looks like a masked secret placeholder (e.g. `sk-p...`).
pub fn is_masked_api_key(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed.ends_with("...") && trimmed.chars().count() <= 12
}

fn non_empty_unmasked(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || is_masked_api_key(trimmed) {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn default_base_url(engine_key: &str) -> &'static str {
    match engine_key {
        "qwen" => DEFAULT_QWEN_URL,
        "claude" => DEFAULT_CLAUDE_URL,
        "gemini" => DEFAULT_GEMINI_URL,
        // `codex` and `opencode` default to OpenAI-compatible API
        _ => DEFAULT_OPENAI_URL,
    }
}

/// Strip query strings and fragments so recorded endpoints never expose accidental query tokens.
fn strip_query_and_fragment(raw: &str) -> &str {
    raw.split(['?', '#']).next().unwrap_or(raw)
}

fn collapse_slashes(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut prev_slash = false;
    for ch in path.chars() {
        if ch == '/' {
            if !prev_slash {
                out.push('/');
            }
            prev_slash = true;
        } else {
            out.push(ch);
            prev_slash = false;
        }
    }
    while out.ends_with('/') {
        out.pop();
    }
    out
}

fn strip_suffix_ci<'a>(s: &'a str, suffix: &str) -> Option<&'a str> {
    if s.len() < suffix.len() {
        return None;
    }
    let split = s.len() - suffix.len();
    if s.is_char_boundary(split) && s[split..].eq_ignore_ascii_case(suffix) {
        Some(&s[..split])
    } else {
        None
    }
}

fn normalize_openai_models_url(scheme: &str, authority: &str, path: &str) -> String {
    let mut p = path;
    while let Some(trimmed) = strip_suffix_ci(p, "/v1/v1") {
        p = &p[..trimmed.len() + 3];
    }
    if strip_suffix_ci(p, "/models").is_some() {
        format!("{scheme}{authority}{p}")
    } else {
        format!("{scheme}{authority}{p}/models")
    }
}

fn normalize_anthropic_models_url(scheme: &str, authority: &str, path: &str) -> String {
    let mut p = path;
    loop {
        if let Some(rest) = strip_suffix_ci(p, "/v1/messages") {
            p = rest;
        } else if let Some(rest) = strip_suffix_ci(p, "/messages") {
            p = rest;
        } else if let Some(rest) = strip_suffix_ci(p, "/v1/models") {
            p = rest;
        } else if let Some(rest) = strip_suffix_ci(p, "/v1") {
            p = rest;
        } else {
            break;
        }
    }
    format!("{scheme}{authority}{p}/v1/models")
}

fn normalize_gemini_models_url(scheme: &str, authority: &str, path: &str) -> String {
    let mut p = path;
    loop {
        if let Some(rest) = strip_suffix_ci(p, "/v1beta/models") {
            p = rest;
        } else if let Some(rest) = strip_suffix_ci(p, "/v1beta") {
            p = rest;
        } else if let Some(rest) = strip_suffix_ci(p, "/v1/models") {
            p = rest;
        } else if let Some(rest) = strip_suffix_ci(p, "/v1") {
            p = rest;
        } else {
            break;
        }
    }
    format!("{scheme}{authority}{p}/v1beta/models")
}

/// Validate `raw_base_url` (falling back to the engine's default) and compute the normalized
/// probe endpoint URL plus authentication header style.
pub(crate) fn resolve_probe_endpoint(
    engine_key: &str,
    raw_base_url: Option<&str>,
) -> Result<(String, ProbeAuthStyle), String> {
    let candidate = raw_base_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default_base_url(engine_key));

    if candidate
        .chars()
        .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("URL must not contain whitespace or control characters".into());
    }

    let (scheme, after_scheme) = if candidate.len() >= 8
        && candidate.is_char_boundary(8)
        && candidate[..8].eq_ignore_ascii_case("https://")
    {
        ("https://", &candidate[8..])
    } else if candidate.len() >= 7
        && candidate.is_char_boundary(7)
        && candidate[..7].eq_ignore_ascii_case("http://")
    {
        ("http://", &candidate[7..])
    } else {
        return Err("URL must start with http:// or https://".into());
    };

    let without_query = strip_query_and_fragment(after_scheme);
    let (authority, raw_path) = match without_query.find('/') {
        Some(idx) => (&without_query[..idx], &without_query[idx..]),
        None => (without_query, ""),
    };

    if authority.is_empty() {
        return Err("URL is missing a hostname".into());
    }

    let path = collapse_slashes(raw_path);

    let (endpoint, style) = match engine_key {
        "claude" => (
            normalize_anthropic_models_url(scheme, authority, &path),
            ProbeAuthStyle::Anthropic,
        ),
        "gemini" => (
            normalize_gemini_models_url(scheme, authority, &path),
            ProbeAuthStyle::Gemini,
        ),
        "opencode" => {
            let target_lower = format!("{authority}{path}").to_ascii_lowercase();
            if target_lower.contains("anthropic") {
                (
                    normalize_anthropic_models_url(scheme, authority, &path),
                    ProbeAuthStyle::Anthropic,
                )
            } else {
                (
                    normalize_openai_models_url(scheme, authority, &path),
                    ProbeAuthStyle::Bearer,
                )
            }
        }
        // `codex` and `qwen`
        _ => (
            normalize_openai_models_url(scheme, authority, &path),
            ProbeAuthStyle::Bearer,
        ),
    };

    Ok((endpoint, style))
}

fn read_regular_text(path: &Path) -> Option<String> {
    if fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
        fs::read_to_string(path).ok()
    } else {
        None
    }
}

fn extract_opencode_entry_key(val: &serde_json::Value) -> Option<String> {
    if let Some(s) = val.as_str() {
        return non_empty_unmasked(s);
    }
    let obj = val.as_object()?;
    for field in ["key", "apiKey", "api_key", "access", "accessToken", "token"] {
        if let Some(k) = obj
            .get(field)
            .and_then(|v| v.as_str())
            .and_then(non_empty_unmasked)
        {
            return Some(k);
        }
    }
    None
}

fn extract_opencode_config_provider_key(val: &serde_json::Value) -> Option<String> {
    let opts = val.get("options")?.as_object()?;
    for field in ["apiKey", "api_key", "key"] {
        if let Some(k) = opts
            .get(field)
            .and_then(|v| v.as_str())
            .and_then(non_empty_unmasked)
        {
            return Some(k);
        }
    }
    None
}

fn extract_saved_opencode_key(
    primary_text: Option<&str>,
    secondary_text: Option<&str>,
    model_hint: Option<&str>,
) -> Option<String> {
    let config_val = primary_text
        .map(strip_jsonc)
        .and_then(|cleaned| serde_json::from_str::<serde_json::Value>(&cleaned).ok());
    let auth_val =
        secondary_text.and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok());

    let preferred_provider = model_hint
        .and_then(|m| m.trim().split_once('/'))
        .map(|(p, _)| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .or_else(|| {
            config_val
                .as_ref()
                .and_then(|v| v.get("model"))
                .and_then(|v| v.as_str())
                .and_then(|m| m.trim().split_once('/'))
                .map(|(p, _)| p.trim().to_string())
                .filter(|p| !p.is_empty())
        });

    if let Some(ref auth) = auth_val {
        if let Some(map) = auth.as_object() {
            if let Some(ref pref) = preferred_provider {
                if let Some(k) = map.get(pref).and_then(extract_opencode_entry_key) {
                    return Some(k);
                }
            }
        }
    }

    if let Some(ref cfg) = config_val {
        if let Some(providers) = cfg.get("provider").and_then(|p| p.as_object()) {
            if let Some(ref pref) = preferred_provider {
                if let Some(k) = providers
                    .get(pref)
                    .and_then(extract_opencode_config_provider_key)
                {
                    return Some(k);
                }
            }
        }
    }

    if let Some(ref auth) = auth_val {
        if let Some(map) = auth.as_object() {
            for val in map.values() {
                if let Some(k) = extract_opencode_entry_key(val) {
                    return Some(k);
                }
            }
        }
    }

    if let Some(ref cfg) = config_val {
        if let Some(providers) = cfg.get("provider").and_then(|p| p.as_object()) {
            for val in providers.values() {
                if let Some(k) = extract_opencode_config_provider_key(val) {
                    return Some(k);
                }
            }
        }
    }

    None
}

pub(crate) fn extract_saved_api_key(
    engine: &EngineInfo,
    profile_dir: &Path,
    model_hint: Option<&str>,
) -> Option<String> {
    let primary_path = join_rel_path(profile_dir, &engine.primary_file);
    let secondary_path = join_rel_path(profile_dir, &engine.secondary_file);

    match engine.key.as_str() {
        "codex" => {
            let raw = read_regular_text(&secondary_path)?;
            let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
            val.get("OPENAI_API_KEY")
                .and_then(|v| v.as_str())
                .and_then(non_empty_unmasked)
        }
        "claude" => {
            let raw = read_regular_text(&primary_path)?;
            let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
            let env = val.get("env")?;
            env.get("ANTHROPIC_API_KEY")
                .and_then(|v| v.as_str())
                .and_then(non_empty_unmasked)
                .or_else(|| {
                    env.get("ANTHROPIC_AUTH_TOKEN")
                        .and_then(|v| v.as_str())
                        .and_then(non_empty_unmasked)
                })
        }
        "gemini" => {
            let raw = read_regular_text(&secondary_path)?;
            let env = parse_dotenv(&raw);
            env.get("GEMINI_API_KEY")
                .and_then(|v| non_empty_unmasked(v))
                .or_else(|| {
                    env.get("GOOGLE_API_KEY")
                        .and_then(|v| non_empty_unmasked(v))
                })
        }
        "opencode" => {
            let primary = read_regular_text(&primary_path);
            let secondary = read_regular_text(&secondary_path);
            extract_saved_opencode_key(primary.as_deref(), secondary.as_deref(), model_hint)
        }
        "qwen" => {
            let raw = read_regular_text(&secondary_path)?;
            let env = parse_dotenv(&raw);
            env.get("DASHSCOPE_API_KEY")
                .and_then(|v| non_empty_unmasked(v))
                .or_else(|| {
                    env.get("OPENAI_API_KEY")
                        .and_then(|v| non_empty_unmasked(v))
                })
                .or_else(|| env.get("QWEN_API_KEY").and_then(|v| non_empty_unmasked(v)))
        }
        _ => None,
    }
}

fn parse_models_response(
    engine_key: &str,
    body: &str,
    target_model: Option<&str>,
) -> (Option<usize>, Option<bool>) {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(body) else {
        return (None, None);
    };

    let ids: Vec<String> = if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
        arr.iter()
            .filter_map(|item| item.get("id").and_then(|v| v.as_str()))
            .map(str::to_string)
            .collect()
    } else if let Some(arr) = val.get("models").and_then(|v| v.as_array()) {
        arr.iter()
            .filter_map(|item| {
                item.get("name")
                    .or_else(|| item.get("id"))
                    .and_then(|v| v.as_str())
            })
            .map(|name| name.strip_prefix("models/").unwrap_or(name).to_string())
            .collect()
    } else {
        return (None, None);
    };

    let count = Some(ids.len());
    let found = target_model.map(|needle| {
        let trimmed = needle.trim();
        let normalized = if engine_key == "gemini" {
            trimmed.strip_prefix("models/").unwrap_or(trimmed)
        } else {
            trimmed
        };
        ids.iter().any(|id| {
            id == normalized
                || (engine_key == "opencode"
                    && normalized
                        .split_once('/')
                        .is_some_and(|(_, rest)| id == rest))
        })
    });

    (count, found)
}

fn sanitize_network_error(err: &reqwest::Error) -> String {
    let mut chain = String::new();
    let mut cur: Option<&dyn StdError> = err.source();
    while let Some(src) = cur {
        chain.push_str(&src.to_string().to_ascii_lowercase());
        chain.push(' ');
        cur = src.source();
    }

    if err.is_timeout() || chain.contains("timed out") || chain.contains("timeout") {
        "Request timed out".into()
    } else if chain.contains("dns")
        || chain.contains("failed to lookup")
        || chain.contains("name or service not known")
        || chain.contains("nodename nor servname")
        || chain.contains("no such host")
    {
        "DNS resolution failed".into()
    } else if chain.contains("tls")
        || chain.contains("ssl")
        || chain.contains("certificate")
        || chain.contains("handshake")
    {
        "TLS handshake failed".into()
    } else if chain.contains("connection refused") {
        "Connection refused".into()
    } else if err.is_connect() {
        "Connection failed".into()
    } else if err.is_redirect() {
        "Too many redirects".into()
    } else if err.is_builder() {
        "Invalid request URL or header".into()
    } else {
        "Network request failed".into()
    }
}

/// Probe an engine's API endpoint using either the provided draft credentials/URL or the saved
/// profile files on disk (when `api_key` is omitted, empty, or a masked placeholder).
pub fn test_connection(
    engine_key: &str,
    base_url: Option<&str>,
    api_key: Option<&str>,
    model: Option<&str>,
    profile_name: Option<&str>,
) -> AppResult<ConnectionTestResult> {
    test_connection_with(
        &PathResolver::system(),
        engine_key,
        base_url,
        api_key,
        model,
        profile_name,
    )
}

pub fn test_connection_with(
    resolver: &PathResolver,
    engine_key: &str,
    base_url: Option<&str>,
    api_key: Option<&str>,
    model: Option<&str>,
    profile_name: Option<&str>,
) -> AppResult<ConnectionTestResult> {
    let engine = get_engine(engine_key)?;

    let profile_dir = profile_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|name| resolver.profile_path(&engine, name).ok())
        .filter(|p| p.is_dir());

    let model_trimmed = model.map(str::trim).filter(|s| !s.is_empty());

    let effective_base_url: Option<String> = base_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            profile_dir.as_deref().and_then(|dir| {
                let saved = summarize_profile(&engine, dir).0.base_url;
                let trimmed = saved.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_string())
                }
            })
        });

    let (endpoint, auth_style) =
        match resolve_probe_endpoint(&engine.key, effective_base_url.as_deref()) {
            Ok(pair) => pair,
            Err(msg) => {
                let sanitized_endpoint = effective_base_url
                    .as_deref()
                    .map(|u| strip_query_and_fragment(u.trim()).to_string())
                    .unwrap_or_default();
                return Ok(ConnectionTestResult {
                    ok: false,
                    status_code: None,
                    latency_ms: 0,
                    endpoint: sanitized_endpoint,
                    message: msg,
                    model_count: None,
                    model_found: None,
                });
            }
        };

    let resolved_key = api_key.and_then(non_empty_unmasked).or_else(|| {
        profile_dir
            .as_deref()
            .and_then(|dir| extract_saved_api_key(&engine, dir, model_trimmed))
    });

    let Some(key) = resolved_key else {
        return Ok(ConnectionTestResult {
            ok: false,
            status_code: None,
            latency_ms: 0,
            endpoint,
            message: "API key is missing".into(),
            model_count: None,
            model_found: None,
        });
    };

    let client = reqwest::blocking::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(PROBE_TIMEOUT)
        .user_agent(user_agent())
        .build()
        .map_err(|e| AppError::Message(format!("Failed to initialize HTTP client: {e}")))?;

    let mut req = client
        .get(&endpoint)
        .header(reqwest::header::ACCEPT, "application/json");
    req = match auth_style {
        ProbeAuthStyle::Bearer => {
            req.header(reqwest::header::AUTHORIZATION, format!("Bearer {key}"))
        }
        ProbeAuthStyle::Anthropic => req
            .header("x-api-key", &key)
            .header("anthropic-version", ANTHROPIC_VERSION),
        ProbeAuthStyle::Gemini => req.header("x-goog-api-key", &key),
    };

    let started = Instant::now();
    let result = req.send();
    let latency_ms = started.elapsed().as_millis() as u64;

    match result {
        Ok(resp) => {
            let status = resp.status();
            let code = status.as_u16();
            if status.is_success() {
                let mut buf = Vec::new();
                let _ = resp.take(MAX_PROBE_BODY_BYTES).read_to_end(&mut buf);
                let body = String::from_utf8_lossy(&buf);
                let (model_count, model_found) =
                    parse_models_response(&engine.key, &body, model_trimmed);
                let message = match model_count {
                    Some(1) => format!("HTTP {code} · 1 model"),
                    Some(n) => format!("HTTP {code} · {n} models"),
                    None => format!("HTTP {code} OK"),
                };
                Ok(ConnectionTestResult {
                    ok: true,
                    status_code: Some(code),
                    latency_ms,
                    endpoint,
                    message,
                    model_count,
                    model_found,
                })
            } else if code == 401 || code == 403 {
                Ok(ConnectionTestResult {
                    ok: false,
                    status_code: Some(code),
                    latency_ms,
                    endpoint,
                    message: format!("Authentication failed (HTTP {code})"),
                    model_count: None,
                    model_found: None,
                })
            } else if code == 404 {
                Ok(ConnectionTestResult {
                    ok: false,
                    status_code: Some(code),
                    latency_ms,
                    endpoint,
                    message: "Endpoint not found (HTTP 404)".into(),
                    model_count: None,
                    model_found: None,
                })
            } else if code == 429 {
                Ok(ConnectionTestResult {
                    ok: true,
                    status_code: Some(code),
                    latency_ms,
                    endpoint,
                    message: "Rate limited (HTTP 429) — endpoint reachable & key accepted".into(),
                    model_count: None,
                    model_found: None,
                })
            } else {
                Ok(ConnectionTestResult {
                    ok: false,
                    status_code: Some(code),
                    latency_ms,
                    endpoint,
                    message: format!("HTTP {code}"),
                    model_count: None,
                    model_found: None,
                })
            }
        }
        Err(err) => {
            let mut message = sanitize_network_error(&err);
            if !key.is_empty() && message.contains(&key) {
                message = message.replace(&key, "[REDACTED]");
            }
            Ok(ConnectionTestResult {
                ok: false,
                status_code: None,
                latency_ms,
                endpoint,
                message,
                model_count: None,
                model_found: None,
            })
        }
    }
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64, bool)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let without_build = trimmed.split('+').next().unwrap_or(trimmed);
    let (core, is_prerelease) = match without_build.split_once('-') {
        Some((c, pre)) => (c, !pre.trim().is_empty()),
        None => (without_build, false),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch, is_prerelease))
}

/// Returns `true` iff `latest` is a non-prerelease version strictly newer than `current`.
pub fn compare_semver(current: &str, latest: &str) -> bool {
    let Some((cmaj, cmin, cpat, _)) = parse_semver(current) else {
        return false;
    };
    let Some((lmaj, lmin, lpat, l_pre)) = parse_semver(latest) else {
        return false;
    };
    if l_pre {
        return false;
    }
    (lmaj, lmin, lpat) > (cmaj, cmin, cpat)
}

pub(crate) fn upgrade_command_for_os(os: &str) -> Option<String> {
    match os {
        "macos" => Some("brew update && brew upgrade --cask profile-isolator".into()),
        "windows" => Some("scoop update profile-isolator".into()),
        _ => None,
    }
}

/// Query GitHub Releases for the latest published stable release of Profile Isolator.
pub fn check_update() -> AppResult<UpdateInfo> {
    let current_version = env!("CARGO_PKG_VERSION").to_string();
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(UPDATE_TIMEOUT)
        .user_agent(user_agent())
        .build()
        .map_err(|e| AppError::Message(format!("Failed to initialize HTTP client: {e}")))?;

    let resp = client
        .get(RELEASES_API_URL)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .map_err(|e| AppError::Message(sanitize_network_error(&e)))?;

    let code = resp.status().as_u16();
    if !resp.status().is_success() {
        if code == 403 || code == 429 {
            return Err(AppError::Message("GitHub API rate limit exceeded".into()));
        }
        return Err(AppError::Message(format!(
            "Update check failed (HTTP {code})"
        )));
    }

    let release: GithubRelease = resp
        .json()
        .map_err(|_| AppError::Message("Invalid response from GitHub Releases API".into()))?;

    let latest_version = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let release_url = release
        .html_url
        .filter(|u| u.starts_with("https://"))
        .unwrap_or_else(|| RELEASES_FALLBACK_URL.to_string());
    let has_update =
        !release.draft && !release.prerelease && compare_semver(&current_version, &latest_version);

    Ok(UpdateInfo {
        current_version,
        latest_version,
        has_update,
        release_url,
        published_at: release.published_at,
        upgrade_command: upgrade_command_for_os(std::env::consts::OS),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{create_profile_with, save_profile_file_with};
    use crate::test_support::TempDir;

    #[test]
    fn resolve_probe_endpoint_normalizes_all_five_engines() {
        assert_eq!(
            resolve_probe_endpoint("codex", None).unwrap(),
            (
                "https://api.openai.com/v1/models".into(),
                ProbeAuthStyle::Bearer
            )
        );
        assert_eq!(
            resolve_probe_endpoint("codex", Some("https://proxy.dev/v1///")).unwrap(),
            ("https://proxy.dev/v1/models".into(), ProbeAuthStyle::Bearer)
        );
        assert_eq!(
            resolve_probe_endpoint("codex", Some("https://proxy.dev/v1/v1?key=secret#frag"))
                .unwrap(),
            ("https://proxy.dev/v1/models".into(), ProbeAuthStyle::Bearer)
        );
        assert_eq!(
            resolve_probe_endpoint("codex", Some("https://proxy.dev/v1/models")).unwrap(),
            ("https://proxy.dev/v1/models".into(), ProbeAuthStyle::Bearer)
        );

        assert_eq!(
            resolve_probe_endpoint("qwen", None).unwrap(),
            (
                "https://dashscope.aliyuncs.com/compatible-mode/v1/models".into(),
                ProbeAuthStyle::Bearer
            )
        );
        assert_eq!(
            resolve_probe_endpoint("qwen", Some("https://dash.local//v1/v1/")).unwrap(),
            (
                "https://dash.local/v1/models".into(),
                ProbeAuthStyle::Bearer
            )
        );

        assert_eq!(
            resolve_probe_endpoint("claude", None).unwrap(),
            (
                "https://api.anthropic.com/v1/models".into(),
                ProbeAuthStyle::Anthropic
            )
        );
        assert_eq!(
            resolve_probe_endpoint("claude", Some("https://api.anthropic.com/v1/messages"))
                .unwrap(),
            (
                "https://api.anthropic.com/v1/models".into(),
                ProbeAuthStyle::Anthropic
            )
        );
        assert_eq!(
            resolve_probe_endpoint("claude", Some("https://proxy.dev/v1/v1/")).unwrap(),
            (
                "https://proxy.dev/v1/models".into(),
                ProbeAuthStyle::Anthropic
            )
        );
        assert_eq!(
            resolve_probe_endpoint("claude", Some("https://proxy.dev/messages/")).unwrap(),
            (
                "https://proxy.dev/v1/models".into(),
                ProbeAuthStyle::Anthropic
            )
        );

        assert_eq!(
            resolve_probe_endpoint("gemini", None).unwrap(),
            (
                "https://generativelanguage.googleapis.com/v1beta/models".into(),
                ProbeAuthStyle::Gemini
            )
        );
        assert_eq!(
            resolve_probe_endpoint("gemini", Some("https://gem.dev/v1beta/")).unwrap(),
            (
                "https://gem.dev/v1beta/models".into(),
                ProbeAuthStyle::Gemini
            )
        );
        assert_eq!(
            resolve_probe_endpoint("gemini", Some("https://gem.dev/v1?key=AIza")).unwrap(),
            (
                "https://gem.dev/v1beta/models".into(),
                ProbeAuthStyle::Gemini
            )
        );

        assert_eq!(
            resolve_probe_endpoint("opencode", None).unwrap(),
            (
                "https://api.openai.com/v1/models".into(),
                ProbeAuthStyle::Bearer
            )
        );
        assert_eq!(
            resolve_probe_endpoint("opencode", Some("https://openrouter.ai/api/v1/")).unwrap(),
            (
                "https://openrouter.ai/api/v1/models".into(),
                ProbeAuthStyle::Bearer
            )
        );
        assert_eq!(
            resolve_probe_endpoint("opencode", Some("https://api.anthropic.com/v1")).unwrap(),
            (
                "https://api.anthropic.com/v1/models".into(),
                ProbeAuthStyle::Anthropic
            )
        );
        assert_eq!(
            resolve_probe_endpoint("opencode", Some("https://proxy.dev/anthropic/v1/messages"))
                .unwrap(),
            (
                "https://proxy.dev/anthropic/v1/models".into(),
                ProbeAuthStyle::Anthropic
            )
        );
        assert_eq!(
            resolve_probe_endpoint("codex", Some("http://127.0.0.1:8080/v1")).unwrap(),
            (
                "http://127.0.0.1:8080/v1/models".into(),
                ProbeAuthStyle::Bearer
            )
        );
    }

    #[test]
    fn resolve_probe_endpoint_rejects_disallowed_schemes_and_malformed_urls() {
        for bad in [
            "ftp://example.com/v1",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "gopher://127.0.0.1:70/",
            "api.openai.com/v1",
            "https://",
            "http:///only-path",
            "https://example.com/v1 bad",
            "https://example.com/\nheader",
        ] {
            assert!(
                resolve_probe_endpoint("codex", Some(bad)).is_err(),
                "expected error for '{bad}'"
            );
        }
    }

    #[test]
    fn compare_semver_handles_v_prefix_prerelease_and_ordering() {
        assert!(compare_semver("2.0.2", "2.1.0"));
        assert!(compare_semver("v2.0.2", "v2.0.3"));
        assert!(compare_semver("2.9.9", "3.0.0"));
        assert!(compare_semver("2.0.2", "2.10.0"));
        assert!(compare_semver("2.1.0-beta.1", "2.1.1"));

        assert!(!compare_semver("2.1.0", "2.1.0"));
        assert!(!compare_semver("2.1.0", "v2.1.0"));
        assert!(!compare_semver("2.1.0", "2.0.9"));
        assert!(!compare_semver("3.0.0", "2.9.9"));
        assert!(!compare_semver("2.0.2", "2.1.0-rc.1"));
        assert!(!compare_semver("2.0.2", "v2.2.0-alpha.1"));
        assert!(!compare_semver("2.0.2", "not-a-version"));
        assert!(!compare_semver("2.0", "2.1.0"));
        assert!(!compare_semver("2.0.2", "2.1.0.0"));
        assert!(!compare_semver("2.1.0-beta.1", "2.1.0"));
    }

    #[test]
    fn masked_api_key_detection_matches_placeholders_only() {
        assert!(is_masked_api_key("sk-p..."));
        assert!(is_masked_api_key("AIza..."));
        assert!(is_masked_api_key("  123456789...  "));
        assert!(is_masked_api_key("..."));

        assert!(!is_masked_api_key(""));
        assert!(!is_masked_api_key("sk-live-1234567890"));
        assert!(!is_masked_api_key("sk-1234567890..."));
        assert!(!is_masked_api_key("sk-p.."));
    }

    #[test]
    fn parse_models_response_handles_openai_anthropic_and_gemini_payloads() {
        let openai = r#"{"data":[{"id":"gpt-5.4"},{"id":"gpt-4o-mini"}]}"#;
        assert_eq!(
            parse_models_response("codex", openai, Some("gpt-5.4")),
            (Some(2), Some(true))
        );
        assert_eq!(
            parse_models_response("codex", openai, Some("missing")),
            (Some(2), Some(false))
        );
        assert_eq!(
            parse_models_response("codex", openai, None),
            (Some(2), None)
        );

        let gemini =
            r#"{"models":[{"name":"models/gemini-2.5-pro"},{"name":"models/gemini-2.5-flash"}]}"#;
        assert_eq!(
            parse_models_response("gemini", gemini, Some("gemini-2.5-pro")),
            (Some(2), Some(true))
        );
        assert_eq!(
            parse_models_response("gemini", gemini, Some("models/gemini-2.5-flash")),
            (Some(2), Some(true))
        );

        let openrouter = r#"{"data":[{"id":"anthropic/claude-sonnet-4-5"}]}"#;
        assert_eq!(
            parse_models_response(
                "opencode",
                openrouter,
                Some("openrouter/anthropic/claude-sonnet-4-5")
            ),
            (Some(1), Some(true))
        );

        assert_eq!(
            parse_models_response("codex", "{}", Some("x")),
            (None, None)
        );
        assert_eq!(
            parse_models_response("codex", "not json", Some("x")),
            (None, None)
        );
    }

    #[test]
    fn extract_saved_api_key_reads_all_five_engines_and_skips_masked() {
        let tmp = TempDir::new("net-saved-keys");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());

        create_profile_with(&resolver, "codex", "p", false, false).unwrap();
        save_profile_file_with(
            &resolver,
            "codex",
            "p",
            "auth",
            r#"{"OPENAI_API_KEY":"sk-codex-real-123"}"#,
        )
        .unwrap();
        let codex = get_engine("codex").unwrap();
        assert_eq!(
            extract_saved_api_key(&codex, &resolver.profile_path(&codex, "p").unwrap(), None)
                .as_deref(),
            Some("sk-codex-real-123")
        );

        create_profile_with(&resolver, "claude", "p", false, false).unwrap();
        save_profile_file_with(
            &resolver,
            "claude",
            "p",
            "config",
            r#"{"env":{"ANTHROPIC_AUTH_TOKEN":"tok-claude-999"}}"#,
        )
        .unwrap();
        let claude = get_engine("claude").unwrap();
        assert_eq!(
            extract_saved_api_key(&claude, &resolver.profile_path(&claude, "p").unwrap(), None)
                .as_deref(),
            Some("tok-claude-999")
        );

        create_profile_with(&resolver, "gemini", "p", false, false).unwrap();
        save_profile_file_with(
            &resolver,
            "gemini",
            "p",
            "auth",
            "GEMINI_API_KEY=AIzaSyRealKey123\n",
        )
        .unwrap();
        let gemini = get_engine("gemini").unwrap();
        assert_eq!(
            extract_saved_api_key(&gemini, &resolver.profile_path(&gemini, "p").unwrap(), None)
                .as_deref(),
            Some("AIzaSyRealKey123")
        );

        create_profile_with(&resolver, "opencode", "p", false, false).unwrap();
        save_profile_file_with(
            &resolver,
            "opencode",
            "p",
            "config",
            r#"{"model":"openrouter/anthropic/claude-sonnet-4-5"}"#,
        )
        .unwrap();
        save_profile_file_with(
            &resolver,
            "opencode",
            "p",
            "auth",
            r#"{"openai":{"type":"api","key":"sk-oa"},"openrouter":{"type":"api","key":"sk-or-real"}}"#,
        )
        .unwrap();
        let opencode = get_engine("opencode").unwrap();
        assert_eq!(
            extract_saved_api_key(
                &opencode,
                &resolver.profile_path(&opencode, "p").unwrap(),
                Some("openrouter/anthropic/claude-sonnet-4-5")
            )
            .as_deref(),
            Some("sk-or-real")
        );

        create_profile_with(&resolver, "qwen", "p", false, false).unwrap();
        save_profile_file_with(
            &resolver,
            "qwen",
            "p",
            "auth",
            "DASHSCOPE_API_KEY=sk-dash-real\n",
        )
        .unwrap();
        let qwen = get_engine("qwen").unwrap();
        assert_eq!(
            extract_saved_api_key(&qwen, &resolver.profile_path(&qwen, "p").unwrap(), None)
                .as_deref(),
            Some("sk-dash-real")
        );

        // Missing key returns ok: false without issuing a network call
        let missing =
            test_connection_with(&resolver, "codex", None, Some("sk-p..."), None, None).unwrap();
        assert!(!missing.ok);
        assert_eq!(missing.message, "API key is missing");
        assert_eq!(missing.endpoint, "https://api.openai.com/v1/models");

        // Invalid scheme returns ok: false with query stripped
        let bad_url = test_connection_with(
            &resolver,
            "codex",
            Some("ftp://evil.example/v1?secret=1"),
            Some("sk-real"),
            None,
            None,
        )
        .unwrap();
        assert!(!bad_url.ok);
        assert_eq!(bad_url.endpoint, "ftp://evil.example/v1");
    }

    #[test]
    fn upgrade_command_matches_os() {
        assert_eq!(
            upgrade_command_for_os("macos").as_deref(),
            Some("brew update && brew upgrade --cask profile-isolator")
        );
        assert_eq!(
            upgrade_command_for_os("windows").as_deref(),
            Some("scoop update profile-isolator")
        );
        assert_eq!(upgrade_command_for_os("linux"), None);
    }

    #[test]
    fn test_connection_sends_expected_headers_and_maps_statuses() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;

        fn serve_once(status: &str, body: &str) -> (String, std::thread::JoinHandle<String>) {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let handle = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let _ = stream.write_all(resp.as_bytes());
                String::from_utf8_lossy(&buf[..n]).to_string()
            });
            (format!("http://{addr}"), handle)
        }

        let tmp = TempDir::new("net-loopback");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        create_profile_with(&resolver, "codex", "work", false, false).unwrap();
        save_profile_file_with(
            &resolver,
            "codex",
            "work",
            "auth",
            r#"{"OPENAI_API_KEY":"sk-saved-loopback-99"}"#,
        )
        .unwrap();

        // 1. Codex 200 with masked placeholder resolves saved key on disk and checks model_found
        let (base, h) = serve_once("200 OK", r#"{"data":[{"id":"gpt-5.4"},{"id":"gpt-4o"}]}"#);
        let r = test_connection_with(
            &resolver,
            "codex",
            Some(&format!("{base}/v1/")),
            Some("sk-s..."),
            Some("gpt-5.4"),
            Some("work"),
        )
        .unwrap();
        let req = h.join().unwrap().to_ascii_lowercase();
        assert!(r.ok);
        assert_eq!(r.status_code, Some(200));
        assert_eq!(r.model_count, Some(2));
        assert_eq!(r.model_found, Some(true));
        assert!(req.starts_with("get /v1/models http/"));
        assert!(req.contains("authorization: bearer sk-saved-loopback-99"));

        // 2. Gemini sends x-goog-api-key header and NEVER puts key in query string
        let (base, h) = serve_once("200 OK", r#"{"models":[{"name":"models/gemini-2.5-pro"}]}"#);
        let r = test_connection_with(
            &resolver,
            "gemini",
            Some(&format!("{base}/v1?old=1")),
            Some("AIzaSecretHeader"),
            Some("gemini-2.5-pro"),
            None,
        )
        .unwrap();
        let req = h.join().unwrap();
        let first_line = req.lines().next().unwrap_or("");
        assert!(r.ok);
        assert_eq!(r.model_count, Some(1));
        assert_eq!(r.model_found, Some(true));
        assert!(!first_line.contains("AIzaSecretHeader"));
        assert!(!first_line.contains('?'));
        assert!(req
            .to_ascii_lowercase()
            .contains("x-goog-api-key: aizasecretheader"));

        // 3. Claude sends x-api-key + anthropic-version and handles 401
        let (base, h) = serve_once("401 Unauthorized", r#"{"error":"bad key"}"#);
        let r = test_connection_with(
            &resolver,
            "claude",
            Some(&format!("{base}/v1/messages")),
            Some("sk-ant-bad"),
            None,
            None,
        )
        .unwrap();
        let req = h.join().unwrap().to_ascii_lowercase();
        assert!(!r.ok);
        assert_eq!(r.status_code, Some(401));
        assert_eq!(r.message, "Authentication failed (HTTP 401)");
        assert!(req.starts_with("get /v1/models http/"));
        assert!(req.contains("x-api-key: sk-ant-bad"));
        assert!(req.contains("anthropic-version: 2023-06-01"));

        // 4. 429 treated as ok: true (reachable & key accepted)
        let (base, h) = serve_once("429 Too Many Requests", "{}");
        let r = test_connection_with(&resolver, "qwen", Some(&base), Some("sk-qwen"), None, None)
            .unwrap();
        let _ = h.join().unwrap();
        assert!(r.ok);
        assert_eq!(r.status_code, Some(429));
        assert!(r.message.contains("Rate limited (HTTP 429)"));

        // 5. 404 treated as ok: false
        let (base, h) = serve_once("404 Not Found", "{}");
        let r = test_connection_with(&resolver, "codex", Some(&base), Some("sk-qwen"), None, None)
            .unwrap();
        let _ = h.join().unwrap();
        assert!(!r.ok);
        assert_eq!(r.status_code, Some(404));
        assert_eq!(r.message, "Endpoint not found (HTTP 404)");
    }
}
