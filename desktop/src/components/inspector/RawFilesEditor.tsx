import type { EngineInfo, FileValidation } from "../../types/api";
import { useI18n } from "../../i18n";
import { fileCanContainSecrets } from "../../lib/parsers";
import { CodeEditor } from "../ui/CodeEditor";
import { EyeIcon, EyeOffIcon, InfoIcon, RefreshIcon } from "../ui/Icons";

interface RawFilesEditorProps {
  engine: EngineInfo;
  activeFile: "config" | "auth";
  onSelectFile: (which: "config" | "auth") => void;
  configDraft: string;
  configMasked: string;
  configDirty: boolean;
  configValidation: FileValidation | null;
  onConfigChange: (next: string) => void;
  authDraft: string;
  authMasked: string;
  authDirty: boolean;
  authValidation: FileValidation | null;
  onAuthChange: (next: string) => void;
  maskSecrets: boolean;
  onToggleMaskSecrets: () => void;
  onReloadFile: (which: "config" | "auth") => void;
}

export function RawFilesEditor({
  engine,
  activeFile,
  onSelectFile,
  configDraft,
  configMasked,
  configDirty,
  configValidation,
  onConfigChange,
  authDraft,
  authMasked,
  authDirty,
  authValidation,
  onAuthChange,
  maskSecrets,
  onToggleMaskSecrets,
  onReloadFile,
}: RawFilesEditorProps) {
  const { dict } = useI18n();

  const isConfig = activeFile === "config";
  const fileName = isConfig ? engine.primaryLabel : engine.secondaryLabel;
  const hasSecretsInCurrentFile = fileCanContainSecrets(engine.key, activeFile);

  const isReadOnlyMasked = hasSecretsInCurrentFile && maskSecrets;
  const displayedValue = isConfig
    ? isReadOnlyMasked
      ? configMasked
      : configDraft
    : isReadOnlyMasked
      ? authMasked
      : authDraft;

  const activeValidation = isConfig ? configValidation : authValidation;
  const activeDirty = isConfig ? configDirty : authDirty;

  return (
    <div className="raw-editor-wrap">
      <div className="raw-editor-toolbar">
        <div className="file-pill-switch" role="tablist" aria-label="Profile files">
          <button
            id="raw-file-config"
            type="button"
            role="tab"
            aria-selected={isConfig}
            className={`file-pill-btn mono${isConfig ? " active" : ""}`}
            onClick={() => onSelectFile("config")}
          >
            <span>{engine.primaryLabel}</span>
            {configDirty && <span className="dirty-dot" aria-hidden="true" />}
          </button>

          <button
            id="raw-file-auth"
            type="button"
            role="tab"
            aria-selected={!isConfig}
            className={`file-pill-btn mono${!isConfig ? " active" : ""}`}
            onClick={() => onSelectFile("auth")}
          >
            <span>{engine.secondaryLabel}</span>
            {authDirty && <span className="dirty-dot" aria-hidden="true" />}
          </button>
        </div>

        <div className="raw-editor-actions">
          {hasSecretsInCurrentFile && (
            <button
              id="btn-raw-mask-toggle"
              type="button"
              className={`btn btn-xs${maskSecrets ? " btn-soft active" : " btn-ghost"}`}
              onClick={onToggleMaskSecrets}
            >
              {maskSecrets ? <EyeIcon size={12} /> : <EyeOffIcon size={12} />}
              <span>{dict.inspector.rawMaskSecrets}</span>
            </button>
          )}
          <button
            type="button"
            className="btn btn-xs btn-ghost"
            onClick={() => onReloadFile(activeFile)}
            title={dict.common.reload}
          >
            <RefreshIcon size={12} />
            <span>{dict.common.reload}</span>
          </button>
        </div>
      </div>

      {isReadOnlyMasked && (
        <div className="inline-callout warn">
          <InfoIcon size={14} />
          <span>{dict.inspector.rawMaskedBanner}</span>
        </div>
      )}

      <CodeEditor
        id={`raw-code-editor-${activeFile}`}
        value={displayedValue}
        onChange={isConfig ? onConfigChange : onAuthChange}
        readOnly={isReadOnlyMasked}
        fileName={fileName}
        validation={activeValidation}
        dirty={activeDirty}
      />
    </div>
  );
}
