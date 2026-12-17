import type { RefObject } from "react";
import { useI18n } from "../../../i18n";
import {
  parseCodexAuth,
  parseCodexConfig,
  patchCodexAuth,
  patchCodexConfig,
} from "../../../lib/parsers";
import { AlertIcon } from "../../ui/Icons";
import { SecretApiKeyField, TextField } from "./FormPrimitives";
import { ModelCombobox } from "./ModelCombobox";

interface CodexFormProps {
  configDraft: string;
  authDraft: string;
  onConfigDraftChange: (next: string) => void;
  onAuthDraftChange: (next: string) => void;
  onCopyText: (value: string) => void;
  apiKeyInputRef: RefObject<HTMLInputElement | null>;
  availableModels?: readonly string[];
  presetModels?: readonly string[];
  fetchingModels?: boolean;
  onFetchModels?: () => void;
  disabled?: boolean;
}

export function CodexForm({
  configDraft,
  authDraft,
  onConfigDraftChange,
  onAuthDraftChange,
  onCopyText,
  apiKeyInputRef,
  availableModels = [],
  presetModels = [],
  fetchingModels = false,
  onFetchModels,
  disabled = false,
}: CodexFormProps) {
  const { dict } = useI18n();
  const cfg = parseCodexConfig(configDraft);
  const auth = parseCodexAuth(authDraft);
  const isFileStore = cfg.authCredentialsStore === "file";
  const isKeyringStore =
    cfg.authCredentialsStore === "keyring" || cfg.authCredentialsStore === "auto";

  return (
    <div className="inspector-fields">
      <TextField
        id="inspector-base-url"
        label={dict.inspector.baseUrlLabel}
        value={cfg.baseUrl}
        onChange={(v) => onConfigDraftChange(patchCodexConfig(configDraft, { baseUrl: v }))}
        placeholder={dict.inspector.baseUrlPlaceholderCodex}
        mono
      />

      <ModelCombobox
        id="inspector-model"
        label={dict.inspector.modelLabel}
        value={cfg.model}
        onChange={(v) => onConfigDraftChange(patchCodexConfig(configDraft, { model: v }))}
        placeholder={dict.inspector.modelPlaceholderCodex}
        models={availableModels}
        presetModels={presetModels}
        fetchingModels={fetchingModels}
        onFetchModels={onFetchModels}
        disabled={disabled}
      />

      <div className="form-grid-2">
        <TextField
          id="inspector-provider-id"
          label={dict.inspector.providerIdLabel}
          value={cfg.modelProvider}
          onChange={(v) =>
            onConfigDraftChange(patchCodexConfig(configDraft, { modelProvider: v }))
          }
          placeholder={dict.inspector.providerIdPlaceholder}
          mono
        />
        <TextField
          id="inspector-provider-name"
          label={dict.inspector.providerNameLabel}
          value={cfg.providerName}
          onChange={(v) =>
            onConfigDraftChange(patchCodexConfig(configDraft, { providerName: v }))
          }
          placeholder={dict.inspector.providerNamePlaceholder}
        />
      </div>

      <div className="form-grid-2">
        <div className="field">
          <label htmlFor="inspector-wire-api" className="field-label">
            {dict.inspector.wireApiLabel}
          </label>
          <select
            id="inspector-wire-api"
            className="select"
            value={cfg.wireApi || "responses"}
            onChange={(e) =>
              onConfigDraftChange(patchCodexConfig(configDraft, { wireApi: e.target.value }))
            }
          >
            <option value="responses">{dict.inspector.wireResponses}</option>
            <option value="chat">{dict.inspector.wireChat}</option>
          </select>
        </div>

        <div className="field">
          <label htmlFor="inspector-reasoning" className="field-label">
            {dict.inspector.reasoningLabel}
          </label>
          <select
            id="inspector-reasoning"
            className="select"
            value={cfg.reasoningEffort}
            onChange={(e) =>
              onConfigDraftChange(
                patchCodexConfig(configDraft, { reasoningEffort: e.target.value })
              )
            }
          >
            <option value="">{dict.inspector.reasoningDefault}</option>
            <option value="minimal">minimal</option>
            <option value="low">low</option>
            <option value="medium">medium</option>
            <option value="high">high</option>
          </select>
        </div>
      </div>

      <SecretApiKeyField
        inputRef={apiKeyInputRef}
        label={dict.inspector.apiKeyLabelCodex}
        value={auth.apiKey}
        placeholder={dict.inspector.apiKeyPlaceholderCodex}
        onChange={(v) => onAuthDraftChange(patchCodexAuth(authDraft, v))}
        onCopyText={onCopyText}
      />

      <label className="checkline codex-file-auth-row">
        <input
          id="inspector-codex-file-auth"
          type="checkbox"
          checked={isFileStore}
          onChange={(e) =>
            onConfigDraftChange(
              patchCodexConfig(configDraft, {
                authCredentialsStore: e.target.checked ? "file" : "",
              })
            )
          }
        />
        <span>{dict.inspector.codexFileAuthLabel}</span>
        <code className="inline-code-pill mono">cli_auth_credentials_store = "file"</code>
      </label>

      {isKeyringStore && (
        <div className="inline-callout warn">
          <AlertIcon size={14} />
          <span>{dict.inspector.codexKeyringWarn}</span>
        </div>
      )}
    </div>
  );
}
