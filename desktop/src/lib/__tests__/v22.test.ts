import { describe, expect, it } from "vitest";
import { buildConnectionTestParams } from "../../components/inspector/ProfileInspectorDrawer";
import { prefixOpenCodeModels } from "../../components/inspector/forms/OpenCodeForm";
import { en } from "../../i18n/en";
import { zh } from "../../i18n/zh";
import type { BatchTestEntry } from "../../types/api";
import {
  filterBatchResultsForProfiles,
  isMissingKeyResult,
  summarizeBatchResults,
} from "../../hooks/useBatchTest";
import { api } from "../api";
import {
  buildIsolatedLaunchCommand,
  buildShellCommand,
  quoteCmd,
  quotePowerShell,
} from "../shellCommand";
import {
  isReservedEnvKey,
  isSensitiveEnvEntry,
  isSensitiveEnvKey,
  MAX_ENV_KEY_LEN,
  MAX_ENV_VAL_LEN,
  MAX_EXTRA_ENV_ENTRIES,
  MAX_NOTE_LENGTH,
  normalizeEnvEntries,
  RESERVED_ENV_KEYS,
  URL_CREDENTIALS_RE,
  validateEnvEntries,
  validateEnvKey,
  validateProfileNote,
} from "../validation";

const CODEX_ENGINE = {
  key: "codex",
  homeEnv: "CODEX_HOME",
  commandNames: ["codex"],
};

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

