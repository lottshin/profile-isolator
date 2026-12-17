import { useCallback, useState } from "react";
import type {
  EngineInfo,
  GlobalSettings,
  LaunchResult,
  PlatformInfo,
  ProfileSummary,
  ProfileTarget,
  TerminalInfo,
  ToastMessage,
} from "../types/api";
import type { Dictionary } from "../i18n/en";
import { interpolate } from "../i18n";
import { api } from "../lib/api";
import { compactPath, formatInvokeError } from "../lib/format";
import { buildIsolatedLaunchCommand } from "../lib/shellCommand";

interface UseLaunchActionsParams {
  engines: EngineInfo[];
  profilesByEngine: Record<string, ProfileSummary[]>;
  platform: PlatformInfo;
  terminals: TerminalInfo[];
  globalSettings: GlobalSettings;
  sharedWorkDir: string;
  onSharedWorkDirStateChange: (dir: string) => void;
  dict: Dictionary;
  flash: (kind: ToastMessage["kind"], text: string, ms?: number) => void;
  getProfileWorkDir: (engineKey: string, name: string, fallbackCwd?: string | null) => string;
  setProfileWorkDir: (engineKey: string, name: string, dir: string) => void;
  getProfileArgs: (engineKey: string, name: string) => string;
  recordRecentWorkDir: (dir: string) => void;
  refreshEngine: (engineKey: string) => Promise<void>;
  inspectedTarget: ProfileTarget | null;
  drawerHasDirty: boolean;
  drawerWorkDir: string;
  drawerArgs: string;
  drawerTerminalOverride: string;
  handleSaveDrawer: () => Promise<boolean>;
  setDrawerLaunchNotice: (notice: { kind: "warn" | "error"; text: string } | null) => void;
  syncDrawerWorkDirIfInspected: (engineKey: string, name: string, nextDir: string) => void;
  copyToClipboard: (text: string, customToast?: string) => Promise<void>;
}

