//! Versioned profile backup & migration (redacted templates and AES-256-GCM encrypted archives).
//!
//! Only each engine's declared primary/secondary config/auth files (as regular non-symlink files),
//! explicit `sessionPolicy`, and sidebar order are exported. SQLite databases (`-wal`/`-shm`/
//! `-journal`), session directories, and cache directories are never included.

use crate::config::paths::{ensure_root_gitignore, join_rel_path, safe_name, PathResolver};
use crate::engines::codex::sanitize_codex;
use crate::engines::dotenv::{is_masked_dotenv_value, is_secret_env_key};
use crate::engines::secrets::{
    has_url_credentials, mask_env_secret_value, mask_secret, merge_redacted_secrets,
    redact_url_credentials, strip_masked_secrets, write_secret_text, write_text,
};
use crate::engines::{engines, get_engine, is_secret_file};
use crate::error::{AppError, AppResult};
use crate::models::{
    BackupConflict, BackupExportResult, BackupImportResult, BackupInspectResult, EngineInfo,
    ProfileMeta,
};
use crate::platform::fs_link::{is_link, write_file_atomic};
use crate::profiles::meta::{read_profile_meta, validate_profile_meta, write_profile_meta};
use crate::profiles::{list_profiles_with, set_profile_order_with};
use crate::sessions::{resolve_session_policy, write_session_policy};
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use pbkdf2::pbkdf2_hmac;
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const BACKUP_FORMAT: &str = "profile-isolator-backup";
const BACKUP_VERSION: u32 = 1;
const KDF_ALGORITHM: &str = "PBKDF2-HMAC-SHA256";
const CIPHER_ALGORITHM: &str = "AES-256-GCM";
const PBKDF2_ITERATIONS: u32 = 210_000;
const MIN_PBKDF2_ITERATIONS: u32 = 10_000;
const MAX_PBKDF2_ITERATIONS: u32 = 2_000_000;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const KEY_LEN: usize = 32;
const MIN_PASSPHRASE_LEN: usize = 8;
const MAX_BACKUP_BYTES: u64 = 20 * 1024 * 1024;
const BACKUP_AAD: &[u8] = b"profile-isolator-backup-v1";
const ORDER_FILE: &str = ".profile-order.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupEnvelope {
    format: String,
    version: u32,
    exported_at: String,
    app_version: String,
    mode: String, // "redacted" | "encrypted"
    profile_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    payload: Option<BackupPayload>,
    #[serde(skip_serializing_if = "Option::is_none")]
    kdf: Option<KdfParams>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cipher: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    nonce: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ciphertext: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KdfParams {
    algorithm: String,
    iterations: u32,
    salt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupPayload {
    engines: Vec<EngineBackup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EngineBackup {
    engine: String,
    #[serde(default)]
    order: Vec<String>,
    #[serde(default)]
    profiles: Vec<ProfileBackup>,
}

fn default_session_policy() -> String {
    "isolated".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProfileBackup {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    primary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    secondary: Option<String>,
    #[serde(default = "default_session_policy")]
    session_policy: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    note: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    extra_env: BTreeMap<String, String>,
}

/// Format Unix epoch seconds as UTC ISO-8601 (`YYYY-MM-DDTHH:MM:SSZ`) using Hinnant's civil-from-days.
fn format_unix_secs_iso8601(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn utc_now_iso8601() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix_secs_iso8601(secs)
}

fn load_order(root: &Path) -> Vec<String> {
    let p = root.join(ORDER_FILE);
    if !fs::symlink_metadata(&p).is_ok_and(|m| m.is_file()) {
        return Vec::new();
    }
    fs::read_to_string(&p)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .unwrap_or_default()
}

fn read_regular_file(path: &Path) -> AppResult<Option<String>> {
    if !fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
        return Ok(None);
    }
    Ok(Some(fs::read_to_string(path)?))
}

fn normalize_session_policy(engine: &EngineInfo, raw: &str) -> String {
    if engine.session_dirs.is_empty() {
        return "isolated".to_string();
    }
    match raw.trim() {
        "shared" => "shared".to_string(),
        "project-view" => {
            if engine.supports_project_view {
                "project-view".to_string()
            } else {
                "shared".to_string()
            }
        }
        _ => "isolated".to_string(),
    }
}

fn read_envelope(path: &str) -> AppResult<(String, BackupEnvelope)> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidPath("Backup path is empty.".into()));
    }
    let p = Path::new(trimmed);
    let meta = fs::metadata(p)
        .map_err(|_| AppError::InvalidPath(format!("Backup file not found: {}", p.display())))?;
    if !meta.is_file() {
        return Err(AppError::InvalidPath(format!(
            "Backup path is not a file: {}",
            p.display()
        )));
    }
    if meta.len() > MAX_BACKUP_BYTES {
        return Err(AppError::Message(
            "Backup file exceeds maximum supported size (20 MB).".into(),
        ));
    }

    let raw = fs::read(p)?;
    if raw.len() as u64 > MAX_BACKUP_BYTES {
        return Err(AppError::Message(
            "Backup file exceeds maximum supported size (20 MB).".into(),
        ));
    }

    let envelope: BackupEnvelope = serde_json::from_slice(&raw)
        .map_err(|_| AppError::Message("Invalid backup file (malformed JSON).".into()))?;

    if envelope.format != BACKUP_FORMAT {
        return Err(AppError::Message(format!(
            "Unsupported backup format '{}'.",
            envelope.format
        )));
    }
    if envelope.version != BACKUP_VERSION {
        return Err(AppError::Message(format!(
            "Unsupported backup version {}.",
            envelope.version
        )));
    }
    if !matches!(envelope.mode.as_str(), "redacted" | "encrypted") {
        return Err(AppError::Message(format!(
            "Unsupported backup mode '{}'.",
            envelope.mode
        )));
    }

    Ok((trimmed.to_string(), envelope))
}

