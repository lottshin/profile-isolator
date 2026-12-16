import type { FileValidation } from "../../types/api";
import { validateEnvLocal } from "./dotenv";
import { validateJsonLocal } from "./jsonc";
import { validateTomlLocal } from "./toml";

export * from "./types";
export * from "./toml";
export * from "./jsonc";
export * from "./dotenv";
export * from "./secrets";
export * from "./presets";

export function validateFileLocal(
  engine: string,
  which: "config" | "auth",
  content: string
): FileValidation {
  if (engine === "codex" && which === "config") {
    return validateTomlLocal(content);
  }
  if ((engine === "gemini" || engine === "qwen") && which === "auth") {
    return validateEnvLocal(content);
  }
  if (engine === "opencode" && which === "config") {
    return validateJsonLocal(content, true);
  }
  return validateJsonLocal(content);
}
