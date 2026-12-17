//! Cross-platform directory links (Windows NTFS junctions vs POSIX symlinks),
//! atomic file writes, safe link removal, hardlink inspection, and link-preserving directory copying.

use crate::config::paths::canonicalize_clean;
use crate::error::{AppError, AppResult};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use walkdir::WalkDir;

#[cfg(windows)]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

static ATOMIC_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Returns `true` if `path` is a symlink or (on Windows) an NTFS reparse point / junction.
/// Never follows symlinks.
pub fn is_link(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_type().is_symlink()
            || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

/// Returns `"junction"`, `"symlink"`, or `None` for non-link paths.
pub fn link_kind_of(path: &Path) -> Option<&'static str> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() {
        return Some("symlink");
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return Some("junction");
        }
    }
    None
}

/// Resolve the display target of a symlink or junction.
pub fn link_target_display(path: &Path) -> Option<String> {
    if !is_link(path) {
        return None;
    }
    dunce::canonicalize(path)
        .or_else(|_| fs::read_link(path))
        .ok()
        .map(|p| p.display().to_string())
}

/// Safely unlink a symlink or Windows directory junction without EVER touching target contents.
pub fn remove_link(path: &Path) -> AppResult<()> {
    if !is_link(path) {
        return Ok(());
    }
    #[cfg(unix)]
    {
        // On POSIX, both file and directory symlinks are unlinked via `remove_file`.
        fs::remove_file(path)?;
        Ok(())
    }
    #[cfg(windows)]
    {
        // On Windows, directory junctions & directory symlinks are removed via `remove_dir`
        // (RemoveDirectoryW removes only the reparse point, never target contents).
        if fs::remove_dir(path).is_ok() {
            return Ok(());
        }
        if fs::remove_file(path).is_ok() {
            return Ok(());
        }
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("cmd.exe")
            .args(["/D", "/C", "rmdir"])
            .arg(path)
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        if is_link(path) {
            return Err(AppError::LinkFailed(format!(
                "Failed to remove link: {}",
                path.display()
            )));
        }
        Ok(())
    }
}

/// Create a cross-platform directory link:
/// - POSIX (macOS / Linux): `std::os::unix::fs::symlink(target, link)`
/// - Windows: NTFS directory junction (`cmd.exe /D /C mklink /J <link> <target>`)
pub fn create_dir_link(link: &Path, target: &Path) -> AppResult<()> {
    fs::create_dir_all(target)?;
    if let Some(parent) = link.parent() {
        fs::create_dir_all(parent)?;
    }

    if is_link(link) {
        remove_link(link)?;
    } else if link.exists() {
        if link.is_dir() {
            return Err(AppError::LinkFailed(format!(
                "Cannot create link; real directory exists: {}",
                link.display()
            )));
        }
        fs::remove_file(link)?;
    }

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).map_err(|e| {
            AppError::LinkFailed(format!(
                "Failed to symlink {} -> {}: {e}",
                link.display(),
                target.display()
            ))
        })
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let clean_target = canonicalize_clean(target);
        let out = std::process::Command::new("cmd.exe")
            .args(["/D", "/C", "mklink", "/J"])
            .arg(link)
            .arg(&clean_target)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| AppError::LinkFailed(format!("Failed to invoke mklink: {e}")))?;
        if out.status.success() || is_link(link) {
            Ok(())
        } else {
            Err(AppError::LinkFailed(format!(
                "mklink /J failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )))
        }
    }
}

/// Create multiple directory links safely (one by one, avoiding shell metacharacter chaining).
pub fn create_dir_links_batch(pairs: &[(PathBuf, PathBuf)]) -> AppResult<()> {
    for (local, target) in pairs {
        create_dir_link(local, target)?;
    }
    Ok(())
}

/// Safely delete a file, directory, or link.
/// Links (symlinks / junctions) are ALWAYS unlinked directly without touching their target.
/// For real directories, child links are unlinked recursively before directory removal.
pub fn wipe_path_safe(path: &Path) -> AppResult<()> {
    if is_link(path) {
        return remove_link(path);
    }
    let Ok(meta) = fs::symlink_metadata(path) else {
        return Ok(());
    };
    if meta.is_file() {
        fs::remove_file(path)?;
        return Ok(());
    }
    if meta.is_dir() {
        if let Ok(rd) = fs::read_dir(path) {
            for ent in rd.flatten() {
                let child = ent.path();
                if is_link(&child) {
                    remove_link(&child)?;
                } else if child.is_dir() {
                    wipe_path_safe(&child)?;
                } else {
                    let _ = fs::remove_file(&child);
                }
            }
        }
        fs::remove_dir_all(path)?;
    }
    Ok(())
}

#[cfg(windows)]
#[allow(dead_code)]
#[repr(C)]
struct ByHandleFileInformation {
    file_attributes: u32,
    creation_time: [u32; 2],
    last_access_time: [u32; 2],
    last_write_time: [u32; 2],
    volume_serial_number: u32,
    file_size_high: u32,
    file_size_low: u32,
    number_of_links: u32,
    file_index_high: u32,
    file_index_low: u32,
}

#[cfg(windows)]
fn windows_file_info(path: &Path) -> Option<ByHandleFileInformation> {
    use std::os::windows::io::{AsRawHandle, RawHandle};

    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileInformationByHandle(handle: RawHandle, info: *mut ByHandleFileInformation)
            -> i32;
    }

    // Open read-only shared so we never disrupt a running CLI process
    let f = fs::OpenOptions::new().read(true).open(path).ok()?;
    let mut info: ByHandleFileInformation = unsafe { std::mem::zeroed() };
    let ok = unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) };
    if ok == 0 {
        None
    } else {
        Some(info)
    }
}

