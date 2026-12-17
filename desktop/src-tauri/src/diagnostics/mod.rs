//! Diagnostic reports (`doctor_report`), isolation security auditing (`isolation_audit`),
//! and application metadata (`app_about`).

use crate::config::load_global_settings_with;
#[cfg(windows)]
use crate::config::paths::canonicalize_clean;
use crate::config::paths::{join_rel_path, PathResolver};
use crate::engines::codex::read_credentials_store;
use crate::engines::{all_engines, conflicting_env_vars, get_engine};
use crate::error::AppResult;
use crate::models::{AppAbout, ConflictingEnvVar, IsolationAudit, IsolationFinding};
use crate::platform::cli::cli_status_for_engine;
use crate::platform::fs_link::is_link;
use crate::platform::terminal::list_terminals;
use crate::platform::{os_key, os_label};
use crate::profiles::list_profiles_with;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Project-level files inside a working directory that can override isolated profile settings.
const PROJECT_OVERRIDE_FILES: &[(&str, &str)] = &[
    ("all", ".env"),
    ("claude", ".claude/settings.local.json"),
    ("gemini", ".gemini/settings.json"),
    ("gemini", ".gemini/.env"),
    ("qwen", ".qwen/settings.json"),
    ("opencode", "opencode.json"),
];

/// Scan `work_dir` for project-level override files matching `engine_filter` (or all engines if `None`).
/// Returns `(engine_tag, relative_path)` pairs.
pub fn detect_project_overrides(
    work_dir: &Path,
    engine_filter: Option<&str>,
) -> Vec<(&'static str, &'static str)> {
    if !work_dir.is_dir() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for &(eng, rel) in PROJECT_OVERRIDE_FILES {
        if let Some(filter) = engine_filter {
            if eng != "all" && eng != filter {
                continue;
            }
        }
        if join_rel_path(work_dir, rel).is_file() {
            hits.push((eng, rel));
        }
    }
    hits
}

fn nearest_existing_ancestor(path: &Path) -> Option<PathBuf> {
    let mut cur = path.to_path_buf();
    loop {
        if cur.exists() {
            return Some(cur);
        }
        if !cur.pop() {
            return None;
        }
    }
}

/// Check whether two paths reside on different filesystem volumes (hardlinks cannot span volumes).
pub fn paths_on_different_volumes(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let (Some(ea), Some(eb)) = (nearest_existing_ancestor(a), nearest_existing_ancestor(b))
        else {
            return false;
        };
        let (Ok(ma), Ok(mb)) = (fs::metadata(&ea), fs::metadata(&eb)) else {
            return false;
        };
        ma.dev() != mb.dev()
    }
    #[cfg(windows)]
    {
        let ca =
            canonicalize_clean(&nearest_existing_ancestor(a).unwrap_or_else(|| a.to_path_buf()));
        let cb =
            canonicalize_clean(&nearest_existing_ancestor(b).unwrap_or_else(|| b.to_path_buf()));
        windows_volume_prefixes_differ(&ca, &cb)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (a, b);
        false
    }
}

#[cfg(any(windows, test))]
fn windows_drive_prefix(path_str: &str) -> Option<String> {
    let stripped = path_str
        .strip_prefix(r"\\?\")
        .or_else(|| path_str.strip_prefix("//?/"))
        .unwrap_or(path_str);
    let bytes = stripped.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Some(format!("{}:", (bytes[0] as char).to_ascii_lowercase()));
    }
    None
}

#[cfg(windows)]
fn windows_volume_prefixes_differ(a: &Path, b: &Path) -> bool {
    match (
        windows_drive_prefix(&a.display().to_string()),
        windows_drive_prefix(&b.display().to_string()),
    ) {
        (Some(pa), Some(pb)) => pa != pb,
        _ => false,
    }
}

pub fn isolation_audit(
    engine_filter: Option<String>,
    work_dir: Option<String>,
) -> AppResult<IsolationAudit> {
    isolation_audit_with(
        &PathResolver::system(),
        engine_filter.as_deref(),
        work_dir.as_deref(),
    )
}

