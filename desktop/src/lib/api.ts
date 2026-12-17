import type {
  AppAbout,
  BackupConflictMode,
  BackupExportResult,
  BackupImportResult,
  BackupInspectResult,
  BackupMode,
  CacheReport,
  CliInstallInfo,
  CliStatus,
  ConnectionTestResult,
  EngineInfo,
  EngineKey,
  FileValidation,
  GlobalSettings,
  IsolationAudit,
  IsolatorSettings,
  LaunchResult,
  McpSyncResult,
  PlatformInfo,
  PlatformOs,
  ProfileAssetsStatus,
  ProfileMeta,
  ProfileSummary,
  SessionPolicy,
  TerminalInfo,
  TestConnectionParams,
  UpdateInfo,
} from "../types/api";
import { detectFallbackPlatform } from "./platform";
import { validateFileLocal } from "./parsers";

type MockModule = typeof import("./mockApi");
let mockModulePromise: Promise<MockModule> | null = null;

function loadMockModule(): Promise<MockModule> {
  if (!mockModulePromise) {
    mockModulePromise = import("./mockApi");
  }
  return mockModulePromise;
}

async function getMockBackend() {
  const mod = await loadMockModule();
  return mod.mockBackend;
}

export function isTauriRuntime(): boolean {
  if (typeof window === "undefined") return false;
  const w = window as unknown as Record<string, unknown>;
  return Boolean(w.__TAURI_INTERNALS__ || w.__TAURI__);
}

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke: tauriInvoke } = await import("@tauri-apps/api/core");
  return tauriInvoke<T>(cmd, args);
}

