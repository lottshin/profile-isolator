//! Profile lifecycle management: listing, creation, default-home import (including OpenCode
//! Windows auth.json fallback), duplication, renaming, safe deletion, and sidebar ordering.

use super::files::{
    copy_file_atomic, copy_filtered_tree, copy_profile_files, duplicate_profile_files,
    ensure_profile_stubs,
};
use crate::config::paths::{
    ensure_root_gitignore, join_rel_path, safe_name, same_path, PathResolver,
};
use crate::engines::secrets::{sanitize_url_for_display, write_secret_text, write_text};
use crate::engines::{get_engine, is_secret_file, stub_primary, stub_secondary, summarize_profile};
use crate::error::{AppError, AppResult};
use crate::models::{EngineInfo, ProfileSummary};
use crate::platform::fs_link::{wipe_path_safe, write_file_atomic};
use crate::platform::process::{map_rename_error, release_profile_file_pressure};
use crate::sessions::{
    detect_session_mode, ensure_sessions_shared, resolve_session_policy, write_session_policy,
};
use crate::storage::apply_sandbox_cache_if_configured_with;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

fn order_file(root: &Path) -> PathBuf {
    root.join(".profile-order.json")
}

fn load_profile_order(root: &Path) -> Vec<String> {
    let p = order_file(root);
    if !p.is_file() {
        return Vec::new();
    }
    let Ok(raw) = fs::read_to_string(&p) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<String>>(&raw).unwrap_or_default()
}

pub fn set_profile_order(engine_key: &str, names: Vec<String>) -> AppResult<()> {
    set_profile_order_with(&PathResolver::system(), engine_key, names)
}

pub fn set_profile_order_with(
    resolver: &PathResolver,
    engine_key: &str,
    names: Vec<String>,
) -> AppResult<()> {
    let engine = get_engine(engine_key)?;
    let root = resolver.ensure_root(&engine)?;
    let _ = ensure_root_gitignore(&root);
    let mut cleaned = Vec::new();
    let mut seen = HashSet::new();
    for n in names {
        let Ok(s) = safe_name(&n) else { continue };
        if seen.insert(s.clone()) {
            cleaned.push(s);
        }
    }
    let text = serde_json::to_string_pretty(&cleaned)?;
    write_file_atomic(&order_file(&root), format!("{text}\n").as_bytes(), false)
}

fn sanitize_provider_for_display(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.contains("://") {
        return sanitize_url_for_display(trimmed);
    }
    let without_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    if !without_query.chars().any(char::is_whitespace) {
        if let Some((_, host)) = without_query.rsplit_once('@') {
            if !host.is_empty() {
                return host.to_string();
            }
        }
    }
    without_query.to_string()
}

pub(crate) fn profile_summary_with(
    resolver: &PathResolver,
    engine: &EngineInfo,
    dir: &Path,
) -> ProfileSummary {
    let primary = join_rel_path(dir, &engine.primary_file);
    let (cfg, has_auth) = summarize_profile(engine, dir);

    // Accurate full-path active check (avoids false positives on matching basename in different parent dir)
    let is_active = resolver
        .env_var(&engine.home_env)
        .map(|v| {
            let trimmed = v.trim();
            !trimmed.is_empty() && same_path(Path::new(trimmed), dir)
        })
        .unwrap_or(false);

    let (session_mode, project_view_cwd) = detect_session_mode(resolver, engine, dir);
    let sessions_shared = session_mode == "shared" || session_mode == "project-view";
    let sessions_share_target = if sessions_shared {
        resolver.shared_session_home(engine).display().to_string()
    } else {
        String::new()
    };

    let meta = super::meta::read_profile_meta(dir);

    ProfileSummary {
        name: dir
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default(),
        path: dir.display().to_string(),
        model: cfg.model,
        provider: sanitize_provider_for_display(&cfg.provider),
        provider_name: sanitize_provider_for_display(&cfg.provider_name),
        base_url: sanitize_url_for_display(&cfg.base_url),
        has_config: primary.is_file(),
        has_auth,
        has_catalog: cfg.has_catalog,
        is_active,
        sessions_shared,
        sessions_share_target,
        session_mode,
        project_view_cwd,
        note: meta.note,
        extra_env_count: meta.extra_env.len(),
    }
}

