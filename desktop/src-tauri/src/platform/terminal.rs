//! Cross-platform terminal emulator detection and profile launching
//! (Windows, macOS, Linux + custom command template).

use crate::error::{AppError, AppResult};
use crate::models::TerminalInfo;
use crate::platform::cli::find_binary_on_path;
use crate::platform::process::ps_quote;
#[cfg(any(target_os = "windows", target_os = "macos"))]
use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone)]
pub struct LaunchSpec {
    /// Ordered environment variable pairs to inject (first entry is the primary profile env var).
    pub env_vars: Vec<(String, String)>,
    /// Conflicting host environment variable names to unset before injecting profile env vars.
    pub unset_vars: Vec<String>,
    pub work_dir: String,
    pub title: String,
    pub cli_path: Option<String>,
    pub cli_args: Vec<String>,
    pub engine_key: String,
    pub profile_name: String,
    pub engine_cmd_name: String,
}

impl LaunchSpec {
    /// Primary profile environment variable `(key, value)` (used by custom `{env_key}`/`{env_val}`).
    pub fn primary_env(&self) -> (&str, &str) {
        self.env_vars
            .first()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .unwrap_or(("", ""))
    }

    /// Borrow env pairs as a slice-friendly `Vec<(&str, &str)>`.
    pub fn env_pairs(&self) -> Vec<(&str, &str)> {
        self.env_vars
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect()
    }
}

fn is_safe_env_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let Some(&first) = bytes.first() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == b'_')
        && bytes[1..]
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Remove conflicting env vars and apply profile env vars to a child `Command`.
pub(crate) fn apply_launch_env(cmd: &mut Command, spec: &LaunchSpec) {
    for k in &spec.unset_vars {
        if is_safe_env_name(k) {
            cmd.env_remove(k);
        }
    }
    for (k, v) in &spec.env_vars {
        if is_safe_env_name(k) {
            cmd.env(k, v);
        }
    }
}

/// Format conflicting environment variable names as a single POSIX `unset VAR1 VAR2 ...` statement.
pub fn format_posix_unsets(unset_vars: &[String]) -> String {
    let vars: Vec<&str> = unset_vars
        .iter()
        .map(String::as_str)
        .filter(|v| is_safe_env_name(v))
        .collect();
    if vars.is_empty() {
        String::new()
    } else {
        format!("unset {}", vars.join(" "))
    }
}

/// Format an ordered list of `(key, value)` pairs as POSIX `export KEY='VAL'` statements.
pub fn format_posix_exports(env_vars: &[(&str, &str)]) -> String {
    env_vars
        .iter()
        .filter(|(k, _)| is_safe_env_name(k))
        .map(|(k, v)| format!("export {k}={}", posix_quote(v)))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Format conflicting environment variable names as PowerShell `Remove-Item Env:<KEY>` lines.
pub fn format_powershell_unset_lines(unset_vars: &[String]) -> Vec<String> {
    unset_vars
        .iter()
        .filter(|k| is_safe_env_name(k))
        .map(|k| format!("Remove-Item Env:{k} -ErrorAction SilentlyContinue"))
        .collect()
}

/// Format an ordered list of `(key, value)` pairs as PowerShell `$env:KEY = 'VAL'` lines.
pub fn format_powershell_env_lines(env_vars: &[(&str, &str)]) -> Vec<String> {
    env_vars
        .iter()
        .filter(|(k, _)| is_safe_env_name(k))
        .map(|(k, v)| format!("$env:{k} = '{}'", ps_quote(v)))
        .collect()
}

/// Format conflicting environment variable names as Windows `cmd.exe` `set KEY=` statements
/// (quote-free so Rust's Windows `Command::arg` MSVC escaping never corrupts them).
pub fn format_cmd_unsets(unset_vars: &[String]) -> Vec<String> {
    unset_vars
        .iter()
        .filter(|k| is_safe_env_name(k))
        .map(|k| format!("set {k}="))
        .collect()
}

/// Format an ordered list of `(key, value)` pairs as Windows `cmd.exe` `set "KEY=VAL"` lines.
/// Filters unsafe variable names and rejects any value containing `%`, `!`, `"`, or control
/// characters rather than emitting lossy or injectable `cmd.exe` expansions.
pub fn format_cmd_exports_checked(env_vars: &[(&str, &str)]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for &(k, v) in env_vars {
        if !is_safe_env_name(k) {
            continue;
        }
        if v.chars()
            .any(|c| matches!(c, '%' | '!' | '"') || c.is_control())
        {
            return Err(format!(
                "Environment variable '{k}' contains characters that cannot be safely emitted for cmd.exe (%, !, or \"). Use --shell pwsh or `pi run` instead."
            ));
        }
        out.push(format!("set \"{k}={v}\""));
    }
    Ok(out)
}

/// Alias for [`format_cmd_exports_checked`].
pub fn format_cmd_exports(env_vars: &[(&str, &str)]) -> Result<Vec<String>, String> {
    format_cmd_exports_checked(env_vars)
}

fn effective_cmd_unsets(spec: &LaunchSpec) -> Vec<String> {
    spec.unset_vars
        .iter()
        .filter(|u| {
            !spec
                .env_vars
                .iter()
                .any(|(k, _)| is_safe_env_name(k) && k.eq_ignore_ascii_case(u))
        })
        .cloned()
        .collect()
}

fn format_cmd_unset_prefix(unset_vars: &[String]) -> String {
    let unsets = format_cmd_unsets(unset_vars);
    if unsets.is_empty() {
        String::new()
    } else {
        // No space before `&` (otherwise `cmd.exe` assigns a space to the variable),
        // and unconditional `&` (not `&&`) because `set UNDEFINED=` sets ERRORLEVEL=1.
        format!("{}&", unsets.join("&"))
    }
}

fn is_safe_cmd_banner_value(v: &str) -> bool {
    !v.is_empty()
        && v.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(
                    b,
                    b'_' | b'-' | b'.' | b'/' | b'\\' | b':' | b'@' | b'+' | b'='
                )
        })
}

/// Build the Windows `cmd.exe /k` prefix that scrubs conflicting env vars, sets the title,
/// and invokes `call` (followed by separate argv CLI path & args).
pub fn build_cmd_cli_prefix(spec: &LaunchSpec) -> String {
    let safe_title = sanitize_title(&spec.title);
    let unset_prefix = format_cmd_unset_prefix(&effective_cmd_unsets(spec));
    // Unconditional `&` ensures a non-zero ERRORLEVEL from `set UNDEFINED=` never aborts `call`.
    format!("{unset_prefix}title {safe_title} & call")
}

