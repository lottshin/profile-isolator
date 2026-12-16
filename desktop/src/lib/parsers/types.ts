import type { EngineId } from "../../types/api";

export interface CodexStructuredConfig {
  model: string;
  modelProvider: string;
  providerName: string;
  baseUrl: string;
  wireApi: string;
  reasoningEffort: string;
  authCredentialsStore: string;
}

export interface ClaudeStructuredConfig {
  baseUrl: string;
  authToken: string;
  model: string;
  opusModel: string;
  sonnetModel: string;
  haikuModel: string;
}

export interface CodexAuthStructured {
  apiKey: string;
}

export interface GeminiStructuredConfig {
  model: string;
  baseUrl: string;
  apiKey: string;
}

export interface OpenCodeStructuredConfig {
  model: string;
  providerId: string;
  baseUrl: string;
  apiKey: string;
}

export type QwenApiKeyVar = "DASHSCOPE_API_KEY" | "OPENAI_API_KEY";

export interface QwenStructuredConfig {
  model: string;
  baseUrl: string;
  apiKey: string;
  keyVar: QwenApiKeyVar;
}

export interface ProviderPreset {
  id: string;
  name: string;
  tagline: string;
  engine: EngineId;
  codex?: Partial<CodexStructuredConfig>;
  claude?: Partial<ClaudeStructuredConfig>;
  gemini?: Partial<GeminiStructuredConfig>;
  opencode?: Partial<OpenCodeStructuredConfig>;
  qwen?: Partial<QwenStructuredConfig>;
}
