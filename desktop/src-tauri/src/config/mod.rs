//! Persistent global and per-engine settings stored under `~/.profile-isolator/`.

pub mod paths;

use crate::engines::get_engine;
use crate::error::{AppError, AppResult};
use crate::models::{GlobalSettings, IsolatorSettings};
use crate::platform::fs_link::write_file_atomic;
use paths::PathResolver;
use std::fs;

pub fn load_global_settings() -> AppResult<GlobalSettings> {
    load_global_settings_with(&PathResolver::system())
}

pub fn load_global_settings_with(resolver: &PathResolver) -> AppResult<GlobalSettings> {
    let path = resolver.global_settings_path();
    if !path.is_file() {
        return Ok(GlobalSettings::default());
    }
    let raw = fs::read_to_string(&path)?;
    serde_json::from_str(&raw).map_err(|e| AppError::InvalidSettings(format!("global: {e}")))
}

pub fn save_global_settings(settings: GlobalSettings) -> AppResult<()> {
    save_global_settings_with(&PathResolver::system(), settings)
}

pub fn save_global_settings_with(
    resolver: &PathResolver,
    settings: GlobalSettings,
) -> AppResult<()> {
    let path = resolver.global_settings_path();
    let raw = serde_json::to_string_pretty(&settings)?;
    write_file_atomic(&path, format!("{raw}\n").as_bytes(), false)
}

pub fn get_profiles_base() -> AppResult<Option<String>> {
    Ok(load_global_settings()?.profiles_base)
}

pub fn set_terminal_preference(
    terminal: Option<String>,
    custom_terminal_cmd: Option<String>,
) -> AppResult<GlobalSettings> {
    set_terminal_preference_with(&PathResolver::system(), terminal, custom_terminal_cmd)
}

pub fn set_terminal_preference_with(
    resolver: &PathResolver,
    terminal: Option<String>,
    custom_terminal_cmd: Option<String>,
) -> AppResult<GlobalSettings> {
    let mut g = load_global_settings_with(resolver).unwrap_or_default();
    g.terminal = terminal
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    g.custom_terminal_cmd = custom_terminal_cmd
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    save_global_settings_with(resolver, g.clone())?;
    Ok(g)
}

pub fn set_scrub_conflicting_env(enabled: bool) -> AppResult<GlobalSettings> {
    set_scrub_conflicting_env_with(&PathResolver::system(), enabled)
}

pub fn set_scrub_conflicting_env_with(
    resolver: &PathResolver,
    enabled: bool,
) -> AppResult<GlobalSettings> {
    let mut g = load_global_settings_with(resolver).unwrap_or_default();
    g.scrub_conflicting_env = enabled;
    save_global_settings_with(resolver, g.clone())?;
    Ok(g)
}

pub fn set_close_to_tray(enabled: bool) -> AppResult<GlobalSettings> {
    set_close_to_tray_with(&PathResolver::system(), enabled)
}

pub fn set_close_to_tray_with(resolver: &PathResolver, enabled: bool) -> AppResult<GlobalSettings> {
    let mut g = load_global_settings_with(resolver).unwrap_or_default();
    g.close_to_tray = enabled;
    save_global_settings_with(resolver, g.clone())?;
    Ok(g)
}

pub fn load_settings(engine_key: &str) -> AppResult<IsolatorSettings> {
    load_settings_with(&PathResolver::system(), engine_key)
}

pub fn load_settings_with(
    resolver: &PathResolver,
    engine_key: &str,
) -> AppResult<IsolatorSettings> {
    let engine = get_engine(engine_key)?;
    let path = resolver.engine_settings_path(&engine);
    if !path.is_file() {
        // Migrate legacy settings that lived under the default profiles root
        let legacy = resolver
            .home_dir()
            .join(&engine.profiles_dir_name)
            .join(".isolator-settings.json");
        if legacy.is_file() {
            if let Ok(raw) = fs::read_to_string(&legacy) {
                if let Ok(s) = serde_json::from_str::<IsolatorSettings>(&raw) {
                    let _ = save_settings_with(resolver, engine_key, s.clone());
                    return Ok(s);
                }
            }
        }
        return Ok(IsolatorSettings::default());
    }
    let raw = fs::read_to_string(&path)?;
    serde_json::from_str(&raw).map_err(|e| AppError::InvalidSettings(e.to_string()))
}

