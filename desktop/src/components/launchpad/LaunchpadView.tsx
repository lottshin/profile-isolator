import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
  type RefObject,
} from "react";
import type {
  BatchTestEntry,
  CliStatus,
  EngineId,
  EngineInfo,
  InspectorFocusField,
  PlatformInfo,
  ProfileSummary,
  ProfileTarget,
  TerminalInfo,
} from "../../types/api";
import { useI18n } from "../../i18n";
import {
  batchTestKey,
  filterBatchResultsForProfiles,
  summarizeBatchResults,
} from "../../hooks/useBatchTest";
import { engineDisplayName, engineShortName } from "../../lib/format";
import { EngineBrandIcon, PlusIcon, SearchIcon } from "../ui/Icons";
import { ProfileCard } from "./ProfileCard";
import { WorkspaceBar } from "./WorkspaceBar";

interface LaunchpadViewProps {
  engines: EngineInfo[];
  profilesByEngine: Record<string, ProfileSummary[]>;
  rootsByEngine: Record<string, string>;
  cliStatuses: Record<string, CliStatus>;
  platform: PlatformInfo;
  activeEngine: EngineId;
  onSelectEngine: (next: EngineId) => void;
  searchQuery: string;
  onSearchChange: (q: string) => void;
  searchInputRef: RefObject<HTMLInputElement | null>;
  sharedWorkDir: string;
  onSharedWorkDirChange: (dir: string) => void;
  onPickSharedWorkDir: () => void;
  recentWorkDirs: string[];
  getProfileWorkDir: (engineKey: string, name: string, fallbackCwd?: string | null) => string;
  onPickProfileWorkDir: (engineKey: string, name: string) => void;
  terminals: TerminalInfo[];
  activeTerminalId: string;
  onSelectTerminal: (terminalId: string) => void;
  onOpenSettings: () => void;
  onOpenDiagnosticsForEngine: (engineKey: string) => void;
  inspectedTarget: ProfileTarget | null;
  launchingKey: string | null;
  onOpenNewProfile: (engineKey?: string, fromCurrent?: boolean) => void;
  onOpenInspector: (engineKey: string, name: string, focusField?: InspectorFocusField) => void;
  onLaunchProfile: (engineKey: string, name: string, runCli: boolean) => void;
  onCopyEnvCommand: (engineKey: string, name: string) => void;
  onDuplicateProfile: (engineKey: string, name: string) => void;
  onShareSessions: (engineKey: string, name: string) => void;
  onDeleteProfile: (engineKey: string, name: string) => void;
  onReorderProfiles: (engineKey: string, next: ProfileSummary[]) => void;
  onOpenPath: (path: string) => void;
  onCopyUrl: (url: string) => void;
  batchResults: Record<string, BatchTestEntry>;
  batchRunning: boolean;
  batchCompleted: number;
  batchTotal: number;
  onStartBatchTest: (engineKey: string, profiles: ProfileSummary[]) => void;
  onCancelBatchTest: () => void;
  onClearBatchTest: () => void;
}

function matchesSearch(profile: ProfileSummary, query: string): boolean {
  return (
    profile.name.toLowerCase().includes(query) ||
    profile.model.toLowerCase().includes(query) ||
    profile.provider.toLowerCase().includes(query) ||
    profile.providerName.toLowerCase().includes(query) ||
    profile.baseUrl.toLowerCase().includes(query) ||
    Boolean(profile.note && profile.note.toLowerCase().includes(query))
  );
}

