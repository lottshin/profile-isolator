export type PlatformOs = "windows" | "macos" | "linux";
export type LinkKind = "junction" | "symlink";
export type SessionPolicy = "isolated" | "project-view" | "shared";
export type SessionMode = SessionPolicy;
export type ThemeMode = "light" | "dark";
export type ResolvedTheme = "light" | "dark";
export type Locale = "en" | "zh";
export type AppView = "launchpad" | "storage" | "diagnostics" | "settings";
export type EngineId = "codex" | "claude" | "gemini" | "opencode" | "qwen";
export const ENGINE_ORDER: readonly EngineId[] = [
  "codex",
  "claude",
  "gemini",
  "opencode",
  "qwen",
] as const;
export type InspectorMode = "visual" | "raw";
export type InspectorFocusField = "rename" | "credentials";
export type EngineKey = EngineId | string;

export interface ProfileTarget {
  engineKey: string;
  name: string;
}

export interface EngineInfo {
  key: string;
  label: string;
  homeEnv: string;
  profilesRootEnv: string;
  sharedHomeEnv: string;
  profilesDirName: string;
  defaultHomeName: string;
  primaryFile: string;
  secondaryFile: string;
  primaryLabel: string;
  secondaryLabel: string;
  commandNames: string[];
  sessionDirs: string[];
  sessionFiles: string[];
  resumeCmd: string;
  resumeAllCmd: string;
  extraEnvVars?: string[];
  supportsProjectView?: boolean;
  supportsSandboxRelocate?: boolean;
}

export interface ProfileSummary {
  name: string;
  path: string;
  model: string;
  provider: string;
  providerName: string;
  baseUrl: string;
  hasConfig: boolean;
  hasAuth: boolean;
  hasCatalog: boolean;
  isActive: boolean;
  sessionsShared: boolean;
  sessionsShareTarget: string;
  sessionMode?: SessionMode;
  projectViewCwd?: string | null;
  note?: string;
  extraEnvCount?: number;
}

export interface PlatformInfo {
  os: PlatformOs;
  osLabel: string;
  arch: string;
  pathSep: "\\" | "/";
  homeDir: string;
  customTitlebar: boolean;
  linkKind: LinkKind;
  modifierKey: "⌘" | "Ctrl";
  fileManagerLabel: string;
}

export interface CliStatus {
  engine: string;
  command: string;
  available: boolean;
  resolvedPath: string | null;
  version: string | null;
}

export interface TerminalInfo {
  id: string;
  label: string;
  available: boolean;
  path: string | null;
  isDefault: boolean;
}

export interface GlobalSettings {
  profilesBase: string | null;
  terminal: string | null;
  customTerminalCmd: string | null;
  scrubConflictingEnv: boolean;
  closeToTray?: boolean;
}

export interface ConflictingEnvVar {
  engine: string;
  name: string;
}

export interface IsolationFinding {
  severity: "warn" | "info";
  category: string;
  engine: string;
  title: string;
  detail: string;
}

export interface IsolationAudit {
  scrubEnabled: boolean;
  conflictingEnvVars: ConflictingEnvVar[];
  findings: IsolationFinding[];
}

export interface IsolatorSettings {
  profilesRoot?: string | null;
  sandboxCacheRoot?: string | null;
}

export interface FileValidation {
  valid: boolean;
  format: "toml" | "json" | "env";
  error: string | null;
  line: number | null;
  column: number | null;
}

export interface CacheEntry {
  name: string;
  path: string;
  bytes: number;
  isJunction: boolean;
  linkKind?: LinkKind | null;
  target?: string | null;
}

export interface ProfileCacheInfo {
  profile: string;
  profilePath: string;
  localBytes: number;
  entries: CacheEntry[];
}

export interface CacheReport {
  engine: string;
  profilesRoot: string;
  sandboxCacheRoot?: string | null;
  totalLocalBytes: number;
  profiles: ProfileCacheInfo[];
}

export interface AppAbout {
  name: string;
  version: string;
  description: string;
  repo: string;
  releases: string;
  license: string;
  platform: string;
  arch?: string;
  osLabel?: string;
}

export interface LaunchResult {
  ok: boolean;
  engine: string;
  profile: string;
  workDir: string;
  runCli: boolean;
  sessionMode: string;
  sessionCount?: number | null;
  sessionCached?: boolean;
  warnings?: string[];
  terminalUsed?: string;
}

export interface ToastMessage {
  id: number;
  kind: "ok" | "error" | "info" | "warn";
  text: string;
}

export interface ConfirmOptions {
  title: string;
  message: string;
  detail?: string;
  confirmLabel?: string;
  cancelLabel?: string;
  danger?: boolean;
}

export interface TestConnectionParams {
  engine: string;
  baseUrl?: string | null;
  apiKey?: string | null;
  model?: string | null;
  profileName?: string | null;
  authHeader?: "bearer" | "x-api-key" | null;
  proxyEnv?: Record<string, string> | null;
}

export interface ConnectionTestResult {
  ok: boolean;
  statusCode: number | null;
  latencyMs: number;
  endpoint: string;
  message: string;
  modelCount: number | null;
  modelFound: boolean | null;
  models?: string[];
}

export interface UpdateInfo {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  releaseUrl: string;
  publishedAt: string | null;
  upgradeCommand: string | null;
}

export type BackupMode = "redacted" | "encrypted";
export type BackupConflictMode = "skip" | "overwrite";

export interface BackupConflict {
  engine: string;
  name: string;
}

export interface BackupExportResult {
  path: string;
  mode: BackupMode;
  profileCount: number;
  engineCounts: Record<string, number>;
  bytes: number;
}

export interface BackupInspectResult {
  path: string;
  mode: BackupMode;
  needsPassphrase: boolean;
  exportedAt: string | null;
  appVersion: string | null;
  profileCount: number;
  engineCounts: Record<string, number>;
  conflicts: BackupConflict[];
}

export interface BackupImportResult {
  imported: number;
  overwritten: number;
  skipped: number;
  engineCounts: Record<string, number>;
}

export interface ProfileMeta {
  note: string;
  extraEnv: Record<string, string>;
}

export interface InstructionStatus {
  fileName: string;
  profilePath: string;
  defaultPath: string;
  mode: "shared" | "isolated" | "missing";
  linkKind: "symlink" | "hardlink" | null;
  profileExists: boolean;
  defaultExists: boolean;
}

export interface McpServerEntry {
  name: string;
  transport: string;
  detail: string;
  enabled: boolean;
}

export interface McpSourceInfo {
  kind: "default" | "profile";
  profile: string | null;
  label: string;
  servers: McpServerEntry[];
}

export interface ProfileAssetsStatus {
  engine: string;
  profile: string;
  instruction: InstructionStatus;
  mcpConfigFile: string;
  mcpSectionKey: string;
  supportsMcpToggle: boolean;
  mcpServers: McpServerEntry[];
  mcpParseError: string | null;
  mcpSources: McpSourceInfo[];
}

export interface McpSyncResult {
  added: number;
  updated: number;
  total: number;
  status: ProfileAssetsStatus;
}

export interface CliInstallInfo {
  binaryName: string;
  bundledPath: string | null;
  onPath: boolean;
  pathLocation: string | null;
  installHint: string;
}

export interface BatchTestEntry {
  status: "queued" | "running" | "done";
  result?: ConnectionTestResult;
  error?: string;
}