pub fn save_settings(engine_key: &str, settings: IsolatorSettings) -> AppResult<()> {
    save_settings_with(&PathResolver::system(), engine_key, settings)
}

pub fn save_settings_with(
    resolver: &PathResolver,
    engine_key: &str,
    settings: IsolatorSettings,
) -> AppResult<()> {
    let engine = get_engine(engine_key)?;
    let path = resolver.engine_settings_path(&engine);
    let raw = serde_json::to_string_pretty(&settings)?;
    write_file_atomic(&path, format!("{raw}\n").as_bytes(), false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn terminal_preference_persists_and_preserves_profiles_base() {
        let tmp = TempDir::new("settings-test");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());

        save_global_settings_with(
            &resolver,
            GlobalSettings {
                profiles_base: Some("/data/profiles".into()),
                terminal: None,
                custom_terminal_cmd: None,
                scrub_conflicting_env: true,
                close_to_tray: false,
            },
        )
        .unwrap();

        let updated = set_terminal_preference_with(
            &resolver,
            Some("kitty".into()),
            Some("kitty --directory {cwd}".into()),
        )
        .unwrap();

        assert_eq!(updated.profiles_base.as_deref(), Some("/data/profiles"));
        assert_eq!(updated.terminal.as_deref(), Some("kitty"));
        assert_eq!(
            updated.custom_terminal_cmd.as_deref(),
            Some("kitty --directory {cwd}")
        );
        assert!(updated.scrub_conflicting_env);
        assert!(!updated.close_to_tray);

        let reloaded = load_global_settings_with(&resolver).unwrap();
        assert_eq!(reloaded, updated);
    }

    #[test]
    fn scrub_conflicting_env_defaults_true_for_legacy_global_json_and_persists_toggle() {
        let tmp = TempDir::new("settings-scrub");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());

        // Missing file -> defaults to true
        let initial = load_global_settings_with(&resolver).unwrap();
        assert!(initial.scrub_conflicting_env);

        // Legacy global.json without scrubConflictingEnv -> defaults to true
        let path = resolver.global_settings_path();
        write_file_atomic(&path, b"{\"terminal\":\"kitty\"}\n", false).unwrap();
        let legacy = load_global_settings_with(&resolver).unwrap();
        assert!(legacy.scrub_conflicting_env);
        assert_eq!(legacy.terminal.as_deref(), Some("kitty"));

        // Toggle off & back on
        let disabled = set_scrub_conflicting_env_with(&resolver, false).unwrap();
        assert!(!disabled.scrub_conflicting_env);
        assert_eq!(disabled.terminal.as_deref(), Some("kitty"));
        assert!(
            !load_global_settings_with(&resolver)
                .unwrap()
                .scrub_conflicting_env
        );

        let enabled = set_scrub_conflicting_env_with(&resolver, true).unwrap();
        assert!(enabled.scrub_conflicting_env);
    }

    #[test]
    fn close_to_tray_defaults_false_for_legacy_global_json_and_persists_toggle() {
        let tmp = TempDir::new("settings-tray");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());

        // Missing file -> defaults to false
        let initial = load_global_settings_with(&resolver).unwrap();
        assert!(!initial.close_to_tray);

        // Legacy global.json without closeToTray -> defaults to false
        let path = resolver.global_settings_path();
        write_file_atomic(&path, b"{\"terminal\":\"wezterm\"}\n", false).unwrap();
        let legacy = load_global_settings_with(&resolver).unwrap();
        assert!(!legacy.close_to_tray);
        assert_eq!(legacy.terminal.as_deref(), Some("wezterm"));

        // Toggle on & persist
        let enabled = set_close_to_tray_with(&resolver, true).unwrap();
        assert!(enabled.close_to_tray);
        assert_eq!(enabled.terminal.as_deref(), Some("wezterm"));
        assert!(load_global_settings_with(&resolver).unwrap().close_to_tray);

        // Toggle back off
        let disabled = set_close_to_tray_with(&resolver, false).unwrap();
        assert!(!disabled.close_to_tray);
        assert!(!load_global_settings_with(&resolver).unwrap().close_to_tray);
    }
}
