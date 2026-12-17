//! Per-profile metadata stored in `<profile>/.profile-meta.json` alongside `sessionPolicy`:
//! a short display note and validated custom environment variables (`extraEnv`).

use super::lifecycle::profile_summary_with;
use crate::config::paths::PathResolver;
use crate::engines::dotenv::is_valid_env_key;
use crate::engines::get_engine;
use crate::error::{AppError, AppResult};
use crate::models::{ProfileMeta, ProfileSummary};
use crate::platform::fs_link::{is_link, write_file_atomic};
use crate::sessions::PROFILE_META_FILE;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::Mutex;

pub const MAX_NOTE_CHARS: usize = 120;
pub const MAX_EXTRA_ENV_ENTRIES: usize = 100;
pub const MAX_ENV_KEY_LEN: usize = 128;
pub const MAX_ENV_VAL_LEN: usize = 8192;

static META_LOCK: Mutex<()> = Mutex::new(());

/// Isolation and shell/interpreter hook environment variable names that profiles may never
/// override (checked case-insensitively).
pub const RESERVED_ENV_KEYS: &[&str] = &[
    // Engine homes (5)
    "CODEX_HOME",
    "CLAUDE_CONFIG_DIR",
    "GEMINI_CLI_HOME",
    "OPENCODE_CONFIG_DIR",
    "QWEN_HOME",
    // XDG directories (4)
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
    "XDG_CACHE_HOME",
    // Engine overrides (5)
    "OPENCODE_DB",
    "OPENCODE_CONFIG",
    "OPENCODE_CONFIG_CONTENT",
    "GEMINI_CLI_SYSTEM_SETTINGS_PATH",
    "QWEN_CODE_SYSTEM_SETTINGS_PATH",
    // Isolator roots and shared homes (10)
    "CODEX_PROFILES_ROOT",
    "CODEX_SHARED_HOME",
    "CLAUDE_PROFILES_ROOT",
    "CLAUDE_SHARED_HOME",
    "GEMINI_PROFILES_ROOT",
    "GEMINI_SHARED_HOME",
    "OPENCODE_PROFILES_ROOT",
    "OPENCODE_SHARED_HOME",
    "QWEN_PROFILES_ROOT",
    "QWEN_SHARED_HOME",
    // User home (2)
    "HOME",
    "USERPROFILE",
    // Shell and interpreter hooks (7)
    "BASH_ENV",
    "ENV",
    "ZDOTDIR",
    "PROMPT_COMMAND",
    "IFS",
    "COMSPEC",
    "PYTHONSTARTUP",
];

fn has_forbidden_control(s: &str) -> bool {
    s.chars().any(char::is_control)
}

pub fn is_reserved_env_key(key: &str) -> bool {
    let upper = key.trim().to_ascii_uppercase();
    upper.starts_with("LD_")
        || upper.starts_with("DYLD_")
        || RESERVED_ENV_KEYS.contains(&upper.as_str())
}

pub fn validate_note(raw: &str) -> AppResult<String> {
    if has_forbidden_control(raw) {
        return Err(AppError::InvalidSettings(
            "Profile note cannot contain control characters.".into(),
        ));
    }
    let trimmed = raw.trim();
    if trimmed.chars().count() > MAX_NOTE_CHARS {
        return Err(AppError::InvalidSettings(format!(
            "Profile note exceeds maximum length ({MAX_NOTE_CHARS} characters)."
        )));
    }
    Ok(trimmed.to_string())
}

