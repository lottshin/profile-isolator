//! Profile root and shared-base storage migration across directories and volumes.

use crate::config::paths::{
    ensure_root_gitignore, is_nested_path, is_within_dir, same_path, PathResolver,
};
use crate::config::{
    load_global_settings_with, load_settings_with, save_global_settings_with, save_settings_with,
};
use crate::engines::{all_engines, get_engine};
use crate::error::{AppError, AppResult};
use crate::platform::fs_link::{
    copy_dir_preserving_links, create_dir_link, is_link, wipe_path_safe,
};
use std::fs;
use std::path::PathBuf;

/// Move all registered engines' existing profile roots under a shared parent
/// (e.g. `{base}/CodexProfiles`, `{base}/ClaudeProfiles`, `{base}/GeminiProfiles`,
/// `{base}/OpenCodeProfiles`, `{base}/QwenProfiles`) and configure `global.profilesBase`
/// so every engine resolves cleanly under `base`.
/// Pre-validates all engines against self-nesting before creating folders or moving data,
/// and only clears per-engine overrides and persists `global.profilesBase` when all migrations succeed.
pub fn set_profiles_base(
    base: String,
    leave_junction_at_old: bool,
) -> AppResult<serde_json::Value> {
    set_profiles_base_with(&PathResolver::system(), base, leave_junction_at_old)
}

pub fn set_profiles_base_with(
    resolver: &PathResolver,
    base: String,
    leave_junction_at_old: bool,
) -> AppResult<serde_json::Value> {
    let base_path = PathBuf::from(base.trim());
    if base_path.as_os_str().is_empty() {
        return Err(AppError::InvalidPath("Base folder is empty.".into()));
    }

    // Pre-validate every registered engine before creating `base_path` or moving anything
    let registered = all_engines();
    for eng in &registered {
        let old_root = resolver.profiles_root(eng);
        let new_root = base_path.join(&eng.profiles_dir_name);
        if is_nested_path(&old_root, &new_root) || is_within_dir(&base_path, &old_root) {
            return Err(AppError::InvalidPath(format!(
                "Base folder cannot be inside or conflict with current {} profiles root:\n{}",
                eng.label,
                old_root.display()
            )));
        }
    }

    fs::create_dir_all(&base_path)
        .map_err(|e| AppError::Message(format!("Cannot create base: {e}")))?;

    let mut engines_result = Vec::new();
    let mut errors = Vec::new();

    for eng in &registered {
        let old_root = resolver.profiles_root(eng);
        let new_root = base_path.join(&eng.profiles_dir_name);
        // Only migrate existing engine roots on disk; unused engines automatically resolve
        // under `global.profilesBase` without cluttering empty folders.
        if !old_root.is_dir() && !is_link(&old_root) {
            engines_result.push(serde_json::json!({
                "engine": eng.key,
                "ok": true,
                "result": {
                    "ok": true,
                    "detail": "configured-via-base",
                    "profilesRoot": new_root.display().to_string(),
                }
            }));
            continue;
        }

        match set_profiles_root_with(
            resolver,
            &eng.key,
            new_root.display().to_string(),
            leave_junction_at_old,
        ) {
            Ok(v) => engines_result.push(serde_json::json!({
                "engine": eng.key,
                "ok": true,
                "result": v
            })),
            Err(e) => {
                errors.push(format!("{}: {e}", eng.label));
                engines_result.push(serde_json::json!({
                    "engine": eng.key,
                    "ok": false,
                    "error": e.to_string()
                }));
            }
        }
    }

    if !errors.is_empty() {
        return Err(AppError::Message(format!(
            "Failed to migrate all engines:\n{}",
            errors.join("\n")
        )));
    }

    // Clear per-engine profiles_root overrides so shared base is authoritative across all engines
    for eng in &registered {
        if let Ok(mut s) = load_settings_with(resolver, &eng.key) {
            if s.profiles_root.is_some() {
                s.profiles_root = None;
                let _ = save_settings_with(resolver, &eng.key, s);
            }
        }
    }

    let mut g = load_global_settings_with(resolver).unwrap_or_default();
    g.profiles_base = Some(base_path.display().to_string());
    save_global_settings_with(resolver, g)?;

    Ok(serde_json::json!({
        "ok": true,
        "profilesBase": base_path.display().to_string(),
        "engines": engines_result
    }))
}

/// Move one engine's profiles root to `new_root`, preserving links across volumes and
/// persisting the setting LAST.
pub fn set_profiles_root(
    engine_key: &str,
    new_root: String,
    leave_junction_at_old: bool,
) -> AppResult<serde_json::Value> {
    set_profiles_root_with(
        &PathResolver::system(),
        engine_key,
        new_root,
        leave_junction_at_old,
    )
}