/// Return the number of hard links pointing to the file's inode/file-index.
/// Works on both Windows (Win32 `GetFileInformationByHandle`) and Unix (`MetadataExt::nlink`).
pub fn hard_link_count(path: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        fs::symlink_metadata(path).ok().map(|m| m.nlink())
    }

    #[cfg(windows)]
    {
        windows_file_info(path).map(|info| u64::from(info.number_of_links))
    }

    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        None
    }
}

/// Return `true` if `a` and `b` refer to the exact same underlying file (via inode on Unix
/// or volume serial + file index on Windows). Follows symlinks.
pub fn same_file_identity(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let (Ok(ma), Ok(mb)) = (fs::metadata(a), fs::metadata(b)) else {
            return false;
        };
        ma.dev() == mb.dev() && ma.ino() == mb.ino()
    }

    #[cfg(windows)]
    {
        let (Some(ia), Some(ib)) = (windows_file_info(a), windows_file_info(b)) else {
            return false;
        };
        ia.volume_serial_number == ib.volume_serial_number
            && ia.file_index_high == ib.file_index_high
            && ia.file_index_low == ib.file_index_low
    }

    #[cfg(not(any(unix, windows)))]
    {
        let _ = (a, b);
        false
    }
}

/// Create a hardlink from `src` to `dst`, falling back to copying if cross-volume or unsupported.
pub fn hardlink_or_copy(src: &Path, dst: &Path) -> AppResult<&'static str> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    if is_link(dst) {
        let _ = remove_link(dst);
    } else if dst.exists() {
        let _ = fs::remove_file(dst);
    }
    match fs::hard_link(src, dst) {
        Ok(()) => Ok("hardlink"),
        Err(_) => {
            fs::copy(src, dst)?;
            Ok("copy")
        }
    }
}

/// Atomically link or copy `src` into `dst` via a unique sibling temporary file + `rename`
/// so concurrent readers never observe a missing or partially-written destination file.
pub fn hardlink_or_copy_atomic(src: &Path, dst: &Path) -> AppResult<&'static str> {
    if let Some(parent) = dst.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let mut staged: Option<(PathBuf, &'static str)> = None;
    let mut last_err = None;

    for _ in 0..16 {
        let candidate = sibling_temp_path(dst, "tmp");
        match fs::hard_link(src, &candidate) {
            Ok(()) => {
                staged = Some((candidate, "hardlink"));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                last_err = Some(e);
                continue;
            }
            Err(_) => {
                // Hardlink unsupported or cross-volume: copy into a freshly created sibling temp file
                let mut dst_file = match fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&candidate)
                {
                    Ok(f) => f,
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        last_err = Some(e);
                        continue;
                    }
                    Err(e) => return Err(AppError::from(e)),
                };
                let mut guard = TempFileGuard::new(candidate.clone());
                let mut src_file = fs::File::open(src)?;
                std::io::copy(&mut src_file, &mut dst_file)?;
                dst_file.flush()?;
                dst_file.sync_all()?;
                drop(dst_file);
                guard.disarm();
                staged = Some((candidate, "copy"));
                break;
            }
        }
    }

    let (tmp_path, mode) = match staged {
        Some(pair) => pair,
        None => {
            return Err(AppError::from(last_err.unwrap_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "Failed to allocate temporary sibling for atomic promotion",
                )
            })));
        }
    };

    let mut guard = TempFileGuard::new(tmp_path.clone());

    #[cfg(unix)]
    {
        fs::rename(&tmp_path, dst)?;
        // On POSIX, rename(a, b) is a no-op if both point to the exact same inode
        if tmp_path.exists() {
            let _ = fs::remove_file(&tmp_path);
        }
    }
    #[cfg(windows)]
    {
        replace_file_windows(&tmp_path, dst)?;
    }

    guard.disarm();
    Ok(mode)
}

