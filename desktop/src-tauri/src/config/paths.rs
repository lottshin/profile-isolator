//! Cross-platform home directory, settings paths, profile path resolution, and path safety helpers.

use crate::config::{load_global_settings_with, load_settings_with};
use crate::error::{AppError, AppResult};
use crate::models::EngineInfo;
use crate::platform::fs_link::{is_link, write_file_atomic};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Settings live OUTSIDE profiles root so relocating profiles never loses settings.
pub const SETTINGS_DIR: &str = ".profile-isolator";
pub const GLOBAL_SETTINGS_FILE: &str = "global.json";
pub const ROOT_GITIGNORE_CONTENT: &str =
    "# Profile Isolator — do not commit credentials or local runtime DBs\n*\n";

/// Windows reserved device filenames (invalid on Windows, blocked across all OSes for portability).
const RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Resolves user home, env overrides, and profile directories.
/// Production uses [`PathResolver::system()`]; tests can isolate via `with_home`.
#[derive(Debug, Clone, Default)]
pub struct PathResolver {
    home_override: Option<PathBuf>,
    env_overrides: Option<HashMap<String, String>>,
}

impl PathResolver {
    pub fn system() -> Self {
        Self {
            home_override: None,
            env_overrides: None,
        }
    }

    #[cfg(test)]
    pub fn with_home(home: PathBuf) -> Self {
        Self {
            home_override: Some(home),
            env_overrides: Some(HashMap::new()),
        }
    }

    #[cfg(test)]
    pub fn with_env(mut self, key: impl Into<String>, val: impl Into<String>) -> Self {
        self.env_overrides
            .get_or_insert_with(HashMap::new)
            .insert(key.into(), val.into());
        self
    }

    pub fn home_dir(&self) -> PathBuf {
        if let Some(ref home) = self.home_override {
            return home.clone();
        }
        system_home_dir()
    }

    pub fn env_var(&self, key: &str) -> Option<String> {
        if let Some(ref overrides) = self.env_overrides {
            return overrides.get(key).cloned();
        }
        env::var(key).ok()
    }

    pub fn settings_dir(&self) -> PathBuf {
        self.home_dir().join(SETTINGS_DIR)
    }

    pub fn global_settings_path(&self) -> PathBuf {
        self.settings_dir().join(GLOBAL_SETTINGS_FILE)
    }

    pub fn engine_settings_path(&self, engine: &EngineInfo) -> PathBuf {
        self.settings_dir().join(format!("{}.json", engine.key))
    }

    pub fn profiles_root(&self, engine: &EngineInfo) -> PathBuf {
        // 1) Process environment variable (highest precedence)
        if let Some(v) = self.env_var(&engine.profiles_root_env) {
            let t = v.trim();
            if !t.is_empty() {
                return PathBuf::from(t);
            }
        }
        // 2) Shared parent base: {base}/CodexProfiles or {base}/ClaudeProfiles
        if let Ok(g) = load_global_settings_with(self) {
            if let Some(base) = g.profiles_base {
                let t = base.trim();
                if !t.is_empty() {
                    return PathBuf::from(t).join(&engine.profiles_dir_name);
                }
            }
        }
        // 3) Legacy per-engine override
        if let Ok(s) = load_settings_with(self, &engine.key) {
            if let Some(r) = s.profiles_root {
                let t = r.trim();
                if !t.is_empty() {
                    return PathBuf::from(t);
                }
            }
        }
        // 4) Default under user home
        self.home_dir().join(&engine.profiles_dir_name)
    }

    pub fn default_home(&self, engine: &EngineInfo) -> PathBuf {
        let p = join_rel_path(&self.home_dir(), &engine.default_home_name);
        canonicalize_clean(&p)
    }

    /// Resolve OpenCode's default data directory (`$XDG_DATA_HOME/opencode` or `~/.local/share/opencode`).
    pub fn opencode_default_data_dir(&self) -> PathBuf {
        if let Some(v) = self.env_var("XDG_DATA_HOME") {
            let t = v.trim();
            if !t.is_empty() {
                return canonicalize_clean(&PathBuf::from(t).join("opencode"));
            }
        }
        let p = self
            .home_dir()
            .join(".local")
            .join("share")
            .join("opencode");
        canonicalize_clean(&p)
    }

