import { useEffect, useRef } from "react";
import type {
  EngineInfo,
  PlatformInfo,
  ProfileSummary,
  SessionPolicy,
  TerminalInfo,
} from "../../types/api";
import { useI18n } from "../../i18n";
import {
  applyPresetToDrafts,
  getPresetsForEngine,
  isPresetActive,
  type ProviderPreset,
} from "../../lib/parsers";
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
import { QwenForm } from "./forms/QwenForm";

interface VisualConfigFormProps {
  engine: EngineInfo;
  profile: ProfileSummary;
  platform: PlatformInfo;
  sharedHome: string;
  configDraft: string;
  authDraft: string;
  onConfigDraftChange: (next: string) => void;
  onAuthDraftChange: (next: string) => void;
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
  launchBusy: boolean;
  launchNotice: { kind: "warn" | "error"; text: string } | null;
  onDismissLaunchNotice: () => void;
  busy: boolean;
}

export function VisualConfigForm({
  engine,
  profile,
  platform,
  sharedHome,
  configDraft,
  authDraft,
  onConfigDraftChange,
  onAuthDraftChange,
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
  launchBusy,
  launchNotice,
  onDismissLaunchNotice,
  busy,
}: VisualConfigFormProps) {
  const { dict } = useI18n();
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

  const handleApplyPreset = (preset: ProviderPreset) => {
    const next = applyPresetToDrafts(engine.key, preset, configDraft, authDraft);
    if (next.configDraft !== configDraft) onConfigDraftChange(next.configDraft);
    if (next.authDraft !== authDraft) onAuthDraftChange(next.authDraft);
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
        <div className="inspector-section-head">
          <h3 className="inspector-section-title">{dict.inspector.connectionTitle}</h3>
        </div>

        {engine.key === "codex" && (
          <CodexForm
            configDraft={configDraft}
            authDraft={authDraft}
            onConfigDraftChange={onConfigDraftChange}
            onAuthDraftChange={onAuthDraftChange}
            onCopyText={onCopyText}
            apiKeyInputRef={apiKeyInputRef}
          />
        )}
        {engine.key === "claude" && (
          <ClaudeForm
            configDraft={configDraft}
            onConfigDraftChange={onConfigDraftChange}
            onSwitchToRawSecondary={onSwitchToRawSecondary}
            onCopyText={onCopyText}
            apiKeyInputRef={apiKeyInputRef}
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

      {/* 4. Sessions & Isolation */}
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
    </div>
  );
}
