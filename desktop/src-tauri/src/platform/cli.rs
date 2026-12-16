//! Cross-platform CLI binary discovery (PATH + OS standard install dirs + Unix login-shell fallback)
//! with in-memory caching and version probing.

use crate::config::paths::PathResolver;
use crate::engines::engines;
use crate::models::{CliStatus, EngineInfo};
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// Maximum wall-clock duration allowed for a single CLI `--version` or login-shell probe.
const CLI_PROBE_TIMEOUT: Duration = Duration::from_millis(2500);
/// Cap captured stdout/stderr bytes in memory while continuing to drain pipes to EOF.
const MAX_CAPTURED_BYTES: usize = 64 * 1024;

static CLI_CACHE: LazyLock<Mutex<HashMap<String, CliStatus>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Warm CLI cache in background so initial Launch and header badges are instant.
pub fn warm_cli_cache() {
    let resolver = PathResolver::system();
    let _ = probe_all_with(false, &resolver);
}

/// Return CLI availability & resolved paths for all registered engines (probed concurrently).
pub fn all_cli_statuses(refresh: bool) -> HashMap<String, CliStatus> {
    let resolver = PathResolver::system();
    probe_all_with(refresh, &resolver)
}

fn probe_all_with(refresh: bool, resolver: &PathResolver) -> HashMap<String, CliStatus> {
    let list = engines();
    let search_dirs = candidate_search_dirs(resolver);
    let results: Vec<(String, CliStatus)> = std::thread::scope(|s| {
        let handles: Vec<_> = list
            .iter()
            .map(|eng| {
                let dirs = &search_dirs;
                s.spawn(move || {
                    let status = cli_status_for_engine_with_dirs(eng, refresh, dirs);
                    (eng.key.clone(), status)
                })
            })
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    });
    results.into_iter().collect()
}

/// Resolve CLI executable path for launching a profile.
pub fn find_cli(engine: &EngineInfo) -> Option<String> {
    let resolver = PathResolver::system();
    let status = cli_status_for_engine(engine, false, &resolver);
    if status.available {
        status.resolved_path
    } else {
        // Retry once with refresh in case the user just installed the CLI
        let refreshed = cli_status_for_engine(engine, true, &resolver);
        refreshed.resolved_path
    }
}

fn cached_cli_status(engine_key: &str) -> Option<CliStatus> {
    let guard = CLI_CACHE.lock().ok()?;
    let cached = guard.get(engine_key)?;
    if let Some(ref p) = cached.resolved_path {
        if is_executable(Path::new(p)) {
            return Some(cached.clone());
        }
        return None;
    }
    Some(cached.clone())
}

pub fn cli_status_for_engine(
    engine: &EngineInfo,
    refresh: bool,
    resolver: &PathResolver,
) -> CliStatus {
    if !refresh {
        if let Some(cached) = cached_cli_status(&engine.key) {
            return cached;
        }
    }
    let dirs = candidate_search_dirs(resolver);
    cli_status_for_engine_with_dirs(engine, refresh, &dirs)
}

fn cli_status_for_engine_with_dirs(
    engine: &EngineInfo,
    refresh: bool,
    dirs: &[PathBuf],
) -> CliStatus {
    if !refresh {
        if let Some(cached) = cached_cli_status(&engine.key) {
            return cached;
        }
    }

    let command = engine
        .command_names
        .first()
        .cloned()
        .unwrap_or_else(|| engine.key.clone());

    let mut resolved = None;
    for cmd_name in &engine.command_names {
        if let Some(p) = find_executable_in_dirs(cmd_name, dirs) {
            resolved = Some(p);
            break;
        }
    }

    #[cfg(unix)]
    if resolved.is_none() {
        for cmd_name in &engine.command_names {
            if let Some(p) = probe_unix_login_shell(cmd_name) {
                resolved = Some(p);
                break;
            }
        }
    }

    let (available, resolved_path, version) = match resolved {
        Some(path) => {
            let ver = probe_cli_version(&path);
            (true, Some(path.display().to_string()), ver)
        }
        None => (false, None, None),
    };

    let status = CliStatus {
        engine: engine.key.clone(),
        command,
        available,
        resolved_path,
        version,
    };

    if let Ok(mut guard) = CLI_CACHE.lock() {
        guard.insert(engine.key.clone(), status.clone());
    }
    status
}

