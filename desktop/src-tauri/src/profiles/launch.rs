//! Profile launching: runtime SQLite DB detachment, OpenCode XDG directory provisioning,
//! strict `sessionPolicy` preparation, project-override warnings, conflicting env scrubbing,
//! and terminal/CLI spawning.

pub(crate) use super::files::validate_work_dir;
use crate::config::load_global_settings_with;
use crate::config::paths::{join_rel_path, PathResolver};
use crate::diagnostics::detect_project_overrides;
use crate::engines::{conflicting_env_vars, get_engine, launch_env_vars};
use crate::error::{AppError, AppResult};
use crate::models::{EngineInfo, LaunchResult};
use crate::platform::cli::find_cli;
use crate::platform::terminal::{launch_in_terminal, LaunchSpec};
use crate::sessions::project_view::apply_project_session_view;
use crate::sessions::sqlite_guard::detach_shared_state_db;
use crate::sessions::{ensure_sessions_shared, resolve_session_policy};
use std::fs;
use std::path::Path;

pub fn launch_profile(
    engine_key: &str,
    name: &str,
    work_dir: Option<String>,
    run_cli: bool,
    cli_args: Vec<String>,
    terminal: Option<String>,
) -> AppResult<LaunchResult> {
    launch_profile_with(
        &PathResolver::system(),
        engine_key,
        name,
        work_dir,
        run_cli,
        cli_args,
        terminal,
    )
}

pub fn launch_profile_with(
    resolver: &PathResolver,
    engine_key: &str,
    name: &str,
    work_dir: Option<String>,
    run_cli: bool,
    cli_args: Vec<String>,
    terminal: Option<String>,
) -> AppResult<LaunchResult> {
    let engine = get_engine(engine_key)?;
    let path = resolver.profile_path(&engine, name)?;
    if !path.is_dir() {
        return Err(AppError::ProfileNotFound {
            name: name.to_string(),
            path: path.display().to_string(),
        });
    }

    let raw_wd = work_dir.as_deref().map(str::trim).unwrap_or("");
    let mut warnings: Vec<String> = Vec::new();

    // Ensure full XDG isolation directories exist for OpenCode before launch
    if engine.key == "opencode" {
        ensure_opencode_xdg_dirs(&path);
    }

    // Legacy repair: detach any shared runtime SQLite DB hardlink or symlink
    repair_runtime_sqlite_dbs(&engine, &path, &mut warnings);

    // Upfront validation of optional working directory
    let wd = validate_work_dir(resolver, raw_wd)?;

    // Warn when project directory contains files that may override profile defaults
    collect_project_override_warnings(&engine, raw_wd, &wd, &mut warnings);

    // Strictly obey explicit/resolved per-profile sessionPolicy
    let (session_mode, session_count, session_cached) =
        prepare_session_view(resolver, &engine, &path, raw_wd, &wd, &mut warnings);

    let cli_path = if run_cli {
        let resolved = find_cli(&engine).ok_or_else(|| {
            AppError::CliNotFound(format!(
                "{} not found on PATH.\n\nInstall the CLI or add it to PATH, then try Launch again.\nLooked for: {}",
                engine.command_names[0],
                engine.command_names.join(", ")
            ))
        })?;
        Some(resolved)
    } else {
        None
    };

    let global = load_global_settings_with(resolver).unwrap_or_default();
    let effective_terminal = terminal
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(global.terminal.as_deref());

    let spec = build_launch_spec(
        &engine,
        &path,
        name,
        wd.clone(),
        cli_path,
        cli_args,
        global.scrub_conflicting_env,
    );
    let terminal_used = launch_in_terminal(
        &spec,
        effective_terminal,
        global.custom_terminal_cmd.as_deref(),
    )?;

    Ok(LaunchResult {
        ok: true,
        engine: engine.key,
        profile: name.to_string(),
        work_dir: wd,
        run_cli,
        session_mode,
        session_count,
        session_cached,
        terminal_used,
        warnings,
    })
}

pub(crate) fn ensure_opencode_xdg_dirs(profile_dir: &Path) {
    for rel in ["xdg-config", "data/opencode", "state", "cache"] {
        let _ = fs::create_dir_all(join_rel_path(profile_dir, rel));
    }
}