export function LaunchpadView({
  engines,
  profilesByEngine,
  rootsByEngine,
  cliStatuses,
  platform,
  activeEngine,
  onSelectEngine,
  searchQuery,
  onSearchChange,
  searchInputRef,
  sharedWorkDir,
  onSharedWorkDirChange,
  onPickSharedWorkDir,
  recentWorkDirs,
  getProfileWorkDir,
  onPickProfileWorkDir,
  terminals,
  activeTerminalId,
  onSelectTerminal,
  onOpenSettings,
  onOpenDiagnosticsForEngine,
  inspectedTarget,
  launchingKey,
  onOpenNewProfile,
  onOpenInspector,
  onLaunchProfile,
  onCopyEnvCommand,
  onDuplicateProfile,
  onShareSessions,
  onDeleteProfile,
  onReorderProfiles,
  onOpenPath,
  onCopyUrl,
  batchResults,
  batchRunning,
  batchCompleted,
  batchTotal,
  onStartBatchTest,
  onCancelBatchTest,
  onClearBatchTest,
}: LaunchpadViewProps) {
  const { dict, fmt } = useI18n();

  // Single-menu coordination across cards (opening another card's menu closes any open one)
  const [openMenuProfile, setOpenMenuProfile] = useState<string | null>(null);

  // Strict drag-handle pointer reorder state with 4px movement threshold
  const [dragName, setDragName] = useState<string | null>(null);
  const [dropIndex, setDropIndex] = useState<number | null>(null);
  const pendingDragRef = useRef<{
    engineKey: string;
    name: string;
    index: number;
    startX: number;
    startY: number;
    active: boolean;
  } | null>(null);
  const dropIndexRef = useRef<number | null>(null);
  const gridRef = useRef<HTMLDivElement | null>(null);
  const profilesRef = useRef(profilesByEngine);
  profilesRef.current = profilesByEngine;
  dropIndexRef.current = dropIndex;

  useEffect(() => {
    setOpenMenuProfile(null);
  }, [activeEngine, searchQuery]);

  const trimmedQuery = searchQuery.trim().toLowerCase();
  const isSearching = trimmedQuery.length > 0;

  const countsByEngine = useMemo(() => {
    const map: Record<string, number> = {};
    for (const eng of engines) {
      map[eng.key] = (profilesByEngine[eng.key] ?? []).length;
    }
    return map;
  }, [engines, profilesByEngine]);

  const currentEngine = useMemo(
    () => engines.find((e) => e.key === activeEngine) ?? engines[0] ?? null,
    [engines, activeEngine]
  );

  const allActiveProfiles = useMemo(
    () => (currentEngine ? profilesByEngine[currentEngine.key] ?? [] : []),
    [currentEngine, profilesByEngine]
  );

  const activeProfiles = useMemo(() => {
    if (!isSearching) return allActiveProfiles;
    return allActiveProfiles.filter((p) => matchesSearch(p, trimmedQuery));
  }, [allActiveProfiles, isSearching, trimmedQuery]);

  // Cross-CLI search matches in OTHER CLIs
  const otherEngineMatches = useMemo(() => {
    if (!isSearching || !currentEngine) return [];
    return engines
      .filter((e) => e.key !== currentEngine.key)
      .map((eng) => ({
        engine: eng,
        count: (profilesByEngine[eng.key] ?? []).filter((p) =>
          matchesSearch(p, trimmedQuery)
        ).length,
      }))
      .filter((item) => item.count > 0);
  }, [engines, currentEngine, profilesByEngine, isSearching, trimmedQuery]);

  const beginCardDrag = (
    engineKey: string,
    name: string,
    index: number,
    e: ReactPointerEvent
  ) => {
    if (isSearching) return;
    e.preventDefault();
    e.stopPropagation();
    setOpenMenuProfile(null);
    pendingDragRef.current = {
      engineKey,
      name,
      index,
      startX: e.clientX,
      startY: e.clientY,
      active: false,
    };

    const findClosestIndex = (clientX: number, clientY: number): number => {
      const container = gridRef.current;
      if (!container) return index;
      const cards = Array.from(
        container.querySelectorAll<HTMLElement>("[data-profile-card]")
      );
      if (cards.length === 0) return 0;

      let bestIdx = 0;
      let bestDist = Number.POSITIVE_INFINITY;
      for (let i = 0; i < cards.length; i += 1) {
        const rect = cards[i].getBoundingClientRect();
        const cx = rect.left + rect.width / 2;
        const cy = rect.top + rect.height / 2;
        const dist = Math.hypot(clientX - cx, clientY - cy);
        if (dist < bestDist) {
          bestDist = dist;
          bestIdx = i;
        }
      }
      return bestIdx;
    };

    const cleanupListeners = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
      document.body.style.cursor = "";
    };

    const onMove = (ev: PointerEvent) => {
      const pending = pendingDragRef.current;
      if (!pending) return;
      if (!pending.active) {
        if (Math.hypot(ev.clientX - pending.startX, ev.clientY - pending.startY) < 4) {
          return;
        }
        pending.active = true;
        document.body.style.cursor = "grabbing";
        setDragName(pending.name);
        dropIndexRef.current = pending.index;
        setDropIndex(pending.index);
      }
      const idx = findClosestIndex(ev.clientX, ev.clientY);
      dropIndexRef.current = idx;
      setDropIndex(idx);
    };

    const onUp = () => {
      const pending = pendingDragRef.current;
      const to = dropIndexRef.current;
      pendingDragRef.current = null;
      dropIndexRef.current = null;
      setDragName(null);
      setDropIndex(null);
      cleanupListeners();

      if (!pending || !pending.active || to == null || pending.index === to) return;
      const list = [...(profilesRef.current[pending.engineKey] ?? [])];
      if (pending.index < 0 || pending.index >= list.length) return;
      const [moved] = list.splice(pending.index, 1);
      const insertAt = Math.max(0, Math.min(to, list.length));
      list.splice(insertAt, 0, moved);
      onReorderProfiles(pending.engineKey, list);
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
  };

  const activeEngineTitle = currentEngine
    ? engineDisplayName(currentEngine.key, currentEngine.label)
    : "";
  const activeRootPath = currentEngine ? rootsByEngine[currentEngine.key] ?? "" : "";
  const activeCliStatus = currentEngine ? cliStatuses[currentEngine.key] ?? null : null;
  const batchSummary = useMemo(() => {
    if (!currentEngine) return summarizeBatchResults({});
    return summarizeBatchResults(
      filterBatchResultsForProfiles(
        batchResults,
        currentEngine.key,
        allActiveProfiles.map((p) => p.name)
      )
    );
  }, [currentEngine, allActiveProfiles, batchResults]);

  return (
    <div className="launchpad-view">
      {/* Header Row */}
      <header className="view-header">
        <h1 className="view-title">{dict.launchpad.title}</h1>

        <button
          id="btn-new-profile"
          type="button"
          className="btn btn-primary"
          onClick={() => onOpenNewProfile(activeEngine, false)}
        >
          <PlusIcon size={14} />
          <span>{dict.launchpad.newProfile}</span>
        </button>
      </header>

      {/* Unified 5-CLI Tabs & Active-CLI Context Ribbon */}
      <WorkspaceBar
        engines={engines}
        activeEngine={activeEngine}
        onSelectEngine={onSelectEngine}
        countsByEngine={countsByEngine}
        activeRootPath={activeRootPath}
        activeCliStatus={activeCliStatus}
        activeEngineInfo={currentEngine}
        onOpenPath={onOpenPath}
        onOpenDiagnosticsForEngine={onOpenDiagnosticsForEngine}
        searchQuery={searchQuery}
        onSearchChange={onSearchChange}
        searchInputRef={searchInputRef}
        platform={platform}
        sharedWorkDir={sharedWorkDir}
        onSharedWorkDirChange={onSharedWorkDirChange}
        onPickSharedWorkDir={onPickSharedWorkDir}
        recentWorkDirs={recentWorkDirs}
        terminals={terminals}
        activeTerminalId={activeTerminalId}
        onSelectTerminal={onSelectTerminal}
        onOpenSettings={onOpenSettings}
        canBatchTest={batchRunning || Boolean(currentEngine && allActiveProfiles.length > 0)}
        batchRunning={batchRunning}
        batchCompleted={batchCompleted}
        batchTotal={batchTotal}
        batchSummary={batchSummary}
        onStartBatchTest={() =>
          currentEngine && onStartBatchTest(currentEngine.key, allActiveProfiles)
        }
        onCancelBatchTest={onCancelBatchTest}
        onClearBatchTest={onClearBatchTest}
      />

      {/* Cross-CLI Search Magic Bar */}
      {isSearching && otherEngineMatches.length > 0 && (
        <div className="cross-search-bar" role="region" aria-label={dict.launchpad.crossSearchLabel}>
          <span className="cross-search-label">{dict.launchpad.crossSearchLabel}</span>
          <div className="cross-search-chips">
            {otherEngineMatches.map(({ engine, count }) => (
              <button
                key={engine.key}
                type="button"
                className="cross-search-chip"
                onClick={() => onSelectEngine(engine.key as EngineId)}
              >
                <EngineBrandIcon engine={engine.key} size={13} />
                <span>{engineShortName(engine.key, engine.label)}</span>
                <span className="cross-search-count tabular">({count})</span>
              </button>
            ))}
          </div>
        </div>
      )}

      {/* Focused Single-CLI Profile Canvas */}
      {currentEngine && (
        <section
          id={`engine-section-${currentEngine.key}`}
          className="engine-section"
          aria-label={activeEngineTitle}
        >
          {isSearching && activeProfiles.length === 0 ? (
            <div className="empty-card">
              <div className="empty-card-icon">
                <SearchIcon size={20} />
              </div>
              <h2 className="empty-card-title">
                {fmt(dict.launchpad.emptySearchTitle, { query: searchQuery.trim() })}
              </h2>
              <button
                type="button"
                className="btn btn-soft"
                onClick={() => onSearchChange("")}
              >
                {dict.launchpad.clearSearchBtn}
              </button>
            </div>
          ) : activeProfiles.length === 0 ? (
            <div className="empty-card">
              <div className="empty-card-icon">
                <EngineBrandIcon engine={currentEngine.key} size={24} />
              </div>
              <h2 className="empty-card-title">
                {fmt(dict.launchpad.emptyEngineTitle, { engine: activeEngineTitle })}
              </h2>
              <div className="empty-card-actions">
                <button
                  type="button"
                  className="btn btn-primary btn-sm"
                  onClick={() => onOpenNewProfile(currentEngine.key, false)}
                >
                  <PlusIcon size={13} />
                  <span>{dict.launchpad.emptyCreateBtn}</span>
                </button>
                <button
                  type="button"
                  className="btn btn-soft btn-sm"
                  onClick={() => onOpenNewProfile(currentEngine.key, true)}
                >
                  <span>
                    {fmt(dict.launchpad.emptyImportBtn, {
                      home: `~/${currentEngine.defaultHomeName}`,
                    })}
                  </span>
                </button>
              </div>
            </div>
          ) : (
            <div
              ref={gridRef}
              className={`profile-grid${dragName ? " reordering" : ""}`}
            >
              {activeProfiles.map((profile, idx) => {
                const isSelected =
                  inspectedTarget?.engineKey === currentEngine.key &&
                  inspectedTarget?.name === profile.name;
                const isLaunching = launchingKey === `${currentEngine.key}:${profile.name}`;
                const rememberedWd = getProfileWorkDir(
                  currentEngine.key,
                  profile.name,
                  profile.projectViewCwd
                );

                return (
                  <ProfileCard
                    key={profile.name}
                    engine={currentEngine}
                    profile={profile}
                    platform={platform}
                    workDir={rememberedWd}
                    sharedWorkDir={sharedWorkDir}
                    isSelected={isSelected}
                    isLaunching={isLaunching}
                    isDragging={dragName === profile.name}
                    isDropTarget={
                      Boolean(dragName) && dropIndex === idx && dragName !== profile.name
                    }
                    dragDisabled={isSearching}
                    menuOpen={openMenuProfile === profile.name}
                    batchTest={batchResults[batchTestKey(currentEngine.key, profile.name)]}
                    onToggleMenu={() =>
                      setOpenMenuProfile((cur) => (cur === profile.name ? null : profile.name))
                    }
                    onCloseMenu={() =>
                      setOpenMenuProfile((cur) => (cur === profile.name ? null : cur))
                    }
                    onBeginDrag={(e) => beginCardDrag(currentEngine.key, profile.name, idx, e)}
                    onOpenInspector={(focusField) =>
                      onOpenInspector(currentEngine.key, profile.name, focusField)
                    }
                    onLaunchCli={() => onLaunchProfile(currentEngine.key, profile.name, true)}
                    onOpenTerminalOnly={() =>
                      onLaunchProfile(currentEngine.key, profile.name, false)
                    }
                    onCopyEnvCommand={() => onCopyEnvCommand(currentEngine.key, profile.name)}
                    onPickWorkDir={() => onPickProfileWorkDir(currentEngine.key, profile.name)}
                    onDuplicate={() => onDuplicateProfile(currentEngine.key, profile.name)}
                    onShareSessions={() => onShareSessions(currentEngine.key, profile.name)}
                    onOpenFolder={() => onOpenPath(profile.path)}
                    onCopyUrl={onCopyUrl}
                    onDelete={() => onDeleteProfile(currentEngine.key, profile.name)}
                  />
                );
              })}
            </div>
          )}
        </section>
      )}
    </div>
  );
}
