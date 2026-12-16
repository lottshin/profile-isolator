import { patchGeminiEnv, patchGeminiSettings, patchQwenEnv, patchQwenSettings } from "./dotenv";
import {
  parseClaudeConfig,
  parseOpenCodeConfig,
  patchClaudeConfig,
  patchOpenCodeAuth,
  patchOpenCodeConfig,
} from "./jsonc";
import { parseCodexConfig, patchCodexConfig } from "./toml";
import { parseGeminiConfig, parseQwenConfig } from "./dotenv";
import type { ProviderPreset } from "./types";

export const CODEX_PRESETS: ProviderPreset[] = [
  {
    id: "openai-official",
    name: "OpenAI",
    tagline: "api.openai.com · Responses API",
    engine: "codex",
    codex: {
      model: "gpt-5.4",
      modelProvider: "openai",
      providerName: "OpenAI",
      baseUrl: "https://api.openai.com/v1",
      wireApi: "responses",
      reasoningEffort: "high",
    },
  },
  {
    id: "openrouter-codex",
    name: "OpenRouter",
    tagline: "openrouter.ai · Multi-model gateway",
    engine: "codex",
    codex: {
      model: "openai/gpt-5.4",
      modelProvider: "openrouter",
      providerName: "OpenRouter",
      baseUrl: "https://openrouter.ai/api/v1",
      wireApi: "responses",
      reasoningEffort: "medium",
    },
  },
  {
    id: "deepseek-codex",
    name: "DeepSeek",
    tagline: "api.deepseek.com · Chat Completions",
    engine: "codex",
    codex: {
      model: "deepseek-reasoner",
      modelProvider: "deepseek",
      providerName: "DeepSeek",
      baseUrl: "https://api.deepseek.com/v1",
      wireApi: "chat",
      reasoningEffort: "high",
    },
  },
  {
    id: "custom-codex",
    name: "Custom Relay",
    tagline: "OpenAI-compatible endpoint",
    engine: "codex",
    codex: {
      model: "gpt-5.4",
      modelProvider: "custom",
      providerName: "Custom Provider",
      baseUrl: "https://api.example.com/v1",
      wireApi: "responses",
      reasoningEffort: "medium",
    },
  },
];

export const CLAUDE_PRESETS: ProviderPreset[] = [
  {
    id: "anthropic-official",
    name: "Anthropic",
    tagline: "api.anthropic.com · Claude 4.5",
    engine: "claude",
    claude: {
      baseUrl: "https://api.anthropic.com",
      model: "claude-sonnet-4-5",
      opusModel: "claude-opus-4-1",
      sonnetModel: "claude-sonnet-4-5",
      haikuModel: "claude-haiku-3-5",
    },
  },
  {
    id: "openrouter-claude",
    name: "OpenRouter",
    tagline: "openrouter.ai · Anthropic bridge",
    engine: "claude",
    claude: {
      baseUrl: "https://openrouter.ai/api",
      model: "anthropic/claude-sonnet-4.5",
      opusModel: "anthropic/claude-opus-4.1",
      sonnetModel: "anthropic/claude-sonnet-4.5",
      haikuModel: "",
    },
  },
  {
    id: "deepseek-claude",
    name: "DeepSeek",
    tagline: "api.deepseek.com/anthropic",
    engine: "claude",
    claude: {
      baseUrl: "https://api.deepseek.com/anthropic",
      model: "deepseek-chat",
      opusModel: "deepseek-reasoner",
      sonnetModel: "deepseek-chat",
      haikuModel: "deepseek-chat",
    },
  },
  {
    id: "custom-claude",
    name: "Custom Relay",
    tagline: "Anthropic-compatible proxy",
    engine: "claude",
    claude: {
      baseUrl: "https://relay.example.com",
      model: "claude-sonnet-4-5",
      opusModel: "",
      sonnetModel: "",
      haikuModel: "",
    },
  },
];