/// Build the Windows `cmd.exe /k` interactive banner displaying title and all injected env vars.
pub fn build_cmd_banner(spec: &LaunchSpec) -> String {
    let safe_title = sanitize_title(&spec.title);
    let unset_prefix = format_cmd_unset_prefix(&effective_cmd_unsets(spec));
    let mut parts = vec![
        format!("title {safe_title}"),
        format!(
            "echo [{}] profile = {}",
            spec.engine_key,
            sanitize_title(&spec.profile_name)
        ),
    ];
    for (k, v) in &spec.env_vars {
        if !is_safe_env_name(k) {
            continue;
        }
        if crate::engines::secrets::is_sensitive_env_entry(k, v) {
            parts.push(format!("echo [{}] {k} = (hidden)", spec.engine_key));
        } else if is_safe_cmd_banner_value(v) {
            parts.push(format!("echo [{}] {k} = {v}", spec.engine_key));
        } else {
            parts.push(format!("echo [{}] {k} = (set)", spec.engine_key));
        }
    }
    parts.push(format!("echo Type: {}", spec.engine_cmd_name));
    format!("{unset_prefix}{}", parts.join(" & "))
}

/// Detect available terminal emulators for the current OS.
/// Always starts with `"auto"` and ends with `"custom"`.
pub fn list_terminals() -> Vec<TerminalInfo> {
    let detected = detect_os_terminals();
    let auto_path = detected
        .iter()
        .find(|t| t.available)
        .and_then(|t| t.path.clone());

    let mut out = Vec::with_capacity(detected.len() + 2);
    out.push(TerminalInfo {
        id: "auto".into(),
        label: "Auto (Recommended)".into(),
        available: true,
        path: auto_path,
        is_default: true,
    });
    out.extend(detected);
    out.push(TerminalInfo {
        id: "custom".into(),
        label: "Custom Command".into(),
        available: true,
        path: None,
        is_default: false,
    });
    out
}

/// Launch a CLI or interactive terminal using the requested or configured terminal emulator.
/// Returns the identifier of the terminal actually used.
pub fn launch_in_terminal(
    spec: &LaunchSpec,
    preferred_terminal: Option<&str>,
    custom_cmd: Option<&str>,
) -> AppResult<String> {
    let pref = preferred_terminal
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("auto");

    if pref == "custom" {
        let tpl = custom_cmd
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                AppError::TerminalLaunch(
                    "Custom terminal selected, but no custom command template is configured."
                        .into(),
                )
            })?;
        launch_custom_template(spec, tpl)?;
        return Ok("custom".into());
    }

    let detected = detect_os_terminals();
    let chosen = if pref == "auto" {
        select_auto_terminal(&detected)
    } else {
        detected
            .iter()
            .find(|t| t.id == pref && t.available)
            .cloned()
            .or_else(|| select_auto_terminal(&detected))
    };

    let Some(term) = chosen else {
        return Err(AppError::TerminalLaunch(
            "No supported terminal emulator found on this system. Configure a Custom Command in Settings.".into(),
        ));
    };

    launch_os_terminal(&term, spec)?;
    Ok(term.id)
}

fn select_auto_terminal(detected: &[TerminalInfo]) -> Option<TerminalInfo> {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Ok(env_term) = std::env::var("TERMINAL") {
            let trimmed = env_term.trim();
            if !trimmed.is_empty() {
                let env_base = std::path::Path::new(trimmed)
                    .file_name()
                    .and_then(|f| f.to_str())
                    .unwrap_or(trimmed);
                if let Some(found) = detected.iter().find(|t| {
                    t.available
                        && (t.id.eq_ignore_ascii_case(trimmed)
                            || t.id.eq_ignore_ascii_case(env_base)
                            || t.path.as_deref().is_some_and(|p| p == trimmed)
                            || t.path
                                .as_deref()
                                .and_then(|p| std::path::Path::new(p).file_name())
                                .and_then(|f| f.to_str())
                                .is_some_and(|f| f.eq_ignore_ascii_case(env_base)))
                }) {
                    return Some(found.clone());
                }
            }
        }
    }
    detected.iter().find(|t| t.available).cloned()
}

/// Sanitize a window title for Windows `cmd` / terminal titles.
pub fn sanitize_title(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '&' | '|' | '<' | '>' | '^' | '"' | '%' | ';' | '!' => ' ',
            _ => c,
        })
        .collect()
}

/// Escape a string for AppleScript double-quoted string literals.
pub fn escape_applescript_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_control() {
            continue;
        }
        match c {
            '\\' => out.push_str(r"\\"),
            '"' => out.push_str(r#"\""#),
            _ => out.push(c),
        }
    }
    out
}

