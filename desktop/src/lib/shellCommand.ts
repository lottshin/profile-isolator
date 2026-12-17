import type { EngineInfo, PlatformOs } from "../types/api";
import { joinOsPath } from "./platform";
import { CONTROL_CHAR_RE, isReservedEnvKey, validateEnvKey } from "./validation";

export type ShellKind = "posix" | "powershell" | "cmd";

export interface EnvPair {
  key: string;
  value: string;
}

export interface BuildLaunchCommandOptions {
  engine: Pick<EngineInfo, "key" | "homeEnv" | "commandNames" | "extraEnvVars">;
  profilePath: string;
  platformOs: PlatformOs;
  shell?: ShellKind | "auto";
  workDir?: string | null;
  cliArgs?: string | null;
  runCli?: boolean;
  scrubConflictingEnv?: boolean;
  extraEnv?: Record<string, string> | null;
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
 * Doubles ASCII apostrophe and PowerShell Unicode single-quote delimiters (U+2018–U+201B).
 */
export function quotePowerShell(value: string): string {
  return `'${value.replace(/['\u2018-\u201B]/g, "$&$&")}'`;
}

export const UNSAFE_CMD_RE = /[%!"\u0000-\u001F\u007F-\u009F]/;

/**
 * Validates a value for safe inclusion inside Windows cmd.exe double-quoted arguments
 * such as `set "KEY=VAL"` and `cd /d "DIR"`. Rejects `%`, `!`, `"`, and control chars
 * rather than emitting corrupting/unsafe `%%` or `""` sequences.
 */
export function quoteCmd(value: string, label = "Value"): string {
  if (UNSAFE_CMD_RE.test(value)) {
    throw new Error(
      `${label} contains characters that cannot be safely emitted for cmd.exe (%, !, ", or control characters). Use PowerShell or \`pi run\` instead.`
    );
  }
  return value;
}

/**
 * Filters and sorts optional per-profile extra env vars, dropping invalid syntax,
 * reserved isolation/loader keys, duplicate keys (case-insensitive), and C0/C1 control-char values.
 */
export function sanitizeExtraEnvPairs(
  extraEnv: Record<string, string> | null | undefined,
  existingKeys: ReadonlySet<string> = new Set()
): EnvPair[] {
  if (!extraEnv) return [];
  const seen = new Set<string>(Array.from(existingKeys, (k) => k.toUpperCase()));
  const pairs: EnvPair[] = [];
  for (const rawKey of Object.keys(extraEnv).sort()) {
    const key = rawKey.trim();
    if (isReservedEnvKey(key) || validateEnvKey(rawKey) !== null) continue;
    const upper = key.toUpperCase();
    if (seen.has(upper)) continue;
    const value = extraEnv[rawKey];
    if (typeof value !== "string" || CONTROL_CHAR_RE.test(value)) continue;
    seen.add(upper);
    pairs.push({ key, value });
  }
  return pairs;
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
 * before applying profile-scoped env vars. Valid, non-reserved `extraEnv` entries
 * are appended after the engine isolation variables (and after scrubbing).
 */
export function buildIsolatedLaunchCommand({
  engine,
  profilePath,
  platformOs,
  shell = "auto",
  workDir,
  cliArgs,
  runCli = true,
  scrubConflictingEnv = true,
  extraEnv,
}: BuildLaunchCommandOptions): string {
  const resolvedShell: ShellKind =
    shell && shell !== "auto" ? shell : platformOs === "windows" ? "powershell" : "posix";
  const effectiveOs: PlatformOs =
    resolvedShell === "powershell" || resolvedShell === "cmd" ? "windows" : platformOs === "windows" ? "linux" : platformOs;
  const enginePairs = getEngineEnvPairs(engine, profilePath, effectiveOs);
  const extraPairs = sanitizeExtraEnvPairs(extraEnv, new Set(enginePairs.map((p) => p.key)));
  const envPairs = [...enginePairs, ...extraPairs];
  const unsetVars = scrubConflictingEnv ? getConflictingEnvVars(engine.key) : [];
  const cmdName = engine.commandNames[0] || engine.key;
  const trimmedWorkDir = workDir?.trim() || "";
  const trimmedArgs = cliArgs?.trim() || "";
  const cliInvocation = trimmedArgs ? `${cmdName} ${trimmedArgs}` : cmdName;

  if (resolvedShell === "cmd") {
    // Unconditional `&` with no trailing space avoids assigning a space to `set KEY=`
    // and prevents ERRORLEVEL=1 from an undefined variable from aborting later commands.
    const unsetPrefix =
      unsetVars.length > 0 ? `${unsetVars.map((key) => `set ${key}=`).join("&")}&` : "";
    const segments: string[] = [];
    if (trimmedWorkDir) {
      segments.push(`cd /d "${quoteCmd(trimmedWorkDir, "Working directory")}"`);
    }
    for (const pair of envPairs) {
      segments.push(
        `set "${pair.key}=${quoteCmd(pair.value, `Environment variable '${pair.key}'`)}"`
      );
    }
    if (runCli) {
      segments.push(cliInvocation);
    }
    return `${unsetPrefix}${segments.join(" && ")}`;
  }

  if (resolvedShell === "powershell") {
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
      ? `cd -- ${quotePosix(trimmedWorkDir)} && ${exportCmd}`
      : exportCmd;
    return `${unsetPrefix}${mainPart}`;
  }

  const envPrefix = envPairs
    .map((pair) => `${pair.key}=${quotePosix(pair.value)}`)
    .join(" ");
  const launchPart = `${envPrefix} ${cliInvocation}`;
  const mainPart = trimmedWorkDir
    ? `cd -- ${quotePosix(trimmedWorkDir)} && ${launchPart}`
    : launchPart;
  return `${unsetPrefix}${mainPart}`;
}

export const buildIsolatedShellCommand = buildIsolatedLaunchCommand;
export const buildShellCommand = buildIsolatedLaunchCommand;
