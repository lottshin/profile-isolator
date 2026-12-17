//! Profile management facade: lifecycle, config/auth files, and isolated CLI launching.

pub mod files;
pub mod launch;
pub mod lifecycle;
pub mod mcp;
pub mod meta;

pub use files::{
    read_profile_file, read_profile_file_with, save_profile_file, save_profile_file_with,
};
pub use launch::{launch_profile, launch_profile_with};
pub use lifecycle::{
    copy_profile, copy_profile_with, create_profile, create_profile_with, delete_profile,
    delete_profile_with, list_profiles, list_profiles_with, rename_profile, rename_profile_with,
    set_profile_order, set_profile_order_with,
};
pub use mcp::{
    get_profile_assets, get_profile_assets_with, remove_mcp_server, remove_mcp_server_with,
    set_instruction_shared, set_instruction_shared_with, sync_mcp_servers, sync_mcp_servers_with,
    toggle_mcp_server, toggle_mcp_server_with,
};
pub use meta::{get_profile_meta, get_profile_meta_with, set_profile_meta, set_profile_meta_with};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::paths::{
        join_rel_path, strip_verbatim_prefix, PathResolver, ROOT_GITIGNORE_CONTENT,
    };
    use crate::engines::secrets::mask_secret;
    use crate::engines::{get_engine, launch_env_vars};
    use crate::error::AppError;
    use crate::platform::fs_link::{is_link, wipe_path_safe};
    use crate::profiles::launch::{
        build_launch_spec, collect_project_override_warnings, ensure_opencode_xdg_dirs,
        prepare_session_view,
    };
    use crate::sessions::{
        enable_shared_sessions_with, read_explicit_session_policy, set_session_policy_with,
    };
    use crate::test_support::TempDir;
    use std::fs;

    #[test]
    fn profile_crud_copy_rename_order_and_safe_delete() {
        let tmp = TempDir::new("profile-crud");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let engine = get_engine("codex").unwrap();

        // Prepare shared session file to ensure delete_profile NEVER touches it
        let shared_sess = resolver.default_home(&engine).join("sessions");
        fs::create_dir_all(&shared_sess).unwrap();
        let sentinel = shared_sess.join("keep.jsonl");
        fs::write(&sentinel, "{}\n").unwrap();

        create_profile_with(&resolver, "codex", "alpha", false, false).unwrap();
        create_profile_with(&resolver, "codex", "beta", false, false).unwrap();

        // Root .gitignore must be auto-created on profile creation
        let root_gitignore = resolver.profiles_root(&engine).join(".gitignore");
        assert_eq!(
            fs::read_to_string(&root_gitignore).unwrap(),
            ROOT_GITIGNORE_CONTENT
        );

        // Fresh profiles start isolated until user opts into sharing
        let initial_list = list_profiles_with(&resolver, "codex").unwrap();
        assert_eq!(initial_list[0].session_mode, "isolated");
        assert!(!initial_list[0].sessions_shared);

        // Explicitly opt alpha and beta into shared sessions
        set_session_policy_with(&resolver, "codex", "alpha", "shared").unwrap();
        set_session_policy_with(&resolver, "codex", "beta", "shared").unwrap();

        // Save config with model_catalog_json — verify sanitization
        save_profile_file_with(
            &resolver,
            "codex",
            "alpha",
            "config",
            "model = \"gpt-5.4\"\nmodel_catalog_json = \"/bad\"\n",
        )
        .unwrap();
        let read_back = read_profile_file_with(&resolver, "codex", "alpha", "config").unwrap();
        assert!(!read_back.contains("model_catalog_json"));
        assert!(read_back.contains("gpt-5.4"));

        // Reorder: beta first, alpha second
        set_profile_order_with(&resolver, "codex", vec!["beta".into(), "alpha".into()]).unwrap();
        let list = list_profiles_with(&resolver, "codex").unwrap();
        assert_eq!(list[0].name, "beta");
        assert_eq!(list[1].name, "alpha");
        assert_eq!(list[1].model, "gpt-5.4");
        assert!(list[1].sessions_shared);
        assert_eq!(list[1].session_mode, "shared");

        // Duplicate beta -> inserted immediately after beta and inherits "shared" policy
        let copy_name = copy_profile_with(&resolver, "codex", "beta", None).unwrap();
        assert_eq!(copy_name, "beta-copy");
        let list2 = list_profiles_with(&resolver, "codex").unwrap();
        assert_eq!(
            list2.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            vec!["beta", "beta-copy", "alpha"]
        );
        assert_eq!(list2[1].session_mode, "shared");

        // Case-only rename & normal rename keep order intact
        rename_profile_with(&resolver, "codex", "alpha", "Alpha").unwrap();
        rename_profile_with(&resolver, "codex", "Alpha", "gamma").unwrap();
        let list3 = list_profiles_with(&resolver, "codex").unwrap();
        assert_eq!(
            list3.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            vec!["beta", "beta-copy", "gamma"]
        );

        // Delete profile must unlink sessions/ without touching shared sentinel!
        let beta_path = resolver.profile_path(&engine, "beta").unwrap();
        assert!(is_link(&beta_path.join("sessions")));
        delete_profile_with(&resolver, "codex", "beta").unwrap();
        assert!(!beta_path.exists());
        assert!(sentinel.is_file());
    }

    #[test]
    fn claude_copy_includes_settings_local_and_excludes_sessions() {
        let tmp = TempDir::new("claude-copy");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let engine = get_engine("claude").unwrap();

        create_profile_with(&resolver, "claude", "main", false, false).unwrap();
        let main_dir = resolver.profile_path(&engine, "main").unwrap();
        fs::write(main_dir.join("settings.local.json"), r#"{"local":true}"#).unwrap();
        fs::write(main_dir.join("state_5.sqlite"), b"never-copy").unwrap();

        let copied = copy_profile_with(&resolver, "claude", "main", Some("clone".into())).unwrap();
        let clone_dir = resolver.profile_path(&engine, &copied).unwrap();
        assert!(clone_dir.join("settings.json").is_file());
        assert!(clone_dir.join(".credentials.json").is_file());
        assert!(clone_dir.join("settings.local.json").is_file());
        assert!(!clone_dir.join("state_5.sqlite").exists());
        // Copying an isolated profile must keep the copy isolated (no secret symlinks!)
        assert!(!is_link(&clone_dir.join("projects")));
    }

    #[test]
    fn active_profile_matches_full_path_not_just_basename() {
        let tmp = TempDir::new("active-path");
        let unrelated_dir = tmp.path().join("other/work");
        fs::create_dir_all(&unrelated_dir).unwrap();

        let resolver = PathResolver::with_home(tmp.path().to_path_buf())
            .with_env("CODEX_HOME", unrelated_dir.display().to_string());
        create_profile_with(&resolver, "codex", "work", false, false).unwrap();

        let list = list_profiles_with(&resolver, "codex").unwrap();
        assert_eq!(list.len(), 1);
        assert!(
            !list[0].is_active,
            "different parent path must not mark profile active"
        );

        let exact_path = list[0].path.clone();
        let resolver_active =
            PathResolver::with_home(tmp.path().to_path_buf()).with_env("CODEX_HOME", exact_path);
        let list_active = list_profiles_with(&resolver_active, "codex").unwrap();
        assert!(list_active[0].is_active);
    }

    #[test]
    fn save_profile_file_refuses_masked_secret_overwrite() {
        let tmp = TempDir::new("masked-save-guard");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        create_profile_with(&resolver, "codex", "prod", false, false).unwrap();

        let real_auth = "{\n  \"OPENAI_API_KEY\": \"sk-live-secret-1234567890\"\n}\n";
        save_profile_file_with(&resolver, "codex", "prod", "auth", real_auth).unwrap();

        let masked = mask_secret("codex", real_auth);
        let err = save_profile_file_with(&resolver, "codex", "prod", "auth", &masked).unwrap_err();
        assert!(err.to_string().contains("masked placeholder"));

        // Existing real secret must remain intact on disk
        let still_real = read_profile_file_with(&resolver, "codex", "prod", "auth").unwrap();
        assert_eq!(still_real, real_auth);

        // Replacing with a new real secret must succeed
        let rotated = "{\n  \"OPENAI_API_KEY\": \"sk-live-rotated-9876543210\"\n}\n";
        save_profile_file_with(&resolver, "codex", "prod", "auth", rotated).unwrap();
        assert_eq!(
            read_profile_file_with(&resolver, "codex", "prod", "auth").unwrap(),
            rotated
        );
    }

    #[test]
    fn launch_validates_missing_work_dir_upfront() {
        let tmp = TempDir::new("launch-workdir");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        create_profile_with(&resolver, "codex", "dev", false, false).unwrap();

        let missing = tmp.path().join("does-not-exist");
        let err = launch_profile_with(
            &resolver,
            "codex",
            "dev",
            Some(missing.display().to_string()),
            false,
            vec![],
            None,
        )
        .unwrap_err();
        let msg = err.to_string();
        assert!(matches!(err, AppError::InvalidWorkDir(_)));
        assert!(msg.contains('\n'), "error should be multi-line: {msg}");
        assert!(msg.contains("does-not-exist"));
    }

    #[test]
    fn prepare_session_view_strictly_obeys_isolated_project_view_and_shared_policies() {
        let tmp = TempDir::new("launch-policy");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let codex = get_engine("codex").unwrap();

        let project_dir = tmp.path().join("repo");
        fs::create_dir_all(&project_dir).unwrap();
        let proj_str = project_dir.display().to_string();

        // Seed shared Codex sessions
        let shared = resolver.default_home(&codex);
        fs::create_dir_all(shared.join("sessions/2026/05/01")).unwrap();
        fs::write(
            shared.join("sessions/2026/05/01/r1.jsonl"),
            format!(
                "{{\"type\":\"session_meta\",\"payload\":{{\"cwd\":{},\"session_id\":\"s1\"}}}}\n",
                serde_json::to_string(&proj_str).unwrap()
            ),
        )
        .unwrap();

        create_profile_with(&resolver, "codex", "strict-iso", false, false).unwrap();
        let prof = resolver.profile_path(&codex, "strict-iso").unwrap();

        // 1. Isolated profile MUST NEVER auto-link or build project view on launch
        let mut warnings = Vec::new();
        let (mode, count, cached) = prepare_session_view(
            &resolver,
            &codex,
            &prof,
            &proj_str,
            &proj_str,
            &mut warnings,
        );
        assert_eq!(mode, "isolated");
        assert_eq!(count, None);
        assert!(!cached);
        assert!(!is_link(&prof.join("sessions")));
        assert!(!prof.join(".session-view.json").exists());

        // 2. Explicit "project-view" policy builds project view when work_dir is non-empty
        set_session_policy_with(&resolver, "codex", "strict-iso", "project-view").unwrap();
        warnings.clear();
        let (mode_pv, count_pv, _) = prepare_session_view(
            &resolver,
            &codex,
            &prof,
            &proj_str,
            &proj_str,
            &mut warnings,
        );
        assert_eq!(mode_pv, "project-view");
        assert_eq!(count_pv, Some(1));
        assert!(prof.join("sessions/2026/05/01/r1.jsonl").is_file());

        // 2b. Explicit "project-view" with empty work_dir falls back to shared for that launch ONLY
        // without clobbering .profile-meta.json!
        warnings.clear();
        let (mode_fb, _, _) =
            prepare_session_view(&resolver, &codex, &prof, "", &proj_str, &mut warnings);
        assert_eq!(mode_fb, "full-share");
        assert!(!warnings.is_empty());
        assert_eq!(
            read_explicit_session_policy(&prof).as_deref(),
            Some("project-view")
        );

        // 3. Explicit "shared" policy keeps full shared library even when work_dir is non-empty
        set_session_policy_with(&resolver, "codex", "strict-iso", "shared").unwrap();
        warnings.clear();
        let (mode_sh, count_sh, _) = prepare_session_view(
            &resolver,
            &codex,
            &prof,
            &proj_str,
            &proj_str,
            &mut warnings,
        );
        assert_eq!(mode_sh, "full-share");
        assert_eq!(count_sh, None);
        assert!(is_link(&prof.join("sessions")));
        assert!(!prof.join(".session-view.json").exists());
    }

    #[test]
    fn launch_helpers_scrub_env_provision_opencode_xdg_and_warn_on_project_overrides() {
        let tmp = TempDir::new("launch-helpers");
        let oc = get_engine("opencode").unwrap();
        let claude = get_engine("claude").unwrap();

        let prof = tmp.path().join("OpenCodeProfiles/zen");
        ensure_opencode_xdg_dirs(&prof);
        assert!(prof.join("xdg-config").is_dir());
        assert!(prof.join("data/opencode").is_dir());
        assert!(prof.join("state").is_dir());
        assert!(prof.join("cache").is_dir());

        let spec_on = build_launch_spec(&oc, &prof, "zen", "/tmp".into(), None, vec![], true);
        assert!(spec_on.unset_vars.contains(&"OPENCODE_CONFIG".to_string()));
        assert!(spec_on.unset_vars.contains(&"OPENAI_API_KEY".to_string()));
        assert_eq!(spec_on.env_vars.len(), 5);

        let spec_off = build_launch_spec(&oc, &prof, "zen", "/tmp".into(), None, vec![], false);
        assert!(spec_off.unset_vars.is_empty());

        // Per-profile extra_env is appended after isolation env vars, keeping primary_env intact
        let mut extra = std::collections::BTreeMap::new();
        extra.insert("HTTPS_PROXY".into(), "http://127.0.0.1:7890".into());
        meta::write_profile_meta(&prof, "note", &extra).unwrap();
        let spec_extra = build_launch_spec(&oc, &prof, "zen", "/tmp".into(), None, vec![], true);
        assert_eq!(spec_extra.primary_env().0, "OPENCODE_CONFIG_DIR");
        assert_eq!(spec_extra.env_vars.len(), 6);
        assert_eq!(
            spec_extra.env_vars[5],
            ("HTTPS_PROXY".into(), "http://127.0.0.1:7890".into())
        );

        // Project override warnings trigger for matching engine files
        let proj = tmp.path().join("proj");
        fs::create_dir_all(proj.join(".claude")).unwrap();
        fs::write(proj.join(".claude/settings.local.json"), "{}\n").unwrap();
        let mut warnings = Vec::new();
        let proj_s = proj.display().to_string();
        collect_project_override_warnings(&claude, &proj_s, &proj_s, &mut warnings);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains(".claude/settings.local.json"));

        // Non-matching engine without .env gets no project override warning
        let mut oc_warnings = Vec::new();
        collect_project_override_warnings(&oc, &proj_s, &proj_s, &mut oc_warnings);
        assert!(oc_warnings.is_empty());
    }

    #[test]
    fn list_profiles_auto_creates_root_gitignore_without_overwriting_custom_file() {
        let tmp = TempDir::new("root-gitignore");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let codex = get_engine("codex").unwrap();
        let root = resolver.profiles_root(&codex);
        fs::create_dir_all(&root).unwrap();
        assert!(!root.join(".gitignore").exists());

        // Listing profiles on an existing root auto-creates .gitignore
        let _ = list_profiles_with(&resolver, "codex").unwrap();
        assert_eq!(
            fs::read_to_string(root.join(".gitignore")).unwrap(),
            ROOT_GITIGNORE_CONTENT
        );

        // User-customized .gitignore must never be overwritten
        fs::write(root.join(".gitignore"), "# custom\n*.json\n").unwrap();
        let _ = list_profiles_with(&resolver, "codex").unwrap();
        assert_eq!(
            fs::read_to_string(root.join(".gitignore")).unwrap(),
            "# custom\n*.json\n"
        );
    }

    #[test]
    fn gemini_profile_create_nested_save_import_copy_and_safe_delete() {
        let tmp = TempDir::new("gemini-lifecycle");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let engine = get_engine("gemini").unwrap();

        // Populate default ~/.gemini with config, oauth, tmp/, cache/, and sqlite files
        let default_gem = resolver.default_home(&engine);
        fs::create_dir_all(default_gem.join("tmp")).unwrap();
        fs::create_dir_all(default_gem.join("cache")).unwrap();
        let shared_sentinel = default_gem.join("tmp/keep-session.json");
        fs::write(&shared_sentinel, "{\"id\":\"s1\"}\n").unwrap();
        fs::write(default_gem.join("cache/blob.bin"), b"skip-cache").unwrap();
        fs::write(default_gem.join("state.sqlite"), b"skip-sqlite").unwrap();
        fs::write(default_gem.join("history.db"), b"skip-db").unwrap();
        fs::write(
            default_gem.join("settings.json"),
            "{\"model\":{\"name\":\"gemini-2.5-pro\"}}\n",
        )
        .unwrap();
        fs::write(
            default_gem.join(".env"),
            "GEMINI_API_KEY=AIzaSyImportedKey123\nGOOGLE_GEMINI_BASE_URL=https://proxy.gem.dev/v1\n",
        )
        .unwrap();
        fs::write(
            default_gem.join("oauth_creds.json"),
            "{\"access\":\"ok\"}\n",
        )
        .unwrap();

        // Import from default ~/.gemini -> copies into <profile>/.gemini/ excluding tmp/cache/db
        create_profile_with(&resolver, "gemini", "imported", true, false).unwrap();
        let imp_dir = resolver.profile_path(&engine, "imported").unwrap();
        assert!(join_rel_path(&imp_dir, ".gemini/settings.json").is_file());
        assert!(join_rel_path(&imp_dir, ".gemini/.env").is_file());
        assert!(join_rel_path(&imp_dir, ".gemini/oauth_creds.json").is_file());
        assert!(!join_rel_path(&imp_dir, ".gemini/cache").exists());
        assert!(!join_rel_path(&imp_dir, ".gemini/state.sqlite").exists());
        assert!(!join_rel_path(&imp_dir, ".gemini/history.db").exists());
        assert!(!is_link(&join_rel_path(&imp_dir, ".gemini/tmp")));

        // Opt into session sharing explicitly
        enable_shared_sessions_with(&resolver, "gemini", "imported").unwrap();
        assert!(is_link(&join_rel_path(&imp_dir, ".gemini/tmp")));

        // Verify summary parses model, base_url, provider, and has_auth
        let list = list_profiles_with(&resolver, "gemini").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].model, "gemini-2.5-pro");
        assert_eq!(list[0].provider, "proxy.gem.dev");
        assert_eq!(list[0].base_url, "https://proxy.gem.dev/v1");
        assert!(list[0].has_config);
        assert!(list[0].has_auth);
        assert!(list[0].sessions_shared);

        // Masked .env overwrite guard must refuse clobbering GEMINI_API_KEY
        let orig_env = read_profile_file_with(&resolver, "gemini", "imported", "auth").unwrap();
        let masked_env = mask_secret("gemini", &orig_env);
        let err = save_profile_file_with(&resolver, "gemini", "imported", "auth", &masked_env)
            .unwrap_err();
        assert!(err.to_string().contains("masked placeholder"));

        // Nested parent auto-creation when saving after removing `.gemini/`
        create_profile_with(&resolver, "gemini", "fresh", false, false).unwrap();
        let fresh_dir = resolver.profile_path(&engine, "fresh").unwrap();
        wipe_path_safe(&fresh_dir.join(".gemini")).unwrap();
        save_profile_file_with(
            &resolver,
            "gemini",
            "fresh",
            "config",
            "{\"model\":{\"name\":\"gemini-2.5-flash\"}}\n",
        )
        .unwrap();
        save_profile_file_with(
            &resolver,
            "gemini",
            "fresh",
            "auth",
            "GEMINI_API_KEY=AIzaSyFreshKey999\n",
        )
        .unwrap();
        assert!(join_rel_path(&fresh_dir, ".gemini/settings.json").is_file());
        assert!(join_rel_path(&fresh_dir, ".gemini/.env").is_file());

        // Safe delete unlinks `.gemini/tmp` without touching `~/.gemini/tmp`
        delete_profile_with(&resolver, "gemini", "imported").unwrap();
        assert!(!imp_dir.exists());
        assert!(shared_sentinel.is_file());
    }

    #[test]
    fn opencode_profile_import_nested_auth_multi_env_and_db_exclusion() {
        let tmp = TempDir::new("opencode-lifecycle");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let engine = get_engine("opencode").unwrap();

        // Populate ~/.config/opencode and ~/.local/share/opencode
        let cfg_home = resolver.default_home(&engine);
        let data_home = resolver.opencode_default_data_dir();
        fs::create_dir_all(cfg_home.join("agents")).unwrap();
        fs::create_dir_all(cfg_home.join("skills/rust")).unwrap();
        fs::create_dir_all(&data_home).unwrap();
        fs::write(
            cfg_home.join("opencode.json"),
            r#"{
  // OpenCode JSONC comment
  "$schema": "https://opencode.ai/config.json",
  "model": "openrouter/anthropic/claude-sonnet-4-5",
  "provider": {
    "openrouter": {
      "options": {
        "baseURL": "https://openrouter.ai/api/v1",
      },
    },
  },
}"#,
        )
        .unwrap();
        fs::write(cfg_home.join("agents/reviewer.md"), "# Reviewer\n").unwrap();
        fs::write(cfg_home.join("skills/rust/SKILL.md"), "# Rust\n").unwrap();
        fs::write(
            data_home.join("auth.json"),
            r#"{"openrouter":{"type":"api","key":"sk-or-secret-123456"}}"#,
        )
        .unwrap();
        fs::write(data_home.join("opencode.db"), b"SQLite format 3\0").unwrap();
        fs::write(data_home.join("opencode.db-wal"), b"wal").unwrap();
        fs::write(data_home.join("opencode.db-shm"), b"shm").unwrap();

        create_profile_with(&resolver, "opencode", "zen", true, false).unwrap();
        let prof = resolver.profile_path(&engine, "zen").unwrap();
        assert!(prof.join("opencode.json").is_file());
        assert!(prof.join("agents/reviewer.md").is_file());
        assert!(prof.join("skills/rust/SKILL.md").is_file());
        assert!(join_rel_path(&prof, "data/opencode/auth.json").is_file());
        // CRITICAL: opencode.db* MUST NEVER be copied from default data home
        assert!(!join_rel_path(&prof, "data/opencode/opencode.db").exists());
        assert!(!join_rel_path(&prof, "data/opencode/opencode.db-wal").exists());
        assert!(!join_rel_path(&prof, "data/opencode/opencode.db-shm").exists());

        let list = list_profiles_with(&resolver, "opencode").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].model, "openrouter/anthropic/claude-sonnet-4-5");
        assert_eq!(list[0].provider, "openrouter");
        assert_eq!(list[0].base_url, "https://openrouter.ai/api/v1");
        assert!(list[0].has_config);
        assert!(list[0].has_auth);
        assert_eq!(list[0].session_mode, "isolated");
        assert!(!list[0].sessions_shared);

        // Verify full 5-var XDG launch env isolation for OpenCode
        let envs = launch_env_vars(&engine, &prof);
        assert_eq!(envs.len(), 5);
        assert_eq!(envs[0].0, "OPENCODE_CONFIG_DIR");
        assert_eq!(
            envs[0].1,
            strip_verbatim_prefix(&prof.display().to_string())
        );
        assert_eq!(envs[1].0, "XDG_CONFIG_HOME");
        assert_eq!(
            envs[1].1,
            strip_verbatim_prefix(&prof.join("xdg-config").display().to_string())
        );
        assert_eq!(envs[2].0, "XDG_DATA_HOME");
        assert_eq!(
            envs[2].1,
            strip_verbatim_prefix(&prof.join("data").display().to_string())
        );
        assert_eq!(envs[3].0, "XDG_STATE_HOME");
        assert_eq!(
            envs[3].1,
            strip_verbatim_prefix(&prof.join("state").display().to_string())
        );
        assert_eq!(envs[4].0, "XDG_CACHE_HOME");
        assert_eq!(
            envs[4].1,
            strip_verbatim_prefix(&prof.join("cache").display().to_string())
        );

        // Duplicate must copy config/agents/auth.json while excluding opencode.db*
        fs::write(
            join_rel_path(&prof, "data/opencode/opencode.db"),
            b"live-db",
        )
        .unwrap();
        let copy_name =
            copy_profile_with(&resolver, "opencode", "zen", Some("zen2".into())).unwrap();
        let copy_dir = resolver.profile_path(&engine, &copy_name).unwrap();
        assert!(copy_dir.join("opencode.json").is_file());
        assert!(copy_dir.join("agents/reviewer.md").is_file());
        assert!(join_rel_path(&copy_dir, "data/opencode/auth.json").is_file());
        assert!(!join_rel_path(&copy_dir, "data/opencode/opencode.db").exists());
    }

    #[test]
    fn opencode_import_checks_local_share_then_falls_back_to_dot_opencode_auth() {
        // Case 1: Only ~/.opencode/auth.json exists (Windows / legacy OpenCode install)
        let tmp_fb = TempDir::new("opencode-win-fallback");
        let resolver_fb = PathResolver::with_home(tmp_fb.path().to_path_buf());
        let fallback_dir = tmp_fb.path().join(".opencode");
        fs::create_dir_all(&fallback_dir).unwrap();
        let fallback_auth = r#"{"anthropic":{"type":"api","key":"sk-ant-fallback-9999"}}"#;
        fs::write(fallback_dir.join("auth.json"), fallback_auth).unwrap();

        create_profile_with(&resolver_fb, "opencode", "win-imported", true, false).unwrap();
        let imported =
            read_profile_file_with(&resolver_fb, "opencode", "win-imported", "auth").unwrap();
        assert_eq!(imported, fallback_auth);
        let cfg =
            read_profile_file_with(&resolver_fb, "opencode", "win-imported", "config").unwrap();
        assert!(cfg.contains("opencode.ai/config.json"));

        let list_fb = list_profiles_with(&resolver_fb, "opencode").unwrap();
        assert_eq!(list_fb.len(), 1);
        assert!(list_fb[0].has_auth);

        // Case 2: Both ~/.local/share/opencode/auth.json and ~/.opencode/auth.json exist
        // -> primary ~/.local/share/opencode/auth.json MUST take precedence
        let tmp_both = TempDir::new("opencode-auth-precedence");
        let resolver_both = PathResolver::with_home(tmp_both.path().to_path_buf());
        let primary_dir = resolver_both.opencode_default_data_dir();
        let legacy_dir = tmp_both.path().join(".opencode");
        fs::create_dir_all(&primary_dir).unwrap();
        fs::create_dir_all(&legacy_dir).unwrap();
        let primary_auth = r#"{"openai":{"type":"api","key":"sk-primary-1111"}}"#;
        let legacy_auth = r#"{"openai":{"type":"api","key":"sk-legacy-2222"}}"#;
        fs::write(primary_dir.join("auth.json"), primary_auth).unwrap();
        fs::write(legacy_dir.join("auth.json"), legacy_auth).unwrap();

        create_profile_with(&resolver_both, "opencode", "preferred", true, false).unwrap();
        let imported_pref =
            read_profile_file_with(&resolver_both, "opencode", "preferred", "auth").unwrap();
        assert_eq!(imported_pref, primary_auth);
    }

    #[test]
    fn qwen_profile_create_import_summary_and_env_guard() {
        let tmp = TempDir::new("qwen-lifecycle");
        let resolver = PathResolver::with_home(tmp.path().to_path_buf());
        let engine = get_engine("qwen").unwrap();

        let default_qwen = resolver.default_home(&engine);
        fs::create_dir_all(default_qwen.join("tmp")).unwrap();
        fs::create_dir_all(default_qwen.join("daemon")).unwrap();
        fs::write(default_qwen.join("daemon/pid"), "12345").unwrap();
        fs::write(default_qwen.join("state.sqlite"), b"skip").unwrap();
        fs::write(
            default_qwen.join("settings.json"),
            "{\"model\":{\"name\":\"qwen3-coder-plus\"}}\n",
        )
        .unwrap();
        fs::write(
            default_qwen.join(".env"),
            "DASHSCOPE_API_KEY=sk-dash-live-123456\nOPENAI_BASE_URL=https://dashscope.aliyuncs.com/compatible-mode/v1\n",
        )
        .unwrap();

        create_profile_with(&resolver, "qwen", "dashscope", true, false).unwrap();
        let prof = resolver.profile_path(&engine, "dashscope").unwrap();
        assert!(prof.join("settings.json").is_file());
        assert!(prof.join(".env").is_file());
        assert!(!prof.join("daemon").exists());
        assert!(!prof.join("state.sqlite").exists());
        assert!(!is_link(&prof.join("tmp")));

        enable_shared_sessions_with(&resolver, "qwen", "dashscope").unwrap();
        assert!(is_link(&prof.join("tmp")));

        let list = list_profiles_with(&resolver, "qwen").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].model, "qwen3-coder-plus");
        assert_eq!(list[0].provider, "dashscope.aliyuncs.com");
        assert!(list[0].has_config);
        assert!(list[0].has_auth);
        assert!(list[0].sessions_shared);

        // Masked overwrite guard protects Qwen `.env`
        let orig = read_profile_file_with(&resolver, "qwen", "dashscope", "auth").unwrap();
        let masked = mask_secret("qwen", &orig);
        assert!(save_profile_file_with(&resolver, "qwen", "dashscope", "auth", &masked).is_err());

        // Fresh Qwen profile starts with clean stubs and has_auth = false
        create_profile_with(&resolver, "qwen", "blank", false, false).unwrap();
        let list2 = list_profiles_with(&resolver, "qwen").unwrap();
        let blank = list2.iter().find(|p| p.name == "blank").unwrap();
        assert_eq!(blank.model, "qwen3-coder-plus");
        assert_eq!(blank.provider, "DashScope / Qwen");
        assert!(!blank.has_auth);
    }
}
