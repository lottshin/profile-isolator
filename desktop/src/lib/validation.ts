export type ProfileNameError =
  | "empty"
  | "leading"
  | "invalid_chars"
  | "trailing"
  | "reserved"
  | "duplicate";

const INVALID_PATH_CHARS_RE = /[\\/:*?"<>|\u0000-\u001f]/;
const WINDOWS_RESERVED_RE = /^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(\.|$)/i;

/**
 * Validates a profile folder name against cross-platform filesystem constraints
 * (POSIX + Windows) and optional case-insensitive uniqueness within an engine.
 */
export function validateProfileName(
  name: string,
  options?: {
    existingNames?: readonly string[];
    ignoreName?: string | null;
  }
): ProfileNameError | null {
  const trimmed = name.trim();
  if (!trimmed) return "empty";

  // Reject hidden/system-prefixed names and dot traversal
  if (
    trimmed === "." ||
    trimmed === ".." ||
    trimmed.startsWith(".") ||
    trimmed.startsWith("_")
  ) {
    return "leading";
  }

  // Check trailing space or period on raw input (Windows forbids trailing dots/spaces)
  if (name.endsWith(" ") || name.endsWith(".") || trimmed.endsWith(".")) {
    return "trailing";
  }

  // Reject path separators, Windows-illegal filename characters, and control chars
  if (INVALID_PATH_CHARS_RE.test(trimmed)) {
    return "invalid_chars";
  }

  // Reject Windows reserved device names (e.g. CON, NUL, PRN, AUX, COM1..COM9, LPT1..LPT9)
  if (WINDOWS_RESERVED_RE.test(trimmed)) {
    return "reserved";
  }

  // Optional case-insensitive duplicate check within the active CLI engine
  if (options?.existingNames && options.existingNames.length > 0) {
    const lower = trimmed.toLowerCase();
    const ignoreLower = options.ignoreName?.trim().toLowerCase() ?? null;
    const dup = options.existingNames.some((existing) => {
      const exLower = existing.trim().toLowerCase();
      if (ignoreLower && exLower === ignoreLower) return false;
      return exLower === lower;
    });
    if (dup) return "duplicate";
  }

  return null;
}

export function formatProfileNameError(
  err: ProfileNameError | null,
  messages: {
    nameEmpty: string;
    nameLeading: string;
    nameInvalidChars: string;
    nameTrailing: string;
    nameReserved: string;
    nameDuplicate: string;
    nameInvalid: string;
  }
): string | null {
  if (!err) return null;
  switch (err) {
    case "empty":
      return messages.nameEmpty;
    case "leading":
      return messages.nameLeading;
    case "invalid_chars":
      return messages.nameInvalidChars;
    case "trailing":
      return messages.nameTrailing;
    case "reserved":
      return messages.nameReserved;
    case "duplicate":
      return messages.nameDuplicate;
    default:
      return messages.nameInvalid;
  }
}

/**
 * Isolation-critical and shell/loader-hook environment variables managed strictly
 * by Profile Isolator or blocked for safety. Mirrors desktop/src-tauri Rust meta.rs.
 */
export const RESERVED_ENV_KEYS = [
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
] as const;

const RESERVED_ENV_KEY_SET: ReadonlySet<string> = new Set(RESERVED_ENV_KEYS);
const ENV_KEY_RE = /^[A-Za-z_][A-Za-z0-9_]*$/;
export const CONTROL_CHAR_RE = /[\u0000-\u001F\u007F-\u009F]/;

export const MAX_NOTE_LENGTH = 120;
export const MAX_EXTRA_ENV_ENTRIES = 100;
export const MAX_ENV_KEY_LEN = 128;
export const MAX_ENV_VAL_LEN = 8192;

export type EnvKeyError = "empty" | "too_long" | "invalid" | "reserved";

export interface EnvEntryInput {
  id?: string;
  key: string;
  value: string;
}

export type EnvEntriesErrorCode =
  | "too_many"
  | "missing_key"
  | "key_too_long"
  | "invalid_key"
  | "reserved_key"
  | "duplicate_key"
  | "value_too_long"
  | "value_newline";

export type EnvErrorField = "key" | "value" | "both";

export interface EnvEntriesError {
  code: EnvEntriesErrorCode;
  index: number;
  key: string;
  field: EnvErrorField;
}

export type ProfileNoteError = "note_too_long" | "note_control_chars";

export function isReservedEnvKey(key: string): boolean {
  const upper = key.trim().toUpperCase();
  if (!upper) return false;
  return (
    RESERVED_ENV_KEY_SET.has(upper) ||
    upper.startsWith("LD_") ||
    upper.startsWith("DYLD_")
  );
}

/**
 * Validates a single environment variable key (POSIX identifier syntax, length, and non-reserved).
 */
export function validateEnvKey(rawKey: string): EnvKeyError | null {
  if (CONTROL_CHAR_RE.test(rawKey)) return "invalid";
  const key = rawKey.trim();
  if (!key) return "empty";
  if (key.length > MAX_ENV_KEY_LEN) return "too_long";
  if (!ENV_KEY_RE.test(key)) return "invalid";
  if (isReservedEnvKey(key)) return "reserved";
  return null;
}

/**
 * Validates a list of editable env var rows.
 * Rows where both key and value are blank are ignored (omitted on save).
 * Duplicate keys are checked case-insensitively for Windows compatibility.
 */
export function validateEnvEntries(entries: readonly EnvEntryInput[]): EnvEntriesError | null {
  const seen = new Set<string>();
  let nonEmptyCount = 0;
  for (let i = 0; i < entries.length; i += 1) {
    const entry = entries[i];
    const trimmedKey = entry.key.trim();
    const value = entry.value;

    if (!trimmedKey && value.trim() === "") {
      continue;
    }
    nonEmptyCount += 1;
    if (nonEmptyCount > MAX_EXTRA_ENV_ENTRIES) {
      return { code: "too_many", index: i, key: trimmedKey, field: "both" };
    }
    if (!trimmedKey) {
      return { code: "missing_key", index: i, key: "", field: "key" };
    }
    const keyErr = validateEnvKey(entry.key);
    if (keyErr === "too_long") {
      return { code: "key_too_long", index: i, key: trimmedKey, field: "key" };
    }
    if (keyErr === "invalid") {
      return { code: "invalid_key", index: i, key: trimmedKey, field: "key" };
    }
    if (keyErr === "reserved") {
      return { code: "reserved_key", index: i, key: trimmedKey, field: "key" };
    }
    const upper = trimmedKey.toUpperCase();
    if (seen.has(upper)) {
      return { code: "duplicate_key", index: i, key: trimmedKey, field: "key" };
    }
    seen.add(upper);

    if (CONTROL_CHAR_RE.test(value)) {
      return { code: "value_newline", index: i, key: trimmedKey, field: "value" };
    }
    if (Array.from(value).length > MAX_ENV_VAL_LEN) {
      return { code: "value_too_long", index: i, key: trimmedKey, field: "value" };
    }
  }
  return null;
}

/**
 * Converts editable env var rows into a clean trimmed-key record, skipping blank/invalid rows.
 * Uses Object.defineProperty so keys such as "__proto__" are stored as own enumerable properties.
 */
export function normalizeEnvEntries(entries: readonly EnvEntryInput[]): Record<string, string> {
  const out: Record<string, string> = {};
  const seen = new Set<string>();
  for (const entry of entries) {
    const trimmedKey = entry.key.trim();
    if (!trimmedKey && entry.value.trim() === "") continue;
    if (validateEnvKey(entry.key) !== null) continue;
    if (CONTROL_CHAR_RE.test(entry.value)) continue;
    if (Array.from(entry.value).length > MAX_ENV_VAL_LEN) continue;
    const upper = trimmedKey.toUpperCase();
    if (seen.has(upper)) continue;
    if (seen.size >= MAX_EXTRA_ENV_ENTRIES) break;
    seen.add(upper);
    Object.defineProperty(out, trimmedKey, {
      value: entry.value,
      enumerable: true,
      writable: true,
      configurable: true,
    });
  }
  return out;
}

export function validateProfileNote(note: string): ProfileNoteError | null {
  if (CONTROL_CHAR_RE.test(note)) {
    return "note_control_chars";
  }
  if (Array.from(note.trim()).length > MAX_NOTE_LENGTH) {
    return "note_too_long";
  }
  return null;
}

const SECRET_KEY_SUBSTRINGS = [
  "API_KEY",
  "APIKEY",
  "AUTH_TOKEN",
  "ACCESS_KEY",
  "SECRET",
  "TOKEN",
  "PASSWORD",
  "PASSWD",
  "PASSPHRASE",
  "PRIVATE_KEY",
  "CREDENTIAL",
  "AUTHORIZATION",
  "COOKIE",
  "BEARER",
] as const;
const SECRET_KEY_SEGMENTS = new Set(["KEY", "AUTH", "PASS", "JWT", "PRIVATE"]);
export const URL_CREDENTIALS_RE = /[a-z][a-z0-9+.-]*:\/\/[^/\s?#]+@/i;

export function isSensitiveEnvKey(key: string): boolean {
  const upper = key.trim().toUpperCase();
  if (!upper) return false;
  if (SECRET_KEY_SUBSTRINGS.some((sub) => upper.includes(sub))) return true;
  return upper.split("_").some((seg) => SECRET_KEY_SEGMENTS.has(seg));
}

export function isSensitiveEnvEntry(key: string, value: string): boolean {
  return isSensitiveEnvKey(key) || URL_CREDENTIALS_RE.test(value);
}

