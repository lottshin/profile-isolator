import type { FileValidation } from "../../types/api";
import { patchModelInSettingsJson, readModelFromSettingsJson } from "./jsonc";
import type { GeminiStructuredConfig, QwenApiKeyVar, QwenStructuredConfig } from "./types";

function unquoteEnvValue(raw: string): string {
  const trimmed = raw.trim();
  if (
    (trimmed.startsWith('"') && trimmed.endsWith('"') && trimmed.length >= 2) ||
    (trimmed.startsWith("'") && trimmed.endsWith("'") && trimmed.length >= 2)
  ) {
    return trimmed.slice(1, -1);
  }
  return trimmed;
}

function formatEnvValue(value: string): string {
  if (!value) return "";
  if (/[\s#"'\\]/.test(value)) {
    return `"${value.replace(/\\/g, "\\\\").replace(/"/g, '\\"')}"`;
  }
  return value;
}

export function parseEnvFile(text: string): Record<string, string> {
  const result: Record<string, string> = {};
  for (const rawLine of text.split(/\r?\n/)) {
    const trimmed = rawLine.trim();
    if (!trimmed || trimmed.startsWith("#")) continue;
    const withoutExport = trimmed.startsWith("export ")
      ? trimmed.slice("export ".length).trim()
      : trimmed;
    const eqIdx = withoutExport.indexOf("=");
    if (eqIdx <= 0) continue;
    const key = withoutExport.slice(0, eqIdx).trim();
    const val = unquoteEnvValue(withoutExport.slice(eqIdx + 1));
    if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(key)) {
      result[key] = val;
    }
  }
  return result;
}

export function patchEnvFile(
  text: string,
  patch: Record<string, string | undefined>,
  options?: { keepEmptyKeys?: string[] }
): string {
  const keepEmpty = new Set(options?.keepEmptyKeys ?? []);
  const lines = text.trim().length > 0 ? text.replace(/\r\n/g, "\n").split("\n") : [];
  if (lines.length > 0 && lines[lines.length - 1] === "") {
    lines.pop();
  }

  for (const [key, value] of Object.entries(patch)) {
    if (value === undefined) continue;
    const activeRe = new RegExp(`^\\s*(?:export\\s+)?${key}\\s*=`);
    const commentedRe = new RegExp(`^\\s*#\\s*(?:export\\s+)?${key}\\s*=`);
    const activeIdx = lines.findIndex((l) => activeRe.test(l));
    const formatted = formatEnvValue(value);

    if (activeIdx >= 0) {
      if (!value && !keepEmpty.has(key)) {
        lines.splice(activeIdx, 1);
      } else {
        lines[activeIdx] = `${key}=${formatted}`;
      }
      continue;
    }

    if (!value && !keepEmpty.has(key)) {
      continue;
    }

    const commentedIdx = lines.findIndex((l) => commentedRe.test(l));
    if (commentedIdx >= 0) {
      lines[commentedIdx] = `${key}=${formatted}`;
    } else {
      lines.push(`${key}=${formatted}`);
    }
  }

  return lines.length > 0 ? `${lines.join("\n")}\n` : "";
}

/* --- Gemini CLI (.gemini/settings.json + .gemini/.env) --- */

export function parseGeminiConfig(settingsJson: string, envText: string): GeminiStructuredConfig {
  const env = parseEnvFile(envText);
  const settingsModel = readModelFromSettingsJson(settingsJson);
  return {
    model: settingsModel || env.GEMINI_MODEL || "",
    baseUrl: env.GOOGLE_GEMINI_BASE_URL || env.GEMINI_BASE_URL || "",
    apiKey: env.GEMINI_API_KEY || env.GOOGLE_API_KEY || "",
  };
}

export function patchGeminiSettings(settingsJson: string, model: string): string {
  return patchModelInSettingsJson(settingsJson, model);
}