pub fn isolation_audit_with(
    resolver: &PathResolver,
    engine_filter: Option<&str>,
    work_dir: Option<&str>,
) -> AppResult<IsolationAudit> {
    let normalized_filter = engine_filter.map(str::trim).filter(|s| !s.is_empty());
    let target_engines = match normalized_filter {
        Some(k) => vec![get_engine(k)?],
        None => all_engines(),
    };

    let global = load_global_settings_with(resolver).unwrap_or_default();
    let scrub_enabled = global.scrub_conflicting_env;

    let mut conflicting_env_list: Vec<ConflictingEnvVar> = Vec::new();
    let mut findings: Vec<IsolationFinding> = Vec::new();

    // 1. Scan host env vars for all target engines' conflicting vars (NAMES ONLY — NEVER secret values!)
    let mut detected_names: BTreeSet<&'static str> = BTreeSet::new();
    let mut affected_engines: BTreeSet<String> = BTreeSet::new();
    for eng in &target_engines {
        for &var_name in conflicting_env_vars(&eng.key) {
            if resolver
                .env_var(var_name)
                .is_some_and(|v| !v.trim().is_empty())
            {
                conflicting_env_list.push(ConflictingEnvVar {
                    engine: eng.key.clone(),
                    name: var_name.to_string(),
                });
                detected_names.insert(var_name);
                affected_engines.insert(eng.key.clone());
            }
        }
    }

    if !detected_names.is_empty() {
        let names_joined: String = detected_names.into_iter().collect::<Vec<_>>().join(", ");
        let finding_engine = if affected_engines.len() == 1 {
            affected_engines
                .into_iter()
                .next()
                .unwrap_or_else(|| "all".into())
        } else {
            "all".to_string()
        };
        if scrub_enabled {
            findings.push(IsolationFinding {
                severity: "info".into(),
                category: "env_conflict".into(),
                engine: finding_engine,
                title: "Conflicting host env vars will be scrubbed on launch".into(),
                detail: format!(
                    "Detected in host environment: {names_joined}. Unset automatically before launching isolated profiles."
                ),
            });
        } else {
            findings.push(IsolationFinding {
                severity: "warn".into(),
                category: "env_conflict".into(),
                engine: finding_engine,
                title: "Conflicting host env vars may override profile settings".into(),
                detail: format!(
                    "Detected in host environment: {names_joined}. Enable env scrubbing in Settings to prevent credential leakage."
                ),
            });
        }
    }

    // 2. Scan Codex profiles for cli_auth_credentials_store = "keyring" or "auto"
    if let Some(codex) = target_engines.iter().find(|e| e.key == "codex") {
        let codex_root = resolver.profiles_root(codex);
        if codex_root.is_dir() {
            let mut entries: Vec<PathBuf> = fs::read_dir(&codex_root)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_dir()
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|s| !s.starts_with('.') && !s.starts_with('_'))
                })
                .collect();
            entries.sort();
            for prof_dir in entries {
                let cfg_path = prof_dir.join(&codex.primary_file);
                if !cfg_path.is_file() {
                    continue;
                }
                let Ok(raw) = fs::read_to_string(&cfg_path) else {
                    continue;
                };
                if let Some(store) = read_credentials_store(&raw) {
                    let lower = store.to_ascii_lowercase();
                    if lower == "keyring" || lower == "auto" {
                        let name = prof_dir
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        findings.push(IsolationFinding {
                            severity: "warn".into(),
                            category: "keyring".into(),
                            engine: "codex".into(),
                            title: format!("Codex profile '{name}' uses '{store}' credential store"),
                            detail: "Set cli_auth_credentials_store = \"file\" in config.toml so credentials remain isolated per profile instead of sharing the OS keyring.".into(),
                        });
                    }
                }
            }
        }
    }

    // 3. Check cross-volume mismatch between profiles_root and shared_session_home
    for eng in &target_engines {
        if eng.session_dirs.is_empty() {
            continue;
        }
        let root = resolver.profiles_root(eng);
        let shared = resolver.shared_session_home(eng);
        if paths_on_different_volumes(&root, &shared) {
            findings.push(IsolationFinding {
                severity: "warn".into(),
                category: "cross_volume".into(),
                engine: eng.key.clone(),
                title: format!(
                    "{} profiles and shared sessions are on different volumes",
                    eng.label
                ),
                detail: format!(
                    "Hardlinks cannot span volumes ({} vs {}); session index and project-view linking will fall back to file copies.",
                    root.display(),
                    shared.display()
                ),
            });
        }
    }

    // 4. Check work_dir (if provided) for project-level override files
    if let Some(wd) = work_dir.map(str::trim).filter(|s| !s.is_empty()) {
        for (eng_tag, rel_file) in detect_project_overrides(Path::new(wd), normalized_filter) {
            findings.push(IsolationFinding {
                severity: "info".into(),
                category: "project_override".into(),
                engine: eng_tag.to_string(),
                title: format!("Project override file detected: {rel_file}"),
                detail: format!(
                    "{rel_file} exists in the working directory and may take precedence over profile settings."
                ),
            });
        }
    }

    // 5. Check if any existing profile root is missing .gitignore
    for eng in &target_engines {
        let root = resolver.profiles_root(eng);
        if root.is_dir() {
            let gitignore = root.join(".gitignore");
            if !gitignore.exists() && !is_link(&gitignore) {
                findings.push(IsolationFinding {
                    severity: "warn".into(),
                    category: "gitignore".into(),
                    engine: eng.key.clone(),
                    title: format!("{} profiles root is missing .gitignore", eng.label),
                    detail: format!(
                        "Add a .gitignore in {} to prevent accidental commits of profile credentials or local databases.",
                        root.display()
                    ),
                });
            }
        }
    }

    Ok(IsolationAudit {
        scrub_enabled,
        conflicting_env_vars: conflicting_env_list,
        findings,
    })
}