export function useLaunchActions({
  engines,
  profilesByEngine,
  platform,
  terminals,
  globalSettings,
  sharedWorkDir,
  onSharedWorkDirStateChange,
  dict,
  flash,
  getProfileWorkDir,
  setProfileWorkDir,
  getProfileArgs,
  recordRecentWorkDir,
  refreshEngine,
  inspectedTarget,
  drawerHasDirty,
  drawerWorkDir,
  drawerArgs,
  drawerTerminalOverride,
  handleSaveDrawer,
  setDrawerLaunchNotice,
  syncDrawerWorkDirIfInspected,
  copyToClipboard,
}: UseLaunchActionsParams) {
  const [launchingKey, setLaunchingKey] = useState<string | null>(null);

  const setSharedWorkDir = useCallback(
    (dir: string) => {
      onSharedWorkDirStateChange(dir);
      if (dir.trim()) recordRecentWorkDir(dir);
    },
    [onSharedWorkDirStateChange, recordRecentWorkDir]
  );

  const summarizeLaunch = useCallback(
    (result: LaunchResult): string => {
      const terminalName =
        terminals.find((t) => t.id === result.terminalUsed)?.label ??
        result.terminalUsed ??
        "Terminal";
      const parts: string[] = [
        result.runCli
          ? interpolate(dict.launch.summaryLaunched, { terminal: terminalName })
          : interpolate(dict.launch.summaryTerminal, { terminal: terminalName }),
      ];
      if (result.sessionMode === "project-view") {
        const count = result.sessionCount ?? 0;
        parts.push(
          result.sessionCached
            ? interpolate(dict.launch.summaryProjectCached, { count })
            : interpolate(dict.launch.summaryProjectBuilt, { count })
        );
      } else if (result.sessionMode === "full-share-fallback") {
        parts.push(dict.launch.summaryFallback);
      } else if (result.sessionMode === "full-share") {
        parts.push(dict.launch.summaryFullShare);
      } else if (result.sessionMode === "isolated") {
        parts.push(dict.launch.summaryIsolated);
      }
      return parts.join(" · ");
    },
    [terminals, dict.launch]
  );

  const executeLaunch = useCallback(
    async (
      engineKey: string,
      name: string,
      runCli: boolean,
      options?: { workDir?: string; cliArgs?: string; terminalOverride?: string }
    ) => {
      const summary = (profilesByEngine[engineKey] ?? []).find((p) => p.name === name);
      const effectiveWd = (
        options?.workDir !== undefined
          ? options.workDir
          : sharedWorkDir.trim() || getProfileWorkDir(engineKey, name, summary?.projectViewCwd)
      ).trim();

      if (effectiveWd) {
        const ok = await api.validateDir(effectiveWd);
        if (!ok) {
          flash("error", dict.inspector.workDirInvalid);
          return;
        }
        recordRecentWorkDir(effectiveWd);
      }

      const rawArgs =
        options?.cliArgs !== undefined ? options.cliArgs : getProfileArgs(engineKey, name);
      const parsedArgs = rawArgs.trim() ? rawArgs.trim().split(/\s+/) : [];
      const termChoice = options?.terminalOverride || globalSettings.terminal;
      const key = `${engineKey}:${name}`;

      setLaunchingKey(key);
      if (inspectedTarget?.engineKey === engineKey && inspectedTarget?.name === name) {
        setDrawerLaunchNotice(null);
      }

      try {
        const res = await api.launch(
          engineKey,
          name,
          effectiveWd || null,
          runCli,
          parsedArgs,
          termChoice
        );
        const msg = summarizeLaunch(res);
        if (res.warnings && res.warnings.length > 0) {
          if (inspectedTarget?.engineKey === engineKey && inspectedTarget?.name === name) {
            setDrawerLaunchNotice({ kind: "warn", text: res.warnings.join("\n\n") });
          }
          flash("warn", msg, 4200);
        } else {
          flash("ok", msg, 3400);
        }
        await refreshEngine(engineKey);
      } catch (err) {
        const errMsg = formatInvokeError(err);
        if (inspectedTarget?.engineKey === engineKey && inspectedTarget?.name === name) {
          setDrawerLaunchNotice({ kind: "error", text: errMsg });
        }
        flash("error", errMsg.split("\n")[0] || dict.launch.errorTitle, 5000);
      } finally {
        setLaunchingKey((cur) => (cur === key ? null : cur));
      }
    },
    [
      profilesByEngine,
      sharedWorkDir,
      getProfileWorkDir,
      getProfileArgs,
      recordRecentWorkDir,
      globalSettings.terminal,
      inspectedTarget,
      setDrawerLaunchNotice,
      summarizeLaunch,
      refreshEngine,
      flash,
      dict.inspector.workDirInvalid,
      dict.launch.errorTitle,
    ]
  );

  const handleLaunchFromDrawer = useCallback(
    async (runCli: boolean) => {
      if (!inspectedTarget) return;
      if (drawerHasDirty) {
        const savedOk = await handleSaveDrawer();
        if (!savedOk) return;
      }
      const effectiveWd = sharedWorkDir.trim() || drawerWorkDir.trim();
      await executeLaunch(inspectedTarget.engineKey, inspectedTarget.name, runCli, {
        workDir: effectiveWd,
        cliArgs: drawerArgs,
        terminalOverride: drawerTerminalOverride || undefined,
      });
    },
    [
      inspectedTarget,
      drawerHasDirty,
      handleSaveDrawer,
      sharedWorkDir,
      drawerWorkDir,
      drawerArgs,
      drawerTerminalOverride,
      executeLaunch,
    ]
  );

  const handlePickSharedWorkDir = useCallback(async () => {
    try {
      const picked = await api.pickFolder(dict.launchpad.sharedFolderTitle);
      if (picked) {
        setSharedWorkDir(picked);
      }
    } catch (err) {
      flash("error", formatInvokeError(err));
    }
  }, [dict.launchpad.sharedFolderTitle, setSharedWorkDir, flash]);

  const handlePickProfileWorkDir = useCallback(
    async (engineKey: string, name: string) => {
      try {
        const picked = await api.pickFolder(dict.inspector.workDirLabel);
        if (!picked) return;
        setProfileWorkDir(engineKey, name, picked);
        recordRecentWorkDir(picked);
        syncDrawerWorkDirIfInspected(engineKey, name, picked);
        flash(
          "ok",
          interpolate(dict.toasts.workDirSaved, {
            name,
            dir: compactPath(picked, platform.homeDir),
          }),
          2600
        );
      } catch (err) {
        flash("error", formatInvokeError(err));
      }
    },
    [
      dict.inspector.workDirLabel,
      dict.toasts.workDirSaved,
      platform.homeDir,
      setProfileWorkDir,
      recordRecentWorkDir,
      syncDrawerWorkDirIfInspected,
      flash,
    ]
  );

  const handleCopyEnvCommand = useCallback(
    async (
      engineKey: string,
      name: string,
      overrides?: {
        workDir?: string;
        cliArgs?: string;
        extraEnv?: Record<string, string>;
        metaError?: string | null;
      }
    ) => {
      const engine = engines.find((e) => e.key === engineKey);
      const profile = (profilesByEngine[engineKey] ?? []).find((p) => p.name === name);
      if (!engine || !profile) return;

      if (overrides?.metaError) {
        flash("warn", overrides.metaError, 4000);
        return;
      }

      const effectiveWd = (
        overrides?.workDir !== undefined
          ? overrides.workDir
          : sharedWorkDir.trim() || getProfileWorkDir(engineKey, name, profile.projectViewCwd)
      ).trim();

      const effectiveArgs =
        overrides?.cliArgs !== undefined ? overrides.cliArgs : getProfileArgs(engineKey, name);

      let extraEnv: Record<string, string> | undefined;
      if (overrides?.extraEnv !== undefined) {
        extraEnv = Object.keys(overrides.extraEnv).length > 0 ? overrides.extraEnv : undefined;
      } else if ((profile.extraEnvCount ?? 0) > 0) {
        try {
          const meta = await api.getProfileMeta(engine.key, profile.name);
          if (meta.extraEnv && Object.keys(meta.extraEnv).length > 0) {
            extraEnv = meta.extraEnv;
          }
        } catch (err) {
          flash("warn", formatInvokeError(err), 4200);
          return;
        }
      }

      let cmd: string;
      try {
        cmd = buildIsolatedLaunchCommand({
          engine,
          profilePath: profile.path,
          platformOs: platform.os,
          workDir: effectiveWd || null,
          cliArgs: effectiveArgs || null,
          runCli: true,
          scrubConflictingEnv: globalSettings.scrubConflictingEnv,
          extraEnv,
        });
      } catch (err) {
        flash("warn", formatInvokeError(err), 4500);
        return;
      }

      await copyToClipboard(cmd, interpolate(dict.toasts.envCmdCopied, { name }));
    },
    [
      engines,
      profilesByEngine,
      sharedWorkDir,
      getProfileWorkDir,
      getProfileArgs,
      platform.os,
      globalSettings.scrubConflictingEnv,
      copyToClipboard,
      flash,
      dict.toasts.envCmdCopied,
    ]
  );

  return {
    sharedWorkDir,
    setSharedWorkDir,
    launchingKey,
    executeLaunch,
    handleLaunchFromDrawer,
    handlePickSharedWorkDir,
    handlePickProfileWorkDir,
    handleCopyEnvCommand,
  };
}
