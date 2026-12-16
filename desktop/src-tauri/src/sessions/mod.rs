//! Session sharing across profiles (cross-platform dir links + append-only index linking).

pub mod project_view;
pub mod sqlite_guard;

use crate::config::paths::{join_rel_path, same_path, shared_session_dir, PathResolver};
use crate::engines::get_engine;
use crate::engines::secrets::write_text;
use crate::error::{AppError, AppResult};
use crate::models::{EngineInfo, ProfileSummary};
use crate::platform::fs_link::{
    create_dir_link, create_dir_links_batch, hard_link_count, is_link, link_shared_index_file,
    merge_tree, remove_link, write_file_atomic,
};
use crate::profiles::lifecycle::profile_summary_with;
use crate::profiles::list_profiles_with;
use project_view::apply_project_session_view;
use sqlite_guard::is_forbidden_shared_file;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub const PROFILE_META_FILE: &str = ".profile-meta.json";

/// Read the raw explicit `sessionPolicy` from `<profile>/.profile-meta.json`, if valid.
pub fn read_explicit_session_policy(profile_dir: &Path) -> Option<String> {
    let path = profile_dir.join(PROFILE_META_FILE);
    let raw = fs::read_to_string(&path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let policy = val.get("sessionPolicy")?.as_str()?.trim();
    if matches!(policy, "isolated" | "project-view" | "shared") {
        Some(policy.to_string())
    } else {
        None
    }
}

/// Persist `sessionPolicy` atomically into `<profile>/.profile-meta.json`.
pub fn write_session_policy(profile_dir: &Path, policy: &str) -> AppResult<()> {
    let path = profile_dir.join(PROFILE_META_FILE);
    let mut obj = if path.is_file() {
        fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default()
    } else {
        serde_json::Map::new()
    };
    obj.insert(
        "sessionPolicy".to_string(),
        serde_json::Value::String(policy.to_string()),
    );
    let raw = serde_json::to_string_pretty(&serde_json::Value::Object(obj))?;
    write_file_atomic(&path, format!("{raw}\n").as_bytes(), false)
}

fn read_project_view_cwd(profile_dir: &Path) -> Option<String> {
    let marker = profile_dir.join(".session-view.json");
    let raw = fs::read_to_string(&marker).ok()?;
    let v: serde_json::Value = serde_json::from_str(&raw).ok()?;
    if v.get("mode").and_then(|m| m.as_str()) != Some("project-view") {
        return None;
    }
    v.get("cwd")
        .and_then(|c| c.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Resolve the effective `sessionPolicy` (`"isolated"` | `"project-view"` | `"shared"`) for `profile_dir`.
///
/// 1. If `engine.session_dirs` is empty (e.g. OpenCode SQLite), ALWAYS returns `"isolated"`.
/// 2. If `<profile>/.profile-meta.json` contains a valid `sessionPolicy`, returns it
///    (coercing `"project-view"` to `"shared"` for non-Codex engines).
/// 3. Otherwise infers from legacy disk layout for backward compatibility:
///    `.session-view.json` -> `"project-view"`, any `session_dir` symlink/junction -> `"shared"`,
///    else `"isolated"`.
pub fn resolve_session_policy(engine: &EngineInfo, profile_dir: &Path) -> String {
    if engine.session_dirs.is_empty() {
        return "isolated".to_string();
    }
    if let Some(explicit) = read_explicit_session_policy(profile_dir) {
        if explicit == "project-view" && !engine.supports_project_view {
            return "shared".to_string();
        }
        return explicit;
    }

    if engine.supports_project_view && profile_dir.join(".session-view.json").is_file() {
        return "project-view".to_string();
    }
    for dirname in &engine.session_dirs {
        let link = join_rel_path(profile_dir, dirname);
        if is_link(&link) {
            return "shared".to_string();
        }
    }
    "isolated".to_string()
}

/// Detect the effective session mode of a profile:
/// - `("project-view", Option<cwd>)` when policy is Codex per-project view
/// - `("shared", None)` when policy is shared (or legacy profile dir IS the shared home)
/// - `("isolated", None)` otherwise
pub fn detect_session_mode(
    resolver: &PathResolver,
    engine: &EngineInfo,
    profile_dir: &Path,
) -> (String, Option<String>) {
    if engine.session_dirs.is_empty() {
        return ("isolated".into(), None);
    }
    let policy = resolve_session_policy(engine, profile_dir);
    match policy.as_str() {
        "project-view" => ("project-view".into(), read_project_view_cwd(profile_dir)),
        "shared" => ("shared".into(), None),
        _ => {
            if read_explicit_session_policy(profile_dir).is_none()
                && same_path(profile_dir, &resolver.shared_session_home(engine))
            {
                ("shared".into(), None)
            } else {
                ("isolated".into(), None)
            }
        }
    }
}

/// Strictly verify that `profile_dir`'s primary session dir links to `shared_session_home`.
pub fn is_sessions_shared(
    resolver: &PathResolver,
    engine: &EngineInfo,
    profile_dir: &Path,
) -> bool {
    let Some(primary) = engine.session_dirs.first() else {
        return false;
    };
    let shared = resolver.shared_session_home(engine);
    if same_path(profile_dir, &shared) {
        return true;
    }
    let link = join_rel_path(profile_dir, primary);
    if !link.exists() || !is_link(&link) {
        return false;
    }
    match dunce::canonicalize(&link) {
        Ok(target) => same_path(&target, &shared_session_dir(engine, &shared, primary)),
        Err(_) => false,
    }
}

/// Remove symlinked or hardlinked (`nlink > 1`) files inside a local view directory
/// without touching shared targets, leaving private (`nlink == 1`) files intact.
fn detach_shared_entries_in_dir(dir: &Path) {
    if !dir.is_dir() || is_link(dir) {
        return;
    }
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for entry in WalkDir::new(dir)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let p = entry.path();
        if p == dir {
            continue;
        }
        if is_link(p) {
            let _ = remove_link(p);
        } else if p.is_file() {
            if hard_link_count(p).is_some_and(|n| n > 1) {
                let _ = fs::remove_file(p);
            }
        } else if p.is_dir() {
            subdirs.push(p.to_path_buf());
        }
    }
    // Remove now-empty date/nested subdirectories bottom-up
    subdirs.sort_by_key(|b| std::cmp::Reverse(b.components().count()));
    for sub in subdirs {
        let _ = fs::remove_dir(&sub);
    }
}

/// Set a profile's explicit session policy (`"isolated"` | `"shared"` | `"project-view"`).
pub fn set_session_policy(engine_key: &str, name: &str, policy: &str) -> AppResult<ProfileSummary> {
    set_session_policy_with(&PathResolver::system(), engine_key, name, policy)
}

pub fn set_session_policy_with(
    resolver: &PathResolver,
    engine_key: &str,
    name: &str,
    policy: &str,
) -> AppResult<ProfileSummary> {
    let engine = get_engine(engine_key)?;
    let profile = resolver.profile_path(&engine, name)?;
    if !profile.is_dir() {
        return Err(AppError::ProfileNotFound {
            name: name.to_string(),
            path: profile.display().to_string(),
        });
    }

    let normalized = policy.trim();
    if !matches!(normalized, "isolated" | "shared" | "project-view") {
        return Err(AppError::InvalidSettings(format!(
            "Invalid session policy '{normalized}'. Expected 'isolated', 'shared', or 'project-view'."
        )));
    }

    if engine.session_dirs.is_empty() && normalized != "isolated" {
        return Err(AppError::InvalidSettings(format!(
            "{} stores sessions in a per-profile SQLite database and only supports 'isolated' policy.",
            engine.label
        )));
    }

    if normalized == "project-view" && !engine.supports_project_view {
        return Err(AppError::InvalidSettings(format!(
            "'project-view' session policy is only supported for Codex (not {}).",
            engine.label
        )));
    }

    let marker = profile.join(".session-view.json");

    match normalized {
        "isolated" => {
            let had_project_view = marker.is_file();
            write_session_policy(&profile, "isolated")?;
            if had_project_view {
                let _ = fs::remove_file(&marker);
            }

            // Detach any symlinked/junctioned session_dirs into empty private local dirs
            // (never touching shared target data!)
            for dirname in &engine.session_dirs {
                let local = join_rel_path(&profile, dirname);
                if is_link(&local) {
                    remove_link(&local)?;
                    fs::create_dir_all(&local)?;
                } else if had_project_view && local.is_dir() {
                    detach_shared_entries_in_dir(&local);
                }
            }

            // Detach any symlinked or hardlinked session_files into empty private local files
            for fname in &engine.session_files {
                let local = join_rel_path(&profile, fname);
                if is_link(&local) {
                    remove_link(&local)?;
                    write_file_atomic(&local, b"", false)?;
                } else if local.is_file() && hard_link_count(&local).is_some_and(|n| n > 1) {
                    fs::remove_file(&local)?;
                    write_file_atomic(&local, b"", false)?;
                } else if had_project_view && fname == "session_index.jsonl" && local.is_file() {
                    write_file_atomic(&local, b"", false)?;
                }
            }

            // Legacy repair: if an older version linked `.codex-global-state.json`, detach it
            if engine.key == "codex" {
                let legacy_state = profile.join(".codex-global-state.json");
                if is_link(&legacy_state) {
                    let _ = remove_link(&legacy_state);
                } else if legacy_state.is_file()
                    && hard_link_count(&legacy_state).is_some_and(|n| n > 1)
                {
                    if let Ok(bytes) = fs::read(&legacy_state) {
                        let _ = fs::remove_file(&legacy_state);
                        let _ = write_file_atomic(&legacy_state, &bytes, false);
                    } else {
                        let _ = fs::remove_file(&legacy_state);
                    }
                }
            }
        }
        "shared" => {
            write_session_policy(&profile, "shared")?;
            if marker.is_file() {
                let _ = fs::remove_file(&marker);
            }
            ensure_sessions_shared(resolver, &engine, &profile)?;
        }
        "project-view" => {
            let saved_cwd = read_project_view_cwd(&profile);
            write_session_policy(&profile, "project-view")?;
            if let Some(cwd) = saved_cwd {
                if Path::new(&cwd).is_dir() {
                    let _ = apply_project_session_view(resolver, &engine, &profile, &cwd)?;
                }
            }
        }
        _ => unreachable!(),
    }

    Ok(profile_summary_with(resolver, &engine, &profile))
}

/// Ensure a profile has its session directories linked and index files wired to the shared home.
pub fn ensure_sessions_shared(
    resolver: &PathResolver,
    engine: &EngineInfo,
    profile: &Path,
) -> AppResult<()> {
    if engine.session_dirs.is_empty() && engine.session_files.is_empty() {
        return Ok(());
    }
    let shared = resolver.shared_session_home(engine);
    if same_path(profile, &shared) {
        return Ok(());
    }
    fs::create_dir_all(&shared)?;

    let mut need_links: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut needs_full_merge = false;

    for dirname in &engine.session_dirs {
        let local = join_rel_path(profile, dirname);
        let target = shared_session_dir(engine, &shared, dirname);
        let _ = fs::create_dir_all(&target);
        if is_link(&local) {
            continue;
        }
        if local.exists() {
            if local.is_dir() {
                let empty = fs::read_dir(&local)
                    .map(|mut d| d.next().is_none())
                    .unwrap_or(false);
                if empty {
                    let _ = fs::remove_dir(&local);
                } else {
                    needs_full_merge = true;
                    break;
                }
            } else {
                let _ = fs::remove_file(&local);
            }
        }
        need_links.push((local, target));
    }

    if needs_full_merge {
        if let Some(name) = profile.file_name().and_then(|s| s.to_str()) {
            let _ = enable_shared_sessions_inner(resolver, engine, profile, name, false)?;
            return Ok(());
        }
    }

    if !need_links.is_empty() {
        create_dir_links_batch(&need_links)?;
    }

    // Clear stale project-view marker when reverting to full-share mode
    let marker = profile.join(".session-view.json");
    if marker.is_file() {
        let _ = fs::remove_file(&marker);
    }

    link_session_index_files(engine, profile, &shared)?;
    Ok(())
}

/// Link append-only index files declared by `engine.session_files` from `shared` into `profile`.
/// Strictly refuses to link any SQLite runtime DB (`state_5.sqlite`, `opencode.db`, `-wal`, `-shm`, `-journal`).
pub fn link_session_index_files(
    engine: &EngineInfo,
    profile: &Path,
    shared: &Path,
) -> AppResult<()> {
    for fname in &engine.session_files {
        // Unbypassable hard guard: NEVER share per-profile SQLite runtime databases
        if is_forbidden_shared_file(fname) {
            continue;
        }
        let local = join_rel_path(profile, fname);
        let target = join_rel_path(shared, fname);

        if is_link(&local) {
            continue;
        }

        if !target.exists() {
            if local.is_file() && fname.ends_with(".jsonl") {
                if let Some(parent) = target.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::copy(&local, &target);
            }
            continue;
        }

        if local.exists() {
            let local_sz = fs::metadata(&local).map(|m| m.len()).unwrap_or(0);
            let shared_sz = fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
            let should_replace = local_sz < shared_sz
                || (fname.ends_with(".jsonl") && local_sz < 1024 && shared_sz > local_sz);
            if should_replace {
                let _ = fs::remove_file(&local);
            } else {
                continue;
            }
        }

        link_shared_index_file(&target, &local)?;
    }
    Ok(())
}

fn merge_jsonl(src: &Path, dst: &Path) -> AppResult<()> {
    if !src.is_file() {
        return Ok(());
    }
    let mut seen = HashSet::new();
    let mut lines_out = Vec::new();
    if dst.is_file() {
        for line in fs::read_to_string(dst).unwrap_or_default().lines() {
            if line.trim().is_empty() {
                continue;
            }
            lines_out.push(line.to_string());
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
                if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                    seen.insert(id.to_string());
                    continue;
                }
            }
            seen.insert(line.to_string());
        }
    }
    for line in fs::read_to_string(src)?.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let key = if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
            v.get("id")
                .and_then(|x| x.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| line.to_string())
        } else {
            line.to_string()
        };
        if seen.insert(key) {
            lines_out.push(line.to_string());
        }
    }
    if !lines_out.is_empty() {
        write_text(dst, &(lines_out.join("\n") + "\n"))?;
    }
    Ok(())
}