export const api = {
  isMockMode: () => !isTauriRuntime(),

  getMockOs: async (): Promise<PlatformOs> => {
    const mod = await loadMockModule();
    return mod.getMockOs();
  },

  setMockOs: async (os: PlatformOs): Promise<PlatformInfo> => {
    const mod = await loadMockModule();
    return mod.setMockOs(os);
  },

  platformInfo: async (): Promise<PlatformInfo> => {
    if (!isTauriRuntime()) return (await getMockBackend()).platformInfo();
    try {
      return await invoke<PlatformInfo>("cmd_platform_info");
    } catch {
      return detectFallbackPlatform();
    }
  },

  engines: async (): Promise<EngineInfo[]> =>
    isTauriRuntime()
      ? invoke<EngineInfo[]>("cmd_engines")
      : (await getMockBackend()).engines(),

  cliStatus: async (refresh = false): Promise<Record<string, CliStatus>> => {
    if (!isTauriRuntime()) return (await getMockBackend()).cliStatus(refresh);
    try {
      return await invoke<Record<string, CliStatus>>("cmd_cli_status", { refresh });
    } catch {
      return {};
    }
  },

  listTerminals: async (): Promise<TerminalInfo[]> => {
    if (!isTauriRuntime()) return (await getMockBackend()).listTerminals();
    try {
      return await invoke<TerminalInfo[]>("cmd_list_terminals");
    } catch {
      return [{ id: "auto", label: "Auto", available: true, path: null, isDefault: true }];
    }
  },

  getGlobalSettings: async (): Promise<GlobalSettings> => {
    if (!isTauriRuntime()) return (await getMockBackend()).getGlobalSettings();
    try {
      const gs = await invoke<GlobalSettings>("cmd_get_global_settings");
      return {
        ...gs,
        scrubConflictingEnv: gs.scrubConflictingEnv ?? true,
        closeToTray: gs.closeToTray ?? false,
      };
    } catch {
      const base = await invoke<string | null>("cmd_get_profiles_base").catch(() => null);
      return {
        profilesBase: base,
        terminal: "auto",
        customTerminalCmd: null,
        scrubConflictingEnv: true,
        closeToTray: false,
      };
    }
  },

  setScrubEnv: async (enabled: boolean): Promise<GlobalSettings> => {
    if (!isTauriRuntime()) return (await getMockBackend()).setScrubEnv(enabled);
    return invoke<GlobalSettings>("cmd_set_scrub_env", { enabled });
  },

  setCloseToTray: async (enabled: boolean): Promise<GlobalSettings> => {
    if (!isTauriRuntime()) return (await getMockBackend()).setCloseToTray(enabled);
    return invoke<GlobalSettings>("cmd_set_close_to_tray", { enabled });
  },

  setTerminalPreference: async (
    terminal?: string | null,
    customTerminalCmd?: string | null
  ): Promise<GlobalSettings> => {
    if (!isTauriRuntime()) {
      return (await getMockBackend()).setTerminalPreference(terminal, customTerminalCmd);
    }
    return invoke<GlobalSettings>("cmd_set_terminal_preference", {
      terminal: terminal ?? null,
      customTerminalCmd: customTerminalCmd ?? null,
    });
  },

  listProfiles: async (engine: string): Promise<ProfileSummary[]> =>
    isTauriRuntime()
      ? invoke<ProfileSummary[]>("cmd_list_profiles", { engine })
      : (await getMockBackend()).listProfiles(engine),

  ensureRoot: async (engine: string): Promise<string> =>
    isTauriRuntime()
      ? invoke<string>("cmd_ensure_root", { engine })
      : (await getMockBackend()).ensureRoot(engine),

  profilesRoot: async (engine: string): Promise<string> =>
    isTauriRuntime()
      ? invoke<string>("cmd_profiles_root", { engine })
      : (await getMockBackend()).profilesRoot(engine),

  sharedHome: async (engine: string): Promise<string> =>
    isTauriRuntime()
      ? invoke<string>("cmd_shared_home", { engine })
      : (await getMockBackend()).sharedHome(engine),

  createProfile: async (
    engine: string,
    name: string,
    fromCurrent: boolean,
    force: boolean
  ): Promise<string> =>
    isTauriRuntime()
      ? invoke<string>("cmd_create_profile", { engine, name, fromCurrent, force })
      : (await getMockBackend()).createProfile(engine, name, fromCurrent, force),

  deleteProfile: async (engine: string, name: string): Promise<void> =>
    isTauriRuntime()
      ? invoke<void>("cmd_delete_profile", { engine, name })
      : (await getMockBackend()).deleteProfile(engine, name),

  copyProfile: async (
    engine: string,
    sourceName: string,
    newName?: string | null
  ): Promise<string> =>
    isTauriRuntime()
      ? invoke<string>("cmd_copy_profile", { engine, sourceName, newName: newName ?? null })
      : (await getMockBackend()).copyProfile(engine, sourceName, newName),

  renameProfile: async (engine: string, oldName: string, newName: string): Promise<string> =>
    isTauriRuntime()
      ? invoke<string>("cmd_rename_profile", { engine, oldName, newName })
      : (await getMockBackend()).renameProfile(engine, oldName, newName),

  setProfileOrder: async (engine: string, names: string[]): Promise<void> =>
    isTauriRuntime()
      ? invoke<void>("cmd_set_profile_order", { engine, names })
      : (await getMockBackend()).setProfileOrder(engine, names),

  readFile: async (engine: string, name: string, which: "config" | "auth"): Promise<string> =>
    isTauriRuntime()
      ? invoke<string>("cmd_read_file", { engine, name, which })
      : (await getMockBackend()).readFile(engine, name, which),

  saveFile: async (
    engine: string,
    name: string,
    which: "config" | "auth",
    content: string
  ): Promise<string> =>
    isTauriRuntime()
      ? invoke<string>("cmd_save_file", { engine, name, which, content })
      : (await getMockBackend()).saveFile(engine, name, which, content),

  maskSecret: async (engine: string, text: string): Promise<string> =>
    isTauriRuntime()
      ? invoke<string>("cmd_mask_secret", { engine, text })
      : (await getMockBackend()).maskSecret(engine, text),

  validateFile: async (
    engine: string,
    which: "config" | "auth",
    content: string
  ): Promise<FileValidation> => {
    if (!isTauriRuntime()) return (await getMockBackend()).validateFile(engine, which, content);
    try {
      return await invoke<FileValidation>("cmd_validate_file", { engine, which, content });
    } catch {
      return validateFileLocal(engine, which, content);
    }
  },

  validateDir: async (path: string): Promise<boolean> => {
    if (!path.trim()) return true;
    if (!isTauriRuntime()) return (await getMockBackend()).validateDir(path);
    try {
      return await invoke<boolean>("cmd_validate_dir", { path });
    } catch {
      return true;
    }
  },

  setSessionPolicy: async (
    engine: EngineKey,
    name: string,
    policy: SessionPolicy
  ): Promise<ProfileSummary> =>
    isTauriRuntime()
      ? invoke<ProfileSummary>("cmd_set_session_policy", { engine, name, policy })
      : (await getMockBackend()).setSessionPolicy(engine, name, policy),

  shareSessions: async (engine: string, name: string): Promise<Record<string, unknown>> =>
    isTauriRuntime()
      ? invoke<Record<string, unknown>>("cmd_share_sessions", { engine, name })
      : (await getMockBackend()).shareSessions(engine, name),

  shareAll: async (engine: string): Promise<Record<string, unknown>[]> =>
    isTauriRuntime()
      ? invoke<Record<string, unknown>[]>("cmd_share_all", { engine })
      : (await getMockBackend()).shareAll(engine),

  shareStatus: async (engine: string, name?: string | null): Promise<string> =>
    isTauriRuntime()
      ? invoke<string>("cmd_share_status", { engine, name: name ?? null })
      : (await getMockBackend()).shareStatus(engine, name),

  isolationAudit: async (
    engine?: EngineKey | null,
    workDir?: string | null
  ): Promise<IsolationAudit> =>
    isTauriRuntime()
      ? invoke<IsolationAudit>("cmd_isolation_audit", {
          engine: engine ?? null,
          workDir: workDir ?? null,
        })
      : (await getMockBackend()).isolationAudit(engine ?? null, workDir ?? null),

  doctor: async (engine: string, name?: string | null): Promise<string> =>
    isTauriRuntime()
      ? invoke<string>("cmd_doctor", { engine, name: name ?? null })
      : (await getMockBackend()).doctor(engine, name),

  launch: async (
    engine: string,
    name: string,
    workDir: string | null,
    runCli: boolean,
    cliArgs: string[],
    terminal?: string | null
  ): Promise<LaunchResult> =>
    isTauriRuntime()
      ? invoke<LaunchResult>("cmd_launch", {
          engine,
          name,
          workDir,
          runCli,
          cliArgs,
          terminal: terminal ?? null,
        })
      : (await getMockBackend()).launch(engine, name, workDir, runCli, cliArgs, terminal),

  openPath: async (path: string): Promise<void> =>
    isTauriRuntime()
      ? invoke<void>("cmd_open_path", { path })
      : (await getMockBackend()).openPath(path),

  openExternalUrl: async (url: string): Promise<void> => {
    if (!isTauriRuntime()) {
      window.open(url, "_blank", "noopener,noreferrer");
      return;
    }
    const { open } = await import("@tauri-apps/plugin-shell");
    await open(url);
  },

  pickFolder: async (title = "Select folder"): Promise<string | null> => {
    if (!isTauriRuntime()) return (await getMockBackend()).pickFolder();
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const selected = await open({ directory: true, multiple: false, title });
      if (selected == null) return null;
      return typeof selected === "string" ? selected : String(selected);
    } catch {
      return invoke<string | null>("cmd_pick_folder");
    }
  },

  cacheReport: async (engine: string): Promise<CacheReport> =>
    isTauriRuntime()
      ? invoke<CacheReport>("cmd_cache_report", { engine })
      : (await getMockBackend()).cacheReport(engine),

  cleanProfileCache: async (
    engine: string,
    name: string,
    alsoClearRelocated = false
  ): Promise<Record<string, unknown>> =>
    isTauriRuntime()
      ? invoke<Record<string, unknown>>("cmd_clean_profile_cache", {
          engine,
          name,
          alsoClearRelocated,
        })
      : (await getMockBackend()).cleanProfileCache(engine, name, alsoClearRelocated),

  cleanAllCaches: async (
    engine: string,
    alsoClearRelocated = false
  ): Promise<Record<string, unknown>> =>
    isTauriRuntime()
      ? invoke<Record<string, unknown>>("cmd_clean_all_caches", {
          engine,
          alsoClearRelocated,
        })
      : (await getMockBackend()).cleanAllCaches(engine, alsoClearRelocated),

  getSettings: async (engine: string): Promise<IsolatorSettings> =>
    isTauriRuntime()
      ? invoke<IsolatorSettings>("cmd_get_settings", { engine })
      : (await getMockBackend()).getSettings(engine),

  getProfilesBase: async (): Promise<string | null> =>
    isTauriRuntime()
      ? invoke<string | null>("cmd_get_profiles_base")
      : (await getMockBackend()).getProfilesBase(),

  setSandboxCacheRoot: async (
    engine: string,
    root: string | null,
    applyToExisting: boolean
  ): Promise<Record<string, unknown>> =>
    isTauriRuntime()
      ? invoke<Record<string, unknown>>("cmd_set_sandbox_cache_root", {
          engine,
          root,
          applyToExisting,
        })
      : (await getMockBackend()).setSandboxCacheRoot(engine, root, applyToExisting),

  setProfilesRoot: async (
    engine: string,
    newRoot: string,
    leaveJunctionAtOld: boolean
  ): Promise<Record<string, unknown>> =>
    isTauriRuntime()
      ? invoke<Record<string, unknown>>("cmd_set_profiles_root", {
          engine,
          newRoot,
          leaveJunctionAtOld,
        })
      : (await getMockBackend()).setProfilesRoot(engine, newRoot, leaveJunctionAtOld),

  setProfilesBase: async (
    base: string,
    leaveJunctionAtOld: boolean
  ): Promise<Record<string, unknown>> =>
    isTauriRuntime()
      ? invoke<Record<string, unknown>>("cmd_set_profiles_base", { base, leaveJunctionAtOld })
      : (await getMockBackend()).setProfilesBase(base, leaveJunctionAtOld),

  testConnection: async (params: TestConnectionParams): Promise<ConnectionTestResult> => {
    const payload = {
      engine: params.engine,
      baseUrl: params.baseUrl ?? null,
      apiKey: params.apiKey ?? null,
      model: params.model ?? null,
      profileName: params.profileName ?? null,
      authHeader: params.authHeader ?? null,
      proxyEnv: params.proxyEnv ?? null,
    };
    if (!isTauriRuntime()) return (await getMockBackend()).testConnection(payload);
    return invoke<ConnectionTestResult>("cmd_test_connection", payload);
  },

  checkUpdate: async (): Promise<UpdateInfo> =>
    isTauriRuntime()
      ? invoke<UpdateInfo>("cmd_check_update")
      : (await getMockBackend()).checkUpdate(),

  pickBackupSavePath: async (defaultName: string): Promise<string | null> => {
    if (!isTauriRuntime()) return (await getMockBackend()).pickBackupSavePath(defaultName);
    const { save } = await import("@tauri-apps/plugin-dialog");
    const selected = await save({
      defaultPath: defaultName,
      filters: [{ name: "Profile Isolator Backup", extensions: ["json"] }],
    });
    return selected ?? null;
  },

  pickBackupOpenPath: async (): Promise<string | null> => {
    if (!isTauriRuntime()) return (await getMockBackend()).pickBackupOpenPath();
    const { open } = await import("@tauri-apps/plugin-dialog");
    const selected = await open({
      multiple: false,
      directory: false,
      filters: [{ name: "Profile Isolator Backup", extensions: ["json"] }],
    });
    if (selected == null) return null;
    return Array.isArray(selected) ? selected[0] ?? null : selected;
  },

  exportBackup: async (
    path: string,
    mode: BackupMode,
    passphrase?: string | null
  ): Promise<BackupExportResult> =>
    isTauriRuntime()
      ? invoke<BackupExportResult>("cmd_export_backup", {
          path,
          mode,
          passphrase: passphrase || null,
        })
      : (await getMockBackend()).exportBackup(path, mode, passphrase || null),

  inspectBackup: async (
    path: string,
    passphrase?: string | null
  ): Promise<BackupInspectResult> =>
    isTauriRuntime()
      ? invoke<BackupInspectResult>("cmd_inspect_backup", {
          path,
          passphrase: passphrase || null,
        })
      : (await getMockBackend()).inspectBackup(path, passphrase || null),

  importBackup: async (
    path: string,
    conflictMode: BackupConflictMode,
    passphrase?: string | null
  ): Promise<BackupImportResult> =>
    isTauriRuntime()
      ? invoke<BackupImportResult>("cmd_import_backup", {
          path,
          conflictMode,
          passphrase: passphrase || null,
        })
      : (await getMockBackend()).importBackup(path, conflictMode, passphrase || null),

  refreshTray: async (): Promise<void> => {
    if (!isTauriRuntime()) return;
    await invoke<void>("cmd_refresh_tray");
  },

  getProfileMeta: async (engine: string, name: string): Promise<ProfileMeta> =>
    isTauriRuntime()
      ? invoke<ProfileMeta>("cmd_get_profile_meta", { engine, name })
      : (await getMockBackend()).getProfileMeta(engine, name),

  setProfileMeta: async (
    engine: string,
    name: string,
    note: string,
    extraEnv: Record<string, string>
  ): Promise<ProfileSummary> =>
    isTauriRuntime()
      ? invoke<ProfileSummary>("cmd_set_profile_meta", { engine, name, note, extraEnv })
      : (await getMockBackend()).setProfileMeta(engine, name, note, extraEnv),

  getProfileAssets: async (engine: string, name: string): Promise<ProfileAssetsStatus> =>
    isTauriRuntime()
      ? invoke<ProfileAssetsStatus>("cmd_get_profile_assets", { engine, name })
      : (await getMockBackend()).getProfileAssets(engine, name),

  setInstructionShared: async (
    engine: string,
    name: string,
    shared: boolean
  ): Promise<ProfileAssetsStatus> =>
    isTauriRuntime()
      ? invoke<ProfileAssetsStatus>("cmd_set_instruction_shared", { engine, name, shared })
      : (await getMockBackend()).setInstructionShared(engine, name, shared),

  syncMcpServers: async (
    engine: string,
    name: string,
    sourceKind: "default" | "profile",
    sourceProfile?: string | null,
    serverNames?: string[] | null
  ): Promise<McpSyncResult> =>
    isTauriRuntime()
      ? invoke<McpSyncResult>("cmd_sync_mcp_servers", {
          engine,
          name,
          sourceKind,
          sourceProfile: sourceProfile ?? null,
          serverNames: serverNames ?? null,
        })
      : (await getMockBackend()).syncMcpServers(
          engine,
          name,
          sourceKind,
          sourceProfile ?? null,
          serverNames ?? null
        ),

  toggleMcpServer: async (
    engine: string,
    name: string,
    serverName: string,
    enabled: boolean
  ): Promise<ProfileAssetsStatus> =>
    isTauriRuntime()
      ? invoke<ProfileAssetsStatus>("cmd_toggle_mcp_server", {
          engine,
          name,
          serverName,
          enabled,
        })
      : (await getMockBackend()).toggleMcpServer(engine, name, serverName, enabled),

  removeMcpServer: async (
    engine: string,
    name: string,
    serverName: string
  ): Promise<ProfileAssetsStatus> =>
    isTauriRuntime()
      ? invoke<ProfileAssetsStatus>("cmd_remove_mcp_server", { engine, name, serverName })
      : (await getMockBackend()).removeMcpServer(engine, name, serverName),

  cliInstallInfo: async (): Promise<CliInstallInfo> =>
    isTauriRuntime()
      ? invoke<CliInstallInfo>("cmd_cli_install_info", {})
      : (await getMockBackend()).cliInstallInfo(),

  appAbout: async (): Promise<AppAbout> =>
    isTauriRuntime()
      ? invoke<AppAbout>("cmd_app_about")
      : (await getMockBackend()).appAbout(),
};

export { formatBytes } from "./format";
