import { describe, expect, it } from "vitest";
import { en } from "../../i18n/en";
import { zh } from "../../i18n/zh";
import { buildConnectionTestParams } from "../../components/inspector/ProfileInspectorDrawer";
import { api } from "../api";
import { MASK_PLACEHOLDER } from "../parsers";

function collectLeafEntries(
  obj: Record<string, unknown>,
  prefix = ""
): Array<[string, string]> {
  const out: Array<[string, string]> = [];
  for (const [k, v] of Object.entries(obj)) {
    const path = prefix ? `${prefix}.${k}` : k;
    if (v && typeof v === "object" && !Array.isArray(v)) {
      out.push(...collectLeafEntries(v as Record<string, unknown>, path));
    } else if (typeof v === "string") {
      out.push([path, v]);
    }
  }
  return out.sort(([a], [b]) => a.localeCompare(b));
}

function extractPlaceholders(text: string): string[] {
  return Array.from(new Set(text.match(/\{(\w+)\}/g) ?? [])).sort();
}

describe("v2.1 closeToTray setting", () => {
  it("defaults to false and toggles cleanly", async () => {
    const initial = await api.getGlobalSettings();
    expect(initial.closeToTray).toBe(false);
    try {
      const enabled = await api.setCloseToTray(true);
      expect(enabled.closeToTray).toBe(true);
      const reread = await api.getGlobalSettings();
      expect(reread.closeToTray).toBe(true);
    } finally {
      const restored = await api.setCloseToTray(false);
      expect(restored.closeToTray).toBe(false);
    }
  });
});