export const GEMINI_PRESETS: ProviderPreset[] = [
  {
    id: "gemini-ai-studio",
    name: "Google AI Studio",
    tagline: "gemini-2.5-pro · Official API",
    engine: "gemini",
    gemini: {
      model: "gemini-2.5-pro",
      baseUrl: "",
    },
  },
  {
    id: "gemini-flash",
    name: "Gemini 2.5 Flash",
    tagline: "gemini-2.5-flash · Official API",
    engine: "gemini",
    gemini: {
      model: "gemini-2.5-flash",
      baseUrl: "",
    },
  },
  {
    id: "gemini-custom-proxy",
    name: "Custom Proxy",
    tagline: "GOOGLE_GEMINI_BASE_URL relay",
    engine: "gemini",
    gemini: {
      model: "gemini-2.5-pro",
      baseUrl: "https://gemini-proxy.example.com",
    },
  },
];

export const OPENCODE_PRESETS: ProviderPreset[] = [
  {
    id: "opencode-anthropic",
    name: "Anthropic",
    tagline: "anthropic/claude-sonnet-4-5",
    engine: "opencode",
    opencode: {
      providerId: "anthropic",
      model: "anthropic/claude-sonnet-4-5",
      baseUrl: "",
    },
  },
  {
    id: "opencode-openai",
    name: "OpenAI",
    tagline: "openai/gpt-5.4",
    engine: "opencode",
    opencode: {
      providerId: "openai",
      model: "openai/gpt-5.4",
      baseUrl: "",
    },
  },
  {
    id: "opencode-openrouter",
    name: "OpenRouter",
    tagline: "openrouter.ai · Multi-provider",
    engine: "opencode",
    opencode: {
      providerId: "openrouter",
      model: "openrouter/anthropic/claude-sonnet-4.5",
      baseUrl: "https://openrouter.ai/api/v1",
    },
  },
  {
    id: "opencode-custom",
    name: "Custom Provider",
    tagline: "OpenAI-compatible baseURL",
    engine: "opencode",
    opencode: {
      providerId: "custom",
      model: "custom/gpt-5.4",
      baseUrl: "https://api.example.com/v1",
    },
  },
];

export const QWEN_PRESETS: ProviderPreset[] = [
  {
    id: "qwen-dashscope-cn",
    name: "DashScope (CN)",
    tagline: "dashscope.aliyuncs.com · Qwen3 Coder",
    engine: "qwen",
    qwen: {
      model: "qwen3-coder-plus",
      baseUrl: "https://dashscope.aliyuncs.com/compatible-mode/v1",
      keyVar: "DASHSCOPE_API_KEY",
    },
  },
  {
    id: "qwen-dashscope-intl",
    name: "DashScope Intl",
    tagline: "dashscope-intl.aliyuncs.com · Global",
    engine: "qwen",
    qwen: {
      model: "qwen3-coder-plus",
      baseUrl: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
      keyVar: "DASHSCOPE_API_KEY",
    },
  },
  {
    id: "qwen-openrouter",
    name: "OpenRouter",
    tagline: "openrouter.ai · qwen/qwen3-coder",
    engine: "qwen",
    qwen: {
      model: "qwen/qwen3-coder",
      baseUrl: "https://openrouter.ai/api/v1",
      keyVar: "OPENAI_API_KEY",
    },
  },
  {
    id: "qwen-custom",
    name: "Custom Relay",
    tagline: "OpenAI-compatible endpoint",
    engine: "qwen",
    qwen: {
      model: "qwen3-coder-plus",
      baseUrl: "https://api.example.com/v1",
      keyVar: "OPENAI_API_KEY",
    },
  },
];

export function getPresetsForEngine(engineKey: string): ProviderPreset[] {
  switch (engineKey) {
    case "codex":
      return CODEX_PRESETS;
    case "claude":
      return CLAUDE_PRESETS;
    case "gemini":
      return GEMINI_PRESETS;
    case "opencode":
      return OPENCODE_PRESETS;
    case "qwen":
      return QWEN_PRESETS;
    default:
      return CODEX_PRESETS;
  }
}