/// Find a single executable across PATH and standard directories (reused by terminal detection).
pub fn find_binary_on_path(cmd_name: &str) -> Option<PathBuf> {
    let resolver = PathResolver::system();
    let dirs = candidate_search_dirs(&resolver);
    find_executable_in_dirs(cmd_name, &dirs)
}

/// Pure, deterministic executable search across an ordered list of directories.
pub fn find_executable_in_dirs(cmd_name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let exts = ["cmd", "bat", "exe", "ps1", ""];
        for dir in dirs {
            if !dir.is_dir() {
                continue;
            }
            for ext in exts {
                let candidate = if ext.is_empty() {
                    dir.join(cmd_name)
                } else {
                    dir.join(format!("{cmd_name}.{ext}"))
                };
                if is_executable(&candidate) {
                    return Some(candidate);
                }
            }
        }
        None
    }

    #[cfg(not(windows))]
    {
        for dir in dirs {
            if !dir.is_dir() {
                continue;
            }
            let candidate = dir.join(cmd_name);
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
        None
    }
}

pub fn is_executable(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        (meta.permissions().mode() & 0o111) != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn candidate_search_dirs(resolver: &PathResolver) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut seen = HashSet::new();

    let mut push_unique = |p: PathBuf| {
        if !p.as_os_str().is_empty() && seen.insert(p.clone()) {
            dirs.push(p);
        }
    };

    // 1) Process PATH
    if let Some(path_var) = env::var_os("PATH") {
        for p in env::split_paths(&path_var) {
            push_unique(p);
        }
    }

    let home = resolver.home_dir();

    // 2) OS-specific standard install locations (crucial for GUI apps with minimal PATH)
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = env::var("APPDATA") {
            push_unique(PathBuf::from(appdata).join("npm"));
        }
        if let Ok(local_appdata) = env::var("LOCALAPPDATA") {
            push_unique(
                PathBuf::from(&local_appdata)
                    .join("Programs")
                    .join("nodejs"),
            );
            push_unique(
                PathBuf::from(local_appdata)
                    .join("Microsoft")
                    .join("WindowsApps"),
            );
        }
        if let Ok(prog) = env::var("ProgramFiles") {
            push_unique(PathBuf::from(prog).join("nodejs"));
        }
        if let Ok(nvm_sym) = env::var("NVM_SYMLINK") {
            push_unique(PathBuf::from(nvm_sym));
        }
        push_unique(home.join(".local").join("bin"));
        push_unique(home.join(".volta").join("bin"));
        push_unique(home.join(".bun").join("bin"));
        push_unique(home.join(".cargo").join("bin"));
    }

    #[cfg(target_os = "macos")]
    {
        push_unique(PathBuf::from("/opt/homebrew/bin"));
        push_unique(PathBuf::from("/usr/local/bin"));
        push_unique(home.join(".local").join("bin"));
        push_unique(home.join(".npm-global").join("bin"));
        push_unique(home.join(".volta").join("bin"));
        push_unique(home.join(".bun").join("bin"));
        push_unique(home.join(".cargo").join("bin"));
        push_unique(home.join(".asdf").join("shims"));
        push_unique(home.join(".mise").join("shims"));
        push_unique(
            home.join(".fnm")
                .join("aliases")
                .join("default")
                .join("bin"),
        );
        for nvm_bin in nvm_node_bins(&home) {
            push_unique(nvm_bin);
        }
        push_unique(PathBuf::from("/usr/bin"));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        push_unique(home.join(".local").join("bin"));
        push_unique(home.join(".npm-global").join("bin"));
        push_unique(home.join(".volta").join("bin"));
        push_unique(home.join(".bun").join("bin"));
        push_unique(home.join(".cargo").join("bin"));
        push_unique(home.join(".asdf").join("shims"));
        push_unique(home.join(".mise").join("shims"));
        push_unique(
            home.join(".fnm")
                .join("aliases")
                .join("default")
                .join("bin"),
        );
        for nvm_bin in nvm_node_bins(&home) {
            push_unique(nvm_bin);
        }
        push_unique(PathBuf::from("/usr/local/bin"));
        push_unique(PathBuf::from("/usr/bin"));
        push_unique(PathBuf::from("/snap/bin"));
    }

    dirs
}

