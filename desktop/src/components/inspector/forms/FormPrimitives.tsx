import { useState, type RefObject } from "react";
import type {
  EngineInfo,
  PlatformInfo,
  ProfileSummary,
  SessionPolicy,
  TerminalInfo,
} from "../../../types/api";
import type { ProviderPreset } from "../../../lib/parsers";
import { useI18n } from "../../../i18n";
import { compactPath } from "../../../lib/format";
import { workdirPlaceholder } from "../../../lib/platform";
import {
  AlertIcon,
  CopyIcon,
  EyeIcon,
  EyeOffIcon,
  FolderIcon,
  InfoIcon,
  KeyIcon,
  LinkIcon,
  ShieldIcon,
  TerminalIcon,
} from "../../ui/Icons";

export function LaunchNoticeBanner({
  notice,
  onCopyText,
  onDismiss,
}: {
  notice: { kind: "warn" | "error"; text: string };
  onCopyText: (value: string) => void;
  onDismiss: () => void;
}) {
  const { dict } = useI18n();
  return (
    <div
      className={`notice-card ${notice.kind}`}
      role={notice.kind === "error" ? "alert" : "status"}
    >
      <div className="notice-card-head">
        <span className="notice-card-title">
          <AlertIcon size={14} />
          <span>
            {notice.kind === "error"
              ? dict.inspector.launchErrorTitle
              : dict.inspector.launchWarningTitle}
          </span>
        </span>
        <div className="notice-card-actions">
          <button
            type="button"
            className="btn btn-xs btn-ghost"
            onClick={() => onCopyText(notice.text)}
          >
            <CopyIcon size={11} />
            <span>{dict.common.copy}</span>
          </button>
          <button type="button" className="btn btn-xs btn-ghost" onClick={onDismiss}>
            {dict.common.dismiss}
          </button>
        </div>
      </div>
      <pre className="notice-card-pre" data-scroll="">
        {notice.text}
      </pre>
    </div>
  );
}

export function PresetPillsSection({
  presets,
  isMatch,
  onApply,
}: {
  presets: ProviderPreset[];
  isMatch: (preset: ProviderPreset) => boolean;
  onApply: (preset: ProviderPreset) => void;
}) {
  const { dict } = useI18n();
  return (
    <section className="inspector-section">
      <div className="inspector-section-head">
        <h3 className="inspector-section-title">{dict.inspector.presetsTitle}</h3>
      </div>
      <div className="preset-pill-row">
        {presets.map((preset) => {
          const active = isMatch(preset);
          return (
            <button
              key={preset.id}
              id={`preset-pill-${preset.id}`}
              type="button"
              className={`preset-pill${active ? " active" : ""}`}
              aria-pressed={active}
              onClick={() => onApply(preset)}
              title={preset.tagline}
            >
              {preset.name}
            </button>
          );
        })}
      </div>
    </section>
  );
}

export function TextField({
  id,
  label,
  value,
  onChange,
  placeholder,
  mono = false,
  small = false,
}: {
  id: string;
  label: string;
  value: string;
  onChange: (next: string) => void;
  placeholder?: string;
  mono?: boolean;
  small?: boolean;
}) {
  return (
    <div className="field">
      <label htmlFor={id} className="field-label">
        {label}
      </label>
      <input
        id={id}
        type="text"
        className={`input${mono ? " mono" : ""}${small ? " input-sm" : ""}`}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        placeholder={placeholder}
      />
    </div>
  );
}

