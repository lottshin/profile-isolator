import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api } from "../lib/api";
import { formatInvokeError } from "../lib/format";
import { joinOsPath, replacePathLeaf } from "../lib/platform";
import type { EngineInfo, PlatformInfo, ProfileSummary, ToastMessage } from "../types/api";

const WORKDIR_KEY = (engine: string, name: string) => `pi-workdir:${engine}:${name}`;
const ARGS_KEY = (engine: string, name: string) => `pi-args:${engine}:${name}`;
const RECENTS_KEY = "pi-recent-workdirs";

function readStorage(key: string): string {
  try {
    return localStorage.getItem(key) || "";
  } catch {
    return "";
  }
}

function writeStorage(key: string, value: string) {
  try {
    const trimmed = value.trim();
    if (trimmed) localStorage.setItem(key, trimmed);
    else localStorage.removeItem(key);
  } catch {
    /* ignore */
  }
}

function readRecentWorkDirs(): string[] {
  try {
    const raw = localStorage.getItem(RECENTS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed)
      ? parsed.filter((x): x is string => typeof x === "string").slice(0, 6)
      : [];
  } catch {
    return [];
  }
}

export function useAllProfiles(
  platform: PlatformInfo,
  flash: (kind: ToastMessage["kind"], text: string, ms?: number) => void
) {
  const [engines, setEngines] = useState<EngineInfo[]>([]);
  const [profilesByEngine, setProfilesByEngine] = useState<Record<string, ProfileSummary[]>>({});
  const [rootsByEngine, setRootsByEngine] = useState<Record<string, string>>({});
  const [sharedHomeByEngine, setSharedHomeByEngine] = useState<Record<string, string>>({});
  const [workDirVersion, setWorkDirVersion] = useState(0);
  const [recentWorkDirs, setRecentWorkDirs] = useState<string[]>(readRecentWorkDirs);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);

  const refreshSeqRef = useRef(0);
  const enginesRef = useRef<EngineInfo[]>(engines);
  enginesRef.current = engines;

  const getProfileWorkDir = useCallback(
    (engineKey: string, name: string, fallbackCwd?: string | null): string => {
      void workDirVersion;
      const saved = readStorage(WORKDIR_KEY(engineKey, name));
      return saved || fallbackCwd || "";
    },
    [workDirVersion]
  );

  const setProfileWorkDir = useCallback((engineKey: string, name: string, dir: string) => {
    writeStorage(WORKDIR_KEY(engineKey, name), dir);
    setWorkDirVersion((v) => v + 1);
  }, []);

  const getProfileArgs = useCallback((engineKey: string, name: string): string => {
    void workDirVersion;
    return readStorage(ARGS_KEY(engineKey, name));
  }, [workDirVersion]);

  const setProfileArgs = useCallback((engineKey: string, name: string, args: string) => {
    writeStorage(ARGS_KEY(engineKey, name), args);
    setWorkDirVersion((v) => v + 1);
  }, []);

  const recordRecentWorkDir = useCallback((dir: string) => {
    const trimmed = dir.trim();
    if (!trimmed) return;
    setRecentWorkDirs((prev) => {
      const next = [trimmed, ...prev.filter((d) => d !== trimmed)].slice(0, 6);
      try {
        localStorage.setItem(RECENTS_KEY, JSON.stringify(next));
      } catch {
        /* ignore */
      }
      return next;
    });
  }, []);

  const refreshEngine = useCallback(
    async (engineKey: string) => {
      try {
        const [list, root, sh] = await Promise.all([
          api.listProfiles(engineKey),
          api.ensureRoot(engineKey),
          api.sharedHome(engineKey),
        ]);
        setProfilesByEngine((prev) => ({ ...prev, [engineKey]: list }));
        setRootsByEngine((prev) => ({ ...prev, [engineKey]: root }));
        setSharedHomeByEngine((prev) => ({ ...prev, [engineKey]: sh }));
      } catch (err) {
        flash("error", formatInvokeError(err));
      }
    },
    [flash]
  );

  const refreshAll = useCallback(
    async (engineList?: EngineInfo[]) => {
      const targetEngines = engineList ?? enginesRef.current;
      if (targetEngines.length === 0) return;
      const seq = ++refreshSeqRef.current;
      try {
        const entries = await Promise.all(
          targetEngines.map(async (eng) => {
            const [list, root, sh] = await Promise.all([
              api.listProfiles(eng.key),
              api.ensureRoot(eng.key),
              api.sharedHome(eng.key),
            ]);
            return { key: eng.key, list, root, sh };
          })
        );
        if (seq !== refreshSeqRef.current) return;
        const nextProfiles: Record<string, ProfileSummary[]> = {};
        const nextRoots: Record<string, string> = {};
        const nextShared: Record<string, string> = {};
        for (const item of entries) {
          nextProfiles[item.key] = item.list;
          nextRoots[item.key] = item.root;
          nextShared[item.key] = item.sh;
        }
        setProfilesByEngine(nextProfiles);
        setRootsByEngine(nextRoots);
        setSharedHomeByEngine(nextShared);
      } catch (err) {
        if (seq === refreshSeqRef.current) {
          flash("error", formatInvokeError(err));
        }
      } finally {
        if (seq === refreshSeqRef.current) {
          setLoading(false);
        }
      }
    },
    [flash]
  );

  useEffect(() => {
    let active = true;
    void (async () => {
      try {
        setLoading(true);
        const list = await api.engines();
        if (!active) return;
        setEngines(list);
        await refreshAll(list);
      } catch (err) {
        if (active) {
          flash("error", formatInvokeError(err));
          setLoading(false);
        }
      }
    })();
    return () => {
      active = false;
    };
  }, [flash, refreshAll]);

  const totalCount = useMemo(
    () =>
      Object.values(profilesByEngine).reduce((sum, list) => sum + list.length, 0),
    [profilesByEngine]
  );

  const copyProfile = useCallback(
    async (engineKey: string, sourceName: string): Promise<string | null> => {
      const list = profilesByEngine[engineKey] ?? [];
      const src = list.find((p) => p.name === sourceName);
      const created = await api.copyProfile(engineKey, sourceName);
      const wd = readStorage(WORKDIR_KEY(engineKey, sourceName));
      if (wd) writeStorage(WORKDIR_KEY(engineKey, created), wd);
      const args = readStorage(ARGS_KEY(engineKey, sourceName));
      if (args) writeStorage(ARGS_KEY(engineKey, created), args);
      setWorkDirVersion((v) => v + 1);

      const root = rootsByEngine[engineKey] ?? "";
      const optimistic: ProfileSummary = src
        ? {
            ...src,
            name: created,
            path: replacePathLeaf(src.path, created, platform.pathSep),
            isActive: false,
          }
        : {
            name: created,
            path: joinOsPath(root, created, platform.pathSep),
            model: "",
            provider: "",
            providerName: "",
            baseUrl: "",
            hasConfig: true,
            hasAuth: true,
            hasCatalog: false,
            isActive: false,
            sessionsShared: false,
            sessionsShareTarget: "",
            sessionMode: "isolated",
            projectViewCwd: null,
          };

      setProfilesByEngine((prev) => {
        const current = prev[engineKey] ?? [];
        const without = current.filter((p) => p.name !== created);
        const idx = without.findIndex((p) => p.name === sourceName);
        if (idx >= 0) {
          const next = [...without];
          next.splice(idx + 1, 0, optimistic);
          return { ...prev, [engineKey]: next };
        }
        return { ...prev, [engineKey]: [...without, optimistic] };
      });

      void api
        .listProfiles(engineKey)
        .then((fresh) => {
          setProfilesByEngine((prev) => ({ ...prev, [engineKey]: fresh }));
        })
        .catch(() => {});

      return created;
    },
    [profilesByEngine, rootsByEngine, platform.pathSep]
  );

  const deleteProfile = useCallback(
    async (engineKey: string, targetName: string) => {
      await api.deleteProfile(engineKey, targetName);
      writeStorage(WORKDIR_KEY(engineKey, targetName), "");
      writeStorage(ARGS_KEY(engineKey, targetName), "");
      setWorkDirVersion((v) => v + 1);
      await refreshEngine(engineKey);
    },
    [refreshEngine]
  );

  const renameProfile = useCallback(
    async (engineKey: string, oldName: string, newName: string) => {
      const trimmed = newName.trim();
      await api.renameProfile(engineKey, oldName, trimmed);
      const oldWd = readStorage(WORKDIR_KEY(engineKey, oldName));
      if (oldWd) {
        writeStorage(WORKDIR_KEY(engineKey, trimmed), oldWd);
        writeStorage(WORKDIR_KEY(engineKey, oldName), "");
      }
      const oldArgs = readStorage(ARGS_KEY(engineKey, oldName));
      if (oldArgs) {
        writeStorage(ARGS_KEY(engineKey, trimmed), oldArgs);
        writeStorage(ARGS_KEY(engineKey, oldName), "");
      }
      setWorkDirVersion((v) => v + 1);
      await refreshEngine(engineKey);
      return trimmed;
    },
    [refreshEngine]
  );

  const reorderProfiles = useCallback(
    async (engineKey: string, next: ProfileSummary[]) => {
      setProfilesByEngine((prev) => ({ ...prev, [engineKey]: next }));
      try {
        await api.setProfileOrder(
          engineKey,
          next.map((p) => p.name)
        );
      } catch (err) {
        flash("error", formatInvokeError(err));
        await refreshEngine(engineKey);
      }
    },
    [flash, refreshEngine]
  );

  return {
    engines,
    profilesByEngine,
    rootsByEngine,
    sharedHomeByEngine,
    totalCount,
    loading,
    busy,
    setBusy,
    refreshAll,
    refreshEngine,
    getProfileWorkDir,
    setProfileWorkDir,
    getProfileArgs,
    setProfileArgs,
    recentWorkDirs,
    recordRecentWorkDir,
    copyProfile,
    deleteProfile,
    renameProfile,
    reorderProfiles,
  };
}
