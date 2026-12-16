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
