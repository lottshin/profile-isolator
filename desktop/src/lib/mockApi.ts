import type {
  AppAbout,
  BackupConflict,
  BackupConflictMode,
  BackupExportResult,
  BackupImportResult,
  BackupInspectResult,
  BackupMode,
  CacheReport,
  CliStatus,
  ConnectionTestResult,
  EngineInfo,
  FileValidation,
  GlobalSettings,
  IsolationAudit,
  IsolationFinding,
  IsolatorSettings,
  LaunchResult,
  PlatformInfo,
  PlatformOs,
  ProfileCacheInfo,
  ProfileSummary,
  SessionMode,
  SessionPolicy,
  TerminalInfo,
  UpdateInfo,
} from "../types/api";
import {
  isMaskedSecretString,
  MASK_PLACEHOLDER,
  maskSecretTextLocal,
  mergeRedactedSecretsLocal,
  parseClaudeConfig,
  parseCodexAuth,
  parseCodexConfig,
  parseGeminiConfig,
  parseOpenCodeConfig,
  parseQwenConfig,
  safeParseJsonObject,
  stripMaskedSecretsLocal,
  validateFileLocal,
} from "./configParser";
import { extractHost, validateProfileName } from "./format";
import { joinOsPath } from "./platform";

interface MockProfileRecord {
  name: string;
  config: string;
  auth: string;
  isActive: boolean;
  sessionMode: SessionMode;
  projectViewCwd: string | null;
  sandboxBytes: number;
  tmpBytes: number;
}

const OS_PRESETS: Record<PlatformOs, PlatformInfo> = {
  macos: {
    os: "macos",
    osLabel: "macOS 15.4",
    arch: "aarch64",
    pathSep: "/",
    homeDir: "/Users/alex",
    customTitlebar: false,
    linkKind: "symlink",
    modifierKey: "⌘",
    fileManagerLabel: "Finder",
  },
  windows: {
    os: "windows",
    osLabel: "Windows 11",
    arch: "x86_64",
    pathSep: "\\",
    homeDir: "C:\\Users\\alex",
    customTitlebar: true,
    linkKind: "junction",
    modifierKey: "Ctrl",
    fileManagerLabel: "Explorer",
  },
  linux: {
    os: "linux",
    osLabel: "Ubuntu 24.04",
    arch: "x86_64",
    pathSep: "/",
    homeDir: "/home/alex",
    customTitlebar: true,
    linkKind: "symlink",
    modifierKey: "Ctrl",
    fileManagerLabel: "Files",
  },
};

const ENGINES: EngineInfo[] = [
  {
    key: "codex",
    label: "Codex",
    homeEnv: "CODEX_HOME",
    profilesRootEnv: "CODEX_PROFILES_ROOT",
    sharedHomeEnv: "CODEX_SHARED_HOME",
    profilesDirName: "CodexProfiles",
    defaultHomeName: ".codex",
    primaryFile: "config.toml",
    secondaryFile: "auth.json",
    primaryLabel: "config.toml",
    secondaryLabel: "auth.json",
    commandNames: ["codex"],
    sessionDirs: ["sessions", "archived_sessions"],
    sessionFiles: ["session_index.jsonl", "history.jsonl"],
    resumeCmd: "codex resume",
    resumeAllCmd: "codex resume --all",
    supportsProjectView: true,
    supportsSandboxRelocate: true,
  },
  {
    key: "claude",
    label: "Claude Code",
    homeEnv: "CLAUDE_CONFIG_DIR",
    profilesRootEnv: "CLAUDE_PROFILES_ROOT",
    sharedHomeEnv: "CLAUDE_SHARED_HOME",
    profilesDirName: "ClaudeProfiles",
    defaultHomeName: ".claude",
    primaryFile: "settings.json",
    secondaryFile: ".credentials.json",
    primaryLabel: "settings.json",
    secondaryLabel: ".credentials.json",
    commandNames: ["claude"],
    sessionDirs: ["projects", "todos"],
    sessionFiles: [],
    resumeCmd: "claude --resume",
    resumeAllCmd: "claude --continue",
    supportsProjectView: false,
    supportsSandboxRelocate: false,
  },
  {
    key: "gemini",
    label: "Gemini CLI",
    homeEnv: "GEMINI_CLI_HOME",
    profilesRootEnv: "GEMINI_PROFILES_ROOT",
    sharedHomeEnv: "GEMINI_SHARED_HOME",
    profilesDirName: "GeminiProfiles",
    defaultHomeName: ".gemini",
    primaryFile: ".gemini/settings.json",
    secondaryFile: ".gemini/.env",
    primaryLabel: ".gemini/settings.json",
    secondaryLabel: ".gemini/.env",
    commandNames: ["gemini"],
    sessionDirs: [".gemini/tmp"],
    sessionFiles: [],
    resumeCmd: "gemini --resume",
    resumeAllCmd: "gemini --resume latest",
    supportsProjectView: false,
    supportsSandboxRelocate: false,
  },
  {
    key: "opencode",
    label: "OpenCode",
    homeEnv: "OPENCODE_CONFIG_DIR",
    profilesRootEnv: "OPENCODE_PROFILES_ROOT",
    sharedHomeEnv: "OPENCODE_SHARED_HOME",
    profilesDirName: "OpenCodeProfiles",
    defaultHomeName: ".config/opencode",
    primaryFile: "opencode.json",
    secondaryFile: "data/opencode/auth.json",
    primaryLabel: "opencode.json",
    secondaryLabel: "data/opencode/auth.json",
    commandNames: ["opencode"],
    sessionDirs: [],
    sessionFiles: [],
    resumeCmd: "opencode --continue",
    resumeAllCmd: "opencode session list",
    extraEnvVars: ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"],
    supportsProjectView: false,
    supportsSandboxRelocate: false,
  },
  {
    key: "qwen",
    label: "Qwen Code",
    homeEnv: "QWEN_HOME",
    profilesRootEnv: "QWEN_PROFILES_ROOT",
    sharedHomeEnv: "QWEN_SHARED_HOME",
    profilesDirName: "QwenProfiles",
    defaultHomeName: ".qwen",
    primaryFile: "settings.json",
    secondaryFile: ".env",
    primaryLabel: "settings.json",
    secondaryLabel: ".env",
    commandNames: ["qwen"],
    sessionDirs: ["tmp"],
    sessionFiles: [],
    resumeCmd: "qwen --resume",
    resumeAllCmd: "qwen --continue",
    supportsProjectView: false,
    supportsSandboxRelocate: false,
  },
];

function initialMockOs(): PlatformOs {
  try {
    const saved = localStorage.getItem("pi-mock-os");
    if (saved === "windows" || saved === "macos" || saved === "linux") return saved;
  } catch {
    /* ignore */
  }
  return "macos";
}

function defaultProjectCwd(os: PlatformOs): string {
  if (os === "windows") return "D:\\Projects\\profile-isolator";
  if (os === "macos") return "/Users/alex/Projects/profile-isolator";
  return "/home/alex/projects/profile-isolator";
}

let currentOs: PlatformOs = initialMockOs();
let globalSettings: GlobalSettings = {
  profilesBase: null,
  terminal: "auto",
  customTerminalCmd: null,
  scrubConflictingEnv: true,
  closeToTray: false,
};

interface MockBackupProfileSnapshot {
  name: string;
  config: string;
  auth: string;
  sessionMode: SessionMode;
}

interface MockBackupArchive {
  mode: BackupMode;
  passphrase: string | null;
  exportedAt: string;
  appVersion: string;
  profileCount: number;
  profilesByEngine: Record<string, MockBackupProfileSnapshot[]>;
}

