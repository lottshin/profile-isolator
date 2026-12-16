//! Per-project Codex session view: promotes local rollouts into the shared library,
//! filters sessions by OS-normalized CWD, and caches views via `.session-view.json`.

use crate::config::paths::{normalize_cwd_key, PathResolver};
use crate::error::AppResult;
use crate::models::EngineInfo;
use crate::platform::fs_link::{
    hardlink_or_copy, hardlink_or_copy_atomic, is_link, wipe_path_safe, write_file_atomic,
};
use crate::sessions::sqlite_guard::is_forbidden_shared_file;
use crate::sessions::{ensure_sessions_shared, resolve_session_policy};
use std::collections::HashSet;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use walkdir::WalkDir;

const PROMOTE_LOCK_FILE: &str = ".promote.lock";
const PROMOTE_LOCK_STALE_SECS: u64 = 30;
const PROMOTE_LOCK_TIMEOUT_MS: u64 = 1000;
const PROMOTE_LOCK_RETRY_MS: u64 = 25;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectViewResult {
    pub session_count: usize,
    pub cached: bool,
    pub used_copy_fallback: bool,
}

#[derive(Debug, Clone)]
struct MatchedSession {
    abs_path: PathBuf,
    rel_path: PathBuf,
    session_id: String,
}

struct PromoteLockGuard {
    path: PathBuf,
    acquired: bool,
}

impl PromoteLockGuard {
    fn acquire(shared_sessions: &Path) -> Self {
        Self::acquire_with(
            shared_sessions,
            Duration::from_secs(PROMOTE_LOCK_STALE_SECS),
            Duration::from_millis(PROMOTE_LOCK_TIMEOUT_MS),
        )
    }

    fn acquire_with(shared_sessions: &Path, stale_after: Duration, timeout: Duration) -> Self {
        let _ = fs::create_dir_all(shared_sessions);
        let lock_path = shared_sessions.join(PROMOTE_LOCK_FILE);
        let deadline = Instant::now() + timeout;

        loop {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock_path)
            {
                Ok(mut file) => {
                    let _ = writeln!(file, "pid={}", std::process::id());
                    return Self {
                        path: lock_path,
                        acquired: true,
                    };
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    if is_lock_stale(&lock_path, stale_after) {
                        let _ = fs::remove_file(&lock_path);
                        continue;
                    }
                    if Instant::now() >= deadline {
                        // Proceed without failing launch if another process holds the lock
                        return Self {
                            path: lock_path,
                            acquired: false,
                        };
                    }
                    std::thread::sleep(Duration::from_millis(PROMOTE_LOCK_RETRY_MS));
                }
                Err(_) => {
                    return Self {
                        path: lock_path,
                        acquired: false,
                    };
                }
            }
        }
    }
}

