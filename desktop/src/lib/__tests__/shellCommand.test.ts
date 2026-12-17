import { describe, expect, it } from "vitest";
import {
  buildIsolatedLaunchCommand,
  buildIsolatedShellCommand,
  CONFLICTING_ENV_VARS,
  getConflictingEnvVars,
  getEngineEnvPairs,
  quotePosix,
  quotePowerShell,
} from "../shellCommand";

const CODEX_ENGINE = {
  key: "codex",
  homeEnv: "CODEX_HOME",
  commandNames: ["codex"],
};

const CLAUDE_ENGINE = {
  key: "claude",
  homeEnv: "CLAUDE_CONFIG_DIR",
  commandNames: ["claude"],
};

const GEMINI_ENGINE = {
  key: "gemini",
  homeEnv: "GEMINI_CLI_HOME",
  commandNames: ["gemini"],
};

const OPENCODE_ENGINE = {
  key: "opencode",
  homeEnv: "OPENCODE_CONFIG_DIR",
  commandNames: ["opencode"],
  extraEnvVars: ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"],
};

const QWEN_ENGINE = {
  key: "qwen",
  homeEnv: "QWEN_HOME",
  commandNames: ["qwen"],
};

describe("Shell quoting helpers", () => {
  it("quotes POSIX strings safely including spaces, apostrophes, and $vars", () => {
    expect(quotePosix("/Users/alex/OpenAI Primary")).toBe("'/Users/alex/OpenAI Primary'");
    expect(quotePosix("/Users/o'brien/$HOME/work")).toBe("'/Users/o'\\''brien/$HOME/work'");
  });

  it("quotes PowerShell strings safely including spaces, backslashes, and apostrophes", () => {
    expect(quotePowerShell("C:\\Users\\alex\\OpenAI Primary")).toBe(
      "'C:\\Users\\alex\\OpenAI Primary'"
    );
    expect(quotePowerShell("C:\\Users\\O'Brien\\Codex")).toBe("'C:\\Users\\O''Brien\\Codex'");
  });
});

describe("getEngineEnvPairs", () => {
  it("emits single homeEnv for Codex/Claude/Gemini/Qwen and all 5 XDG/config vars for OpenCode", () => {
    expect(getEngineEnvPairs(CODEX_ENGINE, "/Users/alex/CodexProfiles/Main", "macos")).toEqual([
      { key: "CODEX_HOME", value: "/Users/alex/CodexProfiles/Main" },
    ]);
    expect(getEngineEnvPairs(CLAUDE_ENGINE, "/Users/alex/ClaudeProfiles/Main", "linux")).toEqual([
      { key: "CLAUDE_CONFIG_DIR", value: "/Users/alex/ClaudeProfiles/Main" },
    ]);
    expect(
      getEngineEnvPairs(OPENCODE_ENGINE, "/Users/alex/OpenCodeProfiles/Zen", "macos")
    ).toEqual([
      { key: "OPENCODE_CONFIG_DIR", value: "/Users/alex/OpenCodeProfiles/Zen" },
      { key: "XDG_CONFIG_HOME", value: "/Users/alex/OpenCodeProfiles/Zen/xdg-config" },
      { key: "XDG_DATA_HOME", value: "/Users/alex/OpenCodeProfiles/Zen/data" },
      { key: "XDG_STATE_HOME", value: "/Users/alex/OpenCodeProfiles/Zen/state" },
      { key: "XDG_CACHE_HOME", value: "/Users/alex/OpenCodeProfiles/Zen/cache" },
    ]);
    expect(
      getEngineEnvPairs(OPENCODE_ENGINE, "C:\\Users\\alex\\OpenCodeProfiles\\Zen", "windows")
    ).toEqual([
      { key: "OPENCODE_CONFIG_DIR", value: "C:\\Users\\alex\\OpenCodeProfiles\\Zen" },
      { key: "XDG_CONFIG_HOME", value: "C:\\Users\\alex\\OpenCodeProfiles\\Zen\\xdg-config" },
      { key: "XDG_DATA_HOME", value: "C:\\Users\\alex\\OpenCodeProfiles\\Zen\\data" },
      { key: "XDG_STATE_HOME", value: "C:\\Users\\alex\\OpenCodeProfiles\\Zen\\state" },
      { key: "XDG_CACHE_HOME", value: "C:\\Users\\alex\\OpenCodeProfiles\\Zen\\cache" },
    ]);
  });
});

