import { useEffect, useRef, useState } from "react";
import type {
  ConfirmOptions,
  ConnectionTestResult,
  EngineInfo,
  FileValidation,
  InspectorMode,
  PlatformInfo,
  ProfileSummary,
  SessionPolicy,
  TerminalInfo,
  ToastMessage,
} from "../../types/api";
import { useI18n } from "../../i18n";
import { api } from "../../lib/api";
import { engineShortName, formatInvokeError } from "../../lib/format";
import {
  MASK_PLACEHOLDER,
  parseClaudeConfig,
  parseCodexAuth,
  parseCodexConfig,
  parseGeminiConfig,
  parseOpenCodeConfig,
  parseQwenConfig,
  safeParseJsonObject,
} from "../../lib/parsers";
import { formatShortcut } from "../../lib/platform";
import {
  formatProfileNameError,
  validateProfileName,
  type EnvErrorField,
} from "../../lib/validation";
import {
  AlertIcon,
  CheckIcon,
  ChevronDownIcon,
  CloseIcon,
  CodeIcon,
  CopyIcon,
  EditIcon,
  EngineBrandIcon,
  FolderIcon,
  PlayIcon,
  RefreshIcon,
  SaveIcon,
  SlidersIcon,
  TerminalIcon,
  TrashIcon,
} from "../ui/Icons";
import type { EnvDraftRow } from "./forms/ProfileMetaSection";
import { RawFilesEditor } from "./RawFilesEditor";
import { VisualConfigForm } from "./VisualConfigForm";

interface ProfileInspectorDrawerProps {
  open: boolean;
  engine: EngineInfo | null;
  profile: ProfileSummary | null;
  existingNames: string[];
  platform: PlatformInfo;
  sharedHome: string;
  mode: InspectorMode;
  onModeChange: (mode: InspectorMode) => void;
  rawFile: "config" | "auth";
  onRawFileChange: (file: "config" | "auth") => void;
  assetsReloadNonce: number;
  configDraft: string;
  configMasked: string;
  configDirty: boolean;
  configValidation: FileValidation | null;
  onConfigDraftChange: (next: string) => void;
  authDraft: string;
  authMasked: string;
  authDirty: boolean;
  authValidation: FileValidation | null;
  onAuthDraftChange: (next: string) => void;
  noteDraft: string;
  onNoteDraftChange: (next: string) => void;
  envRowsDraft: EnvDraftRow[];
  onAddEnvRow: () => void;
  onUpdateEnvRow: (id: string, patch: { key?: string; value?: string }) => void;
  onRemoveEnvRow: (id: string) => void;
  normalizedExtraEnv: Record<string, string>;
  metaDirty: boolean;
  metaError: string | null;
  metaInvalidRowIndex: number | null;
  metaInvalidField: EnvErrorField | null;
  metaNoteInvalid: boolean;
  maskSecrets: boolean;
  onToggleMaskSecrets: () => void;
  workDir: string;
  workDirDirty: boolean;
  workDirValid: boolean;
  sharedLaunchpadDir: string;
  recentWorkDirs: string[];
  onWorkDirChange: (next: string) => void;
  onWorkDirBlur: () => void;
  onBrowseWorkDir: () => void;
  cliArgs: string;
  cliArgsDirty: boolean;
  onCliArgsChange: (next: string) => void;
  terminals: TerminalInfo[];
  globalTerminalLabel: string;
  terminalOverride: string;
  onTerminalOverrideChange: (terminalId: string) => void;
  focusRenameSignal: number;
  focusCredentialsSignal: number;
  saving: boolean;
  filesLoading?: boolean;
  sessionPolicyBusy: boolean;
  launchBusy: boolean;
  busy: boolean;
  batchTestResult?: ConnectionTestResult | null;
  launchNotice: { kind: "warn" | "error"; text: string } | null;
  onDismissLaunchNotice: () => void;
  onCommitRename: (oldName: string, newName: string) => Promise<void>;
  onGuardDiscard: (proceed: () => void) => void;
  onOpenFolder: () => void;
  onDuplicate: () => void;
  onDelete: () => void;
  onReloadAll: () => void;
  onReloadSingleFile: (which: "config" | "auth") => void;
  onSaveAll: () => void;
  onLaunchCli: () => void;
  onOpenTerminalOnly: () => void;
  onCopyEnvCommand: () => void;
  onChangeSessionPolicy: (policy: SessionPolicy) => void;
  onCopyText: (value: string) => void;
  onFlash: (kind: ToastMessage["kind"], text: string, ms?: number) => void;
  requestConfirm: (options: ConfirmOptions, onConfirm: () => Promise<void>) => void;
  onRequestClose: () => void;
}