pub fn doctor_report(engine_key: &str, name: Option<String>) -> AppResult<String> {
    doctor_report_with(&PathResolver::system(), engine_key, name)
}

pub fn doctor_report_with(
    resolver: &PathResolver,
    engine_key: &str,
    name: Option<String>,
) -> AppResult<String> {
    let engine = get_engine(engine_key)?;
    let root = resolver.profiles_root(&engine);
    let home = resolver.default_home(&engine);
    let shared = resolver.shared_session_home(&engine);
    let global = load_global_settings_with(resolver).unwrap_or_default();
    let cli = cli_status_for_engine(&engine, false, resolver);
    let terminals = list_terminals();
    let detected_terms: Vec<&str> = terminals
        .iter()
        .filter(|t| t.available && t.id != "auto" && t.id != "custom")
        .map(|t| t.label.as_str())
        .collect();

    let mut lines = vec![
        format!(
            "Platform      : {} ({})",
            os_label(),
            std::env::consts::ARCH
        ),
        format!("Engine        : {}", engine.label),
        format!("Profiles root : {}", root.display()),
        format!("Default home  : {}", home.display()),
        format!("Shared home   : {}", shared.display()),
        format!(
            "{} : {}",
            engine.home_env,
            resolver
                .env_var(&engine.home_env)
                .unwrap_or_else(|| "(unset)".into())
        ),
    ];
    for extra in &engine.extra_env_vars {
        lines.push(format!(
            "{extra} : {}",
            resolver.env_var(extra).unwrap_or_else(|| "(unset)".into())
        ));
    }
    lines.extend([
        format!(
            "Env scrubbing : {}",
            if global.scrub_conflicting_env {
                "enabled"
            } else {
                "disabled"
            }
        ),
        format!(
            "Terminal pref : {}",
            global.terminal.as_deref().unwrap_or("auto")
        ),
        format!(
            "Terminals     : {}",
            if detected_terms.is_empty() {
                "(none detected)".to_string()
            } else {
                detected_terms.join(", ")
            }
        ),
        String::new(),
    ]);

    lines.push(if let Some(ref p) = cli.resolved_path {
        if let Some(ref v) = cli.version {
            format!("[ok] {} found: {p} ({v})", cli.command)
        } else {
            format!("[ok] {} found: {p}", cli.command)
        }
    } else {
        format!(
            "[!!] {} not found in PATH or standard locations",
            cli.command
        )
    });

    lines.push(if root.is_dir() {
        "[ok] profiles root exists".into()
    } else {
        "[!!] profiles root missing".into()
    });

    if let Some(n) = name {
        let profiles = list_profiles_with(resolver, engine_key)?;
        match profiles.into_iter().find(|p| p.name == n) {
            None => lines.push(format!("[!!] profile '{n}' not found")),
            Some(s) => {
                lines.push(String::new());
                lines.push(format!("--- profile: {n} ---"));
                lines.push(if s.has_config {
                    format!("[ok] {}", engine.primary_file)
                } else {
                    format!("[!!] missing {}", engine.primary_file)
                });
                lines.push(if s.has_auth {
                    format!("[ok] {}", engine.secondary_file)
                } else {
                    format!("[!!] missing {}", engine.secondary_file)
                });
                lines.push(format!("[ok] session_mode = {}", s.session_mode));
                if !s.model.is_empty() {
                    lines.push(format!("[ok] model = {}", s.model));
                }
                if !s.base_url.is_empty() {
                    let safe_url = crate::engines::secrets::sanitize_url_for_display(&s.base_url);
                    lines.push(format!("[ok] base_url = {safe_url}"));
                }
            }
        }
    }

    Ok(lines.join("\n"))
}

