import { useEffect, useRef, useState, type RefObject } from "react";
import type {
  CliStatus,
  EngineId,
  EngineInfo,
  PlatformInfo,
  TerminalInfo,
} from "../../types/api";
import { useI18n } from "../../i18n";
import { compactPath, engineShortName, folderLeafName } from "../../lib/format";
import { formatShortcut, workdirPlaceholder } from "../../lib/platform";
import type { BatchTestSummary } from "../../hooks/useBatchTest";
import {
  AlertIcon,
  CheckIcon,
  ChevronDownIcon,
  CloseIcon,
  EngineBrandIcon,
  FolderIcon,
  SearchIcon,
  SlidersIcon,
  TerminalIcon,
  ZapIcon,
} from "../ui/Icons";

interface WorkspaceBarProps {
  engines: EngineInfo[];
  activeEngine: EngineId;
  onSelectEngine: (next: EngineId) => void;
  countsByEngine: Record<string, number>;
  activeRootPath: string;
  activeCliStatus: CliStatus | null;
  activeEngineInfo: EngineInfo | null;
  onOpenPath: (path: string) => void;
  onOpenDiagnosticsForEngine: (engineKey: string) => void;
  searchQuery: string;
  onSearchChange: (q: string) => void;
  searchInputRef: RefObject<HTMLInputElement | null>;
  platform: PlatformInfo;
  sharedWorkDir: string;
  onSharedWorkDirChange: (dir: string) => void;
  onPickSharedWorkDir: () => void;
  recentWorkDirs: string[];
  terminals: TerminalInfo[];
  activeTerminalId: string;
  onSelectTerminal: (terminalId: string) => void;
  onOpenSettings: () => void;
  canBatchTest?: boolean;
  batchRunning?: boolean;
  batchCompleted?: number;
  batchTotal?: number;
  batchSummary?: BatchTestSummary;
  onStartBatchTest?: () => void;
  onCancelBatchTest?: () => void;
  onClearBatchTest?: () => void;
}