export function buildCodexConfigFromPreset(preset: ProviderPreset): string {
  const c = preset.codex;
  if (!c) return "";
  return patchCodexConfig("", {
    model: c.model ?? "gpt-5.4",
    modelProvider: c.modelProvider ?? "custom",
    providerName: c.providerName ?? preset.name,
    baseUrl: c.baseUrl ?? "https://api.example.com/v1",
    wireApi: c.wireApi ?? "responses",
    reasoningEffort: c.reasoningEffort ?? "medium",
    authCredentialsStore: c.authCredentialsStore ?? "file",
  });
}

export function buildClaudeConfigFromPreset(preset: ProviderPreset): string {
  const c = preset.claude;
  if (!c) return "{}\n";
  return patchClaudeConfig("{}", {
    baseUrl: c.baseUrl ?? "",
    authToken: "",
    model: c.model ?? "",
    opusModel: c.opusModel ?? "",
    sonnetModel: c.sonnetModel ?? "",
    haikuModel: c.haikuModel ?? "",
  });
}

export function buildFilesFromPreset(
  engineKey: string,
  preset: ProviderPreset
): { config?: string; auth?: string } {
  switch (engineKey) {
    case "codex":
      return { config: buildCodexConfigFromPreset(preset) };
    case "claude":
      return { config: buildClaudeConfigFromPreset(preset) };
    case "gemini": {
      const g = preset.gemini;
      if (!g) return {};
      return {
        config: patchGeminiSettings("{}", g.model ?? "gemini-2.5-pro"),
        auth: patchGeminiEnv("GEMINI_API_KEY=\n", {
          apiKey: "",
          baseUrl: g.baseUrl ?? "",
        }),
      };
    }
    case "opencode": {
      const o = preset.opencode;
      if (!o) return {};
      return {
        config: patchOpenCodeConfig("{}", {
          providerId: o.providerId ?? "anthropic",
          model: o.model ?? "anthropic/claude-sonnet-4-5",
          baseUrl: o.baseUrl ?? "",
        }),
      };
    }
    case "qwen": {
      const q = preset.qwen;
      if (!q) return {};
      const keyVar = q.keyVar ?? "DASHSCOPE_API_KEY";
      return {
        config: patchQwenSettings("{}", q.model ?? "qwen3-coder-plus"),
        auth: patchQwenEnv(`${keyVar}=\n`, {
          apiKey: "",
          baseUrl: q.baseUrl ?? "",
          keyVar,
        }),
      };
    }
    default:
      return {};
  }
}

/**
 * Applies a provider preset to existing config/auth drafts while strictly preserving
 * any already-entered API key or token across all 5 CLIs.
 */