/// Quote a single argument safely for POSIX `/bin/sh`, `bash`, and `zsh`
/// (including interactive shells such as macOS Terminal.app `do script`).
pub fn posix_quote(s: &str) -> String {
    if s.is_empty() {
        return "''".to_string();
    }
    if s.bytes().all(|b| {
        b.is_ascii_alphanumeric()
            || matches!(b, b'_' | b'-' | b'.' | b'/' | b':' | b'@' | b'+' | b'=')
    }) {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Build a POSIX shell script that unsets conflicting env vars, exports all profile env vars,
/// changes to `work_dir`, sets window title, and either runs the CLI or prints the profile banner.
///
/// - When `already_interactive == true` (e.g. macOS `Terminal.app` `do script` and `Warp`, which
///   run inside an already-interactive shell): prepends a leading space (cleaner shell history
///   when `HIST_IGNORE_SPACE` is enabled) and omits `exec <shell> -i` so login/rc files do not
///   overwrite profile env vars.
/// - When `already_interactive == false` (terminals spawned via `shell -lc` or iTerm2): appends
///   `exec <shell> -i` (non-login interactive shell so `.zprofile`/`.bash_profile` are not re-run
///   while preserving PATH from `-l`).
pub fn build_posix_shell_script(
    spec: &LaunchSpec,
    user_shell: &str,
    already_interactive: bool,
) -> String {
    let pairs = spec.env_pairs();
    let unset_stmt = format_posix_unsets(&spec.unset_vars);
    let export_stmt = format_posix_exports(&pairs);
    let cd_stmt = format!("cd {}", posix_quote(&spec.work_dir));
    let title_stmt = format!("printf '\\033]0;%s\\007' {}", posix_quote(&spec.title));

    let mut stmts = Vec::new();
    if !unset_stmt.is_empty() {
        stmts.push(unset_stmt);
    }
    if !export_stmt.is_empty() {
        stmts.push(export_stmt);
    }
    stmts.push(cd_stmt);
    stmts.push(title_stmt);

    if let Some(ref cli) = spec.cli_path {
        let mut cmd_parts = vec![posix_quote(cli)];
        for a in &spec.cli_args {
            cmd_parts.push(posix_quote(a));
        }
        stmts.push(cmd_parts.join(" "));
    } else {
        stmts.push(format!(
            "printf '[%s] profile = %s\\n' {} {}",
            posix_quote(&spec.engine_key),
            posix_quote(&spec.profile_name),
        ));
        for (k, v) in pairs.iter().filter(|(k, _)| is_safe_env_name(k)) {
            let shown = if crate::engines::secrets::is_sensitive_env_entry(k, v) {
                "(hidden)"
            } else {
                v
            };
            stmts.push(format!(
                "printf '[%s] %s = %s\\n' {} {} {}",
                posix_quote(&spec.engine_key),
                posix_quote(k),
                posix_quote(shown),
            ));
        }
        stmts.push(format!(
            "printf 'Type: %s\\n\\n' {}",
            posix_quote(&spec.engine_cmd_name),
        ));
    }

    if !already_interactive {
        stmts.push(format!("exec {} -i", posix_quote(user_shell)));
    }

    let body = stmts.join("; ");
    if already_interactive {
        format!(" {body}")
    } else {
        body
    }
}

/// Build a PowerShell `-Command` payload that scrubs conflicting env vars, safely sets all
/// profile env vars, cwd, title, and runs the CLI or prints the interactive banner.
pub fn build_powershell_script(spec: &LaunchSpec) -> String {
    let pairs = spec.env_pairs();
    let mut lines = format_powershell_unset_lines(&spec.unset_vars);
    lines.extend(format_powershell_env_lines(&pairs));
    lines.push(format!(
        "Set-Location -LiteralPath '{}'",
        ps_quote(&spec.work_dir)
    ));
    lines.push(format!(
        "$Host.UI.RawUI.WindowTitle = '{}'",
        ps_quote(&sanitize_title(&spec.title))
    ));

    if let Some(ref cli) = spec.cli_path {
        let mut invoke = format!("& '{}'", ps_quote(cli));
        for a in &spec.cli_args {
            invoke.push_str(&format!(" '{}'", ps_quote(a)));
        }
        lines.push(invoke);
    } else {
        lines.push(format!(
            "Write-Host ('[{}] profile = {}') -ForegroundColor Green",
            ps_quote(&spec.engine_key),
            ps_quote(&spec.profile_name)
        ));
        for (k, v) in pairs.iter().filter(|(k, _)| is_safe_env_name(k)) {
            if crate::engines::secrets::is_sensitive_env_entry(k, v) {
                lines.push(format!(
                    "Write-Host ('[{}] {k} = (hidden)') -ForegroundColor DarkGray",
                    ps_quote(&spec.engine_key),
                ));
            } else {
                lines.push(format!(
                    "Write-Host ('[{}] {k} = ' + $env:{k}) -ForegroundColor DarkGray",
                    ps_quote(&spec.engine_key),
                ));
            }
        }
        lines.push(format!(
            "Write-Host 'Type: {}' -ForegroundColor DarkGray",
            ps_quote(&spec.engine_cmd_name)
        ));
    }

    lines.join("\n")
}

/// Expand a user-defined custom terminal command template into safe `(program, args)`.
/// Supported placeholders: `{cwd}`, `{env_key}`, `{env_val}`, `{title}`, `{cmd}`, `{args}`, `{command}`.
/// `{env_key}` and `{env_val}` expand to the primary profile env var while all `spec.env_vars`
/// are injected into the spawned process environment.
pub fn expand_custom_template(
    template: &str,
    spec: &LaunchSpec,
) -> AppResult<(String, Vec<String>)> {
    let raw_tokens = shlex::split(template).ok_or_else(|| {
        AppError::TerminalLaunch("Invalid custom terminal template (unclosed quote).".into())
    })?;
    if raw_tokens.is_empty() {
        return Err(AppError::TerminalLaunch(
            "Custom terminal command template is empty.".into(),
        ));
    }

    let (primary_key, primary_val) = spec.primary_env();
    let cli_str = spec.cli_path.as_deref().unwrap_or("");
    let args_joined = spec
        .cli_args
        .iter()
        .map(|a| posix_quote(a))
        .collect::<Vec<_>>()
        .join(" ");
    let full_cmd = if cli_str.is_empty() {
        String::new()
    } else if args_joined.is_empty() {
        posix_quote(cli_str)
    } else {
        format!("{} {}", posix_quote(cli_str), args_joined)
    };

    let expanded: Vec<String> = raw_tokens
        .into_iter()
        .map(|tok| {
            tok.replace("{cwd}", &spec.work_dir)
                .replace("{env_key}", primary_key)
                .replace("{env_val}", primary_val)
                .replace("{title}", &spec.title)
                .replace("{cmd}", cli_str)
                .replace("{args}", &args_joined)
                .replace("{command}", &full_cmd)
        })
        .collect();

    let prog = expanded[0].clone();
    let args = expanded[1..].to_vec();
    Ok((prog, args))
}

fn launch_custom_template(spec: &LaunchSpec, template: &str) -> AppResult<()> {
    let (prog, args) = expand_custom_template(template, spec)?;
    let mut cmd = Command::new(&prog);
    cmd.args(&args).current_dir(&spec.work_dir);
    apply_launch_env(&mut cmd, spec);
    cmd.spawn().map_err(|e| {
        AppError::TerminalLaunch(format!("Failed to launch custom terminal '{prog}': {e}"))
    })?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Windows implementation
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
fn detect_os_terminals() -> Vec<TerminalInfo> {
    let wt = find_binary_on_path("wt");
    let pwsh = find_binary_on_path("pwsh");
    let powershell =
        find_binary_on_path("powershell").unwrap_or_else(|| PathBuf::from("powershell.exe"));
    let cmd = find_binary_on_path("cmd").unwrap_or_else(|| PathBuf::from("cmd.exe"));

    vec![
        TerminalInfo {
            id: "wt".into(),
            label: "Windows Terminal".into(),
            available: wt.is_some(),
            path: wt.map(|p| p.display().to_string()),
            is_default: false,
        },
        TerminalInfo {
            id: "pwsh".into(),
            label: "PowerShell 7".into(),
            available: pwsh.is_some(),
            path: pwsh.map(|p| p.display().to_string()),
            is_default: false,
        },
        TerminalInfo {
            id: "powershell".into(),
            label: "Windows PowerShell".into(),
            available: true,
            path: Some(powershell.display().to_string()),
            is_default: false,
        },
        TerminalInfo {
            id: "cmd".into(),
            label: "Command Prompt".into(),
            available: true,
            path: Some(cmd.display().to_string()),
            is_default: false,
        },
    ]
}

#[cfg(target_os = "windows")]
fn resolve_windows_cli_path(cli: &str) -> AppResult<String> {
    let mut launch_path = PathBuf::from(cli);
    let ext = launch_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext.is_empty() || ext == "ps1" {
        let sibling = launch_path.with_extension("cmd");
        if sibling.is_file() {
            launch_path = sibling;
        }
    }
    if !launch_path.is_file() {
        return Err(AppError::CliNotFound(format!(
            "CLI not found: {}",
            launch_path.display()
        )));
    }
    Ok(launch_path.display().to_string())
}

#[cfg(any(target_os = "windows", test))]
fn escape_wt_arg(s: &str) -> String {
    s.replace(';', r"\;")
}

#[cfg(any(target_os = "windows", test))]
fn encode_powershell_command(script: &str) -> String {
    use base64::Engine as _;
    let mut bytes = Vec::with_capacity(script.len() * 2);
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[cfg(any(target_os = "windows", test))]
fn build_wt_args(spec: &LaunchSpec, shell_exe: &str) -> Vec<String> {
    let script = build_powershell_script(spec);
    vec![
        "-d".into(),
        escape_wt_arg(&spec.work_dir),
        "--title".into(),
        escape_wt_arg(&sanitize_title(&spec.title)),
        "--".into(),
        escape_wt_arg(shell_exe),
        "-NoLogo".into(),
        "-NoExit".into(),
        "-EncodedCommand".into(),
        encode_powershell_command(&script),
    ]
}

#[cfg(target_os = "windows")]
fn launch_os_terminal(term: &TerminalInfo, spec: &LaunchSpec) -> AppResult<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

    let mut effective_spec = spec.clone();
    if let Some(ref cli) = spec.cli_path {
        effective_spec.cli_path = Some(resolve_windows_cli_path(cli)?);
    }

    match term.id.as_str() {
        "wt" => {
            // Windows Terminal uses single-instance IPC (dropping parent env vars) and splits
            // subcommands on `;`. Escape `;` in path/title/shell args and pass the PowerShell
            // script via `-EncodedCommand` (UTF-16LE base64) so env values can never split tabs.
            let shell_exe = find_binary_on_path("pwsh")
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "powershell.exe".into());
            let wt_bin = term.path.as_deref().unwrap_or("wt.exe");
            let mut cmd = Command::new(wt_bin);
            apply_launch_env(&mut cmd, &effective_spec);
            cmd.args(build_wt_args(&effective_spec, &shell_exe))
                .spawn()
                .map_err(|e| {
                    AppError::TerminalLaunch(format!("Failed to launch Windows Terminal: {e}"))
                })?;
            Ok(())
        }
        "pwsh" | "powershell" => {
            let exe = term.path.as_deref().unwrap_or(if term.id == "pwsh" {
                "pwsh.exe"
            } else {
                "powershell.exe"
            });
            let script = build_powershell_script(&effective_spec);
            let mut cmd = Command::new(exe);
            cmd.args(["-NoLogo", "-NoExit", "-Command", &script])
                .current_dir(&effective_spec.work_dir)
                .creation_flags(CREATE_NEW_CONSOLE);
            apply_launch_env(&mut cmd, &effective_spec);
            cmd.spawn().map_err(|e| {
                AppError::TerminalLaunch(format!("Failed to open {}: {e}", term.label))
            })?;
            Ok(())
        }
        // "cmd" and fallback
        _ => {
            let mut cmd = Command::new("cmd.exe");
            if let Some(ref launch) = effective_spec.cli_path {
                // Separate argv avoids cmd.exe nested-quote breakage
                cmd.arg("/k")
                    .arg(build_cmd_cli_prefix(&effective_spec))
                    .arg(launch);
                for a in &effective_spec.cli_args {
                    cmd.arg(a);
                }
            } else {
                cmd.arg("/k").arg(build_cmd_banner(&effective_spec));
            }
            apply_launch_env(&mut cmd, &effective_spec);
            cmd.current_dir(&effective_spec.work_dir)
                .creation_flags(CREATE_NEW_CONSOLE)
                .spawn()
                .map_err(|e| AppError::TerminalLaunch(format!("Failed to launch cmd.exe: {e}")))?;
            Ok(())
        }
    }
}

// ---------------------------------------------------------------------------
// macOS implementation
// ---------------------------------------------------------------------------

#[cfg(any(target_os = "macos", test))]
const WARP_CONFIG_PREFIX: &str = "profile-isolator-";
#[cfg(any(target_os = "macos", test))]
const WARP_STALE_SECS: u64 = 5 * 60;

#[cfg(any(target_os = "macos", test))]
fn prune_stale_warp_configs(cfg_dir: &std::path::Path, max_age: std::time::Duration) {
    let Ok(rd) = std::fs::read_dir(cfg_dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for ent in rd.flatten() {
        let path = ent.path();
        let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !fname.starts_with(WARP_CONFIG_PREFIX) || !fname.ends_with(".yaml") {
            continue;
        }
        if let Ok(meta) = ent.metadata() {
            if let Ok(modified) = meta.modified() {
                if now.duration_since(modified).is_ok_and(|age| age > max_age) {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
    }
}

#[cfg(any(target_os = "macos", test))]
fn prepare_warp_launch_config(
    cfg_dir: &std::path::Path,
    spec: &LaunchSpec,
    script: &str,
) -> AppResult<(String, std::path::PathBuf)> {
    std::fs::create_dir_all(cfg_dir)?;
    prune_stale_warp_configs(cfg_dir, std::time::Duration::from_secs(WARP_STALE_SECS));

    let pid = std::process::id();
    let mut ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let (cfg_name, cfg_file) = loop {
        let name = format!("{WARP_CONFIG_PREFIX}{pid}-{ms}");
        let file = cfg_dir.join(format!("{name}.yaml"));
        if !file.exists() {
            break (name, file);
        }
        ms = ms.saturating_add(1);
    };

    let yaml = format!(
        "---\nname: {}\nwindows:\n  - tabs:\n      - title: {}\n        layout:\n          cwd: {}\n          commands:\n            - exec: {}\n",
        serde_json::to_string(&spec.title)?,
        serde_json::to_string(&spec.title)?,
        serde_json::to_string(&spec.work_dir)?,
        serde_json::to_string(script)?,
    );
    let sensitive = !spec.env_vars.is_empty() || script.contains("export ");
    crate::platform::fs_link::write_file_atomic(&cfg_file, yaml.as_bytes(), sensitive)?;
    Ok((cfg_name, cfg_file))
}

#[cfg(target_os = "macos")]
fn find_macos_app(app_name: &str) -> Option<PathBuf> {
    let sys = PathBuf::from("/Applications").join(app_name);
    if sys.exists() {
        return Some(sys);
    }
    if let Some(home) = dirs::home_dir() {
        let user = home.join("Applications").join(app_name);
        if user.exists() {
            return Some(user);
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn detect_os_terminals() -> Vec<TerminalInfo> {
    let iterm = find_macos_app("iTerm.app");
    let ghostty = find_binary_on_path("ghostty")
        .or_else(|| find_macos_app("Ghostty.app").map(|a| a.join("Contents/MacOS/ghostty")));
    let warp = find_macos_app("Warp.app");
    let kitty = find_binary_on_path("kitty")
        .or_else(|| find_macos_app("kitty.app").map(|a| a.join("Contents/MacOS/kitty")));
    let alacritty = find_binary_on_path("alacritty")
        .or_else(|| find_macos_app("Alacritty.app").map(|a| a.join("Contents/MacOS/alacritty")));
    let wezterm = find_binary_on_path("wezterm")
        .or_else(|| find_macos_app("WezTerm.app").map(|a| a.join("Contents/MacOS/wezterm")));

    vec![
        TerminalInfo {
            id: "iterm2".into(),
            label: "iTerm2".into(),
            available: iterm.is_some(),
            path: iterm.map(|p| p.display().to_string()),
            is_default: false,
        },
        TerminalInfo {
            id: "ghostty".into(),
            label: "Ghostty".into(),
            available: ghostty.is_some(),
            path: ghostty.map(|p| p.display().to_string()),
            is_default: false,
        },
        TerminalInfo {
            id: "warp".into(),
            label: "Warp".into(),
            available: warp.is_some(),
            path: warp.map(|p| p.display().to_string()),
            is_default: false,
        },
        TerminalInfo {
            id: "kitty".into(),
            label: "Kitty".into(),
            available: kitty.is_some(),
            path: kitty.map(|p| p.display().to_string()),
            is_default: false,
        },
        TerminalInfo {
            id: "alacritty".into(),
            label: "Alacritty".into(),
            available: alacritty.is_some(),
            path: alacritty.map(|p| p.display().to_string()),
            is_default: false,
        },
        TerminalInfo {
            id: "wezterm".into(),
            label: "WezTerm".into(),
            available: wezterm.is_some(),
            path: wezterm.map(|p| p.display().to_string()),
            is_default: false,
        },
        TerminalInfo {
            id: "terminal".into(),
            label: "Terminal.app".into(),
            available: true,
            path: Some("/System/Applications/Utilities/Terminal.app".into()),
            is_default: false,
        },
    ]
}

#[cfg(target_os = "macos")]
fn launch_os_terminal(term: &TerminalInfo, spec: &LaunchSpec) -> AppResult<()> {
    let user_shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let already_interactive = matches!(term.id.as_str(), "terminal" | "warp");
    let script = build_posix_shell_script(spec, &user_shell, already_interactive);

    match term.id.as_str() {
        "iterm2" => {
            let escaped = escape_applescript_string(&script);
            let applescript = format!(
                "tell application \"iTerm\"\n  activate\n  create window with default profile command \"{escaped}\"\nend tell"
            );
            Command::new("osascript")
                .args(["-e", &applescript])
                .spawn()
                .map_err(|e| AppError::TerminalLaunch(format!("Failed to launch iTerm2: {e}")))?;
            Ok(())
        }
        "terminal" => {
            let escaped = escape_applescript_string(&script);
            let applescript = format!(
                "tell application \"Terminal\"\n  activate\n  do script \"{escaped}\"\nend tell"
            );
            Command::new("osascript")
                .args(["-e", &applescript])
                .spawn()
                .map_err(|e| {
                    AppError::TerminalLaunch(format!("Failed to launch Terminal.app: {e}"))
                })?;
            Ok(())
        }
        "warp" => {
            // Write a unique Warp launch configuration so concurrent launches never overwrite each other
            let Some(home) = dirs::home_dir() else {
                return Err(AppError::TerminalLaunch(
                    "Cannot resolve home directory for Warp.".into(),
                ));
            };
            let cfg_dir = home.join(".warp").join("launch_configurations");
            let (cfg_name, _cfg_file) = prepare_warp_launch_config(&cfg_dir, spec, &script)?;
            Command::new("open")
                .arg(format!("warp://launch/{cfg_name}.yaml"))
                .spawn()
                .map_err(|e| AppError::TerminalLaunch(format!("Failed to launch Warp: {e}")))?;
            Ok(())
        }
        "kitty" => {
            let bin = term.path.as_deref().unwrap_or("kitty");
            let mut cmd = Command::new(bin);
            apply_launch_env(&mut cmd, spec);
            cmd.args([
                "--directory",
                &spec.work_dir,
                "--title",
                &spec.title,
                &user_shell,
                "-lc",
                &script,
            ])
            .spawn()
            .map_err(|e| AppError::TerminalLaunch(format!("Failed to launch Kitty: {e}")))?;
            Ok(())
        }
        "alacritty" => {
            let bin = term.path.as_deref().unwrap_or("alacritty");
            let mut cmd = Command::new(bin);
            apply_launch_env(&mut cmd, spec);
            cmd.args([
                "--working-directory",
                &spec.work_dir,
                "-T",
                &spec.title,
                "-e",
                &user_shell,
                "-lc",
                &script,
            ])
            .spawn()
            .map_err(|e| AppError::TerminalLaunch(format!("Failed to launch Alacritty: {e}")))?;
            Ok(())
        }
        "wezterm" => {
            let bin = term.path.as_deref().unwrap_or("wezterm");
            let mut cmd = Command::new(bin);
            apply_launch_env(&mut cmd, spec);
            cmd.args([
                "start",
                "--cwd",
                &spec.work_dir,
                "--",
                &user_shell,
                "-lc",
                &script,
            ])
            .spawn()
            .map_err(|e| AppError::TerminalLaunch(format!("Failed to launch WezTerm: {e}")))?;
            Ok(())
        }
        "ghostty" => {
            let bin = term.path.as_deref().unwrap_or("ghostty");
            let mut cmd = Command::new(bin);
            apply_launch_env(&mut cmd, spec);
            cmd.args([
                &format!("--working-directory={}", spec.work_dir),
                &format!("--title={}", spec.title),
                "-e",
                &user_shell,
                "-lc",
                &script,
            ])
            .spawn()
            .map_err(|e| AppError::TerminalLaunch(format!("Failed to launch Ghostty: {e}")))?;
            Ok(())
        }
        other => Err(AppError::TerminalLaunch(format!(
            "Unsupported macOS terminal: {other}"
        ))),
    }
}

// ---------------------------------------------------------------------------
// Linux implementation
// ---------------------------------------------------------------------------

#[cfg(all(unix, not(target_os = "macos")))]
fn detect_os_terminals() -> Vec<TerminalInfo> {
    let specs: &[(&str, &str, &str)] = &[
        (
            "x-terminal-emulator",
            "System Default Terminal",
            "x-terminal-emulator",
        ),
        ("gnome-terminal", "GNOME Terminal", "gnome-terminal"),
        ("konsole", "Konsole", "konsole"),
        ("kitty", "Kitty", "kitty"),
        ("alacritty", "Alacritty", "alacritty"),
        ("wezterm", "WezTerm", "wezterm"),
        ("ghostty", "Ghostty", "ghostty"),
        ("foot", "Foot", "foot"),
        ("xfce4-terminal", "Xfce Terminal", "xfce4-terminal"),
        ("tilix", "Tilix", "tilix"),
        ("xterm", "XTerm", "xterm"),
    ];

    specs
        .iter()
        .map(|(id, label, bin)| {
            let found = find_binary_on_path(bin);
            TerminalInfo {
                id: (*id).into(),
                label: (*label).into(),
                available: found.is_some(),
                path: found.map(|p| p.display().to_string()),
                is_default: false,
            }
        })
        .collect()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn launch_os_terminal(term: &TerminalInfo, spec: &LaunchSpec) -> AppResult<()> {
    let user_shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into());
    let script = build_posix_shell_script(spec, &user_shell, false);
    let bin = term.path.as_deref().unwrap_or(&term.id);

    let mut cmd = Command::new(bin);
    apply_launch_env(&mut cmd, spec);
    cmd.current_dir(&spec.work_dir);

    match term.id.as_str() {
        "gnome-terminal" => {
            cmd.args([
                &format!("--working-directory={}", spec.work_dir),
                &format!("--title={}", spec.title),
                "--",
                &user_shell,
                "-lc",
                &script,
            ]);
        }
        "konsole" => {
            cmd.args([
                "--workdir",
                &spec.work_dir,
                "-p",
                &format!("tabtitle={}", spec.title),
                "-e",
                &user_shell,
                "-lc",
                &script,
            ]);
        }
        "kitty" => {
            cmd.args([
                "--directory",
                &spec.work_dir,
                "--title",
                &spec.title,
                &user_shell,
                "-lc",
                &script,
            ]);
        }
        "alacritty" => {
            cmd.args([
                "--working-directory",
                &spec.work_dir,
                "-T",
                &spec.title,
                "-e",
                &user_shell,
                "-lc",
                &script,
            ]);
        }
        "wezterm" => {
            cmd.args([
                "start",
                "--cwd",
                &spec.work_dir,
                "--",
                &user_shell,
                "-lc",
                &script,
            ]);
        }
        "ghostty" => {
            cmd.args([
                &format!("--working-directory={}", spec.work_dir),
                &format!("--title={}", spec.title),
                "-e",
                &user_shell,
                "-lc",
                &script,
            ]);
        }
        "foot" => {
            cmd.args([
                "--working-directory",
                &spec.work_dir,
                "--title",
                &spec.title,
                &user_shell,
                "-lc",
                &script,
            ]);
        }
        "xfce4-terminal" => {
            cmd.args([
                "--working-directory",
                &spec.work_dir,
                "--title",
                &spec.title,
                "-x",
                &user_shell,
                "-lc",
                &script,
            ]);
        }
        "tilix" => {
            cmd.args([
                "-w",
                &spec.work_dir,
                "-e",
                &format!("{} -lc {}", posix_quote(&user_shell), posix_quote(&script)),
            ]);
        }
        "xterm" => {
            cmd.args(["-T", &spec.title, "-e", &user_shell, "-lc", &script]);
        }
        _ => {
            // `x-terminal-emulator` and generic POSIX terminal emulators support `-e <cmd> <args...>`
            cmd.args(["-e", &user_shell, "-lc", &script]);
        }
    }

    cmd.spawn()
        .map_err(|e| AppError::TerminalLaunch(format!("Failed to launch {}: {e}", term.label)))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    fn sample_spec(run_cli: bool) -> LaunchSpec {
        LaunchSpec {
            env_vars: vec![(
                "CODEX_HOME".into(),
                "/home/o'brien/CodexProfiles/my work".into(),
            )],
            unset_vars: vec!["OPENAI_API_KEY".into(), "OPENAI_BASE_URL".into()],
            work_dir: "/tmp/my project (1)".into(),
            title: "codex - my work & test".into(),
            cli_path: if run_cli {
                Some("/usr/local/bin/codex".into())
            } else {
                None
            },
            cli_args: vec!["--model".into(), "gpt-5.4".into()],
            engine_key: "codex".into(),
            profile_name: "my work".into(),
            engine_cmd_name: "codex".into(),
        }
    }

    fn opencode_multi_env_spec(run_cli: bool) -> LaunchSpec {
        LaunchSpec {
            env_vars: vec![
                (
                    "OPENCODE_CONFIG_DIR".into(),
                    "/home/alice/OpenCodeProfiles/zen".into(),
                ),
                (
                    "XDG_CONFIG_HOME".into(),
                    "/home/alice/OpenCodeProfiles/zen/xdg-config".into(),
                ),
                (
                    "XDG_DATA_HOME".into(),
                    "/home/alice/OpenCodeProfiles/zen/data".into(),
                ),
                (
                    "XDG_STATE_HOME".into(),
                    "/home/alice/OpenCodeProfiles/zen/state".into(),
                ),
                (
                    "XDG_CACHE_HOME".into(),
                    "/home/alice/OpenCodeProfiles/zen/cache".into(),
                ),
            ],
            unset_vars: vec!["OPENCODE_CONFIG".into(), "OPENAI_API_KEY".into()],
            work_dir: "/home/alice/repo".into(),
            title: "opencode - zen".into(),
            cli_path: if run_cli {
                Some("/usr/local/bin/opencode".into())
            } else {
                None
            },
            cli_args: vec![],
            engine_key: "opencode".into(),
            profile_name: "zen".into(),
            engine_cmd_name: "opencode".into(),
        }
    }

    #[test]
    fn list_terminals_always_includes_auto_and_custom() {
        let list = list_terminals();
        assert_eq!(list.first().map(|t| t.id.as_str()), Some("auto"));
        assert!(list.first().unwrap().is_default);
        assert_eq!(list.last().map(|t| t.id.as_str()), Some("custom"));
    }

    #[test]
    fn posix_shell_script_scrubs_env_and_respects_already_interactive() {
        let spec = sample_spec(true);
        let non_interactive = build_posix_shell_script(&spec, "/bin/zsh", false);
        assert!(!non_interactive.starts_with(' '));
        let unset_pos = non_interactive
            .find("unset OPENAI_API_KEY OPENAI_BASE_URL")
            .expect("unset statement missing");
        let export_pos = non_interactive
            .find("export CODEX_HOME=")
            .expect("export statement missing");
        assert!(unset_pos < export_pos, "unset must precede export");
        assert!(non_interactive.contains("/usr/local/bin/codex"));
        assert!(non_interactive.contains("gpt-5.4"));
        assert!(non_interactive.ends_with("exec /bin/zsh -i"));
        assert!(!non_interactive.contains("exec /bin/zsh -l"));
        // Single quote in path must be escaped safely
        assert!(!non_interactive.contains("o'brien/CodexProfiles"));

        // Already-interactive terminals (Terminal.app, Warp) must prepend a leading space
        // and MUST NOT append `exec <shell>`
        let interactive = build_posix_shell_script(&spec, "/bin/zsh", true);
        assert!(interactive.starts_with(" unset OPENAI_API_KEY OPENAI_BASE_URL; "));
        assert!(!interactive.contains("exec /bin/zsh"));

        // With empty unset_vars, no `unset` statement is emitted
        let mut no_scrub = spec;
        no_scrub.unset_vars.clear();
        let clean = build_posix_shell_script(&no_scrub, "/bin/zsh", false);
        assert!(!clean.contains("unset "));
    }

    #[test]
    fn powershell_script_scrubs_env_before_export_and_escapes_quotes() {
        let script = build_powershell_script(&sample_spec(true));
        let remove_pos = script
            .find("Remove-Item Env:OPENAI_API_KEY -ErrorAction SilentlyContinue")
            .expect("Remove-Item missing");
        let remove2_pos = script
            .find("Remove-Item Env:OPENAI_BASE_URL -ErrorAction SilentlyContinue")
            .expect("second Remove-Item missing");
        let set_pos = script
            .find("$env:CODEX_HOME = '/home/o''brien/CodexProfiles/my work'")
            .expect("$env:CODEX_HOME missing");
        let invoke_pos = script
            .find("& '/usr/local/bin/codex' '--model' 'gpt-5.4'")
            .expect("CLI invoke missing");
        assert!(remove_pos < set_pos);
        assert!(remove2_pos < set_pos);
        assert!(set_pos < invoke_pos);
    }

    #[test]
    fn multi_env_launch_injects_all_five_opencode_xdg_vars() {
        let spec_cli = opencode_multi_env_spec(true);
        let posix = build_posix_shell_script(&spec_cli, "/bin/zsh", false);
        assert!(posix.contains("unset OPENCODE_CONFIG OPENAI_API_KEY; "));
        assert!(posix.contains("export OPENCODE_CONFIG_DIR=/home/alice/OpenCodeProfiles/zen"));
        assert!(
            posix.contains("export XDG_CONFIG_HOME=/home/alice/OpenCodeProfiles/zen/xdg-config")
        );
        assert!(posix.contains("export XDG_DATA_HOME=/home/alice/OpenCodeProfiles/zen/data"));
        assert!(posix.contains("export XDG_STATE_HOME=/home/alice/OpenCodeProfiles/zen/state"));
        assert!(posix.contains("export XDG_CACHE_HOME=/home/alice/OpenCodeProfiles/zen/cache"));
        assert!(posix.contains("/usr/local/bin/opencode"));

        let ps = build_powershell_script(&spec_cli);
        assert!(ps.contains("Remove-Item Env:OPENCODE_CONFIG -ErrorAction SilentlyContinue"));
        assert!(ps.contains("$env:OPENCODE_CONFIG_DIR = '/home/alice/OpenCodeProfiles/zen'"));
        assert!(ps.contains("$env:XDG_CONFIG_HOME = '/home/alice/OpenCodeProfiles/zen/xdg-config'"));
        assert!(ps.contains("$env:XDG_DATA_HOME = '/home/alice/OpenCodeProfiles/zen/data'"));
        assert!(ps.contains("$env:XDG_STATE_HOME = '/home/alice/OpenCodeProfiles/zen/state'"));
        assert!(ps.contains("$env:XDG_CACHE_HOME = '/home/alice/OpenCodeProfiles/zen/cache'"));

        // Interactive shell banners should show all 5 env vars on POSIX, PowerShell, and cmd.exe
        let spec_shell = opencode_multi_env_spec(false);
        let posix_shell = build_posix_shell_script(&spec_shell, "/bin/bash", false);
        for key in [
            "OPENCODE_CONFIG_DIR",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_STATE_HOME",
            "XDG_CACHE_HOME",
        ] {
            assert!(posix_shell.contains(key));
        }

        let ps_shell = build_powershell_script(&spec_shell);
        assert!(ps_shell.contains("$env:OPENCODE_CONFIG_DIR"));
        assert!(ps_shell.contains("$env:XDG_CACHE_HOME"));

        let cmd_banner = build_cmd_banner(&spec_shell);
        assert!(cmd_banner.starts_with("set OPENCODE_CONFIG=&set OPENAI_API_KEY=&title "));
        assert!(
            !cmd_banner.contains('"'),
            "cmd.exe args must stay quote-free"
        );
        assert!(
            !cmd_banner.contains("&&"),
            "cmd.exe banner must use unconditional `&` so `set UNDEFINED=` never short-circuits"
        );
        assert!(cmd_banner.contains("OPENCODE_CONFIG_DIR = /home/alice/OpenCodeProfiles/zen"));
        assert!(cmd_banner.contains("XDG_DATA_HOME = /home/alice/OpenCodeProfiles/zen/data"));
        assert!(cmd_banner.contains("XDG_CACHE_HOME = /home/alice/OpenCodeProfiles/zen/cache"));
        assert!(!cmd_banner.contains('%'));

        let cmd_cli_prefix = build_cmd_cli_prefix(&spec_cli);
        assert_eq!(
            cmd_cli_prefix,
            "set OPENCODE_CONFIG=&set OPENAI_API_KEY=&title opencode - zen & call"
        );
        assert!(!cmd_cli_prefix.contains('"'));
        assert!(!cmd_cli_prefix.contains("&&"));

        let mut no_unset = spec_cli.clone();
        no_unset.unset_vars.clear();
        assert_eq!(
            build_cmd_cli_prefix(&no_unset),
            "title opencode - zen & call"
        );

        // Custom template placeholders `{env_key}` / `{env_val}` remain mapped to primary env var
        let (prog, args) = expand_custom_template(
            r#"myterm --env "{env_key}={env_val}" --cwd "{cwd}""#,
            &spec_cli,
        )
        .unwrap();
        assert_eq!(prog, "myterm");
        assert_eq!(
            args,
            vec![
                "--env",
                "OPENCODE_CONFIG_DIR=/home/alice/OpenCodeProfiles/zen",
                "--cwd",
                "/home/alice/repo"
            ]
        );
    }

    #[test]
    fn warp_launch_config_writes_unique_files_and_prunes_stale_entries() {
        let tmp = TempDir::new("warp-cfg");
        let cfg_dir = tmp.path().join("launch_configurations");
        std::fs::create_dir_all(&cfg_dir).unwrap();

        // Keep an unrelated user Warp config untouched even when pruning with max_age = 0
        let user_cfg = cfg_dir.join("my-custom-layout.yaml");
        std::fs::write(&user_cfg, "name: custom\n").unwrap();

        let spec = sample_spec(true);
        let script = build_posix_shell_script(&spec, "/bin/zsh", true);
        let (name1, file1) = prepare_warp_launch_config(&cfg_dir, &spec, &script).unwrap();
        let (name2, file2) = prepare_warp_launch_config(&cfg_dir, &spec, &script).unwrap();

        assert!(name1.starts_with(&format!("profile-isolator-{}-", std::process::id())));
        assert_ne!(
            name1, name2,
            "concurrent launches must get unique config names"
        );
        assert!(file1.is_file());
        assert!(file2.is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&file1).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let body = std::fs::read_to_string(&file1).unwrap();
        assert!(body.contains("unset OPENAI_API_KEY OPENAI_BASE_URL"));
        assert!(!body.contains("exec /bin/zsh"));

        // Pruning with zero max_age removes our generated configs while keeping user YAML
        std::thread::sleep(std::time::Duration::from_millis(10));
        prune_stale_warp_configs(&cfg_dir, std::time::Duration::ZERO);
        assert!(!file1.exists());
        assert!(!file2.exists());
        assert!(user_cfg.is_file());
    }

    #[test]
    fn applescript_and_title_sanitization() {
        assert_eq!(escape_applescript_string(r#"a"b\c"#), r#"a\"b\\c"#);
        assert_eq!(escape_applescript_string("a\x1b\nb\rc\0"), "abc");
        assert_eq!(
            sanitize_title("codex & claude | <test>"),
            "codex   claude    test "
        );
        assert_eq!(sanitize_title("a%b;c!d\x1b\n\r"), "a b c d");
    }

    #[test]
    fn custom_template_expands_placeholders() {
        let (prog, args) = expand_custom_template(
            r#"myterm --cwd "{cwd}" --title "{title}" -- {cmd}"#,
            &sample_spec(true),
        )
        .unwrap();
        assert_eq!(prog, "myterm");
        assert_eq!(
            args,
            vec![
                "--cwd",
                "/tmp/my project (1)",
                "--title",
                "codex - my work & test",
                "--",
                "/usr/local/bin/codex"
            ]
        );
    }

    #[test]
    fn banners_mask_sensitive_env_vars_and_proxy_credentials_across_all_shells() {
        let mut spec = sample_spec(false);
        spec.env_vars
            .push(("MY_API_KEY".into(), "sk-secret-999".into()));
        spec.env_vars.push((
            "HTTPS_PROXY".into(),
            "http://alice:hunter2@proxy.internal:8080".into(),
        ));
        spec.env_vars.push(("PUBLIC_FLAG".into(), "enabled".into()));
        spec.env_vars
            .push(("CMD_INJECT".into(), "ok&calc.exe".into()));
        spec.env_vars.push(("EMPTY_PUBLIC".into(), String::new()));
        spec.env_vars.push(("BAD;KEY".into(), "nope".into()));
        spec.env_vars.push(("1DIGIT".into(), "nope".into()));
        // Case-insensitive overlap with unset_vars must NOT be wiped by cmd.exe /k prefix
        spec.env_vars
            .push(("openai_base_url".into(), "https://relay.example".into()));

        let posix = build_posix_shell_script(&spec, "/bin/bash", false);
        assert!(posix.contains("printf '[%s] %s = %s\\n' codex MY_API_KEY '(hidden)'"));
        assert!(posix.contains("printf '[%s] %s = %s\\n' codex HTTPS_PROXY '(hidden)'"));
        assert!(posix.contains("printf '[%s] %s = %s\\n' codex PUBLIC_FLAG enabled"));
        assert!(!posix.contains("BAD;KEY"));
        assert!(!posix.contains("1DIGIT"));

        let ps = build_powershell_script(&spec);
        assert!(ps.contains("Write-Host ('[codex] MY_API_KEY = (hidden)')"));
        assert!(ps.contains("Write-Host ('[codex] HTTPS_PROXY = (hidden)')"));
        assert!(!ps.contains("+ $env:MY_API_KEY"));
        assert!(!ps.contains("+ $env:HTTPS_PROXY"));
        assert!(ps.contains("+ $env:PUBLIC_FLAG"));
        assert!(!ps.contains("BAD;KEY"));
        assert!(!ps.contains("1DIGIT"));

        let cmd = build_cmd_banner(&spec);
        assert!(cmd.contains("set OPENAI_API_KEY=&"));
        assert!(
            !cmd.contains("set OPENAI_BASE_URL="),
            "overlapping env_vars entry must not be wiped: {cmd}"
        );
        assert!(cmd.contains("echo [codex] MY_API_KEY = (hidden)"));
        assert!(cmd.contains("echo [codex] HTTPS_PROXY = (hidden)"));
        assert!(cmd.contains("echo [codex] PUBLIC_FLAG = enabled"));
        assert!(cmd.contains("echo [codex] CMD_INJECT = (set)"));
        assert!(cmd.contains("echo [codex] EMPTY_PUBLIC = (set)"));
        assert!(!cmd.contains('%'));
        assert!(!cmd.contains("calc.exe"));
        assert!(!cmd.contains("sk-secret-999"));
        assert!(!cmd.contains("hunter2"));
        assert!(!cmd.contains("BAD;KEY"));
        assert!(!cmd.contains("1DIGIT"));

        let prefix = build_cmd_cli_prefix(&spec);
        assert!(prefix.contains("set OPENAI_API_KEY=&"));
        assert!(!prefix.contains("set OPENAI_BASE_URL="));
    }

    #[test]
    fn format_cmd_exports_rejects_unsafe_chars_and_filters_unsafe_keys() {
        let lines = format_cmd_exports_checked(&[
            ("OK_VAR", "hello world"),
            ("_UNDERSCORE", "a=b:c"),
            ("BAD-KEY", "skip"),
            ("1LEADING_DIGIT", "skip"),
        ])
        .unwrap();
        assert_eq!(
            lines,
            vec!["set \"OK_VAR=hello world\"", "set \"_UNDERSCORE=a=b:c\""]
        );

        for (k, v) in [
            ("PCT", "100%"),
            ("BANG", "hi!"),
            ("INJ", "a\"&calc"),
            ("CTRL_NL", "line1\nline2"),
            ("CTRL_ESC", "a\x1bb"),
        ] {
            let err = format_cmd_exports_checked(&[(k, v)]).unwrap_err();
            assert!(err.contains(k), "expected key in error: {err}");
            assert!(
                err.contains("--shell pwsh"),
                "expected hint in error: {err}"
            );
        }
    }

    #[test]
    fn wt_args_escape_semicolons_and_encode_powershell_command() {
        use base64::Engine as _;
        let mut spec = sample_spec(false);
        spec.work_dir = r"C:\work;new-tab".into();
        spec.title = "codex;split".into();
        spec.env_vars
            .push(("SEMI_VAR".into(), "a; new-tab calc".into()));

        let args = build_wt_args(&spec, r"C:\bin;x\pwsh.exe");
        assert_eq!(args[0], "-d");
        assert_eq!(args[1], r"C:\work\;new-tab");
        assert_eq!(args[2], "--title");
        assert_eq!(args[3], "codex split");
        assert_eq!(args[5], r"C:\bin\;x\pwsh.exe");
        assert_eq!(args[8], "-EncodedCommand");
        assert!(!args[9].contains(';'));

        let raw = base64::engine::general_purpose::STANDARD
            .decode(&args[9])
            .unwrap();
        let (chunks, rem) = raw.as_chunks::<2>();
        assert!(rem.is_empty());
        let units: Vec<u16> = chunks.iter().map(|&c| u16::from_le_bytes(c)).collect();
        let decoded = String::from_utf16(&units).unwrap();
        assert!(decoded.contains("$env:SEMI_VAR = 'a; new-tab calc'"));
    }
}
