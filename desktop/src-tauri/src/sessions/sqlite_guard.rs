//! Strict isolation guard for per-profile runtime SQLite databases
//! (e.g. Codex `state_5.sqlite`, OpenCode `opencode.db`, and `-shm`/`-wal`/`-journal` sidecars).
//!
//! Sharing SQLite databases across profiles causes concurrent CLI processes to write to the
//! same file, leading to corruption ("file is not a database", code 26).

use crate::error::{AppError, AppResult};
use crate::platform::fs_link::{hard_link_count, is_link, remove_link};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

const KNOWN_STATE_FILES: &[&str] = &[
    "state_5.sqlite",
    "state_5.sqlite-shm",
    "state_5.sqlite-wal",
    "state_5.sqlite-journal",
    "opencode.db",
    "opencode.db-shm",
    "opencode.db-wal",
    "opencode.db-journal",
];

/// Hard guard: returns `true` for any per-profile runtime SQLite database or sidecar file
/// that MUST NEVER be shared or linked across profiles.
pub fn is_forbidden_shared_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("sqlite")
        || lower == "opencode.db"
        || lower.ends_with(".db")
        || lower.ends_with(".db-wal")
        || lower.ends_with(".db-shm")
        || lower.ends_with(".db-journal")
        || lower.ends_with("-wal")
        || lower.ends_with("-shm")
        || lower.ends_with("-journal")
}

