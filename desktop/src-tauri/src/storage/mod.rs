//! Cache reporting, safe cache cleanup, and `.sandbox-bin` relocation.

pub mod backup;
pub mod migrate;

use crate::config::paths::{is_within_dir, same_path, PathResolver};
use crate::config::{load_settings_with, save_settings_with};
use crate::engines::get_engine;
use crate::error::{AppError, AppResult};
use crate::models::{CacheEntry, CacheReport, EngineInfo, ProfileCacheInfo};
use crate::platform::fs_link::{
    create_dir_link, is_link, link_kind_of, link_target_display, merge_tree, remove_link,
    wipe_path_safe,
};
use crate::profiles::list_profiles_with;
use std::fs;
use std::path::{Path, PathBuf};

const CACHE_DIR_NAMES: &[&str] = &[".sandbox-bin", ".tmp", "tmp"];

fn cleanable_cache_dirs(engine: &EngineInfo) -> Vec<&'static str> {
    let mut dirs = CACHE_DIR_NAMES.to_vec();
    if engine.key == "opencode" {
        dirs.push("cache");
    }
    dirs
}

/// Directory size without following junctions or symlinks (local disk usage only).
pub fn local_dir_size(path: &Path) -> u64 {
    if !path.exists() || is_link(path) {
        return 0;
    }
    if path.is_file() {
        return fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    }
    let mut total = 0u64;
    let Ok(rd) = fs::read_dir(path) else {
        return 0;
    };
    for ent in rd.flatten() {
        let p = ent.path();
        if is_link(&p) {
            continue;
        }
        if p.is_dir() {
            total = total.saturating_add(local_dir_size(&p));
        } else if let Ok(m) = ent.metadata() {
            total = total.saturating_add(m.len());
        }
    }
    total
}

fn profile_cache_entries(engine: &EngineInfo, profile_dir: &Path) -> (u64, Vec<CacheEntry>) {
    let mut entries = Vec::new();
    let mut local_total = 0u64;
    let cache_dirs = cleanable_cache_dirs(engine);

    let Ok(rd) = fs::read_dir(profile_dir) else {
        return (0, entries);
    };
    for ent in rd.flatten() {
        let p = ent.path();
        let name = ent.file_name().to_string_lossy().to_string();
        let linked = is_link(&p);
        let bytes = if linked { 0 } else { local_dir_size(&p) };
        local_total = local_total.saturating_add(bytes);

        let interesting = cache_dirs.contains(&name.as_str())
            || name == ".sandbox"
            || name.starts_with("logs_")
            || bytes >= 5 * 1024 * 1024;
        if interesting {
            entries.push(CacheEntry {
                name,
                path: p.display().to_string(),
                bytes,
                is_junction: linked,
                link_kind: link_kind_of(&p).map(str::to_string),
                target: link_target_display(&p),
            });
        }
    }
    entries.sort_by_key(|a| std::cmp::Reverse(a.bytes));
    (local_total, entries)
}

pub fn cache_report(engine_key: &str) -> AppResult<CacheReport> {
    cache_report_with(&PathResolver::system(), engine_key)
}

pub fn cache_report_with(resolver: &PathResolver, engine_key: &str) -> AppResult<CacheReport> {
    let engine = get_engine(engine_key)?;
    let root = resolver.profiles_root(&engine);
    let settings = load_settings_with(resolver, engine_key).unwrap_or_default();
    let mut profiles = Vec::new();
    let mut total = 0u64;

    if root.is_dir() {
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
        dirs.sort_by(|a, b| {
            let na = a
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let nb = b
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            na.cmp(&nb)
        });
        for d in dirs {
            let (local, entries) = profile_cache_entries(&engine, &d);
            total = total.saturating_add(local);
            profiles.push(ProfileCacheInfo {
                profile: d
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default(),
                profile_path: d.display().to_string(),
                local_bytes: local,
                entries,
            });
        }
    }

    Ok(CacheReport {
        engine: engine.key,
        profiles_root: root.display().to_string(),
        sandbox_cache_root: settings.sandbox_cache_root,
        total_local_bytes: total,
        profiles,
    })
}

