import type { InspectorMode } from "../../types/api";

export const MASK_PLACEHOLDER = "••••••••";

export function maskSecretValue(secret: string): string {
  if (!secret || secret.length <= 8) return secret ? MASK_PLACEHOLDER : "";
  return `${secret.slice(0, 6)}${MASK_PLACEHOLDER}${secret.slice(-4)}`;
}

export function maskSecretTextLocal(_engine: string, text: string): string {
  if (!text) return text;
  // 1. JSON string values for secret keys
  const maskedJson = text.replace(
    /("(?:ANTHROPIC_API_KEY|ANTHROPIC_AUTH_TOKEN|OPENAI_API_KEY|GEMINI_API_KEY|GOOGLE_API_KEY|DASHSCOPE_API_KEY|QWEN_API_KEY|accessToken|refreshToken|access_token|refresh_token|api_key|apiKey|key|token|secret|password)"\s*:\s*")([^"]{8,})(")/gi,
    (_m, p1: string, secret: string, p3: string) => `${p1}${maskSecretValue(secret)}${p3}`
  );
  // 2. TOML quoted secret assignments
  const maskedToml = maskedJson.replace(
    /^(\s*(?:api_key|openai_api_key|auth_token|bearer_token)\s*=\s*")([^"]{8,})(")/gim,
    (_m, p1: string, secret: string, p3: string) => `${p1}${maskSecretValue(secret)}${p3}`
  );
  // 3. .env KEY=value secret assignments
  return maskedToml.replace(
    /^(\s*(?:export\s+)?[A-Z0-9_]*(?:API_KEY|AUTH_TOKEN|ACCESS_KEY|TOKEN|SECRET|PASSWORD)[A-Z0-9_]*\s*=\s*["']?)([^"'\r\n]{8,})(["']?\s*)$/gim,
    (_m, p1: string, secret: string, p3: string) => `${p1}${maskSecretValue(secret)}${p3}`
  );
}

/**
 * Returns whether the given engine+file normally stores sensitive API credentials.
 */
export function fileCanContainSecrets(engineKey: string, which: "config" | "auth"): boolean {
  if (which === "auth") return true;
  return engineKey === "claude" || engineKey === "opencode";
}

/**
 * Detects whether a draft text appears to contain our masked bullet placeholder
 * inside a secret assignment, which would corrupt real credentials if saved.
 */
export function containsMaskedSecretPlaceholder(text: string): boolean {
  if (!text || !text.includes(MASK_PLACEHOLDER)) return false;
  // Match masked token inside JSON, TOML, or .env secret keys
  const jsonMasked =
    /"(?:ANTHROPIC_API_KEY|ANTHROPIC_AUTH_TOKEN|OPENAI_API_KEY|GEMINI_API_KEY|GOOGLE_API_KEY|DASHSCOPE_API_KEY|QWEN_API_KEY|accessToken|refreshToken|access_token|refresh_token|api_key|apiKey|key|token|secret|password)"\s*:\s*"[^"]*••••••••[^"]*"/i;
  const tomlMasked =
    /^\s*(?:api_key|openai_api_key|auth_token|bearer_token)\s*=\s*"[^"]*••••••••[^"]*"/im;
  const envMasked =
    /^\s*(?:export\s+)?[A-Z0-9_]*(?:API_KEY|AUTH_TOKEN|ACCESS_KEY|TOKEN|SECRET|PASSWORD)[A-Z0-9_]*\s*=\s*[^\r\n]*••••••••/im;

  return jsonMasked.test(text) || tomlMasked.test(text) || envMasked.test(text);
}

export interface MaskedSaveGuardInput {
  engineKey: string;
  inspectorMode: InspectorMode;
  maskSecrets: boolean;
  rawFile: "config" | "auth";
  configDirty: boolean;
  authDirty: boolean;
  configDraft: string;
  configSaved: string;
  authDraft: string;
  authSaved: string;
}

/**
 * Guards against accidentally overwriting real secrets with masked placeholder text
 * across all 5 CLI engines (both raw masked-mode saves and pasted/copied masked bullets).
 * Returns `"config"` or `"auth"` if saving that file must be blocked, or `null` if safe.
 */
export function checkMaskedSaveGuard(input: MaskedSaveGuardInput): "config" | "auth" | null {
  const {
    engineKey,
    inspectorMode,
    maskSecrets,
    rawFile,
    configDirty,
    authDirty,
    configDraft,
    configSaved,
    authDraft,
    authSaved,
  } = input;

  if (inspectorMode === "raw" && maskSecrets) {
    if (rawFile === "config" && configDirty && fileCanContainSecrets(engineKey, "config")) {
      return "config";
    }
    if (rawFile === "auth" && authDirty && fileCanContainSecrets(engineKey, "auth")) {
      return "auth";
    }
  }

  if (
    configDirty &&
    containsMaskedSecretPlaceholder(configDraft) &&
    !containsMaskedSecretPlaceholder(configSaved)
  ) {
    return "config";
  }

  if (
    authDirty &&
    containsMaskedSecretPlaceholder(authDraft) &&
    !containsMaskedSecretPlaceholder(authSaved)
  ) {
    return "auth";
  }

  return null;
}