impl Drop for PromoteLockGuard {
    fn drop(&mut self) {
        if self.acquired {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn is_lock_stale(lock_path: &Path, stale_after: Duration) -> bool {
    let Ok(meta) = fs::metadata(lock_path) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .map(|age| age > stale_after)
        .unwrap_or(false)
}

/// Read `(cwd, session_id)` from the first JSONL line if it is `session_meta`.
pub fn read_session_meta_head(path: &Path) -> Option<(String, String)> {
    let file = fs::File::open(path).ok()?;
    let mut reader = io::BufReader::new(file);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let v: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
    if v.get("type").and_then(|t| t.as_str()) != Some("session_meta") {
        return None;
    }
    let payload = v.get("payload")?;
    let cwd = payload.get("cwd").and_then(|c| c.as_str())?.to_string();
    let id = payload
        .get("session_id")
        .or_else(|| payload.get("id"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if cwd.is_empty() {
        return None;
    }
    Some((cwd, id))
}

/// Promote any real (non-link) profile-local `.jsonl` rollouts into `shared_sessions`
/// atomically (sibling temp link/copy + rename so `shared_sessions` is never torn/missing).
/// Prefers larger local files when a smaller stub already exists in shared storage.
/// Returns `(promoted_count, used_copy_fallback)`.
pub fn promote_local_sessions_to_shared_detailed(
    profile: &Path,
    shared_sessions: &Path,
) -> (u32, bool) {
    let local = profile.join("sessions");
    if !local.is_dir() || is_link(&local) {
        return (0, false);
    }
    let _ = fs::create_dir_all(shared_sessions);
    let mut promoted = 0u32;
    let mut used_copy_fallback = false;
    for entry in WalkDir::new(&local)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let p = entry.path();
        if !p.is_file() || p.extension().and_then(|e| e.to_str()) != Some("jsonl") {
            continue;
        }
        let Ok(rel) = p.strip_prefix(&local) else {
            continue;
        };
        let dest = shared_sessions.join(rel);
        if dest.exists() {
            let loc_sz = p.metadata().map(|m| m.len()).unwrap_or(0);
            let sh_sz = dest.metadata().map(|m| m.len()).unwrap_or(0);
            if loc_sz <= sh_sz {
                continue;
            }
        }
        if let Ok(mode) = hardlink_or_copy_atomic(p, &dest) {
            promoted += 1;
            if mode == "copy" {
                used_copy_fallback = true;
            }
        }
    }
    (promoted, used_copy_fallback)
}

/// Promote any real (non-link) profile-local `.jsonl` rollouts into `shared_sessions`.
pub fn promote_local_sessions_to_shared(profile: &Path, shared_sessions: &Path) -> u32 {
    promote_local_sessions_to_shared_detailed(profile, shared_sessions).0
}

/// Promote local-only sessions from all non-isolated profiles of `engine` into `shared_sessions`.
/// Profiles whose `sessionPolicy` resolves to `"isolated"` are strictly skipped.
pub fn promote_all_profile_local_sessions_detailed(
    resolver: &PathResolver,
    engine: &EngineInfo,
    shared_sessions: &Path,
) -> (u32, bool) {
    let root = resolver.profiles_root(engine);
    let Ok(rd) = fs::read_dir(&root) else {
        return (0, false);
    };
    let mut total = 0u32;
    let mut used_copy_fallback = false;
    for ent in rd.flatten() {
        let p = ent.path();
        if !p.is_dir() {
            continue;
        }
        let name = p
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        if name.starts_with('.') || name.starts_with('_') {
            continue;
        }
        if resolve_session_policy(engine, &p) == "isolated" {
            continue;
        }
        let (count, copied) = promote_local_sessions_to_shared_detailed(&p, shared_sessions);
        total += count;
        used_copy_fallback |= copied;
    }
    (total, used_copy_fallback)
}

/// Promote local-only sessions from all non-isolated profiles of `engine` into `shared_sessions`.
pub fn promote_all_profile_local_sessions(
    resolver: &PathResolver,
    engine: &EngineInfo,
    shared_sessions: &Path,
) -> u32 {
    promote_all_profile_local_sessions_detailed(resolver, engine, shared_sessions).0
}

fn collect_sessions_for_cwd(
    sessions_root: &Path,
    want_cwd_key: &str,
    matched: &mut Vec<MatchedSession>,
    seen_rel: &mut HashSet<String>,
) {
    if !sessions_root.is_dir() {
        return;
    }
    for entry in WalkDir::new(sessions_root)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let p = entry.path();
        if !p.is_file() || p.extension().and_then(|e| e.to_str()) != Some("jsonl") {
            continue;
        }
        let Some((cwd, id)) = read_session_meta_head(p) else {
            continue;
        };
        if normalize_cwd_key(&cwd) != want_cwd_key {
            continue;
        }
        let rel = p
            .strip_prefix(sessions_root)
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(p.file_name().unwrap_or_default()));
        // Canonical dedup key using `/` regardless of OS, while preserving native `PathBuf` for joins!
        let dedup_key = rel.to_string_lossy().replace('\\', "/");
        if !seen_rel.insert(dedup_key) {
            continue;
        }
        let sid = if id.is_empty() {
            p.file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default()
        } else {
            id
        };
        matched.push(MatchedSession {
            abs_path: p.to_path_buf(),
            rel_path: rel,
            session_id: sid,
        });
    }
}

/// Build or reuse a slim `CODEX_HOME` project session view for `work_dir`.
/// Serializes promotion and view rebuild via an RAII `.promote.lock` inside `shared_sessions`.
pub fn apply_project_session_view(
    resolver: &PathResolver,
    engine: &EngineInfo,
    profile: &Path,
    work_dir: &str,
) -> AppResult<ProjectViewResult> {
    if engine.key != "codex" {
        ensure_sessions_shared(resolver, engine, profile)?;
        return Ok(ProjectViewResult {
            session_count: 0,
            cached: false,
            used_copy_fallback: false,
        });
    }

    let shared = resolver.shared_session_home(engine);
    let shared_sessions = shared.join("sessions");
    let _ = fs::create_dir_all(&shared_sessions);
    if !shared_sessions.is_dir() {
        ensure_sessions_shared(resolver, engine, profile)?;
        return Ok(ProjectViewResult {
            session_count: 0,
            cached: false,
            used_copy_fallback: false,
        });
    }

    let _lock = PromoteLockGuard::acquire(&shared_sessions);

    // CRITICAL: promote all non-isolated profile-local rollouts into shared storage BEFORE
    // fingerprint check or rebuilding the view, so newly created sessions are never lost.
    let (promoted, mut used_copy_fallback) =
        promote_all_profile_local_sessions_detailed(resolver, engine, &shared_sessions);

    let want = normalize_cwd_key(work_dir);
    let marker_path = profile.join(".session-view.json");
    let local_sessions = profile.join("sessions");
    let local_index = profile.join("session_index.jsonl");
    let shared_index = shared.join("session_index.jsonl");

    // Fast path: reuse existing view if nothing was promoted, cwd matches, and library fingerprint matches
    if promoted == 0 {
        if let Ok(raw) = fs::read_to_string(&marker_path) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                let mode_ok = v.get("mode").and_then(|m| m.as_str()) == Some("project-view");
                let prev_cwd = v
                    .get("cwd")
                    .and_then(|c| c.as_str())
                    .map(normalize_cwd_key)
                    .unwrap_or_default();
                let prev_n = v.get("sessions").and_then(|s| s.as_u64()).unwrap_or(0);
                let prev_fp = v.get("fingerprint").and_then(|f| f.as_str()).unwrap_or("");
                let cur_fp = session_lib_fingerprint(&shared_sessions, &shared_index);
                if mode_ok
                    && prev_cwd == want
                    && prev_fp == cur_fp
                    && local_sessions.is_dir()
                    && !is_link(&local_sessions)
                    && local_index.is_file()
                    && prev_n > 0
                {
                    return Ok(ProjectViewResult {
                        session_count: prev_n as usize,
                        cached: true,
                        used_copy_fallback,
                    });
                }
            }
        }
    }