describe("v2.2 env var & note validation", () => {
  it("exports the exact 33 reserved env keys and blocks LD_/DYLD_ prefixes", () => {
    expect(RESERVED_ENV_KEYS).toHaveLength(33);
    expect(RESERVED_ENV_KEYS).toEqual([
      "CODEX_HOME",
      "CLAUDE_CONFIG_DIR",
      "GEMINI_CLI_HOME",
      "OPENCODE_CONFIG_DIR",
      "QWEN_HOME",
      "XDG_CONFIG_HOME",
      "XDG_DATA_HOME",
      "XDG_STATE_HOME",
      "XDG_CACHE_HOME",
      "OPENCODE_DB",
      "OPENCODE_CONFIG",
      "OPENCODE_CONFIG_CONTENT",
      "GEMINI_CLI_SYSTEM_SETTINGS_PATH",
      "QWEN_CODE_SYSTEM_SETTINGS_PATH",
      "CODEX_PROFILES_ROOT",
      "CODEX_SHARED_HOME",
      "CLAUDE_PROFILES_ROOT",
      "CLAUDE_SHARED_HOME",
      "GEMINI_PROFILES_ROOT",
      "GEMINI_SHARED_HOME",
      "OPENCODE_PROFILES_ROOT",
      "OPENCODE_SHARED_HOME",
      "QWEN_PROFILES_ROOT",
      "QWEN_SHARED_HOME",
      "HOME",
      "USERPROFILE",
      "BASH_ENV",
      "ENV",
      "ZDOTDIR",
      "PROMPT_COMMAND",
      "IFS",
      "COMSPEC",
      "PYTHONSTARTUP",
    ]);

    for (const prefixed of [
      "LD_PRELOAD",
      "ld_library_path",
      "DYLD_INSERT_LIBRARIES",
      "dyld_framework_path",
    ]) {
      expect(isReservedEnvKey(prefixed), prefixed).toBe(true);
      expect(validateEnvKey(prefixed), prefixed).toBe("reserved");
    }

    for (const allowed of ["NODE_OPTIONS", "NODE_EXTRA_CA_CERTS", "SSL_CERT_FILE", "LD", "DYLD"]) {
      expect(isReservedEnvKey(allowed), allowed).toBe(false);
      expect(validateEnvKey(allowed), allowed).toBeNull();
    }
  });

  it("validates single env keys for syntax, emptiness, length, and case-insensitive reservation", () => {
    expect(MAX_EXTRA_ENV_ENTRIES).toBe(100);
    expect(MAX_ENV_KEY_LEN).toBe(128);
    expect(MAX_ENV_VAL_LEN).toBe(8192);

    expect(validateEnvKey("HTTPS_PROXY")).toBeNull();
    expect(validateEnvKey("_PRIVATE_1")).toBeNull();
    expect(validateEnvKey("http_proxy")).toBeNull();
    expect(validateEnvKey("  NO_PROXY  ")).toBeNull();
    expect(validateEnvKey("A".repeat(128))).toBeNull();
    expect(validateEnvKey("A".repeat(129))).toBe("too_long");

    expect(validateEnvKey("")).toBe("empty");
    expect(validateEnvKey("   ")).toBe("empty");

    for (const bad of ["1ABC", "FOO-BAR", "FOO BAR", "A=B", "A$B", "A.B", "A;B", "FOO\nBAR", "FOO\x1b"]) {
      expect(validateEnvKey(bad)).toBe("invalid");
    }

    for (const reserved of RESERVED_ENV_KEYS) {
      expect(validateEnvKey(reserved)).toBe("reserved");
      expect(validateEnvKey(reserved.toLowerCase())).toBe("reserved");
    }
  });

  it("validates env entry lists with field-level targets, caps, and C0/C1 control chars", () => {
    expect(
      validateEnvEntries([
        { key: "HTTPS_PROXY", value: "http://127.0.0.1:7890" },
        { key: "", value: "" },
        { key: "   ", value: "   " },
        { key: "EMPTY_VAL", value: "" },
        { key: "MAX_VAL", value: "x".repeat(8192) },
      ])
    ).toBeNull();

    expect(validateEnvEntries([{ key: "", value: "orphan" }])).toEqual({
      code: "missing_key",
      index: 0,
      key: "",
      field: "key",
    });

    expect(validateEnvEntries([{ key: "BAD-KEY", value: "1" }])).toEqual({
      code: "invalid_key",
      index: 0,
      key: "BAD-KEY",
      field: "key",
    });

    expect(validateEnvEntries([{ key: "K".repeat(129), value: "1" }])).toEqual({
      code: "key_too_long",
      index: 0,
      key: "K".repeat(129),
      field: "key",
    });

    expect(validateEnvEntries([{ key: "XDG_DATA_HOME", value: "/tmp" }])).toEqual({
      code: "reserved_key",
      index: 0,
      key: "XDG_DATA_HOME",
      field: "key",
    });

    expect(validateEnvEntries([{ key: "LD_PRELOAD", value: "/tmp/x.so" }])).toEqual({
      code: "reserved_key",
      index: 0,
      key: "LD_PRELOAD",
      field: "key",
    });

    expect(
      validateEnvEntries([
        { key: "HTTPS_PROXY", value: "http://a" },
        { key: "https_proxy", value: "http://b" },
      ])
    ).toEqual({
      code: "duplicate_key",
      index: 1,
      key: "https_proxy",
      field: "key",
    });

    for (const val of ["line1\nline2", "line1\rline2", "a\u0000b", "a\x15b", "a\x1bb", "a\x7fb", "a\u0085b"]) {
      expect(validateEnvEntries([{ key: "FOO", value: val }]), JSON.stringify(val)).toEqual({
        code: "value_newline",
        index: 0,
        key: "FOO",
        field: "value",
      });
    }

    expect(validateEnvEntries([{ key: "BIG", value: "🚀".repeat(8192) }])).toBeNull();
    expect(validateEnvEntries([{ key: "BIG", value: "🚀".repeat(8193) }])).toEqual({
      code: "value_too_long",
      index: 0,
      key: "BIG",
      field: "value",
    });

    const hundred = Array.from({ length: 100 }, (_, i) => ({ key: `VAR_${i}`, value: "1" }));
    expect(validateEnvEntries(hundred)).toBeNull();
    expect(validateEnvEntries([...hundred, { key: "", value: "" }])).toBeNull();
    expect(validateEnvEntries([...hundred, { key: "VAR_100", value: "1" }])).toEqual({
      code: "too_many",
      index: 100,
      key: "VAR_100",
      field: "both",
    });
  });

  it("normalizes env entries and preserves __proto__ as an own enumerable property", () => {
    const normalized = normalizeEnvEntries([
      { key: " HTTPS_PROXY ", value: "http://127.0.0.1:7890" },
      { key: "", value: "" },
      { key: "SPACED", value: " keep spaces " },
      { key: "CODEX_HOME", value: "/nope" },
      { key: "LD_PRELOAD", value: "/nope.so" },
      { key: "__proto__", value: "literal-value" },
    ]);
    expect(Object.getPrototypeOf(normalized)).toBe(Object.prototype);
    expect(Object.hasOwn(normalized, "__proto__")).toBe(true);
    expect(Object.getOwnPropertyDescriptor(normalized, "__proto__")?.value).toBe("literal-value");
    expect(Object.keys(normalized)).toEqual(["HTTPS_PROXY", "SPACED", "__proto__"]);
    expect(normalized.HTTPS_PROXY).toBe("http://127.0.0.1:7890");
    expect(normalized.SPACED).toBe(" keep spaces ");
  });

  it("enforces MAX_NOTE_LENGTH (120 scalar values) and rejects C0/C1 control chars", () => {
    expect(MAX_NOTE_LENGTH).toBe(120);
    expect(validateProfileNote("")).toBeNull();
    expect(validateProfileNote("a".repeat(120))).toBeNull();
    expect(validateProfileNote("a".repeat(121))).toBe("note_too_long");
    expect(validateProfileNote("  " + "a".repeat(120) + "  ")).toBeNull();
    // 120 surrogate-pair emoji count as 120 Unicode scalar values
    expect(validateProfileNote("🚀".repeat(120))).toBeNull();
    expect(validateProfileNote("🚀".repeat(121))).toBe("note_too_long");

    for (const bad of ["a\nb", "a\rb", "a\x00b", "a\x15b", "a\x1bb", "a\x7fb", "a\u009bb"]) {
      expect(validateProfileNote(bad), JSON.stringify(bad)).toBe("note_control_chars");
    }
  });
});

