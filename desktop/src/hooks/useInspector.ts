import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type {
  ConfirmOptions,
  EngineInfo,
  FileValidation,
  InspectorFocusField,
  InspectorMode,
  ProfileSummary,
  ProfileTarget,
  SessionPolicy,
  ToastMessage,
} from "../types/api";
import type { Dictionary } from "../i18n/en";
import { interpolate } from "../i18n";
import { api } from "../lib/api";
import {
  checkMaskedSaveGuard,
  fileCanContainSecrets,
  maskSecretTextLocal,
  validateFileLocal,
} from "../lib/parsers";
import { formatInvokeError } from "../lib/format";

interface UseInspectorParams {
  engines: EngineInfo[];
  profilesByEngine: Record<string, ProfileSummary[]>;
  dict: Dictionary;
  flash: (kind: ToastMessage["kind"], text: string, ms?: number) => void;
  requestConfirm: (options: ConfirmOptions, onConfirm: () => Promise<void>) => void;
  getProfileWorkDir: (engineKey: string, name: string, fallbackCwd?: string | null) => string;
  setProfileWorkDir: (engineKey: string, name: string, dir: string) => void;
  getProfileArgs: (engineKey: string, name: string) => string;
  setProfileArgs: (engineKey: string, name: string, args: string) => void;
  recordRecentWorkDir: (dir: string) => void;
  refreshEngine: (engineKey: string) => Promise<void>;
  renameProfile: (engineKey: string, oldName: string, newName: string) => Promise<string>;
}

