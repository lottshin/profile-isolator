//! `pi` CLI companion implementation and desktop install-status discovery.

use crate::config::load_global_settings_with;
use crate::config::paths::{safe_name, PathResolver};
use crate::diagnostics::{doctor_report_with, isolation_audit_with};
use crate::engines::{all_engines, get_engine};
use crate::models::{CliInstallInfo, CliStatus, IsolationAudit, ProfileSummary};
use crate::network::test_connection_with;
use crate::platform::cli::{cli_status_for_engine, find_binary_on_path, find_cli, is_executable};
use crate::platform::process::ps_quote;
use crate::platform::terminal::{
    apply_launch_env, format_cmd_exports_checked, format_cmd_unsets, format_posix_exports,
    format_posix_unsets, format_powershell_env_lines, format_powershell_unset_lines, posix_quote,
};
use crate::profiles::launch::{
    build_launch_spec, ensure_opencode_xdg_dirs, prepare_session_view, repair_runtime_sqlite_dbs,
    validate_work_dir,
};
use crate::profiles::list_profiles_with;
use serde::Serialize;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const USAGE: &str = "\
pi — Profile Isolator CLI companion

Usage:
  pi ls [engine] [--json]
  pi env <engine> <profile> [--shell posix|pwsh|cmd] [--no-scrub]
  pi run <engine> <profile> [--cwd <dir>] [--no-scrub] [-- <args>...]
  pi test <engine> <profile> [--json]
  pi doctor [engine] [profile] [--json]
  pi --help | -h | help
  pi --version | -V

Engines: codex, claude, gemini, opencode, qwen
";

/// Entrypoint for the `pi` executable.
pub fn run_from_env() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let resolver = PathResolver::system();
    let mut stdout = std::io::stdout().lock();
    let mut stderr = std::io::stderr().lock();
    run_cli_with(&resolver, &args, &mut stdout, &mut stderr)
}

/// Detect whether the `pi` CLI binary is bundled next to the current executable and/or on PATH.
pub fn cli_install_info() -> CliInstallInfo {
    let binary_name = if cfg!(target_os = "windows") {
        "pi.exe"
    } else {
        "pi"
    };

    let bundled_path = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(binary_name)))
        .filter(|p| is_executable(p))
        .map(|p| p.display().to_string());

    let path_location = find_binary_on_path("pi").map(|p| p.display().to_string());
    let on_path = path_location.is_some();
    let install_hint = build_install_hint(std::env::consts::OS, bundled_path.as_deref());

    CliInstallInfo {
        binary_name: binary_name.to_string(),
        bundled_path,
        on_path,
        path_location,
        install_hint,
    }
}

pub(crate) fn build_install_hint(os: &str, bundled_path: Option<&str>) -> String {
    let is_appimage = std::env::var_os("APPIMAGE").is_some();
    let appdir = std::env::var("APPDIR").ok();
    build_install_hint_with_env(os, bundled_path, is_appimage, appdir.as_deref())
}

fn build_install_hint_with_env(
    os: &str,
    bundled_path: Option<&str>,
    is_appimage: bool,
    appdir: Option<&str>,
) -> String {
    match os {
        "macos" => {
            let src =
                bundled_path.unwrap_or("/Applications/Profile Isolator.app/Contents/MacOS/pi");
            format!("sudo ln -sf {} /usr/local/bin/pi", posix_quote(src))
        }
        "windows" => {
            if let Some(dir) = bundled_path.and_then(|b| {
                let trimmed = b.trim_end_matches(['/', '\\']);
                trimmed.rsplit_once(['/', '\\']).map(|(parent, _)| parent)
            }) {
                let quoted = ps_quote(dir);
                format!(
                    "$d = '{quoted}'; $p = [Environment]::GetEnvironmentVariable('Path','User'); if (($p -split ';') -notcontains $d) {{ $next = if ([string]::IsNullOrEmpty($p)) {{ $d }} else {{ $p.TrimEnd(';') + ';' + $d }}; [Environment]::SetEnvironmentVariable('Path', $next, 'User') }} # Scoop installs the pi shim automatically"
                )
            } else {
                "$d = \"$env:LOCALAPPDATA\\Profile Isolator\"; $p = [Environment]::GetEnvironmentVariable('Path','User'); if (($p -split ';') -notcontains $d) { $next = if ([string]::IsNullOrEmpty($p)) { $d } else { $p.TrimEnd(';') + ';' + $d }; [Environment]::SetEnvironmentVariable('Path', $next, 'User') } # Scoop installs the pi shim automatically".to_string()
            }
        }
        _ => {
            let src = bundled_path.unwrap_or("/usr/bin/pi");
            let in_appimage = is_appimage
                || src.starts_with("/tmp/.mount_")
                || appdir
                    .filter(|d| !d.is_empty())
                    .is_some_and(|d| src.starts_with(d));
            if in_appimage {
                "# Install the .deb package for /usr/bin/pi, or run from an extracted AppImage"
                    .to_string()
            } else {
                format!("sudo ln -sf {} /usr/local/bin/pi", posix_quote(src))
            }
        }
    }
}