describe("v2.2 sensitive env detection (Rust parity)", () => {
  it("flags sensitive env keys (substrings & underscore segments) and URL userinfo", () => {
    for (const k of [
      "API_KEY",
      "OPENAI_API_KEY",
      "OPENAI_API_KEY_2",
      "APIKEY",
      "MY_KEY",
      "ACCESS_TOKEN",
      "TOKEN",
      "TOKEN_V2",
      "CLIENT_SECRET",
      "SECRET",
      "SECRET_1",
      "DB_PASSWORD",
      "PASSWORD",
      "PASSWORD_DEV",
      "PASSWD",
      "PASSPHRASE",
      "AUTH",
      "PROXY_AUTH",
      "AUTHORIZATION",
      "SESSION_COOKIE",
      "BEARER_HEADER",
      "MY_JWT",
      "DB_PASS_PROD",
      "PRIVATE_DATA",
      "api_token",
    ]) {
      expect(isSensitiveEnvKey(k), k).toBe(true);
      expect(isSensitiveEnvEntry(k, "plain"), k).toBe(true);
    }

    expect(URL_CREDENTIALS_RE.test("http://token@host")).toBe(true);
    expect(isSensitiveEnvEntry("HTTPS_PROXY", "http://token@host")).toBe(true);
    expect(isSensitiveEnvEntry("HTTPS_PROXY", "http://alice:s3cr3t@proxy.corp:8080")).toBe(true);
    expect(isSensitiveEnvEntry("ALL_PROXY", "socks5://user:pass@127.0.0.1:1080")).toBe(true);
  });

  it("does not flag plain URLs, proxy hosts without creds, or benign identifiers", () => {
    for (const [k, v] of [
      ["HTTPS_PROXY", "http://127.0.0.1:7890"],
      ["NO_PROXY", "localhost,127.0.0.1,.internal"],
      ["DOCS_URL", "https://example.com/@user"],
      ["SEARCH_URL", "https://example.com/?email=a@b.com"],
      ["NODE_ENV", "production"],
      ["CLAUDE_CODE_USE_BEDROCK", "1"],
      ["HTTP_TIMEOUT", "30000"],
      ["AUTHOR", "alice"],
      ["MONKEY_PATCH", "true"],
      ["HOTKEY", "ctrl+k"],
      ["KEYBOARD_ID", "us"],
      ["BYPASS_CACHE", "1"],
      ["STATUS_TEXT", "wait..."],
      ["", ""],
    ]) {
      expect(isSensitiveEnvEntry(k, v), `${k}=${v}`).toBe(false);
    }
  });
});

