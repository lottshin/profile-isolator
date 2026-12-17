import { useMemo, type RefObject } from "react";
import type { EngineInfo } from "../../../types/api";
import { useI18n } from "../../../i18n";
import {
  parseOpenCodeConfig,
  patchOpenCodeAuth,
  patchOpenCodeConfig,
} from "../../../lib/parsers";
import { SecretApiKeyField, TextField } from "./FormPrimitives";
import { ModelCombobox } from "./ModelCombobox";

/**
 * Prefixes endpoint-native OpenCode model IDs with `<providerId>/` unless already prefixed.
 */
export function prefixOpenCodeModels(
  models: readonly string[],
  providerId: string
): string[] {
  const pid = providerId.trim();
  if (!pid) return [...models];
  const prefix = `${pid}/`;
  return models.map((raw) => {
    const m = raw.trim();
    if (!m) return "";
    return m.startsWith(prefix) ? m : `${prefix}${m}`;
  });
}

interface OpenCodeFormProps {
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

export function OpenCodeForm({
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
}: OpenCodeFormProps) {
  const { dict, fmt } = useI18n();
  const cfg = parseOpenCodeConfig(configDraft, authDraft);
  const prefixedModels = useMemo(
    () => prefixOpenCodeModels(availableModels, cfg.providerId),
    [availableModels, cfg.providerId]
  );

  return (
    <div className="inspector-fields">
      <TextField
        id="inspector-base-url"
        label={dict.inspector.baseUrlLabel}
        value={cfg.baseUrl}
        onChange={(v) => onConfigDraftChange(patchOpenCodeConfig(configDraft, { baseUrl: v }))}
        placeholder={dict.inspector.baseUrlPlaceholderOpenCode}
        mono
      />

      <ModelCombobox
        id="inspector-model"
        label={dict.inspector.modelLabel}
        value={cfg.model}
        onChange={(v) => onConfigDraftChange(patchOpenCodeConfig(configDraft, { model: v }))}
        placeholder={dict.inspector.modelPlaceholderOpenCode}
        models={prefixedModels}
        presetModels={presetModels}
        fetchingModels={fetchingModels}
        onFetchModels={onFetchModels}
        disabled={disabled}
      />

      <TextField
        id="inspector-opencode-provider"
        label={dict.inspector.providerIdLabel}
        value={cfg.providerId}
        onChange={(v) =>
          onConfigDraftChange(patchOpenCodeConfig(configDraft, { providerId: v }))
        }
        placeholder={dict.inspector.openCodeProviderPlaceholder}
        mono
      />

      <SecretApiKeyField
        inputRef={apiKeyInputRef}
        label={fmt(dict.inspector.apiKeyLabelOpenCode, {
          provider: cfg.providerId || "anthropic",
        })}
        value={cfg.apiKey}
        placeholder={dict.inspector.apiKeyPlaceholderOpenCode}
        onChange={(v) => onAuthDraftChange(patchOpenCodeAuth(authDraft, cfg.providerId, v))}
        onCopyText={onCopyText}
        noteText={dict.inspector.rawAuthNote}
        noteLinkText={fmt(dict.inspector.rawAuthLink, { file: engine.secondaryLabel })}
        onNoteLinkClick={onSwitchToRawSecondary}
      />
    </div>
  );
}
