import { describe, expect, it } from "vitest";
import {
  applyPresetToDrafts,
  buildFilesFromPreset,
  checkMaskedSaveGuard,
  containsMaskedSecretPlaceholder,
  getPresetsForEngine,
  isPresetActive,
  maskSecretTextLocal,
  maskSecretValue,
  parseClaudeConfig,
  parseCodexAuth,
  parseCodexConfig,
  parseEnvFile,
  parseGeminiConfig,
  parseOpenCodeConfig,
  parseQwenConfig,
  patchClaudeConfig,
  patchCodexAuth,
  patchCodexConfig,
  patchEnvFile,
  patchGeminiEnv,
  patchGeminiSettings,
  patchOpenCodeAuth,
  patchOpenCodeConfig,
  patchQwenEnv,
  patchQwenSettings,
  stripJsonComments,
  validateEnvLocal,
  validateFileLocal,
  validateJsonLocal,
  validateTomlLocal,
} from "../parsers";

describe("TOML parser, patcher & validator (Codex)", () => {
  const sampleToml = [
    "# Top comment",
    'model_provider = "openai"',
    'model = "gpt-5.4"',
    'model_reasoning_effort = "high"',
    "",
    "[model_providers.openai]",
    'name = "OpenAI"',
    'wire_api = "responses"',
    'base_url = "https://api.openai.com/v1"',
    "",
  ].join("\n");

  it("parses Codex config.toml fields accurately", () => {
    const parsed = parseCodexConfig(sampleToml);
    expect(parsed).toEqual({
      model: "gpt-5.4",
      modelProvider: "openai",
      providerName: "OpenAI",
      baseUrl: "https://api.openai.com/v1",
      wireApi: "responses",
      reasoningEffort: "high",
      authCredentialsStore: "",
    });
  });

  it("parses, preserves, and defaults cli_auth_credentials_store = \"file\" for Codex configs", () => {
    const withFileStore = `cli_auth_credentials_store = "file"\n${sampleToml}`;
    expect(parseCodexConfig(withFileStore).authCredentialsStore).toBe("file");

    // Patching unrelated fields preserves cli_auth_credentials_store = "file"
    const updatedModel = patchCodexConfig(withFileStore, { model: "gpt-5.4-mini" });
    expect(updatedModel).toContain('cli_auth_credentials_store = "file"');
    expect(parseCodexConfig(updatedModel).authCredentialsStore).toBe("file");

    // Fresh empty stub defaults to cli_auth_credentials_store = "file"
    const freshStub = patchCodexConfig("", { model: "gpt-5.4" });
    expect(freshStub).toContain('cli_auth_credentials_store = "file"');
    expect(parseCodexConfig(freshStub).authCredentialsStore).toBe("file");

    // Can toggle from keyring to file and clear back out
    const fromKeyring = 'cli_auth_credentials_store = "keyring"\nmodel = "gpt-5.4"\n';
    expect(parseCodexConfig(fromKeyring).authCredentialsStore).toBe("keyring");
    const fixedToFile = patchCodexConfig(fromKeyring, { authCredentialsStore: "file" });
    expect(parseCodexConfig(fixedToFile).authCredentialsStore).toBe("file");
    const cleared = patchCodexConfig(fixedToFile, { authCredentialsStore: "" });
    expect(cleared).not.toContain("cli_auth_credentials_store");

    // Codex preset builder includes cli_auth_credentials_store = "file"
    const codexPreset = getPresetsForEngine("codex")[0];
    const presetFiles = buildFilesFromPreset("codex", codexPreset);
    expect(presetFiles.config).toContain('cli_auth_credentials_store = "file"');
  });

  it("patches Codex config while preserving comments and updating provider table", () => {
    const patched = patchCodexConfig(sampleToml, {
      model: "deepseek-reasoner",
      modelProvider: "deepseek",
      providerName: "DeepSeek",
      baseUrl: "https://api.deepseek.com/v1",
      wireApi: "chat",
    });
    expect(patched).toContain("# Top comment");
    expect(patched).toContain("[model_providers.deepseek]");
    const reparsed = parseCodexConfig(patched);
    expect(reparsed.model).toBe("deepseek-reasoner");
    expect(reparsed.modelProvider).toBe("deepseek");
    expect(reparsed.wireApi).toBe("chat");
    expect(reparsed.baseUrl).toBe("https://api.deepseek.com/v1");
  });

  it("validates valid and malformed TOML", () => {
    expect(validateTomlLocal(sampleToml).valid).toBe(true);
    expect(validateTomlLocal('arr = [\n  "a",\n  "b"\n]\n').valid).toBe(true);
    expect(validateTomlLocal("[unclosed").valid).toBe(false);
    expect(validateTomlLocal('model = "unterminated').valid).toBe(false);
    expect(validateTomlLocal("not_an_assignment").valid).toBe(false);
    expect(validateTomlLocal('arr = ["a"').valid).toBe(false);
  });
});