pub fn set_profiles_root_with(
    resolver: &PathResolver,
    engine_key: &str,
    new_root: String,
    leave_junction_at_old: bool,
) -> AppResult<serde_json::Value> {
    let engine = get_engine(engine_key)?;
    let new_path = PathBuf::from(new_root.trim());
    if new_path.as_os_str().is_empty() {
        return Err(AppError::InvalidPath("New profiles root is empty.".into()));
    }

    let old_path = resolver.profiles_root(&engine);
    if same_path(&old_path, &new_path) {
        return Ok(serde_json::json!({
            "ok": true,
            "detail": "already-at-target",
            "profilesRoot": old_path.display().to_string(),
        }));
    }

    // Refuse self-nesting across BOTH `/` and `\`
    if is_nested_path(&old_path, &new_path) {
        return Err(AppError::InvalidPath(
            "New root cannot be inside the current root (or vice versa).".into(),
        ));
    }

    fs::create_dir_all(&new_path)
        .map_err(|e| AppError::Message(format!("Cannot create new root: {e}")))?;

    let mut moved = Vec::new();
    let mut notes = Vec::new();

    if old_path.is_dir() {
        if is_link(&old_path) {
            notes.push("old root is already a link; only settings updated".to_string());
        } else {
            for ent in fs::read_dir(&old_path)?.flatten() {
                let src = ent.path();
                let name = ent.file_name();
                let name_s = name.to_string_lossy();
                if name_s == ".isolator-settings.json" {
                    continue;
                }
                let dst = new_path.join(&name);
                if dst.exists() || is_link(&dst) {
                    notes.push(format!("skip existing: {name_s}"));
                    continue;
                }

                // Prefer atomic rename (same volume); fallback to link-preserving copy tree
                match fs::rename(&src, &dst) {
                    Ok(()) => moved.push(name_s.to_string()),
                    Err(_) => {
                        if is_link(&src) || src.is_dir() {
                            copy_dir_preserving_links(&src, &dst)?;
                            wipe_path_safe(&src)?;
                            moved.push(format!("{name_s} (copied)"));
                        } else if src.is_file() {
                            fs::copy(&src, &dst)?;
                            let _ = fs::remove_file(&src);
                            moved.push(format!("{name_s} (file)"));
                        }
                    }
                }
            }

            if leave_junction_at_old {
                let _ = wipe_path_safe(&old_path);
                if let Some(parent) = old_path.parent() {
                    fs::create_dir_all(parent)?;
                }
                create_dir_link(&old_path, &new_path)?;
                notes.push(format!(
                    "left link: {} -> {}",
                    old_path.display(),
                    new_path.display()
                ));
            } else {
                let _ = fs::remove_dir(&old_path);
                notes.push("old root left without link (removed if empty)".into());
            }
        }
    } else {
        notes.push("old root did not exist; created new empty root".into());
    }

    let _ = ensure_root_gitignore(&new_path);

    // Persist setting LAST so subsequent calls resolve to the migrated root
    let mut settings = load_settings_with(resolver, engine_key).unwrap_or_default();
    settings.profiles_root = Some(new_path.display().to_string());
    save_settings_with(resolver, engine_key, settings)?;

    Ok(serde_json::json!({
        "ok": true,
        "oldRoot": old_path.display().to_string(),
        "profilesRoot": new_path.display().to_string(),
        "moved": moved,
        "notes": notes,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::create_profile_with;
    use crate::test_support::TempDir;

    #[test]
    fn set_profiles_root_rejects_self_nesting_on_unix_and_migrates_cleanly() {
        let tmp = TempDir::new("migrate-root");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let engine = get_engine("codex").unwrap();

        create_profile_with(&resolver, "codex", "alpha", false, false).unwrap();
        let old_root = resolver.profiles_root(&engine);

        // Nested child MUST be rejected for both set_profiles_root and set_profiles_base
        let nested = old_root.join("child");
        assert!(
            set_profiles_root_with(&resolver, "codex", nested.display().to_string(), true).is_err()
        );
        assert!(set_profiles_base_with(&resolver, nested.display().to_string(), true).is_err());
        assert!(
            !nested.exists(),
            "failed set_profiles_base must not create stray folder inside existing root"
        );
        assert!(
            set_profiles_base_with(&resolver, old_root.display().to_string(), true).is_err(),
            "base equal to an engine root must be rejected"
        );

        // Valid sibling migration with link left at old path
        let target_base = tmp.path().join("Relocated");
        let res =
            set_profiles_base_with(&resolver, target_base.display().to_string(), true).unwrap();
        assert_eq!(res["ok"], true);
        assert!(is_link(&old_root));
        assert!(target_base
            .join("CodexProfiles/alpha/config.toml")
            .is_file());
        assert!(target_base.join("CodexProfiles/.gitignore").is_file());
        assert_eq!(
            resolver.profiles_root(&engine),
            target_base.join("CodexProfiles")
        );
    }

    #[test]
    fn set_profiles_base_syncs_all_five_engines_and_moves_only_existing_roots() {
        let tmp = TempDir::new("migrate-all-five");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());

        // Populate codex, gemini, opencode, and qwen; leave claude unused
        create_profile_with(&resolver, "codex", "c1", false, false).unwrap();
        create_profile_with(&resolver, "gemini", "g1", false, false).unwrap();
        create_profile_with(&resolver, "opencode", "o1", false, false).unwrap();
        create_profile_with(&resolver, "qwen", "q1", false, false).unwrap();

        let target_base = tmp.path().join("AllProfiles");
        let res =
            set_profiles_base_with(&resolver, target_base.display().to_string(), true).unwrap();
        assert_eq!(res["ok"], true);
        assert_eq!(res["engines"].as_array().unwrap().len(), 5);

        // Existing engine roots were moved with nested files preserved
        assert!(target_base.join("CodexProfiles/c1/config.toml").is_file());
        assert!(target_base
            .join("GeminiProfiles/g1/.gemini/settings.json")
            .is_file());
        assert!(target_base
            .join("OpenCodeProfiles/o1/data/opencode/auth.json")
            .is_file());
        assert!(target_base.join("QwenProfiles/q1/.env").is_file());

        // Unused engine (claude) did not create a stray empty folder yet,
        // but resolves under AllProfiles/ClaudeProfiles automatically!
        assert!(!target_base.join("ClaudeProfiles").exists());
        let claude = get_engine("claude").unwrap();
        assert_eq!(
            resolver.profiles_root(&claude),
            target_base.join("ClaudeProfiles")
        );

        // Creating a claude profile now writes directly under AllProfiles/ClaudeProfiles
        create_profile_with(&resolver, "claude", "team", false, false).unwrap();
        assert!(target_base
            .join("ClaudeProfiles/team/settings.json")
            .is_file());
    }
}