export function useInspector({
  engines,
  profilesByEngine,
  dict,
  flash,
  requestConfirm,
  getProfileWorkDir,
  setProfileWorkDir,
  getProfileArgs,
  setProfileArgs,
  recordRecentWorkDir,
  refreshEngine,
  renameProfile,
}: UseInspectorParams) {
  const [inspectedTarget, setInspectedTarget] = useState<ProfileTarget | null>(null);
  const [inspectorMode, setInspectorMode] = useState<InspectorMode>("visual");
  const [rawFile, setRawFile] = useState<"config" | "auth">("config");
  const [focusRenameSignal, setFocusRenameSignal] = useState(0);
  const [focusCredentialsSignal, setFocusCredentialsSignal] = useState(0);

  const [configSaved, setConfigSaved] = useState("");
  const [configDraft, setConfigDraft] = useState("");
  const [configMasked, setConfigMasked] = useState("");
  const [configValidation, setConfigValidation] = useState<FileValidation | null>(null);

  const [authSaved, setAuthSaved] = useState("");
  const [authDraft, setAuthDraft] = useState("");
  const [authMasked, setAuthMasked] = useState("");
  const [authValidation, setAuthValidation] = useState<FileValidation | null>(null);

  const [maskSecrets, setMaskSecrets] = useState(true);
  const [drawerWorkDir, setDrawerWorkDir] = useState("");
  const [drawerWorkDirSaved, setDrawerWorkDirSaved] = useState("");
  const [drawerWorkDirValid, setDrawerWorkDirValid] = useState(true);
  const [drawerArgs, setDrawerArgs] = useState("");
  const [drawerArgsSaved, setDrawerArgsSaved] = useState("");
  const [drawerTerminalOverride, setDrawerTerminalOverride] = useState("");
  const [drawerSaving, setDrawerSaving] = useState(false);
  const [filesLoading, setFilesLoading] = useState(false);
  const [sessionPolicyBusy, setSessionPolicyBusy] = useState(false);
  const [drawerLaunchNotice, setDrawerLaunchNotice] = useState<{
    kind: "warn" | "error";
    text: string;
  } | null>(null);

  const fileLoadSeqRef = useRef(0);
  const profilesRef = useRef(profilesByEngine);
  profilesRef.current = profilesByEngine;

  const inspectedEngine = useMemo(
    () =>
      inspectedTarget
        ? engines.find((e) => e.key === inspectedTarget.engineKey) ?? null
        : null,
    [engines, inspectedTarget]
  );

  const inspectedProfile = useMemo(() => {
    if (!inspectedTarget) return null;
    const list = profilesByEngine[inspectedTarget.engineKey] ?? [];
    return list.find((p) => p.name === inspectedTarget.name) ?? null;
  }, [profilesByEngine, inspectedTarget]);

  const existingNamesInEngine = useMemo(() => {
    if (!inspectedTarget) return [];
    return (profilesByEngine[inspectedTarget.engineKey] ?? []).map((p) => p.name);
  }, [profilesByEngine, inspectedTarget]);

  const configDirty = configDraft !== configSaved;
  const authDirty = authDraft !== authSaved;
  const workDirDirty = drawerWorkDir.trim() !== drawerWorkDirSaved.trim();
  const cliArgsDirty = drawerArgs.trim() !== drawerArgsSaved.trim();
  const drawerHasDirty =
    Boolean(inspectedTarget) && (configDirty || authDirty || workDirDirty || cliArgsDirty);

  const loadInspectedFiles = useCallback(
    async (target: ProfileTarget | null) => {
      const seq = ++fileLoadSeqRef.current;
      setConfigSaved("");
      setConfigDraft("");
      setConfigMasked("");
      setAuthSaved("");
      setAuthDraft("");
      setAuthMasked("");
      setConfigValidation(null);
      setAuthValidation(null);

      if (!target) {
        setFilesLoading(false);
        setDrawerWorkDir("");
        setDrawerWorkDirSaved("");
        setDrawerWorkDirValid(true);
        setDrawerArgs("");
        setDrawerArgsSaved("");
        setDrawerTerminalOverride("");
        setDrawerLaunchNotice(null);
        return;
      }

      const summary = (profilesRef.current[target.engineKey] ?? []).find(
        (p) => p.name === target.name
      );
      const wd = getProfileWorkDir(target.engineKey, target.name, summary?.projectViewCwd);
      const args = getProfileArgs(target.engineKey, target.name);
      setDrawerWorkDir(wd);
      setDrawerWorkDirSaved(wd);
      setDrawerWorkDirValid(true);
      setDrawerArgs(args);
      setDrawerArgsSaved(args);
      setDrawerTerminalOverride("");
      setDrawerLaunchNotice(null);
      setFilesLoading(true);

      try {
        const [cfg, auth] = await Promise.all([
          api.readFile(target.engineKey, target.name, "config"),
          api.readFile(target.engineKey, target.name, "auth"),
        ]);
        if (seq !== fileLoadSeqRef.current) return;
        setConfigSaved(cfg);
        setConfigDraft(cfg);
        setAuthSaved(auth);
        setAuthDraft(auth);
        setConfigValidation(validateFileLocal(target.engineKey, "config", cfg));
        setAuthValidation(validateFileLocal(target.engineKey, "auth", auth));
        const cfgHasSecrets = fileCanContainSecrets(target.engineKey, "config");
        setConfigMasked(cfgHasSecrets ? maskSecretTextLocal(target.engineKey, cfg) : cfg);
        setAuthMasked(maskSecretTextLocal(target.engineKey, auth));
        setFilesLoading(false);

        const [maskedCfg, maskedAuth] = await Promise.all([
          cfgHasSecrets ? api.maskSecret(target.engineKey, cfg) : Promise.resolve(cfg),
          api.maskSecret(target.engineKey, auth),
        ]);
        if (seq !== fileLoadSeqRef.current) return;
        setConfigMasked(maskedCfg);
        setAuthMasked(maskedAuth);
      } catch (err) {
        if (seq === fileLoadSeqRef.current) {
          setFilesLoading(false);
          flash("error", formatInvokeError(err));
        }
      }
    },
    [getProfileWorkDir, getProfileArgs, flash]
  );

  const inspectedIdentity = inspectedTarget
    ? `${inspectedTarget.engineKey}:${inspectedTarget.name}`
    : "";

  useEffect(() => {
    void loadInspectedFiles(inspectedTarget);
    // Only reload when inspected profile identity changes
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [inspectedIdentity]);

  // Live validation & secret masking for configDraft
  useEffect(() => {
    if (!inspectedTarget || filesLoading) return;
    const engKey = inspectedTarget.engineKey;
    const cfgHasSecrets = fileCanContainSecrets(engKey, "config");
    let active = true;
    setConfigValidation(validateFileLocal(engKey, "config", configDraft));
    if (cfgHasSecrets) {
      setConfigMasked(maskSecretTextLocal(engKey, configDraft));
    }
    const timer = window.setTimeout(() => {
      void api.validateFile(engKey, "config", configDraft).then((res) => {
        if (active) setConfigValidation(res);
      });
      if (cfgHasSecrets) {
        void api.maskSecret(engKey, configDraft).then((m) => {
          if (active) setConfigMasked(m);
        });
      }
    }, 180);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [inspectedTarget, filesLoading, configDraft]);

  // Live validation & secret masking for authDraft
  useEffect(() => {
    if (!inspectedTarget || filesLoading) return;
    const engKey = inspectedTarget.engineKey;
    let active = true;
    setAuthValidation(validateFileLocal(engKey, "auth", authDraft));
    setAuthMasked(maskSecretTextLocal(engKey, authDraft));
    const timer = window.setTimeout(() => {
      void api.validateFile(engKey, "auth", authDraft).then((res) => {
        if (active) setAuthValidation(res);
      });
      void api.maskSecret(engKey, authDraft).then((m) => {
        if (active) setAuthMasked(m);
      });
    }, 180);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [inspectedTarget, filesLoading, authDraft]);

  const reloadSingleFile = useCallback(
    async (which: "config" | "auth") => {
      if (!inspectedTarget) return;
      const { engineKey, name } = inspectedTarget;
      try {
        const text = await api.readFile(engineKey, name, which);
        if (which === "config") {
          const cfgHasSecrets = fileCanContainSecrets(engineKey, "config");
          setConfigSaved(text);
          setConfigDraft(text);
          setConfigValidation(validateFileLocal(engineKey, "config", text));
          setConfigMasked(cfgHasSecrets ? maskSecretTextLocal(engineKey, text) : text);
          if (cfgHasSecrets) {
            setConfigMasked(await api.maskSecret(engineKey, text));
          }
        } else {
          setAuthSaved(text);
          setAuthDraft(text);
          setAuthValidation(validateFileLocal(engineKey, "auth", text));
          setAuthMasked(maskSecretTextLocal(engineKey, text));
          setAuthMasked(await api.maskSecret(engineKey, text));
        }
      } catch (err) {
        flash("error", formatInvokeError(err));
      }
    },
    [inspectedTarget, flash]
  );

  // Unsaved-changes guarded navigation (covers profile switch, CLI tab switch, view switch, Escape, close)
  const guardDrawerDiscard = useCallback(
    (proceed: () => void) => {
      if (!drawerHasDirty) {
        proceed();
        return;
      }
      requestConfirm(
        {
          title: dict.inspector.discardTitle,
          message: dict.inspector.discardMessage,
          confirmLabel: dict.inspector.discardConfirm,
          cancelLabel: dict.inspector.keepEditing,
          danger: true,
        },
        async () => {
          proceed();
        }
      );
    },
    [drawerHasDirty, requestConfirm, dict.inspector]
  );

  const openInspector = useCallback(
    (engineKey: string, name: string, focusField?: InspectorFocusField) => {
      const triggerFocus = () => {
        if (focusField === "rename") setFocusRenameSignal((n) => n + 1);
        if (focusField === "credentials") {
          setInspectorMode("visual");
          setFocusCredentialsSignal((n) => n + 1);
        }
      };

      const sameProfile =
        inspectedTarget?.engineKey === engineKey && inspectedTarget?.name === name;
      if (sameProfile) {
        triggerFocus();
        return;
      }

      guardDrawerDiscard(() => {
        setInspectorMode("visual");
        setRawFile("config");
        setInspectedTarget({ engineKey, name });
        triggerFocus();
      });
    },
    [inspectedTarget, guardDrawerDiscard]
  );

  const openCreatedProfile = useCallback((engineKey: string, name: string) => {
    setInspectorMode("visual");
    setRawFile("config");
    setInspectedTarget({ engineKey, name });
  }, []);

  const requestCloseDrawer = useCallback(() => {
    if (!inspectedTarget) return;
    guardDrawerDiscard(() => {
      setInspectedTarget(null);
    });
  }, [inspectedTarget, guardDrawerDiscard]);

  const closeDrawerImmediately = useCallback(() => {
    setInspectedTarget(null);
  }, []);

  const clearIfTarget = useCallback((engineKey: string, name: string) => {
    setInspectedTarget((cur) =>
      cur?.engineKey === engineKey && cur?.name === name ? null : cur
    );
  }, []);

  const handleSaveDrawer = useCallback(async (): Promise<boolean> => {
    if (!inspectedTarget || !inspectedEngine || drawerSaving) return false;
    const { engineKey, name } = inspectedTarget;

    const blockedMaskedFile = checkMaskedSaveGuard({
      engineKey,
      inspectorMode,
      maskSecrets,
      rawFile,
      configDirty,
      authDirty,
      configDraft,
      configSaved,
      authDraft,
      authSaved,
    });
    if (blockedMaskedFile) {
      const label =
        blockedMaskedFile === "config"
          ? inspectedEngine.primaryLabel
          : inspectedEngine.secondaryLabel;
      flash("warn", interpolate(dict.inspector.saveBlockedMasked, { file: label }));
      return false;
    }

    if (configValidation && !configValidation.valid) {
      flash(
        "warn",
        interpolate(dict.inspector.saveBlockedInvalid, { file: inspectedEngine.primaryLabel })
      );
      return false;
    }
    if (authValidation && !authValidation.valid) {
      flash(
        "warn",
        interpolate(dict.inspector.saveBlockedInvalid, { file: inspectedEngine.secondaryLabel })
      );
      return false;
    }

    const trimmedWd = drawerWorkDir.trim();
    if (trimmedWd) {
      const ok = await api.validateDir(trimmedWd);
      setDrawerWorkDirValid(ok);
      if (!ok) {
        flash("error", dict.inspector.workDirInvalid);
        return false;
      }
    }

    if (!drawerHasDirty) return true;

    try {
      setDrawerSaving(true);
      if (configDirty) {
        await api.saveFile(engineKey, name, "config", configDraft);
        if (engineKey === "codex" && configDraft.includes("model_catalog_json")) {
          const persisted = await api.readFile(engineKey, name, "config");
          setConfigSaved(persisted);
          setConfigDraft(persisted);
        } else {
          setConfigSaved(configDraft);
        }
      }
      if (authDirty) {
        await api.saveFile(engineKey, name, "auth", authDraft);
        setAuthSaved(authDraft);
      }
      if (workDirDirty) {
        setProfileWorkDir(engineKey, name, trimmedWd);
        setDrawerWorkDirSaved(trimmedWd);
        if (trimmedWd) recordRecentWorkDir(trimmedWd);
      }
      if (cliArgsDirty) {
        setProfileArgs(engineKey, name, drawerArgs.trim());
        setDrawerArgsSaved(drawerArgs.trim());
      }
      await refreshEngine(engineKey);
      flash("ok", dict.inspector.saveSuccess);
      return true;
    } catch (err) {
      flash("error", formatInvokeError(err));
      return false;
    } finally {
      setDrawerSaving(false);
    }
  }, [
    inspectedTarget,
    inspectedEngine,
    drawerSaving,
    inspectorMode,
    maskSecrets,
    rawFile,
    configDirty,
    authDirty,
    workDirDirty,
    cliArgsDirty,
    drawerHasDirty,
    configValidation,
    authValidation,
    drawerWorkDir,
    drawerArgs,
    configDraft,
    configSaved,
    authDraft,
    authSaved,
    setProfileWorkDir,
    recordRecentWorkDir,
    setProfileArgs,
    refreshEngine,
    flash,
    dict.inspector,
  ]);

  const handleCommitRename = useCallback(
    async (oldName: string, newName: string) => {
      if (!inspectedTarget) return;
      const engineKey = inspectedTarget.engineKey;
      const renamed = await renameProfile(engineKey, oldName, newName);
      setInspectedTarget({ engineKey, name: renamed });
      flash("ok", interpolate(dict.toasts.renamedProfile, { name: renamed }));
    },
    [inspectedTarget, renameProfile, flash, dict.toasts.renamedProfile]
  );

  const handleBrowseDrawerWorkDir = useCallback(async () => {
    try {
      const picked = await api.pickFolder(dict.inspector.workDirLabel);
      if (picked) {
        setDrawerWorkDir(picked);
        setDrawerWorkDirValid(true);
      }
    } catch (err) {
      flash("error", formatInvokeError(err));
    }
  }, [dict.inspector.workDirLabel, flash]);

  const handleWorkDirBlur = useCallback(async () => {
    if (!drawerWorkDir.trim()) {
      setDrawerWorkDirValid(true);
      return;
    }
    const ok = await api.validateDir(drawerWorkDir.trim());
    setDrawerWorkDirValid(ok);
  }, [drawerWorkDir]);

  const handleSetSessionPolicy = useCallback(
    async (policy: SessionPolicy) => {
      if (!inspectedTarget || !inspectedProfile || sessionPolicyBusy) return;
      const currentMode =
        inspectedProfile.sessionMode ?? (inspectedProfile.sessionsShared ? "shared" : "isolated");
      if (currentMode === policy) return;

      const { engineKey, name } = inspectedTarget;
      const isCodex = engineKey === "codex";
      const modeLabel =
        policy === "project-view"
          ? dict.inspector.policyProjectView
          : policy === "shared"
            ? isCodex
              ? dict.inspector.policySharedCodex
              : dict.inspector.policyShared
            : dict.inspector.policyIsolated;

      try {
        setSessionPolicyBusy(true);
        await api.setSessionPolicy(engineKey, name, policy);
        await refreshEngine(engineKey);
        flash("ok", interpolate(dict.inspector.sessionPolicySaved, { mode: modeLabel }));
      } catch (err) {
        flash("error", formatInvokeError(err));
      } finally {
        setSessionPolicyBusy(false);
      }
    },
    [
      inspectedTarget,
      inspectedProfile,
      sessionPolicyBusy,
      refreshEngine,
      flash,
      dict.inspector,
    ]
  );

  const syncDrawerWorkDirIfInspected = useCallback(
    (engineKey: string, name: string, nextDir: string) => {
      if (inspectedTarget?.engineKey === engineKey && inspectedTarget?.name === name) {
        setDrawerWorkDir(nextDir);
        setDrawerWorkDirSaved(nextDir);
        setDrawerWorkDirValid(true);
      }
    },
    [inspectedTarget]
  );

  const drawerFields = {
    open: Boolean(inspectedTarget && inspectedEngine && inspectedProfile),
    engine: inspectedEngine,
    profile: inspectedProfile,
    existingNames: existingNamesInEngine,
    mode: inspectorMode,
    onModeChange: setInspectorMode,
    rawFile,
    onRawFileChange: setRawFile,
    configDraft,
    configMasked,
    configDirty,
    configValidation,
    onConfigDraftChange: setConfigDraft,
    authDraft,
    authMasked,
    authDirty,
    authValidation,
    onAuthDraftChange: setAuthDraft,
    maskSecrets,
    onToggleMaskSecrets: () => setMaskSecrets((v) => !v),
    workDir: drawerWorkDir,
    workDirDirty,
    workDirValid: drawerWorkDirValid,
    onWorkDirChange: (next: string) => {
      setDrawerWorkDir(next);
      setDrawerWorkDirValid(true);
    },
    onWorkDirBlur: () => void handleWorkDirBlur(),
    onBrowseWorkDir: () => void handleBrowseDrawerWorkDir(),
    cliArgs: drawerArgs,
    cliArgsDirty,
    onCliArgsChange: setDrawerArgs,
    terminalOverride: drawerTerminalOverride,
    onTerminalOverrideChange: setDrawerTerminalOverride,
    focusRenameSignal,
    focusCredentialsSignal,
    saving: drawerSaving,
    filesLoading,
    sessionPolicyBusy,
    launchNotice: drawerLaunchNotice,
    onDismissLaunchNotice: () => setDrawerLaunchNotice(null),
    onCommitRename: handleCommitRename,
    onChangeSessionPolicy: (policy: SessionPolicy) => void handleSetSessionPolicy(policy),
    onReloadAll: () => void loadInspectedFiles(inspectedTarget),
    onReloadSingleFile: (which: "config" | "auth") => void reloadSingleFile(which),
    onSaveAll: () => void handleSaveDrawer(),
    onRequestClose: requestCloseDrawer,
  };

  return {
    inspectedTarget,
    inspectedEngine,
    inspectedProfile,
    drawerWorkDir,
    drawerArgs,
    drawerTerminalOverride,
    drawerHasDirty,
    setDrawerLaunchNotice,
    guardDrawerDiscard,
    openInspector,
    openCreatedProfile,
    requestCloseDrawer,
    closeDrawerImmediately,
    clearIfTarget,
    handleSaveDrawer,
    syncDrawerWorkDirIfInspected,
    drawerFields,
  };
}
