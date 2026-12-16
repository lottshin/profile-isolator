import { useMemo, useState } from "react";
import type { CacheReport, EngineInfo, PlatformInfo } from "../../types/api";
import { useI18n } from "../../i18n";
import { compactPath, engineDisplayName, formatBytes } from "../../lib/format";
import { joinOsPath, profilesBasePlaceholder, sandboxCachePlaceholder } from "../../lib/platform";
import {
  ChevronRightIcon,
  EngineBrandIcon,
  FolderIcon,
  HardDriveIcon,
  LinkIcon,
  RefreshIcon,
  ShieldIcon,
  TrashIcon,
} from "../ui/Icons";

interface SessionsStorageViewProps {
  engines: EngineInfo[];
  platform: PlatformInfo;
  reportsByEngine: Record<string, CacheReport | null>;
  busy: boolean;
  sandboxRootInput: string;
  onSandboxRootInputChange: (v: string) => void;
  onPickSandboxRoot: () => void;
  onApplySandboxRoot: () => void;
  profilesBaseInput: string;
  onProfilesBaseInputChange: (v: string) => void;
  leaveLinks: boolean;
  onLeaveLinksChange: (v: boolean) => void;
  onPickProfilesBase: () => void;
  onApplyProfilesBase: () => void;
  onRefresh: () => void;
  onOpenPath: (path: string) => void;
  onShareAll: (engineKey: string) => void;
  onCleanOne: (engineKey: string, profileName: string) => void;
  onCleanAll: (engineKey: string) => void;
}