pub fn validate_extra_env(raw: &BTreeMap<String, String>) -> AppResult<BTreeMap<String, String>> {
    if raw.len() > MAX_EXTRA_ENV_ENTRIES {
        return Err(AppError::InvalidSettings(format!(
            "Too many environment variables (maximum {MAX_EXTRA_ENV_ENTRIES})."
        )));
    }
    let mut cleaned = BTreeMap::new();
    let mut seen_lower = HashSet::with_capacity(raw.len());
    for (raw_key, val) in raw {
        if has_forbidden_control(raw_key) {
            return Err(AppError::InvalidSettings(
                "Environment variable name cannot contain control characters.".into(),
            ));
        }
        let key = raw_key.trim();
        if key.is_empty() || key.len() > MAX_ENV_KEY_LEN || !is_valid_env_key(key) {
            return Err(AppError::InvalidSettings(format!(
                "Invalid environment variable name '{key}' (expected [A-Za-z_][A-Za-z0-9_]{{0,127}})."
            )));
        }
        if is_reserved_env_key(key) {
            return Err(AppError::InvalidSettings(format!(
                "Environment variable '{key}' is reserved for profile isolation."
            )));
        }
        if !seen_lower.insert(key.to_ascii_lowercase()) {
            return Err(AppError::InvalidSettings(format!(
                "Duplicate environment variable '{key}' (names are matched case-insensitively)."
            )));
        }
        if has_forbidden_control(val) {
            return Err(AppError::InvalidSettings(format!(
                "Value for '{key}' cannot contain control characters."
            )));
        }
        if val.chars().count() > MAX_ENV_VAL_LEN {
            return Err(AppError::InvalidSettings(format!(
                "Value for '{key}' exceeds maximum length ({MAX_ENV_VAL_LEN} characters)."
            )));
        }
        cleaned.insert(key.to_string(), val.clone());
    }
    Ok(cleaned)
}

pub fn validate_profile_meta(
    note: &str,
    extra_env: &BTreeMap<String, String>,
) -> AppResult<ProfileMeta> {
    Ok(ProfileMeta {
        note: validate_note(note)?,
        extra_env: validate_extra_env(extra_env)?,
    })
}

/// Read `<profile>/.profile-meta.json` tolerantly, returning defaults on missing/malformed JSON
/// and stripping invalid, reserved, duplicate, overlong, or control-character entries.
pub fn read_profile_meta(profile_dir: &Path) -> ProfileMeta {
    if is_link(profile_dir) {
        return ProfileMeta::default();
    }
    let path = profile_dir.join(PROFILE_META_FILE);
    if !fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
        return ProfileMeta::default();
    }
    let Ok(raw) = fs::read_to_string(&path) else {
        return ProfileMeta::default();
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return ProfileMeta::default();
    };
    let Some(obj) = val.as_object() else {
        return ProfileMeta::default();
    };

    let note = obj
        .get("note")
        .and_then(|v| v.as_str())
        .and_then(|s| validate_note(s).ok())
        .unwrap_or_default();

    let mut extra_env = BTreeMap::new();
    let mut seen_lower = HashSet::new();
    if let Some(map) = obj.get("extraEnv").and_then(|v| v.as_object()) {
        for (raw_key, raw_val) in map {
            if extra_env.len() >= MAX_EXTRA_ENV_ENTRIES {
                break;
            }
            let Some(val) = raw_val.as_str() else {
                continue;
            };
            if has_forbidden_control(raw_key) || has_forbidden_control(val) {
                continue;
            }
            let key = raw_key.trim();
            if key.is_empty()
                || key.len() > MAX_ENV_KEY_LEN
                || !is_valid_env_key(key)
                || is_reserved_env_key(key)
            {
                continue;
            }
            if val.chars().count() > MAX_ENV_VAL_LEN {
                continue;
            }
            if !seen_lower.insert(key.to_ascii_lowercase()) {
                continue;
            }
            extra_env.insert(key.to_string(), val.to_string());
        }
    }

    ProfileMeta { note, extra_env }
}

/// Alias for [`read_profile_meta`], explicitly conveying that untrusted on-disk entries are sanitized.
pub fn read_profile_meta_validated(profile_dir: &Path) -> ProfileMeta {
    read_profile_meta(profile_dir)
}

