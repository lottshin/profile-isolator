//! Per-profile global instruction file sharing and structural MCP server management.
//!
//! Instruction files (`AGENTS.md`, `CLAUDE.md`, `.gemini/GEMINI.md`, `QWEN.md`) may be linked
//! directly to each engine's default home file so edits stay in sync across profiles.
//! MCP server configs are NEVER symlinked — only the engine's MCP section is structurally
//! copied, toggled, or removed so credentials and unrelated profile settings remain isolated.

use crate::config::paths::{join_rel_path, same_path, PathResolver};
use crate::engines::get_engine;
use crate::engines::opencode::strip_jsonc;
use crate::engines::secrets::sanitize_url_for_display;
use crate::error::{AppError, AppResult};
use crate::models::{
    EngineInfo, InstructionStatus, McpServerEntry, McpSourceInfo, McpSyncResult,
    ProfileAssetsStatus,
};
use crate::platform::fs_link::{is_link, remove_link, same_file_identity, write_file_atomic};
use crate::profiles::list_profiles_with;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum McpFormat {
    Toml,
    Json,
    Jsonc,
}

struct EngineAssetSpec {
    instruction_rel: &'static str,
    instruction_default: PathBuf,
    mcp_rel: &'static str,
    mcp_default: PathBuf,
    mcp_default_label: &'static str,
    mcp_section_key: &'static str,
    mcp_format: McpFormat,
    supports_mcp_toggle: bool,
}

fn asset_spec(resolver: &PathResolver, engine: &EngineInfo) -> AppResult<EngineAssetSpec> {
    let default_home = resolver.default_home(engine);
    match engine.key.as_str() {
        "codex" => Ok(EngineAssetSpec {
            instruction_rel: "AGENTS.md",
            instruction_default: default_home.join("AGENTS.md"),
            mcp_rel: "config.toml",
            mcp_default: default_home.join("config.toml"),
            mcp_default_label: "Default (~/.codex/config.toml)",
            mcp_section_key: "mcp_servers",
            mcp_format: McpFormat::Toml,
            supports_mcp_toggle: true,
        }),
        "claude" => {
            let home_claude = resolver.home_dir().join(".claude.json");
            let (mcp_default, mcp_default_label) = if home_claude.exists() {
                (home_claude, "Default (~/.claude.json)")
            } else {
                let fallback = default_home.join(".claude.json");
                if fallback.exists() {
                    (fallback, "Default (~/.claude/.claude.json)")
                } else {
                    (home_claude, "Default (~/.claude.json)")
                }
            };
            Ok(EngineAssetSpec {
                instruction_rel: "CLAUDE.md",
                instruction_default: default_home.join("CLAUDE.md"),
                mcp_rel: ".claude.json",
                mcp_default,
                mcp_default_label,
                mcp_section_key: "mcpServers",
                mcp_format: McpFormat::Json,
                supports_mcp_toggle: false,
            })
        }
        "gemini" => Ok(EngineAssetSpec {
            instruction_rel: ".gemini/GEMINI.md",
            instruction_default: default_home.join("GEMINI.md"),
            mcp_rel: ".gemini/settings.json",
            mcp_default: default_home.join("settings.json"),
            mcp_default_label: "Default (~/.gemini/settings.json)",
            mcp_section_key: "mcpServers",
            mcp_format: McpFormat::Json,
            supports_mcp_toggle: false,
        }),
        "opencode" => {
            let json_default = default_home.join("opencode.json");
            let (mcp_default, mcp_default_label) = if json_default.exists() {
                (json_default, "Default (~/.config/opencode/opencode.json)")
            } else {
                let jsonc_default = default_home.join("opencode.jsonc");
                if jsonc_default.exists() {
                    (jsonc_default, "Default (~/.config/opencode/opencode.jsonc)")
                } else {
                    (json_default, "Default (~/.config/opencode/opencode.json)")
                }
            };
            Ok(EngineAssetSpec {
                instruction_rel: "AGENTS.md",
                instruction_default: default_home.join("AGENTS.md"),
                mcp_rel: "opencode.json",
                mcp_default,
                mcp_default_label,
                mcp_section_key: "mcp",
                mcp_format: McpFormat::Jsonc,
                supports_mcp_toggle: true,
            })
        }
        "qwen" => Ok(EngineAssetSpec {
            instruction_rel: "QWEN.md",
            instruction_default: default_home.join("QWEN.md"),
            mcp_rel: "settings.json",
            mcp_default: default_home.join("settings.json"),
            mcp_default_label: "Default (~/.qwen/settings.json)",
            mcp_section_key: "mcpServers",
            mcp_format: McpFormat::Json,
            supports_mcp_toggle: false,
        }),
        other => Err(AppError::UnknownEngine(other.to_string())),
    }
}

fn resolve_existing_profile(
    resolver: &PathResolver,
    engine: &EngineInfo,
    name: &str,
) -> AppResult<PathBuf> {
    let path = resolver.profile_path(engine, name)?;
    if is_link(&path) {
        return Err(AppError::InvalidPath(format!(
            "Refusing to operate on symlinked profile directory: {}",
            path.display()
        )));
    }
    if !path.is_dir() {
        return Err(AppError::ProfileNotFound {
            name: name.to_string(),
            path: path.display().to_string(),
        });
    }
    Ok(path)
}

fn ensure_safe_parent_dirs(profile_dir: &Path, rel: &str) -> AppResult<PathBuf> {
    if is_link(profile_dir) {
        return Err(AppError::InvalidPath(format!(
            "Refusing to traverse symlinked profile directory: {}",
            profile_dir.display()
        )));
    }
    let comps: Vec<Component<'_>> = Path::new(rel).components().collect();
    if comps.is_empty() {
        return Err(AppError::InvalidPath("Empty relative profile path.".into()));
    }
    let mut cur = profile_dir.to_path_buf();
    for (idx, comp) in comps.iter().enumerate() {
        match comp {
            Component::Normal(seg) => {
                cur.push(seg);
                let is_last = idx + 1 == comps.len();
                if !is_last && is_link(&cur) {
                    return Err(AppError::InvalidPath(format!(
                        "Refusing to traverse symlinked directory: {}",
                        cur.display()
                    )));
                }
            }
            _ => {
                return Err(AppError::InvalidPath(format!(
                    "Invalid relative profile path: {rel}"
                )));
            }
        }
    }
    Ok(cur)
}

fn ensure_safe_profile_subpath(profile_dir: &Path, rel: &str) -> AppResult<PathBuf> {
    let path = ensure_safe_parent_dirs(profile_dir, rel)?;
    ensure_not_symlink_target(&path)?;
    Ok(path)
}

/// Compare two file entry paths without following a symlink at the final path component.
fn same_entry_path(a: &Path, b: &Path) -> bool {
    if is_link(a) || is_link(b) {
        let (Some(pa), Some(na), Some(pb), Some(nb)) =
            (a.parent(), a.file_name(), b.parent(), b.file_name())
        else {
            return false;
        };
        if !same_path(pa, pb) {
            return false;
        }
        #[cfg(any(windows, target_os = "macos"))]
        {
            na.to_string_lossy()
                .eq_ignore_ascii_case(&nb.to_string_lossy())
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            na == nb
        }
    } else {
        same_path(a, b)
    }
}