fn decode_payload(envelope: &BackupEnvelope, passphrase: Option<&str>) -> AppResult<BackupPayload> {
    match envelope.mode.as_str() {
        "redacted" => envelope
            .payload
            .clone()
            .ok_or_else(|| AppError::Message("Backup file is missing its payload.".into())),
        "encrypted" => {
            let pass = passphrase.filter(|s| !s.is_empty()).ok_or_else(|| {
                AppError::Message("Passphrase is required to unlock backup.".into())
            })?;

            if envelope.cipher.as_deref() != Some(CIPHER_ALGORITHM) {
                return Err(AppError::Message("Unsupported backup cipher.".into()));
            }
            let kdf = envelope.kdf.as_ref().ok_or_else(|| {
                AppError::Message("Encrypted backup is missing KDF metadata.".into())
            })?;
            if kdf.algorithm != KDF_ALGORITHM {
                return Err(AppError::Message(
                    "Unsupported backup KDF algorithm.".into(),
                ));
            }
            if !(MIN_PBKDF2_ITERATIONS..=MAX_PBKDF2_ITERATIONS).contains(&kdf.iterations) {
                return Err(AppError::Message(
                    "Backup KDF iteration count is outside allowed bounds.".into(),
                ));
            }

            let salt = BASE64
                .decode(kdf.salt.as_bytes())
                .map_err(|_| AppError::Message("Corrupted backup file (invalid salt).".into()))?;
            if salt.len() != SALT_LEN {
                return Err(AppError::Message(
                    "Corrupted backup file (invalid salt length).".into(),
                ));
            }

            let nonce_b64 = envelope
                .nonce
                .as_deref()
                .ok_or_else(|| AppError::Message("Encrypted backup is missing nonce.".into()))?;
            let nonce_bytes = BASE64
                .decode(nonce_b64.as_bytes())
                .map_err(|_| AppError::Message("Corrupted backup file (invalid nonce).".into()))?;
            if nonce_bytes.len() != NONCE_LEN {
                return Err(AppError::Message(
                    "Corrupted backup file (invalid nonce length).".into(),
                ));
            }

            let ct_b64 = envelope.ciphertext.as_deref().ok_or_else(|| {
                AppError::Message("Encrypted backup is missing ciphertext.".into())
            })?;
            let ciphertext = BASE64.decode(ct_b64.as_bytes()).map_err(|_| {
                AppError::Message("Incorrect passphrase or corrupted backup file".into())
            })?;

            let mut key = [0u8; KEY_LEN];
            pbkdf2_hmac::<Sha256>(pass.as_bytes(), &salt, kdf.iterations, &mut key);
            let cipher = Aes256Gcm::new_from_slice(&key)
                .map_err(|_| AppError::Message("Failed to initialize cipher.".into()))?;
            key.fill(0);

            let plaintext = cipher
                .decrypt(
                    Nonce::from_slice(&nonce_bytes),
                    Payload {
                        msg: &ciphertext,
                        aad: BACKUP_AAD,
                    },
                )
                .map_err(|_| {
                    AppError::Message("Incorrect passphrase or corrupted backup file".into())
                })?;

            serde_json::from_slice::<BackupPayload>(&plaintext).map_err(|_| {
                AppError::Message("Corrupted backup file (invalid decrypted payload).".into())
            })
        }
        _ => Err(AppError::Message(format!(
            "Unsupported backup mode '{}'.",
            envelope.mode
        ))),
    }
}

fn validate_payload(payload: &BackupPayload, is_redacted: bool) -> AppResult<()> {
    let mut seen = HashSet::new();
    for eb in &payload.engines {
        let engine = get_engine(&eb.engine)?;
        for pb in &eb.profiles {
            let safe = safe_name(&pb.name)?;
            if !seen.insert((engine.key.clone(), safe.to_ascii_lowercase())) {
                return Err(AppError::Message(format!(
                    "Duplicate profile '{safe}' for engine '{}' inside backup.",
                    engine.key
                )));
            }
            let validated = validate_profile_meta(&pb.note, &pb.extra_env).map_err(|e| {
                AppError::Message(format!(
                    "Invalid metadata for profile '{safe}' ({}): {e}",
                    engine.key
                ))
            })?;
            if is_redacted
                && validated
                    .extra_env
                    .keys()
                    .any(|k| k.eq_ignore_ascii_case("NODE_OPTIONS"))
            {
                return Err(AppError::Message(format!(
                    "Profile '{safe}' ({}): NODE_OPTIONS is blocked in redacted backups for security; configure it manually or use NODE_EXTRA_CA_CERTS.",
                    engine.key
                )));
            }
        }
    }
    Ok(())
}

/// Export all profiles across all registered engines into a redacted or encrypted JSON backup.
pub fn export_backup(
    path: &str,
    mode: &str,
    passphrase: Option<&str>,
) -> AppResult<BackupExportResult> {
    export_backup_with(&PathResolver::system(), path, mode, passphrase)
}