/// Atomically read-modify-write `<profile>/.profile-meta.json` under an in-process mutex.
/// Rejects symlinked profile dirs or metadata files, returns an error on corrupt/non-object JSON
/// instead of silently wiping existing fields, and always writes with `0600` on Unix.
pub(crate) fn update_profile_meta_json<F>(profile_dir: &Path, mutate: F) -> AppResult<()>
where
    F: FnOnce(&mut serde_json::Map<String, serde_json::Value>),
{
    let _guard = META_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if is_link(profile_dir) {
        return Err(AppError::InvalidPath(format!(
            "Refusing to modify metadata inside symlinked profile directory: {}",
            profile_dir.display()
        )));
    }
    let path = profile_dir.join(PROFILE_META_FILE);
    let mut obj = match fs::symlink_metadata(&path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || is_link(&path) {
                return Err(AppError::InvalidPath(format!(
                    "Refusing to overwrite symlinked metadata file: {}",
                    path.display()
                )));
            }
            if !meta.is_file() {
                return Err(AppError::InvalidPath(format!(
                    "Profile metadata path is not a regular file: {}",
                    path.display()
                )));
            }
            let raw = fs::read_to_string(&path)?;
            let val: serde_json::Value = serde_json::from_str(&raw).map_err(|e| {
                AppError::InvalidSettings(format!(
                    "Malformed profile metadata ({}): {e}",
                    path.display()
                ))
            })?;
            val.as_object().cloned().ok_or_else(|| {
                AppError::InvalidSettings(format!(
                    "Profile metadata ({}) must be a JSON object.",
                    path.display()
                ))
            })?
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::Map::new(),
        Err(e) => return Err(AppError::from(e)),
    };

    mutate(&mut obj);
    let raw = serde_json::to_string_pretty(&serde_json::Value::Object(obj))?;
    write_file_atomic(&path, format!("{raw}\n").as_bytes(), true)
}

/// Persist `note` and `extraEnv` atomically into `<profile>/.profile-meta.json`, preserving
/// `sessionPolicy` and any unknown keys. Always enforces `0600` on Unix.
pub fn write_profile_meta(
    profile_dir: &Path,
    note: &str,
    extra_env: &BTreeMap<String, String>,
) -> AppResult<ProfileMeta> {
    let validated = validate_profile_meta(note, extra_env)?;
    update_profile_meta_json(profile_dir, |obj| {
        if validated.note.is_empty() {
            obj.remove("note");
        } else {
            obj.insert(
                "note".to_string(),
                serde_json::Value::String(validated.note.clone()),
            );
        }

        if validated.extra_env.is_empty() {
            obj.remove("extraEnv");
        } else {
            let mut env_obj = serde_json::Map::with_capacity(validated.extra_env.len());
            for (k, v) in &validated.extra_env {
                env_obj.insert(k.clone(), serde_json::Value::String(v.clone()));
            }
            obj.insert("extraEnv".to_string(), serde_json::Value::Object(env_obj));
        }
    })?;
    Ok(validated)
}

/// Copy `note` and `extraEnv` from `src` to `dst` when either is non-empty (used when duplicating a profile).
pub fn copy_profile_meta(src: &Path, dst: &Path) -> AppResult<()> {
    let meta = read_profile_meta(src);
    if !meta.note.is_empty() || !meta.extra_env.is_empty() {
        write_profile_meta(dst, &meta.note, &meta.extra_env)?;
    }
    Ok(())
}

pub fn get_profile_meta(engine_key: &str, name: &str) -> AppResult<ProfileMeta> {
    get_profile_meta_with(&PathResolver::system(), engine_key, name)
}

pub fn get_profile_meta_with(
    resolver: &PathResolver,
    engine_key: &str,
    name: &str,
) -> AppResult<ProfileMeta> {
    let engine = get_engine(engine_key)?;
    let path = resolver.profile_path(&engine, name)?;
    if is_link(&path) {
        return Err(AppError::InvalidPath(format!(
            "Refusing to read metadata from symlinked profile directory: {}",
            path.display()
        )));
    }
    if !path.is_dir() {
        return Err(AppError::ProfileNotFound {
            name: name.to_string(),
            path: path.display().to_string(),
        });
    }
    Ok(read_profile_meta(&path))
}

pub fn set_profile_meta(
    engine_key: &str,
    name: &str,
    note: &str,
    extra_env: BTreeMap<String, String>,
) -> AppResult<ProfileSummary> {
    set_profile_meta_with(&PathResolver::system(), engine_key, name, note, extra_env)
}