pub fn list_profiles(engine_key: &str) -> AppResult<Vec<ProfileSummary>> {
    list_profiles_with(&PathResolver::system(), engine_key)
}

pub fn list_profiles_with(
    resolver: &PathResolver,
    engine_key: &str,
) -> AppResult<Vec<ProfileSummary>> {
    let engine = get_engine(engine_key)?;
    let root = resolver.profiles_root(&engine);
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let _ = ensure_root_gitignore(&root);

    let mut dirs: Vec<PathBuf> = fs::read_dir(&root)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && !p
                    .file_name()
                    .map(|n| {
                        let s = n.to_string_lossy();
                        s.starts_with('.') || s.starts_with('_')
                    })
                    .unwrap_or(true)
        })
        .collect();

    let order = load_profile_order(&root);
    let mut exact_rank: HashMap<String, usize> = HashMap::new();
    let mut lower_rank: HashMap<String, usize> = HashMap::new();
    for (i, n) in order.iter().enumerate() {
        exact_rank.entry(n.clone()).or_insert(i);
        lower_rank.entry(n.to_ascii_lowercase()).or_insert(i);
    }

    dirs.sort_by(|a, b| {
        let na = a
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let nb = b
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let ra = exact_rank
            .get(&na)
            .or_else(|| lower_rank.get(&na.to_ascii_lowercase()))
            .copied()
            .unwrap_or(usize::MAX);
        let rb = exact_rank
            .get(&nb)
            .or_else(|| lower_rank.get(&nb.to_ascii_lowercase()))
            .copied()
            .unwrap_or(usize::MAX);
        ra.cmp(&rb)
            .then_with(|| na.to_ascii_lowercase().cmp(&nb.to_ascii_lowercase()))
            .then_with(|| na.cmp(&nb))
    });

    Ok(dirs
        .iter()
        .map(|d| profile_summary_with(resolver, &engine, d))
        .collect())
}

/// Import a user's default CLI configuration directory into a new profile folder.
fn import_from_default(resolver: &PathResolver, engine: &EngineInfo, dst: &Path) -> AppResult<()> {
    match engine.key.as_str() {
        "gemini" => {
            let src = resolver.default_home(engine);
            if !src.is_dir() {
                return Err(AppError::InvalidPath(format!(
                    "Source directory not found: {}",
                    src.display()
                )));
            }
            let dst_gemini = dst.join(".gemini");
            copy_filtered_tree(&src, &dst_gemini, &["tmp", "cache"])?;
            ensure_profile_stubs(engine, dst)?;
            Ok(())
        }
        "opencode" => {
            let cfg_src = resolver.default_home(engine);
            let data_src = resolver.opencode_default_data_dir();
            // Check `~/.local/share/opencode/auth.json` (or `$XDG_DATA_HOME/opencode/auth.json`)
            // first, then fall back to `~/.opencode/auth.json` (Windows / legacy location).
            let auth_src = resolver
                .opencode_default_auth_candidates()
                .into_iter()
                .find(|p| p.is_file());
            if !cfg_src.is_dir() && !data_src.is_dir() && auth_src.is_none() {
                return Err(AppError::InvalidPath(format!(
                    "Source directory not found: {}",
                    cfg_src.display()
                )));
            }
            fs::create_dir_all(dst)?;
            if cfg_src.is_dir() {
                copy_filtered_tree(
                    &cfg_src,
                    dst,
                    &["tmp", "cache", "node_modules", "data", "state"],
                )?;
                // Support OpenCode `opencode.jsonc` fallback if `opencode.json` was not present
                let json_dst = dst.join("opencode.json");
                let jsonc_src = cfg_src.join("opencode.jsonc");
                if !json_dst.is_file() && jsonc_src.is_file() {
                    copy_file_atomic(&jsonc_src, &json_dst, true)?;
                }
            }
            if let Some(auth_file) = auth_src {
                let auth_dst = join_rel_path(dst, &engine.secondary_file);
                copy_file_atomic(&auth_file, &auth_dst, true)?;
            }
            ensure_profile_stubs(engine, dst)?;
            Ok(())
        }
        "qwen" => {
            let src = resolver.default_home(engine);
            if !src.is_dir() {
                return Err(AppError::InvalidPath(format!(
                    "Source directory not found: {}",
                    src.display()
                )));
            }
            copy_filtered_tree(&src, dst, &["tmp", "daemon", "cache"])?;
            ensure_profile_stubs(engine, dst)?;
            Ok(())
        }
        _ => copy_profile_files(engine, &resolver.default_home(engine), dst, true),
    }
}