fn link_or_copy_file(link: &Path, target: &Path, merge_json: bool) -> AppResult<String> {
    if let Some(fname) = link.file_name().and_then(|n| n.to_str()) {
        if is_forbidden_shared_file(fname) {
            return Ok("skipped-protected-db".into());
        }
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    if is_link(link) {
        remove_link(link)?;
    } else if link.exists() {
        if merge_json && link.is_file() && target.exists() {
            merge_jsonl(link, target)?;
        } else if link.is_file() && !target.exists() {
            fs::copy(link, target)?;
        }
        fs::remove_file(link).map_err(|e| {
            AppError::Message(format!(
                "Cannot replace {} (in use?). Close CLI windows. ({e})",
                link.file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default()
            ))
        })?;
    }
    if !target.exists() {
        if merge_json {
            write_text(target, "")?;
        } else {
            return Ok("skipped-missing-shared".into());
        }
    }
    let mode = link_shared_index_file(target, link)?;
    Ok(mode.to_string())
}

pub fn enable_shared_sessions(engine_key: &str, name: &str) -> AppResult<serde_json::Value> {
    enable_shared_sessions_with(&PathResolver::system(), engine_key, name)
}

pub fn enable_shared_sessions_with(
    resolver: &PathResolver,
    engine_key: &str,
    name: &str,
) -> AppResult<serde_json::Value> {
    let engine = get_engine(engine_key)?;
    let profile = resolver.profile_path(&engine, name)?;
    if !profile.is_dir() {
        return Err(AppError::ProfileNotFound {
            name: name.to_string(),
            path: profile.display().to_string(),
        });
    }
    enable_shared_sessions_inner(resolver, &engine, &profile, name, true)
}

fn enable_shared_sessions_inner(
    resolver: &PathResolver,
    engine: &EngineInfo,
    profile: &Path,
    name: &str,
    persist_policy: bool,
) -> AppResult<serde_json::Value> {
    let shared = resolver.shared_session_home(engine);
    if engine.session_dirs.is_empty() && engine.session_files.is_empty() {
        return Ok(serde_json::json!({
            "profile": name,
            "status": "isolated-only",
            "shared": shared.display().to_string(),
            "dirs": {},
            "files": {},
            "ok": true,
            "note": format!("{} stores sessions in a per-profile SQLite database and keeps sessions isolated.", engine.label)
        }));
    }
    if same_path(profile, &shared) {
        return Ok(serde_json::json!({
            "profile": name,
            "status": "already-shared-home",
            "shared": shared.display().to_string(),
            "ok": true
        }));
    }
    fs::create_dir_all(&shared)?;

    if persist_policy {
        write_session_policy(profile, "shared")?;
    }

    let mut dirs = serde_json::Map::new();
    for dirname in &engine.session_dirs {
        let local = join_rel_path(profile, dirname);
        let target = shared_session_dir(engine, &shared, dirname);
        fs::create_dir_all(&target)?;
        if is_link(&local) {
            remove_link(&local)?;
            dirs.insert(dirname.clone(), serde_json::json!("relinked"));
        } else if local.exists() {
            if local.is_dir() {
                let n = merge_tree(&local, &target)?;
                fs::remove_dir_all(&local)?;
                dirs.insert(
                    dirname.clone(),
                    serde_json::json!(format!("merged-{n}-files")),
                );
            } else {
                fs::remove_file(&local)?;
                dirs.insert(dirname.clone(), serde_json::json!("removed-non-dir"));
            }
        } else {
            dirs.insert(dirname.clone(), serde_json::json!("created"));
        }
        create_dir_link(&local, &target)?;
    }

    // Remove stale project-view marker now that profile is in full-share mode
    let marker = profile.join(".session-view.json");
    if marker.is_file() {
        let _ = fs::remove_file(&marker);
    }

    let mut files = serde_json::Map::new();
    for fname in &engine.session_files {
        if is_forbidden_shared_file(fname) {
            continue;
        }
        let local = join_rel_path(profile, fname);
        let target = join_rel_path(&shared, fname);
        let res = if fname.ends_with(".jsonl") {
            link_or_copy_file(&local, &target, true)
        } else {
            if local.is_file() && !target.exists() {
                let _ = fs::copy(&local, &target);
            }
            link_or_copy_file(&local, &target, false)
        };
        match res {
            Ok(mode) => {
                files.insert(fname.clone(), serde_json::json!(mode));
            }
            Err(e) => {
                files.insert(fname.clone(), serde_json::json!(format!("error: {e}")));
            }
        }
    }

    let ok = is_sessions_shared(resolver, engine, profile);
    Ok(serde_json::json!({
        "profile": name,
        "shared": shared.display().to_string(),
        "dirs": dirs,
        "files": files,
        "ok": ok
    }))
}

pub fn enable_shared_sessions_all(engine_key: &str) -> AppResult<Vec<serde_json::Value>> {
    enable_shared_sessions_all_with(&PathResolver::system(), engine_key)
}

pub fn enable_shared_sessions_all_with(
    resolver: &PathResolver,
    engine_key: &str,
) -> AppResult<Vec<serde_json::Value>> {
    let mut out = Vec::new();
    for p in list_profiles_with(resolver, engine_key)? {
        match enable_shared_sessions_with(resolver, engine_key, &p.name) {
            Ok(v) => out.push(v),
            Err(e) => out.push(serde_json::json!({
                "profile": p.name,
                "ok": false,
                "error": e.to_string()
            })),
        }
    }
    Ok(out)
}

pub fn session_share_status(engine_key: &str, name: Option<String>) -> AppResult<String> {
    session_share_status_with(&PathResolver::system(), engine_key, name)
}

pub fn session_share_status_with(
    resolver: &PathResolver,
    engine_key: &str,
    name: Option<String>,
) -> AppResult<String> {
    let engine = get_engine(engine_key)?;
    let shared = resolver.shared_session_home(&engine);
    let mut lines = if let Some(primary) = engine.session_dirs.first() {
        let sess = shared_session_dir(&engine, &shared, primary);
        vec![
            format!("Shared session home : {}", shared.display()),
            format!(
                "{primary} dir       : {} ({})",
                sess.display(),
                if sess.exists() { "exists" } else { "missing" }
            ),
            String::new(),
            format!(
                "Tip: `{}` filters by project folder (cwd).",
                engine.resume_cmd
            ),
            format!(
                "     Same Working directory, or `{}`.",
                engine.resume_all_cmd
            ),
            String::new(),
        ]
    } else {
        vec![
            format!(
                "{} stores sessions in a per-profile SQLite database (never shared across profiles).",
                engine.label
            ),
            String::new(),
            format!(
                "Tip: `{}` resumes the latest session; `{}` lists sessions.",
                engine.resume_cmd, engine.resume_all_cmd
            ),
            String::new(),
        ]
    };
    let profiles = if let Some(n) = name {
        list_profiles_with(resolver, engine_key)?
            .into_iter()
            .filter(|p| p.name == n)
            .collect::<Vec<_>>()
    } else {
        list_profiles_with(resolver, engine_key)?
    };
    for p in profiles {
        let label = match p.session_mode.as_str() {
            "project-view" => "PROJECT-VIEW",
            "shared" => "SHARED",
            _ => "ISOLATED",
        };
        lines.push(format!("{}: {label}", p.name));
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::create_profile_with;
    use crate::test_support::TempDir;

    #[test]
    fn enable_shared_sessions_links_dirs_and_never_shares_sqlite_or_global_state() {
        let tmp = TempDir::new("share-sessions");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let engine = get_engine("codex").unwrap();

        let shared = resolver.default_home(&engine);
        fs::create_dir_all(shared.join("sessions")).unwrap();
        fs::write(shared.join("state_5.sqlite"), b"shared-db").unwrap();
        fs::write(shared.join("session_index.jsonl"), "{\"id\":\"1\"}\n").unwrap();
        fs::write(shared.join(".codex-global-state.json"), "{\"theme\":1}\n").unwrap();

        create_profile_with(&resolver, "codex", "work", false, false).unwrap();
        let prof = resolver.profile_path(&engine, "work").unwrap();

        // Fresh profile starts strictly isolated
        assert_eq!(resolve_session_policy(&engine, &prof), "isolated");
        assert!(!is_sessions_shared(&resolver, &engine, &prof));

        // Explicitly enable shared sessions -> links dirs & index, writes .profile-meta.json
        enable_shared_sessions_with(&resolver, "codex", "work").unwrap();
        assert_eq!(resolve_session_policy(&engine, &prof), "shared");
        assert_eq!(
            read_explicit_session_policy(&prof).as_deref(),
            Some("shared")
        );
        assert!(is_sessions_shared(&resolver, &engine, &prof));
        assert!(is_link(&prof.join("sessions")));
        assert!(is_link(&prof.join("archived_sessions")));
        assert!(prof.join("session_index.jsonl").is_file());
        // CRITICAL: state_5.sqlite AND .codex-global-state.json MUST NEVER be linked or copied!
        assert!(!prof.join("state_5.sqlite").exists());
        assert!(!prof.join(".codex-global-state.json").exists());
    }

    #[test]
    fn set_session_policy_switches_cleanly_and_detaches_without_touching_shared_targets() {
        let tmp = TempDir::new("session-policy");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let engine = get_engine("codex").unwrap();

        let shared = resolver.default_home(&engine);
        fs::create_dir_all(shared.join("sessions")).unwrap();
        let shared_rollout = shared.join("sessions/keep.jsonl");
        fs::write(&shared_rollout, "{\"shared\":true}\n").unwrap();
        let shared_index = shared.join("session_index.jsonl");
        fs::write(&shared_index, "{\"id\":\"s1\"}\n").unwrap();

        create_profile_with(&resolver, "codex", "alpha", false, false).unwrap();
        let prof = resolver.profile_path(&engine, "alpha").unwrap();

        // Switch isolated -> shared
        let s_shared = set_session_policy_with(&resolver, "codex", "alpha", "shared").unwrap();
        assert_eq!(s_shared.session_mode, "shared");
        assert!(s_shared.sessions_shared);
        assert!(is_link(&prof.join("sessions")));

        // Switch shared -> isolated: detaches dirs & index files without touching shared targets
        let s_iso = set_session_policy_with(&resolver, "codex", "alpha", "isolated").unwrap();
        assert_eq!(s_iso.session_mode, "isolated");
        assert!(!s_iso.sessions_shared);
        assert!(!is_link(&prof.join("sessions")));
        assert!(prof.join("sessions").is_dir());
        assert!(!is_link(&prof.join("session_index.jsonl")));
        assert_eq!(hard_link_count(&prof.join("session_index.jsonl")), Some(1));
        assert_eq!(
            fs::read_to_string(&shared_rollout).unwrap(),
            "{\"shared\":true}\n"
        );
        assert_eq!(
            fs::read_to_string(&shared_index).unwrap(),
            "{\"id\":\"s1\"}\n"
        );

        // Switch isolated -> project-view (Codex supports it)
        let s_pv = set_session_policy_with(&resolver, "codex", "alpha", "project-view").unwrap();
        assert_eq!(s_pv.session_mode, "project-view");
        assert!(s_pv.sessions_shared);
        assert_eq!(
            read_explicit_session_policy(&prof).as_deref(),
            Some("project-view")
        );

        // Non-Codex engines must reject project-view
        create_profile_with(&resolver, "claude", "team", false, false).unwrap();
        assert!(set_session_policy_with(&resolver, "claude", "team", "project-view").is_err());

        // OpenCode must reject non-isolated policies
        create_profile_with(&resolver, "opencode", "zen", false, false).unwrap();
        assert!(set_session_policy_with(&resolver, "opencode", "zen", "shared").is_err());
        assert!(set_session_policy_with(&resolver, "opencode", "zen", "project-view").is_err());
        let s_oc = set_session_policy_with(&resolver, "opencode", "zen", "isolated").unwrap();
        assert_eq!(s_oc.session_mode, "isolated");
    }

    #[test]
    fn resolve_session_policy_infers_legacy_layout_and_coerces_non_codex() {
        let tmp = TempDir::new("legacy-policy");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let codex = get_engine("codex").unwrap();
        let claude = get_engine("claude").unwrap();

        // Legacy profile without .profile-meta.json, no links -> isolated
        let p_plain = tmp.path().join("plain");
        fs::create_dir_all(&p_plain).unwrap();
        assert_eq!(resolve_session_policy(&codex, &p_plain), "isolated");

        // Legacy Codex profile with .session-view.json -> project-view
        let p_pv = tmp.path().join("legacy-pv");
        fs::create_dir_all(&p_pv).unwrap();
        fs::write(
            p_pv.join(".session-view.json"),
            "{\"mode\":\"project-view\"}\n",
        )
        .unwrap();
        assert_eq!(resolve_session_policy(&codex, &p_pv), "project-view");

        // Legacy profile with symlinked session dir -> shared
        let p_link = tmp.path().join("legacy-shared");
        let target = resolver.default_home(&claude).join("projects");
        fs::create_dir_all(&p_link).unwrap();
        create_dir_link(&p_link.join("projects"), &target).unwrap();
        assert_eq!(resolve_session_policy(&claude, &p_link), "shared");

        // Non-Codex profile with manually written "project-view" in .profile-meta.json -> coerced to "shared"
        write_session_policy(&p_link, "project-view").unwrap();
        assert_eq!(resolve_session_policy(&claude, &p_link), "shared");
    }

    #[test]
    fn claude_session_sharing_does_not_create_codex_index_files() {
        let tmp = TempDir::new("share-claude");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let engine = get_engine("claude").unwrap();

        let shared = resolver.default_home(&engine);
        fs::create_dir_all(shared.join("projects")).unwrap();
        fs::write(shared.join("session_index.jsonl"), "codex-only\n").unwrap();

        create_profile_with(&resolver, "claude", "team", false, false).unwrap();
        let prof = resolver.profile_path(&engine, "team").unwrap();
        assert!(!is_sessions_shared(&resolver, &engine, &prof));

        enable_shared_sessions_with(&resolver, "claude", "team").unwrap();
        assert!(is_sessions_shared(&resolver, &engine, &prof));
        assert!(is_link(&prof.join("projects")));
        assert!(is_link(&prof.join("todos")));
        assert!(!prof.join("session_index.jsonl").exists());
    }

    #[test]
    fn gemini_shares_nested_tmp_without_double_nesting_and_keeps_credentials_isolated() {
        let tmp = TempDir::new("share-gemini");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let engine = get_engine("gemini").unwrap();

        let shared = resolver.default_home(&engine);
        fs::create_dir_all(shared.join("tmp")).unwrap();
        fs::write(shared.join("tmp/chat.json"), "{}\n").unwrap();
        fs::write(shared.join("oauth_creds.json"), "{\"token\":\"secret\"}\n").unwrap();

        create_profile_with(&resolver, "gemini", "studio", false, false).unwrap();
        let prof = resolver.profile_path(&engine, "studio").unwrap();
        enable_shared_sessions_with(&resolver, "gemini", "studio").unwrap();

        assert!(is_sessions_shared(&resolver, &engine, &prof));
        let linked_tmp = join_rel_path(&prof, ".gemini/tmp");
        assert!(is_link(&linked_tmp));
        assert!(linked_tmp.join("chat.json").is_file());
        // Must link directly to ~/.gemini/tmp, NEVER ~/.gemini/.gemini/tmp
        assert!(!shared.join(".gemini").exists());
        // Credentials MUST stay isolated
        assert!(!join_rel_path(&prof, ".gemini/oauth_creds.json").exists());
        assert!(!is_link(&join_rel_path(&prof, ".gemini/settings.json")));
        assert!(!is_link(&join_rel_path(&prof, ".gemini/.env")));
    }

    #[test]
    fn opencode_keeps_sessions_isolated_and_never_links_db() {
        let tmp = TempDir::new("share-opencode");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let engine = get_engine("opencode").unwrap();

        create_profile_with(&resolver, "opencode", "zen", false, false).unwrap();
        let prof = resolver.profile_path(&engine, "zen").unwrap();

        assert!(!is_sessions_shared(&resolver, &engine, &prof));
        let (mode, _) = detect_session_mode(&resolver, &engine, &prof);
        assert_eq!(mode, "isolated");
        let status = session_share_status_with(&resolver, "opencode", None).unwrap();
        assert!(status.contains("SQLite"));
        assert!(status.contains("zen: ISOLATED"));
    }

    #[test]
    fn qwen_shares_tmp_directory() {
        let tmp = TempDir::new("share-qwen");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let engine = get_engine("qwen").unwrap();

        let shared = resolver.default_home(&engine);
        fs::create_dir_all(shared.join("tmp")).unwrap();
        fs::write(shared.join("tmp/session.json"), "{}\n").unwrap();

        create_profile_with(&resolver, "qwen", "coder", false, false).unwrap();
        let prof = resolver.profile_path(&engine, "coder").unwrap();
        enable_shared_sessions_with(&resolver, "qwen", "coder").unwrap();

        assert!(is_sessions_shared(&resolver, &engine, &prof));
        assert!(is_link(&prof.join("tmp")));
        assert!(prof.join("tmp/session.json").is_file());
    }
}