    // Safety guarantee: promote this profile's own local sessions one more time (in case this profile
    // lives outside profiles_root) so every valid source lives inside `shared_sessions` BEFORE wiping `local_sessions`.
    let (_, self_copied) = promote_local_sessions_to_shared_detailed(profile, &shared_sessions);
    used_copy_fallback |= self_copied;

    let mut matched: Vec<MatchedSession> = Vec::new();
    let mut seen_rel: HashSet<String> = HashSet::new();
    collect_sessions_for_cwd(&shared_sessions, &want, &mut matched, &mut seen_rel);

    // Replace profile `sessions/` with a real directory (not a full-library link)
    wipe_path_safe(&local_sessions)?;
    fs::create_dir_all(&local_sessions)?;

    // Isolate `archived_sessions` as an empty real directory (don't pull archives into hot view)
    let local_arch = profile.join("archived_sessions");
    if is_link(&local_arch) {
        wipe_path_safe(&local_arch)?;
    }
    let _ = fs::create_dir_all(&local_arch);

    for item in &matched {
        let dst = local_sessions.join(&item.rel_path);
        if hardlink_or_copy(&item.abs_path, &dst)? == "copy" {
            used_copy_fallback = true;
        }
    }

    // Build filtered `session_index.jsonl`
    let index_content = build_filtered_session_index(&shared_index, &matched);
    if is_link(&local_index) || local_index.exists() {
        let _ = wipe_path_safe(&local_index);
    }
    write_file_atomic(&local_index, index_content.as_bytes(), false)?;

