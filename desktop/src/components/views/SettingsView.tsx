import { useEffect, useState } from "react";
import type {
  AppAbout,
  GlobalSettings,
  Locale,
  PlatformInfo,
  TerminalInfo,
  ThemeMode,
} from "../../types/api";
import { useI18n } from "../../i18n";
import {
  BrandLogo,
  CheckIcon,
  ExternalLinkIcon,
  GlobeIcon,
  SaveIcon,
  ShieldIcon,
  TerminalIcon,
} from "../ui/Icons";

interface SettingsViewProps {
  theme: ThemeMode;
  onThemeChange: (mode: ThemeMode) => void;
  terminals: TerminalInfo[];
  globalSettings: GlobalSettings;
  onSaveTerminal: (terminal: string, customCmd: string | null) => Promise<void>;
  onToggleScrubEnv: (enabled: boolean) => Promise<void>;
  aboutInfo: AppAbout | null;
  platform: PlatformInfo;
  onOpenExternal: (url: string) => void;
}

const TEMPLATE_TOKENS = [
  "{cwd}",
  "{env_key}",
  "{env_val}",
  "{title}",
  "{cmd}",
  "{args}",
  "{command}",
];

export function SettingsView({
  theme,
  onThemeChange,
  terminals,
  globalSettings,
  onSaveTerminal,
  onToggleScrubEnv,
  aboutInfo,
  platform,
  onOpenExternal,
}: SettingsViewProps) {
  const { locale, setLocale, dict } = useI18n();
  const [terminalId, setTerminalId] = useState(globalSettings.terminal || "auto");
  const [customCmd, setCustomCmd] = useState(globalSettings.customTerminalCmd || "");
  const [saving, setSaving] = useState(false);
  const [scrubSaving, setScrubSaving] = useState(false);

  useEffect(() => {
    const initial = globalSettings.terminal || "auto";
    setTerminalId(terminals.some((t) => t.id === initial) ? initial : "auto");
    setCustomCmd(globalSettings.customTerminalCmd || "");
  }, [globalSettings, terminals]);

  const effectiveTerminalId = terminals.some((t) => t.id === terminalId) ? terminalId : "auto";
  const customCmdMissing = effectiveTerminalId === "custom" && !customCmd.trim();
  const scrubEnabled = globalSettings.scrubConflictingEnv ?? true;

  const handleToggleScrub = async () => {
    if (scrubSaving) return;
    try {
      setScrubSaving(true);
      await onToggleScrubEnv(!scrubEnabled);
    } finally {
      setScrubSaving(false);
    }
  };

  const handleSave = async () => {
    if (customCmdMissing) return;
    try {
      setSaving(true);
      await onSaveTerminal(
        effectiveTerminalId,
        effectiveTerminalId === "custom"
          ? customCmd.trim() || null
          : globalSettings.customTerminalCmd
      );
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="page-view settings-view">
      <header className="view-header">
        <h1 className="view-title">{dict.settings.title}</h1>
      </header>

      {/* Appearance Theme Cards */}
      <section className="surface-card settings-card">
        <div className="settings-card-head">
          <h2 className="card-heading">{dict.settings.appearanceTitle}</h2>
        </div>

        <div className="theme-preview-grid">
          {(
            [
              ["light", dict.settings.themeLightTitle, "preview-light"],
              ["dark", dict.settings.themeDarkTitle, "preview-dark"],
            ] as const
          ).map(([mode, title, previewCls]) => {
            const active = theme === mode;
            return (
              <button
                key={mode}
                id={`settings-theme-${mode}`}
                type="button"
                className={`theme-preview-card${active ? " active" : ""}`}
                onClick={() => onThemeChange(mode)}
              >
                <div className={`theme-mini-window ${previewCls}`} aria-hidden="true">
                  <div className="mini-rail">
                    <span className="mini-dot" />
                    <span className="mini-line active" />
                    <span className="mini-line" />
                    <span className="mini-line short" />
                  </div>
                  <div className="mini-canvas">
                    <div className="mini-card-row">
                      <span className="mini-card" />
                      <span className="mini-card" />
                    </div>
                    <div className="mini-card-row">
                      <span className="mini-card" />
                      <span className="mini-card muted" />
                    </div>
                  </div>
                </div>

                <div className="theme-preview-meta">
                  <div className="theme-preview-title-row">
                    <span className="theme-preview-title">{title}</span>
                    {active && (
                      <span className="theme-active-check">
                        <CheckIcon size={12} />
                      </span>
                    )}
                  </div>
                </div>
              </button>
            );
          })}
        </div>
      </section>

      {/* Language */}
      <section className="surface-card settings-card">
        <div className="settings-row-split">
          <h2 className="card-heading">{dict.settings.languageTitle}</h2>

          <div className="segmented-control" role="radiogroup" aria-label={dict.settings.languageTitle}>
            {(
              [
                ["en", "English"],
                ["zh", "简体中文"],
              ] as [Locale, string][]
            ).map(([code, label]) => (
              <button
                key={code}
                id={`settings-lang-${code}`}
                type="button"
                role="radio"
                aria-checked={locale === code}
                className={`segmented-btn${locale === code ? " active" : ""}`}
                onClick={() => setLocale(code)}
              >
                <GlobeIcon size={13} />
                <span>{label}</span>
              </button>
            ))}
          </div>
        </div>
      </section>

      {/* Isolation */}
      <section className="surface-card settings-card">
        <div className="settings-card-head">
          <h2 className="card-heading">
            <ShieldIcon size={15} />
            <span>{dict.settings.isolationTitle}</span>
          </h2>
        </div>

        <div className="settings-toggle-row">
          <div className="settings-toggle-copy">
            <label htmlFor="switch-scrub-env" className="settings-toggle-label">
              {dict.settings.scrubEnvLabel}
            </label>
            <p className="field-hint">{dict.settings.scrubEnvDesc}</p>
          </div>

          <button
            id="switch-scrub-env"
            type="button"
            role="switch"
            aria-checked={scrubEnabled}
            className={`toggle-switch${scrubEnabled ? " on" : ""}`}
            disabled={scrubSaving}
            onClick={() => void handleToggleScrub()}
          >
            <span className="toggle-switch-thumb" aria-hidden="true" />
          </button>
        </div>
      </section>

      {/* Default Terminal */}
      <section className="surface-card settings-card">
        <div className="settings-card-head">
          <h2 className="card-heading">
            <TerminalIcon size={15} />
            <span>{dict.settings.terminalTitle}</span>
          </h2>
        </div>

        <div className="field">
          <label htmlFor="select-settings-terminal" className="field-label">
            {dict.settings.terminalSelectLabel}
          </label>
          <select
            id="select-settings-terminal"
            className="select"
            value={effectiveTerminalId}
            onChange={(e) => setTerminalId(e.target.value)}
          >
            {terminals.map((term) => (
              <option key={term.id} value={term.id} disabled={!term.available}>
                {term.label}
                {term.path ? ` — ${term.path}` : ""}
                {!term.available ? ` (${dict.settings.unavailable})` : ""}
              </option>
            ))}
          </select>
        </div>

        {effectiveTerminalId === "custom" && (
          <div className="field">
            <label htmlFor="input-custom-terminal" className="field-label">
              {dict.settings.customCmdLabel}
            </label>
            <input
              id="input-custom-terminal"
              type="text"
              className={`input mono${customCmdMissing ? " invalid" : ""}`}
              value={customCmd}
              onChange={(e) => setCustomCmd(e.target.value)}
              placeholder={dict.settings.customCmdPlaceholder}
            />
            {customCmdMissing && (
              <span className="field-error">{dict.settings.customCmdRequired}</span>
            )}
            <div className="chip-row">
              {TEMPLATE_TOKENS.map((tok) => (
                <button
                  key={tok}
                  type="button"
                  className="chip-btn mono"
                  onClick={() => setCustomCmd((prev) => (prev ? `${prev} ${tok}` : tok))}
                >
                  +{tok}
                </button>
              ))}
            </div>
            <span className="field-hint">{dict.settings.customCmdHint}</span>
          </div>
        )}

        <div className="settings-card-foot">
          <button
            id="btn-save-settings"
            type="button"
            className="btn btn-primary"
            onClick={() => void handleSave()}
            disabled={saving || customCmdMissing}
          >
            <SaveIcon size={14} />
            <span>{saving ? dict.common.saving : dict.settings.saveTerminalBtn}</span>
          </button>
        </div>
      </section>

      {/* About Profile Isolator */}
      <section className="surface-card about-card">
        <div className="about-card-top">
          <BrandLogo size={42} />
          <div className="about-card-copy">
            <div className="about-title-row">
              <h2 className="card-heading">{aboutInfo?.name ?? dict.appName}</h2>
              <span className="pill-badge pill-accent mono">
                v{aboutInfo?.version ?? "2.0.0"}
              </span>
              <span className="pill-badge">{aboutInfo?.license ?? "MIT"}</span>
            </div>
            <p className="field-hint">{dict.settings.aboutDesc}</p>
          </div>
        </div>

        <div className="about-card-foot">
          <span className="about-platform mono">
            {aboutInfo?.platform ?? `${platform.osLabel} (${platform.arch})`}
          </span>

          <div className="about-links">
            <button
              type="button"
              className="btn btn-soft btn-sm"
              onClick={() =>
                onOpenExternal(
                  aboutInfo?.repo ?? "https://github.com/lottshin/profile-isolator"
                )
              }
            >
              <span>{dict.settings.openGithub}</span>
              <ExternalLinkIcon size={12} />
            </button>
            <button
              type="button"
              className="btn btn-soft btn-sm"
              onClick={() =>
                onOpenExternal(
                  aboutInfo?.releases ??
                    "https://github.com/lottshin/profile-isolator/releases"
                )
              }
            >
              <span>{dict.settings.openReleases}</span>
              <ExternalLinkIcon size={12} />
            </button>
          </div>
        </div>
      </section>
    </div>
  );
}
