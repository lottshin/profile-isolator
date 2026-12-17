import { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ENGINE_ORDER,
  type AppView,
  type EngineId,
  type PlatformInfo,
  type PlatformOs,
  type UpdateInfo,
} from "./types/api";
import { api } from "./lib/api";
import { formatInvokeError } from "./lib/format";
import { detectFallbackPlatform } from "./lib/platform";
import { I18nContext, interpolate, useI18nState } from "./i18n";
import { useTheme } from "./hooks/useTheme";
import { useWindowControls } from "./hooks/useWindowControls";
import { useToast } from "./hooks/useToast";
import { useConfirmDialog } from "./hooks/useConfirmDialog";
import { useKeyboardShortcuts } from "./hooks/useKeyboardShortcuts";
import { useAllProfiles } from "./hooks/useAllProfiles";
import { useBatchTest } from "./hooks/useBatchTest";
import { useInspector } from "./hooks/useInspector";
import { useLaunchActions } from "./hooks/useLaunchActions";
import { useProfileActions } from "./hooks/useProfileActions";
import { useStorageDiagnostics } from "./hooks/useStorageDiagnostics";
import { AppShell } from "./components/layout/AppShell";
import { LaunchpadView } from "./components/launchpad/LaunchpadView";
import { ConfirmDialog } from "./components/ui/ConfirmDialog";
import { Toast } from "./components/ui/Toast";

// Code-split secondary views and on-demand overlays so cold start only loads Launchpad
const ProfileInspectorDrawer = lazy(() => import("./components/inspector/ProfileInspectorDrawer").then((m) => ({ default: m.ProfileInspectorDrawer })));
const NewProfileModal = lazy(() => import("./components/modals/NewProfileModal").then((m) => ({ default: m.NewProfileModal })));
const SessionsStorageView = lazy(() => import("./components/views/SessionsStorageView").then((m) => ({ default: m.SessionsStorageView })));
const DiagnosticsView = lazy(() => import("./components/views/DiagnosticsView").then((m) => ({ default: m.DiagnosticsView })));
const SettingsView = lazy(() => import("./components/views/SettingsView").then((m) => ({ default: m.SettingsView })));

const ACTIVE_ENGINE_KEY = "pi-active-engine";

function readInitialEngine(): EngineId {
  try {
    const saved = localStorage.getItem(ACTIVE_ENGINE_KEY);
    if (saved && (ENGINE_ORDER as readonly string[]).includes(saved)) return saved as EngineId;
  } catch { /* ignore */ }
  return "codex";
}

const ViewFallback = () => (
  <div className="view-loading-fallback" role="status" aria-busy="true">
    <span className="spinner" aria-hidden="true" />
  </div>
);

