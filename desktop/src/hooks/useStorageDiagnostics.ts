import { useCallback, useEffect, useMemo, useState } from "react";
import type {
  AppAbout,
  AppView,
  CacheReport,
  CliStatus,
  ConfirmOptions,
  EngineInfo,
  GlobalSettings,
  IsolationAudit,
  PlatformInfo,
  PlatformOs,
  TerminalInfo,
  ToastMessage,
} from "../types/api";
import type { Dictionary } from "../i18n/en";
import { interpolate } from "../i18n";
import { api } from "../lib/api";
import { formatBytes, formatInvokeError } from "../lib/format";
import { parentOfProfilesRoot } from "../lib/platform";

interface UseStorageDiagnosticsParams {
  activeView: AppView;
  platform: PlatformInfo;
  setPlatform: (next: PlatformInfo) => void;
  engines: EngineInfo[];
  sharedHomeByEngine: Record<string, string>;
  sharedWorkDir: string;
  dict: Dictionary;
  flash: (kind: ToastMessage["kind"], text: string, ms?: number) => void;
  requestConfirm: (options: ConfirmOptions, onConfirm: () => Promise<void>) => void;
  setBusy: (busy: boolean) => void;
  refreshAll: () => Promise<void>;
  refreshEngine: (engineKey: string) => Promise<void>;
  onResetSharedWorkDir?: () => void;
}