/// Testable CLI dispatcher returning a POSIX exit code (`0` ok, `1` runtime failure, `2` usage error, `127` CLI not found).
pub fn run_cli_with<W1: Write, W2: Write>(
    resolver: &PathResolver,
    args: &[String],
    stdout: &mut W1,
    stderr: &mut W2,
) -> i32 {
    let Some(cmd) = args.first().map(String::as_str) else {
        let _ = write!(stdout, "{USAGE}");
        return 0;
    };

    let rest = &args[1..];
    match cmd {
        "-h" | "--help" | "help" => {
            let _ = write!(stdout, "{USAGE}");
            0
        }
        "-V" | "--version" => {
            let _ = writeln!(stdout, "pi {}", env!("CARGO_PKG_VERSION"));
            0
        }
        "ls" => cmd_ls(resolver, rest, stdout, stderr),
        "env" => cmd_env(resolver, rest, stdout, stderr),
        "run" => cmd_run(resolver, rest, stdout, stderr),
        "test" => cmd_test(resolver, rest, stdout, stderr),
        "doctor" => cmd_doctor(resolver, rest, stdout, stderr),
        other => {
            let _ = writeln!(
                stderr,
                "error: unknown command '{other}'. Run 'pi --help' for usage."
            );
            2
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EngineProfilesJson {
    engine: String,
    profiles: Vec<ProfileSummary>,
}

fn cmd_ls<W1: Write, W2: Write>(
    resolver: &PathResolver,
    args: &[String],
    stdout: &mut W1,
    stderr: &mut W2,
) -> i32 {
    let mut json = false;
    let mut engine_arg: Option<String> = None;
    let mut after_double_dash = false;

    for arg in args {
        if !after_double_dash && arg == "--" {
            after_double_dash = true;
            continue;
        }
        if !after_double_dash {
            match arg.as_str() {
                "-h" | "--help" => {
                    let _ = write!(stdout, "{USAGE}");
                    return 0;
                }
                "--json" => {
                    json = true;
                    continue;
                }
                a if a.starts_with('-') => {
                    let _ = writeln!(stderr, "error: unknown flag '{a}' for 'pi ls'.");
                    return 2;
                }
                _ => {}
            }
        }
        if engine_arg.is_some() {
            let _ = writeln!(stderr, "error: unexpected argument '{arg}' for 'pi ls'.");
            return 2;
        }
        engine_arg = Some(arg.clone());
    }

    if let Some(eng_key) = engine_arg {
        if let Err(e) = get_engine(&eng_key) {
            let _ = writeln!(stderr, "error: {e}");
            return 2;
        }
        let profiles = match list_profiles_with(resolver, &eng_key) {
            Ok(p) => p,
            Err(e) => {
                let _ = writeln!(stderr, "error: {e}");
                return 1;
            }
        };
        if json {
            match serde_json::to_string_pretty(&profiles) {
                Ok(s) => {
                    let _ = writeln!(stdout, "{s}");
                    0
                }
                Err(e) => {
                    let _ = writeln!(stderr, "error: {e}");
                    1
                }
            }
        } else {
            let rows: Vec<(&str, &ProfileSummary)> =
                profiles.iter().map(|p| (eng_key.as_str(), p)).collect();
            write_profiles_table(&rows, stdout);
            0
        }
    } else {
        let mut grouped = Vec::new();
        for eng in all_engines() {
            let profiles = match list_profiles_with(resolver, &eng.key) {
                Ok(p) => p,
                Err(e) => {
                    let _ = writeln!(stderr, "error: {e}");
                    return 1;
                }
            };
            grouped.push(EngineProfilesJson {
                engine: eng.key,
                profiles,
            });
        }
        if json {
            match serde_json::to_string_pretty(&grouped) {
                Ok(s) => {
                    let _ = writeln!(stdout, "{s}");
                    0
                }
                Err(e) => {
                    let _ = writeln!(stderr, "error: {e}");
                    1
                }
            }
        } else {
            let mut rows = Vec::new();
            for g in &grouped {
                for p in &g.profiles {
                    rows.push((g.engine.as_str(), p));
                }
            }
            write_profiles_table(&rows, stdout);
            0
        }
    }
}

fn strip_control_chars(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

fn write_profiles_table<W: Write>(rows: &[(&str, &ProfileSummary)], stdout: &mut W) {
    if rows.is_empty() {
        let _ = writeln!(stdout, "No profiles found.");
        return;
    }

    let formatted: Vec<[String; 6]> = rows
        .iter()
        .map(|(eng, p)| {
            let name = strip_control_chars(&p.name);
            let model = strip_control_chars(&p.model);
            let note = strip_control_chars(&p.note);
            [
                (*eng).to_string(),
                name,
                if model.is_empty() {
                    "-".to_string()
                } else {
                    model
                },
                if p.is_active {
                    "*".to_string()
                } else {
                    "-".to_string()
                },
                if note.is_empty() {
                    "-".to_string()
                } else {
                    note
                },
                p.extra_env_count.to_string(),
            ]
        })
        .collect();

    let headers = ["ENGINE", "PROFILE", "MODEL", "ACTIVE", "NOTE", "ENV"];
    let mut widths = [
        headers[0].len(),
        headers[1].len(),
        headers[2].len(),
        headers[3].len(),
        headers[4].len(),
        headers[5].len(),
    ];
    for row in &formatted {
        for (i, cell) in row.iter().enumerate() {
            widths[i] = widths[i].max(cell.chars().count());
        }
    }

    let _ = writeln!(
        stdout,
        "{:<w0$}  {:<w1$}  {:<w2$}  {:<w3$}  {:<w4$}  {}",
        headers[0],
        headers[1],
        headers[2],
        headers[3],
        headers[4],
        headers[5],
        w0 = widths[0],
        w1 = widths[1],
        w2 = widths[2],
        w3 = widths[3],
        w4 = widths[4],
    );
    for row in &formatted {
        let _ = writeln!(
            stdout,
            "{:<w0$}  {:<w1$}  {:<w2$}  {:<w3$}  {:<w4$}  {}",
            row[0],
            row[1],
            row[2],
            row[3],
            row[4],
            row[5],
            w0 = widths[0],
            w1 = widths[1],
            w2 = widths[2],
            w3 = widths[3],
            w4 = widths[4],
        );
    }
}

fn default_shell() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "pwsh"
    }
    #[cfg(not(target_os = "windows"))]
    {
        "posix"
    }
}

fn cmd_env<W1: Write, W2: Write>(
    resolver: &PathResolver,
    args: &[String],
    stdout: &mut W1,
    stderr: &mut W2,
) -> i32 {
    let mut shell = default_shell().to_string();
    let mut no_scrub = false;
    let mut pos: Vec<String> = Vec::new();
    let mut after_double_dash = false;
    let mut i = 0;

    while i < args.len() {
        let arg = args[i].as_str();
        if !after_double_dash && arg == "--" {
            after_double_dash = true;
            i += 1;
            continue;
        }
        if !after_double_dash {
            if let Some(val) = arg.strip_prefix("--shell=") {
                shell = val.to_string();
                i += 1;
                continue;
            }
            match arg {
                "-h" | "--help" => {
                    let _ = write!(stdout, "{USAGE}");
                    return 0;
                }
                "--no-scrub" => {
                    no_scrub = true;
                    i += 1;
                    continue;
                }
                "--shell" => {
                    let Some(val) = args.get(i + 1) else {
                        let _ = writeln!(
                            stderr,
                            "error: '--shell' requires a value (posix|pwsh|cmd)."
                        );
                        return 2;
                    };
                    shell = val.clone();
                    i += 2;
                    continue;
                }
                a if a.starts_with('-') => {
                    let _ = writeln!(stderr, "error: unknown flag '{a}' for 'pi env'.");
                    return 2;
                }
                _ => {}
            }
        }
        pos.push(args[i].clone());
        i += 1;
    }

    if !matches!(shell.as_str(), "posix" | "pwsh" | "cmd") {
        let _ = writeln!(
            stderr,
            "error: unsupported shell '{shell}' (expected posix, pwsh, or cmd)."
        );
        return 2;
    }
    if pos.len() != 2 {
        let _ = writeln!(
            stderr,
            "error: usage: pi env <engine> <profile> [--shell posix|pwsh|cmd] [--no-scrub]"
        );
        return 2;
    }

    let engine = match get_engine(&pos[0]) {
        Ok(e) => e,
        Err(e) => {
            let _ = writeln!(stderr, "error: {e}");
            return 2;
        }
    };
    let safe_profile = match safe_name(&pos[1]) {
        Ok(s) => s,
        Err(e) => {
            let _ = writeln!(stderr, "error: {e}");
            return 2;
        }
    };
    let path = match resolver.profile_path(&engine, &safe_profile) {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(stderr, "error: {e}");
            return 2;
        }
    };
    if !path.is_dir() {
        let _ = writeln!(
            stderr,
            "error: profile '{safe_profile}' not found for engine '{}'.",
            engine.key
        );
        return 1;
    }

    let scrub = !no_scrub
        && load_global_settings_with(resolver)
            .map(|g| g.scrub_conflicting_env)
            .unwrap_or(true);
    let wd = resolver.resolve_work_dir(None);
    let spec = build_launch_spec(&engine, &path, &safe_profile, wd, None, vec![], scrub);
    let pairs = spec.env_pairs();

    match shell.as_str() {
        "posix" => {
            let unsets = format_posix_unsets(&spec.unset_vars);
            if !unsets.is_empty() {
                let _ = writeln!(stdout, "{unsets}");
            }
            for pair in &pairs {
                let line = format_posix_exports(&[*pair]);
                if !line.is_empty() {
                    let _ = writeln!(stdout, "{line}");
                }
            }
        }
        "pwsh" => {
            for line in format_powershell_unset_lines(&spec.unset_vars) {
                let _ = writeln!(stdout, "{line}");
            }
            for line in format_powershell_env_lines(&pairs) {
                let _ = writeln!(stdout, "{line}");
            }
        }
        "cmd" => {
            let exports = match format_cmd_exports_checked(&pairs) {
                Ok(lines) => lines,
                Err(msg) => {
                    let _ = writeln!(stderr, "error: {msg}");
                    return 2;
                }
            };
            for line in format_cmd_unsets(&spec.unset_vars) {
                let _ = writeln!(stdout, "{line}");
            }
            for line in exports {
                let _ = writeln!(stdout, "{line}");
            }
        }
        _ => unreachable!(),
    }

    0
}

fn build_cli_command(cli: &str, cli_args: &[String]) -> Command {
    #[cfg(windows)]
    {
        let mut launch_path = std::path::PathBuf::from(cli);
        let ext = launch_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "ps1" {
            let sibling = launch_path.with_extension("cmd");
            if sibling.is_file() {
                launch_path = sibling;
            }
        }
        let eff_ext = launch_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if eff_ext == "ps1" {
            let mut cmd = Command::new("powershell.exe");
            cmd.args(["-NoProfile", "-File"])
                .arg(&launch_path)
                .args(cli_args);
            cmd
        } else {
            // Spawn `.cmd`/`.bat` directly so Rust std applies CVE-2024-24576 argument escaping
            // and avoids `cmd.exe /C` quote stripping on paths containing spaces.
            let mut cmd = Command::new(&launch_path);
            cmd.args(cli_args);
            cmd
        }
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new(cli);
        cmd.args(cli_args);
        cmd
    }
}

fn cmd_run<W1: Write, W2: Write>(
    resolver: &PathResolver,
    args: &[String],
    stdout: &mut W1,
    stderr: &mut W2,
) -> i32 {
    let mut cwd_arg: Option<String> = None;
    let mut no_scrub = false;
    let mut pos: Vec<String> = Vec::new();
    let mut cli_args: Vec<String> = Vec::new();
    let mut i = 0;

    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "--" {
            cli_args.extend(args[i + 1..].iter().cloned());
            break;
        }
        if let Some(val) = arg.strip_prefix("--cwd=") {
            cwd_arg = Some(val.to_string());
            i += 1;
            continue;
        }
        match arg {
            "-h" | "--help" => {
                let _ = write!(stdout, "{USAGE}");
                return 0;
            }
            "--no-scrub" => no_scrub = true,
            "--cwd" => {
                let Some(val) = args.get(i + 1) else {
                    let _ = writeln!(stderr, "error: '--cwd' requires a directory path.");
                    return 2;
                };
                cwd_arg = Some(val.clone());
                i += 1;
            }
            a if a.starts_with('-') => {
                let _ = writeln!(stderr, "error: unknown flag '{a}' for 'pi run'.");
                return 2;
            }
            _ => pos.push(args[i].clone()),
        }
        i += 1;
    }

    if pos.len() != 2 {
        let _ = writeln!(
            stderr,
            "error: usage: pi run <engine> <profile> [--cwd <dir>] [--no-scrub] [-- <args>...]"
        );
        return 2;
    }

    let engine = match get_engine(&pos[0]) {
        Ok(e) => e,
        Err(e) => {
            let _ = writeln!(stderr, "error: {e}");
            return 2;
        }
    };
    let safe_profile = match safe_name(&pos[1]) {
        Ok(s) => s,
        Err(e) => {
            let _ = writeln!(stderr, "error: {e}");
            return 2;
        }
    };
    let path = match resolver.profile_path(&engine, &safe_profile) {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(stderr, "error: {e}");
            return 2;
        }
    };
    if !path.is_dir() {
        let _ = writeln!(
            stderr,
            "error: profile '{safe_profile}' not found for engine '{}'.",
            engine.key
        );
        return 1;
    }

    let raw_wd = if let Some(ref c) = cwd_arg {
        c.trim().to_string()
    } else {
        std::env::current_dir()
            .ok()
            .map(|p| p.display().to_string())
            .unwrap_or_default()
    };
    let wd = match validate_work_dir(resolver, &raw_wd) {
        Ok(w) => w,
        Err(e) => {
            let _ = writeln!(stderr, "error: {e}");
            return 1;
        }
    };

    if engine.key == "opencode" {
        ensure_opencode_xdg_dirs(&path);
    }

    let mut warnings = Vec::new();
    repair_runtime_sqlite_dbs(&engine, &path, &mut warnings);
    prepare_session_view(resolver, &engine, &path, &raw_wd, &wd, &mut warnings);
    for w in &warnings {
        let _ = writeln!(stderr, "warning: {w}");
    }

    let Some(cli) = find_cli(&engine) else {
        let _ = writeln!(
            stderr,
            "error: {} not found on PATH (looked for: {}).",
            engine.command_names[0],
            engine.command_names.join(", ")
        );
        return 127;
    };

    let scrub = !no_scrub
        && load_global_settings_with(resolver)
            .map(|g| g.scrub_conflicting_env)
            .unwrap_or(true);
    let spec = build_launch_spec(
        &engine,
        &path,
        &safe_profile,
        wd.clone(),
        Some(cli.clone()),
        cli_args,
        scrub,
    );

    let mut cmd = build_cli_command(&cli, &spec.cli_args);
    cmd.current_dir(Path::new(&wd))
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    apply_launch_env(&mut cmd, &spec);

    match cmd.status() {
        Ok(status) => status.code().unwrap_or(1),
        Err(e) => {
            let _ = writeln!(stderr, "error: failed to spawn '{cli}': {e}");
            1
        }
    }
}

