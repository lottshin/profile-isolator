export function formatBytes(n: number): string {
  if (!Number.isFinite(n) || n <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = n;
  let idx = 0;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx += 1;
  }
  const formatted = value < 10 && idx > 0 ? value.toFixed(1) : String(Math.round(value));
  return `${formatted} ${units[idx]}`;
}

export function formatInvokeError(err: unknown): string {
  if (err == null) return "Unknown error";
  if (typeof err === "string") return err;
  if (err instanceof Error) return err.message || String(err);
  if (typeof err === "object") {
    const rec = err as Record<string, unknown>;
    if (typeof rec.message === "string") return rec.message;
    try {
      return JSON.stringify(err);
    } catch {
      return String(err);
    }
  }
  return String(err);
}

export function extractHost(url: string): string {
  const trimmed = url.trim();
  if (!trimmed) return "";
  try {
    const parsed = new URL(trimmed);
    return parsed.host;
  } catch {
    return trimmed
      .replace(/^https?:\/\//i, "")
      .split("/")[0]
      .trim();
  }
}

export function compactPath(fullPath: string, homeDir?: string): string {
  if (!fullPath) return "";
  if (homeDir && fullPath.startsWith(homeDir) && fullPath.length > homeDir.length) {
    const rest = fullPath.slice(homeDir.length);
    if (rest.startsWith("/") || rest.startsWith("\\")) {
      return `~${rest}`;
    }
  }
  return fullPath;
}

export function folderLeafName(fullPath: string): string {
  const cleaned = fullPath.trim().replace(/[\\/]+$/, "");
  if (!cleaned) return "";
  const idx = Math.max(cleaned.lastIndexOf("/"), cleaned.lastIndexOf("\\"));
  return idx >= 0 ? cleaned.slice(idx + 1) || cleaned : cleaned;
}

export { validateProfileName, type ProfileNameError } from "./validation";

export function engineDisplayName(key: string, fallbackLabel?: string): string {
  switch (key) {
    case "codex":
      return "Codex CLI";
    case "claude":
      return "Claude Code";
    case "gemini":
      return "Gemini CLI";
    case "opencode":
      return "OpenCode";
    case "qwen":
      return "Qwen Code";
    default:
      return fallbackLabel || key;
  }
}

export function engineShortName(key: string, fallbackLabel?: string): string {
  switch (key) {
    case "codex":
      return "Codex";
    case "claude":
      return "Claude Code";
    case "gemini":
      return "Gemini CLI";
    case "opencode":
      return "OpenCode";
    case "qwen":
      return "Qwen Code";
    default:
      return fallbackLabel || key;
  }
}

export function engineTileName(key: string, fallbackLabel?: string): string {
  switch (key) {
    case "codex":
      return "Codex";
    case "claude":
      return "Claude";
    case "gemini":
      return "Gemini";
    case "opencode":
      return "OpenCode";
    case "qwen":
      return "Qwen";
    default:
      return fallbackLabel || key;
  }
}