describe("buildIsolatedLaunchCommand", () => {
  it("exports buildIsolatedShellCommand alias pointing to buildIsolatedLaunchCommand", () => {
    expect(buildIsolatedShellCommand).toBe(buildIsolatedLaunchCommand);
    expect(getConflictingEnvVars("codex")).toEqual(CONFLICTING_ENV_VARS.codex);
    expect(getConflictingEnvVars("unknown")).toEqual([]);
  });

  it("scrubs conflicting env vars by default on POSIX before launching CLI", () => {
    const codexCmd = buildIsolatedLaunchCommand({
      engine: CODEX_ENGINE,
      profilePath: "/Users/alex/CodexProfiles/OpenAI Primary",
      platformOs: "macos",
    });
    expect(codexCmd).toBe(
      "unset OPENAI_API_KEY OPENAI_BASE_URL OPENAI_ORG_ID OPENAI_PROJECT CODEX_API_KEY; CODEX_HOME='/Users/alex/CodexProfiles/OpenAI Primary' codex"
    );

    const geminiCmd = buildIsolatedLaunchCommand({
      engine: GEMINI_ENGINE,
      profilePath: "/home/alex/GeminiProfiles/Studio",
      platformOs: "linux",
      workDir: "/home/alex/My App's Repo",
      cliArgs: "--sandbox --yolo",
    });
    expect(geminiCmd).toBe(
      "unset GEMINI_API_KEY GOOGLE_API_KEY GOOGLE_GEMINI_BASE_URL GEMINI_BASE_URL GEMINI_MODEL GOOGLE_APPLICATION_CREDENTIALS GEMINI_CLI_SYSTEM_SETTINGS_PATH; cd -- '/home/alex/My App'\\''s Repo' && GEMINI_CLI_HOME='/home/alex/GeminiProfiles/Studio' gemini --sandbox --yolo"
    );
  });

  it("scrubs conflicting env vars by default on Windows PowerShell before setting $env vars", () => {
    const codexPs = buildIsolatedLaunchCommand({
      engine: CODEX_ENGINE,
      profilePath: "C:\\Users\\alex\\CodexProfiles\\OpenAI Primary",
      platformOs: "windows",
    });
    expect(codexPs).toBe(
      [
        "Remove-Item Env:OPENAI_API_KEY -ErrorAction SilentlyContinue",
        "Remove-Item Env:OPENAI_BASE_URL -ErrorAction SilentlyContinue",
        "Remove-Item Env:OPENAI_ORG_ID -ErrorAction SilentlyContinue",
        "Remove-Item Env:OPENAI_PROJECT -ErrorAction SilentlyContinue",
        "Remove-Item Env:CODEX_API_KEY -ErrorAction SilentlyContinue",
        "$env:CODEX_HOME='C:\\Users\\alex\\CodexProfiles\\OpenAI Primary'",
        "codex",
      ].join("; ")
    );

    const qwenPs = buildIsolatedLaunchCommand({
      engine: QWEN_ENGINE,
      profilePath: "C:\\Users\\O'Neil\\QwenProfiles\\DashScope",
      platformOs: "windows",
      workDir: "D:\\Code\\Alex's App",
      cliArgs: "--resume",
    });
    expect(qwenPs.startsWith("cd 'D:\\Code\\Alex''s App'; Remove-Item Env:DASHSCOPE_API_KEY")).toBe(
      true
    );
    expect(
      qwenPs.indexOf("Remove-Item Env:QWEN_CODE_SYSTEM_SETTINGS_PATH -ErrorAction SilentlyContinue")
    ).toBeLessThan(qwenPs.indexOf("$env:QWEN_HOME="));
    expect(
      qwenPs.endsWith(
        "$env:QWEN_HOME='C:\\Users\\O''Neil\\QwenProfiles\\DashScope'; qwen --resume"
      )
    ).toBe(true);
  });

  it("emits all 5 OpenCode XDG/config env vars on POSIX and Windows PowerShell", () => {
    const posixCmd = buildIsolatedLaunchCommand({
      engine: OPENCODE_ENGINE,
      profilePath: "/Users/alex/OpenCodeProfiles/OpenCode Zen",
      platformOs: "macos",
      workDir: "/Users/alex/Projects/api",
    });
    expect(posixCmd).toBe(
      "unset OPENCODE_CONFIG OPENCODE_CONFIG_CONTENT OPENCODE_DB OPENAI_API_KEY ANTHROPIC_API_KEY GEMINI_API_KEY OPENROUTER_API_KEY; " +
        "cd -- '/Users/alex/Projects/api' && " +
        "OPENCODE_CONFIG_DIR='/Users/alex/OpenCodeProfiles/OpenCode Zen' " +
        "XDG_CONFIG_HOME='/Users/alex/OpenCodeProfiles/OpenCode Zen/xdg-config' " +
        "XDG_DATA_HOME='/Users/alex/OpenCodeProfiles/OpenCode Zen/data' " +
        "XDG_STATE_HOME='/Users/alex/OpenCodeProfiles/OpenCode Zen/state' " +
        "XDG_CACHE_HOME='/Users/alex/OpenCodeProfiles/OpenCode Zen/cache' opencode"
    );

    const psCmd = buildIsolatedLaunchCommand({
      engine: OPENCODE_ENGINE,
      profilePath: "C:\\Users\\alex\\OpenCodeProfiles\\OpenCode Zen",
      platformOs: "windows",
      workDir: "D:\\Projects\\my app",
      scrubConflictingEnv: false,
    });
    expect(psCmd).toBe(
      [
        "cd 'D:\\Projects\\my app'",
        "$env:OPENCODE_CONFIG_DIR='C:\\Users\\alex\\OpenCodeProfiles\\OpenCode Zen'",
        "$env:XDG_CONFIG_HOME='C:\\Users\\alex\\OpenCodeProfiles\\OpenCode Zen\\xdg-config'",
        "$env:XDG_DATA_HOME='C:\\Users\\alex\\OpenCodeProfiles\\OpenCode Zen\\data'",
        "$env:XDG_STATE_HOME='C:\\Users\\alex\\OpenCodeProfiles\\OpenCode Zen\\state'",
        "$env:XDG_CACHE_HOME='C:\\Users\\alex\\OpenCodeProfiles\\OpenCode Zen\\cache'",
        "opencode",
      ].join("; ")
    );
  });

  it("omits unset / Remove-Item commands when scrubConflictingEnv is false", () => {
    expect(
      buildIsolatedLaunchCommand({
        engine: CODEX_ENGINE,
        profilePath: "/Users/alex/CodexProfiles/OpenAI Primary",
        platformOs: "macos",
        scrubConflictingEnv: false,
      })
    ).toBe("CODEX_HOME='/Users/alex/CodexProfiles/OpenAI Primary' codex");

    expect(
      buildIsolatedLaunchCommand({
        engine: CODEX_ENGINE,
        profilePath: "C:\\Users\\alex\\CodexProfiles\\OpenAI Primary",
        platformOs: "windows",
        scrubConflictingEnv: false,
      })
    ).toBe("$env:CODEX_HOME='C:\\Users\\alex\\CodexProfiles\\OpenAI Primary'; codex");
  });

  it("supports shell-only export mode (runCli: false) with and without scrubbing", () => {
    expect(
      buildIsolatedLaunchCommand({
        engine: CLAUDE_ENGINE,
        profilePath: "/Users/alex/ClaudeProfiles/Direct",
        platformOs: "macos",
        runCli: false,
      })
    ).toBe(
      "unset ANTHROPIC_API_KEY ANTHROPIC_AUTH_TOKEN ANTHROPIC_BASE_URL ANTHROPIC_MODEL ANTHROPIC_DEFAULT_OPUS_MODEL ANTHROPIC_DEFAULT_SONNET_MODEL ANTHROPIC_DEFAULT_HAIKU_MODEL CLAUDE_CODE_USE_BEDROCK CLAUDE_CODE_USE_VERTEX; export CLAUDE_CONFIG_DIR='/Users/alex/ClaudeProfiles/Direct'"
    );

    expect(
      buildIsolatedLaunchCommand({
        engine: CLAUDE_ENGINE,
        profilePath: "/Users/alex/ClaudeProfiles/Direct",
        platformOs: "macos",
        runCli: false,
        scrubConflictingEnv: false,
      })
    ).toBe("export CLAUDE_CONFIG_DIR='/Users/alex/ClaudeProfiles/Direct'");

    expect(
      buildIsolatedLaunchCommand({
        engine: CODEX_ENGINE,
        profilePath: "C:\\Users\\alex\\CodexProfiles\\Work",
        platformOs: "windows",
        runCli: false,
        scrubConflictingEnv: false,
      })
    ).toBe("$env:CODEX_HOME='C:\\Users\\alex\\CodexProfiles\\Work'");
  });
});