describe("v2.1 connection test", () => {
  it("tests saved profile key when apiKey is omitted and resolves normalized endpoints", async () => {
    const codex = await api.testConnection({
      engine: "codex",
      profileName: "OpenAI Primary",
      model: "gpt-5.4",
    });
    expect(codex.ok).toBe(true);
    expect(codex.statusCode).toBe(200);
    expect(codex.endpoint).toBe("https://api.openai.com/v1/models");
    expect(codex.modelCount).toBe(24);
    expect(codex.modelFound).toBe(true);

    const claude = await api.testConnection({
      engine: "claude",
      baseUrl: "https://api.anthropic.com/v1/messages",
      apiKey: "sk-ant-test-key",
      model: "unknown-model-xyz",
    });
    expect(claude.ok).toBe(true);
    expect(claude.endpoint).toBe("https://api.anthropic.com/v1/models");
    expect(claude.modelFound).toBe(false);

    const gemini = await api.testConnection({
      engine: "gemini",
      baseUrl: "https://generativelanguage.googleapis.com/v1beta/",
      profileName: "Google AI Studio",
    });
    expect(gemini.ok).toBe(true);
    expect(gemini.endpoint).toBe("https://generativelanguage.googleapis.com/v1beta/models");
    expect(gemini.modelFound).toBeNull();
  });

  it("falls back to saved profile when apiKey is masked and fails on missing key or bad scheme", async () => {
    const masked = await api.testConnection({
      engine: "codex",
      apiKey: `sk-pro${MASK_PLACEHOLDER}7a6b`,
      profileName: "OpenAI Primary",
    });
    expect(masked.ok).toBe(true);

    const missing = await api.testConnection({
      engine: "codex",
      baseUrl: "https://api.openai.com/v1",
      apiKey: "",
    });
    expect(missing.ok).toBe(false);
    expect(missing.statusCode).toBeNull();

    const badScheme = await api.testConnection({
      engine: "codex",
      baseUrl: "ftp://example.com/v1",
      apiKey: "sk-live-test",
    });
    expect(badScheme.ok).toBe(false);

    const invalid = await api.testConnection({
      engine: "codex",
      baseUrl: "https://api.openai.com/v1",
      apiKey: "sk-invalid-key",
    });
    expect(invalid.ok).toBe(false);
    expect(invalid.statusCode).toBe(401);
  });

  it("builds draft connection test payloads safely across engines", () => {
    const untouched = buildConnectionTestParams({
      engineKey: "codex",
      profileName: "OpenAI Primary",
      configDraft: 'model = "gpt-5.4"\n[model_providers.openai]\nbase_url = "https://proxy.example/v1"\n',
      authDraft: '{"OPENAI_API_KEY": "sk-secret"}',
      configDirty: true,
      authDirty: false,
    });
    expect(untouched).toEqual({
      engine: "codex",
      baseUrl: "https://proxy.example/v1",
      apiKey: null,
      model: "gpt-5.4",
      profileName: "OpenAI Primary",
      authHeader: null,
    });

    const dirtyKey = buildConnectionTestParams({
      engineKey: "codex",
      profileName: "OpenAI Primary",
      configDraft: 'model = "gpt-5.4"\n',
      authDraft: '{"OPENAI_API_KEY": "sk-draft-new"}',
      configDirty: false,
      authDirty: true,
    });
    expect(dirtyKey.apiKey).toBe("sk-draft-new");
    expect(dirtyKey.profileName).toBe("OpenAI Primary");
    expect(dirtyKey.authHeader).toBeNull();

    // Explicitly clearing the key or baseUrl in draft must NOT silently fall back to saved values
    const clearedDraft = buildConnectionTestParams({
      engineKey: "codex",
      profileName: "OpenAI Primary",
      configDraft: 'model = "gpt-5.4"\n',
      authDraft: '{"OPENAI_API_KEY": ""}',
      configDirty: true,
      authDirty: true,
    });
    expect(clearedDraft.apiKey).toBe("");
    expect(clearedDraft.profileName).toBeNull();
    expect(clearedDraft.baseUrl).toBe("");

    const maskedDraft = buildConnectionTestParams({
      engineKey: "gemini",
      profileName: "Google AI Studio",
      configDraft: '{"model":{"name":"gemini-2.5-pro"}}',
      authDraft: `GEMINI_API_KEY=AIzaSy${MASK_PLACEHOLDER}5566\n`,
      configDirty: false,
      authDirty: true,
    });
    expect(maskedDraft.apiKey).toBeNull();
    expect(maskedDraft.profileName).toBe("Google AI Studio");

    const claudeApiKey = buildConnectionTestParams({
      engineKey: "claude",
      profileName: "Anthropic Direct",
      configDraft: JSON.stringify({
        env: {
          ANTHROPIC_BASE_URL: "https://api.anthropic.com",
          ANTHROPIC_API_KEY: "sk-ant-legacy",
          ANTHROPIC_MODEL: "claude-sonnet-4-5",
        },
      }),
      authDraft: "{}",
      configDirty: true,
      authDirty: false,
    });
    expect(claudeApiKey).toEqual({
      engine: "claude",
      baseUrl: "https://api.anthropic.com",
      apiKey: "sk-ant-legacy",
      model: "claude-sonnet-4-5",
      profileName: "Anthropic Direct",
      authHeader: "x-api-key",
    });

    const claudeBearer = buildConnectionTestParams({
      engineKey: "claude",
      profileName: "OpenRouter Claude",
      configDraft: JSON.stringify({
        env: {
          ANTHROPIC_BASE_URL: "https://openrouter.ai/api",
          ANTHROPIC_AUTH_TOKEN: "sk-or-bearer",
          ANTHROPIC_API_KEY: "sk-ant-lower-priority",
        },
      }),
      authDraft: "{}",
      configDirty: true,
      authDirty: false,
    });
    expect(claudeBearer.apiKey).toBe("sk-or-bearer");
    expect(claudeBearer.authHeader).toBe("bearer");

    const qwen = buildConnectionTestParams({
      engineKey: "qwen",
      profileName: "DashScope Coder",
      configDraft: '{"model":{"name":"qwen3-coder-plus"}}',
      authDraft: "OPENAI_API_KEY=sk-qwen-new\nOPENAI_BASE_URL=https://dashscope.aliyuncs.com/compatible-mode/v1\n",
      configDirty: false,
      authDirty: true,
    });
    expect(qwen.apiKey).toBe("sk-qwen-new");
    expect(qwen.baseUrl).toBe("https://dashscope.aliyuncs.com/compatible-mode/v1");

    // Clearing Base URL in Gemini/Qwen .env (authDirty = true, configDirty = false) must send "" rather than null
    const geminiClearedUrl = buildConnectionTestParams({
      engineKey: "gemini",
      profileName: "Google AI Studio",
      configDraft: '{"model":{"name":"gemini-2.5-pro"}}',
      authDraft: "GEMINI_API_KEY=\n",
      configDirty: false,
      authDirty: true,
    });
    expect(geminiClearedUrl.baseUrl).toBe("");
    expect(geminiClearedUrl.apiKey).toBe("");

    // OpenCode OAuth `access` / `api_key` in auth.json + editing opencode.json keeps saved key lookup
    const opencodeOauth = buildConnectionTestParams({
      engineKey: "opencode",
      profileName: "OpenRouter Multi",
      configDraft: JSON.stringify({
        model: "openai/gpt-5.4",
        provider: {
          openai: { options: { baseURL: "https://api.openai.com/v1/responses" } },
        },
      }),
      authDraft: JSON.stringify({
        openai: { type: "oauth", access: "eyJ-oauth-token-12345" },
      }),
      configDirty: true,
      authDirty: false,
    });
    expect(opencodeOauth.baseUrl).toBe("https://api.openai.com/v1/responses");
    expect(opencodeOauth.apiKey).toBeNull();
    expect(opencodeOauth.profileName).toBe("OpenRouter Multi");
  });

  it("normalizes /chat/completions, /responses, and OpenCode native Gemini URLs", async () => {
    const chatComp = await api.testConnection({
      engine: "codex",
      baseUrl: "https://api.openai.com/v1/chat/completions",
      profileName: "OpenAI Primary",
    });
    expect(chatComp.ok).toBe(true);
    expect(chatComp.endpoint).toBe("https://api.openai.com/v1/models");

    const ocGemini = await api.testConnection({
      engine: "opencode",
      baseUrl: "https://generativelanguage.googleapis.com/v1beta",
      apiKey: "AIzaSyTest",
    });
    expect(ocGemini.ok).toBe(true);
    expect(ocGemini.endpoint).toBe("https://generativelanguage.googleapis.com/v1beta/models");
  });
});