export default function App() {
  const i18nValue = useI18nState();
  const { dict } = i18nValue;
  const { theme, setTheme, toggleTheme } = useTheme();
  const winControls = useWindowControls();
  const { toast, flash, dismiss: dismissToast } = useToast();
  const confirm = useConfirmDialog(flash);

  const [activeView, setActiveView] = useState<AppView>("launchpad");
  const [activeEngine, setActiveEngineState] = useState<EngineId>(readInitialEngine);
  const [searchQuery, setSearchQuery] = useState("");
  const [sharedWorkDir, setSharedWorkDirState] = useState("");
  const [platform, setPlatform] = useState<PlatformInfo>(detectFallbackPlatform);
  const searchInputRef = useRef<HTMLInputElement | null>(null);

  const persistActiveEngine = useCallback((next: EngineId) => {
    setActiveEngineState(next);
    try {
      localStorage.setItem(ACTIVE_ENGINE_KEY, next);
    } catch {
      /* ignore */
    }
  }, []);

  const profiles = useAllProfiles(platform, flash);

  const sys = useStorageDiagnostics({
    activeView,
    platform,
    setPlatform,
    engines: profiles.engines,
    sharedHomeByEngine: profiles.sharedHomeByEngine,
    sharedWorkDir,
    dict,
    flash,
    requestConfirm: confirm.requestConfirm,
    setBusy: profiles.setBusy,
    refreshAll: profiles.refreshAll,
    refreshEngine: profiles.refreshEngine,
    onResetSharedWorkDir: () => setSharedWorkDirState(""),
  });

  const [closeToTrayOverride, setCloseToTrayOverride] = useState<boolean | null>(null);
  useEffect(() => {
    setCloseToTrayOverride(null);
  }, [sys.globalSettings]);

  const effectiveGlobalSettings = useMemo(
    () =>
      closeToTrayOverride === null
        ? sys.globalSettings
        : { ...sys.globalSettings, closeToTray: closeToTrayOverride },
    [sys.globalSettings, closeToTrayOverride]
  );

  const handleSetCloseToTray = useCallback(
    async (enabled: boolean) => {
      try {
        const updated = await api.setCloseToTray(enabled);
        setCloseToTrayOverride(updated.closeToTray ?? enabled);
        flash(
          "ok",
          enabled
            ? dict.settings.closeToTrayEnabledToast
            : dict.settings.closeToTrayDisabledToast
        );
      } catch (err) {
        flash("error", formatInvokeError(err));
      }
    },
    [flash, dict.settings.closeToTrayEnabledToast, dict.settings.closeToTrayDisabledToast]
  );

  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateCheckStatus, setUpdateCheckStatus] = useState<"idle" | "up-to-date" | "error">(
    "idle"
  );
  const [updateCheckError, setUpdateCheckError] = useState<string | null>(null);
  const checkingUpdateRef = useRef(false);

  useEffect(() => {
    let cancelled = false;
    const timer = window.setTimeout(() => {
      void api
        .checkUpdate()
        .then((info) => {
          if (!cancelled) setUpdateInfo(info);
        })
        .catch(() => {
          /* Silent background check: ignore offline/rate-limit errors */
        });
    }, 3000);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, []);

  const handleCheckUpdate = useCallback(async () => {
    if (checkingUpdateRef.current) return;
    checkingUpdateRef.current = true;
    setCheckingUpdate(true);
    setUpdateCheckError(null);
    try {
      const info = await api.checkUpdate();
      setUpdateInfo(info);
      setUpdateCheckStatus(info.hasUpdate ? "idle" : "up-to-date");
    } catch (err) {
      setUpdateCheckStatus("error");
      setUpdateCheckError(formatInvokeError(err));
    } finally {
      checkingUpdateRef.current = false;
      setCheckingUpdate(false);
    }
  }, []);

  const activeProfileNames = useMemo(
    () => (profiles.profilesByEngine[activeEngine] ?? []).map((p) => p.name),
    [profiles.profilesByEngine, activeEngine]
  );
  const batchTest = useBatchTest(activeEngine, activeProfileNames);

  const inspector = useInspector({
    engines: profiles.engines,
    profilesByEngine: profiles.profilesByEngine,
    dict,
    flash,
    requestConfirm: confirm.requestConfirm,
    getProfileWorkDir: profiles.getProfileWorkDir,
    setProfileWorkDir: profiles.setProfileWorkDir,
    getProfileArgs: profiles.getProfileArgs,
    setProfileArgs: profiles.setProfileArgs,
    recordRecentWorkDir: profiles.recordRecentWorkDir,
    refreshEngine: profiles.refreshEngine,
    renameProfile: profiles.renameProfile,
    onInvalidateBatchResult: batchTest.removeEntry,
  });

  const actions = useProfileActions({
    activeEngine,
    platform,
    profilesByEngine: profiles.profilesByEngine,
    dict,
    flash,
    requestConfirm: confirm.requestConfirm,
    setBusy: profiles.setBusy,
    refreshEngine: profiles.refreshEngine,
    copyProfile: profiles.copyProfile,
    deleteProfile: profiles.deleteProfile,
    guardDrawerDiscard: inspector.guardDrawerDiscard,
    openCreatedProfile: inspector.openCreatedProfile,
    clearInspectedIfTarget: inspector.clearIfTarget,
    onInvalidateBatchResult: batchTest.removeEntry,
    onActivateCreatedEngine: (eng) => {
      persistActiveEngine(eng);
      setActiveView("launchpad");
    },
  });

  const launch = useLaunchActions({
    engines: profiles.engines,
    profilesByEngine: profiles.profilesByEngine,
    platform,
    terminals: sys.terminals,
    globalSettings: sys.globalSettings,
    sharedWorkDir,
    onSharedWorkDirStateChange: setSharedWorkDirState,
    dict,
    flash,
    getProfileWorkDir: profiles.getProfileWorkDir,
    setProfileWorkDir: profiles.setProfileWorkDir,
    getProfileArgs: profiles.getProfileArgs,
    recordRecentWorkDir: profiles.recordRecentWorkDir,
    refreshEngine: profiles.refreshEngine,
    inspectedTarget: inspector.inspectedTarget,
    drawerHasDirty: inspector.drawerHasDirty,
    drawerWorkDir: inspector.drawerWorkDir,
    drawerArgs: inspector.drawerArgs,
    drawerTerminalOverride: inspector.drawerTerminalOverride,
    handleSaveDrawer: inspector.handleSaveDrawer,
    setDrawerLaunchNotice: inspector.setDrawerLaunchNotice,
    syncDrawerWorkDirIfInspected: inspector.syncDrawerWorkDirIfInspected,
    copyToClipboard: actions.copyToClipboard,
  });

  const handleSelectEngine = useCallback(
    (next: EngineId) => {
      if (next === activeEngine && activeView === "launchpad") return;
      inspector.guardDrawerDiscard(() => {
        if (inspector.inspectedTarget && inspector.inspectedTarget.engineKey !== next) {
          inspector.closeDrawerImmediately();
        }
        persistActiveEngine(next);
        if (activeView !== "launchpad") setActiveView("launchpad");
      });
    },
    [activeEngine, activeView, inspector, persistActiveEngine]
  );

  const handleSelectView = useCallback(
    (next: AppView) => {
      if (next === activeView) return;
      inspector.guardDrawerDiscard(() => {
        if (inspector.inspectedTarget) inspector.closeDrawerImmediately();
        setActiveView(next);
      });
    },
    [activeView, inspector]
  );

  useKeyboardShortcuts(
    useMemo(
      () => ({
        disabled: confirm.isConfirmOpen || actions.newModalOpen,
        onSwitchEngineIndex: (idx: number) => {
          const eng = profiles.engines[idx]?.key ?? ENGINE_ORDER[idx];
          if (eng) handleSelectEngine(eng as EngineId);
        },
        onSearch: () => {
          if (activeView !== "launchpad") handleSelectView("launchpad");
          window.setTimeout(() => {
            searchInputRef.current?.focus();
            searchInputRef.current?.select();
          }, 20);
        },
        onNewProfile: () => actions.openNewProfileModal(activeEngine, false),
        onOpenSettings: () => handleSelectView("settings"),
        onSave: inspector.inspectedTarget ? () => void inspector.handleSaveDrawer() : undefined,
        onLaunch: inspector.inspectedTarget ? () => void launch.handleLaunchFromDrawer(true) : undefined,
        onEscape: inspector.inspectedTarget ? inspector.requestCloseDrawer : undefined,
      }),
      [confirm.isConfirmOpen, actions, profiles.engines, handleSelectEngine, activeView, handleSelectView, activeEngine, inspector, launch]
    )
  );

  const [drawerMounted, setDrawerMounted] = useState(false);
  const [modalMounted, setModalMounted] = useState(false);
  useEffect(() => {
    if (inspector.drawerFields.open) setDrawerMounted(true);
  }, [inspector.drawerFields.open]);
  useEffect(() => {
    if (actions.modalProps.open) setModalMounted(true);
  }, [actions.modalProps.open]);

  const versionBadge = useMemo(() => {
    const raw = sys.aboutInfo?.version?.trim() ?? "";
    const m = raw.match(/^v?(\d+)\.(\d+)/);
    return m ? `v${m[1]}.${m[2]}` : dict.appVersionBadge;
  }, [sys.aboutInfo?.version, dict.appVersionBadge]);

  const handleSwitchMockOsWithUpdate = useCallback(
    (os: PlatformOs) => {
      void Promise.resolve(sys.handleSwitchMockOs(os)).then(() => {
        void api
          .checkUpdate()
          .then((info) => setUpdateInfo(info))
          .catch(() => {
            /* ignore */
          });
      });
    },
    [sys]
  );

  const target = inspector.inspectedTarget;
  const inspectedKey = target ? `${target.engineKey}:${target.name}` : "";

  return (
    <I18nContext.Provider value={i18nValue}>
      <AppShell
        platform={platform}
        activeView={activeView}
        viewTitle={dict.nav[activeView]}
        onSelectView={handleSelectView}
        totalProfiles={profiles.totalCount}
        theme={theme}
        onToggleTheme={toggleTheme}
        maximized={winControls.maximized}
        onMinimize={winControls.minimize}
        onToggleMaximize={winControls.toggleMaximize}
        onCloseWindow={winControls.close}
        isMockMode={api.isMockMode()}
        onSwitchMockOs={api.isMockMode() ? handleSwitchMockOsWithUpdate : undefined}
        hasUpdate={Boolean(updateInfo?.hasUpdate)}
        versionBadge={versionBadge}
        drawerOpen={inspector.drawerFields.open}
        overlay={
          <>
            {drawerMounted && (
              <Suspense fallback={null}>
                <ProfileInspectorDrawer
                  {...inspector.drawerFields}
                  platform={platform}
                  sharedHome={target ? profiles.sharedHomeByEngine[target.engineKey] ?? "" : ""}
                  sharedLaunchpadDir={launch.sharedWorkDir}
                  recentWorkDirs={profiles.recentWorkDirs}
                  terminals={sys.terminals}
                  globalTerminalLabel={sys.globalTerminalLabel}
                  launchBusy={Boolean(inspectedKey && launch.launchingKey === inspectedKey)}
                  busy={profiles.busy}
                  batchTestResult={inspectedKey ? batchTest.results[inspectedKey]?.result ?? null : null}
                  onOpenFolder={() => inspector.inspectedProfile && void actions.openPathSafe(inspector.inspectedProfile.path)}
                  onDuplicate={() => target && void actions.handleDuplicateProfile(target.engineKey, target.name)}
                  onDelete={() => target && actions.handleDeleteProfile(target.engineKey, target.name)}
                  onLaunchCli={() => void launch.handleLaunchFromDrawer(true)}
                  onOpenTerminalOnly={() => void launch.handleLaunchFromDrawer(false)}
                  onCopyEnvCommand={() =>
                    target &&
                    void launch.handleCopyEnvCommand(target.engineKey, target.name, {
                      workDir: launch.sharedWorkDir.trim() || inspector.drawerWorkDir.trim(),
                      cliArgs: inspector.drawerArgs,
                      extraEnv: inspector.drawerFields.filesLoading
                        ? undefined
                        : inspector.normalizedExtraEnv,
                      metaError: inspector.drawerFields.metaError,
                    })
                  }
                  onCopyText={(val) => void actions.copyToClipboard(val)}
                  onFlash={flash}
                  requestConfirm={confirm.requestConfirm}
                />
              </Suspense>
            )}
            {modalMounted && (
              <Suspense fallback={null}>
                <NewProfileModal {...actions.modalProps} engines={profiles.engines} platform={platform} busy={profiles.busy} />
              </Suspense>
            )}
            <ConfirmDialog {...confirm.dialogProps} />
            <Toast toast={toast} onDismiss={dismissToast} />
          </>
        }
      >
        {activeView === "launchpad" && (
          <LaunchpadView
            engines={profiles.engines}
            profilesByEngine={profiles.profilesByEngine}
            rootsByEngine={profiles.rootsByEngine}
            cliStatuses={sys.cliStatuses}
            platform={platform}
            activeEngine={activeEngine}
            onSelectEngine={handleSelectEngine}
            searchQuery={searchQuery}
            onSearchChange={setSearchQuery}
            searchInputRef={searchInputRef}
            sharedWorkDir={launch.sharedWorkDir}
            onSharedWorkDirChange={launch.setSharedWorkDir}
            onPickSharedWorkDir={() => void launch.handlePickSharedWorkDir()}
            recentWorkDirs={profiles.recentWorkDirs}
            getProfileWorkDir={profiles.getProfileWorkDir}
            onPickProfileWorkDir={(eng, name) => void launch.handlePickProfileWorkDir(eng, name)}
            terminals={sys.terminals}
            activeTerminalId={sys.globalSettings.terminal || "auto"}
            onSelectTerminal={(id) => void sys.handleSaveTerminal(id, sys.globalSettings.customTerminalCmd)}
            onOpenSettings={() => handleSelectView("settings")}
            onOpenDiagnosticsForEngine={(engKey) => {
              sys.setDoctorEngineKey(engKey);
              handleSelectView("diagnostics");
            }}
            inspectedTarget={inspector.inspectedTarget}
            launchingKey={launch.launchingKey}
            onOpenNewProfile={actions.openNewProfileModal}
            onOpenInspector={inspector.openInspector}
            onLaunchProfile={(eng, name, run) => void launch.executeLaunch(eng, name, run)}
            onCopyEnvCommand={(eng, name) => void launch.handleCopyEnvCommand(eng, name)}
            onDuplicateProfile={(eng, name) => void actions.handleDuplicateProfile(eng, name)}
            onShareSessions={sys.handleShareSessionsOne}
            onDeleteProfile={actions.handleDeleteProfile}
            onReorderProfiles={(eng, next) => void profiles.reorderProfiles(eng, next)}
            onOpenPath={(p) => void actions.openPathSafe(p)}
            onCopyUrl={(url) => void actions.copyToClipboard(url, interpolate(dict.toasts.urlCopied, { url }))}
            batchResults={batchTest.results}
            batchRunning={batchTest.running}
            batchCompleted={batchTest.completed}
            batchTotal={batchTest.total}
            onStartBatchTest={batchTest.startBatch}
            onCancelBatchTest={batchTest.cancelBatch}
            onClearBatchTest={batchTest.clearBatch}
          />
        )}

        {activeView === "storage" && (
          <Suspense fallback={<ViewFallback />}>
            <SessionsStorageView {...sys.storageViewProps} onOpenPath={(p) => void actions.openPathSafe(p)} />
          </Suspense>
        )}

        {activeView === "diagnostics" && (
          <Suspense fallback={<ViewFallback />}>
            <DiagnosticsView
              {...sys.diagnosticsViewProps}
              onCopyText={(val) => void actions.copyToClipboard(val)}
              onOpenSettings={() => handleSelectView("settings")}
            />
          </Suspense>
        )}

        {activeView === "settings" && (
          <Suspense fallback={<ViewFallback />}>
            <SettingsView
              theme={theme}
              onThemeChange={setTheme}
              terminals={sys.terminals}
              globalSettings={effectiveGlobalSettings}
              onSaveTerminal={sys.handleSaveTerminal}
              onToggleScrubEnv={sys.handleSetScrubEnv}
              onToggleCloseToTray={handleSetCloseToTray}
              aboutInfo={sys.aboutInfo}
              platform={platform}
              onOpenExternal={(url) => void api.openExternalUrl(url)}
              onCopyText={(val, customToast) => void actions.copyToClipboard(val, customToast)}
              onFlash={flash}
              onProfilesImported={() => {
                batchTest.clearBatch();
                return profiles.refreshAll();
              }}
              updateInfo={updateInfo}
              checkingUpdate={checkingUpdate}
              updateCheckStatus={updateCheckStatus}
              updateCheckError={updateCheckError}
              onCheckUpdate={handleCheckUpdate}
            />
          </Suspense>
        )}
      </AppShell>
    </I18nContext.Provider>
  );
}