pub fn create_profile(
    engine_key: &str,
    name: &str,
    from_current: bool,
    force: bool,
) -> AppResult<String> {
    create_profile_with(
        &PathResolver::system(),
        engine_key,
        name,
        from_current,
        force,
    )
}

pub fn create_profile_with(
    resolver: &PathResolver,
    engine_key: &str,
    name: &str,
    from_current: bool,
    force: bool,
) -> AppResult<String> {
    let engine = get_engine(engine_key)?;
    let safe = safe_name(name)?;
    let root = resolver.ensure_root(&engine)?;
    let _ = ensure_root_gitignore(&root);
    let path = root.join(&safe);

    if path.exists() && !force {
        return Err(AppError::ProfileAlreadyExists(path.display().to_string()));
    }
    if path.exists() && force {
        wipe_path_safe(&path)?;
    }

    if from_current {
        import_from_default(resolver, &engine, &path)?;
    } else {
        fs::create_dir_all(&path)?;
        let prim_path = join_rel_path(&path, &engine.primary_file);
        let sec_path = join_rel_path(&path, &engine.secondary_file);
        if is_secret_file(&engine, "config") {
            write_secret_text(&prim_path, &stub_primary(&engine))?;
        } else {
            write_text(&prim_path, &stub_primary(&engine))?;
        }
        write_secret_text(&sec_path, &stub_secondary(&engine))?;
    }

    // New profiles default to strict session isolation; users opt into shared or project-view explicitly.
    write_session_policy(&path, "isolated")?;
    let _ = apply_sandbox_cache_if_configured_with(resolver, engine_key, &safe);
    Ok(path.display().to_string())
}

pub fn delete_profile(engine_key: &str, name: &str) -> AppResult<()> {
    delete_profile_with(&PathResolver::system(), engine_key, name)
}

pub fn delete_profile_with(resolver: &PathResolver, engine_key: &str, name: &str) -> AppResult<()> {
    let engine = get_engine(engine_key)?;
    let safe = safe_name(name)?;
    let path = resolver.profiles_root(&engine).join(&safe);
    if !path.is_dir() {
        return Err(AppError::ProfileNotFound {
            name: safe,
            path: path.display().to_string(),
        });
    }

    // Safely unlink all child links (sessions/, .gemini/tmp/, .sandbox-bin/) BEFORE removing the folder
    wipe_path_safe(&path)?;

    let root = resolver.profiles_root(&engine);
    let mut order = load_profile_order(&root);
    if !order.is_empty() {
        let before = order.len();
        order.retain(|n| n != &safe);
        if order.len() != before {
            let _ = set_profile_order_with(resolver, engine_key, order);
        }
    }
    Ok(())
}

fn unique_copy_name(root: &Path, base: &str) -> String {
    let candidate = format!("{base}-copy");
    if !root.join(&candidate).exists() {
        return candidate;
    }
    for i in 2..1000 {
        let c = format!("{base}-copy-{i}");
        if !root.join(&c).exists() {
            return c;
        }
    }
    format!("{base}-copy-{}", std::process::id())
}