    // Share append-only history.jsonl (NEVER state_5.sqlite / -shm / -wal!)
    for fname in ["history.jsonl"] {
        if is_forbidden_shared_file(fname) {
            continue;
        }
        let src = shared.join(fname);
        let dst = profile.join(fname);
        if !src.exists() || is_link(&dst) {
            continue;
        }
        if dst.exists() {
            let _ = fs::remove_file(&dst);
        }
        if let Ok(mode) = hardlink_or_copy(&src, &dst) {
            if mode == "copy" {
                used_copy_fallback = true;
            }
        }
    }

    let fingerprint = session_lib_fingerprint(&shared_sessions, &shared_index);
    let marker = serde_json::json!({
        "mode": "project-view",
        "cwd": work_dir,
        "cwdKey": want,
        "sessions": matched.len(),
        "fingerprint": fingerprint,
    });
    let marker_json = format!(
        "{}\n",
        serde_json::to_string_pretty(&marker).unwrap_or_default()
    );
    let _ = write_file_atomic(&marker_path, marker_json.as_bytes(), false);

    Ok(ProjectViewResult {
        session_count: matched.len(),
        cached: false,
        used_copy_fallback,
    })
}

fn build_filtered_session_index(shared_index: &Path, matched: &[MatchedSession]) -> String {
    if matched.is_empty() {
        return String::new();
    }
    let id_set: HashSet<&str> = matched.iter().map(|m| m.session_id.as_str()).collect();
    let mut out = String::new();

    if shared_index.is_file() {
        let raw = fs::read_to_string(shared_index).unwrap_or_default();
        for line in raw.lines() {
            let t = line.trim();
            if t.is_empty() {
                continue;
            }
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(t) {
                if let Some(id) = v.get("id").and_then(|x| x.as_str()) {
                    if id_set.contains(id) {
                        out.push_str(t);
                        out.push('\n');
                    }
                }
            }
        }
    }

    if out.is_empty() {
        for item in matched {
            if item.session_id.is_empty() {
                continue;
            }
            let entry = serde_json::json!({
                "id": item.session_id,
                "thread_name": "",
                "updated_at": ""
            });
            if let Ok(line) = serde_json::to_string(&entry) {
                out.push_str(&line);
                out.push('\n');
            }
        }
    }

    out
}