describe("JSON & JSONC parser, patchers & validator (Codex auth, Claude, OpenCode)", () => {
  it("strips // line comments, /* block comments */, and trailing commas while preserving URLs", () => {
    const jsonc = `{
      // OpenCode JSONC config
      "$schema": "https://opencode.ai/config.json",
      /* Multi-line
         comment */
      "model": "anthropic/claude-sonnet-4-5",
      "provider": {
        "anthropic": {
          "options": {
            "baseURL": "https://api.anthropic.com", // inline comment
          },
        },
      },
    }`;
    const stripped = stripJsonComments(jsonc);
    const parsed = JSON.parse(stripped) as Record<string, unknown>;
    expect(parsed.$schema).toBe("https://opencode.ai/config.json");
    expect(parsed.model).toBe("anthropic/claude-sonnet-4-5");
    expect(validateJsonLocal(jsonc, true).valid).toBe(true);
    expect(validateJsonLocal(jsonc, false).valid).toBe(false);
  });

  it("parses and patches Codex auth.json", () => {
    const next = patchCodexAuth("{}", "sk-proj-test1234567890");
    expect(parseCodexAuth(next).apiKey).toBe("sk-proj-test1234567890");
  });

  it("parses and patches Claude settings.json while keeping unrelated keys", () => {
    const initial = JSON.stringify({
      env: {
        ANTHROPIC_BASE_URL: "https://api.anthropic.com",
        ANTHROPIC_AUTH_TOKEN: "sk-ant-keep-me-1234567890",
        ANTHROPIC_MODEL: "claude-sonnet-4-5",
      },
      permissions: { allow: ["Bash(git status)"] },
    });
    const patched = patchClaudeConfig(initial, { model: "claude-opus-4-1" });
    const parsed = parseClaudeConfig(patched);
    expect(parsed.model).toBe("claude-opus-4-1");
    expect(parsed.authToken).toBe("sk-ant-keep-me-1234567890");
    expect(JSON.parse(patched).permissions.allow).toEqual(["Bash(git status)"]);
  });

  it("parses and patches OpenCode JSONC config and auth.json", () => {
    const cfg = `// comment\n{\n  "model": "openrouter/anthropic/claude-sonnet-4.5",\n  "provider": { "openrouter": { "options": { "baseURL": "https://openrouter.ai/api/v1" } } }\n}\n`;
    const auth = patchOpenCodeAuth("{}", "openrouter", "sk-or-secret-12345678");
    const parsed = parseOpenCodeConfig(cfg, auth);
    expect(parsed.providerId).toBe("openrouter");
    expect(parsed.baseUrl).toBe("https://openrouter.ai/api/v1");
    expect(parsed.apiKey).toBe("sk-or-secret-12345678");

    const updatedCfg = patchOpenCodeConfig(cfg, { baseUrl: "https://relay.example.com/v1" });
    expect(parseOpenCodeConfig(updatedCfg, auth).baseUrl).toBe("https://relay.example.com/v1");
  });
});

