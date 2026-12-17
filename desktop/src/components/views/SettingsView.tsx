import { useCallback, useEffect, useState, type FormEvent } from "react";
import {
  ENGINE_ORDER,
  type AppAbout,
  type BackupConflictMode,
  type BackupInspectResult,
  type BackupMode,
  type CliInstallInfo,
  type GlobalSettings,
  type Locale,
  type PlatformInfo,
  type TerminalInfo,
  type ThemeMode,
  type ToastMessage,
  type UpdateInfo,
} from "../../types/api";
import { useI18n } from "../../i18n";
import { api } from "../../lib/api";
import { engineShortName, folderLeafName, formatInvokeError } from "../../lib/format";
import {
  ArchiveIcon,
  BrandLogo,
  CheckIcon,
  CopyIcon,
  DownloadIcon,
  EngineBrandIcon,
  ExternalLinkIcon,
  GlobeIcon,
  LockIcon,
  MonitorIcon,
  RefreshIcon,
  SaveIcon,
  ShieldIcon,
  TerminalIcon,
  UploadIcon,
} from "../ui/Icons";
import { Modal } from "../ui/Modal";

interface SettingsViewProps {
  theme: ThemeMode;
  onThemeChange: (mode: ThemeMode) => void;
  terminals: TerminalInfo[];
  globalSettings: GlobalSettings;
  onSaveTerminal: (terminal: string, customCmd: string | null) => Promise<void>;
  onToggleScrubEnv: (enabled: boolean) => Promise<void>;
  onToggleCloseToTray: (enabled: boolean) => Promise<void>;
  aboutInfo: AppAbout | null;
  platform: PlatformInfo;
  onOpenExternal: (url: string) => void;
  onCopyText: (value: string, customToast?: string) => void;
  onFlash: (kind: ToastMessage["kind"], text: string, ms?: number) => void;
  onProfilesImported: () => Promise<void>;
  updateInfo: UpdateInfo | null;
  checkingUpdate: boolean;
  updateCheckStatus: "idle" | "up-to-date" | "error";
  updateCheckError: string | null;
  onCheckUpdate: () => Promise<void>;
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

function sortedEngineCounts(counts: Record<string, number>): Array<[string, number]> {
  const entries = Object.entries(counts).filter(([, count]) => count > 0);
  const rank = (key: string) => {
    const idx = (ENGINE_ORDER as readonly string[]).indexOf(key);
    return idx === -1 ? 999 : idx;
  };
  return entries.sort(([a], [b]) => rank(a) - rank(b) || a.localeCompare(b));
}

export function SettingsView({
  theme,
  onThemeChange,
  terminals,
  globalSettings,
  onSaveTerminal,
  onToggleScrubEnv,
  onToggleCloseToTray,
  aboutInfo,
  platform,
  onOpenExternal,
  onCopyText,
  onFlash,
  onProfilesImported,
  updateInfo,
  checkingUpdate,
  updateCheckStatus,
  updateCheckError,
  onCheckUpdate,
}: SettingsViewProps) {
  const { locale, setLocale, dict, fmt } = useI18n();
  const [terminalId, setTerminalId] = useState(globalSettings.terminal || "auto");
  const [customCmd, setCustomCmd] = useState(globalSettings.customTerminalCmd || "");
  const [saving, setSaving] = useState(false);
  const [scrubSaving, setScrubSaving] = useState(false);
  const [traySaving, setTraySaving] = useState(false);

  // Backup export state
  const [backupMode, setBackupMode] = useState<BackupMode>("redacted");
  const [exportPassphrase, setExportPassphrase] = useState("");
  const [exportConfirm, setExportConfirm] = useState("");
  const [exportTouched, setExportTouched] = useState(false);
  const [exporting, setExporting] = useState(false);

  // Backup import state
  const [inspecting, setInspecting] = useState(false);
  const [inspectResult, setInspectResult] = useState<BackupInspectResult | null>(null);
  const [importPassphrase, setImportPassphrase] = useState("");
  const [conflictMode, setConflictMode] = useState<BackupConflictMode>("skip");
  const [unlocking, setUnlocking] = useState(false);
  const [importing, setImporting] = useState(false);
  const [importError, setImportError] = useState<string | null>(null);
  const [cliInfo, setCliInfo] = useState<CliInstallInfo | null>(null);

  useEffect(() => {
    let cancelled = false;
    void api
      .cliInstallInfo()
      .then((info) => {
        if (!cancelled) setCliInfo(info);
      })
      .catch(() => {
        if (!cancelled) setCliInfo(null);
      });
    return () => {
      cancelled = true;
    };
  }, [platform.os]);

  useEffect(() => {
    const initial = globalSettings.terminal || "auto";
    setTerminalId(terminals.some((t) => t.id === initial) ? initial : "auto");
    setCustomCmd(globalSettings.customTerminalCmd || "");
  }, [globalSettings.terminal, globalSettings.customTerminalCmd, terminals]);

  const effectiveTerminalId = terminals.some((t) => t.id === terminalId) ? terminalId : "auto";
  const customCmdMissing = effectiveTerminalId === "custom" && !customCmd.trim();
  const scrubEnabled = globalSettings.scrubConflictingEnv ?? true;
  const closeToTrayEnabled = globalSettings.closeToTray ?? false;

  const isEncrypted = backupMode === "encrypted";
  const passphraseTooShort = isEncrypted && Array.from(exportPassphrase.trim()).length < 8;
  const passphraseMismatch = isEncrypted && exportPassphrase !== exportConfirm;
  const showPassphraseShort =
    passphraseTooShort && (exportTouched || exportPassphrase.length > 0);
  const showPassphraseMismatch =
    !passphraseTooShort &&
    passphraseMismatch &&
    (exportTouched || exportConfirm.length > 0);
  const canExport = !exporting && (!isEncrypted || (!passphraseTooShort && !passphraseMismatch));

  const handleToggleScrub = async () => {
    if (scrubSaving) return;
    try {
      setScrubSaving(true);
      await onToggleScrubEnv(!scrubEnabled);
    } finally {
      setScrubSaving(false);
    }
  };

  const handleToggleCloseToTray = async () => {
    if (traySaving) return;
    try {
      setTraySaving(true);
      await onToggleCloseToTray(!closeToTrayEnabled);
    } finally {
      setTraySaving(false);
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

  const handleBackupModeChange = (next: BackupMode) => {
    setBackupMode(next);
    if (next === "redacted") {
      setExportPassphrase("");
      setExportConfirm("");
      setExportTouched(false);
    }
  };

  const handleExportBackup = async () => {
    if (exporting) return;
    if (isEncrypted && (passphraseTooShort || passphraseMismatch)) {
      setExportTouched(true);
      return;
    }
    const stamp = new Date().toISOString().slice(0, 10);
    const defaultName =
      backupMode === "encrypted"
        ? `profile-isolator-backup-${stamp}.json`
        : `profile-isolator-template-${stamp}.json`;
    const secret = isEncrypted ? exportPassphrase : null;
    try {
      setExporting(true);
      const path = await api.pickBackupSavePath(defaultName);
      if (!path) return;
      try {
        const res = await api.exportBackup(path, backupMode, secret);
        onFlash(
          "ok",
          res.profileCount === 1
            ? dict.settings.backupExportedOneToast
            : fmt(dict.settings.backupExportedToast, { count: res.profileCount })
        );
      } finally {
        setExportPassphrase("");
        setExportConfirm("");
        setExportTouched(false);
      }
    } catch (err) {
      onFlash("error", formatInvokeError(err));
    } finally {
      setExporting(false);
    }
  };

  const closeImportModal = useCallback(() => {
    if (importing || unlocking) return;
    setInspectResult(null);
    setImportPassphrase("");
    setImportError(null);
    setConflictMode("skip");
  }, [importing, unlocking]);

  const handleStartImport = async () => {
    if (inspecting) return;
    try {
      setInspecting(true);
      const path = await api.pickBackupOpenPath();
      if (!path) return;
      const res = await api.inspectBackup(path);
      setImportPassphrase("");
      setImportError(null);
      setConflictMode("skip");
      setInspectResult(res);
    } catch (err) {
      onFlash("error", formatInvokeError(err));
    } finally {
      setInspecting(false);
    }
  };

  const handleUnlockBackup = async (e?: FormEvent) => {
    e?.preventDefault();
    if (!inspectResult || unlocking || !importPassphrase) return;
    try {
      setUnlocking(true);
      setImportError(null);
      const unlocked = await api.inspectBackup(inspectResult.path, importPassphrase);
      setInspectResult(unlocked);
    } catch (err) {
      setImportError(formatInvokeError(err));
    } finally {
      setUnlocking(false);
    }
  };

  const handleConfirmImport = async () => {
    if (!inspectResult || inspectResult.needsPassphrase || importing) return;
    const path = inspectResult.path;
    const secret = inspectResult.mode === "encrypted" ? importPassphrase || null : null;
    try {
      setImporting(true);
      setImportError(null);
      const res = await api.importBackup(path, conflictMode, secret);
      setImportPassphrase("");
      setInspectResult(null);
      setConflictMode("skip");
      await onProfilesImported();
      onFlash(
        "ok",
        fmt(dict.settings.backupImportedToast, {
          imported: res.imported,
          overwritten: res.overwritten,
          skipped: res.skipped,
        })
      );
    } catch (err) {
      setImportError(formatInvokeError(err));
    } finally {
      setImporting(false);
    }
  };

  const importEngineChips = inspectResult ? sortedEngineCounts(inspectResult.engineCounts) : [];
  const hasConflicts = Boolean(inspectResult && inspectResult.conflicts.length > 0);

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

      {/* Behavior */}
      <section className="surface-card settings-card">
        <div className="settings-card-head">
          <h2 className="card-heading">
            <MonitorIcon size={15} />
            <span>{dict.settings.behaviorTitle}</span>
          </h2>
        </div>

        <div className="settings-toggle-row">
          <div className="settings-toggle-copy">
            <label htmlFor="switch-close-to-tray" className="settings-toggle-label">
              {dict.settings.closeToTrayLabel}
            </label>
            <p className="field-hint">
              {platform.os === "macos"
                ? dict.settings.closeToTrayDescMac
                : dict.settings.closeToTrayDescOther}
            </p>
          </div>

          <button
            id="switch-close-to-tray"
            type="button"
            role="switch"
            aria-checked={closeToTrayEnabled}
            className={`toggle-switch${closeToTrayEnabled ? " on" : ""}`}
            disabled={traySaving}
            onClick={() => void handleToggleCloseToTray()}
          >
            <span className="toggle-switch-thumb" aria-hidden="true" />
          </button>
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

      {/* Backup & Migration */}
      <section className="surface-card settings-card backup-card">
        <div className="settings-card-head">
          <h2 className="card-heading">
            <ArchiveIcon size={15} />
            <span>{dict.settings.backupTitle}</span>
          </h2>
          <p className="field-hint">{dict.settings.backupDesc}</p>
        </div>

        <div className="backup-block">
          <div className="settings-row-split">
            <div className="settings-toggle-copy">
              <span className="settings-toggle-label">{dict.settings.backupExportLabel}</span>
              <p className="field-hint">
                {isEncrypted
                  ? dict.settings.backupExportHintEncrypted
                  : dict.settings.backupExportHintRedacted}
              </p>
            </div>

            <div className="backup-export-controls">
              <div
                className="segmented-control compact"
                role="radiogroup"
                aria-label={dict.settings.backupExportLabel}
              >
                <button
                  id="backup-mode-redacted"
                  type="button"
                  role="radio"
                  aria-checked={backupMode === "redacted"}
                  className={`segmented-btn${backupMode === "redacted" ? " active" : ""}`}
                  onClick={() => handleBackupModeChange("redacted")}
                  disabled={exporting}
                >
                  <span>{dict.settings.backupModeRedacted}</span>
                </button>
                <button
                  id="backup-mode-encrypted"
                  type="button"
                  role="radio"
                  aria-checked={backupMode === "encrypted"}
                  className={`segmented-btn${backupMode === "encrypted" ? " active" : ""}`}
                  onClick={() => handleBackupModeChange("encrypted")}
                  disabled={exporting}
                >
                  <LockIcon size={12} />
                  <span>{dict.settings.backupModeEncrypted}</span>
                </button>
              </div>

              <button
                id="btn-export-backup"
                type="button"
                className="btn btn-soft btn-sm"
                onClick={() => void handleExportBackup()}
                disabled={!canExport}
              >
                {exporting ? (
                  <span className="spinner" aria-hidden="true" />
                ) : (
                  <DownloadIcon size={13} />
                )}
                <span>
                  {exporting ? dict.settings.backupExportingBtn : dict.settings.backupExportBtn}
                </span>
              </button>
            </div>
          </div>

          {isEncrypted && (
            <div className="backup-passphrase-box">
              <div className="form-grid-2">
                <div className="field">
                  <label htmlFor="input-backup-passphrase" className="field-label">
                    {dict.settings.backupPassphraseLabel}
                  </label>
                  <input
                    id="input-backup-passphrase"
                    type="password"
                    className={`input input-sm${showPassphraseShort ? " invalid" : ""}`}
                    value={exportPassphrase}
                    onChange={(e) => setExportPassphrase(e.target.value)}
                    onBlur={() => setExportTouched(true)}
                    placeholder={dict.settings.backupPassphrasePlaceholder}
                    autoComplete="new-password"
                    disabled={exporting}
                  />
                </div>
                <div className="field">
                  <label htmlFor="input-backup-passphrase-confirm" className="field-label">
                    {dict.settings.backupPassphraseConfirmLabel}
                  </label>
                  <input
                    id="input-backup-passphrase-confirm"
                    type="password"
                    className={`input input-sm${showPassphraseMismatch ? " invalid" : ""}`}
                    value={exportConfirm}
                    onChange={(e) => setExportConfirm(e.target.value)}
                    onBlur={() => setExportTouched(true)}
                    placeholder={dict.settings.backupPassphraseConfirmPlaceholder}
                    autoComplete="new-password"
                    disabled={exporting}
                  />
                </div>
              </div>
              {showPassphraseShort && (
                <span className="field-error" role="alert">
                  {dict.settings.backupPassphraseTooShort}
                </span>
              )}
              {showPassphraseMismatch && (
                <span className="field-error" role="alert">
                  {dict.settings.backupPassphraseMismatch}
                </span>
              )}
            </div>
          )}
        </div>

        <div className="backup-block">
          <div className="settings-row-split">
            <div className="settings-toggle-copy">
              <span className="settings-toggle-label">{dict.settings.backupImportLabel}</span>
              <p className="field-hint">{dict.settings.backupImportHint}</p>
            </div>

            <button
              id="btn-import-backup"
              type="button"
              className="btn btn-soft btn-sm"
              onClick={() => void handleStartImport()}
              disabled={inspecting || importing}
            >
              {inspecting ? (
                <span className="spinner" aria-hidden="true" />
              ) : (
                <UploadIcon size={13} />
              )}
              <span>
                {inspecting ? dict.settings.backupInspectingBtn : dict.settings.backupImportBtn}
              </span>
            </button>
          </div>
        </div>
      </section>

      {/* CLI Companion (pi) */}
      <section className="surface-card settings-card cli-companion-card">
        <div className="settings-row-split">
          <div className="settings-toggle-copy">
            <h2 className="card-heading">
              <TerminalIcon size={15} />
              <span>{dict.settings.cliTitle}</span>
              <code className="inline-code-pill mono">{cliInfo?.binaryName ?? "pi"}</code>
            </h2>
            <p className="field-hint">{dict.settings.cliDesc}</p>
          </div>

          {cliInfo && (
            <span
              className={`pill-badge ${
                cliInfo.onPath ? "pill-ok" : cliInfo.bundledPath ? "pill-warn" : ""
              }`}
            >
              {cliInfo.onPath
                ? dict.settings.cliStatusOnPath
                : cliInfo.bundledPath
                  ? dict.settings.cliStatusBundled
                  : dict.settings.cliStatusNotLinked}
            </span>
          )}
        </div>

        {(cliInfo?.pathLocation || cliInfo?.bundledPath) && (
          <div className="kv-compact cli-companion-paths">
            {cliInfo.pathLocation && (
              <>
                <span className="kv-k">{dict.settings.cliPathLabel}</span>
                <span className="kv-v mono" title={cliInfo.pathLocation}>
                  {cliInfo.pathLocation}
                </span>
              </>
            )}
            {cliInfo.bundledPath && cliInfo.bundledPath !== cliInfo.pathLocation && (
              <>
                <span className="kv-k">{dict.settings.cliBundledLabel}</span>
                <span className="kv-v mono" title={cliInfo.bundledPath}>
                  {cliInfo.bundledPath}
                </span>
              </>
            )}
          </div>
        )}

        {cliInfo?.installHint && (
          <div className="cli-companion-block">
            <span className="field-label">
              {cliInfo.onPath ? dict.settings.cliReinstallLabel : dict.settings.cliInstallLabel}
            </span>
            <div className="cli-cmd-row">
              <code className="cli-cmd-code mono" title={cliInfo.installHint}>
                {cliInfo.installHint}
              </code>
              <button
                id="btn-copy-cli-install"
                type="button"
                className="btn-icon-ghost cli-cmd-copy"
                onClick={() => onCopyText(cliInfo.installHint)}
                title={dict.common.copy}
                aria-label={dict.common.copy}
              >
                <CopyIcon size={13} />
              </button>
            </div>
          </div>
        )}

        <div className="cli-companion-block">
          <span className="field-label">{dict.settings.cliExamplesLabel}</span>
          <div className="cli-examples-grid">
            {(
              [
                ["pi ls", dict.settings.cliExampleLs],
                ["pi run codex work", dict.settings.cliExampleRun],
                [
                  platform.os === "windows"
                    ? "pi env codex work | Invoke-Expression"
                    : 'eval "$(pi env codex work)"',
                  dict.settings.cliExampleEnv,
                ],
                ["pi test codex work", dict.settings.cliExampleTest],
              ] as const
            ).map(([cmd, label]) => (
              <button
                key={cmd}
                type="button"
                className="cli-example-btn"
                onClick={() => onCopyText(cmd)}
                title={`${label} — ${dict.common.copy}`}
              >
                <span className="cli-example-cmd mono">{cmd}</span>
                <span className="cli-example-label">{label}</span>
                <CopyIcon size={12} className="cli-example-copy" />
              </button>
            ))}
          </div>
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
                v{aboutInfo?.version ?? "2.1.0"}
              </span>
              <span className="pill-badge">{aboutInfo?.license ?? "MIT"}</span>
            </div>
            <p className="field-hint">{dict.settings.aboutDesc}</p>
          </div>

          <div className="about-card-actions">
            {!checkingUpdate && !updateInfo?.hasUpdate && updateCheckStatus === "up-to-date" && (
              <span className="about-update-status">{dict.settings.upToDate}</span>
            )}
            {!checkingUpdate && updateCheckStatus === "error" && (
              <span
                className="about-update-status err"
                title={updateCheckError ?? undefined}
              >
                {dict.settings.updateCheckFailed}
              </span>
            )}
            <button
              id="btn-check-updates"
              type="button"
              className="btn btn-soft btn-sm"
              onClick={() => void onCheckUpdate()}
              disabled={checkingUpdate}
            >
              <RefreshIcon size={13} className={checkingUpdate ? "spin-icon" : undefined} />
              <span>
                {checkingUpdate ? dict.settings.checkingUpdatesBtn : dict.settings.checkUpdatesBtn}
              </span>
            </button>
          </div>
        </div>

        {updateInfo?.hasUpdate && (
          <div id="about-update-strip" className="about-update-strip" role="status">
            <div className="about-update-strip-copy">
              <span className="about-update-dot" aria-hidden="true" />
              <span className="about-update-label">{dict.settings.updateAvailableLabel}</span>
              <span className="about-update-version mono tabular">
                v{updateInfo.currentVersion} → v{updateInfo.latestVersion}
              </span>
            </div>

            <div className="about-update-strip-actions">
              {updateInfo.upgradeCommand && (
                <button
                  id="btn-copy-upgrade-cmd"
                  type="button"
                  className="btn btn-xs btn-soft"
                  title={updateInfo.upgradeCommand}
                  onClick={() =>
                    onCopyText(updateInfo.upgradeCommand!, dict.settings.upgradeCmdCopied)
                  }
                >
                  <CopyIcon size={11} />
                  <span>{dict.settings.copyUpgradeCmd}</span>
                </button>
              )}
              <button
                id="btn-view-release"
                type="button"
                className="btn btn-xs btn-primary"
                onClick={() => onOpenExternal(updateInfo.releaseUrl)}
              >
                <span>{dict.settings.viewRelease}</span>
                <ExternalLinkIcon size={11} />
              </button>
            </div>
          </div>
        )}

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

      {/* Import Backup Modal */}
      <Modal
        id="modal-import-backup"
        open={Boolean(inspectResult)}
        onClose={closeImportModal}
        title={dict.settings.backupModalTitle}
        subtitle={inspectResult ? folderLeafName(inspectResult.path) : undefined}
        footer={
          inspectResult ? (
            inspectResult.needsPassphrase ? (
              <>
                <button
                  type="button"
                  className="btn btn-ghost"
                  onClick={closeImportModal}
                  disabled={unlocking}
                >
                  {dict.common.cancel}
                </button>
                <button
                  id="btn-unlock-backup"
                  type="button"
                  className="btn btn-primary"
                  onClick={() => void handleUnlockBackup()}
                  disabled={unlocking || !importPassphrase}
                >
                  {unlocking ? (
                    <span className="spinner" aria-hidden="true" />
                  ) : (
                    <LockIcon size={13} />
                  )}
                  <span>
                    {unlocking ? dict.settings.backupUnlockingBtn : dict.settings.backupUnlockBtn}
                  </span>
                </button>
              </>
            ) : (
              <>
                <button
                  type="button"
                  className="btn btn-ghost"
                  onClick={closeImportModal}
                  disabled={importing}
                >
                  {dict.common.cancel}
                </button>
                <button
                  id="btn-confirm-import-backup"
                  type="button"
                  className="btn btn-primary"
                  onClick={() => void handleConfirmImport()}
                  disabled={importing || inspectResult.profileCount === 0}
                >
                  {importing ? (
                    <span className="spinner" aria-hidden="true" />
                  ) : (
                    <UploadIcon size={13} />
                  )}
                  <span>
                    {importing
                      ? dict.settings.backupImportingBtn
                      : dict.settings.backupImportConfirmBtn}
                  </span>
                </button>
              </>
            )
          ) : null
        }
      >
        {inspectResult && (
          <div className="backup-modal-body">
            <div className="backup-summary-row">
              <span
                className={`pill-badge${inspectResult.mode === "encrypted" ? " pill-accent" : ""}`}
              >
                {inspectResult.mode === "encrypted" && <LockIcon size={11} />}
                <span>
                  {inspectResult.mode === "encrypted"
                    ? dict.settings.backupBadgeEncrypted
                    : dict.settings.backupBadgeRedacted}
                </span>
              </span>
              <span className="pill-badge tabular">
                {inspectResult.profileCount === 1
                  ? dict.settings.backupProfilesOne
                  : fmt(dict.settings.backupProfilesCount, { count: inspectResult.profileCount })}
              </span>
            </div>

            {inspectResult.needsPassphrase ? (
              <form className="field" onSubmit={(e) => void handleUnlockBackup(e)}>
                <label htmlFor="input-import-passphrase" className="field-label">
                  {dict.settings.backupPassphraseLabel}
                </label>
                <input
                  id="input-import-passphrase"
                  type="password"
                  className={`input${importError ? " invalid" : ""}`}
                  value={importPassphrase}
                  onChange={(e) => {
                    setImportPassphrase(e.target.value);
                    if (importError) setImportError(null);
                  }}
                  placeholder={dict.settings.backupPassphrasePlaceholder}
                  autoComplete="current-password"
                  autoFocus
                  disabled={unlocking}
                />
                <span className="field-hint">{dict.settings.backupUnlockHint}</span>
                {importError && (
                  <span className="field-error" role="alert">
                    {importError}
                  </span>
                )}
              </form>
            ) : (
              <>
                {importEngineChips.length > 0 ? (
                  <div className="backup-engine-chips">
                    {importEngineChips.map(([engKey, count]) => (
                      <span key={engKey} className={`engine-pill ${engKey}`}>
                        <EngineBrandIcon engine={engKey} size={13} />
                        <span>{engineShortName(engKey)}</span>
                        <span className="mono tabular">{count}</span>
                      </span>
                    ))}
                  </div>
                ) : (
                  <p className="field-hint">{dict.settings.backupEmptyHint}</p>
                )}

                {hasConflicts && (
                  <div className="backup-conflicts-box">
                    <div className="backup-conflicts-head">
                      <span className="field-label">
                        {fmt(dict.settings.backupConflictsTitle, {
                          count: inspectResult.conflicts.length,
                        })}
                      </span>
                    </div>
                    <ul className="backup-conflicts-list" data-scroll="">
                      {inspectResult.conflicts.map((item) => (
                        <li key={`${item.engine}:${item.name}`} className="backup-conflict-item">
                          <span className="backup-conflict-engine">
                            {engineShortName(item.engine)}
                          </span>
                          <span className="backup-conflict-name mono">{item.name}</span>
                        </li>
                      ))}
                    </ul>

                    <div className="backup-conflict-choice">
                      <span className="field-hint">{dict.settings.backupConflictModeLabel}</span>
                      <div
                        className="segmented-control compact full-width"
                        role="radiogroup"
                        aria-label={dict.settings.backupConflictModeLabel}
                      >
                        <button
                          id="backup-conflict-skip"
                          type="button"
                          role="radio"
                          aria-checked={conflictMode === "skip"}
                          className={`segmented-btn${conflictMode === "skip" ? " active" : ""}`}
                          onClick={() => setConflictMode("skip")}
                          disabled={importing}
                        >
                          {dict.settings.backupConflictSkip}
                        </button>
                        <button
                          id="backup-conflict-overwrite"
                          type="button"
                          role="radio"
                          aria-checked={conflictMode === "overwrite"}
                          className={`segmented-btn${conflictMode === "overwrite" ? " active" : ""}`}
                          onClick={() => setConflictMode("overwrite")}
                          disabled={importing}
                        >
                          {dict.settings.backupConflictOverwrite}
                        </button>
                      </div>
                      {inspectResult.mode === "redacted" && conflictMode === "overwrite" && (
                        <span className="field-hint">
                          {dict.settings.backupRedactedOverwriteHint}
                        </span>
                      )}
                    </div>
                  </div>
                )}

                {importError && (
                  <span className="field-error" role="alert">
                    {importError}
                  </span>
                )}
              </>
            )}
          </div>
        )}
      </Modal>
    </div>
  );
}
