import type { FileValidation } from "../../types/api";
import type {
  ClaudeStructuredConfig,
  CodexAuthStructured,
  OpenCodeStructuredConfig,
} from "./types";

/**
 * Strips // line comments and /* block comments *\/ outside JSON strings,
 * and removes trailing commas before } or ] (JSONC support for OpenCode).
 */
export function stripJsonComments(text: string): string {
  let out = "";
  let inStr = false;
  let escaped = false;
  for (let i = 0; i < text.length; i += 1) {
    const ch = text[i];
    const next = text[i + 1];
    if (inStr) {
      out += ch;
      if (escaped) {
        escaped = false;
      } else if (ch === "\\") {
        escaped = true;
      } else if (ch === '"') {
        inStr = false;
      }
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

export function safeParseJsonObject(jsonText: string): Record<string, unknown> {
  try {
    const candidate = JSON.parse(jsonText || "{}");
    if (candidate && typeof candidate === "object" && !Array.isArray(candidate)) {
      return candidate as Record<string, unknown>;
    }
  } catch {
    /* ignore */
  }
  return {};
}

export function readModelFromSettingsJson(jsonText: string): string {
  const parsed = safeParseJsonObject(jsonText);
  if (typeof parsed.model === "string") return parsed.model;
  if (parsed.model && typeof parsed.model === "object" && !Array.isArray(parsed.model)) {
    const mObj = parsed.model as Record<string, unknown>;
    if (typeof mObj.name === "string") return mObj.name;
  }
  return "";
}

export function patchModelInSettingsJson(jsonText: string, model: string): string {
  const parsed = safeParseJsonObject(jsonText);
  const trimmed = model.trim();
  if (!trimmed) {
    if (parsed.model && typeof parsed.model === "object" && !Array.isArray(parsed.model)) {
      const mObj = { ...(parsed.model as Record<string, unknown>) };
      delete mObj.name;
      if (Object.keys(mObj).length === 0) delete parsed.model;
      else parsed.model = mObj;
    } else {
      delete parsed.model;
    }
  } else if (parsed.model && typeof parsed.model === "object" && !Array.isArray(parsed.model)) {
    parsed.model = { ...(parsed.model as Record<string, unknown>), name: trimmed };
  } else {
    parsed.model = { name: trimmed };
  }
  return `${JSON.stringify(parsed, null, 2)}\n`;
}

/* --- Codex auth.json --- */

export function parseCodexAuth(jsonText: string): CodexAuthStructured {
  const parsed = safeParseJsonObject(jsonText);
  return {
    apiKey: typeof parsed.OPENAI_API_KEY === "string" ? parsed.OPENAI_API_KEY : "",
  };
}

export function patchCodexAuth(jsonText: string, apiKey: string): string {
  const parsed = safeParseJsonObject(jsonText);
  parsed.OPENAI_API_KEY = apiKey;
  return `${JSON.stringify(parsed, null, 2)}\n`;
}

/* --- Claude Code settings.json --- */

export function parseClaudeConfig(jsonText: string): ClaudeStructuredConfig {
  const parsed = safeParseJsonObject(jsonText);
  const env =
    parsed.env && typeof parsed.env === "object" && !Array.isArray(parsed.env)
      ? (parsed.env as Record<string, unknown>)
      : {};
  const str = (v: unknown) => (typeof v === "string" ? v : "");
  return {
    baseUrl: str(env.ANTHROPIC_BASE_URL),
    authToken: str(env.ANTHROPIC_AUTH_TOKEN),
    model: str(env.ANTHROPIC_MODEL) || str(parsed.model),
    opusModel: str(env.ANTHROPIC_DEFAULT_OPUS_MODEL),
    sonnetModel: str(env.ANTHROPIC_DEFAULT_SONNET_MODEL),
    haikuModel: str(env.ANTHROPIC_DEFAULT_HAIKU_MODEL),
  };
}

export function patchClaudeConfig(
  jsonText: string,
  patch: Partial<ClaudeStructuredConfig>
): string {
  const parsed = safeParseJsonObject(jsonText);
  const env: Record<string, unknown> =
    parsed.env && typeof parsed.env === "object" && !Array.isArray(parsed.env)
      ? { ...(parsed.env as Record<string, unknown>) }
      : {};

  const applyEnv = (key: string, val: string | undefined) => {
    if (val === undefined) return;
    if (val.length > 0) env[key] = val;
    else delete env[key];
  };

  applyEnv("ANTHROPIC_BASE_URL", patch.baseUrl);
  applyEnv("ANTHROPIC_AUTH_TOKEN", patch.authToken);
  applyEnv("ANTHROPIC_MODEL", patch.model);
  applyEnv("ANTHROPIC_DEFAULT_OPUS_MODEL", patch.opusModel);
  applyEnv("ANTHROPIC_DEFAULT_SONNET_MODEL", patch.sonnetModel);
  applyEnv("ANTHROPIC_DEFAULT_HAIKU_MODEL", patch.haikuModel);

  parsed.env = env;
  return `${JSON.stringify(parsed, null, 2)}\n`;
}

/* --- OpenCode opencode.json (JSONC) + data/opencode/auth.json --- */

function parseOpenCodeJson(text: string): Record<string, unknown> {
  try {
    const candidate = JSON.parse(stripJsonComments(text || "{}"));
    if (candidate && typeof candidate === "object" && !Array.isArray(candidate)) {
      return candidate as Record<string, unknown>;
    }
  } catch {
    /* ignore */
  }
  return {};
}

export function parseOpenCodeConfig(
  configJson: string,
  authJson: string
): OpenCodeStructuredConfig {
  const cfg = parseOpenCodeJson(configJson);
  const auth = safeParseJsonObject(authJson);

  const model = typeof cfg.model === "string" ? cfg.model : "";
  const providers =
    cfg.provider && typeof cfg.provider === "object" && !Array.isArray(cfg.provider)
      ? (cfg.provider as Record<string, unknown>)
      : {};
  const providerKeys = Object.keys(providers);
  const modelPrefix = model.includes("/") ? model.split("/")[0].trim() : "";
  const providerId =
    (modelPrefix && modelPrefix in providers ? modelPrefix : providerKeys[0]) ||
    modelPrefix ||
    "anthropic";

  let baseUrl = "";
  let inlineApiKey = "";
  const pEntry = providers[providerId];
  if (pEntry && typeof pEntry === "object" && !Array.isArray(pEntry)) {
    const opts = (pEntry as Record<string, unknown>).options;
    if (opts && typeof opts === "object" && !Array.isArray(opts)) {
      const optRec = opts as Record<string, unknown>;
      if (typeof optRec.baseURL === "string") baseUrl = optRec.baseURL;
      else if (typeof optRec.baseUrl === "string") baseUrl = optRec.baseUrl;
      else if (typeof optRec.base_url === "string") baseUrl = optRec.base_url;
      if (typeof optRec.apiKey === "string") inlineApiKey = optRec.apiKey;
      else if (typeof optRec.api_key === "string") inlineApiKey = optRec.api_key;
      else if (typeof optRec.key === "string") inlineApiKey = optRec.key;
    }
  }

  let apiKey = "";
  const extractAuthKey = (entry: unknown): string => {
    if (typeof entry === "string") return entry;
    if (entry && typeof entry === "object" && !Array.isArray(entry)) {
      const rec = entry as Record<string, unknown>;
      for (const field of ["key", "apiKey", "api_key", "access", "accessToken", "token"]) {
        if (typeof rec[field] === "string" && (rec[field] as string).trim()) {
          return rec[field] as string;
        }
      }
    }
    return "";
  };

  if (providerId in auth) {
    apiKey = extractAuthKey(auth[providerId]);
  }
  if (!apiKey && modelPrefix && modelPrefix in auth) {
    apiKey = extractAuthKey(auth[modelPrefix]);
  }
  if (!apiKey) {
    for (const val of Object.values(auth)) {
      const found = extractAuthKey(val);
      if (found) {
        apiKey = found;
        break;
      }
    }
  }
  if (!apiKey) apiKey = inlineApiKey;

  return { model, providerId, baseUrl, apiKey };
}

export function patchOpenCodeConfig(
  configJson: string,
  patch: { model?: string; providerId?: string; baseUrl?: string }
): string {
  const current = parseOpenCodeConfig(configJson, "{}");
  const parsed = parseOpenCodeJson(configJson);
  if (!parsed.$schema) {
    parsed.$schema = "https://opencode.ai/config.json";
  }

  if (patch.model !== undefined) {
    const m = patch.model.trim();
    if (m) parsed.model = m;
    else delete parsed.model;
  }

  const nextProviderId = (
    patch.providerId !== undefined ? patch.providerId : current.providerId
  )
    .trim()
    .replace(/[^A-Za-z0-9_.-]/g, "");

  if (patch.providerId !== undefined || patch.baseUrl !== undefined) {
    const providers: Record<string, unknown> =
      parsed.provider && typeof parsed.provider === "object" && !Array.isArray(parsed.provider)
        ? { ...(parsed.provider as Record<string, unknown>) }
        : {};

    const targetId = nextProviderId || "custom";
    if (
      patch.providerId !== undefined &&
      current.providerId &&
      current.providerId !== targetId &&
      current.providerId in providers
    ) {
      providers[targetId] = providers[current.providerId];
      delete providers[current.providerId];
    }

    const nextBaseUrl = patch.baseUrl !== undefined ? patch.baseUrl.trim() : current.baseUrl;
    if (nextBaseUrl) {
      const existing =
        providers[targetId] &&
        typeof providers[targetId] === "object" &&
        !Array.isArray(providers[targetId])
          ? { ...(providers[targetId] as Record<string, unknown>) }
          : {};
      const opts =
        existing.options &&
        typeof existing.options === "object" &&
        !Array.isArray(existing.options)
          ? { ...(existing.options as Record<string, unknown>) }
          : {};
      opts.baseURL = nextBaseUrl;
      existing.options = opts;
      providers[targetId] = existing;
    } else if (targetId in providers) {
      const existing =
        providers[targetId] &&
        typeof providers[targetId] === "object" &&
        !Array.isArray(providers[targetId])
          ? { ...(providers[targetId] as Record<string, unknown>) }
          : null;
      if (
        existing &&
        existing.options &&
        typeof existing.options === "object" &&
        !Array.isArray(existing.options)
      ) {
        const opts = { ...(existing.options as Record<string, unknown>) };
        delete opts.baseURL;
        delete opts.baseUrl;
        if (Object.keys(opts).length === 0) delete existing.options;
        else existing.options = opts;
        if (Object.keys(existing).length === 0) delete providers[targetId];
        else providers[targetId] = existing;
      }
    }

    if (Object.keys(providers).length > 0) {
      parsed.provider = providers;
    } else {
      delete parsed.provider;
    }
  }

  return `${JSON.stringify(parsed, null, 2)}\n`;
}

export function patchOpenCodeAuth(authJson: string, providerId: string, apiKey: string): string {
  const auth = safeParseJsonObject(authJson);
  const pid = providerId.trim().replace(/[^A-Za-z0-9_.-]/g, "") || "anthropic";
  if (!apiKey) {
    delete auth[pid];
  } else {
    const prev: Record<string, unknown> =
      auth[pid] && typeof auth[pid] === "object" && !Array.isArray(auth[pid])
        ? { ...(auth[pid] as Record<string, unknown>) }
        : { type: "api" };
    prev.type = prev.type || "api";
    prev.key = apiKey;
    auth[pid] = prev;
  }
  return `${JSON.stringify(auth, null, 2)}\n`;
}

export function validateJsonLocal(text: string, allowComments = false): FileValidation {
  if (!text.trim()) {
    return { valid: true, format: "json", error: null, line: null, column: null };
  }
  try {
    JSON.parse(allowComments ? stripJsonComments(text) : text);
    return { valid: true, format: "json", error: null, line: null, column: null };
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    let line: number | null = null;
    let column: number | null = null;
    const posMatch = msg.match(/position\s+(\d+)/i);
    if (posMatch) {
      const idx = Number(posMatch[1]);
      const prefix = text.slice(0, idx);
      const lines = prefix.split("\n");
      line = lines.length;
      column = lines[lines.length - 1].length + 1;
    } else {
      const lcMatch = msg.match(/line\s+(\d+)\s+column\s+(\d+)/i);
      if (lcMatch) {
        line = Number(lcMatch[1]);
        column = Number(lcMatch[2]);
      }
    }
    return { valid: false, format: "json", error: msg, line, column };
  }
}