const mockBackups = new Map<string, MockBackupArchive>();
let lastMockBackupPath: string | null = null;

const MOCK_KNOWN_MODELS = new Set([
  "gpt-5.4",
  "gpt-5.4-mini",
  "openai/gpt-5.4-mini",
  "o3",
  "deepseek-reasoner",
  "deepseek-chat",
  "claude-sonnet-4-5",
  "claude-opus-4-1",
  "claude-haiku-3-5",
  "anthropic/claude-sonnet-4-5",
  "anthropic/claude-sonnet-4.5",
  "anthropic/claude-opus-4.1",
  "openrouter/anthropic/claude-sonnet-4.5",
  "gemini-2.5-pro",
  "gemini-2.5-flash",
  "qwen3-coder-plus",
  "qwen3-coder-flash",
]);

function isMaskedKeyValue(value: string): boolean {
  const trimmed = value.trim();
  if (!trimmed) return false;
  if (trimmed.includes(MASK_PLACEHOLDER)) return true;
  if (trimmed.endsWith("...") && trimmed.length <= 12) return true;
  return false;
}

function extractSavedCredentials(
  engineKey: string,
  rec: MockProfileRecord
): { baseUrl: string; apiKey: string } {
  if (engineKey === "codex") {
    return {
      baseUrl: parseCodexConfig(rec.config).baseUrl,
      apiKey: parseCodexAuth(rec.auth).apiKey,
    };
  }
  if (engineKey === "claude") {
    const parsed = parseClaudeConfig(rec.config);
    if (parsed.authToken) return { baseUrl: parsed.baseUrl, apiKey: parsed.authToken };
    const raw = safeParseJsonObject(rec.config);
    const env =
      raw.env && typeof raw.env === "object" && !Array.isArray(raw.env)
        ? (raw.env as Record<string, unknown>)
        : {};
    return {
      baseUrl: parsed.baseUrl,
      apiKey: typeof env.ANTHROPIC_API_KEY === "string" ? env.ANTHROPIC_API_KEY : "",
    };
  }
  if (engineKey === "gemini") {
    const parsed = parseGeminiConfig(rec.config, rec.auth);
    return { baseUrl: parsed.baseUrl, apiKey: parsed.apiKey };
  }
  if (engineKey === "opencode") {
    const parsed = parseOpenCodeConfig(rec.config, rec.auth);
    return { baseUrl: parsed.baseUrl, apiKey: parsed.apiKey };
  }
  if (engineKey === "qwen") {
    const parsed = parseQwenConfig(rec.config, rec.auth);
    return { baseUrl: parsed.baseUrl, apiKey: parsed.apiKey };
  }
  return { baseUrl: "", apiKey: "" };
}

