import { describe, expect, it } from "vitest";
import { en } from "../../i18n/en";
import {
  compactPath,
  engineDisplayName,
  engineShortName,
  engineTileName,
  extractHost,
  folderLeafName,
  formatBytes,
  formatInvokeError,
} from "../format";
import { formatProfileNameError, validateProfileName } from "../validation";

describe("validateProfileName", () => {
  it("accepts clean cross-platform names including spaces, hyphens, internal dots, and CJK", () => {
    expect(validateProfileName("OpenAI Primary")).toBeNull();
    expect(validateProfileName("claude-v2.0")).toBeNull();
    expect(validateProfileName("主力配置 01")).toBeNull();
  });

  it("rejects empty and whitespace-only names", () => {
    expect(validateProfileName("")).toBe("empty");
    expect(validateProfileName("   \t  ")).toBe("empty");
  });

  it("rejects leading dot/underscore and path traversal", () => {
    expect(validateProfileName(".")).toBe("leading");
    expect(validateProfileName("..")).toBe("leading");
    expect(validateProfileName(".hidden")).toBe("leading");
    expect(validateProfileName("_internal")).toBe("leading");
    expect(validateProfileName("../escape")).toBe("leading");
  });

  it("rejects illegal path characters and control chars", () => {
    for (const bad of ["a/b", "a\\b", "a:b", "a*b", "a?b", 'a"b', "a<b", "a>b", "a|b", "a\u0007b"]) {
      expect(validateProfileName(bad)).toBe("invalid_chars");
    }
  });

  it("rejects trailing period or trailing space", () => {
    expect(validateProfileName("profile.")).toBe("trailing");
    expect(validateProfileName("profile ")).toBe("trailing");
  });

  it("rejects Windows reserved device names case-insensitively", () => {
    for (const reserved of ["CON", "nul", "PRN", "aux", "COM1", "com9", "LPT1", "lpt9", "CON.txt"]) {
      expect(validateProfileName(reserved)).toBe("reserved");
    }
    expect(validateProfileName("COM0")).toBeNull();
    expect(validateProfileName("Console")).toBeNull();
  });

  it("rejects case-insensitive duplicates in active engine while allowing self-rename", () => {
    const existing = ["OpenAI Primary", "OpenRouter Fast"];
    expect(validateProfileName("openai primary", { existingNames: existing })).toBe("duplicate");
    expect(validateProfileName("OpenRouter Fast", { existingNames: existing })).toBe("duplicate");
    expect(
      validateProfileName("OpenAI Primary", {
        existingNames: existing,
        ignoreName: "OpenAI Primary",
      })
    ).toBeNull();
    expect(
      validateProfileName("openai primary", {
        existingNames: existing,
        ignoreName: "OpenAI Primary",
      })
    ).toBeNull();
    expect(
      validateProfileName("OpenRouter Fast", {
        existingNames: existing,
        ignoreName: "OpenAI Primary",
      })
    ).toBe("duplicate");
  });

  it("maps every error code to a localized message", () => {
    const codes = ["empty", "leading", "invalid_chars", "trailing", "reserved", "duplicate"] as const;
    for (const code of codes) {
      expect(formatProfileNameError(code, en.modals.newProfile)).toBeTruthy();
    }
    expect(formatProfileNameError(null, en.modals.newProfile)).toBeNull();
  });
});

describe("format.ts helpers", () => {
  it("formats byte sizes cleanly", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(-10)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(10 * 1024 * 1024)).toBe("10 MB");
    expect(formatBytes(2.5 * 1024 * 1024 * 1024)).toBe("2.5 GB");
  });

  it("extracts host from full and scheme-less URLs", () => {
    expect(extractHost("https://api.openai.com/v1")).toBe("api.openai.com");
    expect(extractHost("http://localhost:8080/v1")).toBe("localhost:8080");
    expect(extractHost("relay.example.com/anthropic")).toBe("relay.example.com");
    expect(extractHost("  ")).toBe("");
  });

  it("compacts home paths and extracts leaf folder names across POSIX and Windows", () => {
    expect(compactPath("/Users/alex/CodexProfiles", "/Users/alex")).toBe("~/CodexProfiles");
    expect(compactPath("C:\\Users\\alex\\CodexProfiles", "C:\\Users\\alex")).toBe("~\\CodexProfiles");
    expect(compactPath("/opt/data", "/Users/alex")).toBe("/opt/data");

    expect(folderLeafName("/Users/alex/Projects/profile-isolator/")).toBe("profile-isolator");
    expect(folderLeafName("D:\\Projects\\my-app\\")).toBe("my-app");
    expect(folderLeafName("")).toBe("");
  });

  it("formats invoke errors and engine display names", () => {
    expect(formatInvokeError(null)).toBe("Unknown error");
    expect(formatInvokeError("boom")).toBe("boom");
    expect(formatInvokeError(new Error("disk full"))).toBe("disk full");
    expect(formatInvokeError({ message: "permission denied" })).toBe("permission denied");

    expect(engineDisplayName("codex")).toBe("Codex CLI");
    expect(engineShortName("codex")).toBe("Codex");
    expect(engineTileName("claude")).toBe("Claude");
    expect(engineDisplayName("unknown", "Custom")).toBe("Custom");
  });
});