fn cmd_test<W1: Write, W2: Write>(
    resolver: &PathResolver,
    args: &[String],
    stdout: &mut W1,
    stderr: &mut W2,
) -> i32 {
    let mut json = false;
    let mut pos: Vec<String> = Vec::new();
    let mut after_double_dash = false;

    for arg in args {
        if !after_double_dash && arg == "--" {
            after_double_dash = true;
            continue;
        }
        if !after_double_dash {
            match arg.as_str() {
                "-h" | "--help" => {
                    let _ = write!(stdout, "{USAGE}");
                    return 0;
                }
                "--json" => {
                    json = true;
                    continue;
                }
                a if a.starts_with('-') => {
                    let _ = writeln!(stderr, "error: unknown flag '{a}' for 'pi test'.");
                    return 2;
                }
                _ => {}
            }
        }
        pos.push(arg.clone());
    }

    if pos.len() != 2 {
        let _ = writeln!(stderr, "error: usage: pi test <engine> <profile> [--json]");
        return 2;
    }

    let engine = match get_engine(&pos[0]) {
        Ok(e) => e,
        Err(e) => {
            let _ = writeln!(stderr, "error: {e}");
            return 2;
        }
    };
    let safe_profile = match safe_name(&pos[1]) {
        Ok(s) => s,
        Err(e) => {
            let _ = writeln!(stderr, "error: {e}");
            return 2;
        }
    };
    let path = match resolver.profile_path(&engine, &safe_profile) {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(stderr, "error: {e}");
            return 2;
        }
    };
    if !path.is_dir() {
        let _ = writeln!(
            stderr,
            "error: profile '{safe_profile}' not found for engine '{}'.",
            engine.key
        );
        return 1;
    }

    let res = match test_connection_with(
        resolver,
        &engine.key,
        None,
        None,
        None,
        Some(&safe_profile),
        None,
        None,
    ) {
        Ok(r) => r,
        Err(e) => {
            let _ = writeln!(stderr, "error: {e}");
            return 1;
        }
    };

    if json {
        match serde_json::to_string_pretty(&res) {
            Ok(s) => {
                let _ = writeln!(stdout, "{s}");
            }
            Err(e) => {
                let _ = writeln!(stderr, "error: {e}");
                return 1;
            }
        }
    } else {
        let status_label = if res.ok { "OK" } else { "FAIL" };
        let _ = writeln!(
            stdout,
            "{status_label} ({}ms) {} — {}",
            res.latency_ms, res.endpoint, res.message
        );
    }

    if res.ok {
        0
    } else {
        1
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DoctorEngineJson {
    engine: String,
    cli: CliStatus,
    report: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DoctorJson {
    healthy: bool,
    audit: IsolationAudit,
    reports: Vec<DoctorEngineJson>,
}

fn cmd_doctor<W1: Write, W2: Write>(
    resolver: &PathResolver,
    args: &[String],
    stdout: &mut W1,
    stderr: &mut W2,
) -> i32 {
    let mut json = false;
    let mut pos: Vec<String> = Vec::new();
    let mut after_double_dash = false;

    for arg in args {
        if !after_double_dash && arg == "--" {
            after_double_dash = true;
            continue;
        }
        if !after_double_dash {
            match arg.as_str() {
                "-h" | "--help" => {
                    let _ = write!(stdout, "{USAGE}");
                    return 0;
                }
                "--json" => {
                    json = true;
                    continue;
                }
                a if a.starts_with('-') => {
                    let _ = writeln!(stderr, "error: unknown flag '{a}' for 'pi doctor'.");
                    return 2;
                }
                _ => {}
            }
        }
        pos.push(arg.clone());
    }

    if pos.len() > 2 {
        let _ = writeln!(
            stderr,
            "error: usage: pi doctor [engine] [profile] [--json]"
        );
        return 2;
    }

    let target_engines = if let Some(eng_key) = pos.first() {
        match get_engine(eng_key) {
            Ok(e) => vec![e],
            Err(e) => {
                let _ = writeln!(stderr, "error: {e}");
                return 2;
            }
        }
    } else {
        all_engines()
    };

    let profile_filter = if let Some(raw_prof) = pos.get(1) {
        match safe_name(raw_prof) {
            Ok(s) => Some(s),
            Err(e) => {
                let _ = writeln!(stderr, "error: {e}");
                return 2;
            }
        }
    } else {
        None
    };

    let engine_filter = pos.first().map(String::as_str);
    let cwd = std::env::current_dir()
        .ok()
        .map(|p| p.display().to_string());
    let audit = match isolation_audit_with(resolver, engine_filter, cwd.as_deref()) {
        Ok(a) => a,
        Err(e) => {
            let _ = writeln!(stderr, "error: {e}");
            return 1;
        }
    };

    let mut reports = Vec::with_capacity(target_engines.len());
    for eng in &target_engines {
        let cli = cli_status_for_engine(eng, false, resolver);
        let report = match doctor_report_with(resolver, &eng.key, profile_filter.clone()) {
            Ok(r) => r,
            Err(e) => {
                let _ = writeln!(stderr, "error: {e}");
                return 1;
            }
        };
        reports.push(DoctorEngineJson {
            engine: eng.key.clone(),
            cli,
            report,
        });
    }

    let has_audit_warn = audit.findings.iter().any(|f| f.severity == "warn");
    let has_targeted_issue = if engine_filter.is_some() {
        reports
            .iter()
            .any(|r| r.report.lines().any(|l| l.starts_with("[!!]")))
    } else {
        false
    };
    let healthy = !has_audit_warn && !has_targeted_issue;

    if json {
        let payload = DoctorJson {
            healthy,
            audit,
            reports,
        };
        match serde_json::to_string_pretty(&payload) {
            Ok(s) => {
                let _ = writeln!(stdout, "{s}");
            }
            Err(e) => {
                let _ = writeln!(stderr, "error: {e}");
                return 1;
            }
        }
    } else {
        for (idx, r) in reports.iter().enumerate() {
            if idx > 0 {
                let _ = writeln!(stdout);
            }
            let _ = writeln!(stdout, "{}", r.report);
        }
        if !audit.findings.is_empty() {
            let _ = writeln!(stdout, "\n--- isolation audit ---");
            for f in &audit.findings {
                let tag = if f.severity == "warn" { "[!!]" } else { "[ii]" };
                let _ = writeln!(stdout, "{tag} [{}] {}", f.engine, f.title);
            }
        }
    }

    if healthy {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{create_profile_with, save_profile_file_with, set_profile_meta_with};
    use crate::test_support::TempDir;
    use std::collections::BTreeMap;

    fn run(resolver: &PathResolver, args: &[&str]) -> (i32, String, String) {
        let owned: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_cli_with(resolver, &owned, &mut out, &mut err);
        (
            code,
            String::from_utf8_lossy(&out).to_string(),
            String::from_utf8_lossy(&err).to_string(),
        )
    }

    #[test]
    fn help_version_and_unknown_command() {
        let tmp = TempDir::new("pi-basic");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());

        for flag in ["--help", "-h", "help"] {
            let (code, out, err) = run(&resolver, &[flag]);
            assert_eq!(code, 0);
            assert!(out.contains("Usage:"));
            assert!(err.is_empty());
        }

        for flag in ["--version", "-V"] {
            let (code, out, err) = run(&resolver, &[flag]);
            assert_eq!(code, 0);
            assert_eq!(out.trim(), format!("pi {}", env!("CARGO_PKG_VERSION")));
            assert!(err.is_empty());
        }

        let (code, _, err) = run(&resolver, &["bogus"]);
        assert_eq!(code, 2);
        assert!(err.contains("unknown command"));

        let (code_flag, _, _) = run(&resolver, &["ls", "--nope"]);
        assert_eq!(code_flag, 2);
    }

    #[test]
    fn ls_and_ls_json_never_leak_secrets() {
        let tmp = TempDir::new("pi-ls");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        create_profile_with(&resolver, "codex", "work", false, false).unwrap();
        save_profile_file_with(
            &resolver,
            "codex",
            "work",
            "config",
            "model = \"gpt-5.4\"\n",
        )
        .unwrap();
        let mut env = BTreeMap::new();
        env.insert("CUSTOM_API_KEY".into(), "sk-never-show-in-ls".into());
        set_profile_meta_with(&resolver, "codex", "work", "Main acct", env).unwrap();

        let (code, out, err) = run(&resolver, &["ls"]);
        assert_eq!(code, 0, "stderr: {err}");
        assert!(out.contains("codex"));
        assert!(out.contains("work"));
        assert!(out.contains("gpt-5.4"));
        assert!(out.contains("Main acct"));
        assert!(!out.contains("sk-never-show-in-ls"));

        let (code_all, out_all, _) = run(&resolver, &["ls", "--json"]);
        assert_eq!(code_all, 0);
        assert!(!out_all.contains("sk-never-show-in-ls"));
        let val_all: serde_json::Value = serde_json::from_str(&out_all).unwrap();
        let arr = val_all.as_array().unwrap();
        assert_eq!(arr.len(), 5);
        assert_eq!(arr[0]["engine"], "codex");
        assert_eq!(arr[0]["profiles"][0]["note"], "Main acct");
        assert_eq!(arr[0]["profiles"][0]["extraEnvCount"], 1);

        let (code_eng, out_eng, _) = run(&resolver, &["ls", "codex", "--json"]);
        assert_eq!(code_eng, 0);
        let val_eng: serde_json::Value = serde_json::from_str(&out_eng).unwrap();
        assert_eq!(val_eng.as_array().unwrap().len(), 1);
        assert_eq!(val_eng[0]["name"], "work");
    }

    #[test]
    fn env_supports_posix_pwsh_cmd_no_scrub_and_rejects_traversal() {
        let tmp = TempDir::new("pi-env");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        create_profile_with(&resolver, "codex", "work", false, false).unwrap();
        let mut env = BTreeMap::new();
        env.insert("HTTPS_PROXY".into(), "http://127.0.0.1:7890".into());
        env.insert("SAFE_VAR".into(), "hello world".into());
        set_profile_meta_with(&resolver, "codex", "work", "", env).unwrap();

        let (code, posix, _) = run(&resolver, &["env", "codex", "work", "--shell", "posix"]);
        assert_eq!(code, 0);
        assert!(posix.contains("unset OPENAI_API_KEY"));
        assert!(posix.contains("export CODEX_HOME="));
        assert!(posix.contains("export HTTPS_PROXY=http://127.0.0.1:7890"));
        assert!(posix.find("unset ").unwrap() < posix.find("export CODEX_HOME=").unwrap());

        let (code, pwsh, _) = run(&resolver, &["env", "codex", "work", "--shell=pwsh"]);
        assert_eq!(code, 0);
        assert!(pwsh.contains("Remove-Item Env:OPENAI_API_KEY"));
        assert!(pwsh.contains("$env:CODEX_HOME = '"));
        assert!(pwsh.contains("$env:HTTPS_PROXY = 'http://127.0.0.1:7890'"));

        let (code, cmd_out, _) = run(&resolver, &["env", "codex", "work", "--shell", "cmd"]);
        assert_eq!(code, 0);
        assert!(cmd_out.contains("set OPENAI_API_KEY="));
        assert!(cmd_out.contains("set \"CODEX_HOME="));
        assert!(cmd_out.contains("set \"SAFE_VAR=hello world\""));

        // Unsafe cmd.exe chars (%, !, ") fail with exit 2 and emit nothing on stdout
        let mut unsafe_env = BTreeMap::new();
        unsafe_env.insert("PCT_VAR".into(), "100%".into());
        set_profile_meta_with(&resolver, "codex", "work", "", unsafe_env).unwrap();
        let (code_bad, out_bad, err_bad) =
            run(&resolver, &["env", "codex", "work", "--shell", "cmd"]);
        assert_eq!(code_bad, 2);
        assert!(out_bad.is_empty());
        assert!(err_bad.contains("PCT_VAR"));
        assert!(err_bad.contains("--shell pwsh"));

        let (code, no_scrub, _) = run(
            &resolver,
            &["env", "codex", "work", "--shell", "posix", "--no-scrub"],
        );
        assert_eq!(code, 0);
        assert!(!no_scrub.contains("unset "));
        assert!(no_scrub.contains("export CODEX_HOME="));

        // `--` option terminator lets hyphen-prefixed profile names be parsed as positional args
        create_profile_with(&resolver, "codex", "-dash", false, false).unwrap();
        let (code_dash, out_dash, _) = run(&resolver, &["env", "--", "codex", "-dash"]);
        assert_eq!(code_dash, 0);
        assert!(out_dash.contains("-dash"));

        // `--shell=sh` must not strip `sh` via trim_start_matches
        let (code_sh, _, err_sh) = run(&resolver, &["env", "codex", "work", "--shell=sh"]);
        assert_eq!(code_sh, 2);
        assert!(err_sh.contains("'sh'"));

        // Unknown shell & traversal rejected with exit 2
        assert_eq!(
            run(&resolver, &["env", "codex", "work", "--shell", "fish"]).0,
            2
        );
        assert_eq!(run(&resolver, &["env", "codex", "../evil"]).0, 2);
        assert_eq!(run(&resolver, &["env", "codex", "missing"]).0, 1);
        assert_eq!(run(&resolver, &["env", "unknown", "work"]).0, 2);
    }

    #[test]
    fn install_hint_matches_all_platforms() {
        let mac = build_install_hint_with_env("macos", None, false, None);
        assert_eq!(
            mac,
            "sudo ln -sf '/Applications/Profile Isolator.app/Contents/MacOS/pi' /usr/local/bin/pi"
        );

        let mac_inject = build_install_hint_with_env("macos", Some("/tmp/$(id)/pi"), false, None);
        assert_eq!(mac_inject, "sudo ln -sf '/tmp/$(id)/pi' /usr/local/bin/pi");

        let linux = build_install_hint_with_env("linux", Some("/opt/pi/pi"), false, None);
        assert_eq!(linux, "sudo ln -sf /opt/pi/pi /usr/local/bin/pi");

        let appimg =
            build_install_hint_with_env("linux", Some("/tmp/.mount_PI123/usr/bin/pi"), false, None);
        assert!(appimg.contains(".deb"));
        assert!(!appimg.contains("/tmp/.mount_"));

        let appimg_env = build_install_hint_with_env("linux", Some("/usr/bin/pi"), true, None);
        assert!(appimg_env.contains(".deb"));

        let win = build_install_hint_with_env(
            "windows",
            Some(r"C:\Program Files\Profile Isolator\pi.exe"),
            false,
            None,
        );
        assert!(win.contains(r"C:\Program Files\Profile Isolator"));
        assert!(win.contains("IsNullOrEmpty($p)"));
        assert!(win.contains("Scoop"));

        let win_fb = build_install_hint_with_env("windows", None, false, None);
        assert!(win_fb.contains(r"$env:LOCALAPPDATA\Profile Isolator"));
        assert!(!win_fb.contains(r"\Programs\"));
        assert!(win_fb.contains("IsNullOrEmpty($p)"));
    }

    #[test]
    fn write_profiles_table_strips_control_chars() {
        let summary = ProfileSummary {
            name: "p\x1b[31m".into(),
            path: "/tmp/p".into(),
            model: "gpt\n-5".into(),
            provider: String::new(),
            provider_name: String::new(),
            base_url: String::new(),
            has_config: true,
            has_auth: false,
            has_catalog: false,
            is_active: false,
            sessions_shared: false,
            sessions_share_target: String::new(),
            session_mode: "isolated".into(),
            project_view_cwd: None,
            note: "ok\x1b]0;title\x07".into(),
            extra_env_count: 0,
        };
        let mut out = Vec::new();
        write_profiles_table(&[("codex", &summary)], &mut out);
        let text = String::from_utf8(out).unwrap();
        assert!(!text.contains('\x1b'));
        assert!(!text.contains('\x07'));
        assert!(text.contains("gpt-5"));
    }

    #[test]
    fn test_and_doctor_commands_report_status_and_exit_codes() {
        let tmp = TempDir::new("pi-test-doctor");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        create_profile_with(&resolver, "codex", "work", false, false).unwrap();
        // Clear API key so `test` returns ok=false without making a network request
        save_profile_file_with(&resolver, "codex", "work", "auth", "{}\n").unwrap();

        let (code, out, _) = run(&resolver, &["test", "codex", "work", "--json"]);
        assert_eq!(code, 1);
        let parsed: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(parsed["ok"], false);
        assert_eq!(parsed["models"], serde_json::json!([]));

        assert_eq!(run(&resolver, &["test", "codex", "nope"]).0, 1);
        assert_eq!(run(&resolver, &["test", "codex", "../nope"]).0, 2);

        let (doc_code, doc_out, _) = run(&resolver, &["doctor", "--json"]);
        assert_eq!(doc_code, 0);
        let doc_val: serde_json::Value = serde_json::from_str(&doc_out).unwrap();
        assert_eq!(doc_val["healthy"], true);
        assert_eq!(doc_val["reports"].as_array().unwrap().len(), 5);

        assert_eq!(run(&resolver, &["doctor", "unknown"]).0, 2);
        assert_eq!(run(&resolver, &["doctor", "codex", "../bad"]).0, 2);
    }
}
