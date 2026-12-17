import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from "react";
import type {
  BatchTestEntry,
  EngineInfo,
  InspectorFocusField,
  PlatformInfo,
  ProfileSummary,
} from "../../types/api";
import { useI18n } from "../../i18n";
import { isMissingKeyResult } from "../../hooks/useBatchTest";
import { compactPath, extractHost, folderLeafName } from "../../lib/format";
import {
  AlertIcon,
  CodeIcon,
  CopyIcon,
  EditIcon,
  EngineBrandIcon,
  FolderIcon,
  GripIcon,
  LinkIcon,
  MoreHorizontalIcon,
  PlayIcon,
  SlidersIcon,
  TerminalIcon,
  TrashIcon,
} from "../ui/Icons";

interface ProfileCardProps {
  engine: EngineInfo;
  profile: ProfileSummary;
  platform: PlatformInfo;
  workDir: string;
  sharedWorkDir: string;
  isSelected: boolean;
  isLaunching: boolean;
  isDragging: boolean;
  isDropTarget: boolean;
  dragDisabled: boolean;
  menuOpen: boolean;
  batchTest?: BatchTestEntry;
  onToggleMenu: () => void;
  onCloseMenu: () => void;
  onBeginDrag: (e: ReactPointerEvent) => void;
  onOpenInspector: (focusField?: InspectorFocusField) => void;
  onLaunchCli: () => void;
  onOpenTerminalOnly: () => void;
  onCopyEnvCommand: () => void;
  onPickWorkDir: () => void;
  onDuplicate: () => void;
  onShareSessions: () => void;
  onOpenFolder: () => void;
  onCopyUrl: (url: string) => void;
  onDelete: () => void;
}