export function applyPresetToDrafts(
  engineKey: string,
  preset: ProviderPreset,
  configDraft: string,
  authDraft: string
): { configDraft: string; authDraft: string } {
  if (engineKey === "codex" && preset.codex) {
    return {
      configDraft: patchCodexConfig(configDraft, preset.codex),
      authDraft,
    };
  }
  if (engineKey === "claude" && preset.claude) {
    return {
      configDraft: patchClaudeConfig(configDraft, {
        baseUrl: preset.claude.baseUrl,
        model: preset.claude.model,
        opusModel: preset.claude.opusModel,
        sonnetModel: preset.claude.sonnetModel,
        haikuModel: preset.claude.haikuModel,
      }),
      authDraft,
    };
  }
  if (engineKey === "gemini" && preset.gemini) {
    return {
      configDraft:
        preset.gemini.model !== undefined
          ? patchGeminiSettings(configDraft, preset.gemini.model)
          : configDraft,
      authDraft: patchGeminiEnv(authDraft, {
        baseUrl: preset.gemini.baseUrl ?? "",
        model: preset.gemini.model,
      }),
    };
  }
  if (engineKey === "opencode" && preset.opencode) {
    const existing = parseOpenCodeConfig(configDraft, authDraft);
    const nextProviderId = preset.opencode.providerId ?? existing.providerId;
    const nextConfig = patchOpenCodeConfig(configDraft, {
      providerId: nextProviderId,
      model: preset.opencode.model,
      baseUrl: preset.opencode.baseUrl ?? "",
    });
    // Preserve entered API key under the new providerId if it doesn't already have its own key
    let nextAuth = authDraft;
    if (existing.apiKey && nextProviderId && nextProviderId !== existing.providerId) {
      const parsedNext = parseOpenCodeConfig(nextConfig, authDraft);
      if (!parsedNext.apiKey || parsedNext.apiKey === existing.apiKey) {
        nextAuth = patchOpenCodeAuth(authDraft, nextProviderId, existing.apiKey);
      }
    }
    return { configDraft: nextConfig, authDraft: nextAuth };
  }
  if (engineKey === "qwen" && preset.qwen) {
    return {
      configDraft:
        preset.qwen.model !== undefined
          ? patchQwenSettings(configDraft, preset.qwen.model)
          : configDraft,
      authDraft: patchQwenEnv(authDraft, {
        baseUrl: preset.qwen.baseUrl ?? "",
        model: preset.qwen.model,
        keyVar: preset.qwen.keyVar,
      }),
    };
  }
  return { configDraft, authDraft };
}

function normUrl(u: string): string {
  return u.trim().replace(/\/+$/, "").toLowerCase();
}

/**
 * Determines whether a provider preset matches the current active profile config.
 */
export function isPresetActive(
  engineKey: string,
  preset: ProviderPreset,
  configDraft: string,
  authDraft: string
): boolean {
  if (engineKey === "codex" && preset.codex?.baseUrl) {
    const cfg = parseCodexConfig(configDraft);
    return Boolean(cfg.baseUrl) && normUrl(cfg.baseUrl) === normUrl(preset.codex.baseUrl);
  }
  if (engineKey === "claude" && preset.claude?.baseUrl) {
    const cfg = parseClaudeConfig(configDraft);
    return Boolean(cfg.baseUrl) && normUrl(cfg.baseUrl) === normUrl(preset.claude.baseUrl);
  }
  if (engineKey === "gemini" && preset.gemini) {
    const cfg = parseGeminiConfig(configDraft, authDraft);
    const presetBase = normUrl(preset.gemini.baseUrl ?? "");
    const activeBase = normUrl(cfg.baseUrl);
    if (presetBase) {
      return activeBase === presetBase;
    }
    return activeBase === "" && cfg.model.trim() === (preset.gemini.model ?? "").trim();
  }
  if (engineKey === "opencode" && preset.opencode) {
    const cfg = parseOpenCodeConfig(configDraft, authDraft);
    const presetProvider = (preset.opencode.providerId ?? "").trim().toLowerCase();
    const activeProvider = cfg.providerId.trim().toLowerCase();
    const presetBase = normUrl(preset.opencode.baseUrl ?? "");
    const activeBase = normUrl(cfg.baseUrl);
    if (presetBase) {
      return activeBase === presetBase && activeProvider === presetProvider;
    }
    // Official Anthropic / OpenAI presets match when providerId matches and no third-party relay baseUrl is set
    return (
      activeProvider === presetProvider &&
      (!activeBase ||
        (presetProvider === "anthropic" && activeBase === "https://api.anthropic.com") ||
        (presetProvider === "openai" && activeBase === "https://api.openai.com/v1"))
    );
  }
  if (engineKey === "qwen" && preset.qwen?.baseUrl) {
    const cfg = parseQwenConfig(configDraft, authDraft);
    return Boolean(cfg.baseUrl) && normUrl(cfg.baseUrl) === normUrl(preset.qwen.baseUrl);
  }
  return false;
}