describe(".env parser, patchers & validator (Gemini CLI & Qwen Code)", () => {
  it("parses export prefixes, quotes, and ignores comments", () => {
    const env = parseEnvFile(
      '# Comment\nexport GEMINI_API_KEY="AIzaSySecret123456"\nGOOGLE_GEMINI_BASE_URL=https://proxy.dev\n'
    );
    expect(env.GEMINI_API_KEY).toBe("AIzaSySecret123456");
    expect(env.GOOGLE_GEMINI_BASE_URL).toBe("https://proxy.dev");
  });

  it("patches commented lines, keeps required empty keys, and quotes special characters", () => {
    const text = "GEMINI_API_KEY=\n# GOOGLE_GEMINI_BASE_URL=\n";
    const patched = patchEnvFile(
      text,
      {
        GEMINI_API_KEY: "",
        GOOGLE_GEMINI_BASE_URL: "https://proxy.dev/v1 #test",
      },
      { keepEmptyKeys: ["GEMINI_API_KEY"] }
    );
    expect(patched).toContain("GEMINI_API_KEY=");
    expect(patched).toContain('GOOGLE_GEMINI_BASE_URL="https://proxy.dev/v1 #test"');
  });

  it("parses and patches Gemini and Qwen configs cleanly (including Qwen keyVar switch)", () => {
    const gemSettings = patchGeminiSettings("{}", "gemini-2.5-pro");
    const gemEnv = patchGeminiEnv("GEMINI_API_KEY=\n", {
      apiKey: "AIzaSyKeepThisKey9999",
      baseUrl: "https://gemini.relay.dev",
    });
    expect(parseGeminiConfig(gemSettings, gemEnv)).toEqual({
      model: "gemini-2.5-pro",
      baseUrl: "https://gemini.relay.dev",
      apiKey: "AIzaSyKeepThisKey9999",
    });

    const qwenSettings = patchQwenSettings("{}", "qwen3-coder-plus");
    const qwenEnv1 = patchQwenEnv("DASHSCOPE_API_KEY=\n", {
      apiKey: "sk-dash-1234567890",
      baseUrl: "https://dashscope.aliyuncs.com/compatible-mode/v1",
      keyVar: "DASHSCOPE_API_KEY",
    });
    const qwenEnv2 = patchQwenEnv(qwenEnv1, { keyVar: "OPENAI_API_KEY" });
    const parsedQwen = parseQwenConfig(qwenSettings, qwenEnv2);
    expect(parsedQwen.keyVar).toBe("OPENAI_API_KEY");
    expect(parsedQwen.apiKey).toBe("sk-dash-1234567890");
    expect(qwenEnv2).not.toContain("DASHSCOPE_API_KEY=");
  });

  it("validates .env syntax and dispatches validateFileLocal per engine", () => {
    expect(validateEnvLocal("GEMINI_API_KEY=abc\n# note\n").valid).toBe(true);
    expect(validateEnvLocal("MISSING_EQUALS").valid).toBe(false);
    expect(validateEnvLocal("1BAD_NAME=123").valid).toBe(false);
    expect(validateEnvLocal('GEMINI_API_KEY="unterminated').valid).toBe(false);

    expect(validateFileLocal("codex", "config", 'model = "gpt-5.4"\n').format).toBe("toml");
    expect(validateFileLocal("gemini", "auth", "GEMINI_API_KEY=abc\n").format).toBe("env");
    expect(validateFileLocal("qwen", "auth", "DASHSCOPE_API_KEY=abc\n").format).toBe("env");
    expect(validateFileLocal("opencode", "config", "// comment\n{}\n").valid).toBe(true);
  });
});