fn inspect_instruction(spec: &EngineAssetSpec, profile_dir: &Path) -> InstructionStatus {
    let profile_path = join_rel_path(profile_dir, spec.instruction_rel);
    let default_path = &spec.instruction_default;
    let profile_is_link = is_link(&profile_path);
    let default_exists = default_path.is_file();
    let profile_exists = profile_is_link || profile_path.is_file();

    let (mode, link_kind) = if profile_is_link {
        let points_to_default = dunce::canonicalize(&profile_path)
            .ok()
            .is_some_and(|resolved| {
                same_path(&resolved, default_path)
                    || (default_exists && same_file_identity(&profile_path, default_path))
            })
            || (!default_exists
                && fs::read_link(&profile_path).ok().is_some_and(|raw_target| {
                    let abs = if raw_target.is_absolute() {
                        raw_target
                    } else {
                        profile_path
                            .parent()
                            .map(|p| p.join(&raw_target))
                            .unwrap_or(raw_target)
                    };
                    same_entry_path(&abs, default_path)
                }));
        if points_to_default {
            ("shared".to_string(), Some("symlink".to_string()))
        } else {
            ("isolated".to_string(), None)
        }
    } else if profile_path.is_file()
        && default_exists
        && !same_entry_path(&profile_path, default_path)
        && same_file_identity(&profile_path, default_path)
    {
        ("shared".to_string(), Some("hardlink".to_string()))
    } else if profile_path.is_file() {
        ("isolated".to_string(), None)
    } else {
        ("missing".to_string(), None)
    };

    InstructionStatus {
        file_name: spec.instruction_rel.to_string(),
        profile_path: profile_path.display().to_string(),
        default_path: default_path.display().to_string(),
        mode,
        link_kind,
        profile_exists,
        default_exists,
    }
}

fn path_slot_free(path: &Path) -> bool {
    matches!(
        fs::symlink_metadata(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound
    )
}

fn unique_sibling_path(path: &Path, tag: &str) -> AppResult<PathBuf> {
    use rand::RngCore;
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let fname = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "instruction".to_string());
    let first = parent.join(format!("{fname}.{tag}"));
    if path_slot_free(&first) {
        return Ok(first);
    }
    for i in 1..10_000u32 {
        let candidate = parent.join(format!("{fname}.{tag}.{i}"));
        if path_slot_free(&candidate) {
            return Ok(candidate);
        }
    }
    let pid = std::process::id();
    for _ in 0..1024 {
        let suffix = rand::rngs::OsRng.next_u64();
        let candidate = parent.join(format!("{fname}.{tag}.{pid}.{suffix:016x}"));
        if path_slot_free(&candidate) {
            return Ok(candidate);
        }
    }
    Err(AppError::InvalidPath(format!(
        "Failed to allocate unique sibling path for {}",
        path.display()
    )))
}

fn link_instruction_file(default_path: &Path, profile_path: &Path) -> AppResult<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(default_path, profile_path).map_err(|e| {
            AppError::LinkFailed(format!(
                "Failed to symlink {} -> {}: {e}",
                profile_path.display(),
                default_path.display()
            ))
        })
    }
    #[cfg(windows)]
    {
        match fs::hard_link(default_path, profile_path) {
            Ok(()) => Ok(()),
            Err(hl_err) => {
                std::os::windows::fs::symlink_file(default_path, profile_path).map_err(|sym_err| {
                    AppError::LinkFailed(format!(
                        "Failed to link {} -> {} (hardlink: {hl_err}; symlink: {sym_err})",
                        profile_path.display(),
                        default_path.display()
                    ))
                })
            }
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (default_path, profile_path);
        Err(AppError::LinkFailed(
            "File linking is not supported on this operating system.".into(),
        ))
    }
}

fn executable_basename(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let program = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or(rest).trim()
    } else if let Some(rest) = trimmed.strip_prefix('\'') {
        rest.split('\'').next().unwrap_or(rest).trim()
    } else if trimmed.chars().any(char::is_whitespace) {
        let lower = trimmed.to_ascii_lowercase();
        let looks_like_windows_exe_path = !trimmed.contains(" -")
            && !trimmed.contains('=')
            && (lower.ends_with(".exe") || lower.ends_with(".cmd") || lower.ends_with(".bat"));
        if looks_like_windows_exe_path {
            trimmed
        } else {
            trimmed.split_whitespace().next().unwrap_or(trimmed)
        }
    } else {
        trimmed
    };
    let base = program
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(program);
    base.split_whitespace().next().unwrap_or(base).to_string()
}

fn redact_mcp_url(raw: &str) -> String {
    sanitize_url_for_display(raw)
}

fn summarize_mcp_json_entry(name: &str, val: &serde_json::Value) -> McpServerEntry {
    let Some(obj) = val.as_object() else {
        return McpServerEntry {
            name: name.to_string(),
            transport: "unknown".to_string(),
            detail: String::new(),
            enabled: true,
        };
    };

    let cmd_str = obj.get("command").and_then(|c| {
        c.as_str()
            .map(str::to_string)
            .or_else(|| {
                c.as_array()
                    .and_then(|arr| arr.first())
                    .and_then(|first| first.as_str())
                    .map(str::to_string)
            })
            .filter(|s| !s.trim().is_empty())
    });
    let url_str = obj
        .get("url")
        .or_else(|| obj.get("serverUrl"))
        .or_else(|| obj.get("httpUrl"))
        .and_then(|u| u.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let explicit_transport = obj
        .get("type")
        .or_else(|| obj.get("transport"))
        .and_then(|t| t.as_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let transport = if let Some(t) = explicit_transport {
        t
    } else if cmd_str.is_some() {
        "stdio".to_string()
    } else if let Some(u) = url_str {
        let base = u.split(['?', '#']).next().unwrap_or(u);
        if base
            .to_ascii_lowercase()
            .trim_end_matches('/')
            .ends_with("/sse")
        {
            "sse".to_string()
        } else {
            "http".to_string()
        }
    } else {
        "unknown".to_string()
    };

    let detail = if let Some(cmd) = cmd_str {
        executable_basename(&cmd)
    } else if let Some(u) = url_str {
        redact_mcp_url(u)
    } else {
        String::new()
    };

    let enabled = obj.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);

    McpServerEntry {
        name: name.to_string(),
        transport,
        detail,
        enabled,
    }
}

fn summarize_mcp_toml_entry(name: &str, val: &toml::Value) -> McpServerEntry {
    let Some(tbl) = val.as_table() else {
        return McpServerEntry {
            name: name.to_string(),
            transport: "unknown".to_string(),
            detail: String::new(),
            enabled: true,
        };
    };

    let cmd_str = tbl.get("command").and_then(|c| {
        c.as_str()
            .map(str::to_string)
            .or_else(|| {
                c.as_array()
                    .and_then(|arr| arr.first())
                    .and_then(|first| first.as_str())
                    .map(str::to_string)
            })
            .filter(|s| !s.trim().is_empty())
    });
    let url_str = tbl
        .get("url")
        .or_else(|| tbl.get("server_url"))
        .or_else(|| tbl.get("http_url"))
        .and_then(|u| u.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let explicit_transport = tbl
        .get("type")
        .or_else(|| tbl.get("transport"))
        .and_then(|t| t.as_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let transport = if let Some(t) = explicit_transport {
        t
    } else if cmd_str.is_some() {
        "stdio".to_string()
    } else if let Some(u) = url_str {
        let base = u.split(['?', '#']).next().unwrap_or(u);
        if base
            .to_ascii_lowercase()
            .trim_end_matches('/')
            .ends_with("/sse")
        {
            "sse".to_string()
        } else {
            "http".to_string()
        }
    } else {
        "unknown".to_string()
    };

    let detail = if let Some(cmd) = cmd_str {
        executable_basename(&cmd)
    } else if let Some(u) = url_str {
        redact_mcp_url(u)
    } else {
        String::new()
    };

    let enabled = tbl.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);

    McpServerEntry {
        name: name.to_string(),
        transport,
        detail,
        enabled,
    }
}

fn read_mcp_entries(spec: &EngineAssetSpec, path: &Path) -> (Vec<McpServerEntry>, Option<String>) {
    if !path.is_file() {
        return (Vec::new(), None);
    }
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            return (
                Vec::new(),
                Some(format!("Failed to read {}: {e}", spec.mcp_rel)),
            )
        }
    };
    if raw.trim().is_empty() {
        return (Vec::new(), None);
    }

    match spec.mcp_format {
        McpFormat::Toml => {
            let table = match toml::from_str::<toml::Table>(&raw) {
                Ok(t) => t,
                Err(e) => {
                    return (
                        Vec::new(),
                        Some(format!("Invalid TOML in {}: {}", spec.mcp_rel, e.message())),
                    );
                }
            };
            let Some(section) = table.get(spec.mcp_section_key) else {
                return (Vec::new(), None);
            };
            let Some(servers_tbl) = section.as_table() else {
                return (
                    Vec::new(),
                    Some(format!(
                        "Expected '{}' in {} to be a table.",
                        spec.mcp_section_key, spec.mcp_rel
                    )),
                );
            };
            let mut entries: Vec<McpServerEntry> = servers_tbl
                .iter()
                .map(|(k, v)| summarize_mcp_toml_entry(k, v))
                .collect();
            entries.sort_by(|a, b| a.name.cmp(&b.name));
            (entries, None)
        }
        McpFormat::Json | McpFormat::Jsonc => {
            let cleaned = if spec.mcp_format == McpFormat::Jsonc {
                strip_jsonc(&raw)
            } else {
                raw
            };
            let val = match serde_json::from_str::<serde_json::Value>(&cleaned) {
                Ok(v) => v,
                Err(e) => {
                    return (
                        Vec::new(),
                        Some(format!("Invalid JSON in {}: {e}", spec.mcp_rel)),
                    );
                }
            };
            let Some(obj) = val.as_object() else {
                return (
                    Vec::new(),
                    Some(format!(
                        "Expected {} root to be a JSON object.",
                        spec.mcp_rel
                    )),
                );
            };
            let Some(section) = obj.get(spec.mcp_section_key) else {
                return (Vec::new(), None);
            };
            let Some(servers_obj) = section.as_object() else {
                return (
                    Vec::new(),
                    Some(format!(
                        "Expected '{}' in {} to be a JSON object.",
                        spec.mcp_section_key, spec.mcp_rel
                    )),
                );
            };
            let mut entries: Vec<McpServerEntry> = servers_obj
                .iter()
                .map(|(k, v)| summarize_mcp_json_entry(k, v))
                .collect();
            entries.sort_by(|a, b| a.name.cmp(&b.name));
            (entries, None)
        }
    }
}