/// Legacy repair: older builds hard-linked (or symlinked) `state_5.sqlite` (+ `-shm`/`-wal`)
/// or other SQLite DBs across profiles. On Launch, if a profile's runtime DB is still shared
/// (`nlink > 1` or symlink), detach it into an independent private inode via temp copy + atomic rename.
///
/// Works on Windows, macOS, and Linux. Returns `Ok(true)` if any file was detached, `Ok(false)`
/// if already isolated, or `Err(...)` if locked by a running process (treated as non-fatal warning).
pub fn detach_shared_state_db(profile: &Path) -> AppResult<bool> {
    let mut candidates: Vec<String> = KNOWN_STATE_FILES.iter().map(|s| (*s).to_string()).collect();
    let mut seen: HashSet<String> = candidates.iter().cloned().collect();

    if let Ok(rd) = fs::read_dir(profile) {
        for ent in rd.flatten() {
            let fname = ent.file_name().to_string_lossy().to_string();
            if is_forbidden_shared_file(&fname) && seen.insert(fname.clone()) {
                candidates.push(fname);
            }
        }
    }

    let mut detached_any = false;
    for fname in candidates {
        let p = profile.join(&fname);
        let linked = is_link(&p);
        if !linked && !p.is_file() {
            continue;
        }

        let is_shared_hardlink = !linked && hard_link_count(&p).is_some_and(|n| n > 1);
        if !linked && !is_shared_hardlink {
            continue; // Already an independent private file
        }

        // Copy to a temp sibling then atomically replace, creating a brand-new inode
        let tmp = profile.join(format!(".{fname}.detach-{}", std::process::id()));
        if fs::copy(&p, &tmp).is_err() {
            let _ = fs::remove_file(&tmp);
            return Err(AppError::Message(format!(
                "'{fname}' is still shared and in use; close other CLI windows to finish repair."
            )));
        }

        // Remove ONLY this profile's link; other profiles retain their own copy/link
        let remove_res = if linked {
            remove_link(&p)
        } else {
            fs::remove_file(&p).map_err(AppError::from)
        };
        if remove_res.is_err() {
            let _ = fs::remove_file(&tmp);
            return Err(AppError::Message(format!(
                "Could not replace '{fname}' (in use). Close CLI windows for this profile and relaunch."
            )));
        }

        if let Err(e) = fs::rename(&tmp, &p) {
            let _ = fs::remove_file(&tmp);
            return Err(AppError::Message(format!(
                "Failed to finalize '{fname}' repair: {e}"
            )));
        }
        detached_any = true;
    }

    Ok(detached_any)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn forbids_all_sqlite_and_sidecar_names() {
        for bad in [
            "state_5.sqlite",
            "state_5.sqlite-wal",
            "state_5.sqlite-shm",
            "state_5.sqlite-journal",
            "STATE_6.SQLITE",
            "opencode.db",
            "opencode.db-wal",
            "opencode.db-shm",
            "opencode.db-journal",
            "OPENCODE.DB",
            "runtime.db",
            "runtime.db-wal",
        ] {
            assert!(is_forbidden_shared_file(bad), "should forbid {bad}");
        }
        for ok in [
            "session_index.jsonl",
            "history.jsonl",
            ".codex-global-state.json",
            "auth.json",
        ] {
            assert!(!is_forbidden_shared_file(ok), "should allow {ok}");
        }
    }

    #[test]
    fn detaches_hardlinked_state_5_sqlite_into_private_inode() {
        let tmp = TempDir::new("sqlite-detach-hardlink");
        let shared = tmp.path().join("shared");
        let prof = tmp.path().join("prof_a");
        fs::create_dir_all(&shared).unwrap();
        fs::create_dir_all(&prof).unwrap();

        let shared_db = shared.join("state_5.sqlite");
        let prof_db = prof.join("state_5.sqlite");
        fs::write(&shared_db, b"SQLite format 3\0shared-data").unwrap();
        fs::hard_link(&shared_db, &prof_db).unwrap();
        assert_eq!(hard_link_count(&prof_db), Some(2));

        let detached = detach_shared_state_db(&prof).unwrap();
        assert!(detached);
        assert_eq!(hard_link_count(&prof_db), Some(1));
        assert_eq!(hard_link_count(&shared_db), Some(1));
        assert_eq!(fs::read(&prof_db).unwrap(), b"SQLite format 3\0shared-data");

        // Mutating prof_db must NOT affect shared_db
        fs::write(&prof_db, b"mutated").unwrap();
        assert_eq!(
            fs::read(&shared_db).unwrap(),
            b"SQLite format 3\0shared-data"
        );

        // Second call is a clean no-op
        assert!(!detach_shared_state_db(&prof).unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn detaches_symlinked_state_5_sqlite_into_private_file() {
        let tmp = TempDir::new("sqlite-detach-symlink");
        let shared = tmp.path().join("shared");
        let prof = tmp.path().join("prof_b");
        fs::create_dir_all(&shared).unwrap();
        fs::create_dir_all(&prof).unwrap();

        let shared_db = shared.join("state_5.sqlite");
        let prof_db = prof.join("state_5.sqlite");
        fs::write(&shared_db, b"SQLite format 3\0sym-data").unwrap();
        std::os::unix::fs::symlink(&shared_db, &prof_db).unwrap();
        assert!(is_link(&prof_db));

        let detached = detach_shared_state_db(&prof).unwrap();
        assert!(detached);
        assert!(!is_link(&prof_db));
        assert!(prof_db.is_file());
        assert_eq!(fs::read(&prof_db).unwrap(), b"SQLite format 3\0sym-data");
    }

    #[test]
    fn detaches_hardlinked_opencode_db_into_private_inode() {
        let tmp = TempDir::new("opencode-db-detach");
        let shared = tmp.path().join("shared");
        let prof = tmp.path().join("prof_oc");
        fs::create_dir_all(&shared).unwrap();
        fs::create_dir_all(&prof).unwrap();

        let shared_db = shared.join("opencode.db");
        let prof_db = prof.join("opencode.db");
        fs::write(&shared_db, b"SQLite format 3\0opencode").unwrap();
        fs::hard_link(&shared_db, &prof_db).unwrap();
        assert_eq!(hard_link_count(&prof_db), Some(2));

        let detached = detach_shared_state_db(&prof).unwrap();
        assert!(detached);
        assert_eq!(hard_link_count(&prof_db), Some(1));
        assert_eq!(hard_link_count(&shared_db), Some(1));
    }
}