describe("v2.2 buildShellCommand with extraEnv across POSIX, PowerShell, and CMD", () => {
  it("exports buildShellCommand alias pointing to buildIsolatedLaunchCommand", () => {
    expect(buildShellCommand).toBe(buildIsolatedLaunchCommand);
  });

  it("appends valid sorted extraEnv after unset and engine vars, skipping reserved/invalid/control values (POSIX)", () => {
    const cmd = buildShellCommand({
      engine: CODEX_ENGINE,
      profilePath: "/Users/alex/CodexProfiles/Work",
      platformOs: "macos",
      workDir: "/tmp/-weird-dir",
      extraEnv: {
        Z_VAR: "it's $HOME & more",
        A_VAR: "http://127.0.0.1:7890",
        CODEX_HOME: "/hijack",
        xdg_data_home: "/hijack",
        HOME: "/hijack",
        BASH_ENV: "/hijack",
        LD_PRELOAD: "/hijack.so",
        DYLD_INSERT_LIBRARIES: "/hijack.dylib",
        "BAD-KEY": "nope",
        NEWLINE_VAL: "a\nb",
        ESC_VAL: "a\x1bb",
        NAK_VAL: "a\x15b",
        C1_VAL: "a\u009bb",
      },
    });
    expect(cmd).toContain("unset OPENAI_API_KEY");
    expect(cmd).toContain("cd -- '/tmp/-weird-dir' && ");
    expect(cmd).not.toContain("hijack");
    expect(cmd).not.toContain("BAD-KEY");
    expect(cmd).not.toContain("NEWLINE_VAL");
    expect(cmd).not.toContain("ESC_VAL");
    expect(cmd).not.toContain("NAK_VAL");
    expect(cmd).not.toContain("C1_VAL");
    expect(cmd.indexOf("unset ")).toBeLessThan(cmd.indexOf("CODEX_HOME="));
    expect(cmd.indexOf("CODEX_HOME=")).toBeLessThan(cmd.indexOf("A_VAR="));
    expect(cmd.indexOf("A_VAR=")).toBeLessThan(cmd.indexOf("Z_VAR="));
    expect(cmd).toContain("Z_VAR='it'\\''s $HOME & more'");
  });

  it("supports POSIX export mode (runCli: false) with extraEnv", () => {
    const cmd = buildShellCommand({
      engine: CODEX_ENGINE,
      profilePath: "/home/alex/CodexProfiles/Work",
      platformOs: "linux",
      runCli: false,
      scrubConflictingEnv: false,
      extraEnv: { HTTPS_PROXY: "http://127.0.0.1:7890" },
    });
    expect(cmd).toBe(
      "export CODEX_HOME='/home/alex/CodexProfiles/Work' && export HTTPS_PROXY='http://127.0.0.1:7890'"
    );
  });

  it("quotes PowerShell apostrophes and Unicode single-quote delimiters U+2018–U+201B", () => {
    expect(quotePowerShell("a'b\u2018c\u2019d\u201Ae\u201Bf")).toBe(
      "'a''b\u2018\u2018c\u2019\u2019d\u201A\u201Ae\u201B\u201Bf'"
    );
    const cmd = buildShellCommand({
      engine: CODEX_ENGINE,
      profilePath: "C:\\Users\\alex\\CodexProfiles\\Work",
      platformOs: "windows",
      extraEnv: {
        GREETING: "O'Brien\u2019s $env",
        CLAUDE_CONFIG_DIR: "C:\\hijack",
      },
    });
    expect(cmd).not.toContain("hijack");
    expect(cmd.indexOf("Remove-Item Env:CODEX_API_KEY")).toBeLessThan(
      cmd.indexOf("$env:CODEX_HOME=")
    );
    expect(cmd.indexOf("$env:CODEX_HOME=")).toBeLessThan(cmd.indexOf("$env:GREETING="));
    expect(cmd).toContain("$env:GREETING='O''Brien\u2019\u2019s $env'");
  });

  it("formats safe CMD values without corruption and throws on %, !, \", or control chars", () => {
    expect(quoteCmd("a&b|c^d")).toBe("a&b|c^d");
    const cmd = buildShellCommand({
      engine: CODEX_ENGINE,
      profilePath: "C:\\Users\\alex\\CodexProfiles\\Work",
      platformOs: "windows",
      shell: "cmd",
      workDir: "D:\\My Repo",
      extraEnv: {
        HTTPS_PROXY: "http://127.0.0.1:7890?a=1&b=2",
        CODEX_HOME: "C:\\hijack",
      },
    });
    expect(cmd).not.toContain("hijack");
    expect(cmd.startsWith("set OPENAI_API_KEY=&")).toBe(true);
    expect(cmd.indexOf("set CODEX_API_KEY=&")).toBeLessThan(cmd.indexOf('cd /d "D:\\My Repo"'));
    expect(cmd).toContain('set "CODEX_HOME=C:\\Users\\alex\\CodexProfiles\\Work"');
    expect(cmd).toContain('set "HTTPS_PROXY=http://127.0.0.1:7890?a=1&b=2"');
    expect(cmd.endsWith("&& codex")).toBe(true);

    for (const unsafe of ["%PATH%", "!SECRET!", 'say "hi"', "a\x1bb", "a\nb"]) {
      expect(() => quoteCmd(unsafe), JSON.stringify(unsafe)).toThrow(/cmd\.exe/i);
    }
    for (const unsafe of ["%PATH%", "!SECRET!", 'say "hi"']) {
      expect(() =>
        buildShellCommand({
          engine: CODEX_ENGINE,
          profilePath: "C:\\Users\\alex\\CodexProfiles\\Work",
          platformOs: "windows",
          shell: "cmd",
          extraEnv: { BAD: unsafe },
        })
      ).toThrow(/PowerShell/i);
      expect(() =>
        buildShellCommand({
          engine: CODEX_ENGINE,
          profilePath: "C:\\Users\\alex\\CodexProfiles\\Work",
          platformOs: "windows",
          shell: "cmd",
          workDir: `D:\\${unsafe}`,
        })
      ).toThrow(/PowerShell/i);
    }
  });
});