pub fn app_about() -> AppAbout {
    AppAbout {
        name: "Profile Isolator".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        description: "Isolate Codex CLI, Claude Code, Gemini CLI, OpenCode, and Qwen Code configs across providers on Windows, macOS, and Linux".into(),
        repo: "https://github.com/lottshin/profile-isolator".into(),
        releases: "https://github.com/lottshin/profile-isolator/releases".into(),
        license: "MIT".into(),
        platform: os_key().into(),
        os_label: os_label().into(),
        arch: std::env::consts::ARCH.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::set_scrub_conflicting_env_with;
    use crate::test_support::TempDir;

    #[test]
    fn isolation_audit_reports_env_names_without_leaking_values_and_respects_scrub_toggle() {
        let tmp = TempDir::new("audit-env");
        let secret_val = "sk-live-NEVER-LEAK-THIS-SECRET-9999";
        let resolver = PathResolver::with_home(tmp.path().to_path_buf())
            .with_env("OPENAI_API_KEY", secret_val)
            .with_env("ANTHROPIC_API_KEY", "sk-ant-ALSO-SECRET-8888");

        // Default scrub_enabled = true -> env_conflict finding has severity "info"
        let audit_on = isolation_audit_with(&resolver, None, None).unwrap();
        assert!(audit_on.scrub_enabled);
        assert!(audit_on
            .conflicting_env_vars
            .iter()
            .any(|v| v.engine == "codex" && v.name == "OPENAI_API_KEY"));
        assert!(audit_on
            .conflicting_env_vars
            .iter()
            .any(|v| v.engine == "claude" && v.name == "ANTHROPIC_API_KEY"));
        let env_finding = audit_on
            .findings
            .iter()
            .find(|f| f.category == "env_conflict")
            .expect("env_conflict finding expected");
        assert_eq!(env_finding.severity, "info");

        // CRITICAL: serialized JSON must NEVER contain any secret value!
        let serialized = serde_json::to_string(&audit_on).unwrap();
        assert!(!serialized.contains(secret_val));
        assert!(!serialized.contains("sk-ant-ALSO-SECRET-8888"));

        // Toggle scrub OFF -> severity escalates to "warn"
        set_scrub_conflicting_env_with(&resolver, false).unwrap();
        let audit_off = isolation_audit_with(&resolver, None, None).unwrap();
        assert!(!audit_off.scrub_enabled);
        let env_warn = audit_off
            .findings
            .iter()
            .find(|f| f.category == "env_conflict")
            .expect("env_conflict warning expected");
        assert_eq!(env_warn.severity, "warn");
    }

    #[test]
    fn isolation_audit_detects_codex_keyring_project_overrides_and_missing_gitignore() {
        let tmp = TempDir::new("audit-findings");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let codex = get_engine("codex").unwrap();

        // Manually create a Codex profiles root WITHOUT .gitignore and with keyring/auto profiles
        let codex_root = resolver.profiles_root(&codex);
        let p_keyring = codex_root.join("corp");
        let p_auto = codex_root.join("auto-store");
        let p_file = codex_root.join("safe-file");
        fs::create_dir_all(&p_keyring).unwrap();
        fs::create_dir_all(&p_auto).unwrap();
        fs::create_dir_all(&p_file).unwrap();
        fs::write(
            p_keyring.join("config.toml"),
            "cli_auth_credentials_store = \"keyring\"\n",
        )
        .unwrap();
        fs::write(
            p_auto.join("config.toml"),
            "cli_auth_credentials_store = \"auto\"\n",
        )
        .unwrap();
        fs::write(
            p_file.join("config.toml"),
            "cli_auth_credentials_store = \"file\"\n",
        )
        .unwrap();

        // Create a project directory containing override files
        let proj = tmp.path().join("project");
        fs::create_dir_all(proj.join(".claude")).unwrap();
        fs::create_dir_all(proj.join(".gemini")).unwrap();
        fs::create_dir_all(proj.join(".qwen")).unwrap();
        fs::write(proj.join(".env"), "FOO=bar\n").unwrap();
        fs::write(proj.join(".claude/settings.local.json"), "{}\n").unwrap();
        fs::write(proj.join(".gemini/settings.json"), "{}\n").unwrap();
        fs::write(proj.join(".gemini/.env"), "GEMINI_MODEL=gemini-2.5-pro\n").unwrap();
        fs::write(proj.join(".qwen/settings.json"), "{}\n").unwrap();
        fs::write(proj.join("opencode.json"), "{}\n").unwrap();

        let audit =
            isolation_audit_with(&resolver, None, Some(&proj.display().to_string())).unwrap();

        // Keyring & auto detected; file store NOT flagged
        let keyring_findings: Vec<&IsolationFinding> = audit
            .findings
            .iter()
            .filter(|f| f.category == "keyring")
            .collect();
        assert_eq!(keyring_findings.len(), 2);
        assert!(keyring_findings.iter().all(|f| f.severity == "warn"));
        assert!(keyring_findings.iter().any(|f| f.title.contains("corp")));
        assert!(keyring_findings
            .iter()
            .any(|f| f.title.contains("auto-store")));
        assert!(!keyring_findings
            .iter()
            .any(|f| f.title.contains("safe-file")));

        // All 6 project override files detected as "info"
        let override_findings: Vec<&IsolationFinding> = audit
            .findings
            .iter()
            .filter(|f| f.category == "project_override")
            .collect();
        assert_eq!(override_findings.len(), 6);
        assert!(override_findings.iter().all(|f| f.severity == "info"));

        // Engine-filtered override detection only returns matching engine + .env
        let claude_overrides = detect_project_overrides(&proj, Some("claude"));
        assert_eq!(
            claude_overrides,
            vec![("all", ".env"), ("claude", ".claude/settings.local.json")]
        );

        // Missing .gitignore detected for Codex root
        assert!(audit
            .findings
            .iter()
            .any(|f| f.category == "gitignore" && f.engine == "codex" && f.severity == "warn"));

        // Once .gitignore is added, gitignore warning clears
        fs::write(codex_root.join(".gitignore"), "*\n").unwrap();
        let audit2 = isolation_audit_with(&resolver, Some("codex"), None).unwrap();
        assert!(!audit2.findings.iter().any(|f| f.category == "gitignore"));
    }

    #[test]
    fn windows_drive_prefix_extracts_drive_letter_case_insensitively() {
        assert_eq!(
            windows_drive_prefix(r"C:\Users\Dev\CodexProfiles").as_deref(),
            Some("c:")
        );
        assert_eq!(
            windows_drive_prefix(r"\\?\D:\Profiles\Codex").as_deref(),
            Some("d:")
        );
        assert_eq!(windows_drive_prefix("/home/dev/CodexProfiles"), None);
    }
}
