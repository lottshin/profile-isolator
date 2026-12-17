import { useEffect, useMemo, useRef } from "react";
import type {
  ConfirmOptions,
  ConnectionTestResult,
  EngineInfo,
  PlatformInfo,
  ProfileSummary,
  SessionPolicy,
  TerminalInfo,
  ToastMessage,
} from "../../types/api";
import { useI18n } from "../../i18n";
import {
  applyPresetToDrafts,
  getPresetsForEngine,
  isPresetActive,
  type ProviderPreset,
} from "../../lib/parsers";
import type { EnvErrorField } from "../../lib/validation";
import { CloseIcon, ZapIcon } from "../ui/Icons";
import { ClaudeForm } from "./forms/ClaudeForm";
import { CodexForm } from "./forms/CodexForm";
import {
  LaunchNoticeBanner,
  PresetPillsSection,
  SessionsIsolationSection,
  WorkspaceLaunchSection,
} from "./forms/FormPrimitives";
import { GeminiForm } from "./forms/GeminiForm";
import { OpenCodeForm } from "./forms/OpenCodeForm";
import { ProfileAssetsSection } from "./forms/ProfileAssetsSection";
import { ProfileMetaSection, type EnvDraftRow } from "./forms/ProfileMetaSection";
import { QwenForm } from "./forms/QwenForm";