/// Cheap fingerprint of the shared session library for `.session-view.json` cache invalidation.
pub fn session_lib_fingerprint(shared_sessions: &Path, shared_index: &Path) -> String {
    let mut file_count: u64 = 0;
    let mut total_bytes: u64 = 0;
    let mut max_mtime: u64 = 0;
    if shared_sessions.is_dir() {
        for entry in WalkDir::new(shared_sessions)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let p = entry.path();
            if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("jsonl") {
                file_count += 1;
                if let Ok(meta) = p.metadata() {
                    total_bytes = total_bytes.saturating_add(meta.len());
                    if let Ok(modified) = meta.modified() {
                        if let Ok(secs) = modified.duration_since(std::time::UNIX_EPOCH) {
                            max_mtime = max_mtime.max(secs.as_secs());
                        }
                    }
                }
            }
        }
    }
    let mut index_mtime: u64 = 0;
    let mut index_len: u64 = 0;
    if let Ok(meta) = shared_index.metadata() {
        index_len = meta.len();
        if let Ok(modified) = meta.modified() {
            if let Ok(secs) = modified.duration_since(std::time::UNIX_EPOCH) {
                index_mtime = secs.as_secs();
            }
        }
    }
    format!("fc={file_count};tb={total_bytes};mm={max_mtime};il={index_len};im={index_mtime}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::get_engine;
    use crate::sessions::write_session_policy;
    use crate::test_support::TempDir;

    fn write_rollout(path: &Path, cwd: &str, id: &str, extra_lines: usize) {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p).unwrap();
        }
        let meta = serde_json::json!({
            "type": "session_meta",
            "payload": { "cwd": cwd, "session_id": id }
        });
        let mut body = format!("{meta}\n");
        for i in 0..extra_lines {
            body.push_str(&format!("{{\"msg\":{i}}}\n"));
        }
        fs::write(path, body).unwrap();
    }

    #[test]
    fn project_view_promotes_local_sessions_skips_isolated_and_caches() {
        let tmp = TempDir::new("project-view");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let engine = get_engine("codex").unwrap();

        let shared = resolver.default_home(&engine);
        let prof_a = resolver.profiles_root(&engine).join("alpha");
        let prof_b = resolver.profiles_root(&engine).join("beta");
        let prof_iso = resolver.profiles_root(&engine).join("private-iso");
        fs::create_dir_all(&shared).unwrap();
        fs::create_dir_all(&prof_a).unwrap();
        fs::create_dir_all(&prof_b).unwrap();
        fs::create_dir_all(&prof_iso).unwrap();

        write_session_policy(&prof_a, "project-view").unwrap();
        write_session_policy(&prof_b, "project-view").unwrap();
        write_session_policy(&prof_iso, "isolated").unwrap();

        let project_dir = tmp.path().join("my-project");
        let other_dir = tmp.path().join("other-project");
        fs::create_dir_all(&project_dir).unwrap();
        fs::create_dir_all(&other_dir).unwrap();
        let proj_str = project_dir.display().to_string();
        let other_str = other_dir.display().to_string();

        // Shared library has 1 rollout for my-project in nested subdirs + 1 for other-project
        write_rollout(
            &shared.join("sessions/2026/05/01/r1.jsonl"),
            &proj_str,
            "sess-1",
            1,
        );
        write_rollout(
            &shared.join("sessions/2026/05/01/r2.jsonl"),
            &other_str,
            "sess-other",
            1,
        );
        // Shared index contains both sessions; filtered index should keep only matching project
        fs::write(
            shared.join("session_index.jsonl"),
            "{\"id\":\"sess-1\",\"thread_name\":\"Main\"}\n{\"id\":\"sess-other\",\"thread_name\":\"Other\"}\n",
        )
        .unwrap();
        // Peer project-view profile beta has a brand-new local-only rollout for my-project
        write_rollout(
            &prof_b.join("sessions/2026/05/02/r3.jsonl"),
            &proj_str,
            "sess-2",
            2,
        );
        // Isolated profile has a private rollout for the SAME project -> MUST NEVER be promoted!
        write_rollout(
            &prof_iso.join("sessions/2026/05/02/secret-iso.jsonl"),
            &proj_str,
            "sess-iso-secret",
            4,
        );

        // First call: promotes beta's rollout and builds project view with 2 sessions
        let res = apply_project_session_view(&resolver, &engine, &prof_a, &proj_str).unwrap();
        assert_eq!(res.session_count, 2);
        assert!(!res.cached);
        // Nested subdirectories must use native PathBuf separators (never literal backslashes on Unix!)
        assert!(prof_a.join("sessions/2026/05/01/r1.jsonl").is_file());
        assert!(prof_a.join("sessions/2026/05/02/r3.jsonl").is_file());
        assert!(!prof_a.join("sessions/2026/05/01/r2.jsonl").exists());
        // Isolated profile's rollout must NOT leak into shared library or alpha's view
        assert!(!shared.join("sessions/2026/05/02/secret-iso.jsonl").exists());
        assert!(!prof_a.join("sessions/2026/05/02/secret-iso.jsonl").exists());
        // archived_sessions must be isolated as a real directory (not a link)
        assert!(prof_a.join("archived_sessions").is_dir());
        assert!(!is_link(&prof_a.join("archived_sessions")));
        // Filtered session_index.jsonl must include sess-1 and exclude sess-other
        let filtered_idx = fs::read_to_string(prof_a.join("session_index.jsonl")).unwrap();
        assert!(filtered_idx.contains("sess-1"));
        assert!(!filtered_idx.contains("sess-other"));
        // Promoted rollout must now exist in shared library too, and lockfile must be cleaned up
        assert!(shared.join("sessions/2026/05/02/r3.jsonl").is_file());
        assert!(!shared.join("sessions").join(PROMOTE_LOCK_FILE).exists());

        // Second call with unchanged shared library -> cache hit!
        let res2 = apply_project_session_view(&resolver, &engine, &prof_a, &proj_str).unwrap();
        assert_eq!(res2.session_count, 2);
        assert!(res2.cached);

        // Larger local copy in prof_b supersedes smaller shared rollout atomically and invalidates cache
        let bigger_local = prof_b.join("sessions/2026/05/01/r1.jsonl");
        write_rollout(&bigger_local, &proj_str, "sess-1", 10);
        let big_len = fs::metadata(&bigger_local).unwrap().len();
        let res_bigger =
            apply_project_session_view(&resolver, &engine, &prof_a, &proj_str).unwrap();
        assert_eq!(res_bigger.session_count, 2);
        assert!(!res_bigger.cached);
        assert_eq!(
            fs::metadata(shared.join("sessions/2026/05/01/r1.jsonl"))
                .unwrap()
                .len(),
            big_len
        );

        // New local rollout in prof_a -> promotion invalidates cache and picks it up!
        write_rollout(
            &prof_a.join("sessions/2026/05/03/r4.jsonl"),
            &proj_str,
            "sess-3",
            3,
        );
        let res3 = apply_project_session_view(&resolver, &engine, &prof_a, &proj_str).unwrap();
        assert_eq!(res3.session_count, 3);
        assert!(!res3.cached);
        assert!(shared.join("sessions/2026/05/03/r4.jsonl").is_file());
    }

    #[test]
    fn promote_lock_guard_cleans_up_on_drop_and_recovers_stale_lock() {
        let tmp = TempDir::new("promote-lock");
        let shared_sessions = tmp.path().join("sessions");
        fs::create_dir_all(&shared_sessions).unwrap();
        let lock_file = shared_sessions.join(PROMOTE_LOCK_FILE);

        {
            let guard = PromoteLockGuard::acquire(&shared_sessions);
            assert!(guard.acquired);
            assert!(lock_file.is_file());
        }
        assert!(
            !lock_file.exists(),
            "RAII guard must remove .promote.lock on drop"
        );

        // Simulate a stale lock and verify recovery when stale_after is elapsed
        fs::write(&lock_file, "pid=999999\n").unwrap();
        std::thread::sleep(Duration::from_millis(15));
        {
            let recovered = PromoteLockGuard::acquire_with(
                &shared_sessions,
                Duration::from_millis(5),
                Duration::from_millis(200),
            );
            assert!(
                recovered.acquired,
                "stale lock should be cleared & acquired"
            );
            assert!(lock_file.is_file());
        }
        assert!(!lock_file.exists());
    }
}