pub fn copy_profile(
    engine_key: &str,
    source_name: &str,
    new_name: Option<String>,
) -> AppResult<String> {
    copy_profile_with(&PathResolver::system(), engine_key, source_name, new_name)
}

pub fn copy_profile_with(
    resolver: &PathResolver,
    engine_key: &str,
    source_name: &str,
    new_name: Option<String>,
) -> AppResult<String> {
    let engine = get_engine(engine_key)?;
    let src_safe = safe_name(source_name)?;
    let src = resolver.profile_path(&engine, &src_safe)?;
    if !src.is_dir() {
        return Err(AppError::ProfileNotFound {
            name: src_safe,
            path: src.display().to_string(),
        });
    }
    let root = resolver.ensure_root(&engine)?;
    let _ = ensure_root_gitignore(&root);

    let dest_safe = if let Some(n) = new_name {
        let s = safe_name(&n)?;
        if root.join(&s).exists() {
            return Err(AppError::ProfileAlreadyExists(s));
        }
        s
    } else {
        unique_copy_name(&root, &src_safe)
    };

    let dst = root.join(&dest_safe);
    let src_policy = resolve_session_policy(&engine, &src);
    // Config/auth only — never copies sessions/sqlite/sandbox
    duplicate_profile_files(&engine, &src, &dst)?;

    // Keep sidebar order in sync (insert copy right after source)
    let mut order = load_profile_order(&root);
    if order.is_empty() {
        order = fs::read_dir(&root)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter(|e| e.path().is_dir())
                    .filter_map(|e| e.file_name().into_string().ok())
                    .filter(|s| !s.starts_with('.') && !s.starts_with('_') && s != &dest_safe)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        order.sort_by_key(|a| a.to_ascii_lowercase());
    }
    order.retain(|n| n != &dest_safe);
    if let Some(pos) = order.iter().position(|n| n == &src_safe) {
        order.insert(pos + 1, dest_safe.clone());
    } else {
        order.push(dest_safe.clone());
    }
    let _ = set_profile_order_with(resolver, engine_key, order);

    // Preserve source profile's explicit session policy without unexpectedly linking isolated copies
    write_session_policy(&dst, &src_policy)?;
    super::meta::copy_profile_meta(&src, &dst)?;
    if src_policy == "shared"
        && (!engine.session_dirs.is_empty() || !engine.session_files.is_empty())
    {
        let _ = ensure_sessions_shared(resolver, &engine, &dst);
    }
    let _ = apply_sandbox_cache_if_configured_with(resolver, engine_key, &dest_safe);

    Ok(dest_safe)
}

/// Rename a profile folder while handling case-only renames (two-step temp hop with rollback),
/// transient locks (200ms retry), actionable process holder diagnostics, and order sync.
pub fn rename_profile(engine_key: &str, old_name: &str, new_name: &str) -> AppResult<String> {
    rename_profile_with(&PathResolver::system(), engine_key, old_name, new_name)
}