/// Remove safe cache dirs (`.sandbox-bin`, `.tmp`, `tmp`, plus `cache` for OpenCode).
/// Never touches configs, credentials, `xdg-config/`, `data/`, `state/`, or sessions.
/// When `also_clear_relocated` is `true`, only deletes link targets verified to reside inside
/// the configured `sandboxCacheRoot`.
pub fn clean_profile_cache(
    engine_key: &str,
    name: &str,
    also_clear_relocated: bool,
) -> AppResult<serde_json::Value> {
    clean_profile_cache_with(
        &PathResolver::system(),
        engine_key,
        name,
        also_clear_relocated,
    )
}

pub fn clean_profile_cache_with(
    resolver: &PathResolver,
    engine_key: &str,
    name: &str,
    also_clear_relocated: bool,
) -> AppResult<serde_json::Value> {
    let engine = get_engine(engine_key)?;
    let profile = resolver.profile_path(&engine, name)?;
    if !profile.is_dir() {
        return Err(AppError::ProfileNotFound {
            name: name.to_string(),
            path: profile.display().to_string(),
        });
    }
    let settings = load_settings_with(resolver, engine_key).unwrap_or_default();
    let allowed_cache_root = settings
        .sandbox_cache_root
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);

    let mut removed = Vec::new();
    let mut freed = 0u64;
    let mut notes = Vec::new();

    for dir_name in cleanable_cache_dirs(&engine) {
        // Never remove or unlink a directory that holds sessions for this engine (e.g. Qwen `tmp/`)
        if engine.session_dirs.iter().any(|s| s == dir_name) {
            continue;
        }
        let p = profile.join(dir_name);
        let linked = is_link(&p);
        if !linked && !p.exists() {
            continue;
        }
        if linked {
            let target = link_target_display(&p);
            let mut cleared_target = false;
            if also_clear_relocated {
                if let (Some(ref t), Some(ref root)) = (&target, &allowed_cache_root) {
                    let tp = PathBuf::from(t);
                    // Strict containment guard: NEVER delete targets outside or equal to sandboxCacheRoot
                    if tp.is_dir()
                        && !is_link(&tp)
                        && is_within_dir(&tp, root)
                        && !same_path(&tp, root)
                    {
                        let b = local_dir_size(&tp);
                        if wipe_path_safe(&tp).is_ok() {
                            freed = freed.saturating_add(b);
                            removed.push(format!("{dir_name} (relocated target cleared)"));
                            cleared_target = true;
                        }
                    } else {
                        notes.push(format!(
                            "{dir_name}: skipped target outside sandboxCacheRoot"
                        ));
                    }
                } else {
                    notes.push(format!(
                        "{dir_name}: sandboxCacheRoot unset, target preserved"
                    ));
                }
            }
            let _ = remove_link(&p);
            if !cleared_target {
                removed.push(format!("{dir_name} (link removed, target kept)"));
            }
            notes.push(format!("{dir_name}: was link"));
            continue;
        }

        let b = local_dir_size(&p);
        match wipe_path_safe(&p) {
            Ok(()) => {
                freed = freed.saturating_add(b);
                removed.push((*dir_name).to_string());
            }
            Err(e) => notes.push(format!("{dir_name}: {e}")),
        }
    }

    Ok(serde_json::json!({
        "profile": name,
        "freedBytes": freed,
        "removed": removed,
        "notes": notes,
        "ok": true
    }))
}

pub fn clean_all_profile_caches(
    engine_key: &str,
    also_clear_relocated: bool,
) -> AppResult<serde_json::Value> {
    clean_all_profile_caches_with(&PathResolver::system(), engine_key, also_clear_relocated)
}

pub fn clean_all_profile_caches_with(
    resolver: &PathResolver,
    engine_key: &str,
    also_clear_relocated: bool,
) -> AppResult<serde_json::Value> {
    let list = list_profiles_with(resolver, engine_key)?;
    let mut results = Vec::new();
    let mut total_freed = 0u64;
    for p in list {
        match clean_profile_cache_with(resolver, engine_key, &p.name, also_clear_relocated) {
            Ok(v) => {
                if let Some(b) = v.get("freedBytes").and_then(|x| x.as_u64()) {
                    total_freed = total_freed.saturating_add(b);
                }
                results.push(v);
            }
            Err(e) => results.push(serde_json::json!({
                "profile": p.name,
                "ok": false,
                "error": e.to_string()
            })),
        }
    }
    Ok(serde_json::json!({
        "ok": true,
        "totalFreedBytes": total_freed,
        "results": results
    }))
}