describe("v2.2 summarizeBatchResults & isMissingKeyResult", () => {
  it("classifies missing API key accurately without false positives on URL/hostname errors", () => {
    const makeErr = (message: string, statusCode: number | null = null) => ({
      ok: false,
      statusCode,
      latencyMs: 1,
      endpoint: "",
      message,
      modelCount: null,
      modelFound: null,
    });
    expect(isMissingKeyResult(makeErr("API key is missing"))).toBe(true);
    expect(isMissingKeyResult(makeErr("Missing API key"))).toBe(true);
    expect(isMissingKeyResult(makeErr("No API key configured"))).toBe(true);
    expect(isMissingKeyResult(makeErr("API key not set"))).toBe(true);
    expect(isMissingKeyResult(makeErr("API key is empty"))).toBe(true);
    expect(isMissingKeyResult(makeErr("API key is required"))).toBe(true);

    expect(isMissingKeyResult(makeErr("URL is missing a hostname"))).toBe(false);
    expect(isMissingKeyResult(makeErr("Base URL is missing"))).toBe(false);
    expect(isMissingKeyResult(makeErr("Host is required"))).toBe(false);
    expect(isMissingKeyResult(makeErr("Empty response body"))).toBe(false);
    expect(isMissingKeyResult(makeErr("API key is missing", 401))).toBe(false);
  });

  it("counts ok, failed, and missingKey while ignoring queued/running and dropped profiles", () => {
    const entries: Record<string, BatchTestEntry> = {
      "codex:a": {
        status: "done",
        result: {
          ok: true,
          statusCode: 200,
          latencyMs: 120,
          endpoint: "https://api.openai.com/v1/models",
          message: "HTTP 200",
          modelCount: 10,
          modelFound: true,
          models: ["gpt-5.4"],
        },
      },
      "codex:b": {
        status: "done",
        result: {
          ok: true,
          statusCode: 200,
          latencyMs: 95,
          endpoint: "https://api.openai.com/v1/models",
          message: "HTTP 200",
          modelCount: 5,
          modelFound: true,
        },
      },
      "codex:c": {
        status: "done",
        result: {
          ok: false,
          statusCode: null,
          latencyMs: 2,
          endpoint: "https://api.openai.com/v1/models",
          message: "API key is missing",
          modelCount: null,
          modelFound: null,
        },
      },
      "codex:d": {
        status: "done",
        result: {
          ok: false,
          statusCode: null,
          latencyMs: 3,
          endpoint: "https://",
          message: "URL is missing a hostname",
          modelCount: null,
          modelFound: null,
        },
      },
      "codex:e": {
        status: "done",
        error: "Network timeout",
      },
      "codex:f": { status: "running" },
      "codex:g": { status: "queued" },
    };

    expect(summarizeBatchResults(entries)).toEqual({
      ok: 2,
      failed: 2,
      missingKey: 1,
      total: 5,
    });
    expect(
      summarizeBatchResults(filterBatchResultsForProfiles(entries, "codex", ["a", "c", "f"]))
    ).toEqual({ ok: 1, failed: 0, missingKey: 1, total: 2 });
    expect(summarizeBatchResults({})).toEqual({ ok: 0, failed: 0, missingKey: 0, total: 0 });
  });
});