fn parse_first_toml_header_key(trimmed: &str) -> Option<String> {
    let rest = trimmed
        .strip_prefix("[[")
        .or_else(|| trimmed.strip_prefix('['))?;
    let rest = rest.trim_start();
    if let Some(after_quote) = rest.strip_prefix('"') {
        let mut out = String::new();
        let mut escaped = false;
        for ch in after_quote.chars() {
            if escaped {
                match ch {
                    '\\' => out.push('\\'),
                    '"' => out.push('"'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    other => out.push(other),
                }
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                return Some(out);
            } else {
                out.push(ch);
            }
        }
        None
    } else if let Some(after_quote) = rest.strip_prefix('\'') {
        let end = after_quote.find('\'')?;
        Some(after_quote[..end].to_string())
    } else {
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
            .unwrap_or(rest.len());
        if end == 0 {
            None
        } else {
            Some(rest[..end].to_string())
        }
    }
}

fn is_toml_section_header(trimmed: &str, section_key: &str) -> Option<bool> {
    if !trimmed.starts_with('[') {
        return None;
    }
    let first = parse_first_toml_header_key(trimmed)?;
    Some(first == section_key)
}

fn render_toml_preserving_comments(
    original: &str,
    target: &toml::Table,
    section_key: &str,
) -> AppResult<String> {
    let mut kept_lines: Vec<&str> = Vec::new();
    let mut skipping = false;
    for line in original.lines() {
        let trimmed = line.trim();
        if let Some(is_target_section) = is_toml_section_header(trimmed, section_key) {
            skipping = is_target_section;
            if skipping {
                continue;
            }
        }
        if !skipping {
            kept_lines.push(line);
        }
    }

    while kept_lines.last().is_some_and(|l| l.trim().is_empty()) {
        kept_lines.pop();
    }

    let section_block = if let Some(section_val) = target.get(section_key) {
        let mut wrapper = toml::Table::new();
        wrapper.insert(section_key.to_string(), section_val.clone());
        toml::to_string_pretty(&wrapper)
            .map_err(|e| AppError::Message(format!("Failed to serialize TOML: {e}")))?
    } else {
        String::new()
    };

    let mut candidate = String::new();
    if !kept_lines.is_empty() {
        candidate.push_str(&kept_lines.join("\n"));
        candidate.push('\n');
    }
    if !section_block.is_empty() {
        if !candidate.is_empty() {
            candidate.push('\n');
        }
        candidate.push_str(&section_block);
        if !candidate.ends_with('\n') {
            candidate.push('\n');
        }
    }

    if let Ok(reparsed) = toml::from_str::<toml::Table>(&candidate) {
        if &reparsed == target {
            return Ok(candidate);
        }
    }

    let mut fallback = toml::to_string_pretty(target)
        .map_err(|e| AppError::Message(format!("Failed to serialize TOML: {e}")))?;
    if !fallback.is_empty() && !fallback.ends_with('\n') {
        fallback.push('\n');
    }
    Ok(fallback)
}

fn read_toml_doc(path: &Path, label: &str, required: bool) -> AppResult<(String, toml::Table)> {
    if !path.is_file() {
        if required {
            return Err(AppError::InvalidPath(format!(
                "MCP configuration file not found: {}",
                path.display()
            )));
        }
        return Ok((String::new(), toml::Table::new()));
    }
    let raw = fs::read_to_string(path)?;
    if raw.trim().is_empty() {
        return Ok((raw, toml::Table::new()));
    }
    let table = toml::from_str::<toml::Table>(&raw)
        .map_err(|e| AppError::Message(format!("Invalid TOML in {label}: {}", e.message())))?;
    Ok((raw, table))
}

fn read_json_doc(
    path: &Path,
    label: &str,
    jsonc: bool,
    required: bool,
) -> AppResult<serde_json::Map<String, serde_json::Value>> {
    if !path.is_file() {
        if required {
            return Err(AppError::InvalidPath(format!(
                "MCP configuration file not found: {}",
                path.display()
            )));
        }
        return Ok(serde_json::Map::new());
    }
    let raw = fs::read_to_string(path)?;
    if raw.trim().is_empty() {
        return Ok(serde_json::Map::new());
    }
    let cleaned = if jsonc { strip_jsonc(&raw) } else { raw };
    let val = serde_json::from_str::<serde_json::Value>(&cleaned)
        .map_err(|e| AppError::Message(format!("Invalid JSON in {label}: {e}")))?;
    val.as_object()
        .cloned()
        .ok_or_else(|| AppError::Message(format!("Expected {label} root to be a JSON object.")))
}

fn ensure_not_symlink_target(path: &Path) -> AppResult<()> {
    if is_link(path) {
        return Err(AppError::InvalidPath(format!(
            "Refusing to modify symlinked config file: {}",
            path.display()
        )));
    }
    Ok(())
}

pub fn get_profile_assets(engine_key: &str, name: &str) -> AppResult<ProfileAssetsStatus> {
    get_profile_assets_with(&PathResolver::system(), engine_key, name)
}

pub fn get_profile_assets_with(
    resolver: &PathResolver,
    engine_key: &str,
    name: &str,
) -> AppResult<ProfileAssetsStatus> {
    let engine = get_engine(engine_key)?;
    let profile_dir = resolve_existing_profile(resolver, &engine, name)?;
    let spec = asset_spec(resolver, &engine)?;
    let instruction = inspect_instruction(&spec, &profile_dir);

    let profile_mcp = ensure_safe_profile_subpath(&profile_dir, spec.mcp_rel)?;
    let (mcp_servers, mcp_parse_error) = read_mcp_entries(&spec, &profile_mcp);

    let mut mcp_sources = Vec::new();
    if !same_path(&spec.mcp_default, &profile_mcp) {
        let (default_servers, _) = read_mcp_entries(&spec, &spec.mcp_default);
        mcp_sources.push(McpSourceInfo {
            kind: "default".to_string(),
            profile: None,
            label: spec.mcp_default_label.to_string(),
            servers: default_servers,
        });
    }

    if let Ok(others) = list_profiles_with(resolver, engine_key) {
        for other in others {
            if other.name == name {
                continue;
            }
            let other_dir = PathBuf::from(&other.path);
            if is_link(&other_dir) || same_path(&other_dir, &profile_dir) {
                continue;
            }
            let Ok(other_mcp) = ensure_safe_profile_subpath(&other_dir, spec.mcp_rel) else {
                continue;
            };
            let (servers, _) = read_mcp_entries(&spec, &other_mcp);
            if !servers.is_empty() {
                mcp_sources.push(McpSourceInfo {
                    kind: "profile".to_string(),
                    profile: Some(other.name.clone()),
                    label: other.name,
                    servers,
                });
            }
        }
    }

    Ok(ProfileAssetsStatus {
        engine: engine.key,
        profile: name.to_string(),
        instruction,
        mcp_config_file: spec.mcp_rel.to_string(),
        mcp_section_key: spec.mcp_section_key.to_string(),
        supports_mcp_toggle: spec.supports_mcp_toggle,
        mcp_servers,
        mcp_parse_error,
        mcp_sources,
    })
}

pub fn set_instruction_shared(
    engine_key: &str,
    name: &str,
    shared: bool,
) -> AppResult<ProfileAssetsStatus> {
    set_instruction_shared_with(&PathResolver::system(), engine_key, name, shared)
}

pub fn set_instruction_shared_with(
    resolver: &PathResolver,
    engine_key: &str,
    name: &str,
    shared: bool,
) -> AppResult<ProfileAssetsStatus> {
    let engine = get_engine(engine_key)?;
    let profile_dir = resolve_existing_profile(resolver, &engine, name)?;
    let spec = asset_spec(resolver, &engine)?;
    let profile_path = ensure_safe_parent_dirs(&profile_dir, spec.instruction_rel)?;
    let default_path = &spec.instruction_default;

    if same_entry_path(&profile_path, default_path) {
        return Err(AppError::InvalidPath(
            "Profile instruction file points to the same path as the default instruction file."
                .into(),
        ));
    }

    let current = inspect_instruction(&spec, &profile_dir);

    if shared {
        let default_meta = fs::symlink_metadata(default_path).ok();
        if is_link(default_path) || default_meta.as_ref().is_some_and(|m| m.is_dir()) {
            return Err(AppError::InvalidPath(
                "Default instruction file is a symlink or directory.".into(),
            ));
        }
        if default_meta.as_ref().is_some_and(|m| !m.is_file()) {
            return Err(AppError::InvalidPath(
                "Default instruction file is not a regular file.".into(),
            ));
        }
        let default_exists = default_meta.is_some();

        if current.mode == "shared" && default_exists {
            return get_profile_assets_with(resolver, engine_key, name);
        }

        let profile_meta = fs::symlink_metadata(&profile_path).ok();
        let profile_is_link = profile_meta
            .as_ref()
            .is_some_and(|m| m.file_type().is_symlink())
            || is_link(&profile_path);
        if profile_is_link && current.mode != "shared" {
            return Err(AppError::InvalidPath(format!(
                "Refusing to replace existing custom symlink: {}",
                profile_path.display()
            )));
        }
        if !profile_is_link && profile_meta.as_ref().is_some_and(|m| m.is_dir()) {
            return Err(AppError::InvalidPath(format!(
                "Cannot link instruction file over directory: {}",
                profile_path.display()
            )));
        }
        if !profile_is_link && profile_meta.as_ref().is_some_and(|m| !m.is_file()) {
            return Err(AppError::InvalidPath(format!(
                "Cannot link instruction file over non-regular file: {}",
                profile_path.display()
            )));
        }

        if let Some(parent) = default_path.parent() {
            fs::create_dir_all(parent)?;
        }
        if let Some(parent) = profile_path.parent() {
            fs::create_dir_all(parent)?;
        }

        let default_was_missing = !default_exists;
        let default_bytes = if default_exists {
            fs::read(default_path)?
        } else {
            Vec::new()
        };
        let default_was_empty = default_exists && default_bytes.is_empty();

        let profile_is_regular =
            !profile_is_link && profile_meta.as_ref().is_some_and(|m| m.is_file());
        let local_bytes = if profile_is_regular {
            fs::read(&profile_path)?
        } else {
            Vec::new()
        };
        let keep_backup = profile_is_regular
            && default_exists
            && !default_bytes.is_empty()
            && !local_bytes.is_empty()
            && local_bytes != default_bytes;

        // Always stash the existing entry before mutating default_path or removing profile_path
        // so any subsequent failure can roll back without data loss.
        let stash_path = if profile_is_regular || profile_is_link {
            let stash = unique_sibling_path(&profile_path, "local.stash")?;
            fs::rename(&profile_path, &stash)?;
            Some(stash)
        } else {
            None
        };

        let mut mutated_default = false;
        if default_was_missing || (default_was_empty && !local_bytes.is_empty()) {
            if let Err(err) = write_file_atomic(default_path, &local_bytes, false) {
                if let Some(ref stash) = stash_path {
                    let _ = fs::rename(stash, &profile_path);
                }
                return Err(err);
            }
            mutated_default = true;
        }

        if let Err(err) = link_instruction_file(default_path, &profile_path) {
            if let Some(ref stash) = stash_path {
                let _ = fs::rename(stash, &profile_path);
            }
            if mutated_default {
                if default_was_missing {
                    let _ = fs::remove_file(default_path);
                } else if default_was_empty {
                    let _ = write_file_atomic(default_path, b"", false);
                }
            }
            return Err(err);
        }

        if let Some(stash) = stash_path {
            if keep_backup {
                let backup_path = unique_sibling_path(&profile_path, "local.bak")?;
                fs::rename(&stash, &backup_path)?;
            } else {
                let _ = fs::remove_file(&stash);
            }
        }
    } else if current.mode == "shared" {
        match fs::read(&profile_path) {
            Ok(bytes) => {
                // Atomically replaces the symlink/hardlink entry with a fresh inode without
                // modifying the shared default instruction file.
                write_file_atomic(&profile_path, &bytes, false)?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                remove_link(&profile_path)?;
            }
            Err(e) => return Err(AppError::from(e)),
        }
    }

    get_profile_assets_with(resolver, engine_key, name)
}

pub fn sync_mcp_servers(
    engine_key: &str,
    name: &str,
    source_kind: &str,
    source_profile: Option<String>,
    server_names: Option<Vec<String>>,
) -> AppResult<McpSyncResult> {
    sync_mcp_servers_with(
        &PathResolver::system(),
        engine_key,
        name,
        source_kind,
        source_profile.as_deref(),
        server_names.as_deref(),
    )
}

pub fn sync_mcp_servers_with(
    resolver: &PathResolver,
    engine_key: &str,
    name: &str,
    source_kind: &str,
    source_profile: Option<&str>,
    server_names: Option<&[String]>,
) -> AppResult<McpSyncResult> {
    let engine = get_engine(engine_key)?;
    let dst_dir = resolve_existing_profile(resolver, &engine, name)?;
    let spec = asset_spec(resolver, &engine)?;
    let dst_mcp = ensure_safe_profile_subpath(&dst_dir, spec.mcp_rel)?;

    let (src_mcp, src_label) = match source_kind.trim() {
        "default" => (spec.mcp_default.clone(), spec.mcp_default_label.to_string()),
        "profile" => {
            let sp = source_profile
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    AppError::InvalidSettings(
                        "Source profile name is required when sourceKind is 'profile'.".into(),
                    )
                })?;
            let src_dir = resolve_existing_profile(resolver, &engine, sp)?;
            if same_path(&src_dir, &dst_dir) {
                return Err(AppError::InvalidSettings(
                    "Cannot sync MCP servers from the same profile.".into(),
                ));
            }
            (
                ensure_safe_profile_subpath(&src_dir, spec.mcp_rel)?,
                format!("profile '{sp}'"),
            )
        }
        other => {
            return Err(AppError::InvalidSettings(format!(
                "Invalid MCP source kind '{other}'. Expected 'default' or 'profile'."
            )));
        }
    };

    if same_path(&src_mcp, &dst_mcp) {
        return Err(AppError::InvalidSettings(
            "Source and destination MCP configuration files are the same.".into(),
        ));
    }

    let filter: Option<HashSet<&str>> =
        server_names.map(|list| list.iter().map(String::as_str).collect());

    let mut added = 0usize;
    let mut updated = 0usize;

    match spec.mcp_format {
        McpFormat::Toml => {
            let (_, src_doc) = read_toml_doc(&src_mcp, &src_label, true)?;
            let src_section: BTreeMap<String, toml::Value> = match src_doc.get(spec.mcp_section_key)
            {
                Some(v) => v
                    .as_table()
                    .ok_or_else(|| {
                        AppError::Message(format!(
                            "Expected '{}' in {src_label} to be a table.",
                            spec.mcp_section_key
                        ))
                    })?
                    .iter()
                    .filter(|(k, _)| filter.as_ref().is_none_or(|f| f.contains(k.as_str())))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
                None => BTreeMap::new(),
            };

            let (orig_raw, mut dst_doc) = read_toml_doc(&dst_mcp, spec.mcp_rel, false)?;
            let dst_section = match dst_doc
                .entry(spec.mcp_section_key.to_string())
                .or_insert_with(|| toml::Value::Table(toml::Table::new()))
            {
                toml::Value::Table(t) => t,
                _ => {
                    return Err(AppError::Message(format!(
                        "Expected '{}' in {} to be a table.",
                        spec.mcp_section_key, spec.mcp_rel
                    )));
                }
            };

            for (k, v) in src_section {
                if dst_section.contains_key(&k) {
                    updated += 1;
                } else {
                    added += 1;
                }
                dst_section.insert(k, v);
            }

            if added > 0 || updated > 0 {
                let rendered =
                    render_toml_preserving_comments(&orig_raw, &dst_doc, spec.mcp_section_key)?;
                write_file_atomic(&dst_mcp, rendered.as_bytes(), true)?;
            }
        }
        McpFormat::Json | McpFormat::Jsonc => {
            let jsonc = spec.mcp_format == McpFormat::Jsonc;
            let src_doc = read_json_doc(&src_mcp, &src_label, jsonc, true)?;
            let src_section: BTreeMap<String, serde_json::Value> =
                match src_doc.get(spec.mcp_section_key) {
                    Some(v) => v
                        .as_object()
                        .ok_or_else(|| {
                            AppError::Message(format!(
                                "Expected '{}' in {src_label} to be a JSON object.",
                                spec.mcp_section_key
                            ))
                        })?
                        .iter()
                        .filter(|(k, _)| filter.as_ref().is_none_or(|f| f.contains(k.as_str())))
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect(),
                    None => BTreeMap::new(),
                };

            let mut dst_doc = read_json_doc(&dst_mcp, spec.mcp_rel, jsonc, false)?;
            let dst_section = match dst_doc
                .entry(spec.mcp_section_key.to_string())
                .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()))
            {
                serde_json::Value::Object(m) => m,
                _ => {
                    return Err(AppError::Message(format!(
                        "Expected '{}' in {} to be a JSON object.",
                        spec.mcp_section_key, spec.mcp_rel
                    )));
                }
            };

            for (k, v) in src_section {
                if dst_section.contains_key(&k) {
                    updated += 1;
                } else {
                    added += 1;
                }
                dst_section.insert(k, v);
            }

            if added > 0 || updated > 0 {
                let raw = serde_json::to_string_pretty(&serde_json::Value::Object(dst_doc))?;
                write_file_atomic(&dst_mcp, format!("{raw}\n").as_bytes(), true)?;
            }
        }
    }

    let status = get_profile_assets_with(resolver, engine_key, name)?;
    Ok(McpSyncResult {
        added,
        updated,
        total: status.mcp_servers.len(),
        status,
    })
}