describe("v2.1 update check", () => {
  it("returns platform-appropriate upgrade commands", async () => {
    const prevOs = await api.getMockOs();
    try {
      await api.setMockOs("macos");
      const mac = await api.checkUpdate();
      expect(mac.currentVersion).toBeTruthy();
      expect(mac.latestVersion).toBeTruthy();
      expect(mac.upgradeCommand).toContain("brew upgrade --cask profile-isolator");

      await api.setMockOs("windows");
      const win = await api.checkUpdate();
      expect(win.upgradeCommand).toBe("scoop update; scoop update profile-isolator");

      await api.setMockOs("linux");
      const lin = await api.checkUpdate();
      expect(lin.upgradeCommand).toBeNull();
    } finally {
      await api.setMockOs(prevOs);
    }
  });
});

describe("v2.1 backup & migration mock round-trip", () => {
  it("exports encrypted backup, enforces passphrase, and restores skipped vs overwritten profiles", async () => {
    const savePath = await api.pickBackupSavePath("test-enc.json");
    expect(savePath).toBe("~/Downloads/test-enc.json");

    await expect(api.exportBackup(savePath!, "encrypted", "short")).rejects.toThrow();
    await expect(api.exportBackup(savePath!, "encrypted", "        ")).rejects.toThrow();

    const exported = await api.exportBackup(savePath!, "encrypted", "correct-horse-99");
    expect(exported.mode).toBe("encrypted");
    expect(exported.profileCount).toBeGreaterThan(0);
    expect(exported.bytes).toBeGreaterThan(0);

    expect(await api.pickBackupOpenPath()).toBe(savePath);

    const locked = await api.inspectBackup(savePath!);
    expect(locked.needsPassphrase).toBe(true);
    expect(locked.profileCount).toBe(exported.profileCount);
    expect(locked.conflicts).toEqual([]);

    await expect(api.inspectBackup(savePath!, "wrong-passphrase")).rejects.toThrow();

    const unlocked = await api.inspectBackup(savePath!, "correct-horse-99");
    expect(unlocked.needsPassphrase).toBe(false);
    expect(unlocked.conflicts.length).toBe(exported.profileCount);

    const origAuth = await api.readFile("qwen", "DashScope Coder", "auth");
    await api.deleteProfile("qwen", "DashScope Coder");
    try {
      const skippedRes = await api.importBackup(savePath!, "skip", "correct-horse-99");
      expect(skippedRes.imported).toBe(1);
      expect(skippedRes.overwritten).toBe(0);
      expect(skippedRes.skipped).toBe(exported.profileCount - 1);

      const restoredAuth = await api.readFile("qwen", "DashScope Coder", "auth");
      expect(restoredAuth).toBe(origAuth);
    } finally {
      const qwenList = await api.listProfiles("qwen");
      if (!qwenList.some((p) => p.name === "DashScope Coder")) {
        await api.createProfile("qwen", "DashScope Coder", false, true);
        await api.saveFile("qwen", "DashScope Coder", "auth", origAuth);
      }
    }
  });

  it("strips placeholders for newly imported redacted profiles and merges mixed config+secret updates on overwrite", async () => {
    const savePath = await api.pickBackupSavePath("test-redacted.json");
    const exported = await api.exportBackup(savePath!, "redacted");
    expect(exported.mode).toBe("redacted");

    const inspected = await api.inspectBackup(savePath!);
    expect(inspected.needsPassphrase).toBe(false);

    const beforeAuth = await api.readFile("codex", "OpenAI Primary", "auth");
    const beforeClaudeCfg = await api.readFile("claude", "Anthropic Direct", "config");
    const beforeGeminiCfg = await api.readFile("gemini", "Google AI Studio", "config");
    const beforeGeminiAuth = await api.readFile("gemini", "Google AI Studio", "auth");
    try {
      // 1. Delete Gemini profile so redacted import creates it fresh -> must strip masked key & report hasAuth === false
      await api.deleteProfile("gemini", "Google AI Studio");
      // 2. Edit Claude model locally before overwrite -> overwrite must restore backup's model while keeping real token
      const driftedClaude = beforeClaudeCfg.replace("claude-sonnet-4-5", "claude-3-haiku");
      await api.saveFile("claude", "Anthropic Direct", "config", driftedClaude);

      const res = await api.importBackup(savePath!, "overwrite");
      expect(res.imported).toBe(1);
      expect(res.overwritten).toBe(exported.profileCount - 1);

      const geminiProfiles = await api.listProfiles("gemini");
      const freshGem = geminiProfiles.find((p) => p.name === "Google AI Studio");
      expect(freshGem?.hasAuth).toBe(false);
      const freshGemAuth = await api.readFile("gemini", "Google AI Studio", "auth");
      expect(freshGemAuth).not.toContain(MASK_PLACEHOLDER);

      const afterAuth = await api.readFile("codex", "OpenAI Primary", "auth");
      const afterClaudeCfg = await api.readFile("claude", "Anthropic Direct", "config");
      expect(afterAuth).toBe(beforeAuth);
      expect(afterAuth).not.toContain(MASK_PLACEHOLDER);
      expect(afterClaudeCfg).toBe(beforeClaudeCfg);
      expect(afterClaudeCfg).not.toContain(MASK_PLACEHOLDER);
    } finally {
      const gemList = await api.listProfiles("gemini");
      if (!gemList.some((p) => p.name === "Google AI Studio")) {
        await api.createProfile("gemini", "Google AI Studio", false, true);
      }
      await api.saveFile("gemini", "Google AI Studio", "config", beforeGeminiCfg);
      await api.saveFile("gemini", "Google AI Studio", "auth", beforeGeminiAuth);
      await api.saveFile("codex", "OpenAI Primary", "auth", beforeAuth);
      await api.saveFile("claude", "Anthropic Direct", "config", beforeClaudeCfg);
    }

    await expect(api.refreshTray()).resolves.toBeUndefined();
  });
});