describe("v2.2 buildConnectionTestParams & OpenCode model prefixing", () => {
  it("keeps profileName when a new non-empty API key is typed and drops it when cleared", () => {
    const typed = buildConnectionTestParams({
      engineKey: "codex",
      profileName: "OpenAI Primary",
      configDraft: 'model = "gpt-5.4"\n',
      authDraft: '{"OPENAI_API_KEY": "sk-new-key"}',
      configDirty: false,
      authDirty: true,
    });
    expect(typed.apiKey).toBe("sk-new-key");
    expect(typed.profileName).toBe("OpenAI Primary");

    const cleared = buildConnectionTestParams({
      engineKey: "codex",
      profileName: "OpenAI Primary",
      configDraft: 'model = "gpt-5.4"\n',
      authDraft: '{"OPENAI_API_KEY": ""}',
      configDirty: false,
      authDirty: true,
    });
    expect(cleared.apiKey).toBe("");
    expect(cleared.profileName).toBeNull();
  });

  it("prefixes OpenCode fetched models with providerId/ without double-prefixing", () => {
    expect(
      prefixOpenCodeModels(["claude-sonnet-4-5", "anthropic/claude-opus-4-1"], "anthropic")
    ).toEqual(["anthropic/claude-sonnet-4-5", "anthropic/claude-opus-4-1"]);

    expect(
      prefixOpenCodeModels(
        ["anthropic/claude-sonnet-4.5", "openrouter/openai/gpt-5.4"],
        "openrouter"
      )
    ).toEqual(["openrouter/anthropic/claude-sonnet-4.5", "openrouter/openai/gpt-5.4"]);

    expect(prefixOpenCodeModels(["gpt-5.4"], "   ")).toEqual(["gpt-5.4"]);
  });
});