#[cfg(unix)]
fn nvm_node_bins(home: &Path) -> Vec<PathBuf> {
    let nvm_versions = home.join(".nvm").join("versions").join("node");
    let Ok(rd) = fs::read_dir(&nvm_versions) else {
        return Vec::new();
    };
    let mut versions: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    // Reverse lexicographical puts newer major/minor versions earlier (e.g. v22 before v20)
    versions.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    versions.into_iter().map(|v| v.join("bin")).collect()
}

#[cfg(unix)]
fn probe_unix_login_shell(cmd_name: &str) -> Option<PathBuf> {
    if !cmd_name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    let shell = env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
    let mut cmd = Command::new(&shell);
    cmd.args(["-lc", &format!("command -v {cmd_name}")]);
    let out = run_command_with_timeout(cmd, CLI_PROBE_TIMEOUT)?;
    let line = out.lines().next()?.trim();
    if line.is_empty() {
        return None;
    }
    let p = PathBuf::from(line);
    if is_executable(&p) {
        Some(p)
    } else {
        None
    }
}

fn probe_cli_version(path: &Path) -> Option<String> {
    #[cfg(windows)]
    let cmd = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let mut c = if ext == "cmd" || ext == "bat" {
            let mut inner = Command::new("cmd.exe");
            inner.args(["/D", "/C"]).arg(path).arg("--version");
            inner
        } else if ext == "ps1" {
            let mut inner = Command::new("powershell.exe");
            inner
                .args(["-NoProfile", "-NonInteractive", "-File"])
                .arg(path)
                .arg("--version");
            inner
        } else {
            let mut inner = Command::new(path);
            inner.arg("--version");
            inner
        };
        c.creation_flags(CREATE_NO_WINDOW);
        c
    };

    #[cfg(not(windows))]
    let cmd = {
        let mut c = Command::new(path);
        c.arg("--version");
        c
    };

    let out = run_command_output_with_timeout(cmd, CLI_PROBE_TIMEOUT)?;
    let text = if out.stdout.trim().is_empty() {
        &out.stderr
    } else {
        &out.stdout
    };
    let line = text.lines().find(|l| !l.trim().is_empty())?.trim();
    if line.is_empty() {
        return None;
    }
    let capped: String = line.chars().take(80).collect();
    Some(capped)
}

#[derive(Debug, Clone)]
struct CommandOutput {
    stdout: String,
    stderr: String,
}

fn drain_pipe_bounded<R: Read>(mut reader: R) -> Vec<u8> {
    let mut captured = Vec::new();
    let mut buf = [0u8; 4096];
    while let Ok(n) = reader.read(&mut buf) {
        if n == 0 {
            break;
        }
        if captured.len() < MAX_CAPTURED_BYTES {
            let remaining = MAX_CAPTURED_BYTES - captured.len();
            captured.extend_from_slice(&buf[..n.min(remaining)]);
        }
    }
    captured
}

/// Run a subprocess with a strict wall-clock timeout, draining stdout and stderr concurrently
/// so OS pipe buffers can never deadlock. Returns `Some(stdout)` if the process exits with
/// status 0 before `timeout`, or `None` on non-zero exit / spawn error / timeout.
pub fn run_command_with_timeout(cmd: Command, timeout: Duration) -> Option<String> {
    run_command_output_with_timeout(cmd, timeout).map(|out| out.stdout)
}