pub fn set_profile_meta_with(
    resolver: &PathResolver,
    engine_key: &str,
    name: &str,
    note: &str,
    extra_env: BTreeMap<String, String>,
) -> AppResult<ProfileSummary> {
    let engine = get_engine(engine_key)?;
    let path = resolver.profile_path(&engine, name)?;
    if is_link(&path) {
        return Err(AppError::InvalidPath(format!(
            "Refusing to modify metadata inside symlinked profile directory: {}",
            path.display()
        )));
    }
    if !path.is_dir() {
        return Err(AppError::ProfileNotFound {
            name: name.to_string(),
            path: path.display().to_string(),
        });
    }
    write_profile_meta(&path, note, &extra_env)?;
    Ok(profile_summary_with(resolver, &engine, &path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{copy_profile_with, create_profile_with, list_profiles_with};
    use crate::sessions::{read_explicit_session_policy, write_session_policy};
    use crate::test_support::TempDir;

    #[test]
    fn validates_notes_and_env_entries() {
        assert_eq!(validate_note("  team prod  ").unwrap(), "team prod");
        assert_eq!(validate_note(&"a".repeat(120)).unwrap().len(), 120);
        assert!(validate_note(&"a".repeat(121)).is_err());
        assert_eq!(
            validate_note(&"中".repeat(120)).unwrap().chars().count(),
            120
        );
        assert!(validate_note(&"中".repeat(121)).is_err());
        assert!(validate_note("line1\nline2").is_err());
        assert!(validate_note("line1\rline2").is_err());
        assert!(validate_note("a\0b").is_err());

        let mut ok_env = BTreeMap::new();
        ok_env.insert("  HTTPS_PROXY ".into(), "http://127.0.0.1:7890".into());
        ok_env.insert("_CUSTOM_1".into(), "value with spaces".into());
        let cleaned = validate_extra_env(&ok_env).unwrap();
        assert_eq!(
            cleaned.get("HTTPS_PROXY").map(String::as_str),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(
            cleaned.get("_CUSTOM_1").map(String::as_str),
            Some("value with spaces")
        );

        for bad_key in ["", "   ", "1BAD", "BAD-KEY", "BAD KEY", "BAD.KEY", "A\nB"] {
            let mut m = BTreeMap::new();
            m.insert(bad_key.into(), "1".into());
            assert!(
                validate_extra_env(&m).is_err(),
                "expected error for key '{bad_key}'"
            );
        }

        // Max key length 128
        let mut max_k = BTreeMap::new();
        max_k.insert("A".repeat(128), "1".into());
        assert!(validate_extra_env(&max_k).is_ok());
        let mut over_k = BTreeMap::new();
        over_k.insert("A".repeat(129), "1".into());
        assert!(validate_extra_env(&over_k).is_err());

        // Reserved isolation keys (case-insensitive)
        for &reserved in RESERVED_ENV_KEYS {
            for variant in [reserved.to_string(), reserved.to_ascii_lowercase()] {
                let mut m = BTreeMap::new();
                m.insert(variant.clone(), "/tmp/pwn".into());
                assert!(
                    validate_extra_env(&m).is_err(),
                    "expected reserved rejection for {variant}"
                );
            }
        }

        // Case-insensitive & trimmed duplicates
        let mut ci_dup = BTreeMap::new();
        ci_dup.insert("HTTP_PROXY".into(), "http://a".into());
        ci_dup.insert("http_proxy".into(), "http://b".into());
        assert!(validate_extra_env(&ci_dup).is_err());

        let mut trim_dup = BTreeMap::new();
        trim_dup.insert("FOO".into(), "1".into());
        trim_dup.insert(" FOO ".into(), "2".into());
        assert!(validate_extra_env(&trim_dup).is_err());

        // Control chars and length limit in values
        for bad_val in ["a\nb", "a\rb", "a\0b"] {
            let mut m = BTreeMap::new();
            m.insert("FOO".into(), bad_val.into());
            assert!(validate_extra_env(&m).is_err());
        }
        let mut over_val = BTreeMap::new();
        over_val.insert("FOO".into(), "x".repeat(MAX_ENV_VAL_LEN + 1));
        assert!(validate_extra_env(&over_val).is_err());

        // Max entries 100
        let mut too_many = BTreeMap::new();
        for i in 0..=MAX_EXTRA_ENV_ENTRIES {
            too_many.insert(format!("K_{i}"), "1".into());
        }
        assert!(validate_extra_env(&too_many).is_err());
    }

    #[test]
    fn write_preserves_unknown_keys_and_session_policy_keeps_0600() {
        let tmp = TempDir::new("meta-perms");
        let prof = tmp.path().join("work");
        fs::create_dir_all(&prof).unwrap();
        let meta_path = prof.join(PROFILE_META_FILE);
        fs::write(
            &meta_path,
            r#"{"sessionPolicy":"shared","customFlag":true}"#,
        )
        .unwrap();

        let mut env = BTreeMap::new();
        env.insert("HTTPS_PROXY".into(), "http://u:p@127.0.0.1:7890".into());
        write_profile_meta(&prof, "Primary", &env).unwrap();

        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&meta_path).unwrap()).unwrap();
        assert_eq!(raw["sessionPolicy"], "shared");
        assert_eq!(raw["customFlag"], true);
        assert_eq!(raw["note"], "Primary");
        assert_eq!(raw["extraEnv"]["HTTPS_PROXY"], "http://u:p@127.0.0.1:7890");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&meta_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        // Changing sessionPolicy must preserve extraEnv AND keep 0600!
        write_session_policy(&prof, "isolated").unwrap();
        assert_eq!(
            read_explicit_session_policy(&prof).as_deref(),
            Some("isolated")
        );
        let after = read_profile_meta(&prof);
        assert_eq!(after.note, "Primary");
        assert_eq!(after.extra_env.len(), 1);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&meta_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        // Clearing note & extraEnv removes those keys while keeping sessionPolicy & unknown keys
        write_profile_meta(&prof, "   ", &BTreeMap::new()).unwrap();
        let cleared: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&meta_path).unwrap()).unwrap();
        assert!(cleared.get("note").is_none());
        assert!(cleared.get("extraEnv").is_none());
        assert_eq!(cleared["sessionPolicy"], "isolated");
        assert_eq!(cleared["customFlag"], true);
    }

    #[test]
    fn read_profile_meta_strips_tampered_entries() {
        let tmp = TempDir::new("meta-tamper");
        let prof = tmp.path().join("work");
        fs::create_dir_all(&prof).unwrap();
        fs::write(
            prof.join(PROFILE_META_FILE),
            serde_json::json!({
                "note": "bad\nnote",
                "extraEnv": {
                    "CODEX_HOME": "/evil",
                    "xdg_data_home": "/evil2",
                    "1INVALID": "x",
                    "NL_VAL": "a\nb",
                    "NON_STR": 42,
                    "GOOD_VAR": "ok"
                }
            })
            .to_string(),
        )
        .unwrap();

        let meta = read_profile_meta_validated(&prof);
        assert_eq!(meta.note, "");
        assert_eq!(meta.extra_env.len(), 1);
        assert_eq!(
            meta.extra_env.get("GOOD_VAR").map(String::as_str),
            Some("ok")
        );
    }

    #[test]
    fn copy_profile_copies_meta_and_summary_hides_values() {
        let tmp = TempDir::new("meta-copy");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        create_profile_with(&resolver, "codex", "src", false, false).unwrap();

        let mut env = BTreeMap::new();
        env.insert("MY_API_KEY".into(), "sk-super-secret-value".into());
        env.insert("NO_PROXY".into(), "localhost".into());
        let summary = set_profile_meta_with(&resolver, "codex", "src", "Work key", env).unwrap();
        assert_eq!(summary.note, "Work key");
        assert_eq!(summary.extra_env_count, 2);
        let json = serde_json::to_string(&summary).unwrap();
        assert!(!json.contains("sk-super-secret-value"));
        assert!(!json.contains("MY_API_KEY"));

        let copied = copy_profile_with(&resolver, "codex", "src", Some("dst".into())).unwrap();
        let list = list_profiles_with(&resolver, "codex").unwrap();
        let dst_summary = list.iter().find(|p| p.name == copied).unwrap();
        assert_eq!(dst_summary.note, "Work key");
        assert_eq!(dst_summary.extra_env_count, 2);
        let dst_meta = get_profile_meta_with(&resolver, "codex", &copied).unwrap();
        assert_eq!(
            dst_meta.extra_env.get("MY_API_KEY").map(String::as_str),
            Some("sk-super-secret-value")
        );
    }

    #[test]
    fn reserved_keys_control_chars_corrupt_json_and_symlink_guards() {
        assert_eq!(RESERVED_ENV_KEYS.len(), 33);
        for key in [
            "LD_PRELOAD",
            "ld_library_path",
            "DYLD_INSERT_LIBRARIES",
            "dyld_framework_path",
            "BASH_ENV",
            "PROMPT_COMMAND",
            "PYTHONSTARTUP",
            "COMSPEC",
            "HOME",
            "USERPROFILE",
            "OPENCODE_DB",
            "CODEX_PROFILES_ROOT",
            "QWEN_SHARED_HOME",
        ] {
            assert!(is_reserved_env_key(key), "expected reserved: {key}");
        }
        for allowed in [
            "NODE_OPTIONS",
            "NODE_EXTRA_CA_CERTS",
            "NODE_TLS_REJECT_UNAUTHORIZED",
            "SSL_CERT_FILE",
        ] {
            assert!(!is_reserved_env_key(allowed), "expected allowed: {allowed}");
        }

        for ctrl in ["a\tb", "a\x15b", "a\x1bb", "a\x7fb", "a\u{0085}b"] {
            assert!(validate_note(ctrl).is_err());
            let mut m = BTreeMap::new();
            m.insert("FOO".into(), ctrl.into());
            assert!(validate_extra_env(&m).is_err());
        }

        let tmp = TempDir::new("meta-guards");
        let prof = tmp.path().join("p");
        fs::create_dir_all(&prof).unwrap();

        // Always writes 0600 on Unix even when extraEnv is empty
        write_profile_meta(&prof, "note only", &BTreeMap::new()).unwrap();
        let meta_path = prof.join(PROFILE_META_FILE);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&meta_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        // Corrupt or non-object JSON must fail instead of silently wiping
        fs::write(&meta_path, "{broken").unwrap();
        assert!(write_profile_meta(&prof, "x", &BTreeMap::new()).is_err());
        assert!(write_session_policy(&prof, "shared").is_err());
        assert_eq!(fs::read_to_string(&meta_path).unwrap(), "{broken");

        fs::write(&meta_path, "[1, 2, 3]").unwrap();
        assert!(write_profile_meta(&prof, "x", &BTreeMap::new()).is_err());
        assert_eq!(fs::read_to_string(&meta_path).unwrap(), "[1, 2, 3]");

        // Symlinked .profile-meta.json and symlinked profile dir rejected on Unix
        #[cfg(unix)]
        {
            let victim = tmp.path().join("victim.json");
            fs::write(&victim, "{\"keep\":true}\n").unwrap();
            fs::remove_file(&meta_path).unwrap();
            std::os::unix::fs::symlink(&victim, &meta_path).unwrap();
            assert!(write_profile_meta(&prof, "x", &BTreeMap::new()).is_err());
            assert!(write_session_policy(&prof, "shared").is_err());
            assert_eq!(read_explicit_session_policy(&prof), None);
            assert_eq!(fs::read_to_string(&victim).unwrap(), "{\"keep\":true}\n");

            let resolver = PathResolver::with_home(tmp.path().join("home"));
            let codex = get_engine("codex").unwrap();
            let root = resolver.ensure_root(&codex).unwrap();
            let real_dir = tmp.path().join("real");
            fs::create_dir_all(&real_dir).unwrap();
            std::os::unix::fs::symlink(&real_dir, root.join("linked")).unwrap();
            assert!(get_profile_meta_with(&resolver, "codex", "linked").is_err());
            assert!(
                set_profile_meta_with(&resolver, "codex", "linked", "hi", BTreeMap::new()).is_err()
            );
        }
    }
}