pub fn rename_profile_with(
    resolver: &PathResolver,
    engine_key: &str,
    old_name: &str,
    new_name: &str,
) -> AppResult<String> {
    let engine = get_engine(engine_key)?;
    let old_safe = safe_name(old_name)?;
    let new_safe = safe_name(new_name)?;

    if old_safe == new_safe {
        return Ok(resolver
            .profile_path(&engine, &old_safe)?
            .display()
            .to_string());
    }

    let root = resolver.profiles_root(&engine);
    let from = root.join(&old_safe);
    let to = root.join(&new_safe);
    if !from.is_dir() {
        return Err(AppError::ProfileNotFound {
            name: old_safe,
            path: from.display().to_string(),
        });
    }

    let is_case_only = old_safe.eq_ignore_ascii_case(&new_safe);
    if to.exists() {
        let same_target = dunce::canonicalize(&from)
            .ok()
            .zip(dunce::canonicalize(&to).ok())
            .map(|(a, b)| a == b)
            .unwrap_or(false);
        if !same_target {
            return Err(AppError::ProfileAlreadyExists(new_safe));
        }
    }

    release_profile_file_pressure(&from);

    let do_rename = |src: &Path, dst: &Path| -> AppResult<()> {
        fs::rename(src, dst).map_err(|e| AppError::RenameFailed(map_rename_error(e, src)))
    };

    let do_rename_with_retry = |src: &Path, dst: &Path| -> AppResult<()> {
        match do_rename(src, dst) {
            Ok(()) => Ok(()),
            Err(first_err) => {
                // Brief retry for transient antivirus/indexer or sidecar locks
                std::thread::sleep(std::time::Duration::from_millis(200));
                release_profile_file_pressure(src);
                do_rename(src, dst).map_err(|_| first_err)
            }
        }
    };

    // Case-only rename on Windows and case-insensitive macOS APFS requires a two-step temp hop
    if is_case_only {
        let tmp = root.join(format!(".__rename_{}_{}", std::process::id(), old_safe));
        do_rename_with_retry(&from, &tmp)?;
        if let Err(e) = do_rename(&tmp, &to) {
            let _ = fs::rename(&tmp, &from);
            return Err(e);
        }
    } else {
        do_rename_with_retry(&from, &to)?;
    }

    // Keep sidebar order in sync
    let mut order = load_profile_order(&root);
    if !order.is_empty() {
        for n in order.iter_mut() {
            if n == &old_safe {
                *n = new_safe.clone();
            }
        }
        let _ = set_profile_order_with(resolver, engine_key, order);
    }

    Ok(to.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::doctor_report_with;
    use crate::profiles::save_profile_file_with;
    use crate::test_support::TempDir;

    #[test]
    fn profile_summary_and_doctor_sanitize_embedded_url_credentials_and_query() {
        let tmp = TempDir::new("summary-sanitize");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        create_profile_with(&resolver, "claude", "relay", false, false).unwrap();
        save_profile_file_with(
            &resolver,
            "claude",
            "relay",
            "config",
            r#"{"env":{"ANTHROPIC_BASE_URL":"https://alice:hunter2@proxy.example.com/v1?api_key=leak#frag"}}"#,
        )
        .unwrap();

        let list = list_profiles_with(&resolver, "claude").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].base_url, "https://***:***@proxy.example.com/v1");
        assert_eq!(list[0].provider, "proxy.example.com");
        assert_eq!(list[0].provider_name, "proxy.example.com");

        // Internal summarize_profile stays intact so network validation still sees raw URL
        let claude = get_engine("claude").unwrap();
        let raw = summarize_profile(&claude, &resolver.profile_path(&claude, "relay").unwrap()).0;
        assert!(raw.base_url.contains("alice:hunter2@"));

        // Doctor report does not leak password or query string
        let report = doctor_report_with(&resolver, "claude", Some("relay".into())).unwrap();
        assert!(!report.contains("hunter2"));
        assert!(!report.contains("leak"));

        assert_eq!(sanitize_provider_for_display("My Proxy"), "My Proxy");
        assert_eq!(
            sanitize_provider_for_display("tok@proxy.example.com?k=1"),
            "proxy.example.com"
        );
    }

    #[cfg(unix)]
    #[test]
    fn copy_profile_preserves_0600_for_codex_mcp_config() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = TempDir::new("copy-codex-mcp");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let codex = get_engine("codex").unwrap();
        create_profile_with(&resolver, "codex", "src", false, false).unwrap();
        save_profile_file_with(
            &resolver,
            "codex",
            "src",
            "config",
            "model = \"gpt-5.4\"\n\n[mcp_servers.gh]\ncommand = \"npx\"\n",
        )
        .unwrap();

        let dst_name = copy_profile_with(&resolver, "codex", "src", Some("dst".into())).unwrap();
        let dst_cfg = resolver
            .profile_path(&codex, &dst_name)
            .unwrap()
            .join("config.toml");
        let mode = fs::metadata(&dst_cfg).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}