fn run_command_output_with_timeout(mut cmd: Command, timeout: Duration) -> Option<CommandOutput> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().ok()?;

    // Drain both pipes on dedicated reader threads immediately so child writes can never block
    let stdout_handle = child
        .stdout
        .take()
        .map(|out| std::thread::spawn(move || drain_pipe_bounded(out)));
    let stderr_handle = child
        .stderr
        .take()
        .map(|err| std::thread::spawn(move || drain_pipe_bounded(err)));

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let stdout_bytes = stdout_handle
                    .and_then(|h| h.join().ok())
                    .unwrap_or_default();
                let stderr_bytes = stderr_handle
                    .and_then(|h| h.join().ok())
                    .unwrap_or_default();
                return Some(CommandOutput {
                    stdout: String::from_utf8_lossy(&stdout_bytes).to_string(),
                    stderr: String::from_utf8_lossy(&stderr_bytes).to_string(),
                });
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    // Detach reader threads on timeout so a grandchild holding a pipe FD cannot hang us
                    return None;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn find_executable_in_dirs_respects_order_and_permissions() {
        let tmp = TempDir::new("cli-search");
        let dir1 = tmp.path().join("bin1");
        let dir2 = tmp.path().join("bin2");
        fs::create_dir_all(&dir1).unwrap();
        fs::create_dir_all(&dir2).unwrap();

        let non_exec = dir1.join("mycli");
        fs::write(&non_exec, "#!/bin/sh\necho 1\n").unwrap();

        let exec = dir2.join("mycli");
        fs::write(&exec, "#!/bin/sh\necho 2\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&exec).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&exec, perms).unwrap();
        }

        let found = find_executable_in_dirs("mycli", &[dir1, dir2]);
        #[cfg(unix)]
        assert_eq!(found.as_deref(), Some(exec.as_path()));
        #[cfg(windows)]
        assert!(found.is_some());
    }

    #[test]
    fn run_command_with_timeout_returns_output_and_drains_large_pipes() {
        #[cfg(unix)]
        let fast = {
            let mut c = Command::new("/bin/sh");
            c.args(["-c", "printf 'cli-version 2.1.0\\n'"]);
            c
        };
        #[cfg(windows)]
        let fast = {
            let mut c = Command::new("cmd.exe");
            c.args(["/D", "/C", "echo cli-version 2.1.0"]);
            c
        };
        let out = run_command_with_timeout(fast, Duration::from_secs(2))
            .expect("fast command should return stdout");
        assert!(
            out.contains("cli-version 2.1.0"),
            "unexpected output: {out}"
        );

        // Verify >100KB stdout + stderr does not deadlock the pipe buffer
        #[cfg(unix)]
        {
            let mut loud = Command::new("/bin/sh");
            loud.args([
                "-c",
                "head -c 131072 /dev/zero | tr '\\0' 'A'; head -c 131072 /dev/zero | tr '\\0' 'B' >&2",
            ]);
            let drained = run_command_with_timeout(loud, Duration::from_secs(3))
                .expect("large-output command must drain without deadlocking");
            assert_eq!(drained.len(), MAX_CAPTURED_BYTES);
        }
    }

    #[test]
    fn run_command_with_timeout_kills_slow_command_cleanly() {
        #[cfg(unix)]
        let slow = {
            let mut c = Command::new("sleep");
            c.arg("10");
            c
        };
        #[cfg(windows)]
        let slow = {
            let mut c = Command::new("powershell.exe");
            c.args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Start-Sleep -Seconds 10",
            ]);
            c
        };

        let start = Instant::now();
        let res = run_command_with_timeout(slow, Duration::from_millis(200));
        let elapsed = start.elapsed();

        assert!(res.is_none(), "slow command must time out and return None");
        assert!(
            elapsed < Duration::from_secs(3),
            "timeout runner hung for {elapsed:?}"
        );
    }

    #[test]
    fn probe_all_with_returns_all_five_engines_concurrently() {
        let tmp = TempDir::new("cli-probe-all");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let statuses = probe_all_with(false, &resolver);
        for key in ["codex", "claude", "gemini", "opencode", "qwen"] {
            assert!(
                statuses.contains_key(key),
                "missing engine '{key}' in parallel CLI probe result"
            );
        }
        assert_eq!(statuses.len(), 5);
    }
}