/// Link a shared append-only index file (`target` in shared home -> `link` in profile).
/// Tries `hard_link` first; on Unix falls back to `symlink` (stays live across filesystems!);
/// finally falls back to `copy`.
pub fn link_shared_index_file(target: &Path, link: &Path) -> AppResult<&'static str> {
    if let Some(parent) = link.parent() {
        fs::create_dir_all(parent)?;
    }
    if fs::hard_link(target, link).is_ok() {
        return Ok("hardlink");
    }
    #[cfg(unix)]
    {
        if std::os::unix::fs::symlink(target, link).is_ok() {
            return Ok("symlink");
        }
    }
    fs::copy(target, link)?;
    Ok("copy")
}

/// Merge files from `src` directory into `dst` without overwriting existing destination files.
/// Skips symlinks/junctions inside `src` to avoid accidental loops.
pub fn merge_tree(src: &Path, dst: &Path) -> AppResult<u32> {
    if !src.is_dir() || is_link(src) {
        return Ok(0);
    }
    fs::create_dir_all(dst)?;
    let mut copied = 0u32;
    for entry in WalkDir::new(src)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if is_link(path) || !path.is_file() {
            continue;
        }
        let Ok(rel) = path.strip_prefix(src) else {
            continue;
        };
        let target = dst.join(rel);
        if target.exists() {
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        if fs::copy(path, &target).is_ok() {
            copied += 1;
        }
    }
    Ok(copied)
}

/// Copy a directory tree while preserving directory junctions/symlinks and file symlinks.
pub fn copy_dir_preserving_links(src: &Path, dst: &Path) -> AppResult<()> {
    if is_link(src) {
        return recreate_link(src, dst);
    }
    fs::create_dir_all(dst)?;
    for ent in fs::read_dir(src)?.flatten() {
        let s = ent.path();
        let d = dst.join(ent.file_name());
        if is_link(&s) {
            recreate_link(&s, &d)?;
        } else if s.is_dir() {
            copy_dir_preserving_links(&s, &d)?;
        } else {
            fs::copy(&s, &d)?;
        }
    }
    Ok(())
}

fn recreate_link(src_link: &Path, dst_link: &Path) -> AppResult<()> {
    let target = dunce::canonicalize(src_link)
        .or_else(|_| fs::read_link(src_link))
        .map_err(|e| {
            AppError::LinkFailed(format!(
                "Cannot read link target {}: {e}",
                src_link.display()
            ))
        })?;
    let clean_target = canonicalize_clean(&target);
    if let Some(parent) = dst_link.parent() {
        fs::create_dir_all(parent)?;
    }

    if clean_target.is_dir() {
        create_dir_link(dst_link, &clean_target)
    } else if clean_target.is_file() {
        #[cfg(unix)]
        {
            if is_link(dst_link) {
                let _ = remove_link(dst_link);
            }
            std::os::unix::fs::symlink(&clean_target, dst_link)?;
            Ok(())
        }
        #[cfg(windows)]
        {
            // Avoid admin-only file symlinks on Windows: hardlink or copy instead
            hardlink_or_copy(&clean_target, dst_link)?;
            Ok(())
        }
    } else {
        // Dangling link: skip cleanly rather than aborting migration
        Ok(())
    }
}

fn sibling_temp_path(target: &Path, suffix: &str) -> PathBuf {
    let parent = match target.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let base: String = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .chars()
        .take(48)
        .collect();
    let seq = ATOMIC_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    parent.join(format!(".{base}.{}.{seq}.{suffix}", std::process::id()))
}