function normalizeMockProbeEndpoint(engine: string, rawBaseUrl: string): string {
  const defaults: Record<string, string> = {
    codex: "https://api.openai.com/v1",
    qwen: "https://dashscope.aliyuncs.com/compatible-mode/v1",
    opencode: "https://api.openai.com/v1",
    claude: "https://api.anthropic.com",
    gemini: "https://generativelanguage.googleapis.com",
  };
  const chosen = (rawBaseUrl.trim() || defaults[engine] || "https://api.openai.com/v1")
    .split(/[?#]/)[0]
    .replace(/\/+$/, "");

  const lower = chosen.toLowerCase();
  if (engine === "claude" || (engine === "opencode" && lower.includes("anthropic"))) {
    const stripped = chosen
      .replace(/\/v1\/messages$/i, "")
      .replace(/\/messages$/i, "")
      .replace(/\/v1\/models$/i, "")
      .replace(/\/v1$/i, "");
    return `${stripped}/v1/models`;
  }
  if (
    engine === "gemini" ||
    (engine === "opencode" &&
      lower.includes("generativelanguage.googleapis.com") &&
      !lower.includes("/openai"))
  ) {
    const stripped = chosen
      .replace(/\/v1beta\/models$/i, "")
      .replace(/\/v1beta$/i, "")
      .replace(/\/v1\/models$/i, "")
      .replace(/\/v1$/i, "");
    return `${stripped}/v1beta/models`;
  }
  const stripped = chosen
    .replace(/\/chat\/completions$/i, "")
    .replace(/\/completions$/i, "")
    .replace(/\/responses$/i, "")
    .replace(/\/models$/i, "");
  return `${stripped}/models`;
}

const engineSettings: Record<string, IsolatorSettings> = {
  codex: { profilesRoot: null, sandboxCacheRoot: null },
  claude: { profilesRoot: null, sandboxCacheRoot: null },
  gemini: { profilesRoot: null, sandboxCacheRoot: null },
  opencode: { profilesRoot: null, sandboxCacheRoot: null },
  qwen: { profilesRoot: null, sandboxCacheRoot: null },
};

const store: Record<string, MockProfileRecord[]> = {
  codex: [
    {
      name: "OpenAI Primary",
      isActive: true,
      sessionMode: "project-view",
      projectViewCwd: defaultProjectCwd(currentOs),
      sandboxBytes: 318 * 1024 * 1024,
      tmpBytes: 14 * 1024 * 1024,
      config: [
        'cli_auth_credentials_store = "file"',
        'model_provider = "openai"',
        'model = "gpt-5.4"',
        'model_reasoning_effort = "high"',
        "",
        "[model_providers.openai]",
        'name = "OpenAI"',
        'wire_api = "responses"',
        'base_url = "https://api.openai.com/v1"',
        "",
      ].join("\n"),
      auth:
        JSON.stringify(
          {
            OPENAI_API_KEY: "sk-proj-demo9a8b7c6d5e4f3a2b1c0d9e8f7a6b",
          },
          null,
          2
        ) + "\n",
    },
    {
      name: "OpenRouter Fast",
      isActive: false,
      sessionMode: "shared",
      projectViewCwd: null,
      sandboxBytes: 142 * 1024 * 1024,
      tmpBytes: 6 * 1024 * 1024,
      config: [
        'cli_auth_credentials_store = "file"',
        'model_provider = "openrouter"',
        'model = "openai/gpt-5.4-mini"',
        'model_reasoning_effort = "medium"',
        "",
        "[model_providers.openrouter]",
        'name = "OpenRouter"',
        'wire_api = "responses"',
        'base_url = "https://openrouter.ai/api/v1"',
        "",
      ].join("\n"),
      auth:
        JSON.stringify(
          {
            OPENAI_API_KEY: "sk-or-v1-demo77889900aabbccddeeff112233",
          },
          null,
          2
        ) + "\n",
    },
    {
      name: "DeepSeek Reasoner",
      isActive: false,
      sessionMode: "isolated",
      projectViewCwd: null,
      sandboxBytes: 86 * 1024 * 1024,
      tmpBytes: 4 * 1024 * 1024,
      config: [
        'cli_auth_credentials_store = "file"',
        'model_provider = "deepseek"',
        'model = "deepseek-reasoner"',
        'model_reasoning_effort = "high"',
        "",
        "[model_providers.deepseek]",
        'name = "DeepSeek"',
        'wire_api = "chat"',
        'base_url = "https://api.deepseek.com/v1"',
        "",
      ].join("\n"),
      auth:
        JSON.stringify(
          {
            OPENAI_API_KEY: "sk-ds-codex-demo2233445566778899aabbcc",
          },
          null,
          2
        ) + "\n",
    },
  ],
  claude: [
    {
      name: "Anthropic Direct",
      isActive: true,
      sessionMode: "shared",
      projectViewCwd: null,
      sandboxBytes: 0,
      tmpBytes: 28 * 1024 * 1024,
      config:
        JSON.stringify(
          {
            env: {
              ANTHROPIC_BASE_URL: "https://api.anthropic.com",
              ANTHROPIC_AUTH_TOKEN: "sk-ant-api03-demo11223344556677889900",
              ANTHROPIC_MODEL: "claude-sonnet-4-5",
              ANTHROPIC_DEFAULT_OPUS_MODEL: "claude-opus-4-1",
              ANTHROPIC_DEFAULT_SONNET_MODEL: "claude-sonnet-4-5",
              ANTHROPIC_DEFAULT_HAIKU_MODEL: "claude-haiku-3-5",
            },
            permissions: {
              allow: ["Bash(git status)", "Bash(npm test)"],
            },
          },
          null,
          2
        ) + "\n",
      auth:
        JSON.stringify(
          {
            mcpOAuth: {
              github: {
                serverUrl: "https://api.githubcopilot.com/mcp",
                accessToken: "gho_demoToken9876543210abcdef",
                expiresAt: "2026-12-31T00:00:00Z",
              },
            },
          },
          null,
          2
        ) + "\n",
    },
    {
      name: "OpenRouter Bridge",
      isActive: false,
      sessionMode: "shared",
      projectViewCwd: null,
      sandboxBytes: 0,
      tmpBytes: 15 * 1024 * 1024,
      config:
        JSON.stringify(
          {
            env: {
              ANTHROPIC_BASE_URL: "https://openrouter.ai/api",
              ANTHROPIC_AUTH_TOKEN: "sk-or-v1-claude-demo44556677889900aa",
              ANTHROPIC_MODEL: "anthropic/claude-sonnet-4.5",
              ANTHROPIC_DEFAULT_OPUS_MODEL: "anthropic/claude-opus-4.1",
            },
          },
          null,
          2
        ) + "\n",
      auth: "{}\n",
    },
    {
      name: "DeepSeek Bridge",
      isActive: false,
      sessionMode: "isolated",
      projectViewCwd: null,
      sandboxBytes: 0,
      tmpBytes: 10 * 1024 * 1024,
      config:
        JSON.stringify(
          {
            env: {
              ANTHROPIC_BASE_URL: "https://api.deepseek.com/anthropic",
              ANTHROPIC_AUTH_TOKEN: "sk-ds-demo00112233445566778899",
              ANTHROPIC_MODEL: "deepseek-chat",
              ANTHROPIC_DEFAULT_OPUS_MODEL: "deepseek-reasoner",
            },
          },
          null,
          2
        ) + "\n",
      auth: "{}\n",
    },
  ],
  gemini: [
    {
      name: "Google AI Studio",
      isActive: true,
      sessionMode: "shared",
      projectViewCwd: null,
      sandboxBytes: 0,
      tmpBytes: 8 * 1024 * 1024,
      config:
        JSON.stringify(
          {
            model: {
              name: "gemini-2.5-pro",
            },
          },
          null,
          2
        ) + "\n",
      auth: [
        "GEMINI_API_KEY=AIzaSyDemo8899aabbccddeeff112233445566",
        "# GOOGLE_GEMINI_BASE_URL=",
        "",
      ].join("\n"),
    },
    {
      name: "Gemini Flash Fast",
      isActive: false,
      sessionMode: "isolated",
      projectViewCwd: null,
      sandboxBytes: 0,
      tmpBytes: 5 * 1024 * 1024,
      config:
        JSON.stringify(
          {
            model: {
              name: "gemini-2.5-flash",
            },
          },
          null,
          2
        ) + "\n",
      auth: [
        "GEMINI_API_KEY=AIzaSyFlashDemo11223344556677889900aabb",
        "# GOOGLE_GEMINI_BASE_URL=",
        "",
      ].join("\n"),
    },
  ],
  opencode: [
    {
      name: "OpenCode Zen",
      isActive: true,
      sessionMode: "isolated",
      projectViewCwd: null,
      sandboxBytes: 0,
      tmpBytes: 11 * 1024 * 1024,
      config:
        JSON.stringify(
          {
            $schema: "https://opencode.ai/config.json",
            model: "anthropic/claude-sonnet-4-5",
            provider: {
              anthropic: {
                options: {
                  baseURL: "https://api.anthropic.com",
                },
              },
            },
          },
          null,
          2
        ) + "\n",
      auth:
        JSON.stringify(
          {
            anthropic: {
              type: "api",
              key: "sk-ant-oc-demo554433221100aabbccddeeff",
            },
          },
          null,
          2
        ) + "\n",
    },
    {
      name: "OpenRouter Multi",
      isActive: false,
      sessionMode: "isolated",
      projectViewCwd: null,
      sandboxBytes: 0,
      tmpBytes: 7 * 1024 * 1024,
      config:
        JSON.stringify(
          {
            $schema: "https://opencode.ai/config.json",
            model: "openrouter/anthropic/claude-sonnet-4.5",
            provider: {
              openrouter: {
                options: {
                  baseURL: "https://openrouter.ai/api/v1",
                },
              },
            },
          },
          null,
          2
        ) + "\n",
      auth:
        JSON.stringify(
          {
            openrouter: {
              type: "api",
              key: "sk-or-v1-oc-demo6677889900aabbccddeeff",
            },
          },
          null,
          2
        ) + "\n",
    },
  ],
  qwen: [
    {
      name: "DashScope Coder",
      isActive: true,
      sessionMode: "shared",
      projectViewCwd: null,
      sandboxBytes: 0,
      tmpBytes: 9 * 1024 * 1024,
      config:
        JSON.stringify(
          {
            model: {
              name: "qwen3-coder-plus",
            },
          },
          null,
          2
        ) + "\n",
      auth: [
        "DASHSCOPE_API_KEY=sk-dash-demo11223344556677889900aabb",
        "OPENAI_BASE_URL=https://dashscope.aliyuncs.com/compatible-mode/v1",
        "",
      ].join("\n"),
    },
  ],
};

function getPlatform(): PlatformInfo {
  return { ...OS_PRESETS[currentOs] };
}

function getEngineInfo(key: string): EngineInfo {
  const found = ENGINES.find((e) => e.key === key);
  if (!found) throw new Error(`Unknown engine: ${key}`);
  return found;
}

function computeRoot(engineKey: string): string {
  const info = getEngineInfo(engineKey);
  const p = getPlatform();
  if (globalSettings.profilesBase) {
    return joinOsPath(globalSettings.profilesBase, info.profilesDirName, p.pathSep);
  }
  const perEngine = engineSettings[engineKey]?.profilesRoot;
  if (perEngine) return perEngine;
  return joinOsPath(p.homeDir, info.profilesDirName, p.pathSep);
}

function computeSharedHome(engineKey: string): string {
  const info = getEngineInfo(engineKey);
  const p = getPlatform();
  return joinOsPath(p.homeDir, info.defaultHomeName, p.pathSep);
}

function toSummary(engineKey: string, rec: MockProfileRecord): ProfileSummary {
  const p = getPlatform();
  const root = computeRoot(engineKey);
  const sharedHome = computeSharedHome(engineKey);
  const fullPath = joinOsPath(root, rec.name, p.pathSep);

  let model = "";
  let provider = "";
  let providerName = "";
  let baseUrl = "";
  let hasCatalog = false;
  let hasAuth = false;

  const hasRealKey = (k: string) => {
    const t = k.trim();
    return Boolean(t) && t !== "sk-REPLACE_ME" && !isMaskedSecretString(t);
  };

  if (engineKey === "codex") {
    const parsed = parseCodexConfig(rec.config);
    const auth = parseCodexAuth(rec.auth);
    model = parsed.model;
    provider = parsed.modelProvider;
    providerName = parsed.providerName;
    baseUrl = parsed.baseUrl;
    hasCatalog = rec.config.includes("model_catalog_json");
    hasAuth = hasRealKey(auth.apiKey);
  } else if (engineKey === "claude") {
    const parsed = parseClaudeConfig(rec.config);
    const rawCfg = safeParseJsonObject(rec.config);
    const envObj =
      rawCfg.env && typeof rawCfg.env === "object" && !Array.isArray(rawCfg.env)
        ? (rawCfg.env as Record<string, unknown>)
        : {};
    const legacyKey = typeof envObj.ANTHROPIC_API_KEY === "string" ? envObj.ANTHROPIC_API_KEY : "";
    model = parsed.model || parsed.opusModel || parsed.sonnetModel || parsed.haikuModel;
    baseUrl = parsed.baseUrl;
    provider = extractHost(baseUrl);
    providerName = provider;
    hasAuth =
      hasRealKey(parsed.authToken) || hasRealKey(legacyKey) || rec.auth.trim().length > 2;
  } else if (engineKey === "gemini") {
    const parsed = parseGeminiConfig(rec.config, rec.auth);
    model = parsed.model;
    baseUrl = parsed.baseUrl;
    provider = extractHost(baseUrl) || "Google Gemini";
    providerName = baseUrl ? extractHost(baseUrl) : "Google Gemini";
    hasAuth = hasRealKey(parsed.apiKey);
  } else if (engineKey === "opencode") {
    const parsed = parseOpenCodeConfig(rec.config, rec.auth);
    model = parsed.model;
    baseUrl = parsed.baseUrl;
    provider = parsed.providerId;
    providerName = parsed.providerId
      ? parsed.providerId.charAt(0).toUpperCase() + parsed.providerId.slice(1)
      : "OpenCode";
    hasAuth = hasRealKey(parsed.apiKey);
  } else if (engineKey === "qwen") {
    const parsed = parseQwenConfig(rec.config, rec.auth);
    model = parsed.model;
    baseUrl = parsed.baseUrl;
    provider = extractHost(baseUrl) || "DashScope / Qwen";
    providerName = baseUrl ? extractHost(baseUrl) : "DashScope / Qwen";
    hasAuth = hasRealKey(parsed.apiKey);
  }

  const shared = rec.sessionMode === "shared" || rec.sessionMode === "project-view";

  return {
    name: rec.name,
    path: fullPath,
    model,
    provider,
    providerName,
    baseUrl,
    hasConfig: rec.config.trim().length > 0,
    hasAuth,
    hasCatalog,
    isActive: rec.isActive,
    sessionsShared: shared,
    sessionsShareTarget: shared ? sharedHome : "",
    sessionMode: rec.sessionMode,
    projectViewCwd: rec.sessionMode === "project-view" ? rec.projectViewCwd : null,
  };
}

function findRecord(engineKey: string, name: string): MockProfileRecord {
  const list = store[engineKey] ?? [];
  const rec = list.find((r) => r.name === name);
  if (!rec) throw new Error(`Profile "${name}" not found`);
  return rec;
}

export function setMockOs(os: PlatformOs): PlatformInfo {
  currentOs = os;
  try {
    localStorage.setItem("pi-mock-os", os);
  } catch {
    /* ignore */
  }
  const availableTerms = mockTerminalsForOs(os);
  if (
    globalSettings.terminal &&
    globalSettings.terminal !== "auto" &&
    globalSettings.terminal !== "custom" &&
    !availableTerms.some((t) => t.id === globalSettings.terminal && t.available)
  ) {
    globalSettings = { ...globalSettings, terminal: "auto" };
  }
  const codexPrimary = store.codex[0];
  if (codexPrimary && codexPrimary.sessionMode === "project-view") {
    codexPrimary.projectViewCwd = defaultProjectCwd(os);
  }
  return getPlatform();
}

export function getMockOs(): PlatformOs {
  return currentOs;
}

export function mockTerminalsForOs(os: PlatformOs): TerminalInfo[] {
  if (os === "windows") {
    return [
      { id: "auto", label: "Auto (Recommended)", available: true, path: null, isDefault: true },
      {
        id: "wt",
        label: "Windows Terminal",
        available: true,
        path: "C:\\Users\\alex\\AppData\\Local\\Microsoft\\WindowsApps\\wt.exe",
        isDefault: true,
      },
      {
        id: "pwsh",
        label: "PowerShell 7",
        available: true,
        path: "C:\\Program Files\\PowerShell\\7\\pwsh.exe",
        isDefault: false,
      },
      {
        id: "powershell",
        label: "Windows PowerShell",
        available: true,
        path: "C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe",
        isDefault: false,
      },
      {
        id: "cmd",
        label: "Command Prompt",
        available: true,
        path: "C:\\Windows\\System32\\cmd.exe",
        isDefault: false,
      },
      { id: "custom", label: "Custom command", available: true, path: null, isDefault: false },
    ];
  }
  if (os === "macos") {
    return [
      { id: "auto", label: "Auto (Recommended)", available: true, path: null, isDefault: true },
      {
        id: "ghostty",
        label: "Ghostty",
        available: true,
        path: "/Applications/Ghostty.app",
        isDefault: true,
      },
      {
        id: "iterm2",
        label: "iTerm2",
        available: true,
        path: "/Applications/iTerm.app",
        isDefault: false,
      },
      {
        id: "terminal",
        label: "Terminal.app",
        available: true,
        path: "/System/Applications/Utilities/Terminal.app",
        isDefault: false,
      },
      {
        id: "kitty",
        label: "Kitty",
        available: true,
        path: "/Applications/kitty.app",
        isDefault: false,
      },
      { id: "warp", label: "Warp", available: false, path: null, isDefault: false },
      { id: "alacritty", label: "Alacritty", available: false, path: null, isDefault: false },
      { id: "custom", label: "Custom command", available: true, path: null, isDefault: false },
    ];
  }
  return [
    { id: "auto", label: "Auto (Recommended)", available: true, path: null, isDefault: true },
    { id: "kitty", label: "Kitty", available: true, path: "/usr/bin/kitty", isDefault: true },
    {
      id: "gnome-terminal",
      label: "GNOME Terminal",
      available: true,
      path: "/usr/bin/gnome-terminal",
      isDefault: false,
    },
    {
      id: "wezterm",
      label: "WezTerm",
      available: true,
      path: "/usr/bin/wezterm",
      isDefault: false,
    },
    { id: "konsole", label: "Konsole", available: false, path: null, isDefault: false },
    { id: "alacritty", label: "Alacritty", available: false, path: null, isDefault: false },
    { id: "xterm", label: "XTerm", available: true, path: "/usr/bin/xterm", isDefault: false },
    { id: "custom", label: "Custom command", available: true, path: null, isDefault: false },
  ];
}

function defaultStubConfig(engine: string, fromCurrent: boolean): string {
  switch (engine) {
    case "codex":
      return fromCurrent
        ? store.codex[0]?.config ?? 'cli_auth_credentials_store = "file"\nmodel = "gpt-5.4"\n'
        : [
            'cli_auth_credentials_store = "file"',
            'model_provider = "custom"',
            'model = "gpt-5.4"',
            "",
            "[model_providers.custom]",
            'name = "Custom Provider"',
            'wire_api = "responses"',
            'base_url = "https://api.example.com/v1"',
            "",
          ].join("\n");
    case "claude":
      return fromCurrent
        ? store.claude[0]?.config ?? '{\n  "env": {}\n}\n'
        : JSON.stringify(
            {
              env: {
                ANTHROPIC_BASE_URL: "https://api.anthropic.com",
                ANTHROPIC_AUTH_TOKEN: "",
                ANTHROPIC_MODEL: "claude-sonnet-4-5",
              },
            },
            null,
            2
          ) + "\n";
    case "gemini":
      return fromCurrent && store.gemini[0]
        ? store.gemini[0].config
        : JSON.stringify({ model: { name: "gemini-2.5-pro" } }, null, 2) + "\n";
    case "opencode":
      return fromCurrent && store.opencode[0]
        ? store.opencode[0].config
        : JSON.stringify(
            {
              $schema: "https://opencode.ai/config.json",
              model: "anthropic/claude-sonnet-4-5",
            },
            null,
            2
          ) + "\n";
    case "qwen":
      return JSON.stringify({ model: { name: "qwen3-coder-plus" } }, null, 2) + "\n";
    default:
      return "{}\n";
  }
}

function defaultStubAuth(engine: string, fromCurrent: boolean): string {
  switch (engine) {
    case "codex":
      return fromCurrent && store.codex[0]
        ? store.codex[0].auth
        : '{\n  "OPENAI_API_KEY": ""\n}\n';
    case "claude":
      return fromCurrent && store.claude[0] ? store.claude[0].auth : "{}\n";
    case "gemini":
      return fromCurrent && store.gemini[0]
        ? store.gemini[0].auth
        : "GEMINI_API_KEY=\n# GOOGLE_GEMINI_BASE_URL=\n";
    case "opencode":
      return fromCurrent && store.opencode[0] ? store.opencode[0].auth : "{}\n";
    case "qwen":
      return "DASHSCOPE_API_KEY=\n# OPENAI_API_KEY=\n# OPENAI_BASE_URL=\n";
    default:
      return "{}\n";
  }
}

export const mockBackend = {
  async platformInfo(): Promise<PlatformInfo> {
    return getPlatform();
  },

  async engines(): Promise<EngineInfo[]> {
    return ENGINES;
  },

  async cliStatus(_refresh?: boolean): Promise<Record<string, CliStatus>> {
    const os = currentOs;
    const binPath = (cmd: string) =>
      os === "windows"
        ? `C:\\Users\\alex\\AppData\\Roaming\\npm\\${cmd}.cmd`
        : os === "macos"
          ? `/opt/homebrew/bin/${cmd}`
          : `/usr/local/bin/${cmd}`;

    return {
      codex: {
        engine: "codex",
        command: "codex",
        available: true,
        resolvedPath: binPath("codex"),
        version: "0.42.0",
      },
      claude: {
        engine: "claude",
        command: "claude",
        available: true,
        resolvedPath:
          os === "linux" ? "/home/alex/.local/bin/claude" : binPath("claude"),
        version: "1.0.35",
      },
      gemini: {
        engine: "gemini",
        command: "gemini",
        available: true,
        resolvedPath: binPath("gemini"),
        version: "0.18.2",
      },
      opencode: {
        engine: "opencode",
        command: "opencode",
        available: true,
        resolvedPath:
          os === "macos"
            ? "/Users/alex/.opencode/bin/opencode"
            : os === "windows"
              ? "C:\\Users\\alex\\.opencode\\bin\\opencode.exe"
              : "/home/alex/.opencode/bin/opencode",
        version: "0.6.4",
      },
      qwen: {
        engine: "qwen",
        command: "qwen",
        available: false,
        resolvedPath: null,
        version: null,
      },
    };
  },

  async listTerminals(): Promise<TerminalInfo[]> {
    return mockTerminalsForOs(currentOs);
  },

  async getGlobalSettings(): Promise<GlobalSettings> {
    return { ...globalSettings };
  },

  async setScrubEnv(enabled: boolean): Promise<GlobalSettings> {
    globalSettings = {
      ...globalSettings,
      scrubConflictingEnv: enabled,
    };
    return { ...globalSettings };
  },

  async setTerminalPreference(
    terminal?: string | null,
    customTerminalCmd?: string | null
  ): Promise<GlobalSettings> {
    globalSettings = {
      ...globalSettings,
      terminal: terminal ?? "auto",
      customTerminalCmd: customTerminalCmd ?? null,
    };
    return { ...globalSettings };
  },

  async listProfiles(engine: string): Promise<ProfileSummary[]> {
    const list = store[engine] ?? [];
    return list.map((rec) => toSummary(engine, rec));
  },

  async ensureRoot(engine: string): Promise<string> {
    return computeRoot(engine);
  },

  async profilesRoot(engine: string): Promise<string> {
    return computeRoot(engine);
  },

  async sharedHome(engine: string): Promise<string> {
    return computeSharedHome(engine);
  },

  async createProfile(
    engine: string,
    name: string,
    fromCurrent: boolean,
    force: boolean
  ): Promise<string> {
    const invalid = validateProfileName(name);
    if (invalid) throw new Error(`Invalid profile name "${name}"`);
    const trimmed = name.trim();
    const list = store[engine] ?? (store[engine] = []);
    const existsIdx = list.findIndex((p) => p.name.toLowerCase() === trimmed.toLowerCase());
    if (existsIdx >= 0 && !force) {
      throw new Error(`Profile "${trimmed}" already exists.`);
    }

    const rec: MockProfileRecord = {
      name: trimmed,
      config: defaultStubConfig(engine, fromCurrent),
      auth: defaultStubAuth(engine, fromCurrent),
      isActive: false,
      sessionMode: "isolated",
      projectViewCwd: null,
      sandboxBytes: 0,
      tmpBytes: 0,
    };

    if (existsIdx >= 0) {
      list[existsIdx] = rec;
    } else {
      list.push(rec);
    }
    return joinOsPath(computeRoot(engine), trimmed, getPlatform().pathSep);
  },

  async deleteProfile(engine: string, name: string): Promise<void> {
    const list = store[engine] ?? [];
    const idx = list.findIndex((p) => p.name === name);
    if (idx < 0) throw new Error(`Profile "${name}" not found`);
    list.splice(idx, 1);
  },

  async copyProfile(engine: string, sourceName: string, newName?: string | null): Promise<string> {
    const list = store[engine] ?? [];
    const idx = list.findIndex((p) => p.name === sourceName);
    if (idx < 0) throw new Error(`Source profile "${sourceName}" not found`);
    const src = list[idx];
    let candidate = newName?.trim() || `${sourceName}-copy`;
    let suffix = 2;
    while (list.some((p) => p.name.toLowerCase() === candidate.toLowerCase())) {
      candidate = `${sourceName}-copy-${suffix}`;
      suffix += 1;
    }
    const clone: MockProfileRecord = {
      ...src,
      name: candidate,
      isActive: false,
      sandboxBytes: Math.round(src.sandboxBytes * 0.25),
      tmpBytes: 0,
    };
    list.splice(idx + 1, 0, clone);
    return candidate;
  },

  async renameProfile(engine: string, oldName: string, newName: string): Promise<string> {
    const invalid = validateProfileName(newName);
    if (invalid) throw new Error(`Invalid profile name "${newName}"`);
    const trimmed = newName.trim();
    const list = store[engine] ?? [];
    const rec = findRecord(engine, oldName);
    if (
      oldName.toLowerCase() !== trimmed.toLowerCase() &&
      list.some((p) => p.name.toLowerCase() === trimmed.toLowerCase())
    ) {
      throw new Error(`Profile "${trimmed}" already exists.`);
    }
    rec.name = trimmed;
    return trimmed;
  },

  async setProfileOrder(engine: string, names: string[]): Promise<void> {
    const list = store[engine] ?? [];
    const byName = new Map(list.map((p) => [p.name, p]));
    const ordered: MockProfileRecord[] = [];
    for (const n of names) {
      const found = byName.get(n);
      if (found) {
        ordered.push(found);
        byName.delete(n);
      }
    }
    for (const leftover of byName.values()) {
      ordered.push(leftover);
    }
    store[engine] = ordered;
  },

  async readFile(engine: string, name: string, which: "config" | "auth"): Promise<string> {
    const rec = findRecord(engine, name);
    return which === "config" ? rec.config : rec.auth;
  },

  async saveFile(
    engine: string,
    name: string,
    which: "config" | "auth",
    content: string
  ): Promise<string> {
    const rec = findRecord(engine, name);
    if (which === "config") rec.config = content;
    else rec.auth = content;
    return joinOsPath(
      joinOsPath(computeRoot(engine), name, getPlatform().pathSep),
      which === "config" ? getEngineInfo(engine).primaryFile : getEngineInfo(engine).secondaryFile,
      getPlatform().pathSep
    );
  },

  async maskSecret(engine: string, text: string): Promise<string> {
    return maskSecretTextLocal(engine, text);
  },

  async validateFile(
    engine: string,
    which: "config" | "auth",
    content: string
  ): Promise<FileValidation> {
    return validateFileLocal(engine, which, content);
  },

  async validateDir(path: string): Promise<boolean> {
    const t = path.trim();
    if (!t) return true;
    return !/[*?"<>|]/.test(t);
  },

  async setSessionPolicy(
    engine: string,
    name: string,
    policy: SessionPolicy
  ): Promise<ProfileSummary> {
    const info = getEngineInfo(engine);
    const rec = findRecord(engine, name);
    if (info.sessionDirs.length === 0) {
      if (policy !== "isolated") {
        throw new Error(`${info.label} sessions are always isolated per profile.`);
      }
      rec.sessionMode = "isolated";
      rec.projectViewCwd = null;
      return toSummary(engine, rec);
    }
    if (policy === "project-view" && !info.supportsProjectView) {
      throw new Error(`${info.label} does not support project-view session filtering.`);
    }
    rec.sessionMode = policy;
    if (policy === "project-view") {
      rec.projectViewCwd = rec.projectViewCwd || defaultProjectCwd(currentOs);
    } else {
      rec.projectViewCwd = null;
    }
    return toSummary(engine, rec);
  },

  async shareSessions(engine: string, name: string): Promise<Record<string, unknown>> {
    const rec = findRecord(engine, name);
    rec.sessionMode = "shared";
    rec.projectViewCwd = null;
    return { profile: name, shared: computeSharedHome(engine), ok: true };
  },

  async shareAll(engine: string): Promise<Record<string, unknown>[]> {
    const list = store[engine] ?? [];
    for (const rec of list) {
      rec.sessionMode = "shared";
      rec.projectViewCwd = null;
    }
    return list.map((rec) => ({ profile: rec.name, shared: computeSharedHome(engine), ok: true }));
  },

  async shareStatus(engine: string, name?: string | null): Promise<string> {
    const shared = computeSharedHome(engine);
    const list = name ? [findRecord(engine, name)] : store[engine] ?? [];
    const lines = [`Shared session home: ${shared}`];
    for (const r of list) {
      lines.push(`  - ${r.name}: ${r.sessionMode}`);
    }
    return lines.join("\n");
  },

  async isolationAudit(
    engine?: string | null,
    workDir?: string | null
  ): Promise<IsolationAudit> {
    const scrubEnabled = globalSettings.scrubConflictingEnv;
    const sampleConflicting = [
      { engine: "codex", name: "OPENAI_API_KEY" },
      { engine: "opencode", name: "OPENAI_API_KEY" },
      { engine: "qwen", name: "OPENAI_API_KEY" },
    ];
    const conflictingEnvVars = engine
      ? sampleConflicting.filter((item) => item.engine === engine)
      : sampleConflicting;

    const findings: IsolationFinding[] = [];

    if (conflictingEnvVars.length > 0) {
      const names = Array.from(new Set(conflictingEnvVars.map((v) => v.name))).join(", ");
      findings.push(
        scrubEnabled
          ? {
              severity: "info",
              category: "env_conflict",
              engine: engine || "all",
              title: "Conflicting host env vars scrubbed on launch",
              detail: `${names} detected in host environment and unset automatically before CLI launch.`,
            }
          : {
              severity: "warn",
              category: "env_conflict",
              engine: engine || "all",
              title: "Conflicting host env vars may override profile credentials",
              detail: `${names} detected in host environment while env scrubbing is disabled.`,
            }
      );
    }

    if (!engine || engine === "codex") {
      for (const rec of store.codex ?? []) {
        const parsed = parseCodexConfig(rec.config);
        if (parsed.authCredentialsStore === "keyring" || parsed.authCredentialsStore === "auto") {
          findings.push({
            severity: "warn",
            category: "keyring",
            engine: "codex",
            title: `Codex profile "${rec.name}" uses ${parsed.authCredentialsStore} auth store`,
            detail:
              'Set cli_auth_credentials_store = "file" so OAuth/login state stays isolated per profile.',
          });
        }
      }
    }

    const trimmedWd = workDir?.trim();
    if (trimmedWd) {
      findings.push({
        severity: "info",
        category: "project_override",
        engine: engine || "all",
        title: "Project directory override check",
        detail: `Workspace ${trimmedWd} may contain project-level .env or CLI settings that override profile defaults.`,
      });
    }

    return {
      scrubEnabled,
      conflictingEnvVars,
      findings,
    };
  },

  async doctor(engine: string, name?: string | null): Promise<string> {
    const p = getPlatform();
    const info = getEngineInfo(engine);
    const cli = (await this.cliStatus())[engine];
    const terms = mockTerminalsForOs(currentOs).filter(
      (t) => t.available && t.id !== "auto" && t.id !== "custom"
    );
    const envDisplay = info.extraEnvVars?.length
      ? `${info.homeEnv}, ${info.extraEnvVars.join(", ")}`
      : info.homeEnv;
    const dbGuardNote =
      engine === "opencode"
        ? "SQLite isolation guard: active (opencode.db isolated via XDG_DATA_HOME)"
        : "SQLite isolation guard: active (state_5.sqlite & *.db never shared)";
    return [
      `Profile Isolator Doctor (${p.osLabel} ${p.arch})`,
      `Engine: ${info.label} (${envDisplay})`,
      `Config / Auth: ${info.primaryFile} · ${info.secondaryFile}`,
      `CLI: ${cli?.command ?? engine} -> ${cli?.resolvedPath ?? "NOT FOUND"} (${cli?.version ?? "unknown"})`,
      `Profiles root: ${computeRoot(engine)}`,
      `Shared session home: ${computeSharedHome(engine)}`,
      `Link mechanism: ${p.linkKind}`,
      `Env scrub on launch: ${globalSettings.scrubConflictingEnv ? "enabled" : "disabled"}`,
      `Terminals detected: ${terms.map((t) => t.label).join(", ")}`,
      name ? `Selected profile: ${name}` : "Selected profile: (none)",
      dbGuardNote,
    ].join("\n");
  },

  async launch(
    engine: string,
    name: string,
    workDir: string | null,
    runCli: boolean,
    _cliArgs: string[],
    terminal?: string | null
  ): Promise<LaunchResult> {
    const rec = findRecord(engine, name);
    const list = store[engine] ?? [];
    for (const item of list) item.isActive = item.name === name;

    const terms = mockTerminalsForOs(currentOs);
    const chosenId =
      terminal && terminal !== "auto" ? terminal : globalSettings.terminal || "auto";
    const resolvedTerm =
      chosenId === "auto"
        ? terms.find((t) => t.isDefault && t.id !== "auto") ?? terms[1]
        : terms.find((t) => t.id === chosenId) ?? terms[1];

    const wd = workDir?.trim() || "";
    let sessionMode: string;
    let sessionCount: number | null = null;
    const warnings: string[] = [];

    if (engine === "opencode" || rec.sessionMode === "isolated") {
      rec.sessionMode = "isolated";
      rec.projectViewCwd = null;
      sessionMode = "isolated";
    } else if (rec.sessionMode === "project-view") {
      if (wd) {
        rec.projectViewCwd = wd;
        sessionMode = "project-view";
        sessionCount = 14;
      } else {
        sessionMode = "full-share-fallback";
        warnings.push("No working directory set; using full shared sessions for this launch.");
      }
    } else {
      rec.projectViewCwd = null;
      sessionMode = "full-share";
    }

    return {
      ok: true,
      engine,
      profile: name,
      workDir: wd || getPlatform().homeDir,
      runCli,
      sessionMode,
      sessionCount,
      sessionCached: sessionMode === "project-view",
      warnings,
      terminalUsed: resolvedTerm?.id ?? "terminal",
    };
  },

  async openPath(_path: string): Promise<void> {
    /* Preview no-op */
  },

  async pickFolder(): Promise<string | null> {
    return defaultProjectCwd(currentOs);
  },

  async cacheReport(engine: string): Promise<CacheReport> {
    const p = getPlatform();
    const root = computeRoot(engine);
    const shared = computeSharedHome(engine);
    const info = getEngineInfo(engine);
    const list = store[engine] ?? [];
    const sessionLeaf = info.sessionDirs[0] ?? "sessions";

    const profiles: ProfileCacheInfo[] = list.map((rec) => {
      const pPath = joinOsPath(root, rec.name, p.pathSep);
      const isShared = rec.sessionMode !== "isolated";
      const entries = [];
      if (rec.sandboxBytes > 0 || engine === "codex") {
        entries.push({
          name: ".sandbox-bin",
          path: joinOsPath(pPath, ".sandbox-bin", p.pathSep),
          bytes: rec.sandboxBytes,
          isJunction: Boolean(engineSettings[engine]?.sandboxCacheRoot),
          linkKind: engineSettings[engine]?.sandboxCacheRoot ? p.linkKind : null,
          target: engineSettings[engine]?.sandboxCacheRoot ?? null,
        });
      }
      entries.push({
        name: engine === "opencode" ? "data/opencode/opencode.db" : ".tmp",
        path: joinOsPath(pPath, ".tmp", p.pathSep),
        bytes: rec.tmpBytes,
        isJunction: false,
        linkKind: null,
        target: null,
      });
      if (info.sessionDirs.length > 0) {
        entries.push({
          name: sessionLeaf,
          path: joinOsPath(pPath, sessionLeaf, p.pathSep),
          bytes: isShared ? 0 : 10 * 1024 * 1024,
          isJunction: isShared,
          linkKind: isShared ? p.linkKind : null,
          target: isShared ? shared : null,
        });
      }
      const localBytes = entries.reduce((sum, e) => sum + (e.isJunction ? 0 : e.bytes), 0);
      return {
        profile: rec.name,
        profilePath: pPath,
        localBytes,
        entries,
      };
    });

    return {
      engine,
      profilesRoot: root,
      sandboxCacheRoot: engineSettings[engine]?.sandboxCacheRoot ?? null,
      totalLocalBytes: profiles.reduce((acc, item) => acc + item.localBytes, 0),
      profiles,
    };
  },

  async cleanProfileCache(
    engine: string,
    name: string,
    _alsoClearRelocated = false
  ): Promise<Record<string, unknown>> {
    const rec = findRecord(engine, name);
    const freed = rec.sandboxBytes + rec.tmpBytes;
    rec.sandboxBytes = 0;
    rec.tmpBytes = 0;
    return { ok: true, profile: name, freedBytes: freed, removed: [], notes: [] };
  },

  async cleanAllCaches(
    engine: string,
    _alsoClearRelocated = false
  ): Promise<Record<string, unknown>> {
    let total = 0;
    for (const rec of store[engine] ?? []) {
      total += rec.sandboxBytes + rec.tmpBytes;
      rec.sandboxBytes = 0;
      rec.tmpBytes = 0;
    }
    return { ok: true, totalFreedBytes: total, results: [] };
  },

  async getSettings(engine: string): Promise<IsolatorSettings> {
    return { ...(engineSettings[engine] ?? {}) };
  },

  async getProfilesBase(): Promise<string | null> {
    return globalSettings.profilesBase;
  },

  async setSandboxCacheRoot(
    engine: string,
    root: string | null,
    _applyToExisting: boolean
  ): Promise<Record<string, unknown>> {
    engineSettings[engine] = { ...(engineSettings[engine] ?? {}), sandboxCacheRoot: root };
    return { ok: true, sandboxCacheRoot: root, applied: [] };
  },

  async setProfilesRoot(
    engine: string,
    newRoot: string,
    _leaveJunctionAtOld: boolean
  ): Promise<Record<string, unknown>> {
    engineSettings[engine] = { ...(engineSettings[engine] ?? {}), profilesRoot: newRoot };
    return { ok: true, profilesRoot: newRoot, moved: [], notes: [] };
  },

  async setProfilesBase(
    base: string,
    _leaveJunctionAtOld: boolean
  ): Promise<Record<string, unknown>> {
    globalSettings = { ...globalSettings, profilesBase: base };
    return {
      ok: true,
      profilesBase: base,
      engines: ENGINES.map((e) => ({ engine: e.key, ok: true })),
    };
  },

  async setCloseToTray(enabled: boolean): Promise<GlobalSettings> {
    globalSettings = {
      ...globalSettings,
      closeToTray: enabled,
    };
    return { ...globalSettings };
  },

  async testConnection(params: {
    engine: string;
    baseUrl?: string | null;
    apiKey?: string | null;
    model?: string | null;
    profileName?: string | null;
    authHeader?: "bearer" | "x-api-key" | null;
  }): Promise<ConnectionTestResult> {
    getEngineInfo(params.engine);
    const saved = params.profileName
      ? (store[params.engine] ?? []).find((r) => r.name === params.profileName) ?? null
      : null;
    const savedCreds = saved ? extractSavedCredentials(params.engine, saved) : { baseUrl: "", apiKey: "" };

    const rawKey = params.apiKey?.trim() ?? "";
    const resolvedKey = rawKey && !isMaskedKeyValue(rawKey) ? rawKey : savedCreds.apiKey.trim();
    const resolvedBase =
      params.baseUrl !== undefined && params.baseUrl !== null
        ? params.baseUrl.trim()
        : savedCreds.baseUrl.trim();
    const endpoint = normalizeMockProbeEndpoint(params.engine, resolvedBase);

    await new Promise((resolve) => setTimeout(resolve, 140));

    if (resolvedBase && !/^https?:\/\//i.test(resolvedBase)) {
      return {
        ok: false,
        statusCode: null,
        latencyMs: 4,
        endpoint,
        message: "Base URL must start with http:// or https://",
        modelCount: null,
        modelFound: null,
      };
    }

    if (!resolvedKey) {
      return {
        ok: false,
        statusCode: null,
        latencyMs: 12,
        endpoint,
        message: "API key is missing",
        modelCount: null,
        modelFound: null,
      };
    }

    if (resolvedKey.toLowerCase().includes("invalid")) {
      return {
        ok: false,
        statusCode: 401,
        latencyMs: 138,
        endpoint,
        message: "Authentication failed (HTTP 401)",
        modelCount: null,
        modelFound: null,
      };
    }

    const trimmedModel = params.model?.trim() ?? "";
    const modelFound = trimmedModel
      ? MOCK_KNOWN_MODELS.has(trimmedModel) ||
        MOCK_KNOWN_MODELS.has(trimmedModel.replace(/^models\//, ""))
      : null;

    return {
      ok: true,
      statusCode: 200,
      latencyMs: 142,
      endpoint,
      message: "HTTP 200 · 24 models",
      modelCount: 24,
      modelFound,
    };
  },

  async checkUpdate(): Promise<UpdateInfo> {
    const upgradeCommand =
      currentOs === "macos"
        ? "brew update && brew upgrade --cask profile-isolator"
        : currentOs === "windows"
          ? "scoop update; scoop update profile-isolator"
          : null;
    return {
      currentVersion: "2.0.2",
      latestVersion: "2.1.0",
      hasUpdate: true,
      releaseUrl: "https://github.com/lottshin/profile-isolator/releases/tag/v2.1.0",
      publishedAt: "2026-12-16T00:00:00Z",
      upgradeCommand,
    };
  },

  async pickBackupSavePath(defaultName: string): Promise<string | null> {
    return `~/Downloads/${defaultName}`;
  },

  async pickBackupOpenPath(): Promise<string | null> {
    return lastMockBackupPath ?? "~/Downloads/profile-isolator-backup.json";
  },

  async exportBackup(
    path: string,
    mode: BackupMode,
    passphrase?: string | null
  ): Promise<BackupExportResult> {
    if (mode !== "redacted" && mode !== "encrypted") {
      throw new Error(`Unsupported backup mode: ${mode}`);
    }
    if (mode === "encrypted" && (!passphrase || Array.from(passphrase.trim()).length < 8)) {
      throw new Error("Passphrase must be at least 8 non-whitespace characters.");
    }

    const profilesByEngine: Record<string, MockBackupProfileSnapshot[]> = {};
    const engineCounts: Record<string, number> = {};
    let profileCount = 0;

    for (const eng of ENGINES) {
      const list = store[eng.key] ?? [];
      if (list.length === 0) continue;
      profilesByEngine[eng.key] = list.map((rec) => ({
        name: rec.name,
        config: mode === "redacted" ? maskSecretTextLocal(eng.key, rec.config) : rec.config,
        auth: mode === "redacted" ? maskSecretTextLocal(eng.key, rec.auth) : rec.auth,
        sessionMode: rec.sessionMode,
      }));
      engineCounts[eng.key] = list.length;
      profileCount += list.length;
    }

    const archive: MockBackupArchive = {
      mode,
      passphrase: mode === "encrypted" ? passphrase ?? null : null,
      exportedAt: new Date().toISOString(),
      appVersion: "2.0.2",
      profileCount,
      profilesByEngine,
    };
    mockBackups.set(path, archive);
    lastMockBackupPath = path;

    const bytes = new TextEncoder().encode(JSON.stringify(profilesByEngine)).byteLength + 256;
    return { path, mode, profileCount, engineCounts, bytes };
  },

  async inspectBackup(path: string, passphrase?: string | null): Promise<BackupInspectResult> {
    const archive = mockBackups.get(path);
    if (!archive) {
      throw new Error("Backup file not found. Export a backup first in preview mode.");
    }
    if (archive.mode === "encrypted") {
      if (!passphrase) {
        return {
          path,
          mode: archive.mode,
          needsPassphrase: true,
          exportedAt: archive.exportedAt,
          appVersion: archive.appVersion,
          profileCount: archive.profileCount,
          engineCounts: {},
          conflicts: [],
        };
      }
      if (passphrase !== archive.passphrase) {
        throw new Error("Incorrect passphrase or corrupted backup file");
      }
    }

    const engineCounts: Record<string, number> = {};
    const conflicts: BackupConflict[] = [];
    for (const [engine, items] of Object.entries(archive.profilesByEngine)) {
      if (items.length === 0) continue;
      engineCounts[engine] = items.length;
      const existingNames = new Set((store[engine] ?? []).map((r) => r.name));
      for (const item of items) {
        if (existingNames.has(item.name)) {
          conflicts.push({ engine, name: item.name });
        }
      }
    }

    return {
      path,
      mode: archive.mode,
      needsPassphrase: false,
      exportedAt: archive.exportedAt,
      appVersion: archive.appVersion,
      profileCount: archive.profileCount,
      engineCounts,
      conflicts,
    };
  },

  async importBackup(
    path: string,
    conflictMode: BackupConflictMode,
    passphrase?: string | null
  ): Promise<BackupImportResult> {
    if (conflictMode !== "skip" && conflictMode !== "overwrite") {
      throw new Error(`Unsupported conflict mode: ${conflictMode}`);
    }
    const archive = mockBackups.get(path);
    if (!archive) {
      throw new Error("Backup file not found. Export a backup first in preview mode.");
    }
    if (archive.mode === "encrypted") {
      if (!passphrase || passphrase !== archive.passphrase) {
        throw new Error("Incorrect passphrase or corrupted backup file");
      }
    }

    // Validate all entries before mutating store
    for (const [engine, items] of Object.entries(archive.profilesByEngine)) {
      getEngineInfo(engine);
      const seenLower = new Set<string>();
      for (const item of items) {
        if (validateProfileName(item.name)) {
          throw new Error(`Invalid profile name "${item.name}"`);
        }
        const lower = item.name.trim().toLowerCase();
        if (seenLower.has(lower)) {
          throw new Error(`Duplicate profile "${item.name}" for engine "${engine}" inside backup.`);
        }
        seenLower.add(lower);
      }
    }

    let imported = 0;
    let overwritten = 0;
    let skipped = 0;
    const engineCounts: Record<string, number> = {};

    for (const [engine, items] of Object.entries(archive.profilesByEngine)) {
      const list = store[engine] ?? (store[engine] = []);
      for (const item of items) {
        const existing = list.find((r) => r.name === item.name);
        if (existing) {
          if (conflictMode === "skip") {
            skipped += 1;
            continue;
          }
          if (archive.mode === "redacted") {
            existing.config = mergeRedactedSecretsLocal(
              engine,
              "config",
              existing.config,
              item.config
            );
            existing.auth = mergeRedactedSecretsLocal(engine, "auth", existing.auth, item.auth);
          } else {
            existing.config = item.config;
            existing.auth = item.auth;
          }
          existing.sessionMode = item.sessionMode;
          overwritten += 1;
          engineCounts[engine] = (engineCounts[engine] ?? 0) + 1;
        } else {
          list.push({
            name: item.name,
            config:
              archive.mode === "redacted"
                ? stripMaskedSecretsLocal(engine, "config", item.config)
                : item.config,
            auth:
              archive.mode === "redacted"
                ? stripMaskedSecretsLocal(engine, "auth", item.auth)
                : item.auth,
            isActive: false,
            sessionMode: item.sessionMode,
            projectViewCwd: null,
            sandboxBytes: 0,
            tmpBytes: 0,
          });
          imported += 1;
          engineCounts[engine] = (engineCounts[engine] ?? 0) + 1;
        }
      }
    }

    return { imported, overwritten, skipped, engineCounts };
  },

  async refreshTray(): Promise<void> {
    /* Preview no-op */
  },

  async appAbout(): Promise<AppAbout> {
    const p = getPlatform();
    return {
      name: "Profile Isolator",
      version: "2.0.2",
      description:
        "Isolated profiles for Codex, Claude Code, Gemini CLI, OpenCode, and Qwen Code.",
      repo: "https://github.com/lottshin/profile-isolator",
      releases: "https://github.com/lottshin/profile-isolator/releases",
      license: "MIT",
      platform: `${p.osLabel} (${p.arch})`,
      arch: p.arch,
      osLabel: p.osLabel,
    };
  },
};