export function patchGeminiEnv(
  envText: string,
  patch: { apiKey?: string; baseUrl?: string; model?: string }
): string {
  const envPatch: Record<string, string | undefined> = {};
  if (patch.apiKey !== undefined) envPatch.GEMINI_API_KEY = patch.apiKey;
  if (patch.baseUrl !== undefined) envPatch.GOOGLE_GEMINI_BASE_URL = patch.baseUrl.trim();
  if (patch.model !== undefined) {
    const current = parseEnvFile(envText);
    if ("GEMINI_MODEL" in current) {
      envPatch.GEMINI_MODEL = patch.model.trim();
    }
  }
  return patchEnvFile(envText, envPatch, { keepEmptyKeys: ["GEMINI_API_KEY"] });
}

/* --- Qwen Code (settings.json + .env) --- */

export function parseQwenConfig(settingsJson: string, envText: string): QwenStructuredConfig {
  const env = parseEnvFile(envText);
  const settingsModel = readModelFromSettingsJson(settingsJson);
  const hasDashScope = Boolean(env.DASHSCOPE_API_KEY);
  const hasOpenAi = Boolean(env.OPENAI_API_KEY);
  const keyVar: QwenApiKeyVar =
    !hasDashScope && hasOpenAi ? "OPENAI_API_KEY" : "DASHSCOPE_API_KEY";

  return {
    model: settingsModel || env.OPENAI_MODEL || env.QWEN_MODEL || "",
    baseUrl: env.OPENAI_BASE_URL || env.DASHSCOPE_BASE_URL || "",
    apiKey: env[keyVar] || env.DASHSCOPE_API_KEY || env.OPENAI_API_KEY || env.QWEN_API_KEY || "",
    keyVar,
  };
}

export function patchQwenSettings(settingsJson: string, model: string): string {
  return patchModelInSettingsJson(settingsJson, model);
}

export function patchQwenEnv(
  envText: string,
  patch: { apiKey?: string; baseUrl?: string; model?: string; keyVar?: QwenApiKeyVar }
): string {
  const current = parseQwenConfig("{}", envText);
  const targetVar: QwenApiKeyVar = patch.keyVar ?? current.keyVar;
  const envPatch: Record<string, string | undefined> = {};

  if (patch.keyVar && patch.keyVar !== current.keyVar) {
    const otherVar: QwenApiKeyVar =
      patch.keyVar === "DASHSCOPE_API_KEY" ? "OPENAI_API_KEY" : "DASHSCOPE_API_KEY";
    const keyVal = patch.apiKey !== undefined ? patch.apiKey : current.apiKey;
    envPatch[otherVar] = "";
    envPatch[targetVar] = keyVal;
  } else if (patch.apiKey !== undefined) {
    envPatch[targetVar] = patch.apiKey;
  }

  if (patch.baseUrl !== undefined) {
    envPatch.OPENAI_BASE_URL = patch.baseUrl.trim();
  }
  if (patch.model !== undefined) {
    const rawEnv = parseEnvFile(envText);
    if ("OPENAI_MODEL" in rawEnv) {
      envPatch.OPENAI_MODEL = patch.model.trim();
    }
  }
  return patchEnvFile(envText, envPatch, { keepEmptyKeys: [targetVar] });
}

export function validateEnvLocal(text: string): FileValidation {
  const lines = text.split(/\r?\n/);
  for (let i = 0; i < lines.length; i += 1) {
    const trimmed = lines[i].trim();
    if (!trimmed || trimmed.startsWith("#")) continue;
    const body = trimmed.startsWith("export ")
      ? trimmed.slice("export ".length).trim()
      : trimmed;
    const eqIdx = body.indexOf("=");
    if (eqIdx === -1) {
      return {
        valid: false,
        format: "env",
        error: "Expected KEY=value assignment",
        line: i + 1,
        column: 1,
      };
    }
    const key = body.slice(0, eqIdx).trim();
    if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(key)) {
      return {
        valid: false,
        format: "env",
        error: `Invalid environment variable name "${key}"`,
        line: i + 1,
        column: 1,
      };
    }
    const val = body.slice(eqIdx + 1).trim();
    if (
      (val.startsWith('"') && (val.length < 2 || !val.endsWith('"'))) ||
      (val.startsWith("'") && (val.length < 2 || !val.endsWith("'")))
    ) {
      return {
        valid: false,
        format: "env",
        error: "Unterminated quoted value",
        line: i + 1,
        column: eqIdx + 2,
      };
    }
  }
  return { valid: true, format: "env", error: null, line: null, column: null };
}