export function SessionsStorageView({
  engines,
  platform,
  reportsByEngine,
  busy,
  sandboxRootInput,
  onSandboxRootInputChange,
  onPickSandboxRoot,
  onApplySandboxRoot,
  profilesBaseInput,
  onProfilesBaseInputChange,
  leaveLinks,
  onLeaveLinksChange,
  onPickProfilesBase,
  onApplyProfilesBase,
  onRefresh,
  onOpenPath,
  onShareAll,
  onCleanOne,
  onCleanAll,
}: SessionsStorageViewProps) {
  const { dict, fmt } = useI18n();
  const [emptyExpanded, setEmptyExpanded] = useState(false);

  const linkWord =
    platform.linkKind === "junction"
      ? dict.storage.linkJunctionWord
      : dict.storage.linkSymlinkWord;

  // Organize CLIs with profiles first, collapsing empty CLIs into a compact disclosure
  const { activeEngines, emptyEngines } = useMemo(() => {
    const active: EngineInfo[] = [];
    const empty: EngineInfo[] = [];
    for (const eng of engines) {
      const report = reportsByEngine[eng.key];
      if (!report || report.profiles.length > 0) {
        active.push(eng);
      } else {
        empty.push(eng);
      }
    }
    return { activeEngines: active, emptyEngines: empty };
  }, [engines, reportsByEngine]);

  const trimmedMigrateDest = profilesBaseInput.trim();

  const renderEngineCard = (eng: EngineInfo) => {
    const report = reportsByEngine[eng.key];
    const maxBytes = Math.max(1, ...(report?.profiles.map((p) => p.localBytes) ?? [1]));
    const displayTitle = engineDisplayName(eng.key, eng.label);
    const supportsSessionShare = eng.sessionDirs.length > 0;

    return (
      <section key={eng.key} id={`storage-card-${eng.key}`} className="surface-card storage-engine-card">
        <div className="storage-card-head">
          <div className="storage-card-title-block">
            <div className="engine-section-title-group">
              <EngineBrandIcon engine={eng.key} size={17} />
              <h2 className="card-heading">{displayTitle}</h2>
              <span className="engine-count-pill tabular">{report?.profiles.length ?? 0}</span>
            </div>
            {report?.profilesRoot && (
              <button
                type="button"
                className="root-path-pill"
                onClick={() => onOpenPath(report.profilesRoot)}
                title={report.profilesRoot}
              >
                <FolderIcon size={11} />
                <span className="mono">
                  {compactPath(report.profilesRoot, platform.homeDir)}
                </span>
              </button>
            )}
          </div>

          <div className="storage-total-block">
            <span className="storage-total-label">{dict.storage.totalDisk}</span>
            <span className="storage-total-size tabular">
              {formatBytes(report?.totalLocalBytes ?? 0)}
            </span>
          </div>
        </div>

        <div className="storage-card-actions">
          {supportsSessionShare ? (
            <button
              id={`btn-share-all-${eng.key}`}
              type="button"
              className="btn btn-soft btn-sm"
              onClick={() => onShareAll(eng.key)}
              disabled={busy || !report || report.profiles.length === 0}
            >
              <LinkIcon size={13} />
              <span>{dict.storage.shareAllBtn}</span>
            </button>
          ) : (
            <span className="pill-badge">
              <ShieldIcon size={11} />
              <span>{dict.storage.isolatedEngineNote}</span>
            </span>
          )}
          <button
            id={`btn-clean-all-${eng.key}`}
            type="button"
            className="btn btn-soft btn-sm"
            onClick={() => onCleanAll(eng.key)}
            disabled={busy || !report || report.totalLocalBytes === 0}
          >
            <TrashIcon size={13} />
            <span>{dict.storage.cleanAllBtn}</span>
          </button>
        </div>

        <div className="storage-profile-list">
          {report && report.profiles.length > 0 ? (
            report.profiles.map((p) => {
              const pct = Math.min(100, Math.round((p.localBytes / maxBytes) * 100));
              const visibleEntries = p.entries
                .filter((e) => e.bytes > 0 || e.isJunction)
                .slice(0, 4);

              return (
                <div key={p.profile} className="storage-row">
                  <div className="storage-row-top">
                    <div className="storage-row-name-wrap">
                      <strong className="storage-row-name">{p.profile}</strong>
                      <span className="storage-row-size tabular mono">
                        {formatBytes(p.localBytes)}
                      </span>
                    </div>
                    <button
                      type="button"
                      className="btn btn-xs btn-ghost"
                      onClick={() => onCleanOne(eng.key, p.profile)}
                      disabled={busy || p.localBytes === 0}
                    >
                      {dict.storage.cleanBtn}
                    </button>
                  </div>

                  <div className="storage-bar-track">
                    <div
                      className={`storage-bar-fill ${eng.key}`}
                      style={{ width: `${p.localBytes > 0 ? Math.max(4, pct) : 0}%` }}
                    />
                  </div>

                  {visibleEntries.length > 0 && (
                    <div className="storage-chips">
                      {visibleEntries.map((entry) => {
                        const kindLabel = entry.linkKind ?? platform.linkKind;
                        return (
                          <span
                            key={entry.name}
                            className={`meta-chip mono${entry.isJunction ? " accent-soft" : ""}`}
                          >
                            {entry.isJunction
                              ? `${entry.name} → ${kindLabel}`
                              : `${entry.name} · ${formatBytes(entry.bytes)}`}
                          </span>
                        );
                      })}
                    </div>
                  )}
                </div>
              );
            })
          ) : (
            <p className="field-hint">{dict.storage.emptyProfiles}</p>
          )}
        </div>

        {(eng.supportsSandboxRelocate ?? eng.key === "codex") && (
          <div className="storage-subpanel">
            <div className="storage-subpanel-head">
              <h3 className="subpanel-title">{dict.storage.sandboxTitle}</h3>
              <p className="field-hint">{dict.storage.sandboxDesc}</p>
            </div>
            <div className="field">
              <label htmlFor="input-sandbox-root" className="field-label">
                {dict.storage.sandboxLabel}
              </label>
              <div className="input-row">
                <input
                  id="input-sandbox-root"
                  type="text"
                  className="input mono input-sm"
                  value={sandboxRootInput}
                  onChange={(e) => onSandboxRootInputChange(e.target.value)}
                  placeholder={sandboxCachePlaceholder(platform.os)}
                  disabled={busy}
                />
                <button
                  type="button"
                  className="btn btn-soft btn-sm"
                  onClick={onPickSandboxRoot}
                  disabled={busy}
                >
                  <FolderIcon size={13} />
                  <span>{dict.common.browse}</span>
                </button>
                <button
                  id="btn-apply-sandbox-root"
                  type="button"
                  className="btn btn-primary btn-sm"
                  onClick={onApplySandboxRoot}
                  disabled={busy}
                >
                  {dict.storage.applySandbox}
                </button>
              </div>
            </div>
          </div>
        )}
      </section>
    );
  };

  return (
    <div className="page-view">
      <header className="view-header">
        <h1 className="view-title">{dict.storage.title}</h1>
        <button
          id="btn-storage-refresh"
          type="button"
          className="btn btn-soft"
          onClick={onRefresh}
          disabled={busy}
        >
          <RefreshIcon size={14} />
          <span>{dict.storage.refresh}</span>
        </button>
      </header>

      {/* Active CLIs with Profiles */}
      {activeEngines.length > 0 && (
        <div className="storage-grid">{activeEngines.map(renderEngineCard)}</div>
      )}

      {/* Compact Collapsible Disclosure for Empty CLIs (zero visual clutter) */}
      {emptyEngines.length > 0 && (
        <div className="storage-empty-disclosure">
          <button
            type="button"
            className="storage-empty-toggle"
            aria-expanded={emptyExpanded}
            onClick={() => setEmptyExpanded((v) => !v)}
          >
            <span className={`disclosure-chevron${emptyExpanded ? " open" : ""}`}>
              <ChevronRightIcon size={14} />
            </span>
            <span className="storage-empty-toggle-title">
              {fmt(dict.storage.emptyEnginesToggle, { count: emptyEngines.length })}
            </span>
            <span className="storage-empty-icons" aria-hidden="true">
              {emptyEngines.map((eng) => (
                <EngineBrandIcon key={eng.key} engine={eng.key} size={13} />
              ))}
            </span>
          </button>

          {emptyExpanded && (
            <div className="storage-grid storage-empty-grid">
              {emptyEngines.map(renderEngineCard)}
            </div>
          )}
        </div>
      )}

      {/* Bottom Card: Move All Storage Roots Together with Live Directory Preview */}
      <section className="surface-card migrate-card">
        <div className="migrate-card-head">
          <div className="migrate-card-icon">
            <HardDriveIcon size={18} />
          </div>
          <div>
            <h2 className="card-heading">{dict.storage.migrateTitle}</h2>
            <p className="field-hint">{dict.storage.migrateDesc}</p>
          </div>
        </div>

        <div className="field">
          <label htmlFor="input-storage-base" className="field-label">
            {dict.storage.migrateLabel}
          </label>
          <div className="input-row">
            <input
              id="input-storage-base"
              type="text"
              className="input mono"
              value={profilesBaseInput}
              onChange={(e) => onProfilesBaseInputChange(e.target.value)}
              placeholder={profilesBasePlaceholder(platform.os)}
              disabled={busy}
            />
            <button
              type="button"
              className="btn btn-soft"
              onClick={onPickProfilesBase}
              disabled={busy}
            >
              <FolderIcon size={14} />
              <span>{dict.common.browse}</span>
            </button>
          </div>
        </div>

        {trimmedMigrateDest && engines.length > 0 && (
          <div className="migrate-preview">
            <span className="field-label">{dict.storage.migratePreviewLabel}</span>
            <div className="migrate-preview-grid">
              {engines.map((eng) => {
                const target = joinOsPath(trimmedMigrateDest, eng.profilesDirName, platform.pathSep);
                return (
                  <div key={eng.key} className="migrate-preview-item" title={target}>
                    <EngineBrandIcon engine={eng.key} size={13} />
                    <span className="mono">{compactPath(target, platform.homeDir)}</span>
                  </div>
                );
              })}
            </div>
          </div>
        )}

        <div className="migrate-card-foot">
          <label className="checkline">
            <input
              type="checkbox"
              checked={leaveLinks}
              onChange={(e) => onLeaveLinksChange(e.target.checked)}
              disabled={busy}
            />
            <span>{fmt(dict.storage.leaveLinks, { kind: linkWord })}</span>
          </label>

          <button
            id="btn-migrate-both-engines"
            type="button"
            className="btn btn-primary"
            onClick={onApplyProfilesBase}
            disabled={busy}
          >
            {dict.storage.migrateBtn}
          </button>
        </div>
      </section>
    </div>
  );
}