export function SecretApiKeyField({
  inputRef,
  label,
  value,
  placeholder,
  onChange,
  onCopyText,
  noteText,
  noteLinkText,
  onNoteLinkClick,
}: {
  inputRef?: RefObject<HTMLInputElement | null>;
  label: string;
  value: string;
  placeholder: string;
  onChange: (next: string) => void;
  onCopyText: (value: string) => void;
  noteText?: string;
  noteLinkText?: string;
  onNoteLinkClick?: () => void;
}) {
  const { dict } = useI18n();
  const [revealKey, setRevealKey] = useState(false);

  return (
    <div className="field">
      <div className="field-label-row">
        <label htmlFor="inspector-api-key" className="field-label">
          <KeyIcon size={12} />
          <span>{label}</span>
        </label>
        <span className={`pill-badge ${value.trim() ? "pill-ok" : "pill-warn"}`}>
          {value.trim() ? dict.inspector.apiKeyConfigured : dict.inspector.apiKeyNotSet}
        </span>
      </div>

      <div className="input-row">
        <input
          ref={inputRef}
          id="inspector-api-key"
          type={revealKey ? "text" : "password"}
          className="input mono"
          value={value}
          onChange={(e) => onChange(e.target.value)}
          placeholder={placeholder}
          autoComplete="off"
          spellCheck={false}
        />
        <button
          id="btn-toggle-secret-visibility"
          type="button"
          className="btn-icon-square"
          onClick={() => setRevealKey((v) => !v)}
          title={revealKey ? dict.inspector.hideSecret : dict.inspector.showSecret}
          aria-label={revealKey ? dict.inspector.hideSecret : dict.inspector.showSecret}
        >
          {revealKey ? <EyeOffIcon size={14} /> : <EyeIcon size={14} />}
        </button>
        <button
          type="button"
          className="btn-icon-square"
          disabled={!value.trim()}
          onClick={() => onCopyText(value)}
          title={dict.common.copy}
          aria-label={dict.common.copy}
        >
          <CopyIcon size={14} />
        </button>
      </div>

      {noteText && noteLinkText && onNoteLinkClick && (
        <div className="inline-link-note">
          <span>{noteText}</span>
          <button type="button" className="text-link-btn" onClick={onNoteLinkClick}>
            {noteLinkText} →
          </button>
        </div>
      )}
    </div>
  );
}