export function buildConnectionTestParams({
  engineKey,
  profileName,
  configDraft,
  authDraft,
  configDirty,
  authDirty,
}: {
  engineKey: string;
  profileName: string;
  configDraft: string;
  authDraft: string;
  configDirty: boolean;
  authDirty: boolean;
}): {
  engine: string;
  baseUrl: string | null;
  apiKey: string | null;
  model: string | null;
  profileName: string | null;
  authHeader: "bearer" | "x-api-key" | null;
} {
  let baseUrl = "";
  let apiKey = "";
  let model = "";
  let keyDirty = authDirty;
  let baseUrlDirty = configDirty;
  let claudeAuthHeader: "bearer" | "x-api-key" | null = null;

  if (engineKey === "codex") {
    const cfg = parseCodexConfig(configDraft);
    const auth = parseCodexAuth(authDraft);
    baseUrl = cfg.baseUrl;
    model = cfg.model;
    apiKey = auth.apiKey;
  } else if (engineKey === "claude") {
    const cfg = parseClaudeConfig(configDraft);
    baseUrl = cfg.baseUrl;
    model = cfg.model || cfg.opusModel || cfg.sonnetModel || cfg.haikuModel;
    apiKey = cfg.authToken;
    if (apiKey.trim()) {
      claudeAuthHeader = "bearer";
    } else {
      const raw = safeParseJsonObject(configDraft);
      const env =
        raw.env && typeof raw.env === "object" && !Array.isArray(raw.env)
          ? (raw.env as Record<string, unknown>)
          : {};
      if (typeof env.ANTHROPIC_API_KEY === "string" && env.ANTHROPIC_API_KEY.trim()) {
        apiKey = env.ANTHROPIC_API_KEY;
        claudeAuthHeader = "x-api-key";
      }
    }
    keyDirty = configDirty;
  } else if (engineKey === "gemini") {
    const parsed = parseGeminiConfig(configDraft, authDraft);
    baseUrl = parsed.baseUrl;
    model = parsed.model;
    apiKey = parsed.apiKey;
    baseUrlDirty = authDirty;
  } else if (engineKey === "opencode") {
    const parsed = parseOpenCodeConfig(configDraft, authDraft);
    const inlineKey = parseOpenCodeConfig(configDraft, "{}").apiKey.trim();
    baseUrl = parsed.baseUrl;
    model = parsed.model;
    apiKey = parsed.apiKey;
    keyDirty = authDirty || (configDirty && Boolean(inlineKey));
  } else if (engineKey === "qwen") {
    const parsed = parseQwenConfig(configDraft, authDraft);
    baseUrl = parsed.baseUrl;
    model = parsed.model;
    apiKey = parsed.apiKey;
    baseUrlDirty = authDirty;
  }

  const trimmedBaseUrl = baseUrl.trim();
  const trimmedKey = apiKey.trim();
  const trimmedModel = model.trim();
  const isMasked =
    trimmedKey.includes(MASK_PLACEHOLDER) ||
    (trimmedKey.endsWith("...") && trimmedKey.length <= 12);
  const useSavedKey = !keyDirty || isMasked;
  const resolvedBaseUrl = trimmedBaseUrl || (baseUrlDirty ? "" : null);

  return {
    engine: engineKey,
    baseUrl: resolvedBaseUrl,
    apiKey: useSavedKey ? null : trimmedKey,
    model: trimmedModel || null,
    profileName: useSavedKey || Boolean(trimmedKey) ? profileName : null,
    authHeader: useSavedKey ? null : claudeAuthHeader,
  };
}