describe("Provider presets preserve entered API keys & match active config across all 5 CLIs", () => {
  it("preserves Codex API key when switching presets", () => {
    const presets = getPresetsForEngine("codex");
    const auth = patchCodexAuth("{}", "sk-proj-preserve-codex-9999");
    const res = applyPresetToDrafts("codex", presets[1], "", auth);
    expect(parseCodexAuth(res.authDraft).apiKey).toBe("sk-proj-preserve-codex-9999");
    expect(isPresetActive("codex", presets[1], res.configDraft, res.authDraft)).toBe(true);
    expect(isPresetActive("codex", presets[0], res.configDraft, res.authDraft)).toBe(false);
  });

  it("preserves Claude ANTHROPIC_AUTH_TOKEN when switching presets", () => {
    const presets = getPresetsForEngine("claude");
    const cfg = patchClaudeConfig("{}", {
      authToken: "sk-ant-preserve-claude-8888",
      baseUrl: "https://api.anthropic.com",
    });
    const res = applyPresetToDrafts("claude", presets[2], cfg, "{}");
    const parsed = parseClaudeConfig(res.configDraft);
    expect(parsed.authToken).toBe("sk-ant-preserve-claude-8888");
    expect(parsed.baseUrl).toBe("https://api.deepseek.com/anthropic");
    expect(isPresetActive("claude", presets[2], res.configDraft, res.authDraft)).toBe(true);
  });

  it("preserves Gemini GEMINI_API_KEY when switching presets", () => {
    const presets = getPresetsForEngine("gemini");
    const env = "GEMINI_API_KEY=AIzaSyPreserveGemini7777\n";
    const res = applyPresetToDrafts("gemini", presets[1], "{}", env);
    expect(parseGeminiConfig(res.configDraft, res.authDraft).apiKey).toBe(
      "AIzaSyPreserveGemini7777"
    );
    expect(isPresetActive("gemini", presets[1], res.configDraft, res.authDraft)).toBe(true);
  });

  it("preserves OpenCode provider key when switching presets", () => {
    const presets = getPresetsForEngine("opencode");
    const cfg = patchOpenCodeConfig("{}", {
      providerId: "anthropic",
      model: "anthropic/claude-sonnet-4-5",
    });
    const auth = patchOpenCodeAuth("{}", "anthropic", "sk-ant-preserve-opencode-6666");
    const openRouterPreset = presets.find((p) => p.id === "opencode-openrouter")!;
    const res = applyPresetToDrafts("opencode", openRouterPreset, cfg, auth);
    expect(parseOpenCodeConfig(res.configDraft, res.authDraft).apiKey).toBe(
      "sk-ant-preserve-opencode-6666"
    );
    expect(isPresetActive("opencode", openRouterPreset, res.configDraft, res.authDraft)).toBe(true);
  });

  it("preserves Qwen API key even when preset switches DASHSCOPE_API_KEY -> OPENAI_API_KEY", () => {
    const presets = getPresetsForEngine("qwen");
    const env = "DASHSCOPE_API_KEY=sk-dash-preserve-qwen-5555\n";
    const openRouterPreset = presets.find((p) => p.id === "qwen-openrouter")!;
    const res = applyPresetToDrafts("qwen", openRouterPreset, "{}", env);
    const parsed = parseQwenConfig(res.configDraft, res.authDraft);
    expect(parsed.apiKey).toBe("sk-dash-preserve-qwen-5555");
    expect(parsed.keyVar).toBe("OPENAI_API_KEY");
    expect(isPresetActive("qwen", openRouterPreset, res.configDraft, res.authDraft)).toBe(true);
  });

  it("buildFilesFromPreset creates valid initial files for all 5 CLIs", () => {
    for (const eng of ["codex", "claude", "gemini", "opencode", "qwen"] as const) {
      const preset = getPresetsForEngine(eng)[0];
      const files = buildFilesFromPreset(eng, preset);
      expect(files.config).toBeTruthy();
      expect(validateFileLocal(eng, "config", files.config!).valid).toBe(true);
      if (files.auth) {
        expect(validateFileLocal(eng, "auth", files.auth).valid).toBe(true);
      }
    }
  });
});

