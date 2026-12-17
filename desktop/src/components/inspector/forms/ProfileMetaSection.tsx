import { useEffect, useState } from "react";
import { useI18n } from "../../../i18n";
import {
  isSensitiveEnvEntry,
  MAX_NOTE_LENGTH,
  type EnvErrorField,
} from "../../../lib/validation";
import { EyeIcon, EyeOffIcon, PlusIcon, TrashIcon } from "../../ui/Icons";

export interface EnvDraftRow {
  id: string;
  key: string;
  value: string;
}

interface ProfileMetaSectionProps {
  note: string;
  onNoteChange: (next: string) => void;
  envRows: EnvDraftRow[];
  onAddEnvRow: () => void;
  onUpdateEnvRow: (id: string, patch: { key?: string; value?: string }) => void;
  onRemoveEnvRow: (id: string) => void;
  errorMessage: string | null;
  invalidRowIndex: number | null;
  invalidRowField?: EnvErrorField | null;
  noteInvalid?: boolean;
  disabled?: boolean;
}

const NOTE_COUNTER_THRESHOLD = 90;

export function ProfileMetaSection({
  note,
  onNoteChange,
  envRows,
  onAddEnvRow,
  onUpdateEnvRow,
  onRemoveEnvRow,
  errorMessage,
  invalidRowIndex,
  invalidRowField = "both",
  noteInvalid = false,
  disabled = false,
}: ProfileMetaSectionProps) {
  const { dict, fmt } = useI18n();
  const [revealedIds, setRevealedIds] = useState<Record<string, boolean>>({});

  useEffect(() => {
    setRevealedIds((prev) => {
      const validIds = new Set(envRows.map((r) => r.id));
      let changed = false;
      const next: Record<string, boolean> = {};
      for (const [id, shown] of Object.entries(prev)) {
        if (validIds.has(id) && shown) {
          next[id] = true;
        } else {
          changed = true;
        }
      }
      return changed ? next : prev;
    });
  }, [envRows]);

  const noteLen = Array.from(note).length;
  const noteOverLimit = Array.from(note.trim()).length > MAX_NOTE_LENGTH;
  const isNoteInvalid = noteOverLimit || noteInvalid;
  const nonEmptyEnvCount = envRows.filter(
    (r) => r.key.trim().length > 0 || r.value.trim().length > 0
  ).length;

  const toggleReveal = (id: string) => {
    setRevealedIds((prev) => ({ ...prev, [id]: !prev[id] }));
  };

  return (
    <section className="inspector-section" aria-label={dict.inspector.metaTitle}>
      <div className="inspector-section-head row">
        <h3 className="inspector-section-title">{dict.inspector.metaTitle}</h3>
        {nonEmptyEnvCount > 0 && (
          <span className="pill-badge tabular">
            {fmt(dict.inspector.metaEnvCount, { count: nonEmptyEnvCount })}
          </span>
        )}
      </div>

      <div className="inspector-fields">
        {/* Short Note */}
        <div className="field">
          <div className="field-label-row">
            <label htmlFor="inspector-profile-note" className="field-label">
              {dict.inspector.metaNoteLabel}
            </label>
            {noteLen > NOTE_COUNTER_THRESHOLD && (
              <span
                className={`meta-note-counter tabular${noteOverLimit ? " err" : ""}`}
                aria-live="polite"
              >
                {noteLen}/{MAX_NOTE_LENGTH}
              </span>
            )}
          </div>
          <input
            id="inspector-profile-note"
            type="text"
            className={`input${isNoteInvalid ? " invalid" : ""}`}
            value={note}
            onChange={(e) => onNoteChange(e.target.value)}
            placeholder={dict.inspector.metaNotePlaceholder}
            disabled={disabled}
          />
        </div>

        {/* Extra Environment Variables */}
        <div className="field">
          <div className="field-label-row">
            <span className="field-label">{dict.inspector.metaEnvLabel}</span>
            <button
              id="btn-add-env-var"
              type="button"
              className="btn btn-xs btn-soft"
              onClick={onAddEnvRow}
              disabled={disabled}
            >
              <PlusIcon size={12} />
              <span>{dict.inspector.metaEnvAdd}</span>
            </button>
          </div>

          {envRows.length === 0 ? (
            <p className="field-hint">{dict.inspector.metaEnvEmpty}</p>
          ) : (
            <div className="env-editor-list">
              {envRows.map((row, idx) => {
                const sensitive = isSensitiveEnvEntry(row.key, row.value);
                const revealed = Boolean(revealedIds[row.id]);
                const rowInvalid = invalidRowIndex === idx;
                const keyInvalid =
                  rowInvalid && (invalidRowField === "key" || invalidRowField === "both");
                const valueInvalid =
                  rowInvalid && (invalidRowField === "value" || invalidRowField === "both");
                return (
                  <div key={row.id} className="env-editor-row">
                    <input
                      type="text"
                      className={`input input-sm mono env-editor-key${keyInvalid ? " invalid" : ""}`}
                      value={row.key}
                      onChange={(e) => onUpdateEnvRow(row.id, { key: e.target.value })}
                      placeholder={dict.inspector.metaEnvKeyPlaceholder}
                      aria-label={dict.inspector.metaEnvKeyPlaceholder}
                      disabled={disabled}
                      autoComplete="off"
                      spellCheck={false}
                    />
                    <div className="env-editor-value-wrap">
                      <input
                        type={sensitive && !revealed ? "password" : "text"}
                        className={`input input-sm mono env-editor-value${
                          sensitive ? " has-toggle" : ""
                        }${valueInvalid ? " invalid" : ""}`}
                        value={row.value}
                        onChange={(e) => onUpdateEnvRow(row.id, { value: e.target.value })}
                        placeholder={dict.inspector.metaEnvValuePlaceholder}
                        aria-label={dict.inspector.metaEnvValuePlaceholder}
                        disabled={disabled}
                        autoComplete="off"
                        spellCheck={false}
                      />
                      {sensitive && (
                        <button
                          type="button"
                          className="env-value-eye-btn"
                          onClick={() => toggleReveal(row.id)}
                          disabled={disabled}
                          title={
                            revealed
                              ? dict.inspector.metaEnvHideValue
                              : dict.inspector.metaEnvShowValue
                          }
                          aria-label={
                            revealed
                              ? dict.inspector.metaEnvHideValue
                              : dict.inspector.metaEnvShowValue
                          }
                        >
                          {revealed ? <EyeOffIcon size={13} /> : <EyeIcon size={13} />}
                        </button>
                      )}
                    </div>
                    <button
                      type="button"
                      className="btn-icon-ghost danger env-editor-remove"
                      onClick={() => onRemoveEnvRow(row.id)}
                      disabled={disabled}
                      title={dict.inspector.metaEnvRemove}
                      aria-label={dict.inspector.metaEnvRemove}
                    >
                      <TrashIcon size={13} />
                    </button>
                  </div>
                );
              })}
            </div>
          )}

          {errorMessage && (
            <div id="inspector-meta-error" className="field-error" role="alert">
              {errorMessage}
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