struct TempFileGuard {
    path: PathBuf,
    disarmed: bool,
}

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            disarmed: false,
        }
    }

    fn disarm(&mut self) {
        self.disarmed = true;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if !self.disarmed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Atomically write `content` to `path` via a unique sibling temp file, fsync, and rename.
///
/// - Creates missing parent directories automatically.
/// - Writes to a unique hidden temp file in the SAME directory (guaranteed same filesystem/volume).
/// - When `sensitive` is `true`, creates the temp file with mode `0600` on Unix before writing any
///   bytes so credentials are never exposed with wider permissions.
/// - Flushes and calls `sync_all()` before closing the handle and atomically renaming into place.
/// - On Windows, safely handles existing targets with retry + backup-swap fallback.
/// - Always removes the temporary file if any step fails.
pub fn write_file_atomic(path: &Path, content: &[u8], sensitive: bool) -> AppResult<()> {
    if fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()) {
        return Err(AppError::from(std::io::Error::new(
            std::io::ErrorKind::IsADirectory,
            format!("Cannot overwrite directory with file: {}", path.display()),
        )));
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    #[cfg(unix)]
    let effective_sensitive = sensitive || {
        use std::os::unix::fs::PermissionsExt;
        fs::symlink_metadata(path)
            .is_ok_and(|m| m.is_file() && (m.permissions().mode() & 0o077) == 0)
    };

    #[cfg(not(unix))]
    let _ = sensitive;

    let mut last_err = None;
    let mut created = None;
    for _ in 0..16 {
        let candidate = sibling_temp_path(path, "tmp");
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            if effective_sensitive {
                opts.mode(0o600);
            }
        }
        match opts.open(&candidate) {
            Ok(file) => {
                created = Some((candidate, file));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                last_err = Some(e);
                continue;
            }
            Err(e) => return Err(AppError::from(e)),
        }
    }

    let (tmp_path, mut file) = match created {
        Some(pair) => pair,
        None => {
            return Err(AppError::from(last_err.unwrap_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "Failed to allocate unique temporary file for atomic write",
                )
            })));
        }
    };

    let mut guard = TempFileGuard::new(tmp_path.clone());

    #[cfg(unix)]
    if effective_sensitive {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
    }

    file.write_all(content)?;
    file.flush()?;
    file.sync_all()?;
    // Release handle before rename (required on Windows)
    drop(file);

    #[cfg(unix)]
    {
        fs::rename(&tmp_path, path)?;
    }
    #[cfg(windows)]
    {
        replace_file_windows(&tmp_path, path)?;
    }

    guard.disarm();
    Ok(())
}

