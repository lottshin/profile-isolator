import { useState, type RefObject } from "react";
import { useI18n } from "../../../i18n";
import { parseClaudeConfig, patchClaudeConfig } from "../../../lib/parsers";
import { ChevronRightIcon } from "../../ui/Icons";
import { SecretApiKeyField, TextField } from "./FormPrimitives";
import { ModelCombobox } from "./ModelCombobox";

interface ClaudeFormProps {
  configDraft: string;
  onConfigDraftChange: (next: string) => void;
  onSwitchToRawSecondary: () => void;
  onCopyText: (value: string) => void;
  apiKeyInputRef: RefObject<HTMLInputElement | null>;
  availableModels?: readonly string[];
  presetModels?: readonly string[];
  fetchingModels?: boolean;
  onFetchModels?: () => void;
  disabled?: boolean;
}

export function ClaudeForm({
  configDraft,
  onConfigDraftChange,
  onSwitchToRawSecondary,
  onCopyText,
  apiKeyInputRef,
  availableModels = [],
  presetModels = [],
  fetchingModels = false,
  onFetchModels,
  disabled = false,
}: ClaudeFormProps) {
  const { dict, fmt } = useI18n();
  const [tiersExpanded, setTiersExpanded] = useState(false);
  const cfg = parseClaudeConfig(configDraft);

  const tierOverrideCount = [cfg.opusModel, cfg.sonnetModel, cfg.haikuModel].filter((v) =>
    Boolean(v.trim())
  ).length;

  return (
    <div className="inspector-fields">
      <TextField
        id="inspector-base-url"
        label={dict.inspector.baseUrlLabel}
        value={cfg.baseUrl}
        onChange={(v) => onConfigDraftChange(patchClaudeConfig(configDraft, { baseUrl: v }))}
        placeholder={dict.inspector.baseUrlPlaceholderClaude}
        mono
      />

      <ModelCombobox
        id="inspector-model"
        label={dict.inspector.modelLabel}
        value={cfg.model}
        onChange={(v) => onConfigDraftChange(patchClaudeConfig(configDraft, { model: v }))}
        placeholder={dict.inspector.modelPlaceholderClaude}
        models={availableModels}
        presetModels={presetModels}
        fetchingModels={fetchingModels}
        onFetchModels={onFetchModels}
        disabled={disabled}
      />

      <div className={`disclosure-block${tiersExpanded ? " open" : ""}`}>
        <button
          type="button"
          className="disclosure-trigger"
          aria-expanded={tiersExpanded}
          onClick={() => setTiersExpanded((v) => !v)}
        >
          <span className={`disclosure-chevron${tiersExpanded ? " open" : ""}`}>
            <ChevronRightIcon size={13} />
          </span>
          <span>{dict.inspector.tierOverridesTitle}</span>
          {tierOverrideCount > 0 && (
            <span className="pill-badge pill-accent">
              {fmt(dict.inspector.tierOverridesCount, { count: tierOverrideCount })}
            </span>
          )}
        </button>

        {tiersExpanded && (
          <div className="disclosure-body">
            <div className="form-grid-3">
              <ModelCombobox
                id="inspector-opus"
                label={dict.inspector.opusModel}
                value={cfg.opusModel}
                onChange={(v) =>
                  onConfigDraftChange(patchClaudeConfig(configDraft, { opusModel: v }))
                }
                placeholder="claude-opus-4-1"
                models={availableModels}
                presetModels={presetModels}
                fetchingModels={fetchingModels}
                onFetchModels={onFetchModels}
                disabled={disabled}
                small
              />
              <ModelCombobox
                id="inspector-sonnet"
                label={dict.inspector.sonnetModel}
                value={cfg.sonnetModel}
                onChange={(v) =>
                  onConfigDraftChange(patchClaudeConfig(configDraft, { sonnetModel: v }))
                }
                placeholder="claude-sonnet-4-5"
                models={availableModels}
                presetModels={presetModels}
                fetchingModels={fetchingModels}
                onFetchModels={onFetchModels}
                disabled={disabled}
                small
              />
              <ModelCombobox
                id="inspector-haiku"
                label={dict.inspector.haikuModel}
                value={cfg.haikuModel}
                onChange={(v) =>
                  onConfigDraftChange(patchClaudeConfig(configDraft, { haikuModel: v }))
                }
                placeholder="claude-haiku-3-5"
                models={availableModels}
                presetModels={presetModels}
                fetchingModels={fetchingModels}
                onFetchModels={onFetchModels}
                disabled={disabled}
                small
                menuAlign="right"
              />
            </div>
          </div>
        )}
      </div>

      <SecretApiKeyField
        inputRef={apiKeyInputRef}
        label={dict.inspector.apiKeyLabelClaude}
        value={cfg.authToken}
        placeholder={dict.inspector.apiKeyPlaceholderClaude}
        onChange={(v) => onConfigDraftChange(patchClaudeConfig(configDraft, { authToken: v }))}
        onCopyText={onCopyText}
        noteText={dict.inspector.claudeOAuthNote}
        noteLinkText={dict.inspector.claudeOAuthLink}
        onNoteLinkClick={onSwitchToRawSecondary}
      />
    </div>
  );
}
