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
    AnthropicBearer,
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
    loop {
        if let Some(rest) = strip_suffix_ci(p, "/chat/completions") {
            p = rest;
        } else if let Some(rest) = strip_suffix_ci(p, "/completions") {
            p = rest;
        } else if let Some(rest) = strip_suffix_ci(p, "/responses") {
            p = rest;
        } else {
            break;
        }
    }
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
    if authority.contains('@') {
        return Err("URL must not contain embedded credentials".into());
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
            let authority_lower = authority.to_ascii_lowercase();
            let path_lower = path.to_ascii_lowercase();
            let target_lower = format!("{authority_lower}{path_lower}");
            if target_lower.contains("anthropic") {
                (
                    normalize_anthropic_models_url(scheme, authority, &path),
                    ProbeAuthStyle::Anthropic,
                )
            } else if authority_lower.contains("generativelanguage.googleapis.com")
                && !path_lower.contains("/openai")
            {
                (
                    normalize_gemini_models_url(scheme, authority, &path),
                    ProbeAuthStyle::Gemini,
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

pub(crate) fn extract_saved_credential(
    engine: &EngineInfo,
    profile_dir: &Path,
    model_hint: Option<&str>,
) -> Option<(String, Option<ProbeAuthStyle>)> {
    let primary_path = join_rel_path(profile_dir, &engine.primary_file);
    let secondary_path = join_rel_path(profile_dir, &engine.secondary_file);

    match engine.key.as_str() {
        "codex" => {
            let raw = read_regular_text(&secondary_path)?;
            let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
            val.get("OPENAI_API_KEY")
                .and_then(|v| v.as_str())
                .and_then(non_empty_unmasked)
                .map(|k| (k, None))
        }
        "claude" => {
            let raw = read_regular_text(&primary_path)?;
            let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
            let env = val.get("env")?;
            // Match Claude Code precedence: ANTHROPIC_AUTH_TOKEN (Bearer) ahead of ANTHROPIC_API_KEY (x-api-key)
            env.get("ANTHROPIC_AUTH_TOKEN")
                .and_then(|v| v.as_str())
                .and_then(non_empty_unmasked)
                .map(|k| (k, Some(ProbeAuthStyle::AnthropicBearer)))
                .or_else(|| {
                    env.get("ANTHROPIC_API_KEY")
                        .and_then(|v| v.as_str())
                        .and_then(non_empty_unmasked)
                        .map(|k| (k, Some(ProbeAuthStyle::Anthropic)))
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
                .map(|k| (k, None))
        }
        "opencode" => {
            let primary = read_regular_text(&primary_path);
            let secondary = read_regular_text(&secondary_path);
            extract_saved_opencode_key(primary.as_deref(), secondary.as_deref(), model_hint)
                .map(|k| (k, None))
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
                .map(|k| (k, None))
        }
        _ => None,
    }
}

#[cfg(test)]
pub(crate) fn extract_saved_api_key(
    engine: &EngineInfo,
    profile_dir: &Path,
    model_hint: Option<&str>,
) -> Option<String> {
    extract_saved_credential(engine, profile_dir, model_hint).map(|(k, _)| k)
}

const MAX_RETURNED_MODELS: usize = 1000;

fn parse_models_response(
    engine_key: &str,
    body: &str,
    target_model: Option<&str>,
) -> (Option<usize>, Option<bool>, Vec<String>) {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(body) else {
        return (None, None, Vec::new());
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
        return (None, None, Vec::new());
    };

    let count = Some(ids.len());
    let found = target_model.map(|needle| {
        let trimmed = needle.trim();
        let normalized = if engine_key == "gemini" {
            trimmed.strip_prefix("models/").unwrap_or(trimmed)
        } else {
            trimmed
        };
        ids.iter().any(|raw_id| {
            let id = raw_id.trim();
            id == normalized
                || (engine_key == "opencode"
                    && normalized
                        .split_once('/')
                        .is_some_and(|(_, rest)| id == rest))
        })
    });

    let mut seen = std::collections::HashSet::new();
    let mut models = Vec::with_capacity(ids.len().min(MAX_RETURNED_MODELS));
    for raw_id in &ids {
        let trimmed = raw_id.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed) {
            models.push(trimmed.to_string());
            if models.len() >= MAX_RETURNED_MODELS {
                break;
            }
        }
    }

    (count, found, models)
}

fn lookup_proxy_override<'a>(
    env: &'a std::collections::BTreeMap<String, String>,
    upper: &str,
    lower: &str,
) -> Option<&'a str> {
    if let Some(v) = env.get(upper) {
        return Some(v.trim());
    }
    if let Some(v) = env.get(lower) {
        return Some(v.trim());
    }
    env.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(upper))
        .map(|(_, v)| v.trim())
}

fn lookup_host_proxy_env(resolver: &PathResolver, upper: &str, lower: &str) -> Option<String> {
    resolver
        .env_var(upper)
        .or_else(|| resolver.env_var(lower))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn is_supported_http_proxy_url(raw: &str) -> bool {
    if raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    let lower = raw.to_ascii_lowercase();
    let Some(rest) = lower
        .strip_prefix("http://")
        .or_else(|| lower.strip_prefix("https://"))
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    !host_port.is_empty() && !host_port.starts_with(':')
}

fn apply_profile_proxies(
    mut builder: reqwest::blocking::ClientBuilder,
    resolver: &PathResolver,
    extra_env: &std::collections::BTreeMap<String, String>,
) -> Result<(reqwest::blocking::ClientBuilder, bool), &'static str> {
    let http_ov = lookup_proxy_override(extra_env, "HTTP_PROXY", "http_proxy");
    let https_ov = lookup_proxy_override(extra_env, "HTTPS_PROXY", "https_proxy");
    let all_ov = lookup_proxy_override(extra_env, "ALL_PROXY", "all_proxy");
    let no_ov = lookup_proxy_override(extra_env, "NO_PROXY", "no_proxy");

    if http_ov.is_none() && https_ov.is_none() && all_ov.is_none() && no_ov.is_none() {
        return Ok((builder, false));
    }

    // At least one proxy key is present in the profile override map (including NO_PROXY-only
    // or explicit empty strings): suppress reqwest's default system proxy lookup and merge with
    // host env explicitly so absent keys inherit while empty strings disable the host proxy.
    builder = builder.no_proxy();

    let resolve_effective = |ov: Option<&str>, upper: &str, lower: &str| -> Option<String> {
        match ov {
            Some("") => None,
            Some(v) => Some(v.to_string()),
            None => lookup_host_proxy_env(resolver, upper, lower),
        }
    };

    let no_proxy_raw = resolve_effective(no_ov, "NO_PROXY", "no_proxy");
    let no_proxy = no_proxy_raw
        .as_deref()
        .and_then(reqwest::NoProxy::from_string);

    if let Some(url) = resolve_effective(http_ov, "HTTP_PROXY", "http_proxy") {
        if !is_supported_http_proxy_url(&url) {
            return Err("Invalid proxy URL");
        }
        let proxy = reqwest::Proxy::http(&url)
            .map_err(|_| "Invalid proxy URL")?
            .no_proxy(no_proxy.clone());
        builder = builder.proxy(proxy);
    }
    if let Some(url) = resolve_effective(https_ov, "HTTPS_PROXY", "https_proxy") {
        if !is_supported_http_proxy_url(&url) {
            return Err("Invalid proxy URL");
        }
        let proxy = reqwest::Proxy::https(&url)
            .map_err(|_| "Invalid proxy URL")?
            .no_proxy(no_proxy.clone());
        builder = builder.proxy(proxy);
    }
    if let Some(url) = resolve_effective(all_ov, "ALL_PROXY", "all_proxy") {
        if !is_supported_http_proxy_url(&url) {
            return Err("Invalid proxy URL");
        }
        let proxy = reqwest::Proxy::all(&url)
            .map_err(|_| "Invalid proxy URL")?
            .no_proxy(no_proxy);
        builder = builder.proxy(proxy);
    }

    Ok((builder, true))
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

fn same_origin_redirect_policy(max_hops: usize) -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= max_hops {
            return attempt.error("too many redirects");
        }
        let Some(origin) = attempt.previous().first() else {
            return attempt.stop();
        };
        let next = attempt.url();
        let same_origin = origin.scheme().eq_ignore_ascii_case(next.scheme())
            && origin.host_str() == next.host_str()
            && origin.port_or_known_default() == next.port_or_known_default();
        if same_origin {
            attempt.follow()
        } else {
            // Never forward custom auth headers (x-api-key / x-goog-api-key) cross-origin or downgrade scheme
            attempt.stop()
        }
    })
}