export function isMaskedSecretString(value: string): boolean {
  const trimmed = value.trim();
  if (!trimmed) return false;
  return (
    trimmed.includes(MASK_PLACEHOLDER) ||
    (trimmed.endsWith("...") && Array.from(trimmed).length === 7)
  );
}

function isSecretEnvVarName(key: string): boolean {
  return /(?:API_KEY|AUTH_TOKEN|ACCESS_KEY|SECRET|TOKEN|PASSWORD|PRIVATE_KEY|CREDENTIAL)/i.test(
    key
  );
}

function isJsonSecretField(key: string): boolean {
  return (
    isSecretEnvVarName(key) ||
    /^(?:accessToken|refreshToken|apiKey|api_key|auth_token|bearer_token|token|secret|password|key|access|refresh)$/i.test(
      key
    )
  );
}

function isRealSecretString(value: string): boolean {
  const trimmed = value.trim();
  return Boolean(trimmed) && trimmed !== "sk-REPLACE_ME" && !isMaskedSecretString(trimmed);
}

function stripJsoncForSecrets(text: string): string {
  let out = "";
  let inStr = false;
  let escaped = false;
  for (let i = 0; i < text.length; i += 1) {
    const ch = text[i];
    const next = text[i + 1];
    if (inStr) {
      out += ch;
      if (escaped) escaped = false;
      else if (ch === "\\") escaped = true;
      else if (ch === '"') inStr = false;
      continue;
    }
    if (ch === '"') {
      inStr = true;
      out += ch;
      continue;
    }
    if (ch === "/" && next === "/") {
      while (i < text.length && text[i] !== "\n") i += 1;
      if (i < text.length) out += "\n";
      continue;
    }
    if (ch === "/" && next === "*") {
      i += 2;
      while (i < text.length && !(text[i] === "*" && text[i + 1] === "/")) {
        if (text[i] === "\n") out += "\n";
        i += 1;
      }
      i += 1;
      continue;
    }
    out += ch;
  }
  return out.replace(/,\s*([}\]])/g, "$1");
}

function stripMaskedJsonNode(node: unknown, parentKey?: string): boolean {
  if (!node || typeof node !== "object") return false;
  if (Array.isArray(node)) {
    let changed = false;
    for (const item of node) {
      if (stripMaskedJsonNode(item)) changed = true;
    }
    return changed;
  }
  const rec = node as Record<string, unknown>;
  const removeWhenMasked = parentKey === "env" || parentKey === "options";
  let changed = false;
  for (const key of Object.keys(rec)) {
    const val = rec[key];
    if (typeof val === "string" && isJsonSecretField(key) && isMaskedSecretString(val)) {
      if (removeWhenMasked) delete rec[key];
      else rec[key] = "";
      changed = true;
    } else if (val && typeof val === "object") {
      if (stripMaskedJsonNode(val, key)) changed = true;
    }
  }
  return changed;
}

function jsonNodeHasRealSecret(node: unknown): boolean {
  if (!node || typeof node !== "object") return false;
  if (Array.isArray(node)) return node.some(jsonNodeHasRealSecret);
  const rec = node as Record<string, unknown>;
  for (const [k, v] of Object.entries(rec)) {
    if (typeof v === "string" && isJsonSecretField(k) && isRealSecretString(v)) return true;
    if (v && typeof v === "object" && jsonNodeHasRealSecret(v)) return true;
  }
  return false;
}

function restoreRealJsonSecrets(
  existing: Record<string, unknown>,
  incoming: Record<string, unknown>
): void {
  for (const [k, exVal] of Object.entries(existing)) {
    if (typeof exVal === "string" && isJsonSecretField(k) && isRealSecretString(exVal)) {
      const incVal = incoming[k];
      if (typeof incVal !== "string" || !isRealSecretString(incVal)) {
        incoming[k] = exVal;
      }
    } else if (
      exVal &&
      typeof exVal === "object" &&
      !Array.isArray(exVal) &&
      jsonNodeHasRealSecret(exVal)
    ) {
      const incChild = incoming[k];
      if (incChild && typeof incChild === "object" && !Array.isArray(incChild)) {
        restoreRealJsonSecrets(
          exVal as Record<string, unknown>,
          incChild as Record<string, unknown>
        );
      } else if (k === "env") {
        const envObj: Record<string, unknown> = {};
        restoreRealJsonSecrets(exVal as Record<string, unknown>, envObj);
        incoming[k] = envObj;
      }
    }
  }
}

