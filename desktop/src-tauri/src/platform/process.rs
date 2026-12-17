//! Cross-platform process lock diagnostics for profile rename errors.

use crate::platform::fs_link::is_link;
use std::fs;
use std::path::Path;

/// Escape ASCII and Unicode single quotes for PowerShell single-quoted literals.
pub fn ps_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        out.push(c);
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
    }
    out
}

/// Best-effort cleanup of ephemeral `.lock` files under profile `tmp/` / `.tmp/`.
/// Never follows symlinks/junctions, never deletes user data or terminates CLI processes.
pub fn release_profile_file_pressure(profile: &Path) {
    for name in ["tmp", ".tmp"] {
        let p = profile.join(name);
        if !is_link(&p) && p.is_dir() {
            if let Ok(rd) = fs::read_dir(&p) {
                for entry in rd.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|x| x.to_str()) == Some("lock") {
                        let _ = fs::remove_file(&path);
                    }
                }
            }
        }
    }
}

/// Produce a human-readable error message when `fs::rename` fails on a profile folder.
pub fn map_rename_error(err: std::io::Error, from: &Path) -> String {
    let base = format!("Rename failed: {err}");
    let locked = is_lock_error(&err);
    if !locked {
        return base;
    }

    let holders = detect_profile_holders(from);
    if holders.is_empty() {
        format!(
            "{base}\n\nThis profile folder is in use (Access denied / busy).\nClose any CLI windows started with this profile, then rename again.\nFolder:\n{}",
            from.display()
        )
    } else {
        format!(
            "{base}\n\nThis profile is locked by running process(es):\n{holders}\n\nClose those CLI windows (or end the process), then rename again.\nFolder:\n{}",
            from.display()
        )
    }
}

fn is_lock_error(err: &std::io::Error) -> bool {
    if err.kind() == std::io::ErrorKind::PermissionDenied {
        return true;
    }
    #[cfg(windows)]
    {
        // ERROR_ACCESS_DENIED (5), ERROR_SHARING_VIOLATION (32), ERROR_LOCK_VIOLATION (33)
        matches!(err.raw_os_error(), Some(5) | Some(32) | Some(33))
    }
    #[cfg(unix)]
    {
        // EACCES (13), EBUSY (16), EPERM (1)
        matches!(err.raw_os_error(), Some(1) | Some(13) | Some(16))
    }
}

/// Detect running processes whose command line or open handles reference `profile`.
pub fn detect_profile_holders(profile: &Path) -> String {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let needle = ps_quote(&profile.display().to_string().to_ascii_lowercase());
        let needle2 = ps_quote(
            &profile
                .file_name()
                .map(|s| s.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default(),
        );

        let script = format!(
            r#"$ErrorActionPreference='SilentlyContinue'
$n1 = '{needle}'
$n2 = '{needle2}'
Get-CimInstance Win32_Process -Filter "Name='codex.exe' OR Name='claude.exe' OR Name='gemini.exe' OR Name='opencode.exe' OR Name='qwen.exe' OR Name='node.exe' OR Name='codex-code-mode-host.exe'" |
  ForEach-Object {{
    $cl = ($_.CommandLine + '')
    $clL = $cl.ToLowerInvariant()
    if ($clL.Contains($n1) -or ($n2.Length -gt 0 -and ($clL.Contains(('codexprofiles\' + $n2)) -or $clL.Contains(('claudeprofiles\' + $n2)) -or $clL.Contains(('geminiprofiles\' + $n2)) -or $clL.Contains(('opencodeprofiles\' + $n2)) -or $clL.Contains(('qwenprofiles\' + $n2))))) {{
      $short = if ($cl.Length -gt 120) {{ $cl.Substring(0,120) + '...' }} else {{ $cl }}
      Write-Output ('PID ' + $_.ProcessId + ' ' + $_.Name + ' — ' + $short)
    }}
  }}
"#
        );

        let Ok(out) = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        else {
            return String::new();
        };
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    #[cfg(unix)]
    {
        use std::process::Command;
        let Ok(out) = Command::new("lsof").args(["+D"]).arg(profile).output() else {
            return String::new();
        };
        if !out.status.success() {
            return String::new();
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut lines = Vec::new();
        for line in text.lines().skip(1).take(6) {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() >= 2 {
                lines.push(format!("PID {} {}", cols[1], cols[0]));
            }
        }
        lines.sort();
        lines.dedup();
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ps_quote_escapes_single_quotes() {
        assert_eq!(
            ps_quote(r"C:\Users\O'Brien\work"),
            r"C:\Users\O''Brien\work"
        );
        assert_eq!(
            ps_quote("a'b\u{2018}c\u{2019}d\u{201A}e\u{201B}f"),
            "a''b\u{2018}\u{2018}c\u{2019}\u{2019}d\u{201A}\u{201A}e\u{201B}\u{201B}f"
        );
    }
}