#[cfg(windows)]
fn replace_file_windows(tmp_path: &Path, dst: &Path) -> std::io::Result<()> {
    if fs::symlink_metadata(dst).is_ok_and(|m| m.is_dir()) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::IsADirectory,
            format!("Cannot overwrite directory with file: {}", dst.display()),
        ));
    }
    let Err(first_err) = fs::rename(tmp_path, dst) else {
        return Ok(());
    };
    if !dst.exists() {
        return Err(first_err);
    }
    // Brief retry in case of transient indexer/antivirus lock on existing target
    std::thread::sleep(std::time::Duration::from_millis(25));
    if fs::rename(tmp_path, dst).is_ok() {
        return Ok(());
    }
    // Safe backup-swap: move existing target aside, rename tmp -> dst, restore on failure
    let backup_path = sibling_temp_path(dst, "bak");
    if fs::rename(dst, &backup_path).is_ok() {
        match fs::rename(tmp_path, dst) {
            Ok(()) => {
                let _ = fs::remove_file(&backup_path);
                return Ok(());
            }
            Err(e) => {
                let _ = fs::rename(&backup_path, dst);
                return Err(e);
            }
        }
    }
    // Final fallback for filesystems that reject rename-over-existing
    fs::remove_file(dst)?;
    fs::rename(tmp_path, dst)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn dir_link_create_detect_and_safe_wipe_preserves_target() {
        let tmp = TempDir::new("fs-link");
        let target = tmp.path().join("shared_sessions");
        fs::create_dir_all(&target).unwrap();
        let sentinel = target.join("keep.jsonl");
        fs::write(&sentinel, "important\n").unwrap();

        let profile = tmp.path().join("profile_a");
        fs::create_dir_all(&profile).unwrap();
        let link = profile.join("sessions");

        create_dir_link(&link, &target).unwrap();
        assert!(is_link(&link));
        assert!(link.join("keep.jsonl").is_file());

        // Wiping the profile must NEVER delete files inside target
        wipe_path_safe(&profile).unwrap();
        assert!(!profile.exists());
        assert!(sentinel.is_file());
        assert_eq!(fs::read_to_string(&sentinel).unwrap(), "important\n");
    }

    #[test]
    fn hard_link_count_detects_shared_files() {
        let tmp = TempDir::new("hardlink-count");
        let a = tmp.path().join("a.txt");
        let b = tmp.path().join("b.txt");
        fs::write(&a, "hello").unwrap();
        assert_eq!(hard_link_count(&a), Some(1));

        fs::hard_link(&a, &b).unwrap();
        assert_eq!(hard_link_count(&a), Some(2));
        assert_eq!(hard_link_count(&b), Some(2));

        fs::remove_file(&b).unwrap();
        assert_eq!(hard_link_count(&a), Some(1));
    }

    #[test]
    fn write_file_atomic_creates_and_overwrites_without_tmp_leftovers() {
        let tmp = TempDir::new("atomic-normal");
        let dir = tmp.path().join("nested");
        let file = dir.join("config.json");

        write_file_atomic(&file, b"{\"model\":\"v1\",\"long\":true}\n", false).unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            "{\"model\":\"v1\",\"long\":true}\n"
        );

        // Overwrite with shorter content to verify full replacement without trailing junk
        write_file_atomic(&file, b"{\"model\":\"v2\"}\n", false).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "{\"model\":\"v2\"}\n");

        let entries: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(entries, vec!["config.json"]);
    }

    #[test]
    fn write_file_atomic_sensitive_enforces_0600_and_cleans_up_on_error() {
        let tmp = TempDir::new("atomic-sensitive");
        let secret = tmp.path().join("auth.json");

        write_file_atomic(&secret, b"{\"key\":\"sk-1\"}\n", true).unwrap();
        assert_eq!(fs::read_to_string(&secret).unwrap(), "{\"key\":\"sk-1\"}\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&secret).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        // Overwrite existing secret file and verify 0600 persists with zero .tmp files left
        write_file_atomic(&secret, b"{\"key\":\"sk-2\"}\n", true).unwrap();
        assert_eq!(fs::read_to_string(&secret).unwrap(), "{\"key\":\"sk-2\"}\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&secret).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        // Overwrite existing 0600 file with sensitive=false must preserve 0600 mode
        write_file_atomic(&secret, b"{\"key\":\"sk-3\"}\n", false).unwrap();
        assert_eq!(fs::read_to_string(&secret).unwrap(), "{\"key\":\"sk-3\"}\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&secret).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        // Attempt atomic write onto a directory -> must fail cleanly and leave no .tmp files
        let dir_target = tmp.path().join("existing-dir");
        fs::create_dir_all(&dir_target).unwrap();
        assert!(write_file_atomic(&dir_target, b"cannot-replace-dir", true).is_err());

        let leftovers: Vec<String> = fs::read_dir(tmp.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.ends_with(".tmp") || n.ends_with(".bak"))
            .collect();
        assert!(leftovers.is_empty(), "leftover temp files: {leftovers:?}");
    }

    #[test]
    fn hardlink_or_copy_atomic_replaces_existing_file_without_leftovers() {
        let tmp = TempDir::new("atomic-promote");
        let src_v1 = tmp.path().join("src-v1.jsonl");
        let src_v2 = tmp.path().join("src-v2.jsonl");
        let dst = tmp.path().join("shared").join("rollout.jsonl");
        fs::write(&src_v1, "v1\n").unwrap();
        fs::write(&src_v2, "v2-longer-content\n").unwrap();

        let m1 = hardlink_or_copy_atomic(&src_v1, &dst).unwrap();
        assert!(matches!(m1, "hardlink" | "copy"));
        assert_eq!(fs::read_to_string(&dst).unwrap(), "v1\n");

        // Atomically supersede with v2
        let m2 = hardlink_or_copy_atomic(&src_v2, &dst).unwrap();
        assert!(matches!(m2, "hardlink" | "copy"));
        assert_eq!(fs::read_to_string(&dst).unwrap(), "v2-longer-content\n");

        // Promoting same inode again must not leave any stray .tmp sibling
        let _ = hardlink_or_copy_atomic(&src_v2, &dst).unwrap();
        let entries: Vec<String> = fs::read_dir(dst.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(entries, vec!["rollout.jsonl"]);
    }
}
