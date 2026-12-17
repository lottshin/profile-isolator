import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type {
  ConfirmOptions,
  EngineInfo,
  FileValidation,
  InspectorFocusField,
  InspectorMode,
  ProfileMeta,
  ProfileSummary,
  ProfileTarget,
  SessionPolicy,
  ToastMessage,
} from "../types/api";
import type { Dictionary } from "../i18n/en";
import type { EnvDraftRow } from "../components/inspector/forms/ProfileMetaSection";
import { interpolate } from "../i18n";
import { api } from "../lib/api";
import {
  checkMaskedSaveGuard,
  fileCanContainSecrets,
  maskSecretTextLocal,
  validateFileLocal,
} from "../lib/parsers";
import { formatInvokeError } from "../lib/format";
import {
  MAX_ENV_KEY_LEN,
  MAX_ENV_VAL_LEN,
  MAX_EXTRA_ENV_ENTRIES,
  MAX_NOTE_LENGTH,
  normalizeEnvEntries,
  validateEnvEntries,
  validateProfileNote,
} from "../lib/validation";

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
  onInvalidateBatchResult?: (engineKey: string, name: string) => void;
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
  onInvalidateBatchResult,
}: UseInspectorParams) {
  const [inspectedTarget, setInspectedTarget] = useState<ProfileTarget | null>(null);
  const [inspectorMode, setInspectorMode] = useState<InspectorMode>("visual");
  const [rawFile, setRawFile] = useState<"config" | "auth">("config");
  const [focusRenameSignal, setFocusRenameSignal] = useState(0);
  const [focusCredentialsSignal, setFocusCredentialsSignal] = useState(0);
  const [assetsReloadNonce, setAssetsReloadNonce] = useState(0);

  const [configSaved, setConfigSaved] = useState("");
  const [configDraft, setConfigDraft] = useState("");
  const [configMasked, setConfigMasked] = useState("");
  const [configValidation, setConfigValidation] = useState<FileValidation | null>(null);

  const [authSaved, setAuthSaved] = useState("");
  const [authDraft, setAuthDraft] = useState("");
  const [authMasked, setAuthMasked] = useState("");
  const [authValidation, setAuthValidation] = useState<FileValidation | null>(null);

  const [maskSecrets, setMaskSecrets] = useState(true);
  const [metaSaved, setMetaSaved] = useState<ProfileMeta>({ note: "", extraEnv: {} });
  const [noteDraft, setNoteDraft] = useState("");
  const [envRowsDraft, setEnvRowsDraft] = useState<EnvDraftRow[]>([]);
  const envRowSeqRef = useRef(0);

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
  const reloadSeqRef = useRef(0);
  const profilesRef = useRef(profilesByEngine);
  profilesRef.current = profilesByEngine;

  useEffect(() => {
    return () => {
      fileLoadSeqRef.current += 1;
      reloadSeqRef.current += 1;
    };
  }, []);

  const makeEnvRows = useCallback(
    (record: Record<string, string>, prevRows?: EnvDraftRow[]): EnvDraftRow[] => {
      const prevIdByKey = new Map<string, string>();
      if (prevRows) {
        for (const row of prevRows) {
          const k = row.key.trim();
          if (k && !prevIdByKey.has(k)) prevIdByKey.set(k, row.id);
        }
      }
      return Object.entries(record).map(([key, value]) => ({
        id: prevIdByKey.get(key) ?? `env-${++envRowSeqRef.current}`,
        key,
        value,
      }));
    },
    []
  );

  const handleAddEnvRow = useCallback(() => {
    setEnvRowsDraft((prev) => [...prev, { id: `env-${++envRowSeqRef.current}`, key: "", value: "" }]);
  }, []);

  const handleUpdateEnvRow = useCallback(
    (id: string, patch: { key?: string; value?: string }) => {
      setEnvRowsDraft((prev) =>
        prev.map((row) => (row.id === id ? { ...row, ...patch } : row))
      );
    },
    []
  );

  const handleRemoveEnvRow = useCallback((id: string) => {
    setEnvRowsDraft((prev) => prev.filter((row) => row.id !== id));
  }, []);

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

  const noteErr = useMemo(() => validateProfileNote(noteDraft), [noteDraft]);
  const envErr = useMemo(() => validateEnvEntries(envRowsDraft), [envRowsDraft]);
  const normalizedExtraEnv = useMemo(() => normalizeEnvEntries(envRowsDraft), [envRowsDraft]);

  const metaError = useMemo(() => {
    if (noteErr === "note_control_chars") {
      return dict.inspector.metaErrNoteControlChars;
    }
    if (noteErr === "note_too_long") {
      return interpolate(dict.inspector.metaErrNoteTooLong, { max: MAX_NOTE_LENGTH });
    }
    if (!envErr) return null;
    switch (envErr.code) {
      case "too_many":
        return interpolate(dict.inspector.metaErrTooMany, { max: MAX_EXTRA_ENV_ENTRIES });
      case "missing_key":
        return interpolate(dict.inspector.metaErrMissingKey, { row: envErr.index + 1 });
      case "key_too_long":
        return interpolate(dict.inspector.metaErrKeyTooLong, {
          key: envErr.key,
          max: MAX_ENV_KEY_LEN,
        });
      case "invalid_key":
        return interpolate(dict.inspector.metaErrInvalidKey, { key: envErr.key });
      case "reserved_key":
        return interpolate(dict.inspector.metaErrReservedKey, { key: envErr.key });
      case "duplicate_key":
        return interpolate(dict.inspector.metaErrDuplicateKey, { key: envErr.key });
      case "value_too_long":
        return interpolate(dict.inspector.metaErrValueTooLong, {
          key: envErr.key,
          max: MAX_ENV_VAL_LEN,
        });
      case "value_newline":
        return interpolate(dict.inspector.metaErrValueNewline, { key: envErr.key });
      default:
        return null;
    }
  }, [noteErr, envErr, dict.inspector]);

  const metaDirty = useMemo(() => {
    if (noteDraft.trim() !== metaSaved.note) return true;
    if (noteErr !== null || envErr !== null) return true;
    const savedKeys = Object.keys(metaSaved.extraEnv);
    const nextKeys = Object.keys(normalizedExtraEnv);
    if (savedKeys.length !== nextKeys.length) return true;
    for (const k of savedKeys) {
      if (
        !Object.hasOwn(normalizedExtraEnv, k) ||
        normalizedExtraEnv[k] !== metaSaved.extraEnv[k]
      ) {
        return true;
      }
    }
    return false;
  }, [noteDraft, metaSaved, noteErr, envErr, normalizedExtraEnv]);

  const configDirty = configDraft !== configSaved;
  const authDirty = authDraft !== authSaved;
  const workDirDirty = drawerWorkDir.trim() !== drawerWorkDirSaved.trim();
  const cliArgsDirty = drawerArgs.trim() !== drawerArgsSaved.trim();
  const drawerHasDirty =
    Boolean(inspectedTarget) &&
    (configDirty || authDirty || metaDirty || workDirDirty || cliArgsDirty);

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
      setMetaSaved({ note: "", extraEnv: {} });
      setNoteDraft("");
      setEnvRowsDraft([]);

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
        const [cfg, auth, meta] = await Promise.all([
          api.readFile(target.engineKey, target.name, "config"),
          api.readFile(target.engineKey, target.name, "auth"),
          api.getProfileMeta(target.engineKey, target.name).catch(() => ({
            note: "",
            extraEnv: {},
          })),
        ]);
        if (seq !== fileLoadSeqRef.current) return;
        setConfigSaved(cfg);
        setConfigDraft(cfg);
        setAuthSaved(auth);
        setAuthDraft(auth);
        const cleanMeta: ProfileMeta = {
          note: (meta?.note ?? "").trim(),
          extraEnv: { ...(meta?.extraEnv ?? {}) },
        };
        setMetaSaved(cleanMeta);
        setNoteDraft(cleanMeta.note);
        setEnvRowsDraft(makeEnvRows(cleanMeta.extraEnv));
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
    [getProfileWorkDir, getProfileArgs, flash, makeEnvRows]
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
      const loadSeq = fileLoadSeqRef.current;
      const rSeq = ++reloadSeqRef.current;
      const isStale = () =>
        fileLoadSeqRef.current !== loadSeq || reloadSeqRef.current !== rSeq;
      try {
        const text = await api.readFile(engineKey, name, which);
        if (isStale()) return;
        if (which === "config") {
          const cfgHasSecrets = fileCanContainSecrets(engineKey, "config");
          setConfigSaved(text);
          setConfigDraft(text);
          setConfigValidation(validateFileLocal(engineKey, "config", text));
          setConfigMasked(cfgHasSecrets ? maskSecretTextLocal(engineKey, text) : text);
          if (cfgHasSecrets) {
            const masked = await api.maskSecret(engineKey, text);
            if (isStale()) return;
            setConfigMasked(masked);
          }
        } else {
          setAuthSaved(text);
          setAuthDraft(text);
          setAuthValidation(validateFileLocal(engineKey, "auth", text));
          setAuthMasked(maskSecretTextLocal(engineKey, text));
          const masked = await api.maskSecret(engineKey, text);
          if (isStale()) return;
          setAuthMasked(masked);
        }
      } catch (err) {
        if (!isStale()) {
          flash("error", formatInvokeError(err));
        }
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
        if (focusField === "rename" && drawerHasDirty) {
          guardDrawerDiscard(triggerFocus);
        } else {
          triggerFocus();
        }
        return;
      }

      guardDrawerDiscard(() => {
        setInspectorMode("visual");
        setRawFile("config");
        setInspectedTarget({ engineKey, name });
        triggerFocus();
      });
    },
    [inspectedTarget, drawerHasDirty, guardDrawerDiscard]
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
    if (metaError) {
      flash("warn", metaError);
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

    let savedAny = false;
    let savedConnRelated = false;
    try {
      setDrawerSaving(true);
      if (configDirty) {
        await api.saveFile(engineKey, name, "config", configDraft);
        savedAny = true;
        savedConnRelated = true;
        if (engineKey === "codex" && configDraft.includes("model_catalog_json")) {
          const persisted = await api.readFile(engineKey, name, "config");
          setConfigSaved(persisted);
          setConfigDraft(persisted);
        } else {
          setConfigSaved(configDraft);
        }
        setAssetsReloadNonce((n) => n + 1);
      }
      if (authDirty) {
        await api.saveFile(engineKey, name, "auth", authDraft);
        savedAny = true;
        savedConnRelated = true;
        setAuthSaved(authDraft);
      }
      if (metaDirty) {
        const trimmedNote = noteDraft.trim();
        const savedEnv = { ...normalizedExtraEnv };
        await api.setProfileMeta(engineKey, name, trimmedNote, savedEnv);
        savedAny = true;
        savedConnRelated = true;
        setMetaSaved({ note: trimmedNote, extraEnv: savedEnv });
        setNoteDraft(trimmedNote);
        setEnvRowsDraft((prev) => makeEnvRows(savedEnv, prev));
      }
      if (workDirDirty) {
        setProfileWorkDir(engineKey, name, trimmedWd);
        savedAny = true;
        setDrawerWorkDirSaved(trimmedWd);
        if (trimmedWd) recordRecentWorkDir(trimmedWd);
      }
      if (cliArgsDirty) {
        setProfileArgs(engineKey, name, drawerArgs.trim());
        savedAny = true;
        setDrawerArgsSaved(drawerArgs.trim());
      }
      if (savedConnRelated) {
        onInvalidateBatchResult?.(engineKey, name);
      }
      await refreshEngine(engineKey);
      flash("ok", dict.inspector.saveSuccess);
      return true;
    } catch (err) {
      if (savedConnRelated) {
        onInvalidateBatchResult?.(engineKey, name);
      }
      if (savedAny) {
        try {
          await refreshEngine(engineKey);
        } catch {
          /* Preserve primary save error */
        }
      }
      const errMsg = formatInvokeError(err);
      flash(
        "error",
        savedAny
          ? interpolate(dict.inspector.savePartialError, { error: errMsg })
          : errMsg
      );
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
    metaDirty,
    workDirDirty,
    cliArgsDirty,
    drawerHasDirty,
    configValidation,
    authValidation,
    metaError,
    noteDraft,
    normalizedExtraEnv,
    makeEnvRows,
    drawerWorkDir,
    drawerArgs,
    configDraft,
    configSaved,
    authDraft,
    authSaved,
    setProfileWorkDir,
    recordRecentWorkDir,
    setProfileArgs,
    onInvalidateBatchResult,
    refreshEngine,
    flash,
    dict.inspector,
  ]);

  const handleCommitRename = useCallback(
    async (oldName: string, newName: string) => {
      if (!inspectedTarget) return;
      const engineKey = inspectedTarget.engineKey;
      const renamed = await renameProfile(engineKey, oldName, newName);
      onInvalidateBatchResult?.(engineKey, oldName);
      if (renamed !== oldName) {
        onInvalidateBatchResult?.(engineKey, renamed);
      }
      setInspectedTarget({ engineKey, name: renamed });
      flash("ok", interpolate(dict.toasts.renamedProfile, { name: renamed }));
    },
    [inspectedTarget, renameProfile, onInvalidateBatchResult, flash, dict.toasts.renamedProfile]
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

  const handleReloadAll = useCallback(() => {
    if (inspectedTarget) {
      setAssetsReloadNonce((n) => n + 1);
    }
    void loadInspectedFiles(inspectedTarget);
  }, [inspectedTarget, loadInspectedFiles]);

  const drawerFields = {
    open: Boolean(inspectedTarget && inspectedEngine && inspectedProfile),
    engine: inspectedEngine,
    profile: inspectedProfile,
    existingNames: existingNamesInEngine,
    mode: inspectorMode,
    onModeChange: setInspectorMode,
    rawFile,
    onRawFileChange: setRawFile,
    assetsReloadNonce,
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
    noteDraft,
    onNoteDraftChange: setNoteDraft,
    envRowsDraft,
    onAddEnvRow: handleAddEnvRow,
    onUpdateEnvRow: handleUpdateEnvRow,
    onRemoveEnvRow: handleRemoveEnvRow,
    normalizedExtraEnv,
    metaDirty,
    metaError,
    metaInvalidRowIndex: envErr?.index ?? null,
    metaInvalidField: envErr?.field ?? null,
    metaNoteInvalid: noteErr !== null,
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
    onGuardDiscard: guardDrawerDiscard,
    onChangeSessionPolicy: (policy: SessionPolicy) => void handleSetSessionPolicy(policy),
    onReloadAll: handleReloadAll,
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
    normalizedExtraEnv,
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
