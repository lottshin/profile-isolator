import type { FileValidation } from "../../types/api";
import type { CodexStructuredConfig } from "./types";

function escapeTomlString(value: string): string {
  return value.replace(/\\/g, "\\\\").replace(/"/g, '\\"');
}

function unescapeTomlString(value: string): string {
  return value.replace(/\\"/g, '"').replace(/\\\\/g, "\\");
}

function matchTomlString(text: string, key: string): string {
  const re = new RegExp(`^\\s*${key}\\s*=\\s*"((?:[^"\\\\]|\\\\.)*)"`, "m");
  const match = text.match(re);
  return match ? unescapeTomlString(match[1]) : "";
}

function findProviderSectionRange(
  lines: string[],
  providerKey: string
): { start: number; end: number; headerKey: string } | null {
  const exactRe = new RegExp(
    `^\\s*\\[model_providers\\.${providerKey.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\]\\s*(#.*)?$`
  );
  const anyRe = /^\s*\[model_providers\.([A-Za-z0-9_-]+)\]\s*(#.*)?$/;
  let start = -1;
  let headerKey = providerKey;

  for (let i = 0; i < lines.length; i += 1) {
    if (providerKey && exactRe.test(lines[i])) {
      start = i;
      headerKey = providerKey;
      break;
    }
  }
  if (start === -1) {
    for (let i = 0; i < lines.length; i += 1) {
      const m = lines[i].match(anyRe);
      if (m) {
        start = i;
        headerKey = m[1];
        break;
      }
    }
  }
  if (start === -1) return null;

  let end = lines.length;
  for (let i = start + 1; i < lines.length; i += 1) {
    if (/^\s*\[/.test(lines[i])) {
      end = i;
      break;
    }
  }
  return { start, end, headerKey };
}

function upsertKeyInRange(
  lines: string[],
  start: number,
  end: number,
  key: string,
  value: string,
  removeWhenEmpty = false
): number {
  const keyRe = new RegExp(`^(\\s*)${key}\\s*=.*$`);
  for (let i = start; i < end; i += 1) {
    const m = lines[i].match(keyRe);
    if (m) {
      if (!value && removeWhenEmpty) {
        lines.splice(i, 1);
        return end - 1;
      }
      lines[i] = `${m[1]}${key} = "${escapeTomlString(value)}"`;
      return end;
    }
  }
  if (!value && removeWhenEmpty) return end;

  let insertAt = end;
  while (insertAt > start && lines[insertAt - 1].trim() === "") {
    insertAt -= 1;
  }
  lines.splice(insertAt, 0, `${key} = "${escapeTomlString(value)}"`);
  return end + 1;
}

export function parseCodexConfig(toml: string): CodexStructuredConfig {
  const lines = toml.split(/\r?\n/);
  const topLines: string[] = [];
  for (const line of lines) {
    if (/^\s*\[/.test(line)) break;
    topLines.push(line);
  }
  const topBlock = topLines.join("\n");
  const model = matchTomlString(topBlock, "model") || matchTomlString(toml, "model");
  const modelProvider = matchTomlString(topBlock, "model_provider");
  const reasoningEffort = matchTomlString(topBlock, "model_reasoning_effort");
  const authCredentialsStore = matchTomlString(topBlock, "cli_auth_credentials_store");

  const section = findProviderSectionRange(lines, modelProvider);
  const sectionBlock = section ? lines.slice(section.start + 1, section.end).join("\n") : toml;

  return {
    model,
    modelProvider: modelProvider || section?.headerKey || "",
    providerName: matchTomlString(sectionBlock, "name"),
    baseUrl: matchTomlString(sectionBlock, "base_url"),
    wireApi: matchTomlString(sectionBlock, "wire_api") || "responses",
    reasoningEffort,
    authCredentialsStore,
  };
}

export function patchCodexConfig(toml: string, patch: Partial<CodexStructuredConfig>): string {
  const current = parseCodexConfig(toml);
  const isFreshStub = !toml.trim();
  const next: CodexStructuredConfig = { ...current, ...patch };
  const rawLines = isFreshStub ? [] : toml.replace(/\r\n/g, "\n").split("\n");

  let firstTableIdx = rawLines.findIndex((line) => /^\s*\[/.test(line));
  if (firstTableIdx === -1) firstTableIdx = rawLines.length;

  let topEnd = firstTableIdx;
  if (patch.model !== undefined) {
    topEnd = upsertKeyInRange(rawLines, 0, topEnd, "model", next.model, true);
  }
  if (patch.modelProvider !== undefined) {
    const sanitizedKey = next.modelProvider.trim().replace(/[^A-Za-z0-9_-]/g, "_");
    next.modelProvider = sanitizedKey;
    topEnd = upsertKeyInRange(rawLines, 0, topEnd, "model_provider", sanitizedKey, true);
  }
  if (patch.reasoningEffort !== undefined) {
    topEnd = upsertKeyInRange(
      rawLines,
      0,
      topEnd,
      "model_reasoning_effort",
      next.reasoningEffort.trim(),
      true
    );
  }
  if (patch.authCredentialsStore !== undefined) {
    topEnd = upsertKeyInRange(
      rawLines,
      0,
      topEnd,
      "cli_auth_credentials_store",
      next.authCredentialsStore.trim(),
      true
    );
  } else if (isFreshStub) {
    topEnd = upsertKeyInRange(
      rawLines,
      0,
      topEnd,
      "cli_auth_credentials_store",
      "file",
      false
    );
  }

  const providerTouches =
    patch.modelProvider !== undefined ||
    patch.providerName !== undefined ||
    patch.baseUrl !== undefined ||
    patch.wireApi !== undefined;

  if (
    providerTouches &&
    (next.modelProvider || next.baseUrl || next.providerName || patch.providerName !== undefined)
  ) {
    const provKey = (next.modelProvider || "custom").replace(/[^A-Za-z0-9_-]/g, "_");
    let section = findProviderSectionRange(rawLines, current.modelProvider || provKey);
    if (!section) {
      if (next.modelProvider || next.baseUrl || next.providerName) {
        if (rawLines.length > 0 && rawLines[rawLines.length - 1].trim() !== "") {
          rawLines.push("");
        }
        const start = rawLines.length;
        rawLines.push(`[model_providers.${provKey}]`);
        section = { start, end: rawLines.length, headerKey: provKey };
      }
    } else if (patch.modelProvider !== undefined && provKey) {
      rawLines[section.start] = `[model_providers.${provKey}]`;
    }

    if (section) {
      let secEnd = section.end;
      if (patch.providerName !== undefined) {
        secEnd = upsertKeyInRange(
          rawLines,
          section.start + 1,
          secEnd,
          "name",
          next.providerName,
          true
        );
      } else if (
        next.providerName &&
        !matchTomlString(rawLines.slice(section.start, secEnd).join("\n"), "name")
      ) {
        secEnd = upsertKeyInRange(
          rawLines,
          section.start + 1,
          secEnd,
          "name",
          next.providerName,
          true
        );
      }
      if (patch.baseUrl !== undefined) {
        secEnd = upsertKeyInRange(
          rawLines,
          section.start + 1,
          secEnd,
          "base_url",
          next.baseUrl,
          true
        );
      }
      if (patch.wireApi !== undefined) {
        secEnd = upsertKeyInRange(
          rawLines,
          section.start + 1,
          secEnd,
          "wire_api",
          next.wireApi.trim(),
          true
        );
      }
    }
  }

  return rawLines.join("\n").replace(/\n*$/, "\n");
}

export function validateTomlLocal(text: string): FileValidation {
  const lines = text.split(/\r?\n/);
  let inMultiline = false;
  let bracketDepth = 0;

  const updateBracketDepth = (src: string) => {
    let inStr: string | null = null;
    let escaped = false;
    for (let c = 0; c < src.length; c += 1) {
      const ch = src[c];
      if (inStr) {
        if (escaped) {
          escaped = false;
          continue;
        }
        if (inStr === '"' && ch === "\\") {
          escaped = true;
          continue;
        }
        if (ch === inStr) inStr = null;
        continue;
      }
      if (ch === "#") break;
      if (ch === '"' || ch === "'") {
        inStr = ch;
        continue;
      }
      if (ch === "[") bracketDepth += 1;
      else if (ch === "]" && bracketDepth > 0) bracketDepth -= 1;
    }
  };

  for (let i = 0; i < lines.length; i += 1) {
    const raw = lines[i];
    const trimmed = raw.trim();
    if (!trimmed || trimmed.startsWith("#")) continue;

    if (inMultiline) {
      if (trimmed.includes('"""') || trimmed.includes("'''")) {
        inMultiline = false;
      }
      continue;
    }

    if (bracketDepth > 0) {
      updateBracketDepth(trimmed);
      continue;
    }

    if (trimmed.startsWith("[")) {
      if (!/^\[{1,2}[^\]]+\]{1,2}\s*(#.*)?$/.test(trimmed)) {
        return {
          valid: false,
          format: "toml",
          error: "Unclosed or malformed table header",
          line: i + 1,
          column: 1,
        };
      }
      continue;
    }

    const eqIdx = trimmed.indexOf("=");
    if (eqIdx === -1) {
      return {
        valid: false,
        format: "toml",
        error: "Expected key = value assignment",
        line: i + 1,
        column: 1,
      };
    }

    const valuePart = trimmed.slice(eqIdx + 1).trim();
    if (valuePart.startsWith('"""') || valuePart.startsWith("'''")) {
      const delim = valuePart.slice(0, 3);
      if (!valuePart.slice(3).includes(delim)) {
        inMultiline = true;
      }
      continue;
    }

    if (valuePart.startsWith('"')) {
      let escaped = false;
      let closed = false;
      for (let c = 1; c < valuePart.length; c += 1) {
        const ch = valuePart[c];
        if (escaped) {
          escaped = false;
          continue;
        }
        if (ch === "\\") {
          escaped = true;
          continue;
        }
        if (ch === '"') {
          closed = true;
          break;
        }
      }
      if (!closed) {
        return {
          valid: false,
          format: "toml",
          error: "Unterminated string literal",
          line: i + 1,
          column: eqIdx + 2,
        };
      }
    }

    updateBracketDepth(valuePart);
  }

  if (bracketDepth > 0) {
    return {
      valid: false,
      format: "toml",
      error: "Unclosed array literal",
      line: lines.length,
      column: 1,
    };
  }

  return { valid: true, format: "toml", error: null, line: null, column: null };
}
