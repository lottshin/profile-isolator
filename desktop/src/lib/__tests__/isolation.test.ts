import { describe, expect, it } from "vitest";
import { en } from "../../i18n/en";
import { zh } from "../../i18n/zh";
import { mockBackend } from "../mockApi";

function collectLeafKeys(obj: Record<string, unknown>, prefix = ""): string[] {
  const keys: string[] = [];
  for (const [k, v] of Object.entries(obj)) {
    const path = prefix ? `${prefix}.${k}` : k;
    if (v && typeof v === "object" && !Array.isArray(v)) {
      keys.push(...collectLeafKeys(v as Record<string, unknown>, path));
    } else {
      keys.push(path);
    }
  }
  return keys.sort();
}

describe("mockBackend isolation upgrades", () => {
  it("exposes all 4 XDG extraEnvVars for opencode", async () => {
    const engines = await mockBackend.engines();
    const opencode = engines.find((e) => e.key === "opencode");
    expect(opencode?.extraEnvVars).toEqual([
      "XDG_CONFIG_HOME",
      "XDG_DATA_HOME",
      "XDG_STATE_HOME",
      "XDG_CACHE_HOME",
    ]);
  });

  it("toggles scrubConflictingEnv and updates isolationAudit severity dynamically", async () => {
    const initial = await mockBackend.getGlobalSettings();
    expect(initial.scrubConflictingEnv).toBe(true);

    const auditOn = await mockBackend.isolationAudit(null, null);
    expect(auditOn.scrubEnabled).toBe(true);
    expect(auditOn.conflictingEnvVars.some((v) => v.name === "OPENAI_API_KEY")).toBe(true);
    const envFindingOn = auditOn.findings.find((f) => f.category === "env_conflict");
    expect(envFindingOn?.severity).toBe("info");

    const updatedOff = await mockBackend.setScrubEnv(false);
    expect(updatedOff.scrubConflictingEnv).toBe(false);

    const auditOff = await mockBackend.isolationAudit(null, "/Users/alex/Projects/demo");
    expect(auditOff.scrubEnabled).toBe(false);
    const envFindingOff = auditOff.findings.find((f) => f.category === "env_conflict");
    expect(envFindingOff?.severity).toBe("warn");
    expect(auditOff.findings.some((f) => f.category === "project_override")).toBe(true);

    // Restore default ON state for subsequent tests
    const restored = await mockBackend.setScrubEnv(true);
    expect(restored.scrubConflictingEnv).toBe(true);
  });

  it("persists sessionPolicy cleanly and keeps isolated profiles isolated on launch", async () => {
    // Switch Codex profile to isolated and launch with a workDir — must stay isolated!
    const isoSummary = await mockBackend.setSessionPolicy("codex", "DeepSeek Reasoner", "isolated");
    expect(isoSummary.sessionMode).toBe("isolated");
    expect(isoSummary.sessionsShared).toBe(false);

    const launchRes = await mockBackend.launch(
      "codex",
      "DeepSeek Reasoner",
      "/Users/alex/Projects/secret-repo",
      true,
      [],
      null
    );
    expect(launchRes.sessionMode).toBe("isolated");

    const listedAfterLaunch = await mockBackend.listProfiles("codex");
    const target = listedAfterLaunch.find((p) => p.name === "DeepSeek Reasoner");
    expect(target?.sessionMode).toBe("isolated");
    expect(target?.sessionsShared).toBe(false);

    // Codex supports project-view and shared
    const pvSummary = await mockBackend.setSessionPolicy(
      "codex",
      "DeepSeek Reasoner",
      "project-view"
    );
    expect(pvSummary.sessionMode).toBe("project-view");
    expect(pvSummary.sessionsShared).toBe(true);

    const sharedSummary = await mockBackend.setSessionPolicy(
      "codex",
      "DeepSeek Reasoner",
      "shared"
    );
    expect(sharedSummary.sessionMode).toBe("shared");
    expect(sharedSummary.sessionsShared).toBe(true);

    // Restore isolated
    await mockBackend.setSessionPolicy("codex", "DeepSeek Reasoner", "isolated");

    // Non-Codex engines reject project-view; OpenCode rejects non-isolated
    await expect(
      mockBackend.setSessionPolicy("claude", "Anthropic Direct", "project-view")
    ).rejects.toThrow();
    await expect(
      mockBackend.setSessionPolicy("opencode", "OpenCode Zen", "shared")
    ).rejects.toThrow();
  });

  it("detects Codex keyring config dynamically in isolationAudit", async () => {
    const orig = await mockBackend.readFile("codex", "DeepSeek Reasoner", "config");
    try {
      await mockBackend.saveFile(
        "codex",
        "DeepSeek Reasoner",
        "config",
        orig.replace('cli_auth_credentials_store = "file"', 'cli_auth_credentials_store = "keyring"')
      );
      const audit = await mockBackend.isolationAudit("codex", null);
      expect(audit.findings.some((f) => f.category === "keyring" && f.severity === "warn")).toBe(
        true
      );
    } finally {
      await mockBackend.saveFile("codex", "DeepSeek Reasoner", "config", orig);
    }
  });
});

describe("i18n EN/ZH parity", () => {
  it("maintains 100% identical key sets between en.ts and zh.ts", () => {
    const enKeys = collectLeafKeys(en as unknown as Record<string, unknown>);
    const zhKeys = collectLeafKeys(zh as unknown as Record<string, unknown>);
    expect(zhKeys).toEqual(enKeys);
  });
});