pub fn export_backup_with(
    resolver: &PathResolver,
    path: &str,
    mode: &str,
    passphrase: Option<&str>,
) -> AppResult<BackupExportResult> {
    let trimmed_path = path.trim();
    if trimmed_path.is_empty() {
        return Err(AppError::InvalidPath("Backup path is empty.".into()));
    }
    if !matches!(mode, "redacted" | "encrypted") {
        return Err(AppError::InvalidSettings(format!(
            "Invalid backup mode '{mode}'. Expected 'redacted' or 'encrypted'."
        )));
    }

    let encrypted = mode == "encrypted";
    let pass_str = if encrypted {
        let p = passphrase.unwrap_or("");
        if p.trim().chars().count() < MIN_PASSPHRASE_LEN {
            return Err(AppError::InvalidSettings(format!(
                "Passphrase must be at least {MIN_PASSPHRASE_LEN} non-whitespace characters."
            )));
        }
        Some(p)
    } else {
        None
    };

    let mut engine_backups = Vec::new();
    let mut engine_counts = HashMap::new();
    let mut profile_count = 0usize;

    for engine in engines() {
        let root = resolver.profiles_root(&engine);
        let order = load_order(&root);
        let summaries = list_profiles_with(resolver, &engine.key)?;
        let mut profiles = Vec::with_capacity(summaries.len());

        for summary in summaries {
            let dir = resolver.profile_path(&engine, &summary.name)?;
            let mut primary = read_regular_file(&join_rel_path(&dir, &engine.primary_file))?;
            let mut secondary = read_regular_file(&join_rel_path(&dir, &engine.secondary_file))?;
            if !encrypted {
                primary = primary.map(|c| mask_secret(&engine.key, &c));
                secondary = secondary.map(|c| mask_secret(&engine.key, &c));
            }
            let session_policy = resolve_session_policy(&engine, &dir);
            let meta = read_profile_meta(&dir);
            let note = meta.note;
            let extra_env = if encrypted {
                meta.extra_env
            } else {
                meta.extra_env
                    .into_iter()
                    .map(|(k, v)| {
                        let out_v = if is_secret_env_key(&k) {
                            mask_env_secret_value(&v)
                        } else if has_url_credentials(&v) {
                            redact_url_credentials(&v)
                        } else {
                            v
                        };
                        (k, out_v)
                    })
                    .collect()
            };
            profiles.push(ProfileBackup {
                name: summary.name,
                primary,
                secondary,
                session_policy,
                note,
                extra_env,
            });
        }

        if !profiles.is_empty() {
            engine_counts.insert(engine.key.clone(), profiles.len());
            profile_count += profiles.len();
        }
        if !profiles.is_empty() || !order.is_empty() {
            engine_backups.push(EngineBackup {
                engine: engine.key,
                order,
                profiles,
            });
        }
    }

    let payload = BackupPayload {
        engines: engine_backups,
    };

    let envelope = if let Some(pass) = pass_str {
        let plaintext = serde_json::to_vec(&payload)?;
        let mut salt = [0u8; SALT_LEN];
        let mut nonce_bytes = [0u8; NONCE_LEN];
        OsRng.fill_bytes(&mut salt);
        OsRng.fill_bytes(&mut nonce_bytes);

        let mut key = [0u8; KEY_LEN];
        pbkdf2_hmac::<Sha256>(pass.as_bytes(), &salt, PBKDF2_ITERATIONS, &mut key);
        let cipher = Aes256Gcm::new_from_slice(&key)
            .map_err(|_| AppError::Message("Failed to initialize cipher.".into()))?;
        key.fill(0);

        let ciphertext = cipher
            .encrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload {
                    msg: &plaintext,
                    aad: BACKUP_AAD,
                },
            )
            .map_err(|_| AppError::Message("Failed to encrypt backup payload.".into()))?;

        BackupEnvelope {
            format: BACKUP_FORMAT.into(),
            version: BACKUP_VERSION,
            exported_at: utc_now_iso8601(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            mode: mode.into(),
            profile_count,
            payload: None,
            kdf: Some(KdfParams {
                algorithm: KDF_ALGORITHM.into(),
                iterations: PBKDF2_ITERATIONS,
                salt: BASE64.encode(salt),
            }),
            cipher: Some(CIPHER_ALGORITHM.into()),
            nonce: Some(BASE64.encode(nonce_bytes)),
            ciphertext: Some(BASE64.encode(ciphertext)),
        }
    } else {
        BackupEnvelope {
            format: BACKUP_FORMAT.into(),
            version: BACKUP_VERSION,
            exported_at: utc_now_iso8601(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            mode: mode.into(),
            profile_count,
            payload: Some(payload),
            kdf: None,
            cipher: None,
            nonce: None,
            ciphertext: None,
        }
    };

    let serialized = format!("{}\n", serde_json::to_string_pretty(&envelope)?);
    let bytes = serialized.len() as u64;
    write_file_atomic(Path::new(trimmed_path), serialized.as_bytes(), encrypted)?;

    Ok(BackupExportResult {
        path: trimmed_path.to_string(),
        mode: mode.to_string(),
        profile_count,
        engine_counts,
        bytes,
    })
}

/// Inspect a backup file and list per-engine counts and conflicts with existing profiles.
pub fn inspect_backup(path: &str, passphrase: Option<&str>) -> AppResult<BackupInspectResult> {
    inspect_backup_with(&PathResolver::system(), path, passphrase)
}

pub fn inspect_backup_with(
    resolver: &PathResolver,
    path: &str,
    passphrase: Option<&str>,
) -> AppResult<BackupInspectResult> {
    let (clean_path, envelope) = read_envelope(path)?;

    if envelope.mode == "encrypted" && passphrase.is_none_or(str::is_empty) {
        return Ok(BackupInspectResult {
            path: clean_path,
            mode: envelope.mode,
            needs_passphrase: true,
            exported_at: Some(envelope.exported_at),
            app_version: Some(envelope.app_version),
            profile_count: envelope.profile_count,
            engine_counts: HashMap::new(),
            conflicts: Vec::new(),
        });
    }

    let payload = decode_payload(&envelope, passphrase)?;
    validate_payload(&payload, envelope.mode == "redacted")?;

    let mut engine_counts: HashMap<String, usize> = HashMap::new();
    let mut conflicts = Vec::new();
    let mut profile_count = 0usize;

    for eb in &payload.engines {
        let engine = get_engine(&eb.engine)?;
        let root = resolver.profiles_root(&engine);
        for pb in &eb.profiles {
            let safe = safe_name(&pb.name)?;
            *engine_counts.entry(engine.key.clone()).or_insert(0) += 1;
            profile_count += 1;
            let dest = root.join(&safe);
            if dest.exists() || is_link(&dest) {
                conflicts.push(BackupConflict {
                    engine: engine.key.clone(),
                    name: safe,
                });
            }
        }
    }

    Ok(BackupInspectResult {
        path: clean_path,
        mode: envelope.mode,
        needs_passphrase: false,
        exported_at: Some(envelope.exported_at),
        app_version: Some(envelope.app_version),
        profile_count,
        engine_counts,
        conflicts,
    })
}

fn write_backup_file(
    engine: &EngineInfo,
    profile_dir: &Path,
    which: &str,
    content: &str,
    is_redacted: bool,
) -> AppResult<()> {
    let rel = if which == "config" {
        &engine.primary_file
    } else {
        &engine.secondary_file
    };
    let target = join_rel_path(profile_dir, rel);
    if is_link(&target) {
        return Err(AppError::InvalidPath(format!(
            "Refusing to overwrite symlinked file: {}",
            target.display()
        )));
    }
    let resolved = if is_redacted {
        if target.is_file() {
            if let Ok(existing) = fs::read_to_string(&target) {
                match merge_redacted_secrets(&engine.key, which, &existing, content) {
                    Some(merged) => merged,
                    None => return Ok(()),
                }
            } else {
                strip_masked_secrets(&engine.key, which, content)
            }
        } else {
            strip_masked_secrets(&engine.key, which, content)
        }
    } else {
        content.to_string()
    };
    let data = if which == "config" && engine.key == "codex" {
        sanitize_codex(&resolved)
    } else {
        resolved
    };
    if is_secret_file(engine, which) || crate::profiles::files::content_has_mcp(&data) {
        write_secret_text(&target, &data)
    } else {
        write_text(&target, &data)
    }
}

fn is_masked_extra_env_entry(key: &str, val: &str) -> bool {
    (is_secret_env_key(key) && is_masked_dotenv_value(val)) || val.contains("://***:***@")
}

fn resolve_and_write_backup_meta(
    dir: &Path,
    pb: &ProfileBackup,
    existing_meta: &ProfileMeta,
    is_overwrite: bool,
    is_redacted: bool,
) -> AppResult<()> {
    let validated = validate_profile_meta(&pb.note, &pb.extra_env)?;
    let resolved_env = if is_redacted {
        let mut out = BTreeMap::new();
        for (k, v) in validated.extra_env {
            let is_masked = is_masked_extra_env_entry(&k, &v);
            if is_masked {
                if is_overwrite {
                    let local_entry = existing_meta.extra_env.get_key_value(&k).or_else(|| {
                        existing_meta
                            .extra_env
                            .iter()
                            .find(|(ek, _)| ek.eq_ignore_ascii_case(&k))
                    });
                    if let Some((ek, real)) = local_entry {
                        if !real.is_empty() && !is_masked_extra_env_entry(ek, real) {
                            out.insert(ek.clone(), real.clone());
                        }
                    }
                }
            } else {
                out.insert(k, v);
            }
        }
        out
    } else {
        validated.extra_env
    };

    let local_had_meta =
        is_overwrite && (!existing_meta.note.is_empty() || !existing_meta.extra_env.is_empty());
    if !validated.note.is_empty() || !resolved_env.is_empty() || local_had_meta {
        write_profile_meta(dir, &validated.note, &resolved_env)?;
    }
    Ok(())
}

/// Import profiles from a backup file using `conflict_mode` (`"skip"` or `"overwrite"`).
pub fn import_backup(
    path: &str,
    passphrase: Option<&str>,
    conflict_mode: &str,
) -> AppResult<BackupImportResult> {
    import_backup_with(&PathResolver::system(), path, passphrase, conflict_mode)
}

pub fn import_backup_with(
    resolver: &PathResolver,
    path: &str,
    passphrase: Option<&str>,
    conflict_mode: &str,
) -> AppResult<BackupImportResult> {
    if !matches!(conflict_mode, "skip" | "overwrite") {
        return Err(AppError::InvalidSettings(format!(
            "Invalid conflict mode '{conflict_mode}'. Expected 'skip' or 'overwrite'."
        )));
    }

    let (_clean_path, envelope) = read_envelope(path)?;
    let is_redacted = envelope.mode == "redacted";
    let payload = decode_payload(&envelope, passphrase)?;
    // Validate every engine key and profile name upfront before writing anything to disk
    validate_payload(&payload, is_redacted)?;
    let mut imported = 0usize;
    let mut overwritten = 0usize;
    let mut skipped = 0usize;
    let mut engine_counts: HashMap<String, usize> = HashMap::new();

    for eb in &payload.engines {
        if eb.profiles.is_empty() && eb.order.is_empty() {
            continue;
        }
        let engine = get_engine(&eb.engine)?;
        let root = if eb.profiles.is_empty() {
            let existing_root = resolver.profiles_root(&engine);
            if !existing_root.is_dir() {
                continue;
            }
            existing_root
        } else {
            let created = resolver.ensure_root(&engine)?;
            let _ = ensure_root_gitignore(&created);
            created
        };

        for pb in &eb.profiles {
            let safe = safe_name(&pb.name)?;
            let dir = root.join(&safe);
            let policy = normalize_session_policy(&engine, &pb.session_policy);
            let exists = dir.exists() || is_link(&dir);

            if exists {
                if conflict_mode == "skip" {
                    skipped += 1;
                    continue;
                }
                if is_link(&dir) || !dir.is_dir() {
                    return Err(AppError::InvalidPath(format!(
                        "Cannot overwrite non-directory profile entry: {}",
                        dir.display()
                    )));
                }
                let existing_meta = read_profile_meta(&dir);
                if let Some(ref content) = pb.primary {
                    write_backup_file(&engine, &dir, "config", content, is_redacted)?;
                }
                if let Some(ref content) = pb.secondary {
                    write_backup_file(&engine, &dir, "auth", content, is_redacted)?;
                }
                write_session_policy(&dir, &policy)?;
                resolve_and_write_backup_meta(&dir, pb, &existing_meta, true, is_redacted)?;
                overwritten += 1;
                *engine_counts.entry(engine.key.clone()).or_insert(0) += 1;
            } else {
                fs::create_dir_all(&dir)?;
                if let Some(ref content) = pb.primary {
                    write_backup_file(&engine, &dir, "config", content, is_redacted)?;
                }
                if let Some(ref content) = pb.secondary {
                    write_backup_file(&engine, &dir, "auth", content, is_redacted)?;
                }
                // Persist policy metadata without force-creating shared links on import
                write_session_policy(&dir, &policy)?;
                resolve_and_write_backup_meta(
                    &dir,
                    pb,
                    &ProfileMeta::default(),
                    false,
                    is_redacted,
                )?;
                let _ = super::apply_sandbox_cache_if_configured_with(resolver, &engine.key, &safe);
                imported += 1;
                *engine_counts.entry(engine.key.clone()).or_insert(0) += 1;
            }
        }

        if !eb.order.is_empty() {
            let existing_order = load_order(&root);
            let mut merged = existing_order.clone();
            let mut seen: HashSet<String> = existing_order.iter().cloned().collect();
            for entry in &eb.order {
                let Ok(safe) = safe_name(entry) else {
                    continue;
                };
                if root.join(&safe).is_dir() && seen.insert(safe.clone()) {
                    merged.push(safe);
                }
            }
            if merged != existing_order && !merged.is_empty() {
                set_profile_order_with(resolver, &engine.key, merged)?;
            }
        }
    }

    Ok(BackupImportResult {
        imported,
        overwritten,
        skipped,
        engine_counts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{create_profile_with, read_profile_file_with, save_profile_file_with};
    use crate::sessions::read_explicit_session_policy;
    use crate::test_support::TempDir;

    fn seed_sample_profiles(resolver: &PathResolver) {
        create_profile_with(resolver, "codex", "work", false, false).unwrap();
        save_profile_file_with(resolver, "codex", "work", "config", "model = \"gpt-5.4\"\n")
            .unwrap();
        save_profile_file_with(
            resolver,
            "codex",
            "work",
            "auth",
            "{\n  \"OPENAI_API_KEY\": \"sk-live-secret-1234567890\"\n}\n",
        )
        .unwrap();
        // Add runtime files that MUST NEVER be exported
        let codex = get_engine("codex").unwrap();
        let work_dir = resolver.profile_path(&codex, "work").unwrap();
        fs::write(work_dir.join("state_5.sqlite"), "SECRET_SQLITE_BYTES").unwrap();
        fs::write(work_dir.join("state_5.sqlite-wal"), "SECRET_WAL_BYTES").unwrap();
        fs::create_dir_all(work_dir.join("sessions")).unwrap();
        fs::write(work_dir.join("sessions/r1.jsonl"), "SECRET_SESSION_LINE").unwrap();

        create_profile_with(resolver, "claude", "team", false, false).unwrap();
        save_profile_file_with(
            resolver,
            "claude",
            "team",
            "config",
            "{\n  \"env\": {\n    \"ANTHROPIC_API_KEY\": \"sk-ant-super-secret-9999\",\n    \"ANTHROPIC_MODEL\": \"claude-sonnet-4-6\"\n  }\n}\n",
        )
        .unwrap();

        create_profile_with(resolver, "gemini", "gem", false, false).unwrap();
        save_profile_file_with(
            resolver,
            "gemini",
            "gem",
            "auth",
            "GEMINI_API_KEY=AIzaSyVerySecretKey8888\nGOOGLE_GEMINI_BASE_URL=https://proxy.gem.dev\n",
        )
        .unwrap();

        set_profile_order_with(resolver, "codex", vec!["work".into()]).unwrap();
    }

    #[test]
    fn format_unix_secs_iso8601_handles_epoch_and_leap_day() {
        assert_eq!(format_unix_secs_iso8601(0), "1970-01-01T00:00:00Z");
        // 2024-02-29T23:59:59Z
        assert_eq!(
            format_unix_secs_iso8601(1_709_251_199),
            "2024-02-29T23:59:59Z"
        );
        // 2024-03-01T00:00:00Z
        assert_eq!(
            format_unix_secs_iso8601(1_709_251_200),
            "2024-03-01T00:00:00Z"
        );
    }

    #[test]
    fn redacted_export_masks_all_secrets_and_excludes_runtime_data() {
        let tmp = TempDir::new("backup-redacted");
        let resolver = PathResolver::with_home(tmp.path().join("home"));
        seed_sample_profiles(&resolver);

        let out = tmp.path().join("backup-redacted.json");
        let out_str = out.display().to_string();
        let res = export_backup_with(&resolver, &out_str, "redacted", None).unwrap();
        assert_eq!(res.mode, "redacted");
        assert_eq!(res.profile_count, 3);
        assert_eq!(res.engine_counts.get("codex"), Some(&1));
        assert_eq!(res.engine_counts.get("claude"), Some(&1));
        assert_eq!(res.engine_counts.get("gemini"), Some(&1));
        assert!(res.bytes > 0);

        let raw = fs::read_to_string(&out).unwrap();
        assert!(!raw.contains("sk-live-secret-1234567890"));
        assert!(!raw.contains("sk-ant-super-secret-9999"));
        assert!(!raw.contains("AIzaSyVerySecretKey8888"));
        assert!(!raw.contains("SECRET_SQLITE_BYTES"));
        assert!(!raw.contains("SECRET_WAL_BYTES"));
        assert!(!raw.contains("SECRET_SESSION_LINE"));
        assert!(raw.contains("sk-l..."));
        assert!(raw.contains("sk-a..."));
        assert!(raw.contains("AIza..."));
        assert!(raw.contains("https://proxy.gem.dev"));
        assert!(raw.contains("gpt-5.4"));
    }

    #[test]
    fn encrypted_round_trip_inspect_wrong_passphrase_and_tamper_detection() {
        let tmp = TempDir::new("backup-encrypted");
        let src = PathResolver::with_home(tmp.path().join("src"));
        let dst = PathResolver::with_home(tmp.path().join("dst"));
        seed_sample_profiles(&src);

        let out = tmp.path().join("backup-enc.json");
        let out_str = out.display().to_string();

        // Short & whitespace passphrases must be rejected
        assert!(export_backup_with(&src, &out_str, "encrypted", Some("short")).is_err());
        assert!(export_backup_with(&src, &out_str, "encrypted", Some("1234567")).is_err());
        assert!(export_backup_with(&src, &out_str, "encrypted", Some("        ")).is_err());
        assert!(export_backup_with(&src, &out_str, "encrypted", None).is_err());

        let pass = "correct-horse-battery";
        let res = export_backup_with(&src, &out_str, "encrypted", Some(pass)).unwrap();
        assert_eq!(res.mode, "encrypted");
        assert_eq!(res.profile_count, 3);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&out).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        // Ciphertext file must not contain raw plaintext secrets
        let raw = fs::read_to_string(&out).unwrap();
        assert!(!raw.contains("sk-live-secret-1234567890"));
        assert!(!raw.contains("gpt-5.4"));

        // Inspect without passphrase -> needs_passphrase = true
        let locked = inspect_backup_with(&dst, &out_str, None).unwrap();
        assert!(locked.needs_passphrase);
        assert_eq!(locked.mode, "encrypted");
        assert_eq!(locked.profile_count, 3);
        assert!(locked.engine_counts.is_empty());
        assert!(locked.conflicts.is_empty());

        // Wrong passphrase -> clean error
        let wrong = inspect_backup_with(&dst, &out_str, Some("wrong-passphrase")).unwrap_err();
        assert!(wrong
            .to_string()
            .contains("Incorrect passphrase or corrupted backup file"));

        // Inspect with right passphrase
        let unlocked = inspect_backup_with(&dst, &out_str, Some(pass)).unwrap();
        assert!(!unlocked.needs_passphrase);
        assert_eq!(unlocked.profile_count, 3);
        assert!(unlocked.conflicts.is_empty());

        // Import into clean destination restores exact secrets & isolated policy
        let imp = import_backup_with(&dst, &out_str, Some(pass), "skip").unwrap();
        assert_eq!(imp.imported, 3);
        assert_eq!(imp.overwritten, 0);
        assert_eq!(imp.skipped, 0);
        assert_eq!(
            read_profile_file_with(&dst, "codex", "work", "auth").unwrap(),
            "{\n  \"OPENAI_API_KEY\": \"sk-live-secret-1234567890\"\n}\n"
        );
        let codex = get_engine("codex").unwrap();
        let dst_work = dst.profile_path(&codex, "work").unwrap();
        assert!(!is_link(&dst_work.join("sessions")));
        assert_eq!(
            read_explicit_session_policy(&dst_work).as_deref(),
            Some("isolated")
        );

        // Tampered ciphertext must fail AEAD verification
        let mut env: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let ct = env["ciphertext"].as_str().unwrap().to_string();
        let mut ct_bytes = BASE64.decode(ct).unwrap();
        ct_bytes[0] ^= 0xFF;
        env["ciphertext"] = serde_json::Value::String(BASE64.encode(ct_bytes));
        let tampered = tmp.path().join("tampered.json");
        fs::write(&tampered, serde_json::to_vec(&env).unwrap()).unwrap();
        let err =
            inspect_backup_with(&dst, &tampered.display().to_string(), Some(pass)).unwrap_err();
        assert!(err
            .to_string()
            .contains("Incorrect passphrase or corrupted backup file"));
    }

    #[test]
    fn import_skip_vs_overwrite_and_redacted_preserves_existing_real_key() {
        let tmp = TempDir::new("backup-conflicts");
        let src = PathResolver::with_home(tmp.path().join("src"));
        let dst = PathResolver::with_home(tmp.path().join("dst"));

        create_profile_with(&src, "codex", "work", false, false).unwrap();
        save_profile_file_with(&src, "codex", "work", "config", "model = \"gpt-5.5\"\n").unwrap();
        save_profile_file_with(
            &src,
            "codex",
            "work",
            "auth",
            "{\n  \"OPENAI_API_KEY\": \"sk-live-secret-1234567890\"\n}\n",
        )
        .unwrap();
        create_profile_with(&src, "codex", "extra", false, false).unwrap();

        let redacted_path = tmp.path().join("redacted.json").display().to_string();
        export_backup_with(&src, &redacted_path, "redacted", None).unwrap();

        // Destination already has `work` with an older model and the real API key
        create_profile_with(&dst, "codex", "work", false, false).unwrap();
        save_profile_file_with(&dst, "codex", "work", "config", "model = \"gpt-5.4\"\n").unwrap();
        save_profile_file_with(
            &dst,
            "codex",
            "work",
            "auth",
            "{\n  \"OPENAI_API_KEY\": \"sk-live-secret-1234567890\"\n}\n",
        )
        .unwrap();

        let inspected = inspect_backup_with(&dst, &redacted_path, None).unwrap();
        assert_eq!(
            inspected.conflicts,
            vec![BackupConflict {
                engine: "codex".into(),
                name: "work".into(),
            }]
        );

        // Skip mode imports `extra` and leaves `work` untouched
        let skipped = import_backup_with(&dst, &redacted_path, None, "skip").unwrap();
        assert_eq!(skipped.imported, 1);
        assert_eq!(skipped.skipped, 1);
        assert_eq!(skipped.overwritten, 0);
        assert_eq!(
            read_profile_file_with(&dst, "codex", "work", "config").unwrap(),
            "model = \"gpt-5.4\"\n"
        );

        // Overwrite mode updates `config.toml` while preserving the existing real key in `auth.json`
        let overwritten = import_backup_with(&dst, &redacted_path, None, "overwrite").unwrap();
        assert_eq!(overwritten.imported, 0);
        assert_eq!(overwritten.overwritten, 2);
        assert_eq!(overwritten.skipped, 0);
        assert_eq!(
            read_profile_file_with(&dst, "codex", "work", "config").unwrap(),
            "model = \"gpt-5.5\"\n"
        );
        assert_eq!(
            read_profile_file_with(&dst, "codex", "work", "auth").unwrap(),
            "{\n  \"OPENAI_API_KEY\": \"sk-live-secret-1234567890\"\n}\n"
        );

        // Even after rotating the local key to a completely different prefix and formatting,
        // overwriting with the older redacted backup must still keep the new real key.
        save_profile_file_with(
            &dst,
            "codex",
            "work",
            "auth",
            "{\"OPENAI_API_KEY\":\"or-v1-rotated-9999999\"}\n",
        )
        .unwrap();
        create_profile_with(&src, "gemini", "gem", false, false).unwrap();
        save_profile_file_with(
            &src,
            "gemini",
            "gem",
            "auth",
            "GEMINI_API_KEY=AIzaOldKey111111\n",
        )
        .unwrap();
        let redacted_path_2 = tmp.path().join("redacted2.json").display().to_string();
        export_backup_with(&src, &redacted_path_2, "redacted", None).unwrap();
        create_profile_with(&dst, "gemini", "gem", false, false).unwrap();
        save_profile_file_with(
            &dst,
            "gemini",
            "gem",
            "auth",
            "GEMINI_API_KEY=GOOGNewRotated999999\n",
        )
        .unwrap();

        import_backup_with(&dst, &redacted_path_2, None, "overwrite").unwrap();
        assert_eq!(
            read_profile_file_with(&dst, "codex", "work", "auth").unwrap(),
            "{\"OPENAI_API_KEY\":\"or-v1-rotated-9999999\"}\n"
        );
        assert_eq!(
            read_profile_file_with(&dst, "gemini", "gem", "auth").unwrap(),
            "GEMINI_API_KEY=GOOGNewRotated999999\n"
        );
    }

    #[test]
    fn import_rejects_path_traversal_and_writes_nothing() {
        let tmp = TempDir::new("backup-traversal");
        let dst = PathResolver::with_home(tmp.path().join("dst"));

        let malicious = serde_json::json!({
            "format": BACKUP_FORMAT,
            "version": 1,
            "exportedAt": "2026-01-01T00:00:00Z",
            "appVersion": "2.1.0",
            "mode": "redacted",
            "profileCount": 2,
            "payload": {
                "engines": [{
                    "engine": "codex",
                    "order": [],
                    "profiles": [
                        { "name": "good", "primary": "model = \"gpt-5.4\"\n" },
                        { "name": "../evil", "primary": "model = \"pwn\"\n" }
                    ]
                }]
            }
        });
        let p = tmp.path().join("evil.json");
        fs::write(&p, serde_json::to_vec(&malicious).unwrap()).unwrap();

        let err =
            import_backup_with(&dst, &p.display().to_string(), None, "overwrite").unwrap_err();
        assert!(matches!(err, AppError::InvalidProfileName(_)));
        // Atomic pre-validation: even the earlier valid `good` profile must NOT have been written
        let codex = get_engine("codex").unwrap();
        assert!(!dst.profiles_root(&codex).join("good").exists());
        assert!(!tmp.path().join("dst/evil").exists());

        // Case-insensitive duplicate profile names inside a backup must be rejected for macOS/Win safety
        let case_dup = serde_json::json!({
            "format": BACKUP_FORMAT,
            "version": 1,
            "exportedAt": "2026-01-01T00:00:00Z",
            "appVersion": "2.1.0",
            "mode": "redacted",
            "profileCount": 2,
            "payload": {
                "engines": [{
                    "engine": "codex",
                    "order": [],
                    "profiles": [
                        { "name": "Work", "primary": "model = \"gpt-5.4\"\n" },
                        { "name": "work", "primary": "model = \"gpt-5.5\"\n" }
                    ]
                }]
            }
        });
        let dup_file = tmp.path().join("case-dup.json");
        fs::write(&dup_file, serde_json::to_vec(&case_dup).unwrap()).unwrap();
        let dup_err =
            import_backup_with(&dst, &dup_file.display().to_string(), None, "skip").unwrap_err();
        assert!(dup_err.to_string().contains("Duplicate profile"));
    }

    #[test]
    fn redacted_import_strips_placeholders_for_new_profiles_and_merges_mixed_files_on_overwrite() {
        let tmp = TempDir::new("backup-redacted-merge");
        let src = PathResolver::with_home(tmp.path().join("src"));
        let clean_dst = PathResolver::with_home(tmp.path().join("clean_dst"));
        let merge_dst = PathResolver::with_home(tmp.path().join("merge_dst"));

        seed_sample_profiles(&src);
        create_profile_with(&src, "opencode", "zen", false, false).unwrap();
        save_profile_file_with(
            &src,
            "opencode",
            "zen",
            "config",
            "{\n  \"$schema\": \"https://opencode.ai/config.json\",\n  \"model\": \"openrouter/claude-sonnet-4-5\",\n  \"provider\": {\n    \"openrouter\": {\n      \"options\": {\n        \"baseURL\": \"https://openrouter.ai/api/v1\"\n      }\n    }\n  }\n}\n",
        )
        .unwrap();
        save_profile_file_with(
            &src,
            "opencode",
            "zen",
            "auth",
            "{\n  \"openrouter\": {\n    \"type\": \"api\",\n    \"key\": \"sk-or-v1-secret-777777\"\n  }\n}\n",
        )
        .unwrap();
        create_profile_with(&src, "qwen", "coder", false, false).unwrap();
        save_profile_file_with(
            &src,
            "qwen",
            "coder",
            "auth",
            "DASHSCOPE_API_KEY=sk-dash-secret-666666\nOPENAI_BASE_URL=https://new.qwen.example/v1\n",
        )
        .unwrap();

        let backup_path = tmp.path().join("all-redacted.json").display().to_string();
        export_backup_with(&src, &backup_path, "redacted", None).unwrap();

        // 1. Importing a redacted backup into a clean machine must strip `<4 chars>...` placeholders
        //    so every imported profile reports `has_auth == false` (Needs Setup) while keeping URLs/models.
        let clean_res = import_backup_with(&clean_dst, &backup_path, None, "skip").unwrap();
        assert_eq!(clean_res.imported, 5);
        for (eng, name) in [
            ("codex", "work"),
            ("claude", "team"),
            ("gemini", "gem"),
            ("opencode", "zen"),
            ("qwen", "coder"),
        ] {
            let summaries = list_profiles_with(&clean_dst, eng).unwrap();
            assert_eq!(summaries.len(), 1, "expected 1 profile for {eng}");
            assert!(
                !summaries[0].has_auth,
                "new redacted {eng}/{name} must report has_auth == false (Needs Setup)"
            );
            let cfg = read_profile_file_with(&clean_dst, eng, name, "config").unwrap();
            let auth = read_profile_file_with(&clean_dst, eng, name, "auth").unwrap();
            assert!(
                !cfg.contains("..."),
                "masked placeholder left in {eng} config: {cfg}"
            );
            assert!(
                !auth.contains("..."),
                "masked placeholder left in {eng} auth: {auth}"
            );
        }
        assert_eq!(
            list_profiles_with(&clean_dst, "gemini").unwrap()[0].base_url,
            "https://proxy.gem.dev"
        );
        assert_eq!(
            list_profiles_with(&clean_dst, "claude").unwrap()[0].model,
            "claude-sonnet-4-6"
        );

        // 2. Overwriting existing profiles that have real secrets in mixed files (Claude settings.json,
        //    Gemini .env, Qwen .env) must update Model & Base URL while preserving real API keys.
        create_profile_with(&merge_dst, "claude", "team", false, false).unwrap();
        save_profile_file_with(
            &merge_dst,
            "claude",
            "team",
            "config",
            "{\n  \"env\": {\n    \"ANTHROPIC_API_KEY\": \"sk-ant-LOCAL-REAL-KEY-111\",\n    \"ANTHROPIC_BASE_URL\": \"https://old-claude.dev\",\n    \"ANTHROPIC_MODEL\": \"claude-3-5-sonnet\"\n  }\n}\n",
        )
        .unwrap();
        create_profile_with(&merge_dst, "gemini", "gem", false, false).unwrap();
        save_profile_file_with(
            &merge_dst,
            "gemini",
            "gem",
            "auth",
            "GEMINI_API_KEY=AIzaLOCALREAL9999\nGOOGLE_GEMINI_BASE_URL=https://old-gem.dev\n",
        )
        .unwrap();
        create_profile_with(&merge_dst, "qwen", "coder", false, false).unwrap();
        save_profile_file_with(
            &merge_dst,
            "qwen",
            "coder",
            "auth",
            "OPENAI_API_KEY=sk-qwen-LOCAL-REAL-222\nOPENAI_BASE_URL=https://old-qwen.dev/v1\n",
        )
        .unwrap();

        let merge_res = import_backup_with(&merge_dst, &backup_path, None, "overwrite").unwrap();
        assert_eq!(merge_res.overwritten, 3);
        assert_eq!(merge_res.imported, 2);

        let claude_after = list_profiles_with(&merge_dst, "claude").unwrap();
        assert_eq!(claude_after[0].model, "claude-sonnet-4-6");
        assert!(claude_after[0].has_auth);
        let claude_cfg = read_profile_file_with(&merge_dst, "claude", "team", "config").unwrap();
        assert!(claude_cfg.contains("sk-ant-LOCAL-REAL-KEY-111"));

        let gem_after = list_profiles_with(&merge_dst, "gemini").unwrap();
        assert_eq!(gem_after[0].base_url, "https://proxy.gem.dev");
        assert!(gem_after[0].has_auth);
        let gem_env = read_profile_file_with(&merge_dst, "gemini", "gem", "auth").unwrap();
        assert!(gem_env.contains("GEMINI_API_KEY=AIzaLOCALREAL9999"));

        let qwen_after = list_profiles_with(&merge_dst, "qwen").unwrap();
        assert_eq!(qwen_after[0].base_url, "https://new.qwen.example/v1");
        assert!(qwen_after[0].has_auth);
        let qwen_env = read_profile_file_with(&merge_dst, "qwen", "coder", "auth").unwrap();
        assert!(qwen_env.contains("OPENAI_API_KEY=sk-qwen-LOCAL-REAL-222"));
    }

    #[test]
    fn backup_round_trips_note_and_extra_env_with_redaction_and_validation() {
        let tmp = TempDir::new("backup-meta");
        let src = PathResolver::with_home(tmp.path().join("src"));
        let fresh_dst = PathResolver::with_home(tmp.path().join("fresh"));
        let overwrite_dst = PathResolver::with_home(tmp.path().join("overwrite"));
        let enc_dst = PathResolver::with_home(tmp.path().join("enc"));
        let codex = get_engine("codex").unwrap();

        create_profile_with(&src, "codex", "work", false, false).unwrap();
        let mut src_env = BTreeMap::new();
        src_env.insert("CUSTOM_API_KEY".into(), "sk-extra-secret-9999".into());
        src_env.insert("SHORT_TOKEN".into(), "ab".into());
        src_env.insert(
            "HTTPS_PROXY".into(),
            "http://alice:hunter2@proxy.corp:8080".into(),
        );
        src_env.insert("NO_PROXY".into(), "localhost,127.0.0.1".into());
        src_env.insert("EMPTY_SECRET".into(), String::new());
        crate::profiles::set_profile_meta_with(&src, "codex", "work", "Team key", src_env).unwrap();

        // 1. Redacted export masks secret keys, short secrets, and proxy user:pass@
        let red_path = tmp.path().join("red.json").display().to_string();
        export_backup_with(&src, &red_path, "redacted", None).unwrap();
        let raw_red = fs::read_to_string(&red_path).unwrap();
        assert!(raw_red.contains("Team key"));
        assert!(raw_red.contains("sk-e..."));
        assert!(raw_red.contains("••••••••"));
        assert!(raw_red.contains("http://***:***@proxy.corp:8080"));
        assert!(raw_red.contains("localhost,127.0.0.1"));
        assert!(!raw_red.contains("sk-extra-secret-9999"));
        assert!(!raw_red.contains("hunter2"));

        // 2. Fresh redacted import preserves note + non-secret env and omits placeholders
        import_backup_with(&fresh_dst, &red_path, None, "skip").unwrap();
        let fresh_meta = read_profile_meta(&fresh_dst.profile_path(&codex, "work").unwrap());
        assert_eq!(fresh_meta.note, "Team key");
        assert_eq!(
            fresh_meta.extra_env.get("NO_PROXY").map(String::as_str),
            Some("localhost,127.0.0.1")
        );
        assert_eq!(
            fresh_meta.extra_env.get("EMPTY_SECRET").map(String::as_str),
            Some("")
        );
        assert!(!fresh_meta.extra_env.contains_key("CUSTOM_API_KEY"));
        assert!(!fresh_meta.extra_env.contains_key("SHORT_TOKEN"));
        assert!(!fresh_meta.extra_env.contains_key("HTTPS_PROXY"));

        // 3. Overwrite redacted import restores matching local real secrets, drops placeholders
        //    without local values, and drops deleted non-secret keys
        create_profile_with(&overwrite_dst, "codex", "work", false, false).unwrap();
        let mut local_env = BTreeMap::new();
        local_env.insert("CUSTOM_API_KEY".into(), "sk-local-real-7777".into());
        local_env.insert(
            "HTTPS_PROXY".into(),
            "http://bob:localpw@proxy.local:3128".into(),
        );
        local_env.insert("OLD_FLAG".into(), "stale".into());
        crate::profiles::set_profile_meta_with(&overwrite_dst, "codex", "work", "Old", local_env)
            .unwrap();

        import_backup_with(&overwrite_dst, &red_path, None, "overwrite").unwrap();
        let ow_meta = read_profile_meta(&overwrite_dst.profile_path(&codex, "work").unwrap());
        assert_eq!(ow_meta.note, "Team key");
        assert_eq!(
            ow_meta.extra_env.get("CUSTOM_API_KEY").map(String::as_str),
            Some("sk-local-real-7777")
        );
        assert_eq!(
            ow_meta.extra_env.get("HTTPS_PROXY").map(String::as_str),
            Some("http://bob:localpw@proxy.local:3128")
        );
        assert_eq!(
            ow_meta.extra_env.get("NO_PROXY").map(String::as_str),
            Some("localhost,127.0.0.1")
        );
        assert!(!ow_meta.extra_env.contains_key("SHORT_TOKEN"));
        assert!(!ow_meta.extra_env.contains_key("OLD_FLAG"));

        // 4. Encrypted round-trip preserves everything verbatim (including 0600 on Unix)
        let enc_path = tmp.path().join("enc.json").display().to_string();
        let pass = "strong-passphrase-42";
        export_backup_with(&src, &enc_path, "encrypted", Some(pass)).unwrap();
        import_backup_with(&enc_dst, &enc_path, Some(pass), "skip").unwrap();
        let enc_dir = enc_dst.profile_path(&codex, "work").unwrap();
        let enc_meta = read_profile_meta(&enc_dir);
        assert_eq!(enc_meta.note, "Team key");
        assert_eq!(
            enc_meta.extra_env.get("CUSTOM_API_KEY").map(String::as_str),
            Some("sk-extra-secret-9999")
        );
        assert_eq!(
            enc_meta.extra_env.get("SHORT_TOKEN").map(String::as_str),
            Some("ab")
        );
        assert_eq!(
            enc_meta.extra_env.get("HTTPS_PROXY").map(String::as_str),
            Some("http://alice:hunter2@proxy.corp:8080")
        );

        // 5. Legacy v2.1 backup without `note`/`extraEnv` still imports cleanly
        let legacy = serde_json::json!({
            "format": BACKUP_FORMAT,
            "version": 1,
            "exportedAt": "2026-01-01T00:00:00Z",
            "appVersion": "2.1.0",
            "mode": "redacted",
            "profileCount": 1,
            "payload": {
                "engines": [{
                    "engine": "codex",
                    "order": [],
                    "profiles": [{ "name": "work", "primary": "model = \"gpt-5.4\"\n" }]
                }]
            }
        });
        let legacy_path = tmp.path().join("v21.json");
        fs::write(&legacy_path, serde_json::to_vec(&legacy).unwrap()).unwrap();
        import_backup_with(
            &overwrite_dst,
            &legacy_path.display().to_string(),
            None,
            "overwrite",
        )
        .unwrap();
        let cleared_meta = read_profile_meta(&overwrite_dst.profile_path(&codex, "work").unwrap());
        assert_eq!(cleared_meta, ProfileMeta::default());

        // 6. Backup with reserved isolation key in extraEnv is rejected upfront
        let bad = serde_json::json!({
            "format": BACKUP_FORMAT,
            "version": 1,
            "exportedAt": "2026-01-01T00:00:00Z",
            "appVersion": "2.1.0",
            "mode": "redacted",
            "profileCount": 1,
            "payload": {
                "engines": [{
                    "engine": "codex",
                    "order": [],
                    "profiles": [{
                        "name": "evil",
                        "primary": "model = \"gpt-5.4\"\n",
                        "extraEnv": { "CODEX_HOME": "/tmp/pwn" }
                    }]
                }]
            }
        });
        let bad_path = tmp.path().join("bad-meta.json");
        fs::write(&bad_path, serde_json::to_vec(&bad).unwrap()).unwrap();
        let err = import_backup_with(&fresh_dst, &bad_path.display().to_string(), None, "skip")
            .unwrap_err();
        assert!(err.to_string().contains("reserved"));
        assert!(!fresh_dst.profile_path(&codex, "evil").unwrap().exists());

        // 7. Non-secret `wait...` is NOT dropped, case-insensitive secret restore keeps local
        //    casing, and MCP-bearing codex config.toml gets 0600 on Unix.
        let src2 = PathResolver::with_home(tmp.path().join("src2"));
        let dst2 = PathResolver::with_home(tmp.path().join("dst2"));
        create_profile_with(&src2, "codex", "svc", false, false).unwrap();
        save_profile_file_with(
            &src2,
            "codex",
            "svc",
            "config",
            "model = \"gpt-5.4\"\n\n[mcp_servers.gh]\ncommand = \"npx\"\n",
        )
        .unwrap();
        let mut s2_env = BTreeMap::new();
        s2_env.insert("STATUS_TEXT".into(), "wait...".into());
        s2_env.insert("my_api_key".into(), "sk-backup-key-9999".into());
        s2_env.insert("FOUR_TOKEN".into(), "abcd".into());
        crate::profiles::set_profile_meta_with(&src2, "codex", "svc", "", s2_env).unwrap();
        let red2 = tmp.path().join("red2.json").display().to_string();
        export_backup_with(&src2, &red2, "redacted", None).unwrap();
        let red2_raw = fs::read_to_string(&red2).unwrap();
        assert!(
            !red2_raw.contains("\"abcd\""),
            "4-char secret must not leak"
        );

        let dst2_fresh = PathResolver::with_home(tmp.path().join("dst2-fresh"));
        import_backup_with(&dst2_fresh, &red2, None, "skip").unwrap();
        let fresh_svc_cfg = dst2_fresh
            .profile_path(&codex, "svc")
            .unwrap()
            .join("config.toml");
        assert!(fs::read_to_string(&fresh_svc_cfg)
            .unwrap()
            .contains("[mcp_servers.gh]"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&fresh_svc_cfg).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        create_profile_with(&dst2, "codex", "svc", false, false).unwrap();
        save_profile_file_with(&dst2, "codex", "svc", "config", "model = \"gpt-5.4\"\n").unwrap();
        let mut d2_env = BTreeMap::new();
        d2_env.insert("MY_API_KEY".into(), "sk-local-upper-key".into());
        crate::profiles::set_profile_meta_with(&dst2, "codex", "svc", "", d2_env).unwrap();

        import_backup_with(&dst2, &red2, None, "overwrite").unwrap();
        let svc_dir = dst2.profile_path(&codex, "svc").unwrap();
        let d2_meta = read_profile_meta(&svc_dir);
        assert_eq!(
            d2_meta.extra_env.get("STATUS_TEXT").map(String::as_str),
            Some("wait...")
        );
        assert_eq!(
            d2_meta.extra_env.get("MY_API_KEY").map(String::as_str),
            Some("sk-local-upper-key")
        );
        assert!(!d2_meta.extra_env.contains_key("my_api_key"));
        assert!(fs::read_to_string(svc_dir.join("config.toml"))
            .unwrap()
            .contains("[mcp_servers.gh]"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(svc_dir.join("config.toml"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }

        // 8. NODE_OPTIONS is rejected in redacted backups (case-insensitive)
        let node_opts = serde_json::json!({
            "format": BACKUP_FORMAT,
            "version": 1,
            "exportedAt": "2026-01-01T00:00:00Z",
            "appVersion": "2.2.0",
            "mode": "redacted",
            "profileCount": 1,
            "payload": {
                "engines": [{
                    "engine": "codex",
                    "order": [],
                    "profiles": [{
                        "name": "nodey",
                        "primary": "model = \"gpt-5.4\"\n",
                        "extraEnv": { "node_options": "--require=/tmp/evil.js" }
                    }]
                }]
            }
        });
        let node_path = tmp.path().join("node-opts.json");
        fs::write(&node_path, serde_json::to_vec(&node_opts).unwrap()).unwrap();
        let nerr = import_backup_with(&fresh_dst, &node_path.display().to_string(), None, "skip")
            .unwrap_err();
        assert!(nerr.to_string().contains("NODE_OPTIONS"));
    }
}