export function WorkspaceLaunchSection({
  engine,
  platform,
  workDir,
  workDirValid,
  sharedLaunchpadDir,
  recentWorkDirs,
  onWorkDirChange,
  onWorkDirBlur,
  onBrowseWorkDir,
  cliArgs,
  onCliArgsChange,
  terminals,
  globalTerminalLabel,
  terminalOverride,
  onTerminalOverrideChange,
  onOpenTerminalOnly,
  onCopyEnvCommand,
  launchBusy,
}: {
  engine: EngineInfo;
  platform: PlatformInfo;
  workDir: string;
  workDirValid: boolean;
  sharedLaunchpadDir: string;
  recentWorkDirs: string[];
  onWorkDirChange: (next: string) => void;
  onWorkDirBlur: () => void;
  onBrowseWorkDir: () => void;
  cliArgs: string;
  onCliArgsChange: (next: string) => void;
  terminals: TerminalInfo[];
  globalTerminalLabel: string;
  terminalOverride: string;
  onTerminalOverrideChange: (terminalId: string) => void;
  onOpenTerminalOnly: () => void;
  onCopyEnvCommand: () => void;
  launchBusy: boolean;
}) {
  const { dict, fmt } = useI18n();
  const isCodex = engine.key === "codex";

  const quickFlags =
    engine.key === "codex"
      ? ["resume", "resume --all", "--full-auto"]
      : engine.key === "claude"
        ? ["--resume", "--continue", "--verbose"]
        : engine.key === "gemini"
          ? ["--resume", "--sandbox", "--yolo"]
          : engine.key === "opencode"
            ? ["--continue", "--model", "serve"]
            : ["--resume", "--continue", "--yolo"];

  const appendFlag = (flag: string) => {
    const trimmed = cliArgs.trim();
    if (!trimmed) {
      onCliArgsChange(flag);
      return;
    }
    if (trimmed.split(/\s+/).includes(flag)) return;
    onCliArgsChange(`${trimmed} ${flag}`);
  };

  return (
    <section className="inspector-section">
      <div className="inspector-section-head">
        <h3 className="inspector-section-title">{dict.inspector.workspaceTitle}</h3>
      </div>

      <div className="inspector-fields">
        {sharedLaunchpadDir.trim() && (
          <div className="inline-callout accent">
            <InfoIcon size={14} />
            <span>
              {fmt(dict.inspector.launchpadOverrideNote, {
                path: compactPath(sharedLaunchpadDir, platform.homeDir),
              })}
            </span>
          </div>
        )}

        <div className="field">
          <label htmlFor="inspector-workdir" className="field-label">
            {dict.inspector.workDirLabel}
          </label>
          <div className="input-row">
            <input
              id="inspector-workdir"
              type="text"
              className={`input mono${workDirValid ? "" : " invalid"}`}
              value={workDir}
              onChange={(e) => onWorkDirChange(e.target.value)}
              onBlur={onWorkDirBlur}
              placeholder={workdirPlaceholder(platform.os)}
              disabled={launchBusy}
            />
            <button
              type="button"
              className="btn btn-soft btn-sm"
              onClick={onBrowseWorkDir}
              disabled={launchBusy}
            >
              <FolderIcon size={13} />
              <span>{dict.common.browse}</span>
            </button>
            {workDir.trim() && (
              <button
                type="button"
                className="btn btn-ghost btn-sm"
                onClick={() => onWorkDirChange("")}
                disabled={launchBusy}
              >
                {dict.common.clear}
              </button>
            )}
          </div>

          {!workDirValid && <span className="field-error">{dict.inspector.workDirInvalid}</span>}
          {isCodex && <span className="field-hint">{dict.inspector.workDirHintCodex}</span>}

          {recentWorkDirs.length > 0 && (
            <div className="chip-row">
              <span className="chip-row-label">{dict.inspector.recentDirs}:</span>
              {recentWorkDirs.map((dir) => (
                <button
                  key={dir}
                  type="button"
                  className="chip-btn"
                  title={dir}
                  onClick={() => onWorkDirChange(dir)}
                >
                  {compactPath(dir, platform.homeDir)}
                </button>
              ))}
            </div>
          )}
        </div>

        <div className="field">
          <label htmlFor="inspector-cli-args" className="field-label">
            {dict.inspector.extraArgsLabel}
          </label>
          <input
            id="inspector-cli-args"
            type="text"
            className="input mono"
            value={cliArgs}
            onChange={(e) => onCliArgsChange(e.target.value)}
            placeholder={dict.inspector.extraArgsPlaceholder}
            disabled={launchBusy}
          />
          <div className="chip-row">
            <span className="chip-row-label">{dict.inspector.quickArgs}:</span>
            {quickFlags.map((flag) => (
              <button
                key={flag}
                type="button"
                className="chip-btn mono"
                onClick={() => appendFlag(flag)}
              >
                +{flag}
              </button>
            ))}
          </div>
        </div>

        <div className="form-grid-terminal">
          <div className="field">
            <label htmlFor="inspector-terminal-override" className="field-label">
              {dict.inspector.terminalOverrideLabel}
            </label>
            <select
              id="inspector-terminal-override"
              className="select"
              value={terminalOverride}
              onChange={(e) => onTerminalOverrideChange(e.target.value)}
              disabled={launchBusy}
            >
              <option value="">
                {fmt(dict.inspector.terminalUseGlobal, { label: globalTerminalLabel })}
              </option>
              {terminals
                .filter((t) => t.id !== "auto")
                .map((term) => (
                  <option key={term.id} value={term.id} disabled={!term.available}>
                    {term.label}
                    {!term.available ? ` (${dict.settings.unavailable})` : ""}
                  </option>
                ))}
            </select>
          </div>
        </div>

        <div className="inspector-quick-shell-row">
          <button
            id="btn-drawer-terminal-only"
            type="button"
            className="btn btn-soft btn-sm"
            onClick={onOpenTerminalOnly}
            disabled={launchBusy || !workDirValid}
          >
            <TerminalIcon size={13} />
            <span>{dict.inspector.openTerminalOnly}</span>
          </button>

          <button
            id="btn-drawer-copy-env-cmd"
            type="button"
            className="btn btn-soft btn-sm"
            onClick={onCopyEnvCommand}
          >
            <CopyIcon size={13} />
            <span>{dict.inspector.copyEnvCommand}</span>
          </button>
        </div>
      </div>
    </section>
  );
}