describe("i18n EN/ZH parity (keys & interpolation placeholders)", () => {
  it("has identical leaf keys and matching {placeholder} sets", () => {
    const enEntries = collectLeafEntries(en as unknown as Record<string, unknown>);
    const zhEntries = collectLeafEntries(zh as unknown as Record<string, unknown>);
    expect(zhEntries.map(([k]) => k)).toEqual(enEntries.map(([k]) => k));

    const zhMap = new Map(zhEntries);
    const v21KeyPrefixes = [
      "nav.updateAvailable",
      "inspector.testConnection",
      "settings.behaviorTitle",
      "settings.closeToTray",
      "settings.checkUpdates",
      "settings.checkingUpdates",
      "settings.upToDate",
      "settings.updateCheck",
      "settings.updateAvailable",
      "settings.copyUpgrade",
      "settings.upgradeCmd",
      "settings.viewRelease",
      "settings.backup",
    ];
    for (const [key, enVal] of enEntries) {
      const zhVal = zhMap.get(key) ?? "";
      const enVars = extractPlaceholders(enVal);
      const zhVars = extractPlaceholders(zhVal);
      if (v21KeyPrefixes.some((p) => key.startsWith(p))) {
        expect(zhVars, `placeholder mismatch for ${key}`).toEqual(enVars);
      } else {
        for (const token of zhVars) {
          expect(enVars, `unexpected placeholder ${token} in zh.${key}`).toContain(token);
        }
      }
    }
  });
});