function collectPresetModels(presets: readonly ProviderPreset[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  const push = (val?: string) => {
    const trimmed = val?.trim() ?? "";
    if (!trimmed || seen.has(trimmed)) return;
    seen.add(trimmed);
    out.push(trimmed);
  };
  for (const p of presets) {
    push(p.codex?.model);
    push(p.claude?.model);
    push(p.claude?.opusModel);
    push(p.claude?.sonnetModel);
    push(p.claude?.haikuModel);
    push(p.gemini?.model);
    push(p.opencode?.model);
    push(p.qwen?.model);
  }
  return out;
}

interface VisualConfigFormProps {
  engine: EngineInfo;
  profile: ProfileSummary;
  platform: PlatformInfo;
  sharedHome: string;
  assetsReloadNonce: number;
  configDraft: string;
  configDirty: boolean;
  authDraft: string;
  onConfigDraftChange: (next: string) => void;
  onAuthDraftChange: (next: string) => void;
  onReloadConfig: () => void;
  noteDraft: string;
  onNoteDraftChange: (next: string) => void;
  envRowsDraft: EnvDraftRow[];
  onAddEnvRow: () => void;
  onUpdateEnvRow: (id: string, patch: { key?: string; value?: string }) => void;
  onRemoveEnvRow: (id: string) => void;
  metaError: string | null;
  metaInvalidRowIndex: number | null;
  metaInvalidField: EnvErrorField | null;
  metaNoteInvalid: boolean;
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
  focusCredentialsSignal: number;
  onOpenTerminalOnly: () => void;
  onCopyEnvCommand: () => void;
  sessionPolicyBusy: boolean;
  onChangeSessionPolicy: (policy: SessionPolicy) => void;
  onSwitchToRawSecondary: () => void;
  onCopyText: (value: string) => void;
  onFlash: (kind: ToastMessage["kind"], text: string, ms?: number) => void;
  requestConfirm: (options: ConfirmOptions, onConfirm: () => Promise<void>) => void;
  launchBusy: boolean;
  launchNotice: { kind: "warn" | "error"; text: string } | null;
  onDismissLaunchNotice: () => void;
  busy: boolean;
  testingConnection?: boolean;
  connectionTestResult?: ConnectionTestResult | null;
  onTestConnection?: () => void;
  onDismissConnectionTest?: () => void;
  availableModels?: readonly string[];
  fetchingModels?: boolean;
  onFetchModels?: () => void;
}

export function VisualConfigForm({
  engine,
  profile,
  platform,
  sharedHome,
  assetsReloadNonce,
  configDraft,
  configDirty,
  authDraft,
  onConfigDraftChange,
  onAuthDraftChange,
  onReloadConfig,
  noteDraft,
  onNoteDraftChange,
  envRowsDraft,
  onAddEnvRow,
  onUpdateEnvRow,
  onRemoveEnvRow,
  metaError,
  metaInvalidRowIndex,
  metaInvalidField,
  metaNoteInvalid,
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
  focusCredentialsSignal,
  onOpenTerminalOnly,
  onCopyEnvCommand,
  sessionPolicyBusy,
  onChangeSessionPolicy,
  onSwitchToRawSecondary,
  onCopyText,
  onFlash,
  requestConfirm,
  launchBusy,
  launchNotice,
  onDismissLaunchNotice,
  busy,
  testingConnection = false,
  connectionTestResult = null,
  onTestConnection,
  onDismissConnectionTest,
  availableModels = [],
  fetchingModels = false,
  onFetchModels,
}: VisualConfigFormProps) {
  const { dict, fmt } = useI18n();
  const apiKeyInputRef = useRef<HTMLInputElement | null>(null);
  const lastHandledCredSignalRef = useRef(0);

  useEffect(() => {
    if (focusCredentialsSignal > lastHandledCredSignalRef.current) {
      lastHandledCredSignalRef.current = focusCredentialsSignal;
      window.requestAnimationFrame(() => {
        apiKeyInputRef.current?.scrollIntoView({ behavior: "smooth", block: "center" });
        apiKeyInputRef.current?.focus();
      });
    }
  }, [focusCredentialsSignal, profile.name, engine.key]);

  const presets = getPresetsForEngine(engine.key);
  const presetModels = useMemo(() => collectPresetModels(presets), [presets]);

  const handleApplyPreset = (preset: ProviderPreset) => {
    const next = applyPresetToDrafts(engine.key, preset, configDraft, authDraft);
    if (next.configDraft !== configDraft) onConfigDraftChange(next.configDraft);
    if (next.authDraft !== authDraft) onAuthDraftChange(next.authDraft);
  };

  const formatTestSummary = (res: ConnectionTestResult): string => {
    if (res.ok) {
      if (res.statusCode === 429) {
        return fmt(dict.inspector.testConnectionOkMsg, {
          message: res.message,
          ms: res.latencyMs,
        });
      }
      if (res.statusCode != null && res.modelCount != null) {
        return fmt(dict.inspector.testConnectionOkModels, {
          code: res.statusCode,
          ms: res.latencyMs,
          count: res.modelCount,
        });
      }
      if (res.statusCode != null) {
        return fmt(dict.inspector.testConnectionOkCode, {
          code: res.statusCode,
          ms: res.latencyMs,
        });
      }
      return fmt(dict.inspector.testConnectionOkMsg, {
        message: res.message,
        ms: res.latencyMs,
      });
    }
    return res.latencyMs > 0
      ? fmt(dict.inspector.testConnectionFailMs, {
          message: res.message,
          ms: res.latencyMs,
        })
      : res.message;
  };

  return (
    <div className="inspector-sheet">
      {launchNotice && (
        <LaunchNoticeBanner
          notice={launchNotice}
          onCopyText={onCopyText}
          onDismiss={onDismissLaunchNotice}
        />
      )}

      {/* 1. Provider Quick Presets */}
      <PresetPillsSection
        presets={presets}
        isMatch={(preset) => isPresetActive(engine.key, preset, configDraft, authDraft)}
        onApply={handleApplyPreset}
      />

      {/* 2. Engine-Specific Connection & Credentials */}
      <section className="inspector-section">
        <div className="inspector-section-head row">
          <h3 className="inspector-section-title">{dict.inspector.connectionTitle}</h3>
          {onTestConnection && (
            <button
              id="btn-test-connection"
              type="button"
              className="btn btn-xs btn-soft"
              onClick={onTestConnection}
              disabled={testingConnection || busy}
            >
              {testingConnection ? (
                <span className="spinner" aria-hidden="true" />
              ) : (
                <ZapIcon size={12} />
              )}
              <span>
                {testingConnection
                  ? dict.inspector.testConnectionTesting
                  : dict.inspector.testConnectionBtn}
              </span>
            </button>
          )}
        </div>

        {connectionTestResult && (
          <div
            id="connection-test-result"
            className={`conn-test-banner${connectionTestResult.ok ? " ok" : " err"}`}
            role={connectionTestResult.ok ? "status" : "alert"}
            title={connectionTestResult.endpoint || undefined}
          >
            <span className="conn-test-dot" aria-hidden="true" />
            <span className="conn-test-text tabular">
              {formatTestSummary(connectionTestResult)}
            </span>
            {connectionTestResult.ok && connectionTestResult.modelFound === false && (
              <span className="pill-badge pill-warn conn-test-tag">
                {dict.inspector.testConnectionModelMissing}
              </span>
            )}
            {onDismissConnectionTest && (
              <button
                type="button"
                className="conn-test-dismiss"
                onClick={onDismissConnectionTest}
                aria-label={dict.inspector.testConnectionDismiss}
                title={dict.inspector.testConnectionDismiss}
              >
                <CloseIcon size={12} />
              </button>
            )}
          </div>
        )}

        {engine.key === "codex" && (
          <CodexForm
            configDraft={configDraft}
            authDraft={authDraft}
            onConfigDraftChange={onConfigDraftChange}
            onAuthDraftChange={onAuthDraftChange}
            onCopyText={onCopyText}
            apiKeyInputRef={apiKeyInputRef}
            availableModels={availableModels}
            presetModels={presetModels}
            fetchingModels={fetchingModels}
            onFetchModels={onFetchModels}
            disabled={busy}
          />
        )}
        {engine.key === "claude" && (
          <ClaudeForm
            configDraft={configDraft}
            onConfigDraftChange={onConfigDraftChange}
            onSwitchToRawSecondary={onSwitchToRawSecondary}
            onCopyText={onCopyText}
            apiKeyInputRef={apiKeyInputRef}
            availableModels={availableModels}
            presetModels={presetModels}
            fetchingModels={fetchingModels}
            onFetchModels={onFetchModels}
            disabled={busy}
          />
        )}
        {engine.key === "gemini" && (
          <GeminiForm
            engine={engine}
            configDraft={configDraft}
            authDraft={authDraft}
            onConfigDraftChange={onConfigDraftChange}
            onAuthDraftChange={onAuthDraftChange}
            onSwitchToRawSecondary={onSwitchToRawSecondary}
            onCopyText={onCopyText}
            apiKeyInputRef={apiKeyInputRef}
            availableModels={availableModels}
            presetModels={presetModels}
            fetchingModels={fetchingModels}
            onFetchModels={onFetchModels}
            disabled={busy}
          />
        )}
        {engine.key === "opencode" && (
          <OpenCodeForm
            engine={engine}
            configDraft={configDraft}
            authDraft={authDraft}
            onConfigDraftChange={onConfigDraftChange}
            onAuthDraftChange={onAuthDraftChange}
            onSwitchToRawSecondary={onSwitchToRawSecondary}
            onCopyText={onCopyText}
            apiKeyInputRef={apiKeyInputRef}
            availableModels={availableModels}
            presetModels={presetModels}
            fetchingModels={fetchingModels}
            onFetchModels={onFetchModels}
            disabled={busy}
          />
        )}
        {engine.key === "qwen" && (
          <QwenForm
            engine={engine}
            configDraft={configDraft}
            authDraft={authDraft}
            onConfigDraftChange={onConfigDraftChange}
            onAuthDraftChange={onAuthDraftChange}
            onSwitchToRawSecondary={onSwitchToRawSecondary}
            onCopyText={onCopyText}
            apiKeyInputRef={apiKeyInputRef}
            availableModels={availableModels}
            presetModels={presetModels}
            fetchingModels={fetchingModels}
            onFetchModels={onFetchModels}
            disabled={busy}
          />
        )}
      </section>

      {/* 3. Workspace & Launch Options */}
      <WorkspaceLaunchSection
        engine={engine}
        platform={platform}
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
        onOpenTerminalOnly={onOpenTerminalOnly}
        onCopyEnvCommand={onCopyEnvCommand}
        launchBusy={launchBusy}
      />

      {/* 4. Note & Extra Environment Variables */}
      <ProfileMetaSection
        note={noteDraft}
        onNoteChange={onNoteDraftChange}
        envRows={envRowsDraft}
        onAddEnvRow={onAddEnvRow}
        onUpdateEnvRow={onUpdateEnvRow}
        onRemoveEnvRow={onRemoveEnvRow}
        errorMessage={metaError}
        invalidRowIndex={metaInvalidRowIndex}
        invalidRowField={metaInvalidField}
        noteInvalid={metaNoteInvalid}
        disabled={busy}
      />

      {/* 5. Sessions & Isolation */}
      <SessionsIsolationSection
        engine={engine}
        profile={profile}
        platform={platform}
        sharedHome={sharedHome}
        workDir={workDir}
        busy={busy}
        sessionPolicyBusy={sessionPolicyBusy}
        onChangeSessionPolicy={onChangeSessionPolicy}
        onCopyText={onCopyText}
      />

      {/* 6. Global Instructions & MCP Servers */}
      <ProfileAssetsSection
        engine={engine}
        profile={profile}
        platform={platform}
        reloadNonce={assetsReloadNonce}
        configDirty={configDirty}
        onReloadConfig={onReloadConfig}
        disabled={busy}
        onFlash={onFlash}
        requestConfirm={requestConfirm}
      />
    </div>
  );
}
