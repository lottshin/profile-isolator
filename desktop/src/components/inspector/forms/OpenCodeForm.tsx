import type { RefObject } from "react";
import type { EngineInfo } from "../../../types/api";
import { useI18n } from "../../../i18n";
import {
  parseOpenCodeConfig,
  patchOpenCodeAuth,
  patchOpenCodeConfig,
} from "../../../lib/parsers";
import { SecretApiKeyField, TextField } from "./FormPrimitives";

interface OpenCodeFormProps {
  engine: EngineInfo;
  configDraft: string;
  authDraft: string;
  onConfigDraftChange: (next: string) => void;
  onAuthDraftChange: (next: string) => void;
  onSwitchToRawSecondary: () => void;
  onCopyText: (value: string) => void;
  apiKeyInputRef: RefObject<HTMLInputElement | null>;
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
}: OpenCodeFormProps) {
  const { dict, fmt } = useI18n();
  const cfg = parseOpenCodeConfig(configDraft, authDraft);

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

      <TextField
        id="inspector-model"
        label={dict.inspector.modelLabel}
        value={cfg.model}
        onChange={(v) => onConfigDraftChange(patchOpenCodeConfig(configDraft, { model: v }))}
        placeholder={dict.inspector.modelPlaceholderOpenCode}
        mono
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
