//! Cross-platform OS abstraction layer (Windows, macOS, Linux).

pub mod cli;
pub mod fs_link;
pub mod opener;
pub mod process;
pub mod terminal;

use crate::config::paths::PathResolver;
use crate::models::PlatformInfo;

pub fn os_key() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "windows"
    }
    #[cfg(target_os = "macos")]
    {
        "macos"
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        "linux"
    }
}

pub fn os_label() -> &'static str {
    match os_key() {
        "windows" => "Windows",
        "macos" => "macOS",
        _ => "Linux",
    }
}

pub fn platform_info() -> PlatformInfo {
    platform_info_with(&PathResolver::system())
}

pub fn platform_info_with(resolver: &PathResolver) -> PlatformInfo {
    let os = os_key();
    let (path_sep, custom_titlebar, link_kind, modifier_key, file_manager_label) = match os {
        "windows" => ("\\", true, "junction", "Ctrl", "Explorer"),
        "macos" => ("/", false, "symlink", "⌘", "Finder"),
        _ => ("/", true, "symlink", "Ctrl", "Files"),
    };

    PlatformInfo {
        os: os.to_string(),
        os_label: os_label().to_string(),
        arch: std::env::consts::ARCH.to_string(),
        path_sep: path_sep.to_string(),
        home_dir: resolver.home_dir().display().to_string(),
        custom_titlebar,
        link_kind: link_kind.to_string(),
        modifier_key: modifier_key.to_string(),
        file_manager_label: file_manager_label.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn platform_info_returns_valid_os_metadata() {
        let tmp = TempDir::new("platform-info");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let info = platform_info_with(&resolver);
        assert!(matches!(info.os.as_str(), "windows" | "macos" | "linux"));
        assert!(!info.arch.is_empty());
        assert_eq!(info.home_dir, tmp.path().display().to_string());
        if cfg!(windows) {
            assert_eq!(info.path_sep, "\\");
            assert_eq!(info.link_kind, "junction");
        } else {
            assert_eq!(info.path_sep, "/");
            assert_eq!(info.link_kind, "symlink");
        }
    }
}