/// Configure `.sandbox-bin` relocation root and optionally migrate existing profiles.
pub fn set_sandbox_cache_root(
    engine_key: &str,
    root: Option<String>,
    apply_to_existing: bool,
) -> AppResult<serde_json::Value> {
    set_sandbox_cache_root_with(&PathResolver::system(), engine_key, root, apply_to_existing)
}

pub fn set_sandbox_cache_root_with(
    resolver: &PathResolver,
    engine_key: &str,
    root: Option<String>,
    apply_to_existing: bool,
) -> AppResult<serde_json::Value> {
    let engine = get_engine(engine_key)?;
    let mut settings = load_settings_with(resolver, engine_key)?;
    let root_clean = root
        .as_ref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if let Some(ref r) = root_clean {
        let rp = PathBuf::from(r);
        fs::create_dir_all(&rp)
            .map_err(|e| AppError::Message(format!("Cannot create cache root: {e}")))?;
        settings.sandbox_cache_root = Some(rp.display().to_string());
    } else {
        settings.sandbox_cache_root = None;
    }
    save_settings_with(resolver, engine_key, settings.clone())?;

    let mut applied = Vec::new();
    if apply_to_existing {
        if let Some(ref r) = settings.sandbox_cache_root {
            let cache_root = PathBuf::from(r);
            for p in list_profiles_with(resolver, engine_key)? {
                match relocate_sandbox_bin(resolver, &engine, &p.name, &cache_root) {
                    Ok(msg) => applied.push(serde_json::json!({
                        "profile": p.name,
                        "ok": true,
                        "detail": msg
                    })),
                    Err(e) => applied.push(serde_json::json!({
                        "profile": p.name,
                        "ok": false,
                        "error": e.to_string()
                    })),
                }
            }
        } else {
            applied.push(serde_json::json!({
                "ok": true,
                "detail": "sandboxCacheRoot cleared; existing links left intact. Use Clean cache to remove .sandbox-bin links."
            }));
        }
    }

    Ok(serde_json::json!({
        "ok": true,
        "sandboxCacheRoot": settings.sandbox_cache_root,
        "applied": applied
    }))
}

pub fn relocate_sandbox_bin(
    resolver: &PathResolver,
    engine: &EngineInfo,
    name: &str,
    cache_root: &Path,
) -> AppResult<String> {
    let profile = resolver.profile_path(engine, name)?;
    let local = profile.join(".sandbox-bin");
    let target = cache_root.join(name).join(".sandbox-bin");
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }

    if is_link(&local) {
        remove_link(&local)?;
        fs::create_dir_all(&target)?;
        create_dir_link(&local, &target)?;
        return Ok(format!("repointed link -> {}", target.display()));
    }

    if local.exists() {
        if target.exists() || fs::rename(&local, &target).is_err() {
            let _ = merge_tree(&local, &target)?;
            wipe_path_safe(&local)?;
        }
        create_dir_link(&local, &target)?;
        return Ok(format!("moved + linked -> {}", target.display()));
    }

    fs::create_dir_all(&target)?;
    create_dir_link(&local, &target)?;
    Ok(format!("created link -> {}", target.display()))
}