export function useStorageDiagnostics({
  activeView,
  platform,
  setPlatform,
  engines,
  sharedHomeByEngine,
  sharedWorkDir,
  dict,
  flash,
  requestConfirm,
  setBusy,
  refreshAll,
  refreshEngine,
  onResetSharedWorkDir,
}: UseStorageDiagnosticsParams) {
  const [cliStatuses, setCliStatuses] = useState<Record<string, CliStatus>>({});
  const [terminals, setTerminals] = useState<TerminalInfo[]>([
    { id: "auto", label: "Auto", available: true, path: null, isDefault: true },
  ]);
  const [globalSettings, setGlobalSettings] = useState<GlobalSettings>({
    profilesBase: null,
    terminal: "auto",
    customTerminalCmd: null,
    scrubConflictingEnv: true,
  });
  const [aboutInfo, setAboutInfo] = useState<AppAbout | null>(null);

  // Storage view state
  const [storageReports, setStorageReports] = useState<Record<string, CacheReport | null>>({});
  const [storageBusy, setStorageBusy] = useState(false);
  const [sandboxRootInput, setSandboxRootInput] = useState("");
  const [profilesBaseInput, setProfilesBaseInput] = useState("");
  const [leaveLinks, setLeaveLinks] = useState(true);

  // Diagnostics view state
  const [doctorEngineKey, setDoctorEngineKey] = useState("codex");
  const [doctorReport, setDoctorReport] = useState("");
  const [isolationAudit, setIsolationAudit] = useState<IsolationAudit | null>(null);
  const [diagRefreshing, setDiagRefreshing] = useState(false);
  const [refreshingCliKey, setRefreshingCliKey] = useState<string | null>(null);

  const globalTerminalLabel = useMemo(() => {
    const id = globalSettings.terminal || "auto";
    if (id === "auto") {
      const def = terminals.find((t) => t.isDefault && t.id !== "auto");
      return def ? def.label : dict.launchpad.terminalAuto;
    }
    return terminals.find((t) => t.id === id)?.label ?? dict.launchpad.terminalAuto;
  }, [globalSettings.terminal, terminals, dict.launchpad.terminalAuto]);

  const loadSystemMeta = useCallback(async (refreshCli = false) => {
    const [plat, clis, terms, gs, about] = await Promise.all([
      api.platformInfo(),
      api.cliStatus(refreshCli),
      api.listTerminals(),
      api.getGlobalSettings(),
      api.appAbout().catch(() => null),
    ]);
    setPlatform(plat);
    setCliStatuses(clis);
    setTerminals(terms);
    setGlobalSettings(gs);
    if (about) setAboutInfo(about);
  }, []);

  useEffect(() => {
    void loadSystemMeta(false);
  }, [loadSystemMeta]);

  const loadStorageReports = useCallback(async () => {
    if (engines.length === 0) return;
    try {
      setStorageBusy(true);
      const [reports, base] = await Promise.all([
        Promise.all(
          engines.map(async (eng) => ({
            key: eng.key,
            report: await api.cacheReport(eng.key),
          }))
        ),
        api.getProfilesBase().catch(() => null),
      ]);
      const map: Record<string, CacheReport | null> = {};
      for (const item of reports) {
        map[item.key] = item.report;
      }
      setStorageReports(map);
      const codexRep = map.codex;
      setSandboxRootInput(codexRep?.sandboxCacheRoot || "");
      const anyRoot = reports.find((item) => item.report?.profilesRoot)?.report?.profilesRoot;
      const fallbackBase = anyRoot ? parentOfProfilesRoot(anyRoot) : "";
      setProfilesBaseInput(base || fallbackBase);
    } catch (err) {
      flash("error", formatInvokeError(err));
    } finally {
      setStorageBusy(false);
    }
  }, [engines, flash]);

  const loadDiagnostics = useCallback(
    async (engineKey: string, refreshCli = false) => {
      try {
        setDiagRefreshing(true);
        const [clis, terms, report, audit] = await Promise.all([
          api.cliStatus(refreshCli),
          api.listTerminals(),
          api.doctor(engineKey, null),
          api.isolationAudit(null, sharedWorkDir.trim() || null).catch(() => null),
        ]);
        setCliStatuses(clis);
        setTerminals(terms);
        setDoctorReport(report);
        setIsolationAudit(audit);
      } catch (err) {
        flash("error", formatInvokeError(err));
      } finally {
        setDiagRefreshing(false);
      }
    },
    [sharedWorkDir, flash]
  );

  const refreshSingleCli = useCallback(
    async (engineKey: string) => {
      try {
        setRefreshingCliKey(engineKey);
        const [clis, report] = await Promise.all([
          api.cliStatus(true),
          engineKey === doctorEngineKey ? api.doctor(engineKey, null) : Promise.resolve(null),
        ]);
        setCliStatuses(clis);
        if (report !== null) setDoctorReport(report);
      } catch (err) {
        flash("error", formatInvokeError(err));
      } finally {
        setRefreshingCliKey((cur) => (cur === engineKey ? null : cur));
      }
    },
    [doctorEngineKey, flash]
  );

  useEffect(() => {
    if (activeView === "storage") {
      void loadStorageReports();
    } else if (activeView === "diagnostics") {
      void loadDiagnostics(doctorEngineKey, false);
    }
  }, [activeView, doctorEngineKey, loadStorageReports, loadDiagnostics]);

  const handleSaveTerminal = useCallback(
    async (terminal: string, customCmd: string | null) => {
      try {
        const updated = await api.setTerminalPreference(terminal, customCmd);
        setGlobalSettings(updated);
        flash("ok", dict.settings.terminalSavedToast);
      } catch (err) {
        flash("error", formatInvokeError(err));
      }
    },
    [flash, dict.settings.terminalSavedToast]
  );

  const handleSetScrubEnv = useCallback(
    async (enabled: boolean) => {
      try {
        const updated = await api.setScrubEnv(enabled);
        setGlobalSettings(updated);
        flash(
          "ok",
          enabled ? dict.settings.scrubEnabledToast : dict.settings.scrubDisabledToast
        );
      } catch (err) {
        flash("error", formatInvokeError(err));
      }
    },
    [flash, dict.settings.scrubEnabledToast, dict.settings.scrubDisabledToast]
  );

  const handleSwitchMockOs = useCallback(
    async (nextOs: PlatformOs) => {
      const nextPlat = await api.setMockOs(nextOs);
      setPlatform(nextPlat);
      onResetSharedWorkDir?.();
      await loadSystemMeta(false);
      await refreshAll();
      if (activeView === "storage") await loadStorageReports();
      if (activeView === "diagnostics") await loadDiagnostics(doctorEngineKey, false);
      flash("info", interpolate(dict.toasts.osSwitched, { os: nextPlat.osLabel }));
    },
    [
      onResetSharedWorkDir,
      loadSystemMeta,
      refreshAll,
      activeView,
      loadStorageReports,
      loadDiagnostics,
      doctorEngineKey,
      flash,
      dict.toasts.osSwitched,
    ]
  );

  const handleShareSessionsOne = useCallback(
    (engineKey: string, name: string) => {
      const eng = engines.find((e) => e.key === engineKey);
      const target = sharedHomeByEngine[engineKey] ?? "";
      requestConfirm(
        {
          title: interpolate(dict.storage.confirmShareOneTitle, { name }),
          message: interpolate(dict.storage.confirmShareOneMsg, {
            engine: eng?.label ?? engineKey,
            target,
          }),
        },
        async () => {
          setBusy(true);
          try {
            await api.shareSessions(engineKey, name);
            await refreshEngine(engineKey);
            if (activeView === "storage") await loadStorageReports();
            flash("ok", dict.storage.sharedSuccess);
          } finally {
            setBusy(false);
          }
        }
      );
    },
    [
      engines,
      sharedHomeByEngine,
      requestConfirm,
      setBusy,
      refreshEngine,
      activeView,
      loadStorageReports,
      flash,
      dict.storage,
    ]
  );

  const handleShareSessionsAll = useCallback(
    (engineKey: string) => {
      const eng = engines.find((e) => e.key === engineKey);
      const target = sharedHomeByEngine[engineKey] ?? "";
      requestConfirm(
        {
          title: interpolate(dict.storage.confirmShareAllTitle, {
            engine: eng?.label ?? engineKey,
          }),
          message: interpolate(dict.storage.confirmShareAllMsg, {
            engine: eng?.label ?? engineKey,
            target,
          }),
        },
        async () => {
          setStorageBusy(true);
          try {
            await api.shareAll(engineKey);
            await refreshEngine(engineKey);
            await loadStorageReports();
            flash("ok", dict.storage.sharedSuccess);
          } finally {
            setStorageBusy(false);
          }
        }
      );
    },
    [
      engines,
      sharedHomeByEngine,
      requestConfirm,
      refreshEngine,
      loadStorageReports,
      flash,
      dict.storage,
    ]
  );

  const handleCleanOneCache = useCallback(
    (engineKey: string, profileName: string) => {
      requestConfirm(
        {
          title: interpolate(dict.storage.confirmCleanOneTitle, { name: profileName }),
          message: dict.storage.confirmCleanOneMsg,
          confirmLabel: dict.storage.cleanBtn,
        },
        async () => {
          setStorageBusy(true);
          try {
            const res = await api.cleanProfileCache(engineKey, profileName, true);
            flash(
              "ok",
              interpolate(dict.storage.freedToast, {
                size: formatBytes(Number(res.freedBytes || 0)),
              })
            );
            await loadStorageReports();
          } finally {
            setStorageBusy(false);
          }
        }
      );
    },
    [requestConfirm, loadStorageReports, flash, dict.storage]
  );

  const handleCleanAllCaches = useCallback(
    (engineKey: string) => {
      const eng = engines.find((e) => e.key === engineKey);
      requestConfirm(
        {
          title: interpolate(dict.storage.confirmCleanAllTitle, {
            engine: eng?.label ?? engineKey,
          }),
          message: interpolate(dict.storage.confirmCleanAllMsg, {
            engine: eng?.label ?? engineKey,
          }),
          confirmLabel: dict.storage.cleanAllBtn,
          danger: true,
        },
        async () => {
          setStorageBusy(true);
          try {
            const res = await api.cleanAllCaches(engineKey, true);
            flash(
              "ok",
              interpolate(dict.storage.freedToast, {
                size: formatBytes(Number(res.totalFreedBytes || 0)),
              })
            );
            await loadStorageReports();
          } finally {
            setStorageBusy(false);
          }
        }
      );
    },
    [engines, requestConfirm, loadStorageReports, flash, dict.storage]
  );

  const handleApplySandboxRoot = useCallback(async () => {
    try {
      setStorageBusy(true);
      const val = sandboxRootInput.trim() || null;
      await api.setSandboxCacheRoot("codex", val, true);
      await loadStorageReports();
      flash(
        "ok",
        val
          ? interpolate(dict.storage.sandboxSavedToast, { path: val })
          : dict.storage.sandboxClearedToast
      );
    } catch (err) {
      flash("error", formatInvokeError(err));
    } finally {
      setStorageBusy(false);
    }
  }, [sandboxRootInput, loadStorageReports, flash, dict.storage]);

  const handleApplyProfilesBase = useCallback(() => {
    const dest = profilesBaseInput.trim();
    if (!dest) {
      flash("warn", dict.storage.enterDestError);
      return;
    }
    requestConfirm(
      {
        title: dict.storage.confirmMigrateTitle,
        message: interpolate(dict.storage.confirmMigrateMsg, { dest }),
        detail: engines
          .map((e) => `${dest}${platform.pathSep}${e.profilesDirName}`)
          .join("\n"),
        confirmLabel: dict.storage.migrateBtn,
      },
      async () => {
        setStorageBusy(true);
        try {
          const res = await api.setProfilesBase(dest, leaveLinks);
          const resolved = String(res.profilesBase || dest);
          await refreshAll();
          await loadStorageReports();
          if (res.ok === false) {
            const engineItems = Array.isArray(res.engines)
              ? (res.engines as Array<{ engine?: string; ok?: boolean; error?: string }>)
              : [];
            const errors = engineItems
              .filter((e) => e && e.ok === false)
              .map((e) => `${e.engine ?? "engine"}: ${e.error ?? "failed"}`)
              .join("; ");
            throw new Error(
              interpolate(dict.storage.migratePartialError, {
                errors: errors || dict.common.invalid,
              })
            );
          }
          flash("ok", interpolate(dict.storage.migratedToast, { path: resolved }));
        } finally {
          setStorageBusy(false);
        }
      }
    );
  }, [
    engines,
    profilesBaseInput,
    platform.pathSep,
    leaveLinks,
    requestConfirm,
    refreshAll,
    loadStorageReports,
    flash,
    dict.storage,
    dict.common.invalid,
  ]);

  const handlePickSandboxRoot = useCallback(async () => {
    const p = await api.pickFolder(dict.storage.sandboxTitle);
    if (p) setSandboxRootInput(p);
  }, [dict.storage.sandboxTitle]);

  const handlePickProfilesBase = useCallback(async () => {
    const p = await api.pickFolder(dict.storage.migrateTitle);
    if (p) setProfilesBaseInput(p);
  }, [dict.storage.migrateTitle]);

  const storageViewProps = {
    engines,
    platform,
    reportsByEngine: storageReports,
    busy: storageBusy,
    sandboxRootInput,
    onSandboxRootInputChange: setSandboxRootInput,
    onPickSandboxRoot: () => void handlePickSandboxRoot(),
    onApplySandboxRoot: () => void handleApplySandboxRoot(),
    profilesBaseInput,
    onProfilesBaseInputChange: setProfilesBaseInput,
    leaveLinks,
    onLeaveLinksChange: setLeaveLinks,
    onPickProfilesBase: () => void handlePickProfilesBase(),
    onApplyProfilesBase: handleApplyProfilesBase,
    onRefresh: () => void loadStorageReports(),
    onShareAll: handleShareSessionsAll,
    onCleanOne: handleCleanOneCache,
    onCleanAll: handleCleanAllCaches,
  };

  const diagnosticsViewProps = {
    engines,
    cliStatuses,
    terminals,
    isolationAudit,
    doctorEngineKey,
    onDoctorEngineChange: setDoctorEngineKey,
    doctorReport,
    refreshing: diagRefreshing,
    refreshingCliKey,
    onRefreshAll: () => void loadDiagnostics(doctorEngineKey, true),
    onRefreshCli: (eng: string) => void refreshSingleCli(eng),
  };

  return {
    cliStatuses,
    terminals,
    globalSettings,
    aboutInfo,
    globalTerminalLabel,
    handleSaveTerminal,
    handleSetScrubEnv,
    handleSwitchMockOs,
    handleShareSessionsOne,
    setDoctorEngineKey,
    storageViewProps,
    diagnosticsViewProps,
  };
}