pub fn toggle_mcp_server(
    engine_key: &str,
    name: &str,
    server_name: &str,
    enabled: bool,
) -> AppResult<ProfileAssetsStatus> {
    toggle_mcp_server_with(
        &PathResolver::system(),
        engine_key,
        name,
        server_name,
        enabled,
    )
}

pub fn toggle_mcp_server_with(
    resolver: &PathResolver,
    engine_key: &str,
    name: &str,
    server_name: &str,
    enabled: bool,
) -> AppResult<ProfileAssetsStatus> {
    let engine = get_engine(engine_key)?;
    let spec = asset_spec(resolver, &engine)?;
    if !spec.supports_mcp_toggle {
        return Err(AppError::InvalidSettings(format!(
            "{} does not support toggling individual MCP servers.",
            engine.label
        )));
    }
    let dst_dir = resolve_existing_profile(resolver, &engine, name)?;
    let dst_mcp = ensure_safe_profile_subpath(&dst_dir, spec.mcp_rel)?;

    match spec.mcp_format {
        McpFormat::Toml => {
            let (orig_raw, mut doc) = read_toml_doc(&dst_mcp, spec.mcp_rel, true)?;
            let section = doc
                .get_mut(spec.mcp_section_key)
                .and_then(|v| v.as_table_mut())
                .ok_or_else(|| {
                    AppError::Message(format!("MCP server '{server_name}' not found."))
                })?;
            let entry = section
                .get_mut(server_name)
                .and_then(|v| v.as_table_mut())
                .ok_or_else(|| {
                    AppError::Message(format!("MCP server '{server_name}' not found."))
                })?;
            entry.insert("enabled".to_string(), toml::Value::Boolean(enabled));
            let rendered = render_toml_preserving_comments(&orig_raw, &doc, spec.mcp_section_key)?;
            write_file_atomic(&dst_mcp, rendered.as_bytes(), true)?;
        }
        McpFormat::Json | McpFormat::Jsonc => {
            let jsonc = spec.mcp_format == McpFormat::Jsonc;
            let mut doc = read_json_doc(&dst_mcp, spec.mcp_rel, jsonc, true)?;
            let section = doc
                .get_mut(spec.mcp_section_key)
                .and_then(|v| v.as_object_mut())
                .ok_or_else(|| {
                    AppError::Message(format!("MCP server '{server_name}' not found."))
                })?;
            let entry = section
                .get_mut(server_name)
                .and_then(|v| v.as_object_mut())
                .ok_or_else(|| {
                    AppError::Message(format!("MCP server '{server_name}' not found."))
                })?;
            entry.insert("enabled".to_string(), serde_json::Value::Bool(enabled));
            let raw = serde_json::to_string_pretty(&serde_json::Value::Object(doc))?;
            write_file_atomic(&dst_mcp, format!("{raw}\n").as_bytes(), true)?;
        }
    }

    get_profile_assets_with(resolver, engine_key, name)
}