pub(crate) fn collect_project_override_warnings(
    engine: &EngineInfo,
    raw_wd: &str,
    wd: &str,
    warnings: &mut Vec<String>,
) {
    if raw_wd.is_empty() {
        return;
    }
    let overrides = detect_project_overrides(Path::new(wd), Some(&engine.key));
    if !overrides.is_empty() {
        let files: Vec<&str> = overrides.into_iter().map(|(_, rel)| rel).collect();
        warnings.push(format!(
            "Project directory contains override file(s) ({}) that may take precedence over profile settings.",
            files.join(", ")
        ));
    }
}

pub(crate) fn repair_runtime_sqlite_dbs(
    engine: &EngineInfo,
    path: &Path,
    warnings: &mut Vec<String>,
) {
    if engine.key == "codex" {
        match detach_shared_state_db(path) {
            Ok(true) => warnings.push(
                "Repaired shared runtime database (state_5.sqlite) into a private copy for this profile.".into(),
            ),
            Ok(false) => {}
            Err(e) => warnings.push(format!("Runtime DB repair skipped: {e}")),
        }
    } else if engine.key == "opencode" {
        let oc_data = path.join("data").join("opencode");
        let _ = fs::create_dir_all(&oc_data);
        match detach_shared_state_db(&oc_data) {
            Ok(true) => warnings.push(
                "Repaired shared runtime database (opencode.db) into a private copy for this profile.".into(),
            ),
            Ok(false) => {}
            Err(e) => warnings.push(format!("Runtime DB repair skipped: {e}")),
        }
    }
}

pub(crate) fn prepare_session_view(
    resolver: &PathResolver,
    engine: &EngineInfo,
    path: &Path,
    raw_wd: &str,
    wd: &str,
    warnings: &mut Vec<String>,
) -> (String, Option<usize>, bool) {
    let policy = resolve_session_policy(engine, path);
    match policy.as_str() {
        "isolated" => ("isolated".to_string(), None, false),
        "project-view" if engine.key == "codex" => {
            if !raw_wd.is_empty() {
                match apply_project_session_view(resolver, engine, path, wd) {
                    Ok(view) => {
                        if view.used_copy_fallback {
                            warnings.push(
                                "Cross-volume session view used file copy fallback instead of hardlinks; edits in this view sync on next launch.".into(),
                            );
                        }
                        if view.session_count == 0 {
                            warnings.push(format!(
                                "No Codex sessions found for this working directory yet:\n{wd}"
                            ));
                        }
                        ("project-view".into(), Some(view.session_count), view.cached)
                    }
                    Err(e) => {
                        warnings.push(format!(
                            "Project session view failed, using full library: {e}"
                        ));
                        let _ = ensure_sessions_shared(resolver, engine, path);
                        ("full-share-fallback".into(), None, false)
                    }
                }
            } else {
                if let Err(e) = ensure_sessions_shared(resolver, engine, path) {
                    warnings.push(format!("Session share setup warning: {e}"));
                }
                warnings.push(
                    "Working directory is empty — using full shared session library for this launch (slower /resume)."
                        .into(),
                );
                ("full-share".into(), None, false)
            }
        }
        // "shared" (explicitly shared profiles keep full shared library even when work_dir is set)
        _ => {
            if !engine.session_dirs.is_empty() || !engine.session_files.is_empty() {
                if let Err(e) = ensure_sessions_shared(resolver, engine, path) {
                    warnings.push(format!("Session share setup warning: {e}"));
                }
            }
            ("full-share".into(), None, false)
        }
    }
}

pub(crate) fn build_launch_spec(
    engine: &EngineInfo,
    path: &Path,
    name: &str,
    work_dir: String,
    cli_path: Option<String>,
    cli_args: Vec<String>,
    scrub_conflicting_env: bool,
) -> LaunchSpec {
    let unset_vars = if scrub_conflicting_env {
        conflicting_env_vars(&engine.key)
            .iter()
            .map(|s| (*s).to_string())
            .collect()
    } else {
        Vec::new()
    };
    let mut env_vars = launch_env_vars(engine, path);
    let meta = super::meta::read_profile_meta(path);
    for (k, v) in meta.extra_env {
        env_vars.push((k, v));
    }
    LaunchSpec {
        env_vars,
        unset_vars,
        work_dir,
        title: format!("{} - {name}", engine.key),
        cli_path,
        cli_args,
        engine_key: engine.key.clone(),
        profile_name: name.to_string(),
        engine_cmd_name: engine.command_names[0].clone(),
    }
}