describe("Secret masking & masked-placeholder overwrite guard across all 5 CLIs", () => {
  it("masks secrets cleanly across JSON, TOML, and .env", () => {
    expect(maskSecretValue("sk-proj-1234567890abcd")).toBe("sk-pro••••••••abcd");
    expect(maskSecretValue("short")).toBe("••••••••");
    expect(maskSecretValue("")).toBe("");

    const maskedCodex = maskSecretTextLocal(
      "codex",
      '{\n  "OPENAI_API_KEY": "sk-proj-demo9a8b7c6d5e4f3a2b1c0d"\n}\n'
    );
    expect(maskedCodex).toContain("sk-pro••••••••1c0d");
    expect(maskedCodex).not.toContain("demo9a8b7c6d5e4f");

    const maskedClaude = maskSecretTextLocal(
      "claude",
      '{\n  "env": { "ANTHROPIC_AUTH_TOKEN": "sk-ant-api03-1122334455667788" }\n}\n'
    );
    expect(maskedClaude).toContain("sk-ant••••••••7788");

    const maskedGemini = maskSecretTextLocal(
      "gemini",
      "GEMINI_API_KEY=AIzaSyDemo8899aabbccddeeff112233\n"
    );
    expect(maskedGemini).toContain("AIzaSy••••••••2233");

    const maskedOpenCode = maskSecretTextLocal(
      "opencode",
      '{\n  "anthropic": { "type": "api", "key": "sk-ant-oc-554433221100aabb" }\n}\n'
    );
    expect(maskedOpenCode).toContain("sk-ant••••••••aabb");

    const maskedQwen = maskSecretTextLocal(
      "qwen",
      "DASHSCOPE_API_KEY=sk-dash-11223344556677889900\n"
    );
    expect(maskedQwen).toContain("sk-das••••••••9900");
  });

  it("blocks saving when raw masked mode is active OR masked placeholder would overwrite real secret across all 5 CLIs", () => {
    // 1. Codex auth.json
    const codexSaved = '{"OPENAI_API_KEY": "sk-proj-real-secret-9999"}';
    const codexMasked = maskSecretTextLocal("codex", codexSaved);
    expect(containsMaskedSecretPlaceholder(codexMasked)).toBe(true);
    expect(
      checkMaskedSaveGuard({
        engineKey: "codex",
        inspectorMode: "raw",
        maskSecrets: true,
        rawFile: "auth",
        configDirty: false,
        authDirty: true,
        configDraft: "",
        configSaved: "",
        authDraft: codexSaved + "\n",
        authSaved: codexSaved,
      })
    ).toBe("auth");
    // Even if user turns off masking and accidentally pastes masked bullets:
    expect(
      checkMaskedSaveGuard({
        engineKey: "codex",
        inspectorMode: "visual",
        maskSecrets: false,
        rawFile: "auth",
        configDirty: false,
        authDirty: true,
        configDraft: "",
        configSaved: "",
        authDraft: codexMasked,
        authSaved: codexSaved,
      })
    ).toBe("auth");

    // 2. Claude settings.json (config)
    const claudeSaved = '{"env":{"ANTHROPIC_AUTH_TOKEN":"sk-ant-real-token-123456"}}';
    const claudeMasked = maskSecretTextLocal("claude", claudeSaved);
    expect(
      checkMaskedSaveGuard({
        engineKey: "claude",
        inspectorMode: "raw",
        maskSecrets: true,
        rawFile: "config",
        configDirty: true,
        authDirty: false,
        configDraft: claudeSaved + "\n",
        configSaved: claudeSaved,
        authDraft: "{}",
        authSaved: "{}",
      })
    ).toBe("config");
    expect(
      checkMaskedSaveGuard({
        engineKey: "claude",
        inspectorMode: "visual",
        maskSecrets: false,
        rawFile: "config",
        configDirty: true,
        authDirty: false,
        configDraft: claudeMasked,
        configSaved: claudeSaved,
        authDraft: "{}",
        authSaved: "{}",
      })
    ).toBe("config");

    // 3. Gemini .env (auth)
    const geminiSaved = "GEMINI_API_KEY=AIzaSyRealSecretKey9999\n";
    const geminiMasked = maskSecretTextLocal("gemini", geminiSaved);
    expect(
      checkMaskedSaveGuard({
        engineKey: "gemini",
        inspectorMode: "visual",
        maskSecrets: false,
        rawFile: "auth",
        configDirty: false,
        authDirty: true,
        configDraft: "{}",
        configSaved: "{}",
        authDraft: geminiMasked,
        authSaved: geminiSaved,
      })
    ).toBe("auth");

    // 4. OpenCode auth.json (auth)
    const ocSaved = '{"anthropic":{"type":"api","key":"sk-ant-oc-realsecret1234"}}';
    const ocMasked = maskSecretTextLocal("opencode", ocSaved);
    expect(
      checkMaskedSaveGuard({
        engineKey: "opencode",
        inspectorMode: "raw",
        maskSecrets: false,
        rawFile: "auth",
        configDirty: false,
        authDirty: true,
        configDraft: "{}",
        configSaved: "{}",
        authDraft: ocMasked,
        authSaved: ocSaved,
      })
    ).toBe("auth");

    // 5. Qwen .env (auth)
    const qwenSaved = "DASHSCOPE_API_KEY=sk-dash-real-key-987654321\n";
    const qwenMasked = maskSecretTextLocal("qwen", qwenSaved);
    expect(
      checkMaskedSaveGuard({
        engineKey: "qwen",
        inspectorMode: "raw",
        maskSecrets: false,
        rawFile: "auth",
        configDirty: false,
        authDirty: true,
        configDraft: "{}",
        configSaved: "{}",
        authDraft: qwenMasked,
        authSaved: qwenSaved,
      })
    ).toBe("auth");

    // Legitimate unmasked secret update is allowed
    expect(
      checkMaskedSaveGuard({
        engineKey: "codex",
        inspectorMode: "visual",
        maskSecrets: true,
        rawFile: "config",
        configDirty: false,
        authDirty: true,
        configDraft: "",
        configSaved: "",
        authDraft: '{"OPENAI_API_KEY": "sk-proj-brand-new-real-key"}',
        authSaved: codexSaved,
      })
    ).toBeNull();
  });
});