describe("v2.2 mockApi round-trip & Rust parity", () => {
  it("returns endpoint-native OpenCode models and validates proxyEnv scheme", async () => {
    const codex = await api.testConnection({
      engine: "codex",
      profileName: "OpenAI Primary",
      model: "gpt-5.4",
    });
    expect(codex.ok).toBe(true);
    expect(codex.models?.length).toBe(24);
    expect(codex.models).toContain("gpt-5.4");

    const ocAnthropic = await api.testConnection({
      engine: "opencode",
      profileName: "OpenCode Zen",
    });
    expect(ocAnthropic.ok).toBe(true);
    expect(ocAnthropic.models?.length).toBeGreaterThan(0);
    expect(ocAnthropic.models?.every((m) => !m.includes("/"))).toBe(true);

    const ocRouter = await api.testConnection({
      engine: "opencode",
      profileName: "OpenRouter Multi",
    });
    expect(ocRouter.ok).toBe(true);
    expect(ocRouter.models).toContain("anthropic/claude-sonnet-4.5");
    expect(ocRouter.models?.every((m) => !m.startsWith("openrouter/"))).toBe(true);

    const badProxy = await api.testConnection({
      engine: "codex",
      profileName: "OpenAI Primary",
      proxyEnv: { HTTPS_PROXY: "ftp://user:secret@proxy.bad:8080" },
    });
    expect(badProxy.ok).toBe(false);
    expect(badProxy.message).toBe("Invalid proxy URL");
    expect(badProxy.message).not.toContain("secret");
  });

  it("enforces meta caps/control chars/__proto__, instruction missing parity, and MCP sync guards", async () => {
    const origMeta = await api.getProfileMeta("codex", "DeepSeek Reasoner");
    try {
      const envWithProto: Record<string, string> = { HTTPS_PROXY: "http://127.0.0.1:7890" };
      Object.defineProperty(envWithProto, "__proto__", {
        value: "kept",
        enumerable: true,
        writable: true,
        configurable: true,
      });
      const updated = await api.setProfileMeta("codex", "DeepSeek Reasoner", "  nightly runs  ", envWithProto);
      expect(updated.note).toBe("nightly runs");
      expect(updated.extraEnvCount).toBe(2);
      const reread = await api.getProfileMeta("codex", "DeepSeek Reasoner");
      expect(Object.hasOwn(reread.extraEnv, "__proto__")).toBe(true);
      expect(reread.extraEnv["__proto__"]).toBe("kept");

      await expect(
        api.setProfileMeta("codex", "DeepSeek Reasoner", "bad\x1bnote", {})
      ).rejects.toThrow(/control/i);
      await expect(
        api.setProfileMeta("codex", "DeepSeek Reasoner", "", { CODEX_HOME: "/bad" })
      ).rejects.toThrow();
      await expect(
        api.setProfileMeta("codex", "DeepSeek Reasoner", "", { LD_PRELOAD: "/bad.so" })
      ).rejects.toThrow();
      await expect(
        api.setProfileMeta("codex", "DeepSeek Reasoner", "", { FOO: "a\x15b" })
      ).rejects.toThrow(/control/i);
      await expect(
        api.setProfileMeta("codex", "DeepSeek Reasoner", "", { ["A".repeat(129)]: "1" })
      ).rejects.toThrow();
      await expect(
        api.setProfileMeta("codex", "DeepSeek Reasoner", "", { FOO: "x".repeat(8193) })
      ).rejects.toThrow();
      const tooMany: Record<string, string> = {};
      for (let i = 0; i < 101; i += 1) tooMany[`K_${i}`] = "1";
      await expect(
        api.setProfileMeta("codex", "DeepSeek Reasoner", "", tooMany)
      ).rejects.toThrow();
    } finally {
      await api.setProfileMeta("codex", "DeepSeek Reasoner", origMeta.note, origMeta.extraEnv);
    }

    const origAssets = await api.getProfileAssets("codex", "DeepSeek Reasoner");
    const tmpName = "v22-missing-test";
    await api.createProfile("codex", tmpName, false, true);
    try {
      const stillMissing = await api.setInstructionShared("codex", tmpName, false);
      expect(stillMissing.instruction.mode).toBe("missing");

      const shared = await api.setInstructionShared("codex", tmpName, true);
      expect(shared.instruction.mode).toBe("shared");
      const isolated = await api.setInstructionShared("codex", tmpName, false);
      expect(isolated.instruction.mode).toBe("isolated");

      await expect(
        api.syncMcpServers("codex", tmpName, "profile", tmpName, null)
      ).rejects.toThrow();

      const syncNone = await api.syncMcpServers("codex", tmpName, "default", null, []);
      expect(syncNone.added).toBe(0);
      expect(syncNone.updated).toBe(0);
      expect(syncNone.total).toBe(0);

      const synced = await api.syncMcpServers("codex", tmpName, "default", null, ["context7"]);
      expect(synced.added).toBe(1);
      expect(synced.status.mcpServers.some((s) => s.name === "context7")).toBe(true);
      const toggled = await api.toggleMcpServer("codex", tmpName, "context7", false);
      expect(toggled.mcpServers.find((s) => s.name === "context7")?.enabled).toBe(false);
      const removed = await api.removeMcpServer("codex", tmpName, "context7");
      expect(removed.mcpServers.some((s) => s.name === "context7")).toBe(false);
    } finally {
      await api.deleteProfile("codex", tmpName);
      if (origAssets.instruction.mode === "shared") {
        await api.setInstructionShared("codex", "DeepSeek Reasoner", true);
      }
    }

    // copyProfile preserves note/extraEnv, skips codex AGENTS.md and claude CLAUDE.md/.claude.json
    const codexCopy = await api.copyProfile("codex", "OpenAI Primary", "v22-codex-copy");
    const claudeSrc = "v22-claude-src";
    await api.createProfile("claude", claudeSrc, false, true);
    await api.setProfileMeta("claude", claudeSrc, "claude note", { CUSTOM_FLAG: "1" });
    await api.setInstructionShared("claude", claudeSrc, true);
    await api.syncMcpServers("claude", claudeSrc, "default", null, ["github"]);
    const claudeCopy = await api.copyProfile("claude", claudeSrc, "v22-claude-copy");
    try {
      const codexCopyMeta = await api.getProfileMeta("codex", codexCopy);
      expect(codexCopyMeta.note).toBeTruthy();
      expect(codexCopyMeta.extraEnv.HTTPS_PROXY).toBe("http://127.0.0.1:7890");
      const codexCopyAssets = await api.getProfileAssets("codex", codexCopy);
      expect(codexCopyAssets.instruction.mode).toBe("missing");

      const claudeCopyMeta = await api.getProfileMeta("claude", claudeCopy);
      expect(claudeCopyMeta.note).toBe("claude note");
      expect(claudeCopyMeta.extraEnv.CUSTOM_FLAG).toBe("1");
      const claudeCopyAssets = await api.getProfileAssets("claude", claudeCopy);
      expect(claudeCopyAssets.instruction.mode).toBe("missing");
      expect(claudeCopyAssets.mcpServers).toEqual([]);
    } finally {
      await api.deleteProfile("codex", codexCopy);
      await api.deleteProfile("claude", claudeCopy);
      await api.deleteProfile("claude", claudeSrc);
    }

    // Backup export/import preserves note/extraEnv (encrypted & redacted)
    const tmpBackupName = "v22-backup-meta";
    const encPath = "~/Downloads/v22-meta-enc.json";
    const redPath = "~/Downloads/v22-meta-red.json";
    await api.createProfile("codex", tmpBackupName, false, true);
    try {
      await api.setProfileMeta("codex", tmpBackupName, "release lane", {
        API_TOKEN: "tok-super-secret",
        HTTPS_PROXY: "http://alice:pw@proxy.corp:8080",
        STATUS_TEXT: "wait...",
      });
      await api.exportBackup(encPath, "encrypted", "correct-horse-99");
      await api.exportBackup(redPath, "redacted");

      await api.deleteProfile("codex", tmpBackupName);
      await api.importBackup(redPath, "skip");
      const fromRedacted = await api.getProfileMeta("codex", tmpBackupName);
      expect(fromRedacted.note).toBe("release lane");
      expect(fromRedacted.extraEnv.API_TOKEN).toBeUndefined();
      expect(fromRedacted.extraEnv.HTTPS_PROXY).toBeUndefined();
      expect(fromRedacted.extraEnv.STATUS_TEXT).toBe("wait...");

      // Overwrite preserves existing real secret with local casing
      await api.setProfileMeta("codex", tmpBackupName, "changed", {
        api_token: "tok-local-real",
      });
      await api.importBackup(redPath, "overwrite");
      const merged = await api.getProfileMeta("codex", tmpBackupName);
      expect(merged.note).toBe("release lane");
      expect(merged.extraEnv.api_token).toBe("tok-local-real");
      expect(merged.extraEnv.STATUS_TEXT).toBe("wait...");

      // Encrypted restores exact values
      await api.deleteProfile("codex", tmpBackupName);
      await api.importBackup(encPath, "skip", "correct-horse-99");
      const fromEncrypted = await api.getProfileMeta("codex", tmpBackupName);
      expect(fromEncrypted).toEqual({
        note: "release lane",
        extraEnv: {
          API_TOKEN: "tok-super-secret",
          HTTPS_PROXY: "http://alice:pw@proxy.corp:8080",
          STATUS_TEXT: "wait...",
        },
      });
    } finally {
      const list = await api.listProfiles("codex");
      if (list.some((p) => p.name === tmpBackupName)) {
        await api.deleteProfile("codex", tmpBackupName);
      }
    }

    const cli = await api.cliInstallInfo();
    expect(cli.binaryName).toMatch(/^pi(\.exe)?$/);
    expect(cli.installHint.length).toBeGreaterThan(0);
  });
});

describe("v2.2 i18n EN/ZH strict key & placeholder parity", () => {
  it("has identical leaf keys and matching {placeholder} sets across the entire dictionary", () => {
    const enEntries = collectLeafEntries(en as unknown as Record<string, unknown>);
    const zhEntries = collectLeafEntries(zh as unknown as Record<string, unknown>);
    expect(zhEntries.map(([k]) => k)).toEqual(enEntries.map(([k]) => k));

    const zhMap = new Map(zhEntries);
    for (const [key, enVal] of enEntries) {
      const zhVal = zhMap.get(key) ?? "";
      const enVars = extractPlaceholders(enVal);
      const zhVars = extractPlaceholders(zhVal);
      expect(zhVars, `placeholder mismatch for ${key}`).toEqual(enVars);
    }
  });
});