export function ProfileInspectorDrawer({
  open,
  engine,
  profile,
  existingNames,
  platform,
  sharedHome,
  mode,
  onModeChange,
  rawFile,
  onRawFileChange,
  assetsReloadNonce,
  configDraft,
  configMasked,
  configDirty,
  configValidation,
  onConfigDraftChange,
  authDraft,
  authMasked,
  authDirty,
  authValidation,
  onAuthDraftChange,
  noteDraft,
  onNoteDraftChange,
  envRowsDraft,
  onAddEnvRow,
  onUpdateEnvRow,
  onRemoveEnvRow,
  normalizedExtraEnv,
  metaDirty,
  metaError,
  metaInvalidRowIndex,
  metaInvalidField,
  metaNoteInvalid,
  maskSecrets,
  onToggleMaskSecrets,
  workDir,
  workDirDirty,
  workDirValid,
  sharedLaunchpadDir,
  recentWorkDirs,
  onWorkDirChange,
  onWorkDirBlur,
  onBrowseWorkDir,
  cliArgs,
  cliArgsDirty,
  onCliArgsChange,
  terminals,
  globalTerminalLabel,
  terminalOverride,
  onTerminalOverrideChange,
  focusRenameSignal,
  focusCredentialsSignal,
  saving,
  filesLoading = false,
  sessionPolicyBusy,
  launchBusy,
  busy,
  batchTestResult = null,
  launchNotice,
  onDismissLaunchNotice,
  onCommitRename,
  onGuardDiscard,
  onOpenFolder,
  onDuplicate,
  onDelete,
  onReloadAll,
  onReloadSingleFile,
  onSaveAll,
  onLaunchCli,
  onOpenTerminalOnly,
  onCopyEnvCommand,
  onChangeSessionPolicy,
  onCopyText,
  onFlash,
  requestConfirm,
  onRequestClose,
}: ProfileInspectorDrawerProps) {
  const { dict, fmt } = useI18n();
  const [renaming, setRenaming] = useState(false);
  const [renameValue, setRenameValue] = useState("");
  const [renameSubmitError, setRenameSubmitError] = useState<string | null>(null);
  const [launchMenuOpen, setLaunchMenuOpen] = useState(false);
  const [testingConnection, setTestingConnection] = useState(false);
  const [connectionTestResult, setConnectionTestResult] = useState<ConnectionTestResult | null>(
    null
  );
  const [availableModels, setAvailableModels] = useState<string[]>([]);

  const renameInputRef = useRef<HTMLInputElement | null>(null);
  const renameSubmittingRef = useRef(false);
  const lastHandledRenameSignalRef = useRef(0);
  const launchMenuRef = useRef<HTMLDivElement | null>(null);
  const testSeqRef = useRef(0);
  const batchModelsRef = useRef<string[] | undefined>(undefined);
  batchModelsRef.current = batchTestResult?.models;

  useEffect(() => {
    setRenameSubmitError(null);
    setLaunchMenuOpen(false);
    if (open && profile) {
      setRenameValue(profile.name);
      if (focusRenameSignal > lastHandledRenameSignalRef.current) {
        lastHandledRenameSignalRef.current = focusRenameSignal;
        setRenaming(true);
      } else {
        setRenaming(false);
      }
    } else {
      setRenaming(false);
    }
  }, [open, profile?.name, engine?.key, focusRenameSignal]);

  useEffect(() => {
    testSeqRef.current += 1;
    setTestingConnection(false);
    setConnectionTestResult(null);
    setAvailableModels(
      open && batchModelsRef.current && batchModelsRef.current.length > 0
        ? batchModelsRef.current
        : []
    );
    return () => {
      testSeqRef.current += 1;
    };
  }, [open, profile?.name, engine?.key]);

  useEffect(() => {
    if (!open || !batchTestResult?.models?.length) return;
    setAvailableModels((prev) => (prev.length === 0 ? batchTestResult.models! : prev));
  }, [open, batchTestResult?.models]);

  useEffect(() => {
    if (renaming) {
      renameInputRef.current?.focus();
      renameInputRef.current?.select();
    }
  }, [renaming]);

  useEffect(() => {
    if (!launchMenuOpen) return;
    const onDown = (e: MouseEvent) => {
      if (launchMenuRef.current && !launchMenuRef.current.contains(e.target as Node)) {
        setLaunchMenuOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setLaunchMenuOpen(false);
      }
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey, true);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey, true);
    };
  }, [launchMenuOpen]);

  if (!open || !engine || !profile) return null;

  const hasDirty = configDirty || authDirty || metaDirty || workDirDirty || cliArgsDirty;
  const hasValidationErr =
    Boolean(configValidation && !configValidation.valid) ||
    Boolean(authValidation && !authValidation.valid) ||
    Boolean(metaError) ||
    !workDirValid;

  const liveRenameCode = renaming
    ? validateProfileName(renameValue, {
        existingNames,
        ignoreName: profile.name,
      })
    : null;
  const liveRenameHint =
    renaming && renameValue !== profile.name
      ? formatProfileNameError(liveRenameCode, dict.modals.newProfile)
      : null;

  const startRename = () => {
    const begin = () => {
      setRenaming(true);
      setRenameValue(profile.name);
      setRenameSubmitError(null);
    };
    if (hasDirty) {
      onGuardDiscard(begin);
    } else {
      begin();
    }
  };

  const cancelRename = () => {
    setRenaming(false);
    setRenameValue(profile.name);
    setRenameSubmitError(null);
  };

  const submitRename = async (onBlurCancelIfInvalid = false) => {
    if (renameSubmittingRef.current) return;
    const trimmed = renameValue.trim();
    if (!trimmed || trimmed === profile.name) {
      cancelRename();
      return;
    }
    if (liveRenameCode) {
      if (onBlurCancelIfInvalid) {
        cancelRename();
      }
      return;
    }
    renameSubmittingRef.current = true;
    try {
      setRenameSubmitError(null);
      await onCommitRename(profile.name, trimmed);
      setRenaming(false);
    } catch (err) {
      setRenameSubmitError(formatInvokeError(err));
    } finally {
      renameSubmittingRef.current = false;
    }
  };

  const handleTestConnection = async () => {
    if (testingConnection || saving || filesLoading) return;
    const seq = ++testSeqRef.current;
    setTestingConnection(true);
    setConnectionTestResult(null);
    try {
      const payload = {
        ...buildConnectionTestParams({
          engineKey: engine.key,
          profileName: profile.name,
          configDraft,
          authDraft,
          configDirty,
          authDirty,
        }),
        proxyEnv: !filesLoading && !metaError ? normalizedExtraEnv : undefined,
      };
      const res = await api.testConnection(payload);
      if (seq === testSeqRef.current) {
        setConnectionTestResult(res);
        if (res.models && res.models.length > 0) {
          setAvailableModels(res.models);
        }
      }
    } catch (err) {
      if (seq === testSeqRef.current) {
        setConnectionTestResult({
          ok: false,
          statusCode: null,
          latencyMs: 0,
          endpoint: "",
          message: formatInvokeError(err),
          modelCount: null,
          modelFound: null,
        });
      }
    } finally {
      if (seq === testSeqRef.current) {
        setTestingConnection(false);
      }
    }
  };

  const engineLabel = engineShortName(engine.key, engine.label);

  return (
    <div
      id="profile-inspector-backdrop"
      className="inspector-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="inspector-profile-title"
      onClick={onRequestClose}
    >
      <aside
        id="profile-inspector-drawer"
        className="inspector-drawer"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Drawer Header */}
        <header className="inspector-header">
          <div className="inspector-header-top">
            <div className="inspector-identity">
              <span className={`engine-pill ${engine.key}`}>
                <EngineBrandIcon engine={engine.key} size={13} />
                <span>{engineLabel}</span>
              </span>

              {renaming ? (
                <div className="inspector-rename-row">
                  <input
                    ref={renameInputRef}
                    id="input-inspector-rename"
                    type="text"
                    className={`input input-sm${liveRenameHint || renameSubmitError ? " invalid" : ""}`}
                    value={renameValue}
                    autoFocus
                    onChange={(e) => {
                      setRenameValue(e.target.value);
                      if (renameSubmitError) setRenameSubmitError(null);
                    }}
                    onKeyDown={(e) => {
                      e.stopPropagation();
                      if (e.key === "Enter") {
                        e.preventDefault();
                        void submitRename(false);
                      } else if (e.key === "Escape") {
                        e.preventDefault();
                        cancelRename();
                      }
                    }}
                    onBlur={() => void submitRename(true)}
                  />
                </div>
              ) : (
                <div className="inspector-name-wrap">
                  <h2 id="inspector-profile-title" className="inspector-title" title={profile.name}>
                    {profile.name}
                  </h2>
                  <button
                    id="btn-inspector-rename"
                    type="button"
                    className="btn-icon-ghost"
                    onClick={startRename}
                    title={dict.inspector.renameBtn}
                    aria-label={dict.inspector.renameBtn}
                  >
                    <EditIcon size={13} />
                  </button>
                </div>
              )}
            </div>

            <div className="inspector-header-actions">
              <button
                id="btn-inspector-folder"
                type="button"
                className="btn-icon-ghost"
                onClick={onOpenFolder}
                title={fmt(dict.inspector.openFolder, { fm: platform.fileManagerLabel })}
                aria-label={fmt(dict.inspector.openFolder, { fm: platform.fileManagerLabel })}
              >
                <FolderIcon size={15} />
              </button>
              <button
                id="btn-inspector-duplicate"
                type="button"
                className="btn-icon-ghost"
                onClick={onDuplicate}
                title={dict.inspector.duplicate}
                aria-label={dict.inspector.duplicate}
              >
                <CopyIcon size={15} />
              </button>
              <button
                id="btn-inspector-delete"
                type="button"
                className="btn-icon-ghost danger"
                onClick={onDelete}
                title={dict.inspector.delete}
                aria-label={dict.inspector.delete}
              >
                <TrashIcon size={15} />
              </button>
              <button
                id="btn-inspector-close"
                type="button"
                className="btn-icon-ghost"
                onClick={onRequestClose}
                title={dict.inspector.close}
                aria-label={dict.inspector.close}
              >
                <CloseIcon size={16} />
              </button>
            </div>
          </div>

          {liveRenameHint && (
            <span className="field-error" role="alert">
              {liveRenameHint}
            </span>
          )}

          {renameSubmitError && (
            <div className="notice-card error compact" role="alert">
              <div className="notice-card-head">
                <span className="notice-card-title">
                  <AlertIcon size={13} />
                  <span>{dict.inspector.renameFailed}</span>
                </span>
                <button
                  type="button"
                  className="btn btn-xs btn-ghost"
                  onClick={() => setRenameSubmitError(null)}
                >
                  {dict.common.dismiss}
                </button>
              </div>
              <pre className="notice-card-pre">{renameSubmitError}</pre>
            </div>
          )}

          {/* Segmented Visual Setup | Raw Files Toggle */}
          <div className="inspector-mode-bar">
            <div className="segmented-control" role="tablist" aria-label="Editor mode">
              <button
                id="inspector-mode-visual"
                type="button"
                role="tab"
                aria-selected={mode === "visual"}
                className={`segmented-btn${mode === "visual" ? " active" : ""}`}
                onClick={() => onModeChange("visual")}
              >
                <SlidersIcon size={13} />
                <span>{dict.inspector.visualTab}</span>
              </button>
              <button
                id="inspector-mode-raw"
                type="button"
                role="tab"
                aria-selected={mode === "raw"}
                className={`segmented-btn${mode === "raw" ? " active" : ""}`}
                onClick={() => onModeChange("raw")}
              >
                <CodeIcon size={13} />
                <span>{dict.inspector.rawTab}</span>
              </button>
            </div>
          </div>
        </header>

        {/* Drawer Scroll Body */}
        <div className="inspector-body" data-scroll="">
          {mode === "visual" ? (
            <VisualConfigForm
              engine={engine}
              profile={profile}
              platform={platform}
              sharedHome={sharedHome}
              assetsReloadNonce={assetsReloadNonce}
              configDraft={configDraft}
              configDirty={configDirty}
              authDraft={authDraft}
              onConfigDraftChange={onConfigDraftChange}
              onAuthDraftChange={onAuthDraftChange}
              onReloadConfig={() => onReloadSingleFile("config")}
              noteDraft={noteDraft}
              onNoteDraftChange={onNoteDraftChange}
              envRowsDraft={envRowsDraft}
              onAddEnvRow={onAddEnvRow}
              onUpdateEnvRow={onUpdateEnvRow}
              onRemoveEnvRow={onRemoveEnvRow}
              metaError={metaError}
              metaInvalidRowIndex={metaInvalidRowIndex}
              metaInvalidField={metaInvalidField}
              metaNoteInvalid={metaNoteInvalid}
              workDir={workDir}
              workDirValid={workDirValid}
              sharedLaunchpadDir={sharedLaunchpadDir}
              recentWorkDirs={recentWorkDirs}
              onWorkDirChange={onWorkDirChange}
              onWorkDirBlur={onWorkDirBlur}
              onBrowseWorkDir={onBrowseWorkDir}
              cliArgs={cliArgs}
              onCliArgsChange={onCliArgsChange}
              terminals={terminals}
              globalTerminalLabel={globalTerminalLabel}
              terminalOverride={terminalOverride}
              onTerminalOverrideChange={onTerminalOverrideChange}
              focusCredentialsSignal={focusCredentialsSignal}
              onOpenTerminalOnly={onOpenTerminalOnly}
              onCopyEnvCommand={onCopyEnvCommand}
              sessionPolicyBusy={sessionPolicyBusy}
              onChangeSessionPolicy={onChangeSessionPolicy}
              onSwitchToRawSecondary={() => {
                onRawFileChange("auth");
                onModeChange("raw");
              }}
              onCopyText={onCopyText}
              onFlash={onFlash}
              requestConfirm={requestConfirm}
              launchBusy={launchBusy}
              launchNotice={launchNotice}
              onDismissLaunchNotice={onDismissLaunchNotice}
              busy={busy || saving || filesLoading}
              testingConnection={testingConnection}
              connectionTestResult={connectionTestResult}
              onTestConnection={() => void handleTestConnection()}
              onDismissConnectionTest={() => setConnectionTestResult(null)}
              availableModels={availableModels}
              fetchingModels={testingConnection}
              onFetchModels={() => void handleTestConnection()}
            />
          ) : (
            <RawFilesEditor
              engine={engine}
              activeFile={rawFile}
              onSelectFile={onRawFileChange}
              configDraft={configDraft}
              configMasked={configMasked}
              configDirty={configDirty}
              configValidation={configValidation}
              onConfigChange={onConfigDraftChange}
              authDraft={authDraft}
              authMasked={authMasked}
              authDirty={authDirty}
              authValidation={authValidation}
              onAuthChange={onAuthDraftChange}
              maskSecrets={maskSecrets}
              onToggleMaskSecrets={onToggleMaskSecrets}
              onReloadFile={onReloadSingleFile}
            />
          )}
        </div>

        {/* Sticky Drawer Footer with Launch Split Button */}
        <footer className="inspector-footer">
          <div className="inspector-footer-status">
            {hasValidationErr ? (
              <span className="status-indicator err">
                <AlertIcon size={13} />
                <span>{dict.common.invalid}</span>
              </span>
            ) : hasDirty ? (
              <span className="status-indicator dirty">
                <span className="dirty-dot" aria-hidden="true" />
                <span>{dict.inspector.unsavedChanges}</span>
              </span>
            ) : (
              <span className="status-indicator saved">
                <CheckIcon size={13} />
                <span>{dict.inspector.allSaved}</span>
              </span>
            )}

            <button
              id="btn-drawer-reload"
              type="button"
              className="btn btn-xs btn-ghost"
              onClick={onReloadAll}
              disabled={saving || launchBusy || filesLoading}
              title={dict.common.reload}
            >
              <RefreshIcon size={12} />
              <span>{dict.common.reload}</span>
            </button>
          </div>

          <div className="inspector-footer-actions">
            <button
              id="btn-drawer-save"
              type="button"
              className="btn btn-soft"
              onClick={onSaveAll}
              disabled={saving || filesLoading || !hasDirty || hasValidationErr}
            >
              <SaveIcon size={13} />
              <span>{saving ? dict.common.saving : dict.common.save}</span>
              <span className="kbd">{formatShortcut(platform, "S")}</span>
            </button>

            <div className="split-btn-group popover-anchor" ref={launchMenuRef}>
              <button
                id="btn-drawer-launch"
                type="button"
                className="btn btn-primary split-btn-main"
                onClick={onLaunchCli}
                disabled={launchBusy || saving || filesLoading || hasValidationErr}
              >
                {launchBusy ? (
                  <span className="spinner" aria-hidden="true" />
                ) : (
                  <PlayIcon size={12} />
                )}
                <span>
                  {launchBusy ? dict.launchpad.cardLaunching : dict.launchpad.cardLaunch}
                </span>
                <span className="kbd kbd-on-primary">{formatShortcut(platform, "↵")}</span>
              </button>

              <button
                id="btn-drawer-launch-more"
                type="button"
                className="btn btn-primary split-btn-caret"
                aria-haspopup="menu"
                aria-expanded={launchMenuOpen}
                aria-label={dict.inspector.launchMoreOptions}
                title={dict.inspector.launchMoreOptions}
                disabled={launchBusy || saving || filesLoading || hasValidationErr}
                onClick={() => setLaunchMenuOpen((v) => !v)}
              >
                <ChevronDownIcon size={13} />
              </button>

              {launchMenuOpen && (
                <div className="popover-panel popover-menu align-right open-up" role="menu">
                  <button
                    type="button"
                    role="menuitem"
                    className="popover-item"
                    onClick={() => {
                      setLaunchMenuOpen(false);
                      onOpenTerminalOnly();
                    }}
                  >
                    <TerminalIcon size={13} />
                    <span className="popover-item-title">{dict.inspector.openTerminalOnly}</span>
                  </button>
                  <button
                    type="button"
                    role="menuitem"
                    className="popover-item"
                    onClick={() => {
                      setLaunchMenuOpen(false);
                      onCopyEnvCommand();
                    }}
                  >
                    <CodeIcon size={13} />
                    <span className="popover-item-title">{dict.inspector.copyEnvCommand}</span>
                  </button>
                </div>
              )}
            </div>
          </div>
        </footer>
      </aside>
    </div>
  );
}