    /// Ordered candidate locations for OpenCode's default `auth.json`:
    /// 1. `$XDG_DATA_HOME/opencode/auth.json` (or `~/.local/share/opencode/auth.json`)
    /// 2. `~/.opencode/auth.json` (Windows / legacy fallback location)
    pub fn opencode_default_auth_candidates(&self) -> Vec<PathBuf> {
        let primary = self.opencode_default_data_dir().join("auth.json");
        let fallback = canonicalize_clean(&self.home_dir().join(".opencode").join("auth.json"));
        if same_path(&primary, &fallback) {
            vec![primary]
        } else {
            vec![primary, fallback]
        }
    }

    pub fn shared_session_home(&self, engine: &EngineInfo) -> PathBuf {
        if let Some(v) = self.env_var(&engine.shared_home_env) {
            let t = v.trim();
            if !t.is_empty() {
                return canonicalize_clean(Path::new(t));
            }
        }
        // Prefer an existing peer profile's linked session target (authoritative)
        if let Some(t) = self.discover_shared_home_from_profiles(engine) {
            return t;
        }
        self.default_home(engine)
    }

    fn discover_shared_home_from_profiles(&self, engine: &EngineInfo) -> Option<PathBuf> {
        let root = self.profiles_root(engine);
        let primary = engine.session_dirs.first()?;
        let rd = fs::read_dir(&root).ok()?;
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let name = p.file_name()?.to_string_lossy();
            if name.starts_with('.') || name.starts_with('_') {
                continue;
            }
            let link = join_rel_path(&p, primary);
            if !is_link(&link) {
                continue;
            }
            if let Ok(target) = dunce::canonicalize(&link) {
                if let Some(parent) = target.parent() {
                    return Some(parent.to_path_buf());
                }
            }
        }
        None
    }

    pub fn ensure_root(&self, engine: &EngineInfo) -> AppResult<PathBuf> {
        let root = self.profiles_root(engine);
        fs::create_dir_all(&root)?;
        Ok(root)
    }

    pub fn profile_path(&self, engine: &EngineInfo, name: &str) -> AppResult<PathBuf> {
        Ok(self.profiles_root(engine).join(safe_name(name)?))
    }

    pub fn resolve_work_dir(&self, preferred: Option<&str>) -> String {
        if let Some(p) = preferred {
            let t = p.trim();
            if !t.is_empty() && Path::new(t).is_dir() {
                return canonicalize_clean(Path::new(t)).display().to_string();
            }
        }
        // Do NOT use process cwd (often app bundle/install dir or System32 on GUI launch)
        self.home_dir().display().to_string()
    }
}

/// Ensure `<root>/.gitignore` exists when `root` is a directory so credentials and
/// local runtime databases are never accidentally committed. Never overwrites an existing file.
pub fn ensure_root_gitignore(root: &Path) -> AppResult<bool> {
    if !root.is_dir() {
        return Ok(false);
    }
    let gitignore = root.join(".gitignore");
    if gitignore.exists() || is_link(&gitignore) {
        return Ok(false);
    }
    write_file_atomic(&gitignore, ROOT_GITIGNORE_CONTENT.as_bytes(), false)?;
    Ok(true)
}

