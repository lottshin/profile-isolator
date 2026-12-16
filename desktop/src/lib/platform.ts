import type { PlatformInfo, PlatformOs } from "../types/api";

export const DEFAULT_PLATFORM: PlatformInfo = {
  os: "macos",
  osLabel: "macOS",
  arch: "aarch64",
  pathSep: "/",
  homeDir: "/Users/developer",
  customTitlebar: false,
  linkKind: "symlink",
  modifierKey: "⌘",
  fileManagerLabel: "Finder",
};

export function detectFallbackPlatform(): PlatformInfo {
  const ua = typeof navigator !== "undefined" ? navigator.userAgent.toLowerCase() : "";
  if (ua.includes("win")) {
    return {
      os: "windows",
      osLabel: "Windows",
      arch: "x86_64",
      pathSep: "\\",
      homeDir: "C:\\Users\\developer",
      customTitlebar: true,
      linkKind: "junction",
      modifierKey: "Ctrl",
      fileManagerLabel: "Explorer",
    };
  }
  if (ua.includes("mac")) {
    return {
      ...DEFAULT_PLATFORM,
    };
  }
  return {
    os: "linux",
    osLabel: "Linux",
    arch: "x86_64",
    pathSep: "/",
    homeDir: "/home/developer",
    customTitlebar: true,
    linkKind: "symlink",
    modifierKey: "Ctrl",
    fileManagerLabel: "Files",
  };
}

export function joinOsPath(base: string, leaf: string, sep: "\\" | "/"): string {
  const cleanBase = base.replace(/[\\/]+$/, "");
  const cleanLeaf = leaf.replace(/^[\\/]+/, "");
  return `${cleanBase}${sep}${cleanLeaf}`;
}

export function replacePathLeaf(fullPath: string, nextLeaf: string, sep: "\\" | "/"): string {
  const idx = Math.max(fullPath.lastIndexOf("/"), fullPath.lastIndexOf("\\"));
  if (idx < 0) return nextLeaf;
  return `${fullPath.slice(0, idx)}${sep}${nextLeaf}`;
}

export function parentOfProfilesRoot(rootPath: string): string {
  const cleaned = rootPath.replace(/[\\/]+$/, "");
  const match = cleaned.match(
    /^(.*)[\\/](CodexProfiles|ClaudeProfiles|GeminiProfiles|OpenCodeProfiles|QwenProfiles)$/i
  );
  return match ? match[1] : cleaned;
}

export function formatShortcut(platform: PlatformInfo, key: string): string {
  if (platform.os === "macos") {
    return `⌘${key}`;
  }
  return `Ctrl+${key}`;
}

export function workdirPlaceholder(os: PlatformOs): string {
  if (os === "windows") return "D:\\Projects\\my-app";
  if (os === "macos") return "/Users/you/Projects/my-app";
  return "/home/you/projects/my-app";
}

export function profilesBasePlaceholder(os: PlatformOs): string {
  if (os === "windows") return "D:\\AI-Profiles";
  if (os === "macos") return "/Volumes/Workspace/AI-Profiles";
  return "/mnt/data/ai-profiles";
}

export function sandboxCachePlaceholder(os: PlatformOs): string {
  if (os === "windows") return "D:\\CodexSandboxCache";
  if (os === "macos") return "/Volumes/Workspace/CodexSandboxCache";
  return "/tmp/codex-sandbox-cache";
}

export function defaultHomeDisplay(os: PlatformOs, defaultHomeName: string): string {
  if (os === "windows") return `%USERPROFILE%\\${defaultHomeName}`;
  return `~/${defaultHomeName}`;
}
