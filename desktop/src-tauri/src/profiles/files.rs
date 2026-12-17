//! Profile file I/O: reading, secret-guarded atomic saving, validation/masking re-exports,
//! working-directory validation, template stubbing, and filtered config/auth copying.

use crate::config::paths::{
    canonicalize_clean, join_rel_path, strip_verbatim_prefix, PathResolver,
};
use crate::engines::codex::sanitize_codex;
use crate::engines::secrets::{find_masked_secret_overwrite, write_secret_text, write_text};
use crate::engines::{get_engine, is_secret_file, stub_primary, stub_secondary};
use crate::error::{AppError, AppResult};
use crate::models::EngineInfo;
use crate::platform::fs_link::{is_link, write_file_atomic};
use crate::sessions::sqlite_guard::is_forbidden_shared_file;
use std::fs;
use std::path::{Path, PathBuf};

pub use crate::engines::secrets::mask_secret;
pub use crate::engines::validate_file;

/// Read a profile's primary (`"config"`) or secondary (`"auth"`) file.
pub fn read_profile_file(engine_key: &str, name: &str, which: &str) -> AppResult<String> {
    read_profile_file_with(&PathResolver::system(), engine_key, name, which)
}

pub fn read_profile_file_with(
    resolver: &PathResolver,
    engine_key: &str,
    name: &str,
    which: &str,
) -> AppResult<String> {
    let engine = get_engine(engine_key)?;
    let path = resolver.profile_path(&engine, name)?;
    if !path.is_dir() {
        return Err(AppError::ProfileNotFound {
            name: name.to_string(),
            path: path.display().to_string(),
        });
    }
    let file = profile_target_file(&engine, &path, which);
    if !file.is_file() {
        return Ok(String::new());
    }
    Ok(fs::read_to_string(file)?)
}

/// Atomically save a profile's primary (`"config"`) or secondary (`"auth"`) file,
/// guarding against masked-placeholder secret overwrites and sanitizing Codex configs.
pub fn save_profile_file(
    engine_key: &str,
    name: &str,
    which: &str,
    content: &str,
) -> AppResult<String> {
    save_profile_file_with(&PathResolver::system(), engine_key, name, which, content)
}

pub fn save_profile_file_with(
    resolver: &PathResolver,
    engine_key: &str,
    name: &str,
    which: &str,
    content: &str,
) -> AppResult<String> {
    let engine = get_engine(engine_key)?;
    let path = resolver.profile_path(&engine, name)?;
    if !path.is_dir() {
        return Err(AppError::ProfileNotFound {
            name: name.to_string(),
            path: path.display().to_string(),
        });
    }
    let file = profile_target_file(&engine, &path, which);
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    // Defense-in-depth: never allow masked `...` placeholders to overwrite real secrets on disk
    if file.is_file() {
        if let Ok(existing) = fs::read_to_string(&file) {
            if let Some(placeholder) = find_masked_secret_overwrite(&existing, content) {
                return Err(AppError::Message(format!(
                    "Refusing to overwrite real secret with masked placeholder ({placeholder}). Reveal secrets before saving."
                )));
            }
        }
    }
    let data = if which == "config" && engine.key == "codex" {
        sanitize_codex(content)
    } else {
        content.to_string()
    };
    if is_secret_file(&engine, which) || content_has_mcp(&data) {
        write_secret_text(&file, &data)?;
    } else {
        write_text(&file, &data)?;
    }
    Ok(file.display().to_string())
}

/// Validate and canonicalize an optional launch working directory (falling back to home if empty).
pub(crate) fn validate_work_dir(resolver: &PathResolver, raw_wd: &str) -> AppResult<String> {
    if raw_wd.is_empty() {
        return Ok(strip_verbatim_prefix(&resolver.resolve_work_dir(None)));
    }
    let p = PathBuf::from(raw_wd);
    if !p.is_dir() {
        return Err(AppError::InvalidWorkDir(format!(
            "Working directory does not exist or is not a folder:\n{raw_wd}\n\nPick a valid project path, or clear the field."
        )));
    }
    Ok(canonicalize_clean(&p).display().to_string())
}

fn profile_target_file(engine: &EngineInfo, profile_dir: &Path, which: &str) -> PathBuf {
    join_rel_path(
        profile_dir,
        if which == "config" {
            &engine.primary_file
        } else {
            &engine.secondary_file
        },
    )
}

pub(crate) fn is_sensitive_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == ".env"
        || lower.starts_with(".env.")
        || lower == "auth.json"
        || lower == ".credentials.json"
        || lower == "oauth_creds.json"
        || lower == "google_accounts.json"
        || lower == "opencode.json"
        || lower.contains("cred")
        || lower.contains("token")
}

/// Copy a file atomically into `dst`, enforcing `0600` on Unix when `sensitive` is `true`.
pub(crate) fn copy_file_atomic(src: &Path, dst: &Path, sensitive: bool) -> AppResult<()> {
    let bytes = fs::read(src)?;
    write_file_atomic(dst, &bytes, sensitive)
}