export function ProfileCard({
  engine,
  profile,
  platform,
  workDir,
  sharedWorkDir,
  isSelected,
  isLaunching,
  isDragging,
  isDropTarget,
  dragDisabled,
  menuOpen,
  batchTest,
  onToggleMenu,
  onCloseMenu,
  onBeginDrag,
  onOpenInspector,
  onLaunchCli,
  onOpenTerminalOnly,
  onCopyEnvCommand,
  onPickWorkDir,
  onDuplicate,
  onShareSessions,
  onOpenFolder,
  onCopyUrl,
  onDelete,
}: ProfileCardProps) {
  const { dict, fmt } = useI18n();
  const [openUp, setOpenUp] = useState(false);
  const menuRef = useRef<HTMLDivElement | null>(null);

  // Auto-flip card ⋯ menu upward if near the bottom of the scroll viewport
  useLayoutEffect(() => {
    if (!menuOpen || !menuRef.current) {
      setOpenUp(false);
      return;
    }
    const anchorRect = menuRef.current.getBoundingClientRect();
    const scrollParent = menuRef.current.closest<HTMLElement>("[data-scroll]");
    const containerRect = scrollParent
      ? scrollParent.getBoundingClientRect()
      : { top: 0, bottom: window.innerHeight };

    const estimatedMenuHeight = 315;
    const spaceBelow = containerRect.bottom - anchorRect.bottom;
    const spaceAbove = anchorRect.top - containerRect.top;
    setOpenUp(spaceBelow < estimatedMenuHeight && spaceAbove > spaceBelow);
  }, [menuOpen]);

  // Close menu cleanly on outside click, Escape, or viewport scroll
  useEffect(() => {
    if (!menuOpen) return;
    const onDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        onCloseMenu();
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onCloseMenu();
      }
    };
    const onScroll = () => {
      onCloseMenu();
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey, true);
    window.addEventListener("scroll", onScroll, true);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey, true);
      window.removeEventListener("scroll", onScroll, true);
    };
  }, [menuOpen, onCloseMenu]);

  const host = extractHost(profile.baseUrl);
  const providerDisplay =
    profile.providerName && host && profile.providerName.toLowerCase() !== host.toLowerCase()
      ? `${profile.providerName} · ${host}`
      : host || profile.providerName || profile.provider || dict.launchpad.cardNoEndpoint;

  const effectiveShared = sharedWorkDir.trim();
  const effectiveDir = effectiveShared || workDir.trim();
  const dirLabel = effectiveDir ? folderLeafName(effectiveDir) : dict.launchpad.cardHomeDir;
  const dirTooltip = effectiveShared
    ? fmt(dict.launchpad.cardWorkDirSharedHint, {
        path: compactPath(effectiveShared, platform.homeDir),
      })
    : `${compactPath(effectiveDir, platform.homeDir) || platform.homeDir}\n${dict.launchpad.cardWorkDirClickHint}`;

  const sessionMode =
    profile.sessionMode ?? (profile.sessionsShared ? "shared" : "isolated");

  const sessionLabel =
    sessionMode === "project-view"
      ? dict.inspector.sessionModeProject
      : sessionMode === "shared"
        ? dict.inspector.sessionModeShared
        : dict.inspector.sessionModeIsolated;

  const missingWarning = !profile.hasConfig
    ? dict.launchpad.cardMissingConfig
    : !profile.hasAuth
      ? dict.launchpad.cardNeedsSetup
      : null;

  const supportsSessionShare = engine.sessionDirs.length > 0;

  return (
    <article
      data-profile-card={profile.name}
      data-engine={engine.key}
      className={[
        "profile-card",
        isSelected ? "selected" : "",
        isDragging ? "dragging" : "",
        isDropTarget ? "drop-target" : "",
        menuOpen ? "menu-open" : "",
      ]
        .filter(Boolean)
        .join(" ")}
    >
      {/* Card Top */}
      <div className="profile-card-head">
        <div
          className="profile-card-identity"
          onClick={() => onOpenInspector()}
          role="button"
          tabIndex={0}
          onKeyDown={(e) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              onOpenInspector();
            }
          }}
        >
          <EngineBrandIcon engine={engine.key} size={16} />
          <h3 className="profile-card-name" title={profile.name}>
            {profile.name}
          </h3>
          {profile.isActive && (
            <span className="active-pill" title={dict.launchpad.cardActiveTitle}>
              {dict.launchpad.cardActiveBadge}
            </span>
          )}
        </div>

        <div className="profile-card-tools">
          <button
            type="button"
            className="card-grip-btn"
            disabled={dragDisabled}
            title={dragDisabled ? dict.launchpad.dragDisabledFilter : dict.launchpad.dragTooltip}
            aria-label={`${dict.launchpad.dragTooltip}: ${profile.name}`}
            onPointerDown={(e) => {
              if (e.button !== 0) return;
              onBeginDrag(e);
            }}
            onClick={(e) => e.stopPropagation()}
          >
            <GripIcon size={11} />
          </button>

          <div className="popover-anchor" ref={menuRef}>
            <button
              type="button"
              className="card-more-btn"
              aria-haspopup="menu"
              aria-expanded={menuOpen}
              aria-label={`${dict.launchpad.cardMoreActions}: ${profile.name}`}
              onClick={(e) => {
                e.stopPropagation();
                onToggleMenu();
              }}
            >
              <MoreHorizontalIcon size={15} />
            </button>

            {menuOpen && (
              <div
                className={`popover-panel popover-menu align-right${openUp ? " open-up" : ""}`}
                role="menu"
                onClick={(e) => e.stopPropagation()}
              >
                <button
                  type="button"
                  role="menuitem"
                  className="popover-item"
                  onClick={() => {
                    onCloseMenu();
                    onOpenInspector();
                  }}
                >
                  <SlidersIcon size={13} />
                  <span className="popover-item-title">{dict.launchpad.cardConfigure}</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  className="popover-item"
                  onClick={() => {
                    onCloseMenu();
                    onOpenTerminalOnly();
                  }}
                >
                  <TerminalIcon size={13} />
                  <span className="popover-item-title">{dict.launchpad.cardOpenTerminal}</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  className="popover-item"
                  onClick={() => {
                    onCloseMenu();
                    onCopyEnvCommand();
                  }}
                >
                  <CodeIcon size={13} />
                  <span className="popover-item-title">{dict.launchpad.cardCopyEnvCmd}</span>
                </button>
                <div className="dropdown-sep" />
                <button
                  type="button"
                  role="menuitem"
                  className="popover-item"
                  onClick={() => {
                    onCloseMenu();
                    onOpenInspector("rename");
                  }}
                >
                  <EditIcon size={13} />
                  <span className="popover-item-title">{dict.launchpad.cardRename}</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  className="popover-item"
                  onClick={() => {
                    onCloseMenu();
                    onDuplicate();
                  }}
                >
                  <CopyIcon size={13} />
                  <span className="popover-item-title">{dict.launchpad.cardDuplicate}</span>
                </button>
                {supportsSessionShare && (
                  <button
                    type="button"
                    role="menuitem"
                    className="popover-item"
                    onClick={() => {
                      onCloseMenu();
                      onShareSessions();
                    }}
                  >
                    <LinkIcon size={13} />
                    <span className="popover-item-title">{dict.launchpad.cardShareSessions}</span>
                  </button>
                )}
                <button
                  type="button"
                  role="menuitem"
                  className="popover-item"
                  onClick={() => {
                    onCloseMenu();
                    onOpenFolder();
                  }}
                >
                  <FolderIcon size={13} />
                  <span className="popover-item-title">
                    {fmt(dict.launchpad.cardOpenFolder, { fm: platform.fileManagerLabel })}
                  </span>
                </button>
                <div className="dropdown-sep" />
                <button
                  type="button"
                  role="menuitem"
                  className="popover-item danger"
                  onClick={() => {
                    onCloseMenu();
                    onDelete();
                  }}
                >
                  <TrashIcon size={13} />
                  <span className="popover-item-title">{dict.launchpad.cardDelete}</span>
                </button>
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Card Body — click to open inspector */}
      <div className="profile-card-body" onClick={() => onOpenInspector()}>
        <div className="card-model-row">
          <span className="model-pill mono" title={profile.model || dict.launchpad.cardNoModel}>
            {profile.model || dict.launchpad.cardNoModel}
          </span>
          {batchTest && (() => {
            if (batchTest.status === "queued") {
              return (
                <span
                  className="pill-badge batch-pill queued"
                  title={dict.launchpad.batchQueued}
                  aria-label={dict.launchpad.batchQueued}
                >
                  <span className="batch-dot" aria-hidden="true" />
                </span>
              );
            }
            if (batchTest.status === "running") {
              return (
                <span
                  className="pill-badge batch-pill running"
                  title={dict.launchpad.batchRunning}
                  aria-label={dict.launchpad.batchRunning}
                >
                  <span className="spinner spinner-xs" aria-hidden="true" />
                </span>
              );
            }
            const res = batchTest.result;
            const tooltip = res?.message || batchTest.error || undefined;
            if (res?.ok) {
              return (
                <span className="pill-badge pill-ok batch-pill tabular" title={tooltip}>
                  {res.statusCode ?? "OK"} · {res.latencyMs}ms
                </span>
              );
            }
            if (res && isMissingKeyResult(res)) {
              return (
                <span className="pill-badge pill-warn batch-pill" title={tooltip}>
                  {dict.launchpad.batchMissingKey}
                </span>
              );
            }
            if (res && res.statusCode != null) {
              return (
                <span className="pill-badge pill-err batch-pill tabular" title={tooltip}>
                  {res.statusCode}
                </span>
              );
            }
            return (
              <span className="pill-badge pill-err batch-pill" title={tooltip}>
                {dict.launchpad.batchFailed}
              </span>
            );
          })()}
        </div>

        <div className="card-provider-row">
          <span className={profile.baseUrl ? "provider-text" : "provider-muted"}>
            {providerDisplay}
          </span>
          {profile.baseUrl && (
            <button
              type="button"
              className="provider-copy-icon-btn"
              title={fmt(dict.launchpad.cardClickToCopyUrl, { url: profile.baseUrl })}
              aria-label={fmt(dict.launchpad.cardClickToCopyUrl, { url: profile.baseUrl })}
              onClick={(e) => {
                e.stopPropagation();
                onCopyUrl(profile.baseUrl);
              }}
            >
              <CopyIcon size={12} />
            </button>
          )}
        </div>

        {profile.note?.trim() && (
          <p className="card-note-text" title={profile.note}>
            {profile.note}
          </p>
        )}

        <div className="card-meta-row">
          {/* Interactive WorkDir chip */}
          <button
            type="button"
            className={`meta-chip meta-chip-btn${effectiveShared ? " accent" : ""}`}
            title={dirTooltip}
            onClick={(e) => {
              e.stopPropagation();
              if (effectiveShared) {
                onOpenInspector();
              } else {
                onPickWorkDir();
              }
            }}
          >
            <FolderIcon size={11} />
            <span className="meta-chip-text">{dirLabel}</span>
            {effectiveShared && (
              <span className="meta-chip-suffix">· {dict.launchpad.cardSharedOverride}</span>
            )}
          </button>

          <span
            className={`meta-chip${
              sessionMode === "project-view"
                ? " accent-soft"
                : sessionMode === "shared"
                  ? " ok"
                  : ""
            }`}
          >
            <LinkIcon size={11} />
            <span>{sessionLabel}</span>
          </span>

          {(profile.extraEnvCount ?? 0) > 0 && (
            <span
              className="meta-chip mono tabular"
              title={fmt(dict.launchpad.cardExtraEnvTitle, { count: profile.extraEnvCount })}
            >
              {fmt(dict.launchpad.cardExtraEnv, { count: profile.extraEnvCount })}
            </span>
          )}

          {missingWarning && (
            <button
              type="button"
              className="meta-chip warn meta-chip-btn"
              title={dict.launchpad.cardNeedsSetupTitle}
              onClick={(e) => {
                e.stopPropagation();
                onOpenInspector("credentials");
              }}
            >
              <AlertIcon size={11} />
              <span>{missingWarning}</span>
            </button>
          )}
        </div>
      </div>

      {/* Card Footer */}
      <div className="profile-card-foot">
        <button
          type="button"
          className="btn btn-primary btn-card-launch"
          disabled={isLaunching}
          onClick={(e) => {
            e.stopPropagation();
            onLaunchCli();
          }}
        >
          {isLaunching ? <span className="spinner" aria-hidden="true" /> : <PlayIcon size={12} />}
          <span>{isLaunching ? dict.launchpad.cardLaunching : dict.launchpad.cardLaunch}</span>
        </button>

        <button
          type="button"
          className="btn btn-soft btn-card-config"
          onClick={(e) => {
            e.stopPropagation();
            onOpenInspector();
          }}
        >
          <span>{dict.launchpad.cardConfigure}</span>
        </button>
      </div>
    </article>
  );
}