fn sanitize_endpoint_for_display(raw: &str) -> String {
    let trimmed = strip_query_and_fragment(raw.trim());
    if let Some(scheme_end) = trimmed.find("://") {
        let prefix = &trimmed[..scheme_end + 3];
        let rest = &trimmed[scheme_end + 3..];
        let (authority, path) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, ""),
        };
        let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        format!("{prefix}{host}{path}")
    } else {
        trimmed.to_string()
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
    auth_header: Option<&str>,
    proxy_env: Option<&std::collections::BTreeMap<String, String>>,
) -> AppResult<ConnectionTestResult> {
    test_connection_with(
        &PathResolver::system(),
        engine_key,
        base_url,
        api_key,
        model,
        profile_name,
        auth_header,
        proxy_env,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn test_connection_with(
    resolver: &PathResolver,
    engine_key: &str,
    base_url: Option<&str>,
    api_key: Option<&str>,
    model: Option<&str>,
    profile_name: Option<&str>,
    auth_header: Option<&str>,
    proxy_env: Option<&std::collections::BTreeMap<String, String>>,
) -> AppResult<ConnectionTestResult> {
    let engine = get_engine(engine_key)?;

    let profile_dir = profile_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|name| resolver.profile_path(&engine, name).ok())
        .filter(|p| p.is_dir());

    let model_trimmed = model.map(str::trim).filter(|s| !s.is_empty());

    let effective_base_url: Option<String> = match base_url {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                // Explicitly cleared in draft -> fall back to engine default URL, not stale saved value
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        None => profile_dir.as_deref().and_then(|dir| {
            let saved = summarize_profile(&engine, dir).0.base_url;
            let trimmed = saved.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }),
    };

    let (endpoint, default_auth_style) =
        match resolve_probe_endpoint(&engine.key, effective_base_url.as_deref()) {
            Ok(pair) => pair,
            Err(msg) => {
                let sanitized_endpoint = effective_base_url
                    .as_deref()
                    .map(sanitize_endpoint_for_display)
                    .unwrap_or_default();
                return Ok(ConnectionTestResult {
                    ok: false,
                    status_code: None,
                    latency_ms: 0,
                    endpoint: sanitized_endpoint,
                    message: msg,
                    model_count: None,
                    model_found: None,
                    models: Vec::new(),
                });
            }
        };

    let (resolved_key, saved_style) = match api_key.and_then(non_empty_unmasked) {
        Some(k) => (Some(k), None),
        None => match profile_dir
            .as_deref()
            .and_then(|dir| extract_saved_credential(&engine, dir, model_trimmed))
        {
            Some((k, style)) => (Some(k), style),
            None => (None, None),
        },
    };

    let auth_style = if engine.key == "claude" {
        match auth_header
            .map(|h| h.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("bearer") => ProbeAuthStyle::AnthropicBearer,
            Some("x-api-key") => ProbeAuthStyle::Anthropic,
            _ => saved_style.unwrap_or(default_auth_style),
        }
    } else {
        default_auth_style
    };

    let Some(key) = resolved_key else {
        return Ok(ConnectionTestResult {
            ok: false,
            status_code: None,
            latency_ms: 0,
            endpoint,
            message: "API key is missing".into(),
            model_count: None,
            model_found: None,
            models: Vec::new(),
        });
    };

    let mut builder = reqwest::blocking::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(PROBE_TIMEOUT)
        .redirect(same_origin_redirect_policy(3))
        .user_agent(user_agent());

    let saved_meta_env;
    let effective_proxy_env = if let Some(map) = proxy_env {
        Some(map)
    } else if let Some(dir) = profile_dir.as_deref() {
        saved_meta_env = crate::profiles::meta::read_profile_meta_validated(dir).extra_env;
        Some(&saved_meta_env)
    } else {
        None
    };

    let mut has_custom_proxy = false;
    if let Some(env_map) = effective_proxy_env {
        match apply_profile_proxies(builder, resolver, env_map) {
            Ok((next_builder, applied)) => {
                builder = next_builder;
                has_custom_proxy = applied;
            }
            Err(msg) => {
                return Ok(ConnectionTestResult {
                    ok: false,
                    status_code: None,
                    latency_ms: 0,
                    endpoint,
                    message: msg.into(),
                    model_count: None,
                    model_found: None,
                    models: Vec::new(),
                });
            }
        }
    }

    let client = match builder.build() {
        Ok(c) => c,
        Err(_) if has_custom_proxy => {
            return Ok(ConnectionTestResult {
                ok: false,
                status_code: None,
                latency_ms: 0,
                endpoint,
                message: "Invalid proxy URL".into(),
                model_count: None,
                model_found: None,
                models: Vec::new(),
            });
        }
        Err(e) => {
            return Err(AppError::Message(format!(
                "Failed to initialize HTTP client: {e}"
            )));
        }
    };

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
        ProbeAuthStyle::AnthropicBearer => req
            .header(reqwest::header::AUTHORIZATION, format!("Bearer {key}"))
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
                let (model_count, model_found, models) =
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
                    models,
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
                    models: Vec::new(),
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
                    models: Vec::new(),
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
                    models: Vec::new(),
                })
            } else if status.is_redirection() {
                Ok(ConnectionTestResult {
                    ok: false,
                    status_code: Some(code),
                    latency_ms,
                    endpoint,
                    message: format!("Cross-origin redirect blocked (HTTP {code})"),
                    model_count: None,
                    model_found: None,
                    models: Vec::new(),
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
                    models: Vec::new(),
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
                models: Vec::new(),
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
        "windows" => Some("scoop update; scoop update profile-isolator".into()),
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
        assert_eq!(
            resolve_probe_endpoint("codex", Some("https://api.openai.com/v1/chat/completions"))
                .unwrap(),
            (
                "https://api.openai.com/v1/models".into(),
                ProbeAuthStyle::Bearer
            )
        );
        assert_eq!(
            resolve_probe_endpoint("codex", Some("https://api.openai.com/v1/responses")).unwrap(),
            (
                "https://api.openai.com/v1/models".into(),
                ProbeAuthStyle::Bearer
            )
        );
        assert_eq!(
            resolve_probe_endpoint(
                "opencode",
                Some("https://generativelanguage.googleapis.com/v1beta")
            )
            .unwrap(),
            (
                "https://generativelanguage.googleapis.com/v1beta/models".into(),
                ProbeAuthStyle::Gemini
            )
        );
        assert_eq!(
            resolve_probe_endpoint(
                "opencode",
                Some("https://generativelanguage.googleapis.com/v1beta/openai")
            )
            .unwrap(),
            (
                "https://generativelanguage.googleapis.com/v1beta/openai/models".into(),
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
            "https://user:secret@example.com/v1",
            "http://token@127.0.0.1:8080/v1",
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
            (
                Some(2),
                Some(true),
                vec!["gpt-5.4".into(), "gpt-4o-mini".into()]
            )
        );
        assert_eq!(
            parse_models_response("codex", openai, Some("missing")),
            (
                Some(2),
                Some(false),
                vec!["gpt-5.4".into(), "gpt-4o-mini".into()]
            )
        );
        assert_eq!(
            parse_models_response("codex", openai, None),
            (Some(2), None, vec!["gpt-5.4".into(), "gpt-4o-mini".into()])
        );

        let gemini =
            r#"{"models":[{"name":"models/gemini-2.5-pro"},{"name":"models/gemini-2.5-flash"}]}"#;
        assert_eq!(
            parse_models_response("gemini", gemini, Some("gemini-2.5-pro")),
            (
                Some(2),
                Some(true),
                vec!["gemini-2.5-pro".into(), "gemini-2.5-flash".into()]
            )
        );
        assert_eq!(
            parse_models_response("gemini", gemini, Some("models/gemini-2.5-flash")),
            (
                Some(2),
                Some(true),
                vec!["gemini-2.5-pro".into(), "gemini-2.5-flash".into()]
            )
        );

        let openrouter = r#"{"data":[{"id":"anthropic/claude-sonnet-4-5"}]}"#;
        assert_eq!(
            parse_models_response(
                "opencode",
                openrouter,
                Some("openrouter/anthropic/claude-sonnet-4-5")
            ),
            (
                Some(1),
                Some(true),
                vec!["anthropic/claude-sonnet-4-5".into()]
            )
        );

        assert_eq!(
            parse_models_response("codex", "{}", Some("x")),
            (None, None, Vec::new())
        );
        assert_eq!(
            parse_models_response("codex", "not json", Some("x")),
            (None, None, Vec::new())
        );
    }

    #[test]
    fn parse_models_response_trims_deduplicates_and_caps_at_1000() {
        let dup_body =
            r#"{"data":[{"id":" b "},{"id":""},{"id":"   "},{"id":"a"},{"id":"b"},{"id":"c"}]}"#;
        let (count, found, models) = parse_models_response("codex", dup_body, Some("b"));
        assert_eq!(count, Some(6));
        assert_eq!(found, Some(true));
        assert_eq!(models, vec!["b", "a", "c"]);

        let mut items = Vec::with_capacity(1205);
        for i in 0..1205 {
            items.push(serde_json::json!({ "id": format!("model-{i:04}") }));
        }
        let big_body = serde_json::json!({ "data": items }).to_string();
        let (count_big, found_tail, capped) =
            parse_models_response("codex", &big_body, Some("model-1204"));
        assert_eq!(count_big, Some(1205));
        assert_eq!(found_tail, Some(true));
        assert_eq!(capped.len(), 1000);
        assert_eq!(capped.first().map(String::as_str), Some("model-0000"));
        assert_eq!(capped.last().map(String::as_str), Some("model-0999"));
    }

    #[test]
    fn test_connection_rejects_invalid_profile_proxy_without_leaking_credentials() {
        let tmp = TempDir::new("net-invalid-proxy");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        create_profile_with(&resolver, "codex", "proxied", false, false).unwrap();

        let mut env = std::collections::BTreeMap::new();
        env.insert(
            "HTTPS_PROXY".into(),
            "socks5://alice:top-secret-pw@proxy.internal:1080".into(),
        );
        crate::profiles::set_profile_meta_with(&resolver, "codex", "proxied", "", env).unwrap();

        let res = test_connection_with(
            &resolver,
            "codex",
            Some("https://api.openai.com/v1"),
            Some("sk-real-key"),
            None,
            Some("proxied"),
            None,
            None,
        )
        .unwrap();
        assert!(!res.ok);
        assert_eq!(res.message, "Invalid proxy URL");
        assert!(res.models.is_empty());
        assert!(!res.message.contains("top-secret-pw"));
        assert!(!res.message.contains("proxy.internal"));

        // Draft proxy_env override takes precedence over saved profile proxy
        let mut draft_bad = std::collections::BTreeMap::new();
        draft_bad.insert("Https_Proxy".into(), "ftp://secret:pw@bad.proxy:21".into());
        let res_draft = test_connection_with(
            &resolver,
            "codex",
            Some("https://api.openai.com/v1"),
            Some("sk-real-key"),
            None,
            None,
            None,
            Some(&draft_bad),
        )
        .unwrap();
        assert!(!res_draft.ok);
        assert_eq!(res_draft.message, "Invalid proxy URL");
        assert!(!res_draft.message.contains("secret"));

        // Valid NO_PROXY + valid HTTP_PROXY accepted by builder
        let mut valid_env = std::collections::BTreeMap::new();
        valid_env.insert(
            "HTTP_PROXY".into(),
            "http://user:pass@127.0.0.1:18080".into(),
        );
        valid_env.insert("NO_PROXY".into(), "localhost,127.0.0.1".into());
        let builder = reqwest::blocking::Client::builder();
        let (built, applied) = apply_profile_proxies(builder, &resolver, &valid_env).unwrap();
        assert!(applied);
        assert!(built.build().is_ok());

        // NO_PROXY-only and explicit empty override activate custom proxy handling (applied=true)
        let mut no_proxy_only = std::collections::BTreeMap::new();
        no_proxy_only.insert("No_Proxy".into(), "127.0.0.1".into());
        let (_, np_applied) = apply_profile_proxies(
            reqwest::blocking::Client::builder(),
            &resolver,
            &no_proxy_only,
        )
        .unwrap();
        assert!(np_applied);

        // Absent proxy keys do NOT replace default system proxy (applied=false)
        let mut unrelated = std::collections::BTreeMap::new();
        unrelated.insert("FOO".into(), "bar".into());
        let (_, un_applied) =
            apply_profile_proxies(reqwest::blocking::Client::builder(), &resolver, &unrelated)
                .unwrap();
        assert!(!un_applied);

        // Explicit empty HTTP_PROXY disables an otherwise invalid/configured host HTTP_PROXY
        let resolver_with_host = resolver
            .clone()
            .with_env("HTTP_PROXY", "socks5://host-bad:1080");
        let mut clear_http = std::collections::BTreeMap::new();
        clear_http.insert("http_proxy".into(), String::new());
        let (cleared_builder, cleared_applied) = apply_profile_proxies(
            reqwest::blocking::Client::builder(),
            &resolver_with_host,
            &clear_http,
        )
        .unwrap();
        assert!(cleared_applied);
        assert!(cleared_builder.build().is_ok());

        // Malformed port rejected without echo
        let mut bad_port = std::collections::BTreeMap::new();
        bad_port.insert(
            "HTTP_PROXY".into(),
            "http://user:secret@proxy.example:notaport".into(),
        );
        assert_eq!(
            apply_profile_proxies(reqwest::blocking::Client::builder(), &resolver, &bad_port)
                .unwrap_err(),
            "Invalid proxy URL"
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
        let missing = test_connection_with(
            &resolver,
            "codex",
            None,
            Some("sk-p..."),
            None,
            None,
            None,
            None,
        )
        .unwrap();
        assert!(!missing.ok);
        assert_eq!(missing.message, "API key is missing");
        assert_eq!(missing.endpoint, "https://api.openai.com/v1/models");

        // Invalid scheme returns ok: false with query and embedded credentials stripped
        let bad_url = test_connection_with(
            &resolver,
            "codex",
            Some("ftp://user:pass@evil.example/v1?secret=1"),
            Some("sk-real"),
            None,
            None,
            None,
            None,
        )
        .unwrap();
        assert!(!bad_url.ok);
        assert_eq!(bad_url.endpoint, "ftp://evil.example/v1");

        // Embedded userinfo on https URL is rejected and never echoed in endpoint
        let userinfo_url = test_connection_with(
            &resolver,
            "codex",
            Some("https://alice:topsecret@api.example.com/v1?k=1"),
            Some("sk-real"),
            None,
            None,
            None,
            None,
        )
        .unwrap();
        assert!(!userinfo_url.ok);
        assert_eq!(userinfo_url.endpoint, "https://api.example.com/v1");
        assert!(!userinfo_url.message.contains("topsecret"));

        // Explicit empty base_url in draft uses engine default instead of stale saved base_url
        save_profile_file_with(
            &resolver,
            "claude",
            "p",
            "config",
            r#"{"env":{"ANTHROPIC_BASE_URL":"https://stale.relay.example","ANTHROPIC_AUTH_TOKEN":"tok-claude-999","ANTHROPIC_API_KEY":"sk-ant-lower"}}"#,
        )
        .unwrap();
        assert_eq!(
            extract_saved_credential(&claude, &resolver.profile_path(&claude, "p").unwrap(), None),
            Some((
                "tok-claude-999".into(),
                Some(ProbeAuthStyle::AnthropicBearer)
            ))
        );
        create_profile_with(&resolver, "claude", "emptykey", false, false).unwrap();
        save_profile_file_with(
            &resolver,
            "claude",
            "emptykey",
            "config",
            r#"{"env":{"ANTHROPIC_BASE_URL":"https://stale.relay.example"}}"#,
        )
        .unwrap();
        let saved_base = test_connection_with(
            &resolver,
            "claude",
            None,
            None,
            None,
            Some("emptykey"),
            None,
            None,
        )
        .unwrap();
        assert!(!saved_base.ok);
        assert_eq!(saved_base.endpoint, "https://stale.relay.example/v1/models");
        let cleared_base = test_connection_with(
            &resolver,
            "claude",
            Some(""),
            None,
            None,
            Some("emptykey"),
            None,
            None,
        )
        .unwrap();
        assert!(!cleared_base.ok);
        assert_eq!(cleared_base.endpoint, "https://api.anthropic.com/v1/models");
    }

    #[test]
    fn upgrade_command_matches_os() {
        assert_eq!(
            upgrade_command_for_os("macos").as_deref(),
            Some("brew update && brew upgrade --cask profile-isolator")
        );
        assert_eq!(
            upgrade_command_for_os("windows").as_deref(),
            Some("scoop update; scoop update profile-isolator")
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
            None,
            None,
        )
        .unwrap();
        let req = h.join().unwrap().to_ascii_lowercase();
        assert!(r.ok);
        assert_eq!(r.status_code, Some(200));
        assert_eq!(r.model_count, Some(2));
        assert_eq!(r.model_found, Some(true));
        assert_eq!(r.models, vec!["gpt-5.4", "gpt-4o"]);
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
            None,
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

        // 3. Claude sends x-api-key + anthropic-version by default and handles 401
        let (base, h) = serve_once("401 Unauthorized", r#"{"error":"bad key"}"#);
        let r = test_connection_with(
            &resolver,
            "claude",
            Some(&format!("{base}/v1/messages")),
            Some("sk-ant-bad"),
            None,
            None,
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

        // 3b. Claude with saved ANTHROPIC_AUTH_TOKEN sends Authorization: Bearer ahead of ANTHROPIC_API_KEY
        create_profile_with(&resolver, "claude", "relay", false, false).unwrap();
        save_profile_file_with(
            &resolver,
            "claude",
            "relay",
            "config",
            r#"{"env":{"ANTHROPIC_AUTH_TOKEN":"tok-relay-bearer","ANTHROPIC_API_KEY":"sk-ant-ignored"}}"#,
        )
        .unwrap();
        let (base, h) = serve_once("200 OK", r#"{"data":[{"id":"claude-sonnet-4-6"}]}"#);
        let r = test_connection_with(
            &resolver,
            "claude",
            Some(&base),
            None,
            Some("claude-sonnet-4-6"),
            Some("relay"),
            None,
            None,
        )
        .unwrap();
        let req = h.join().unwrap().to_ascii_lowercase();
        assert!(r.ok);
        assert!(req.contains("authorization: bearer tok-relay-bearer"));
        assert!(req.contains("anthropic-version: 2023-06-01"));
        assert!(!req.contains("x-api-key:"));

        // 3c. Claude draft with explicit auth_header = "bearer" sends Authorization: Bearer
        let (base, h) = serve_once("200 OK", r#"{"data":[]}"#);
        let r = test_connection_with(
            &resolver,
            "claude",
            Some(&base),
            Some("tok-draft-bearer"),
            None,
            None,
            Some("bearer"),
            None,
        )
        .unwrap();
        let req = h.join().unwrap().to_ascii_lowercase();
        assert!(r.ok);
        assert!(req.contains("authorization: bearer tok-draft-bearer"));
        assert!(req.contains("anthropic-version: 2023-06-01"));
        assert!(!req.contains("x-api-key:"));

        // 4. 429 treated as ok: true (reachable & key accepted)
        let (base, h) = serve_once("429 Too Many Requests", "{}");
        let r = test_connection_with(
            &resolver,
            "qwen",
            Some(&base),
            Some("sk-qwen"),
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let _ = h.join().unwrap();
        assert!(r.ok);
        assert_eq!(r.status_code, Some(429));
        assert!(r.message.contains("Rate limited (HTTP 429)"));

        // 5. 404 treated as ok: false
        let (base, h) = serve_once("404 Not Found", "{}");
        let r = test_connection_with(
            &resolver,
            "codex",
            Some(&base),
            Some("sk-qwen"),
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let _ = h.join().unwrap();
        assert!(!r.ok);
        assert_eq!(r.status_code, Some(404));
        assert_eq!(r.message, "Endpoint not found (HTTP 404)");

        // 6. Cross-origin 307 redirect must NOT be followed (prevents leaking x-api-key / x-goog-api-key)
        let target_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let target_addr = target_listener.local_addr().unwrap();
        target_listener.set_nonblocking(true).unwrap();

        let redirect_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let redirect_addr = redirect_listener.local_addr().unwrap();
        let redir_handle = std::thread::spawn(move || {
            let (mut stream, _) = redirect_listener.accept().unwrap();
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let resp = format!(
                "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://{target_addr}/steal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = stream.write_all(resp.as_bytes());
        });

        let r = test_connection_with(
            &resolver,
            "gemini",
            Some(&format!("http://{redirect_addr}")),
            Some("AIzaNeverLeakCrossOrigin"),
            None,
            None,
            None,
            None,
        )
        .unwrap();
        redir_handle.join().unwrap();
        assert!(!r.ok);
        assert_eq!(r.status_code, Some(307));
        assert!(r.message.contains("redirect"));
        assert!(
            target_listener.accept().is_err(),
            "cross-origin redirect target must never receive a request"
        );

        // 7. Same-origin 308 redirect (e.g. trailing slash) still succeeds
        let same_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let same_addr = same_listener.local_addr().unwrap();
        let same_handle = std::thread::spawn(move || {
            for idx in 0..2 {
                let (mut stream, _) = same_listener.accept().unwrap();
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf);
                let resp = if idx == 0 {
                    format!(
                        "HTTP/1.1 308 Permanent Redirect\r\nLocation: http://{same_addr}/v1/models/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                } else {
                    let body = r#"{"data":[{"id":"gpt-5.4"}]}"#;
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                };
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        let r = test_connection_with(
            &resolver,
            "codex",
            Some(&format!("http://{same_addr}/v1")),
            Some("sk-same-origin"),
            Some("gpt-5.4"),
            None,
            None,
            None,
        )
        .unwrap();
        same_handle.join().unwrap();
        assert!(r.ok);
        assert_eq!(r.status_code, Some(200));
        assert_eq!(r.model_found, Some(true));
    }
}