pub fn apply_sandbox_cache_if_configured_with(
    resolver: &PathResolver,
    engine_key: &str,
    name: &str,
) -> AppResult<()> {
    let settings = load_settings_with(resolver, engine_key)?;
    if let Some(root) = settings.sandbox_cache_root {
        let engine = get_engine(engine_key)?;
        let _ = relocate_sandbox_bin(resolver, &engine, name, Path::new(&root))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::create_profile_with;
    use crate::test_support::TempDir;

    #[test]
    fn clean_profile_cache_never_deletes_target_outside_sandbox_cache_root() {
        let tmp = TempDir::new("cache-containment");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let engine = get_engine("codex").unwrap();

        create_profile_with(&resolver, "codex", "work", false, false).unwrap();
        let prof = resolver.profile_path(&engine, "work").unwrap();

        // Point `.sandbox-bin` to an unrelated directory outside any configured cache root
        let sensitive = tmp.path().join("unrelated_data");
        fs::create_dir_all(&sensitive).unwrap();
        let keep = sensitive.join("do_not_delete.txt");
        fs::write(&keep, "keep me").unwrap();
        create_dir_link(&prof.join(".sandbox-bin"), &sensitive).unwrap();

        // Even with also_clear_relocated = true, sensitive folder MUST survive
        clean_profile_cache_with(&resolver, "codex", "work", true).unwrap();
        assert!(!is_link(&prof.join(".sandbox-bin")));
        assert!(keep.is_file());
    }

    #[test]
    fn relocate_and_clean_relocated_cache_inside_sandbox_root() {
        let tmp = TempDir::new("cache-relocate");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let engine = get_engine("codex").unwrap();

        create_profile_with(&resolver, "codex", "dev", false, false).unwrap();
        let prof = resolver.profile_path(&engine, "dev").unwrap();
        fs::create_dir_all(prof.join(".sandbox-bin")).unwrap();
        fs::write(prof.join(".sandbox-bin/blob.bin"), vec![0u8; 4096]).unwrap();

        let cache_root = tmp.path().join("SandboxCache");
        set_sandbox_cache_root_with(
            &resolver,
            "codex",
            Some(cache_root.display().to_string()),
            true,
        )
        .unwrap();

        assert!(is_link(&prof.join(".sandbox-bin")));
        assert!(cache_root.join("dev/.sandbox-bin/blob.bin").is_file());

        let report = cache_report_with(&resolver, "codex").unwrap();
        assert_eq!(report.profiles.len(), 1);
        let entry = report.profiles[0]
            .entries
            .iter()
            .find(|e| e.name == ".sandbox-bin")
            .unwrap();
        assert!(entry.is_junction);
        assert!(entry.link_kind.is_some());

        let res = clean_profile_cache_with(&resolver, "codex", "dev", true).unwrap();
        assert!(res["freedBytes"].as_u64().unwrap() >= 4096);
        assert!(!cache_root.join("dev/.sandbox-bin").exists());
    }

    #[test]
    fn clean_profile_cache_preserves_qwen_tmp_session_dir() {
        let tmp = TempDir::new("qwen-cache-guard");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let engine = get_engine("qwen").unwrap();

        let shared_tmp = resolver.default_home(&engine).join("tmp");
        fs::create_dir_all(&shared_tmp).unwrap();
        let sess_file = shared_tmp.join("history.json");
        fs::write(&sess_file, "{\"ok\":true}\n").unwrap();

        create_profile_with(&resolver, "qwen", "coder", false, false).unwrap();
        crate::sessions::enable_shared_sessions_with(&resolver, "qwen", "coder").unwrap();
        let prof = resolver.profile_path(&engine, "coder").unwrap();
        assert!(is_link(&prof.join("tmp")));

        clean_profile_cache_with(&resolver, "qwen", "coder", false).unwrap();
        assert!(
            is_link(&prof.join("tmp")),
            "Qwen tmp/ is its session dir and must never be unlinked by cache cleanup"
        );
        assert!(sess_file.is_file());
    }

    #[test]
    fn clean_profile_cache_cleans_opencode_cache_without_touching_config_data_or_state() {
        let tmp = TempDir::new("opencode-cache-clean");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let engine = get_engine("opencode").unwrap();

        create_profile_with(&resolver, "opencode", "zen", false, false).unwrap();
        let prof = resolver.profile_path(&engine, "zen").unwrap();
        fs::create_dir_all(prof.join("xdg-config")).unwrap();
        fs::create_dir_all(prof.join("data/opencode")).unwrap();
        fs::create_dir_all(prof.join("state")).unwrap();
        fs::create_dir_all(prof.join("cache")).unwrap();

        fs::write(prof.join("xdg-config/custom.json"), "{}\n").unwrap();
        fs::write(prof.join("data/opencode/opencode.db"), b"sqlite-keep").unwrap();
        fs::write(prof.join("state/history.log"), "keep-state\n").unwrap();
        fs::write(prof.join("cache/blob.bin"), vec![1u8; 2048]).unwrap();

        let report = cache_report_with(&resolver, "opencode").unwrap();
        assert!(report.profiles[0]
            .entries
            .iter()
            .any(|e| e.name == "cache" && e.bytes >= 2048));

        let res = clean_profile_cache_with(&resolver, "opencode", "zen", false).unwrap();
        assert!(res["freedBytes"].as_u64().unwrap() >= 2048);
        assert!(!prof.join("cache").exists());
        // Config, xdg-config, data, and state MUST remain untouched!
        assert!(prof.join("opencode.json").is_file());
        assert!(prof.join("xdg-config/custom.json").is_file());
        assert!(prof.join("data/opencode/auth.json").is_file());
        assert!(prof.join("data/opencode/opencode.db").is_file());
        assert!(prof.join("state/history.log").is_file());
    }
}