pub fn remove_mcp_server(
    engine_key: &str,
    name: &str,
    server_name: &str,
) -> AppResult<ProfileAssetsStatus> {
    remove_mcp_server_with(&PathResolver::system(), engine_key, name, server_name)
}

pub fn remove_mcp_server_with(
    resolver: &PathResolver,
    engine_key: &str,
    name: &str,
    server_name: &str,
) -> AppResult<ProfileAssetsStatus> {
    let engine = get_engine(engine_key)?;
    let spec = asset_spec(resolver, &engine)?;
    let dst_dir = resolve_existing_profile(resolver, &engine, name)?;
    let dst_mcp = ensure_safe_profile_subpath(&dst_dir, spec.mcp_rel)?;

    match spec.mcp_format {
        McpFormat::Toml => {
            let (orig_raw, mut doc) = read_toml_doc(&dst_mcp, spec.mcp_rel, true)?;
            let section = doc
                .get_mut(spec.mcp_section_key)
                .and_then(|v| v.as_table_mut())
                .ok_or_else(|| {
                    AppError::Message(format!("MCP server '{server_name}' not found."))
                })?;
            if section.remove(server_name).is_none() {
                return Err(AppError::Message(format!(
                    "MCP server '{server_name}' not found."
                )));
            }
            let is_empty = section.is_empty();
            if is_empty {
                doc.remove(spec.mcp_section_key);
            }
            let rendered = render_toml_preserving_comments(&orig_raw, &doc, spec.mcp_section_key)?;
            write_file_atomic(&dst_mcp, rendered.as_bytes(), true)?;
        }
        McpFormat::Json | McpFormat::Jsonc => {
            let jsonc = spec.mcp_format == McpFormat::Jsonc;
            let mut doc = read_json_doc(&dst_mcp, spec.mcp_rel, jsonc, true)?;
            let section = doc
                .get_mut(spec.mcp_section_key)
                .and_then(|v| v.as_object_mut())
                .ok_or_else(|| {
                    AppError::Message(format!("MCP server '{server_name}' not found."))
                })?;
            if section.remove(server_name).is_none() {
                return Err(AppError::Message(format!(
                    "MCP server '{server_name}' not found."
                )));
            }
            let is_empty = section.is_empty();
            if is_empty {
                doc.remove(spec.mcp_section_key);
            }
            let raw = serde_json::to_string_pretty(&serde_json::Value::Object(doc))?;
            write_file_atomic(&dst_mcp, format!("{raw}\n").as_bytes(), true)?;
        }
    }

    get_profile_assets_with(resolver, engine_key, name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{create_profile_with, save_profile_file_with};
    use crate::test_support::TempDir;

    #[test]
    fn instruction_share_unshare_backs_up_conflict_and_preserves_default_target() {
        let tmp = TempDir::new("mcp-inst");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let gemini = get_engine("gemini").unwrap();

        create_profile_with(&resolver, "gemini", "work", false, false).unwrap();
        let prof = resolver.profile_path(&gemini, "work").unwrap();
        let default_md = resolver.default_home(&gemini).join("GEMINI.md");
        let profile_md = prof.join(".gemini").join("GEMINI.md");

        let initial = get_profile_assets_with(&resolver, "gemini", "work").unwrap();
        assert_eq!(initial.instruction.file_name, ".gemini/GEMINI.md");
        assert_eq!(initial.instruction.mode, "missing");
        assert!(!initial.instruction.profile_exists);
        assert!(!initial.instruction.default_exists);

        // Seed differing default and local files
        fs::create_dir_all(default_md.parent().unwrap()).unwrap();
        fs::write(&default_md, "# Global Gemini rules\n").unwrap();
        fs::write(&profile_md, "# Local draft rules\n").unwrap();

        let shared = set_instruction_shared_with(&resolver, "gemini", "work", true).unwrap();
        assert_eq!(shared.instruction.mode, "shared");
        assert!(shared.instruction.link_kind.is_some());
        assert_eq!(
            fs::read_to_string(&profile_md).unwrap(),
            "# Global Gemini rules\n"
        );
        // Conflicting local file must be backed up as GEMINI.md.local.bak
        let bak = prof.join(".gemini").join("GEMINI.md.local.bak");
        assert_eq!(fs::read_to_string(&bak).unwrap(), "# Local draft rules\n");

        // Unshare copies bytes and preserves default target untouched
        let unshared = set_instruction_shared_with(&resolver, "gemini", "work", false).unwrap();
        assert_eq!(unshared.instruction.mode, "isolated");
        assert_eq!(unshared.instruction.link_kind, None);
        assert!(!is_link(&profile_md));
        assert!(!same_file_identity(&profile_md, &default_md));
        fs::write(&profile_md, "# Diverged\n").unwrap();
        assert_eq!(
            fs::read_to_string(&default_md).unwrap(),
            "# Global Gemini rules\n"
        );

        // Sharing again with a second conflict creates .local.bak.1
        let shared2 = set_instruction_shared_with(&resolver, "gemini", "work", true).unwrap();
        assert_eq!(shared2.instruction.mode, "shared");
        assert_eq!(
            fs::read_to_string(prof.join(".gemini").join("GEMINI.md.local.bak.1")).unwrap(),
            "# Diverged\n"
        );
    }

    #[test]
    fn codex_toml_sync_toggle_remove_preserves_comments_and_redacts_detail() {
        let tmp = TempDir::new("mcp-codex");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let codex = get_engine("codex").unwrap();

        let default_cfg = resolver.default_home(&codex).join("config.toml");
        fs::create_dir_all(default_cfg.parent().unwrap()).unwrap();
        fs::write(
            &default_cfg,
            r#"
model = "gpt-5.4"

[mcp_servers.github]
command = "/usr/local/bin/npx"
args = ["-y", "@modelcontextprotocol/server-github", "--token", "ghp_SUPERSECRET"]

[mcp_servers.github.env]
GITHUB_PERSONAL_ACCESS_TOKEN = "ghp_ENVSECRET"

[mcp_servers.remote_api]
url = "https://alice:hunter2@mcp.example.com/sse?api_key=leakme#frag"
bearer_token_env_var = "MY_TOKEN"
"#,
        )
        .unwrap();

        create_profile_with(&resolver, "codex", "work", false, false).unwrap();
        save_profile_file_with(
            &resolver,
            "codex",
            "work",
            "config",
            "# Keep this comment!\nmodel = \"gpt-5.4\"\n\n[model_providers.custom]\n# Provider comment\nbase_url = \"https://proxy.dev/v1\"\n",
        )
        .unwrap();

        let assets = get_profile_assets_with(&resolver, "codex", "work").unwrap();
        assert!(assets.supports_mcp_toggle);
        assert_eq!(assets.mcp_config_file, "config.toml");
        assert_eq!(assets.mcp_section_key, "mcp_servers");
        let def_src = assets
            .mcp_sources
            .iter()
            .find(|s| s.kind == "default")
            .unwrap();
        assert_eq!(def_src.servers.len(), 2);

        // Verify details NEVER expose secrets, args, query strings, or env
        let serialized = serde_json::to_string(&assets).unwrap();
        for secret in [
            "ghp_SUPERSECRET",
            "ghp_ENVSECRET",
            "hunter2",
            "leakme",
            "server-github",
        ] {
            assert!(!serialized.contains(secret), "leaked {secret}");
        }
        let gh = def_src.servers.iter().find(|s| s.name == "github").unwrap();
        assert_eq!(gh.transport, "stdio");
        assert_eq!(gh.detail, "npx");
        let rem = def_src
            .servers
            .iter()
            .find(|s| s.name == "remote_api")
            .unwrap();
        assert_eq!(rem.transport, "sse");
        assert_eq!(rem.detail, "https://***:***@mcp.example.com/sse");

        // Sync both servers
        let synced =
            sync_mcp_servers_with(&resolver, "codex", "work", "default", None, None).unwrap();
        assert_eq!(synced.added, 2);
        assert_eq!(synced.updated, 0);
        assert_eq!(synced.total, 2);

        let prof_cfg_path = resolver
            .profile_path(&codex, "work")
            .unwrap()
            .join("config.toml");
        assert!(!is_link(&prof_cfg_path));
        let prof_cfg = fs::read_to_string(&prof_cfg_path).unwrap();
        assert!(prof_cfg.contains("# Keep this comment!"));
        assert!(prof_cfg.contains("# Provider comment"));
        assert!(prof_cfg.contains("ghp_ENVSECRET")); // real value preserved locally

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&prof_cfg_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        // Toggle github disabled
        let toggled = toggle_mcp_server_with(&resolver, "codex", "work", "github", false).unwrap();
        let gh_after = toggled
            .mcp_servers
            .iter()
            .find(|s| s.name == "github")
            .unwrap();
        assert!(!gh_after.enabled);
        assert!(fs::read_to_string(&prof_cfg_path)
            .unwrap()
            .contains("# Keep this comment!"));

        // Re-syncing only `github` counts as updated = 1
        let resync = sync_mcp_servers_with(
            &resolver,
            "codex",
            "work",
            "default",
            None,
            Some(&["github".into()]),
        )
        .unwrap();
        assert_eq!(resync.added, 0);
        assert_eq!(resync.updated, 1);

        // Remove both servers
        remove_mcp_server_with(&resolver, "codex", "work", "github").unwrap();
        let after_rm = remove_mcp_server_with(&resolver, "codex", "work", "remote_api").unwrap();
        assert!(after_rm.mcp_servers.is_empty());
        let final_cfg = fs::read_to_string(&prof_cfg_path).unwrap();
        assert!(final_cfg.contains("# Keep this comment!"));
        assert!(!final_cfg.contains("mcp_servers"));
    }

    #[test]
    fn claude_gemini_opencode_and_qwen_mcp_paths_and_mutations() {
        let tmp = TempDir::new("mcp-other-engines");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());

        // Claude: default is ~/.claude.json, profile is $profile/.claude.json; preserve unrelated keys
        let home_claude = resolver.home_dir().join(".claude.json");
        fs::write(
            &home_claude,
            r#"{"oauthAccount":{"email":"a@b.com"},"mcpServers":{"fs":{"command":"C:\\nodejs\\npx.cmd","args":["@mcp/fs"]}}}"#,
        )
        .unwrap();
        create_profile_with(&resolver, "claude", "team", false, false).unwrap();
        let claude = get_engine("claude").unwrap();
        let prof_claude_json = resolver
            .profile_path(&claude, "team")
            .unwrap()
            .join(".claude.json");
        fs::write(&prof_claude_json, r#"{"numStartups":7,"projects":{}}"#).unwrap();

        let c_sync =
            sync_mcp_servers_with(&resolver, "claude", "team", "default", None, None).unwrap();
        assert_eq!(c_sync.added, 1);
        assert_eq!(c_sync.status.mcp_servers[0].detail, "npx.cmd");
        assert!(!c_sync.status.supports_mcp_toggle);
        assert!(toggle_mcp_server_with(&resolver, "claude", "team", "fs", false).is_err());

        let claude_val: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&prof_claude_json).unwrap()).unwrap();
        assert_eq!(claude_val["numStartups"], 7);
        assert!(claude_val.get("oauthAccount").is_none()); // NOT copied from default!
        assert!(claude_val["mcpServers"]["fs"].is_object());

        // Gemini: default ~/.gemini/settings.json -> $profile/.gemini/settings.json
        let gemini = get_engine("gemini").unwrap();
        fs::create_dir_all(resolver.default_home(&gemini)).unwrap();
        fs::write(
            resolver.default_home(&gemini).join("settings.json"),
            r#"{"mcpServers":{"docs":{"url":"https://docs.example.com/mcp?tok=1"}}}"#,
        )
        .unwrap();
        create_profile_with(&resolver, "gemini", "g1", false, false).unwrap();
        let g_sync =
            sync_mcp_servers_with(&resolver, "gemini", "g1", "default", None, None).unwrap();
        assert_eq!(g_sync.added, 1);
        assert_eq!(
            g_sync.status.mcp_servers[0].detail,
            "https://docs.example.com/mcp"
        );
        assert_eq!(g_sync.status.mcp_servers[0].transport, "http");

        // OpenCode: JSONC with `mcp` key and array `command` + toggle support
        let oc = get_engine("opencode").unwrap();
        fs::create_dir_all(resolver.default_home(&oc)).unwrap();
        fs::write(
            resolver.default_home(&oc).join("opencode.json"),
            r#"{
              // comment
              "mcp": {
                "context7": {
                  "type": "remote",
                  "url": "https://u:p@mcp.context7.com/mcp?key=xyz",
                  "enabled": true,
                },
                "local_tool": {
                  "type": "local",
                  "command": ["/opt/bin/uvx", "mcp-server", "--secret", "NOPE"],
                },
              },
            }"#,
        )
        .unwrap();
        create_profile_with(&resolver, "opencode", "zen", false, false).unwrap();
        let o_sync =
            sync_mcp_servers_with(&resolver, "opencode", "zen", "default", None, None).unwrap();
        assert_eq!(o_sync.added, 2);
        let lt = o_sync
            .status
            .mcp_servers
            .iter()
            .find(|s| s.name == "local_tool")
            .unwrap();
        assert_eq!(lt.transport, "local");
        assert_eq!(lt.detail, "uvx");
        let o_toggled =
            toggle_mcp_server_with(&resolver, "opencode", "zen", "context7", false).unwrap();
        assert!(
            !o_toggled
                .mcp_servers
                .iter()
                .find(|s| s.name == "context7")
                .unwrap()
                .enabled
        );

        // Qwen: profile-to-profile sync
        create_profile_with(&resolver, "qwen", "q1", false, false).unwrap();
        create_profile_with(&resolver, "qwen", "q2", false, false).unwrap();
        let qwen = get_engine("qwen").unwrap();
        fs::write(
            resolver.profile_path(&qwen, "q1").unwrap().join("settings.json"),
            r#"{"model":{"name":"qwen3"},"mcpServers":{"search":{"command":"node","args":["s.js"]}}}"#,
        )
        .unwrap();
        let q2_sync =
            sync_mcp_servers_with(&resolver, "qwen", "q2", "profile", Some("q1"), None).unwrap();
        assert_eq!(q2_sync.added, 1);
        assert_eq!(q2_sync.status.mcp_servers[0].name, "search");
        assert_eq!(q2_sync.status.mcp_servers[0].detail, "node");
        assert!(
            sync_mcp_servers_with(&resolver, "qwen", "q2", "profile", Some("q2"), None).is_err()
        );
    }

    #[test]
    fn mcp_edge_cases_claude_fallback_inline_toml_and_parse_error() {
        let tmp = TempDir::new("mcp-edge");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());

        // Claude fallback to ~/.claude/.claude.json when ~/.claude.json is absent
        let claude = get_engine("claude").unwrap();
        let fallback_dir = resolver.default_home(&claude);
        fs::create_dir_all(&fallback_dir).unwrap();
        fs::write(
            fallback_dir.join(".claude.json"),
            r#"{"mcpServers":{"fb":{"command":"npx"}}}"#,
        )
        .unwrap();
        create_profile_with(&resolver, "claude", "p1", false, false).unwrap();
        let c_sync =
            sync_mcp_servers_with(&resolver, "claude", "p1", "default", None, None).unwrap();
        assert_eq!(c_sync.added, 1);
        assert_eq!(c_sync.status.mcp_servers[0].name, "fb");

        // Codex inline table `mcp_servers = { ... }` falls back cleanly without corruption
        let codex = get_engine("codex").unwrap();
        create_profile_with(&resolver, "codex", "c1", false, false).unwrap();
        let c1_cfg = resolver
            .profile_path(&codex, "c1")
            .unwrap()
            .join("config.toml");
        fs::write(
            &c1_cfg,
            "model = \"gpt-5.4\"\nmcp_servers = { inline_srv = { command = \"node\" } }\n",
        )
        .unwrap();
        let toggled =
            toggle_mcp_server_with(&resolver, "codex", "c1", "inline_srv", false).unwrap();
        assert_eq!(toggled.mcp_servers.len(), 1);
        assert!(!toggled.mcp_servers[0].enabled);
        let parsed: toml::Table = toml::from_str(&fs::read_to_string(&c1_cfg).unwrap()).unwrap();
        assert_eq!(parsed["model"].as_str(), Some("gpt-5.4"));
        assert_eq!(
            parsed["mcp_servers"]["inline_srv"]["enabled"].as_bool(),
            Some(false)
        );

        // Malformed TOML reports mcp_parse_error instead of failing get_profile_assets
        fs::write(&c1_cfg, "model = [unclosed\n").unwrap();
        let bad = get_profile_assets_with(&resolver, "codex", "c1").unwrap();
        assert!(bad.mcp_parse_error.is_some());
        assert!(bad.mcp_servers.is_empty());
    }

    #[test]
    fn mcp_executable_basename_jsonc_fallback_and_symlink_guards() {
        // executable_basename never leaks command-line args or env secrets while keeping Windows paths
        assert_eq!(executable_basename("node /opt/srv.js --token x"), "node");
        assert_eq!(executable_basename("/usr/bin/env API_KEY=x npx"), "env");
        assert_eq!(
            executable_basename(r"C:\Program Files\nodejs\npx.cmd"),
            "npx.cmd"
        );
        assert_eq!(
            executable_basename("\"/path/with space/bin\" --tok x"),
            "bin"
        );

        let tmp = TempDir::new("mcp-sec");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());

        // OpenCode falls back to opencode.jsonc when opencode.json is absent
        let oc = get_engine("opencode").unwrap();
        fs::create_dir_all(resolver.default_home(&oc)).unwrap();
        fs::write(
            resolver.default_home(&oc).join("opencode.jsonc"),
            "{ // jsonc\n \"mcp\": { \"j1\": { \"type\": \"remote\", \"url\": \"https://example.com\" } } }\n",
        )
        .unwrap();
        create_profile_with(&resolver, "opencode", "z", false, false).unwrap();
        let oc_assets = get_profile_assets_with(&resolver, "opencode", "z").unwrap();
        let def_src = oc_assets
            .mcp_sources
            .iter()
            .find(|s| s.kind == "default")
            .unwrap();
        assert!(def_src.label.contains("opencode.jsonc"));
        assert_eq!(def_src.servers.len(), 1);
        assert_eq!(def_src.servers[0].name, "j1");

        // Sharing when default is missing seeds default and does not leave stash files
        let codex = get_engine("codex").unwrap();
        create_profile_with(&resolver, "codex", "seed", false, false).unwrap();
        let seed_dir = resolver.profile_path(&codex, "seed").unwrap();
        fs::write(seed_dir.join("AGENTS.md"), "# Seeded\n").unwrap();
        let seeded = set_instruction_shared_with(&resolver, "codex", "seed", true).unwrap();
        assert_eq!(seeded.instruction.mode, "shared");
        assert_eq!(
            fs::read_to_string(resolver.default_home(&codex).join("AGENTS.md")).unwrap(),
            "# Seeded\n"
        );
        assert!(!seed_dir.join("AGENTS.md.local.stash").exists());

        #[cfg(unix)]
        {
            // Symlinked intermediate .gemini directory is rejected on both instruction & MCP writes
            let gemini = get_engine("gemini").unwrap();
            let g_root = resolver.ensure_root(&gemini).unwrap();
            let g_prof = g_root.join("glink");
            fs::create_dir_all(&g_prof).unwrap();
            let outside = tmp.path().join("outside");
            fs::create_dir_all(&outside).unwrap();
            std::os::unix::fs::symlink(&outside, g_prof.join(".gemini")).unwrap();
            assert!(set_instruction_shared_with(&resolver, "gemini", "glink", true).is_err());
            assert!(get_profile_assets_with(&resolver, "gemini", "glink").is_err());

            // Symlinked default instruction file is rejected so dotfiles symlinks are never detached
            let qwen = get_engine("qwen").unwrap();
            create_profile_with(&resolver, "qwen", "q", false, false).unwrap();
            fs::create_dir_all(resolver.default_home(&qwen)).unwrap();
            let dotfile = tmp.path().join("dot-qwen.md");
            fs::write(&dotfile, "# dotfile\n").unwrap();
            std::os::unix::fs::symlink(&dotfile, resolver.default_home(&qwen).join("QWEN.md"))
                .unwrap();
            let err = set_instruction_shared_with(&resolver, "qwen", "q", true).unwrap_err();
            assert!(err.to_string().contains("symlink or directory"));

            // Custom profile symlink pointing elsewhere is rejected rather than clobbered
            let claude = get_engine("claude").unwrap();
            create_profile_with(&resolver, "claude", "c", false, false).unwrap();
            let c_dir = resolver.profile_path(&claude, "c").unwrap();
            let custom = tmp.path().join("custom.md");
            fs::write(&custom, "# custom\n").unwrap();
            std::os::unix::fs::symlink(&custom, c_dir.join("CLAUDE.md")).unwrap();
            assert!(set_instruction_shared_with(&resolver, "claude", "c", true).is_err());
            assert!(is_link(&c_dir.join("CLAUDE.md")));

            // Dangling symlink pointing to default is cleanly unlinked on unshare
            fs::remove_file(resolver.default_home(&codex).join("AGENTS.md")).unwrap();
            let unshared = set_instruction_shared_with(&resolver, "codex", "seed", false).unwrap();
            assert_eq!(unshared.instruction.mode, "missing");
            assert!(!is_link(&seed_dir.join("AGENTS.md")));

            // Symlinked source profile MCP file is rejected on profile-to-profile sync
            create_profile_with(&resolver, "codex", "src_sym", false, false).unwrap();
            create_profile_with(&resolver, "codex", "dst_sym", false, false).unwrap();
            let src_cfg = resolver
                .profile_path(&codex, "src_sym")
                .unwrap()
                .join("config.toml");
            fs::remove_file(&src_cfg).unwrap();
            let secret_toml = tmp.path().join("ext.toml");
            fs::write(&secret_toml, "[mcp_servers.x]\ncommand = \"npx\"\n").unwrap();
            std::os::unix::fs::symlink(&secret_toml, &src_cfg).unwrap();
            assert!(sync_mcp_servers_with(
                &resolver,
                "codex",
                "dst_sym",
                "profile",
                Some("src_sym"),
                None
            )
            .is_err());
        }
    }
}
