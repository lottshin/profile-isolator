import type { RefObject } from "react";
import type { EngineInfo } from "../../../types/api";
import { useI18n } from "../../../i18n";
import {
  parseQwenConfig,
  patchQwenEnv,
  patchQwenSettings,
  type QwenApiKeyVar,
} from "../../../lib/parsers";
import { SecretApiKeyField, TextField } from "./FormPrimitives";
import { ModelCombobox } from "./ModelCombobox";

interface QwenFormProps {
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

export function QwenForm({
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
}: QwenFormProps) {
  const { dict, fmt } = useI18n();
  const cfg = parseQwenConfig(configDraft, authDraft);

  const handleModelChange = (v: string) => {
    onConfigDraftChange(patchQwenSettings(configDraft, v));
    const patchedEnv = patchQwenEnv(authDraft, { model: v });
    if (patchedEnv !== authDraft) onAuthDraftChange(patchedEnv);
  };

  return (
    <div className="inspector-fields">
      <TextField
        id="inspector-base-url"
        label={dict.inspector.baseUrlLabel}
        value={cfg.baseUrl}
        onChange={(v) => onAuthDraftChange(patchQwenEnv(authDraft, { baseUrl: v }))}
        placeholder={dict.inspector.baseUrlPlaceholderQwen}
        mono
      />

      <ModelCombobox
        id="inspector-model"
        label={dict.inspector.modelLabel}
        value={cfg.model}
        onChange={handleModelChange}
        placeholder={dict.inspector.modelPlaceholderQwen}
        models={availableModels}
        presetModels={presetModels}
        fetchingModels={fetchingModels}
        onFetchModels={onFetchModels}
        disabled={disabled}
      />

      <div className="field">
        <label htmlFor="inspector-qwen-key-var" className="field-label">
          {dict.inspector.qwenKeyVarLabel}
        </label>
        <select
          id="inspector-qwen-key-var"
          className="select mono"
          value={cfg.keyVar}
          onChange={(e) =>
            onAuthDraftChange(
              patchQwenEnv(authDraft, {
                keyVar: e.target.value as QwenApiKeyVar,
                apiKey: cfg.apiKey,
              })
            )
          }
        >
          <option value="DASHSCOPE_API_KEY">DASHSCOPE_API_KEY</option>
          <option value="OPENAI_API_KEY">OPENAI_API_KEY</option>
        </select>
      </div>

      <SecretApiKeyField
        inputRef={apiKeyInputRef}
        label={fmt(dict.inspector.apiKeyLabelQwen, { envVar: cfg.keyVar })}
        value={cfg.apiKey}
        placeholder={dict.inspector.apiKeyPlaceholderQwen}
        onChange={(v) =>
          onAuthDraftChange(patchQwenEnv(authDraft, { apiKey: v, keyVar: cfg.keyVar }))
        }
        onCopyText={onCopyText}
        noteText={dict.inspector.rawAuthNote}
        noteLinkText={fmt(dict.inspector.rawAuthLink, { file: engine.secondaryLabel })}
        onNoteLinkClick={onSwitchToRawSecondary}
      />
    </div>
  );
}