/// Recursively copy files from `src` to `dst`, skipping symlinks/junctions,
/// excluded directory names (case-insensitive), and SQLite runtime DBs.
pub(crate) fn copy_filtered_tree(src: &Path, dst: &Path, excluded_dirs: &[&str]) -> AppResult<()> {
    if !src.is_dir() || is_link(src) {
        return Ok(());
    }
    fs::create_dir_all(dst)?;
    for ent in fs::read_dir(src)?.flatten() {
        let p = ent.path();
        if is_link(&p) {
            continue;
        }
        let fname = ent.file_name().to_string_lossy().to_string();
        let lower = fname.to_ascii_lowercase();
        if p.is_dir() {
            if excluded_dirs.iter().any(|ex| lower == *ex) {
                continue;
            }
            copy_filtered_tree(&p, &dst.join(&fname), excluded_dirs)?;
        } else if p.is_file() {
            if is_forbidden_shared_file(&fname)
                || lower == ".profile-meta.json"
                || lower == ".session-view.json"
            {
                continue;
            }
            let target = dst.join(&fname);
            if is_sensitive_filename(&fname) {
                copy_file_atomic(&p, &target, true)?;
            } else {
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(&p, &target)?;
            }
        }
    }
    Ok(())
}

pub(crate) fn ensure_profile_stubs(engine: &EngineInfo, dst: &Path) -> AppResult<()> {
    let prim_dst = join_rel_path(dst, &engine.primary_file);
    let sec_dst = join_rel_path(dst, &engine.secondary_file);
    if !prim_dst.is_file() {
        if is_secret_file(engine, "config") {
            write_secret_text(&prim_dst, &stub_primary(engine))?;
        } else {
            write_text(&prim_dst, &stub_primary(engine))?;
        }
    }
    if !sec_dst.is_file() {
        write_secret_text(&sec_dst, &stub_secondary(engine))?;
    }
    Ok(())
}

pub(crate) fn content_has_mcp(data: &str) -> bool {
    data.contains("[mcp_servers") || data.contains("\"mcpServers\"") || data.contains("\"mcp\"")
}

fn is_restricted_file(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::symlink_metadata(path)
            .is_ok_and(|m| m.is_file() && (m.permissions().mode() & 0o077) == 0)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

pub(crate) fn copy_profile_files(
    engine: &EngineInfo,
    src: &Path,
    dst: &Path,
    force: bool,
) -> AppResult<()> {
    if !src.is_dir() {
        return Err(AppError::InvalidPath(format!(
            "Source directory not found: {}",
            src.display()
        )));
    }
    fs::create_dir_all(dst)?;

    let prim_src = join_rel_path(src, &engine.primary_file);
    let sec_src = join_rel_path(src, &engine.secondary_file);
    let prim_dst = join_rel_path(dst, &engine.primary_file);
    let sec_dst = join_rel_path(dst, &engine.secondary_file);

    if !force {
        if prim_dst.exists() {
            return Err(AppError::ProfileAlreadyExists(engine.primary_file.clone()));
        }
        if sec_dst.exists() {
            return Err(AppError::ProfileAlreadyExists(
                engine.secondary_file.clone(),
            ));
        }
    }

    if prim_src.is_file() {
        if engine.key == "codex" {
            let raw = fs::read_to_string(&prim_src)?;
            let sanitized = sanitize_codex(&raw);
            if content_has_mcp(&sanitized) || is_restricted_file(&prim_src) {
                write_secret_text(&prim_dst, &sanitized)?;
            } else {
                write_text(&prim_dst, &sanitized)?;
            }
        } else {
            copy_file_atomic(&prim_src, &prim_dst, true)?;
        }
    } else if engine.key == "claude" {
        write_secret_text(&prim_dst, &stub_primary(engine))?;
    }

    if sec_src.is_file() {
        copy_file_atomic(&sec_src, &sec_dst, true)?;
    } else if engine.key == "claude" {
        write_secret_text(&sec_dst, "{}\n")?;
    }

    if engine.key == "claude" {
        let local_src = src.join("settings.local.json");
        let local_dst = dst.join("settings.local.json");
        if local_src.is_file() {
            copy_file_atomic(&local_src, &local_dst, true)?;
        }
    }

    Ok(())
}

/// Duplicate config/auth files from an existing profile folder into `dst`,
/// strictly excluding sessions, caches, daemons, and SQLite DBs.
pub(crate) fn duplicate_profile_files(
    engine: &EngineInfo,
    src: &Path,
    dst: &Path,
) -> AppResult<()> {
    match engine.key.as_str() {
        "gemini" => {
            fs::create_dir_all(dst)?;
            let src_gemini = src.join(".gemini");
            let dst_gemini = dst.join(".gemini");
            if src_gemini.is_dir() {
                copy_filtered_tree(&src_gemini, &dst_gemini, &["tmp", "cache"])?;
            }
            ensure_profile_stubs(engine, dst)?;
            Ok(())
        }
        "opencode" => {
            fs::create_dir_all(dst)?;
            copy_filtered_tree(src, dst, &["data", "state", "tmp", "cache", "node_modules"])?;
            let auth_src = join_rel_path(src, &engine.secondary_file);
            if auth_src.is_file() {
                let auth_dst = join_rel_path(dst, &engine.secondary_file);
                copy_file_atomic(&auth_src, &auth_dst, true)?;
            }
            ensure_profile_stubs(engine, dst)?;
            Ok(())
        }
        "qwen" => {
            fs::create_dir_all(dst)?;
            copy_filtered_tree(src, dst, &["tmp", "daemon", "cache"])?;
            ensure_profile_stubs(engine, dst)?;
            Ok(())
        }
        _ => copy_profile_files(engine, src, dst, true),
    }
}
