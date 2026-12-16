import { useEffect, useState } from "react";
import type { EngineInfo, PlatformInfo } from "../../types/api";
import { useI18n } from "../../i18n";
import { getPresetsForEngine, type ProviderPreset } from "../../lib/parsers";
import { engineDisplayName, engineTileName } from "../../lib/format";
import { defaultHomeDisplay } from "../../lib/platform";
import { formatProfileNameError, validateProfileName } from "../../lib/validation";
import { EngineBrandIcon, InfoIcon } from "../ui/Icons";
import { Modal } from "../ui/Modal";

interface NewProfileModalProps {
  open: boolean;
  engines: EngineInfo[];
  existingNamesByEngine: Record<string, string[]>;
  initialEngineKey: string;
  initialFromCurrent: boolean;
  platform: PlatformInfo;
  busy: boolean;
  onClose: () => void;
  onSubmit: (
    engineKey: string,
    name: string,
    fromCurrent: boolean,
    preset: ProviderPreset | null
  ) => Promise<void>;
}

export function NewProfileModal({
  open,
  engines,
  existingNamesByEngine,
  initialEngineKey,
  initialFromCurrent,
  platform,
  busy,
  onClose,
  onSubmit,
}: NewProfileModalProps) {
  const { dict, fmt } = useI18n();
  const [engineKey, setEngineKey] = useState(initialEngineKey || "codex");
  const [name, setName] = useState("");
  const [fromCurrent, setFromCurrent] = useState(initialFromCurrent);
  const [selectedPresetId, setSelectedPresetId] = useState<string>("");
  const [touched, setTouched] = useState(false);

  useEffect(() => {
    if (open) {
      setEngineKey(initialEngineKey || engines[0]?.key || "codex");
      setName("");
      setFromCurrent(initialFromCurrent);
      setSelectedPresetId("");
      setTouched(false);
    }
  }, [open, initialEngineKey, initialFromCurrent, engines]);

  const activeEngine = engines.find((e) => e.key === engineKey) ?? engines[0];
  const presets = getPresetsForEngine(engineKey);
  const existingNames = existingNamesByEngine[engineKey] ?? [];
  const homeDisplay = activeEngine
    ? defaultHomeDisplay(platform.os, activeEngine.defaultHomeName)
    : "~/.codex";

  const nameErr = validateProfileName(name, { existingNames });
  const nameErrText = touched ? formatProfileNameError(nameErr, dict.modals.newProfile) : null;

  const handleEngineSwitch = (nextKey: string) => {
    setEngineKey(nextKey);
    setSelectedPresetId("");
  };

  const handleSubmit = async () => {
    setTouched(true);
    if (nameErr) return;
    const chosenPreset = !fromCurrent
      ? presets.find((p) => p.id === selectedPresetId) ?? null
      : null;
    await onSubmit(engineKey, name.trim(), fromCurrent, chosenPreset);
  };

  return (
    <Modal
      id="modal-new-profile"
      open={open}
      onClose={onClose}
      title={dict.modals.newProfile.title}
      variant="wide"
      footer={
        <>
          <button type="button" className="btn btn-soft" onClick={onClose} disabled={busy}>
            {dict.common.cancel}
          </button>
          <button
            id="btn-create-profile-submit"
            type="button"
            className="btn btn-primary"
            onClick={() => void handleSubmit()}
            disabled={busy || Boolean(nameErr && touched)}
          >
            {dict.common.create}
          </button>
        </>
      }
    >
      {/* 1. 5-CLI Engine Brand Icon Selector */}
      <div className="field">
        <span className="field-label">{dict.modals.newProfile.engineLabel}</span>
        <div
          className="engine-picker-grid"
          role="tablist"
          aria-label={dict.modals.newProfile.engineLabel}
        >
          {engines.map((eng) => {
            const active = eng.key === engineKey;
            const fullName = engineDisplayName(eng.key, eng.label);
            return (
              <button
                key={eng.key}
                id={`new-engine-${eng.key}`}
                type="button"
                role="tab"
                aria-selected={active}
                title={fullName}
                className={`engine-picker-tile${active ? " active" : ""}`}
                onClick={() => handleEngineSwitch(eng.key)}
              >
                <EngineBrandIcon engine={eng.key} size={20} />
                <span className="engine-picker-name">{engineTileName(eng.key, eng.label)}</span>
              </button>
            );
          })}
        </div>
      </div>

      {/* 2. Mode Selector */}
      <div className="field">
        <span className="field-label">{dict.modals.newProfile.modeLabel}</span>
        <div className="segmented-control full-width" role="tablist">
          <button
            id="new-mode-fresh"
            type="button"
            role="tab"
            aria-selected={!fromCurrent}
            className={`segmented-btn${!fromCurrent ? " active" : ""}`}
            onClick={() => setFromCurrent(false)}
          >
            {dict.modals.newProfile.modeFresh}
          </button>
          <button
            id="new-mode-import"
            type="button"
            role="tab"
            aria-selected={fromCurrent}
            className={`segmented-btn${fromCurrent ? " active" : ""}`}
            onClick={() => setFromCurrent(true)}
          >
            {fmt(dict.modals.newProfile.modeImport, {
              home: `~/${activeEngine?.defaultHomeName ?? ".codex"}`,
            })}
          </button>
        </div>
      </div>

      {/* 3. Profile Name with Live Client-Side Validation */}
      <div className="field">
        <label htmlFor="input-new-profile-name" className="field-label">
          {dict.modals.newProfile.nameLabel}
        </label>
        <input
          id="input-new-profile-name"
          type="text"
          className={`input${nameErrText ? " invalid" : ""}`}
          value={name}
          onChange={(e) => {
            setName(e.target.value);
            if (!touched) setTouched(true);
          }}
          placeholder={dict.modals.newProfile.namePlaceholder}
          autoFocus
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              void handleSubmit();
            }
          }}
        />
        {nameErrText && (
          <span className="field-error" role="alert">
            {nameErrText}
          </span>
        )}
      </div>

      {/* 4. Preset or Import Info */}
      {fromCurrent ? (
        <div className="inline-callout accent">
          <InfoIcon size={14} />
          <span>{fmt(dict.modals.newProfile.importNote, { home: homeDisplay })}</span>
        </div>
      ) : (
        <div className="field">
          <span className="field-label">{dict.modals.newProfile.presetLabel}</span>
          <div className="preset-cards-grid">
            <button
              type="button"
              className={`preset-card full-span${selectedPresetId === "" ? " selected" : ""}`}
              onClick={() => setSelectedPresetId("")}
            >
              <span className="preset-card-title">{dict.modals.newProfile.presetBlank}</span>
              <span className="preset-card-sub mono">
                {activeEngine?.primaryLabel ?? "config.toml"}
              </span>
            </button>
            {presets.map((preset) => (
              <button
                key={preset.id}
                type="button"
                className={`preset-card${selectedPresetId === preset.id ? " selected" : ""}`}
                onClick={() => setSelectedPresetId(preset.id)}
              >
                <span className="preset-card-title">{preset.name}</span>
                <span className="preset-card-sub">{preset.tagline}</span>
              </button>
            ))}
          </div>
        </div>
      )}
    </Modal>
  );
}