/// Native home directory resolution across Windows, macOS, and Linux.
pub fn system_home_dir() -> PathBuf {
    if let Some(home) = dirs::home_dir() {
        return home;
    }
    #[cfg(windows)]
    {
        env::var_os("USERPROFILE")
            .or_else(|| env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
    }
    #[cfg(not(windows))]
    {
        env::var_os("HOME")
            .or_else(|| env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
    }
}

/// Validate a profile folder name across Windows, macOS, and Linux.
pub fn safe_name(name: &str) -> AppResult<String> {
    let n = name.trim();
    if n.is_empty() {
        return Err(AppError::InvalidProfileName(
            "Profile name is empty.".into(),
        ));
    }
    if n == "." || n == ".." {
        return Err(AppError::InvalidProfileName(format!(
            "Invalid profile name '{n}'"
        )));
    }
    if n.starts_with('.') || n.starts_with('_') {
        return Err(AppError::InvalidProfileName(format!(
            "Profile name '{n}' cannot start with '.' or '_' (reserved for hidden/internal entries)."
        )));
    }
    if n.ends_with('.') || n.ends_with(' ') {
        return Err(AppError::InvalidProfileName(format!(
            "Profile name '{n}' cannot end with a dot or space."
        )));
    }
    if n.chars()
        .any(|c| r#"\/:*?"<>|"#.contains(c) || c.is_control())
    {
        return Err(AppError::InvalidProfileName(format!(
            "Invalid profile name '{n}' (contains forbidden characters)."
        )));
    }
    let stem = n.split('.').next().unwrap_or(n).to_ascii_uppercase();
    if RESERVED_NAMES.contains(&stem.as_str()) {
        return Err(AppError::InvalidProfileName(format!(
            "Invalid profile name '{n}' (reserved system name)."
        )));
    }
    Ok(n.to_string())
}

/// Strip Windows verbatim prefix `\\?\` or `//?/` if present.
pub fn strip_verbatim_prefix(s: &str) -> String {
    s.strip_prefix(r"\\?\")
        .or_else(|| s.strip_prefix("//?/"))
        .unwrap_or(s)
        .to_string()
}

/// Join a slash-separated relative path (e.g. `".gemini/settings.json"`, `".config/opencode"`)
/// onto `base` using native OS separators.
pub fn join_rel_path(base: &Path, rel: &str) -> PathBuf {
    let mut p = base.to_path_buf();
    for seg in rel.split('/') {
        if !seg.is_empty() {
            p.push(seg);
        }
    }
    p
}

/// Map a profile-relative session directory (e.g. `".gemini/tmp"`, `"sessions"`)
/// to its corresponding target inside `shared_home` (e.g. `~/.gemini/tmp`, `~/.codex/sessions`).
pub fn shared_session_dir(engine: &EngineInfo, shared_home: &Path, dirname: &str) -> PathBuf {
    let rel = if engine.key == "gemini" {
        dirname.strip_prefix(".gemini/").unwrap_or(dirname)
    } else {
        dirname
    };
    join_rel_path(shared_home, rel)
}

/// Canonicalize a path while stripping Windows `\\?\` verbatim prefixes.
/// When the target does not yet exist (e.g. a non-existent child under macOS `/var` -> `/private/var`),
/// canonicalizes its deepest existing ancestor and re-appends the remaining tail so `same_path`,
/// `is_nested_path`, and `is_within_dir` stay consistent across symlinked roots.
pub fn canonicalize_clean(path: &Path) -> PathBuf {
    if let Ok(c) = dunce::canonicalize(path) {
        return c;
    }
    let normalized = normalize_lexical(path);
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut cur = normalized.as_path();
    while let Some(parent) = cur.parent() {
        if let Some(name) = cur.file_name() {
            tail.push(name.to_os_string());
        }
        if parent.as_os_str().is_empty() {
            break;
        }
        if let Ok(mut canon_ancestor) = dunce::canonicalize(parent) {
            for seg in tail.into_iter().rev() {
                canon_ancestor.push(seg);
            }
            return canon_ancestor;
        }
        cur = parent;
    }
    PathBuf::from(strip_verbatim_prefix(&normalized.display().to_string()))
}

/// Lexically normalize path components (resolving `.` and `..`) without requiring existence.
pub fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp.as_os_str());
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Compare two filesystem paths using OS-appropriate case sensitivity.
pub fn same_path(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    let ca = canonicalize_clean(a);
    let cb = canonicalize_clean(b);
    if ca == cb {
        return true;
    }
    let na = normalize_lexical(&ca);
    let nb = normalize_lexical(&cb);
    #[cfg(any(windows, target_os = "macos"))]
    {
        normalize_cwd_key(&na.display().to_string()) == normalize_cwd_key(&nb.display().to_string())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        na == nb
    }
}

/// Check whether `a` is strictly inside `b` or `b` is strictly inside `a`.
/// Uses component-level `Path::starts_with` so both `/` and `\` work reliably without false prefix hits.
pub fn is_nested_path(a: &Path, b: &Path) -> bool {
    if same_path(a, b) {
        return false;
    }
    let na = normalize_lexical(&canonicalize_clean(a));
    let nb = normalize_lexical(&canonicalize_clean(b));
    #[cfg(any(windows, target_os = "macos"))]
    {
        let sa = normalize_cwd_key(&na.display().to_string());
        let sb = normalize_cwd_key(&nb.display().to_string());
        let sep = if cfg!(windows) { '\\' } else { '/' };
        let a_prefix = if sa.ends_with(sep) {
            sa.clone()
        } else {
            format!("{sa}{sep}")
        };
        let b_prefix = if sb.ends_with(sep) {
            sb.clone()
        } else {
            format!("{sb}{sep}")
        };
        sb.starts_with(&a_prefix) || sa.starts_with(&b_prefix)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        nb.starts_with(&na) || na.starts_with(&nb)
    }
}

/// Check if `candidate` is strictly inside (or equal to) `root`.
pub fn is_within_dir(candidate: &Path, root: &Path) -> bool {
    same_path(candidate, root) || {
        let nc = normalize_lexical(&canonicalize_clean(candidate));
        let nr = normalize_lexical(&canonicalize_clean(root));
        #[cfg(any(windows, target_os = "macos"))]
        {
            let sc = normalize_cwd_key(&nc.display().to_string());
            let sr = normalize_cwd_key(&nr.display().to_string());
            let sep = if cfg!(windows) { '\\' } else { '/' };
            let prefix = if sr.ends_with(sep) {
                sr
            } else {
                format!("{sr}{sep}")
            };
            sc.starts_with(&prefix)
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            nc.starts_with(&nr)
        }
    }
}

/// OS-aware normalization key for matching Codex session working directories.
pub fn normalize_cwd_key(path: &str) -> String {
    normalize_cwd_key_for_os(path, std::env::consts::OS)
}

/// Pure helper allowing cross-OS unit tests on any host.
pub(crate) fn normalize_cwd_key_for_os(path: &str, os: &str) -> String {
    let trimmed = strip_verbatim_prefix(path.trim());
    match os {
        "windows" => {
            let mut s = trimmed.replace('/', "\\");
            while s.ends_with('\\') && s.len() > 3 {
                s.pop();
            }
            s.to_ascii_lowercase()
        }
        "macos" => {
            let mut s = trimmed;
            while s.ends_with('/') && s.len() > 1 {
                s.pop();
            }
            s.to_ascii_lowercase()
        }
        _ => {
            // Linux / BSD: preserve exact case and `/` separator
            let mut s = trimmed;
            while s.ends_with('/') && s.len() > 1 {
                s.pop();
            }
            s
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_name_accepts_valid_names() {
        assert_eq!(safe_name("work").unwrap(), "work");
        assert_eq!(safe_name("  my-profile_2  ").unwrap(), "my-profile_2");
        assert_eq!(safe_name("团队-prod").unwrap(), "团队-prod");
    }

    #[test]
    fn safe_name_rejects_hidden_traversal_and_reserved() {
        for bad in [
            "",
            "   ",
            ".",
            "..",
            ".hidden",
            "_internal",
            "a/b",
            r"a\b",
            "foo:bar",
            "foo*",
            "CON",
            "nul.txt",
            "COM1",
            "trailing.",
            "a\nb",
        ] {
            assert!(safe_name(bad).is_err(), "expected error for '{bad}'");
        }
    }

    #[test]
    fn normalize_cwd_key_is_os_aware() {
        assert_eq!(
            normalize_cwd_key_for_os(r"\\?\C:\Users\Dev\Project\", "windows"),
            r"c:\users\dev\project"
        );
        assert_eq!(
            normalize_cwd_key_for_os("C:/Users/Dev/Project///", "windows"),
            r"c:\users\dev\project"
        );
        assert_eq!(normalize_cwd_key_for_os(r"C:\", "windows"), r"c:\");

        assert_eq!(
            normalize_cwd_key_for_os("/Users/Alice/Repo/", "macos"),
            "/users/alice/repo"
        );
        assert_eq!(normalize_cwd_key_for_os("/", "macos"), "/");

        // Linux preserves exact case
        assert_eq!(
            normalize_cwd_key_for_os("/home/alice/MyRepo/", "linux"),
            "/home/alice/MyRepo"
        );
        assert_ne!(
            normalize_cwd_key_for_os("/home/alice/MyRepo", "linux"),
            normalize_cwd_key_for_os("/home/alice/myrepo", "linux")
        );
        assert_eq!(normalize_cwd_key_for_os("/", "linux"), "/");
    }

    #[test]
    fn nesting_and_containment_checks() {
        assert!(is_nested_path(
            Path::new("/tmp/CodexProfiles"),
            Path::new("/tmp/CodexProfiles/sub")
        ));
        assert!(is_nested_path(
            Path::new("/tmp/CodexProfiles/sub"),
            Path::new("/tmp/CodexProfiles")
        ));
        // Sibling with shared string prefix must NOT be treated as nested
        assert!(!is_nested_path(
            Path::new("/tmp/CodexProfiles"),
            Path::new("/tmp/CodexProfiles2")
        ));
        assert!(is_within_dir(
            Path::new("/tmp/cache/work/.sandbox-bin"),
            Path::new("/tmp/cache")
        ));
        assert!(!is_within_dir(
            Path::new("/tmp/cache2/work"),
            Path::new("/tmp/cache")
        ));
    }
}