function stripMaskedEnvLines(text: string): string {
  if (!text) return text;
  return text
    .split("\n")
    .map((line) => {
      const m = line.match(/^(\s*(?:export\s+)?)([A-Za-z_][A-Za-z0-9_]*)(\s*=\s*)(.*)$/);
      if (!m) return line;
      const [, prefix, key, eq, rawVal] = m;
      if (!isSecretEnvVarName(key)) return line;
      const unquoted = rawVal.trim().replace(/^["']|["']$/g, "");
      if (isMaskedSecretString(unquoted)) {
        return `${prefix}${key}${eq.trimEnd()}`;
      }
      return line;
    })
    .join("\n");
}

function mergeEnvPreservingSecrets(existing: string, incoming: string): string {
  const realMap = new Map<string, string>();
  for (const line of existing.split(/\r?\n/)) {
    const m = line.match(/^\s*(?:export\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.*)$/);
    if (!m) continue;
    const [, key, rawVal] = m;
    if (!isSecretEnvVarName(key)) continue;
    const val = rawVal.trim().replace(/^["']|["']$/g, "");
    if (isRealSecretString(val)) {
      realMap.set(key, val);
    }
  }
  if (realMap.size === 0) return stripMaskedEnvLines(incoming);

  const seen = new Set<string>();
  const lines = incoming.split("\n").map((line) => {
    const m = line.match(/^(\s*(?:export\s+)?)([A-Za-z_][A-Za-z0-9_]*)(\s*=\s*)(.*)$/);
    if (!m) return line;
    const [, prefix, key, eq, rawVal] = m;
    if (!isSecretEnvVarName(key)) return line;
    seen.add(key);
    const val = rawVal.trim().replace(/^["']|["']$/g, "");
    if (isRealSecretString(val)) return line;
    const existingReal = realMap.get(key);
    if (existingReal !== undefined) {
      return `${prefix}${key}${eq}${existingReal}`;
    }
    if (isMaskedSecretString(val)) {
      return `${prefix}${key}${eq.trimEnd()}`;
    }
    return line;
  });

  const appended: string[] = [];
  for (const [key, val] of realMap.entries()) {
    if (!seen.has(key)) appended.push(`${key}=${val}`);
  }
  if (appended.length === 0) return lines.join("\n");
  const base = lines.join("\n");
  return base.endsWith("\n")
    ? `${base}${appended.join("\n")}\n`
    : `${base}\n${appended.join("\n")}\n`;
}

export function stripMaskedSecretsLocal(
  engineKey: string,
  which: "config" | "auth",
  text: string
): string {
  if (!text) return text;
  if ((engineKey === "gemini" || engineKey === "qwen") && which === "auth") {
    return stripMaskedEnvLines(text);
  }
  if (engineKey === "codex" && which === "config") {
    return text.replace(
      /^(\s*(?:api_key|openai_api_key|auth_token|bearer_token)\s*=\s*")([^"]*)(")/gim,
      (full, head: string, val: string, tail: string) =>
        isMaskedSecretString(val) ? `${head}${tail}` : full
    );
  }
  try {
    const parsed = JSON.parse(stripJsoncForSecrets(text));
    if (parsed && typeof parsed === "object") {
      if (stripMaskedJsonNode(parsed)) {
        return `${JSON.stringify(parsed, null, 2)}\n`;
      }
      return text;
    }
  } catch {
    /* ignore */
  }
  return text;
}

export function mergeRedactedSecretsLocal(
  engineKey: string,
  which: "config" | "auth",
  existing: string,
  incoming: string
): string {
  if ((engineKey === "gemini" || engineKey === "qwen") && which === "auth") {
    return mergeEnvPreservingSecrets(existing, incoming);
  }
  if ((engineKey === "claude" || engineKey === "opencode") && which === "config") {
    try {
      const exParsed = JSON.parse(stripJsoncForSecrets(existing));
      const incParsed = JSON.parse(stripJsoncForSecrets(incoming));
      if (
        exParsed &&
        typeof exParsed === "object" &&
        !Array.isArray(exParsed) &&
        incParsed &&
        typeof incParsed === "object" &&
        !Array.isArray(incParsed)
      ) {
        if (!jsonNodeHasRealSecret(exParsed)) {
          return stripMaskedSecretsLocal(engineKey, which, incoming);
        }
        restoreRealJsonSecrets(
          exParsed as Record<string, unknown>,
          incParsed as Record<string, unknown>
        );
        stripMaskedJsonNode(incParsed);
        return `${JSON.stringify(incParsed, null, 2)}\n`;
      }
    } catch {
      return existing;
    }
  }
  // Pure credential files (auth.json / .credentials.json)
  try {
    const exParsed = JSON.parse(stripJsoncForSecrets(existing));
    if (jsonNodeHasRealSecret(exParsed)) {
      const incParsed = JSON.parse(stripJsoncForSecrets(incoming));
      if (!jsonNodeHasRealSecret(incParsed)) {
        return existing;
      }
    }
  } catch {
    if (existing.trim() && !containsMaskedSecretPlaceholder(existing)) {
      return existing;
    }
  }
  return stripMaskedSecretsLocal(engineKey, which, incoming);
}
