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
