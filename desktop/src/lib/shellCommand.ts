import type { EngineInfo, PlatformOs } from "../types/api";
import { joinOsPath } from "./platform";

export interface EnvPair {
  key: string;
  value: string;
}

export interface BuildLaunchCommandOptions {
  engine: Pick<EngineInfo, "key" | "homeEnv" | "commandNames" | "extraEnvVars">;
  profilePath: string;
  platformOs: PlatformOs;
  workDir?: string | null;
  cliArgs?: string | null;
  runCli?: boolean;
  scrubConflictingEnv?: boolean;
}

/**
 * Per-engine host environment variables that can override isolated profile credentials or settings.
 * Mirrors desktop/src-tauri/src/engines/mod.rs::conflicting_env_vars.
 */
export const CONFLICTING_ENV_VARS: Record<string, readonly string[]> = {
  codex: [
    "OPENAI_API_KEY",
    "OPENAI_BASE_URL",
    "OPENAI_ORG_ID",
    "OPENAI_PROJECT",
    "CODEX_API_KEY",
  ],
  claude: [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_MODEL",
    "ANTHROPIC_DEFAULT_OPUS_MODEL",
    "ANTHROPIC_DEFAULT_SONNET_MODEL",
    "ANTHROPIC_DEFAULT_HAIKU_MODEL",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
  ],
  gemini: [
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "GOOGLE_GEMINI_BASE_URL",
    "GEMINI_BASE_URL",
    "GEMINI_MODEL",
    "GOOGLE_APPLICATION_CREDENTIALS",
    "GEMINI_CLI_SYSTEM_SETTINGS_PATH",
  ],
  opencode: [
    "OPENCODE_CONFIG",
    "OPENCODE_CONFIG_CONTENT",
    "OPENCODE_DB",
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "GEMINI_API_KEY",
    "OPENROUTER_API_KEY",
  ],
  qwen: [
    "DASHSCOPE_API_KEY",
    "DASHSCOPE_BASE_URL",
    "OPENAI_API_KEY",
    "OPENAI_BASE_URL",
    "OPENAI_MODEL",
    "QWEN_API_KEY",
    "QWEN_MODEL",
    "QWEN_CODE_SYSTEM_SETTINGS_PATH",
  ],
};

const XDG_SUBDIRS: ReadonlyArray<readonly [string, string]> = [
  ["XDG_CONFIG_HOME", "xdg-config"],
  ["XDG_DATA_HOME", "data"],
  ["XDG_STATE_HOME", "state"],
  ["XDG_CACHE_HOME", "cache"],
];

export function getConflictingEnvVars(engineKey: string): readonly string[] {
  return CONFLICTING_ENV_VARS[engineKey] ?? [];
}

/**
 * Single-quotes a string safely for POSIX shells (bash, zsh, sh).
 * Internal single quotes are closed, escaped, and reopened: '\''
 */
export function quotePosix(value: string): string {
  return `'${value.replace(/'/g, "'\\''")}'`;
}

/**
 * Single-quotes a string safely for Windows PowerShell.
 * Internal single quotes are doubled: ''
 */
export function quotePowerShell(value: string): string {
  return `'${value.replace(/'/g, "''")}'`;
}

/**
 * Returns the exact environment variables needed to isolate a profile for the given CLI engine.
 * OpenCode requires OPENCODE_CONFIG_DIR plus all 4 XDG base directories.
 */
export function getEngineEnvPairs(
  engine: Pick<EngineInfo, "key" | "homeEnv" | "extraEnvVars">,
  profilePath: string,
  platformOs: PlatformOs
): EnvPair[] {
  const sep: "\\" | "/" = platformOs === "windows" ? "\\" : "/";
  const pairs: EnvPair[] = [{ key: engine.homeEnv, value: profilePath }];

  if (engine.key === "opencode") {
    for (const [envKey, subdir] of XDG_SUBDIRS) {
      pairs.push({
        key: envKey,
        value: joinOsPath(profilePath, subdir, sep),
      });
    }
    return pairs;
  }

  if (engine.extraEnvVars?.length) {
    for (const [envKey, subdir] of XDG_SUBDIRS) {
      if (engine.extraEnvVars.includes(envKey)) {
        pairs.push({
          key: envKey,
          value: joinOsPath(profilePath, subdir, sep),
        });
      }
    }
  }

  return pairs;
}

/**
 * Builds an OS-appropriate, copy-paste-ready shell command that launches the CLI
 * (or exports the isolated environment) inside the profile's exact isolated env.
 *
 * When `scrubConflictingEnv` is true (default), unsets conflicting host env vars
 * before applying profile-scoped env vars.
 */
export function buildIsolatedLaunchCommand({
  engine,
  profilePath,
  platformOs,
  workDir,
  cliArgs,
  runCli = true,
  scrubConflictingEnv = true,
}: BuildLaunchCommandOptions): string {
  const envPairs = getEngineEnvPairs(engine, profilePath, platformOs);
  const unsetVars = scrubConflictingEnv ? getConflictingEnvVars(engine.key) : [];
  const cmdName = engine.commandNames[0] || engine.key;
  const trimmedWorkDir = workDir?.trim() || "";
  const trimmedArgs = cliArgs?.trim() || "";
  const cliInvocation = trimmedArgs ? `${cmdName} ${trimmedArgs}` : cmdName;

  if (platformOs === "windows") {
    const segments: string[] = [];
    if (trimmedWorkDir) {
      segments.push(`cd ${quotePowerShell(trimmedWorkDir)}`);
    }
    for (const key of unsetVars) {
      segments.push(`Remove-Item Env:${key} -ErrorAction SilentlyContinue`);
    }
    for (const pair of envPairs) {
      segments.push(`$env:${pair.key}=${quotePowerShell(pair.value)}`);
    }
    if (runCli) {
      segments.push(cliInvocation);
    }
    return segments.join("; ");
  }

  const unsetPrefix = unsetVars.length > 0 ? `unset ${unsetVars.join(" ")}; ` : "";

  if (!runCli) {
    const exportCmd = envPairs
      .map((pair) => `export ${pair.key}=${quotePosix(pair.value)}`)
      .join(" && ");
    const mainPart = trimmedWorkDir
      ? `cd ${quotePosix(trimmedWorkDir)} && ${exportCmd}`
      : exportCmd;
    return `${unsetPrefix}${mainPart}`;
  }

  const envPrefix = envPairs
    .map((pair) => `${pair.key}=${quotePosix(pair.value)}`)
    .join(" ");
  const launchPart = `${envPrefix} ${cliInvocation}`;
  const mainPart = trimmedWorkDir
    ? `cd ${quotePosix(trimmedWorkDir)} && ${launchPart}`
    : launchPart;
  return `${unsetPrefix}${mainPart}`;
}

export const buildIsolatedShellCommand = buildIsolatedLaunchCommand;