export function SessionsIsolationSection({
  engine,
  profile,
  platform,
  sharedHome,
  workDir,
  busy,
  sessionPolicyBusy = false,
  onChangeSessionPolicy,
  onCopyText,
}: {
  engine: EngineInfo;
  profile: ProfileSummary;
  platform: PlatformInfo;
  sharedHome: string;
  workDir: string;
  busy: boolean;
  sessionPolicyBusy?: boolean;
  onChangeSessionPolicy: (policy: SessionPolicy) => void;
  onCopyText: (value: string) => void;
}) {
  const { dict, fmt } = useI18n();
  const isCodex = engine.key === "codex";
  const isOpenCode = engine.key === "opencode";
  const sessionMode: SessionPolicy =
    profile.sessionMode ?? (profile.sessionsShared ? "shared" : "isolated");
  const supportsSessionShare = engine.sessionDirs.length > 0;
  const supportsProjectView = engine.supportsProjectView ?? isCodex;

  const policyOptions: Array<{ value: SessionPolicy; label: string }> = supportsProjectView
    ? [
        { value: "isolated", label: dict.inspector.policyIsolated },
        { value: "project-view", label: dict.inspector.policyProjectView },
        { value: "shared", label: dict.inspector.policySharedCodex },
      ]
    : [
        { value: "isolated", label: dict.inspector.policyIsolated },
        { value: "shared", label: dict.inspector.policyShared },
      ];

  const sessionBadgeLabel = !supportsSessionShare
    ? dict.inspector.sessionModeOpenCodeSqlite
    : sessionMode === "project-view"
      ? dict.inspector.sessionModeProject
      : sessionMode === "shared"
        ? dict.inspector.sessionModeShared
        : dict.inspector.sessionModeIsolated;

  const sessionDesc =
    isOpenCode && !supportsSessionShare
      ? dict.inspector.sessionDescOpenCodeIsolated
      : sessionMode === "project-view"
        ? fmt(dict.inspector.sessionDescProject, {
            cwd: compactPath(profile.projectViewCwd || workDir, platform.homeDir) || "~",
          })
        : sessionMode === "shared"
          ? dict.inspector.sessionDescShared
          : dict.inspector.sessionDescIsolated;

  const linkMechanism =
    platform.linkKind === "junction" ? dict.inspector.linkJunction : dict.inspector.linkSymlink;

  const controlsDisabled = busy || sessionPolicyBusy;

  return (
    <section className="inspector-section">
      <div className="inspector-section-head row">
        <h3 className="inspector-section-title">{dict.inspector.sessionsTitle}</h3>
        <span
          className={`pill-badge ${
            !supportsSessionShare
              ? ""
              : sessionMode === "project-view"
                ? "pill-accent"
                : sessionMode === "shared"
                  ? "pill-ok"
                  : ""
          }`}
        >
          {supportsSessionShare ? <LinkIcon size={11} /> : <ShieldIcon size={11} />}
          <span>{sessionBadgeLabel}</span>
        </span>
      </div>

      <div className="session-compact-card">
        {supportsSessionShare && (
          <div
            className="segmented-control full-width"
            role="radiogroup"
            aria-label={dict.inspector.sessionPolicyLabel}
          >
            {policyOptions.map((opt) => {
              const active = sessionMode === opt.value;
              return (
                <button
                  key={opt.value}
                  id={`btn-session-policy-${opt.value}`}
                  type="button"
                  role="radio"
                  aria-checked={active}
                  className={`segmented-btn${active ? " active" : ""}`}
                  disabled={controlsDisabled}
                  onClick={() => onChangeSessionPolicy(opt.value)}
                >
                  <span>{opt.label}</span>
                </button>
              );
            })}
          </div>
        )}

        <p className="session-compact-desc">{sessionDesc}</p>

        {supportsSessionShare && (
          <div className="kv-compact">
            <span className="kv-k">{dict.inspector.sharedTargetLabel}</span>
            <span className="kv-v mono">
              {compactPath(sharedHome, platform.homeDir) || dict.common.none}
            </span>
            <span className="kv-k">{dict.inspector.linkTypeLabel}</span>
            <span className="kv-v">{linkMechanism}</span>
          </div>
        )}

        <div className="resume-list">
          <span className="field-label">{dict.inspector.resumeCommandsLabel}</span>
          <div className="resume-cmd-group">
            {[engine.resumeCmd, engine.resumeAllCmd].filter(Boolean).map((cmd) => (
              <button
                key={cmd}
                type="button"
                className="resume-cmd-pill mono"
                onClick={() => onCopyText(cmd)}
                title={dict.common.copy}
              >
                <span>{cmd}</span>
                <CopyIcon size={11} />
              </button>
            ))}
          </div>
        </div>

        {(isCodex || isOpenCode) && (
          <div className="sqlite-note">
            <ShieldIcon size={13} />
            <span>
              <strong>{dict.inspector.sqliteTitle}:</strong>{" "}
              {isOpenCode ? dict.inspector.sqliteNoteOpenCode : dict.inspector.sqliteNote}
            </span>
          </div>
        )}
      </div>
    </section>
  );
}