export function WorkspaceBar({
  engines,
  activeEngine,
  onSelectEngine,
  countsByEngine,
  activeRootPath,
  activeCliStatus,
  activeEngineInfo,
  onOpenPath,
  onOpenDiagnosticsForEngine,
  searchQuery,
  onSearchChange,
  searchInputRef,
  platform,
  sharedWorkDir,
  onSharedWorkDirChange,
  onPickSharedWorkDir,
  recentWorkDirs,
  terminals,
  activeTerminalId,
  onSelectTerminal,
  onOpenSettings,
  canBatchTest = false,
  batchRunning = false,
  batchCompleted = 0,
  batchTotal = 0,
  batchSummary,
  onStartBatchTest,
  onCancelBatchTest,
  onClearBatchTest,
}: WorkspaceBarProps) {
  const { dict, fmt } = useI18n();
  const [termMenuOpen, setTermMenuOpen] = useState(false);
  const [dirMenuOpen, setDirMenuOpen] = useState(false);
  const [customDirDraft, setCustomDirDraft] = useState(sharedWorkDir);
  const termRef = useRef<HTMLDivElement | null>(null);
  const dirRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    setCustomDirDraft(sharedWorkDir);
  }, [sharedWorkDir]);

  useEffect(() => {
    if (!termMenuOpen && !dirMenuOpen) return;
    const onDown = (e: MouseEvent) => {
      if (termRef.current && !termRef.current.contains(e.target as Node)) {
        setTermMenuOpen(false);
      }
      if (dirRef.current && !dirRef.current.contains(e.target as Node)) {
        setDirMenuOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setTermMenuOpen(false);
        setDirMenuOpen(false);
      }
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [termMenuOpen, dirMenuOpen]);

  const resolvedTerm = (() => {
    if (!activeTerminalId || activeTerminalId === "auto") {
      const def = terminals.find((t) => t.isDefault && t.id !== "auto");
      return def ? `${def.label}` : dict.launchpad.terminalAuto;
    }
    return (
      terminals.find((t) => t.id === activeTerminalId)?.label ??
      dict.launchpad.terminalAuto
    );
  })();

  const trimmedShared = sharedWorkDir.trim();
  const cliMissing = Boolean(activeCliStatus && !activeCliStatus.available);
  const cliCmdName = activeCliStatus?.command || activeEngineInfo?.commandNames[0] || activeEngine;

  return (
    <section className="workspace-ribbon" aria-label="Launchpad controls">
      {/* Row 1: Direct 5-CLI Tabs + Search */}
      <div className="ribbon-row">
        <div className="engine-filter-group" role="tablist" aria-label="Switch CLI engine">
          {engines.map((eng, idx) => {
            const count = countsByEngine[eng.key] ?? 0;
            const active = activeEngine === eng.key;
            const shortcutHint =
              platform.os === "macos" ? `⌘${idx + 1}` : `Alt+${idx + 1}`;
            return (
              <button
                key={eng.key}
                id={`filter-engine-${eng.key}`}
                type="button"
                role="tab"
                aria-selected={active}
                title={`${engineShortName(eng.key, eng.label)} (${shortcutHint})`}
                className={`filter-pill${active ? " active" : ""}`}
                onClick={() => onSelectEngine(eng.key as EngineId)}
              >
                <EngineBrandIcon engine={eng.key} size={15} />
                <span>{engineShortName(eng.key, eng.label)}</span>
                <span className="filter-pill-count tabular">{count}</span>
              </button>
            );
          })}
        </div>

        <div className="ribbon-search">
          <span className="ribbon-search-icon" aria-hidden="true">
            <SearchIcon size={14} />
          </span>
          <input
            ref={searchInputRef}
            id="profile-search-input"
            type="text"
            className="ribbon-search-input"
            value={searchQuery}
            onChange={(e) => onSearchChange(e.target.value)}
            placeholder={dict.launchpad.searchPlaceholder}
            aria-label={dict.launchpad.searchPlaceholder}
          />
          <div className="ribbon-search-right">
            {searchQuery ? (
              <button
                type="button"
                className="ribbon-search-clear"
                onClick={() => onSearchChange("")}
                aria-label={dict.common.clear}
              >
                <CloseIcon size={12} />
              </button>
            ) : (
              <span className="kbd">{formatShortcut(platform, "K")}</span>
            )}
          </div>
        </div>
      </div>

      {/* Row 2: Active-CLI Context Row (Root Path + CLI Status + Shared Folder + Terminal) */}
      <div className="ribbon-row ribbon-row-secondary">
        <div className="ribbon-context-left">
          {activeRootPath && (
            <button
              id="btn-active-engine-root"
              type="button"
              className="root-path-pill"
              onClick={() => onOpenPath(activeRootPath)}
              title={`${fmt(dict.launchpad.openRootTooltip, {
                fm: platform.fileManagerLabel,
              })}\n${activeRootPath}`}
            >
              <FolderIcon size={12} />
              <span className="mono">{compactPath(activeRootPath, platform.homeDir)}</span>
            </button>
          )}

          {cliMissing && (
            <button
              id="btn-cli-missing-chip"
              type="button"
              className="cli-warning-chip"
              onClick={() => onOpenDiagnosticsForEngine(activeEngine)}
              title={fmt(dict.launchpad.cliMissingChipTitle, { cmd: cliCmdName })}
            >
              <AlertIcon size={12} />
              <span>{fmt(dict.launchpad.cliMissingChip, { cmd: cliCmdName })}</span>
            </button>
          )}

          {canBatchTest && (
            <button
              id="btn-batch-test"
              type="button"
              className={`batch-test-btn${batchRunning ? " running" : ""}`}
              onClick={batchRunning ? onCancelBatchTest : onStartBatchTest}
            >
              {batchRunning ? (
                <span className="spinner spinner-xs" aria-hidden="true" />
              ) : (
                <ZapIcon size={12} />
              )}
              <span className="tabular">
                {batchRunning
                  ? fmt(dict.launchpad.batchTestStop, {
                      done: batchCompleted,
                      total: batchTotal,
                    })
                  : dict.launchpad.batchTestAll}
              </span>
            </button>
          )}

          {!batchRunning && batchSummary && batchSummary.total > 0 && (
            <div className="batch-summary-chip tabular" role="status">
              {batchSummary.ok > 0 && (
                <span className="batch-summary-seg ok">
                  {fmt(dict.launchpad.batchSummaryOk, { count: batchSummary.ok })}
                </span>
              )}
              {batchSummary.failed > 0 && (
                <span className="batch-summary-seg err">
                  {fmt(dict.launchpad.batchSummaryFailed, { count: batchSummary.failed })}
                </span>
              )}
              {batchSummary.missingKey > 0 && (
                <span className="batch-summary-seg warn">
                  {fmt(dict.launchpad.batchSummaryMissing, { count: batchSummary.missingKey })}
                </span>
              )}
              {onClearBatchTest && (
                <button
                  type="button"
                  className="batch-summary-clear"
                  onClick={onClearBatchTest}
                  title={dict.launchpad.batchClear}
                  aria-label={dict.launchpad.batchClear}
                >
                  <CloseIcon size={11} />
                </button>
              )}
            </div>
          )}
        </div>

        <div className="ribbon-context-right">
          {/* Shared Project Folder Override */}
          <div className="ribbon-folder-wrap popover-anchor" ref={dirRef}>
            {trimmedShared ? (
              <div className="shared-folder-pill active" title={trimmedShared}>
                <button
                  id="btn-shared-folder-edit"
                  type="button"
                  className="shared-folder-main"
                  onClick={() => setDirMenuOpen((v) => !v)}
                >
                  <FolderIcon size={14} />
                  <span className="shared-folder-label">{dict.launchpad.sharedFolderTitle}:</span>
                  <span className="shared-folder-path mono">
                    {compactPath(trimmedShared, platform.homeDir)}
                  </span>
                </button>
                <span className="shared-folder-tag">{dict.launchpad.sharedFolderActiveHint}</span>
                <button
                  id="btn-shared-folder-clear"
                  type="button"
                  className="shared-folder-clear"
                  onClick={() => onSharedWorkDirChange("")}
                  title={dict.common.clear}
                  aria-label={dict.common.clear}
                >
                  <CloseIcon size={12} />
                </button>
              </div>
            ) : (
              <div className="shared-folder-pill">
                <span className="shared-folder-mode">
                  <FolderIcon size={14} />
                  <span>{dict.launchpad.perProfileFolder}</span>
                </span>
                <span className="shared-folder-divider" aria-hidden="true" />
                <button
                  id="btn-set-shared-folder"
                  type="button"
                  className="shared-folder-trigger"
                  onClick={onPickSharedWorkDir}
                >
                  {dict.launchpad.setProjectFolder}
                </button>
                <button
                  id="btn-shared-folder-menu"
                  type="button"
                  className="shared-folder-caret"
                  onClick={() => setDirMenuOpen((v) => !v)}
                  aria-label={dict.launchpad.sharedFolderTitle}
                  aria-expanded={dirMenuOpen}
                >
                  <ChevronDownIcon size={13} />
                </button>
              </div>
            )}

            {dirMenuOpen && (
              <div
                className="popover-panel popover-folder align-right"
                role="dialog"
                aria-label={dict.launchpad.sharedFolderTitle}
              >
                <div className="popover-section-title">{dict.launchpad.sharedFolderTitle}</div>
                <div className="input-row">
                  <input
                    id="input-shared-folder-path"
                    type="text"
                    className="input mono input-sm"
                    value={customDirDraft}
                    onChange={(e) => setCustomDirDraft(e.target.value)}
                    placeholder={workdirPlaceholder(platform.os)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        e.preventDefault();
                        onSharedWorkDirChange(customDirDraft.trim());
                        setDirMenuOpen(false);
                      }
                    }}
                  />
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => {
                      setDirMenuOpen(false);
                      onPickSharedWorkDir();
                    }}
                  >
                    {dict.common.browse}
                  </button>
                  <button
                    type="button"
                    className="btn btn-primary btn-sm"
                    onClick={() => {
                      onSharedWorkDirChange(customDirDraft.trim());
                      setDirMenuOpen(false);
                    }}
                  >
                    {dict.common.confirm}
                  </button>
                </div>

                {recentWorkDirs.length > 0 && (
                  <div className="popover-recents">
                    <div className="popover-section-title">{dict.launchpad.recentFolders}</div>
                    <div className="popover-list">
                      {recentWorkDirs.map((dir) => (
                        <button
                          key={dir}
                          type="button"
                          className={`popover-item${trimmedShared === dir ? " active" : ""}`}
                          title={dir}
                          onClick={() => {
                            onSharedWorkDirChange(dir);
                            setDirMenuOpen(false);
                          }}
                        >
                          <FolderIcon size={13} />
                          <span className="popover-item-title">{folderLeafName(dir)}</span>
                          <span className="popover-item-sub mono">
                            {compactPath(dir, platform.homeDir)}
                          </span>
                        </button>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            )}
          </div>

          {/* Quick Terminal Pill */}
          <div className="popover-anchor" ref={termRef}>
            <button
              id="btn-quick-terminal"
              type="button"
              className="terminal-pill-btn"
              onClick={() => setTermMenuOpen((v) => !v)}
              aria-haspopup="menu"
              aria-expanded={termMenuOpen}
              title={dict.launchpad.terminalTitle}
            >
              <TerminalIcon size={13} />
              <span className="terminal-pill-text">{resolvedTerm}</span>
              <ChevronDownIcon size={12} />
            </button>

            {termMenuOpen && (
              <div className="popover-panel popover-menu align-right" role="menu">
                <div className="popover-section-title">{dict.launchpad.terminalTitle}</div>
                {terminals
                  .filter((t) => t.id !== "custom")
                  .map((term) => {
                    const selected = (activeTerminalId || "auto") === term.id;
                    return (
                      <button
                        key={term.id}
                        type="button"
                        role="menuitem"
                        className={`popover-item${selected ? " active" : ""}`}
                        disabled={!term.available}
                        onClick={() => {
                          onSelectTerminal(term.id);
                          setTermMenuOpen(false);
                        }}
                      >
                        <span className="popover-check">
                          {selected ? <CheckIcon size={13} /> : null}
                        </span>
                        <span className="popover-item-title">{term.label}</span>
                        {!term.available && (
                          <span className="popover-item-sub">{dict.settings.unavailable}</span>
                        )}
                      </button>
                    );
                  })}
                <div className="dropdown-sep" />
                <button
                  type="button"
                  role="menuitem"
                  className="popover-item"
                  onClick={() => {
                    setTermMenuOpen(false);
                    onOpenSettings();
                  }}
                >
                  <SlidersIcon size={13} />
                  <span className="popover-item-title">{dict.launchpad.terminalManageLink}</span>
                </button>
              </div>
            )}
          </div>
        </div>
      </div>
    </section>
  );
}
