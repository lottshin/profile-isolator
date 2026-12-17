import { useCallback, useMemo, useState } from "react";
import type {
  ConfirmOptions,
  EngineId,
  PlatformInfo,
  ProfileSummary,
  ToastMessage,
} from "../types/api";
import type { Dictionary } from "../i18n/en";
import { interpolate } from "../i18n";
import { api } from "../lib/api";
import { buildFilesFromPreset, type ProviderPreset } from "../lib/parsers";
import { formatInvokeError } from "../lib/format";

interface UseProfileActionsParams {
  activeEngine: EngineId;
  platform: PlatformInfo;
  profilesByEngine: Record<string, ProfileSummary[]>;
  dict: Dictionary;
  flash: (kind: ToastMessage["kind"], text: string, ms?: number) => void;
  requestConfirm: (options: ConfirmOptions, onConfirm: () => Promise<void>) => void;
  setBusy: (busy: boolean) => void;
  refreshEngine: (engineKey: string) => Promise<void>;
  copyProfile: (engineKey: string, sourceName: string) => Promise<string | null>;
  deleteProfile: (engineKey: string, targetName: string) => Promise<void>;
  guardDrawerDiscard: (proceed: () => void) => void;
  openCreatedProfile: (engineKey: string, name: string) => void;
  clearInspectedIfTarget: (engineKey: string, name: string) => void;
  onActivateCreatedEngine: (engineKey: EngineId) => void;
  onInvalidateBatchResult?: (engineKey: string, name: string) => void;
}

export function useProfileActions({
  activeEngine,
  platform,
  profilesByEngine,
  dict,
  flash,
  requestConfirm,
  setBusy,
  refreshEngine,
  copyProfile,
  deleteProfile,
  guardDrawerDiscard,
  openCreatedProfile,
  clearInspectedIfTarget,
  onActivateCreatedEngine,
  onInvalidateBatchResult,
}: UseProfileActionsParams) {
  const [newModalOpen, setNewModalOpen] = useState(false);
  const [newModalEngine, setNewModalEngine] = useState<string>("codex");
  const [newModalFromCurrent, setNewModalFromCurrent] = useState(false);

  const existingNamesByEngine = useMemo(() => {
    const map: Record<string, string[]> = {};
    for (const [k, list] of Object.entries(profilesByEngine)) {
      map[k] = list.map((p) => p.name);
    }
    return map;
  }, [profilesByEngine]);

  const openNewProfileModal = useCallback(
    (engKey?: string, fromCurrent = false) => {
      guardDrawerDiscard(() => {
        setNewModalEngine(engKey || activeEngine);
        setNewModalFromCurrent(fromCurrent);
        setNewModalOpen(true);
      });
    },
    [activeEngine, guardDrawerDiscard]
  );

  const handleCreateProfile = useCallback(
    async (
      engineKey: string,
      name: string,
      fromCurrent: boolean,
      preset: ProviderPreset | null
    ) => {
      const executeCreate = async (force: boolean) => {
        setBusy(true);
        try {
          await api.createProfile(engineKey, name, fromCurrent, force);
          const trimmedName = name.trim();
          const existingMatch = (profilesByEngine[engineKey] ?? []).find(
            (p) => p.name.toLowerCase() === trimmedName.toLowerCase()
          );
          if (existingMatch) {
            onInvalidateBatchResult?.(engineKey, existingMatch.name);
          }
          if (!existingMatch || existingMatch.name !== trimmedName) {
            onInvalidateBatchResult?.(engineKey, trimmedName);
          }
          if (!fromCurrent && preset) {
            const presetFiles = buildFilesFromPreset(engineKey, preset);
            if (presetFiles.config) await api.saveFile(engineKey, name, "config", presetFiles.config);
            if (presetFiles.auth) await api.saveFile(engineKey, name, "auth", presetFiles.auth);
          }
          setNewModalOpen(false);
          await refreshEngine(engineKey);
          onActivateCreatedEngine(engineKey as EngineId);
          openCreatedProfile(engineKey, name);
          flash("ok", interpolate(dict.modals.newProfile.createdToast, { name }));
        } finally {
          setBusy(false);
        }
      };

      try {
        await executeCreate(false);
      } catch (err) {
        const msg = formatInvokeError(err);
        if (msg.toLowerCase().includes("exists")) {
          requestConfirm(
            {
              title: dict.modals.newProfile.overwriteTitle,
              message: interpolate(dict.modals.newProfile.overwriteMsg, { name }),
              confirmLabel: dict.modals.newProfile.overwriteBtn,
              danger: true,
            },
            async () => executeCreate(true)
          );
        } else {
          flash("error", msg);
        }
      }
    },
    [
      setBusy,
      profilesByEngine,
      onInvalidateBatchResult,
      refreshEngine,
      onActivateCreatedEngine,
      openCreatedProfile,
      flash,
      requestConfirm,
      dict.modals.newProfile,
    ]
  );

  const handleDuplicateProfile = useCallback(
    async (engineKey: string, sourceName: string) => {
      try {
        const created = await copyProfile(engineKey, sourceName);
        if (created) flash("ok", interpolate(dict.toasts.copiedProfile, { name: created }));
      } catch (err) {
        flash("error", formatInvokeError(err));
      }
    },
    [copyProfile, flash, dict.toasts.copiedProfile]
  );

  const handleDeleteProfile = useCallback(
    (engineKey: string, targetName: string) => {
      requestConfirm(
        {
          title: interpolate(dict.modals.deleteProfile.title, { name: targetName }),
          message: dict.modals.deleteProfile.message,
          confirmLabel: dict.modals.deleteProfile.confirm,
          danger: true,
        },
        async () => {
          await deleteProfile(engineKey, targetName);
          onInvalidateBatchResult?.(engineKey, targetName);
          clearInspectedIfTarget(engineKey, targetName);
          flash("ok", interpolate(dict.modals.deleteProfile.deletedToast, { name: targetName }));
        }
      );
    },
    [
      requestConfirm,
      deleteProfile,
      onInvalidateBatchResult,
      clearInspectedIfTarget,
      flash,
      dict.modals.deleteProfile,
    ]
  );

  const copyToClipboard = useCallback(
    async (text: string, customToast?: string) => {
      try {
        await navigator.clipboard.writeText(text);
        flash("ok", customToast ?? dict.common.copied, 2000);
      } catch {
        flash("info", text, 2500);
      }
    },
    [flash, dict.common.copied]
  );

  const openPathSafe = useCallback(
    async (targetPath: string) => {
      try {
        await api.openPath(targetPath);
        if (api.isMockMode()) {
          flash(
            "info",
            interpolate(dict.toasts.mockOpenedPath, {
              fm: platform.fileManagerLabel,
              path: targetPath,
            })
          );
        }
      } catch (err) {
        flash("error", formatInvokeError(err));
      }
    },
    [flash, dict.toasts.mockOpenedPath, platform.fileManagerLabel]
  );

  return {
    newModalOpen,
    openNewProfileModal,
    handleDuplicateProfile,
    handleDeleteProfile,
    copyToClipboard,
    openPathSafe,
    modalProps: {
      open: newModalOpen,
      existingNamesByEngine,
      initialEngineKey: newModalEngine,
      initialFromCurrent: newModalFromCurrent,
      onClose: () => setNewModalOpen(false),
      onSubmit: handleCreateProfile,
    },
  };
}
