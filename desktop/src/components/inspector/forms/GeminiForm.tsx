import type { RefObject } from "react";
import type { EngineInfo } from "../../../types/api";
import { useI18n } from "../../../i18n";
import {
  parseGeminiConfig,
  patchGeminiEnv,
  patchGeminiSettings,
} from "../../../lib/parsers";
import { SecretApiKeyField, TextField } from "./FormPrimitives";
import { ModelCombobox } from "./ModelCombobox";

interface GeminiFormProps {
  engine: EngineInfo;
  configDraft: string;
  authDraft: string;
  onConfigDraftChange: (next: string) => void;
  onAuthDraftChange: (next: string) => void;
  onSwitchToRawSecondary: () => void;
  onCopyText: (value: string) => void;
  apiKeyInputRef: RefObject<HTMLInputElement | null>;
  availableModels?: readonly string[];
  presetModels?: readonly string[];
  fetchingModels?: boolean;
  onFetchModels?: () => void;
  disabled?: boolean;
}

export function GeminiForm({
  engine,
  configDraft,
  authDraft,
  onConfigDraftChange,
  onAuthDraftChange,
  onSwitchToRawSecondary,
  onCopyText,
  apiKeyInputRef,
  availableModels = [],
  presetModels = [],
  fetchingModels = false,
  onFetchModels,
  disabled = false,
}: GeminiFormProps) {
  const { dict, fmt } = useI18n();
  const cfg = parseGeminiConfig(configDraft, authDraft);

  const handleModelChange = (v: string) => {
    onConfigDraftChange(patchGeminiSettings(configDraft, v));
    const patchedEnv = patchGeminiEnv(authDraft, { model: v });
    if (patchedEnv !== authDraft) onAuthDraftChange(patchedEnv);
  };

  return (
    <div className="inspector-fields">
      <TextField
        id="inspector-base-url"
        label={dict.inspector.baseUrlLabel}
        value={cfg.baseUrl}
        onChange={(v) => onAuthDraftChange(patchGeminiEnv(authDraft, { baseUrl: v }))}
        placeholder={dict.inspector.baseUrlPlaceholderGemini}
        mono
      />

      <ModelCombobox
        id="inspector-model"
        label={dict.inspector.modelLabel}
        value={cfg.model}
        onChange={handleModelChange}
        placeholder={dict.inspector.modelPlaceholderGemini}
        models={availableModels}
        presetModels={presetModels}
        fetchingModels={fetchingModels}
        onFetchModels={onFetchModels}
        disabled={disabled}
      />

      <SecretApiKeyField
        inputRef={apiKeyInputRef}
        label={dict.inspector.apiKeyLabelGemini}
        value={cfg.apiKey}
        placeholder={dict.inspector.apiKeyPlaceholderGemini}
        onChange={(v) => onAuthDraftChange(patchGeminiEnv(authDraft, { apiKey: v }))}
        onCopyText={onCopyText}
        noteText={dict.inspector.rawAuthNote}
        noteLinkText={fmt(dict.inspector.rawAuthLink, { file: engine.secondaryLabel })}
        onNoteLinkClick={onSwitchToRawSecondary}
      />
    </div>
  );
}
