//! Cross-platform file manager open/reveal (`explorer.exe`, `open`, `xdg-open`)
//! and native folder picker fallback.

use crate::error::{AppError, AppResult};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// Open a directory in the OS file manager, or reveal a file in its parent folder.
pub fn open_path(path: &str) -> AppResult<()> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidPath("Path is empty.".into()));
    }
    let p = PathBuf::from(trimmed);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        if p.is_file() {
            Command::new("explorer.exe")
                .args(["/select,", trimmed])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()?;
        } else {
            fs::create_dir_all(&p)?;
            Command::new("explorer.exe")
                .arg(trimmed)
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()?;
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        if p.is_file() {
            Command::new("open").args(["-R", trimmed]).spawn()?;
        } else {
            fs::create_dir_all(&p)?;
            Command::new("open").arg(trimmed).spawn()?;
        }
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let target_dir = if p.is_file() {
            p.parent()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
        } else {
            fs::create_dir_all(&p)?;
            p
        };
        Command::new("xdg-open")
            .arg(&target_dir)
            .spawn()
            .map_err(|e| AppError::Message(format!("Failed to launch xdg-open: {e}")))?;
        Ok(())
    }
}

/// Native folder picker fallback (frontend primarily uses `@tauri-apps/plugin-dialog`).
pub fn pick_folder() -> AppResult<Option<String>> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let script = r#"
Add-Type -AssemblyName System.Windows.Forms
$d = New-Object System.Windows.Forms.FolderBrowserDialog
$d.Description = 'Select working directory'
if ($d.ShowDialog() -eq 'OK') { Write-Output $d.SelectedPath }
"#;
        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok(if s.is_empty() { None } else { Some(s) })
    }

    #[cfg(target_os = "macos")]
    {
        let out = Command::new("osascript")
            .args([
                "-e",
                r#"POSIX path of (choose folder with prompt "Select working directory")"#,
            ])
            .output()?;
        if !out.status.success() {
            return Ok(None);
        }
        let s = String::from_utf8_lossy(&out.stdout)
            .trim()
            .trim_end_matches('/')
            .to_string();
        Ok(if s.is_empty() { None } else { Some(s) })
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Ok(out) = Command::new("zenity")
            .args([
                "--file-selection",
                "--directory",
                "--title=Select working directory",
            ])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                return Ok(if s.is_empty() { None } else { Some(s) });
            }
            return Ok(None);
        }
        if let Ok(out) = Command::new("kdialog")
            .args(["--getexistingdirectory", "."])
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                return Ok(if s.is_empty() { None } else { Some(s) });
            }
            return Ok(None);
        }
        Ok(None)
    }
}
