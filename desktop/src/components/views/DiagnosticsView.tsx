import { useMemo } from "react";
import type { CliStatus, EngineInfo, IsolationAudit, TerminalInfo } from "../../types/api";
import { useI18n } from "../../i18n";
import { engineDisplayName, engineShortName } from "../../lib/format";
import {
  ActivityIcon,
  AlertIcon,
  CheckIcon,
  CopyIcon,
  EngineBrandIcon,
  InfoIcon,
  RefreshIcon,
  ShieldIcon,
  TerminalIcon,
} from "../ui/Icons";

interface DiagnosticsViewProps {
  engines: EngineInfo[];
  cliStatuses: Record<string, CliStatus>;
  terminals: TerminalInfo[];
  isolationAudit: IsolationAudit | null;
  doctorEngineKey: string;
  onDoctorEngineChange: (engineKey: string) => void;
  doctorReport: string;
  refreshing: boolean;
  refreshingCliKey: string | null;
  onRefreshAll: () => void;
  onRefreshCli: (engineKey: string) => void;
  onCopyText: (text: string) => void;
  onOpenSettings: () => void;
}

export function DiagnosticsView({
  engines,
  cliStatuses,
  terminals,
  isolationAudit,
  doctorEngineKey,
  onDoctorEngineChange,
  doctorReport,
  refreshing,
  refreshingCliKey,
  onRefreshAll,
  onRefreshCli,
  onCopyText,
  onOpenSettings,
}: DiagnosticsViewProps) {
  const { dict, fmt } = useI18n();

  const detectedTerminals = terminals.filter((t) => t.id !== "auto" && t.id !== "custom");

  const groupedEnvVars = useMemo(() => {
    const map = new Map<string, string[]>();
    for (const item of isolationAudit?.conflictingEnvVars ?? []) {
      const list = map.get(item.name) ?? [];
      if (!list.includes(item.engine)) list.push(item.engine);
      map.set(item.name, list);
    }
    return Array.from(map.entries()).map(([name, affectedEngines]) => ({
      name,
      affectedEngines,
    }));
  }, [isolationAudit]);

  const categoryLabel = (category: string): string => {
    switch (category) {
      case "env_conflict":
        return dict.diagnostics.catEnvConflict;
      case "keyring":
        return dict.diagnostics.catKeyring;
      case "cross_volume":
        return dict.diagnostics.catCrossVolume;
      case "project_override":
        return dict.diagnostics.catProjectOverride;
      case "gitignore":
        return dict.diagnostics.catGitignore;
      default:
        return category;
    }
  };

  const scrubEnabled = isolationAudit?.scrubEnabled ?? true;
  const findings = isolationAudit?.findings ?? [];

  return (
    <div className="page-view">
      <header className="view-header">
        <h1 className="view-title">{dict.diagnostics.title}</h1>
        <button
          id="btn-diagnostics-refresh"
          type="button"
          className="btn btn-soft"
          onClick={onRefreshAll}
          disabled={refreshing}
        >
          <RefreshIcon size={14} className={refreshing ? "spin-icon" : ""} />
          <span>{dict.diagnostics.refreshAll}</span>
        </button>
      </header>

      {/* Isolation Health Audit Card */}
      <section className="diag-section">
        <div className="diag-report-head">
          <h2 className="section-label isolation-section-label">
            <ShieldIcon size={13} />
            <span>{dict.diagnostics.isolationSectionTitle}</span>
          </h2>

          {scrubEnabled ? (
            <span id="diag-scrub-badge" className="pill-badge pill-ok">
              <CheckIcon size={11} />
              <span>{dict.diagnostics.scrubOn}</span>
            </span>
          ) : (
            <button
              id="diag-scrub-badge"
              type="button"
              className="pill-badge pill-warn pill-badge-btn"
              onClick={onOpenSettings}
              title={dict.diagnostics.scrubOffAction}
            >
              <AlertIcon size={11} />
              <span>{dict.diagnostics.scrubOff}</span>
              <span className="pill-badge-action">{dict.diagnostics.openSettingsLink} →</span>
            </button>
          )}
        </div>

        <div id="isolation-health-card" className="surface-card isolation-health-card">

          <div className="isolation-block">
            <span className="field-label">{dict.diagnostics.conflictingEnvTitle}</span>
            {groupedEnvVars.length > 0 ? (
              <div className="env-chip-row">
                {groupedEnvVars.map(({ name, affectedEngines }) => (
                  <span
                    key={name}
                    className={`env-var-chip mono${scrubEnabled ? "" : " warn"}`}
                    title={affectedEngines.join(", ")}
                  >
                    {name}
                  </span>
                ))}
              </div>
            ) : (
              <div className="isolation-clean-row">
                <CheckIcon size={13} />
                <span>{dict.diagnostics.noConflictingEnv}</span>
              </div>
            )}
          </div>

          <div className="isolation-block">
            <span className="field-label">{dict.diagnostics.findingsTitle}</span>
            {findings.length > 0 ? (
              <div className="isolation-findings-list">
                {findings.map((finding, idx) => {
                  const isWarn = finding.severity === "warn";
                  const showEngineTag = Boolean(finding.engine && finding.engine !== "all");
                  return (
                    <div
                      key={`${finding.category}-${finding.engine}-${idx}`}
                      className={`isolation-finding-row ${isWarn ? "warn" : "info"}`}
                    >
                      <div className="isolation-finding-top">
                        <span className={`pill-badge ${isWarn ? "pill-warn" : "pill-accent"}`}>
                          {isWarn ? <AlertIcon size={11} /> : <InfoIcon size={11} />}
                          <span>
                            {isWarn ? dict.diagnostics.severityWarn : dict.diagnostics.severityInfo}
                          </span>
                        </span>
                        <span className="pill-badge">{categoryLabel(finding.category)}</span>
                        {showEngineTag && (
                          <span className="pill-badge">
                            <EngineBrandIcon engine={finding.engine} size={11} />
                            <span>{engineShortName(finding.engine, finding.engine)}</span>
                          </span>
                        )}
                        <strong className="isolation-finding-title">{finding.title}</strong>
                      </div>
                      <p className="isolation-finding-detail">{finding.detail}</p>
                    </div>
                  );
                })}
              </div>
            ) : (
              <div className="isolation-clean-row">
                <CheckIcon size={13} />
                <span>{dict.diagnostics.noFindings}</span>
              </div>
            )}
          </div>
        </div>
      </section>

      {/* CLI Availability Cards with Official Brand Icons & Per-CLI Refresh */}
      <section className="diag-section">
        <h2 className="section-label">{dict.diagnostics.cliSectionTitle}</h2>
        <div className="cli-cards-grid">
          {engines.map((eng) => {
            const status = cliStatuses[eng.key];
            const available = status ? status.available : false;
            const displayTitle = engineDisplayName(eng.key, eng.label);
            const isCardRefreshing = refreshing || refreshingCliKey === eng.key;
            const isActiveDoctor = doctorEngineKey === eng.key;
            const envVarsDisplay = eng.extraEnvVars?.length
              ? `${eng.homeEnv} + ${eng.extraEnvVars.join(" + ")}`
              : eng.homeEnv;

            return (
              <article
                key={eng.key}
                className={`surface-card cli-card${isActiveDoctor ? " cli-card-focused" : ""}`}
              >
                <div className="cli-card-head">
                  <div className="engine-section-title-group">
                    <EngineBrandIcon engine={eng.key} size={18} />
                    <h3 className="card-heading">{displayTitle}</h3>
                  </div>

                  <div className="cli-card-head-right">
                    <span className={`pill-badge ${available ? "pill-ok" : "pill-warn"}`}>
                      {available ? dict.diagnostics.cliReady : dict.diagnostics.cliMissing}
                    </span>
                    <button
                      type="button"
                      className="btn-icon-ghost cli-refresh-btn"
                      onClick={() => onRefreshCli(eng.key)}
                      disabled={isCardRefreshing}
                      title={fmt(dict.diagnostics.refreshCli, { engine: displayTitle })}
                      aria-label={fmt(dict.diagnostics.refreshCli, { engine: displayTitle })}
                    >
                      <RefreshIcon size={13} className={isCardRefreshing ? "spin-icon" : ""} />
                    </button>
                  </div>
                </div>

                <div className="kv-compact">
                  <span className="kv-k">{dict.diagnostics.cliVersion}</span>
                  <span className="kv-v mono">{status?.version || "—"}</span>

                  <span className="kv-k">{dict.diagnostics.cliEnvVar}</span>
                  <span className="kv-v mono cli-env-val" title={envVarsDisplay}>
                    {envVarsDisplay}
                  </span>

                  <span className="kv-k">{dict.diagnostics.cliPath}</span>
                  <span className="kv-v mono cli-path-val">
                    {status?.resolvedPath ? (
                      <button
                        type="button"
                        className="inline-copy-path"
                        onClick={() => onCopyText(status.resolvedPath!)}
                        title={dict.common.copy}
                      >
                        <span>{status.resolvedPath}</span>
                        <CopyIcon size={11} />
                      </button>
                    ) : (
                      "—"
                    )}
                  </span>
                </div>

                <div className="cli-card-foot">
                  <button
                    type="button"
                    className={`btn btn-xs${isActiveDoctor ? " btn-soft active" : " btn-ghost"}`}
                    onClick={() => onDoctorEngineChange(eng.key)}
                  >
                    <ActivityIcon size={12} />
                    <span>{dict.diagnostics.inspectDoctor}</span>
                  </button>
                </div>
              </article>
            );
          })}
        </div>
      </section>

      {/* Detected Terminal Emulators */}
      <section className="diag-section">
        <h2 className="section-label">{dict.diagnostics.terminalsSectionTitle}</h2>
        <div className="surface-card terminal-list-card">
          {detectedTerminals.map((term) => (
            <div key={term.id} className={`terminal-item${term.available ? "" : " unavailable"}`}>
              <div className="terminal-item-left">
                <span className="terminal-item-icon">
                  <TerminalIcon size={14} />
                </span>
                <div className="terminal-item-copy">
                  <span className="terminal-item-name">{term.label}</span>
                  <span className="terminal-item-path mono">
                    {term.path || dict.common.none}
                  </span>
                </div>
              </div>
              <div className="terminal-item-badges">
                {term.isDefault && (
                  <span className="pill-badge pill-accent">{dict.diagnostics.terminalDefault}</span>
                )}
                <span className={`pill-badge ${term.available ? "pill-ok" : ""}`}>
                  {term.available ? (
                    <>
                      <CheckIcon size={11} />
                      <span>{dict.diagnostics.terminalAvailable}</span>
                    </>
                  ) : (
                    <span>{dict.diagnostics.terminalUnavailable}</span>
                  )}
                </span>
              </div>
            </div>
          ))}
        </div>
      </section>

      {/* Isolation & Doctor Report */}
      <section className="diag-section">
        <div className="diag-report-head">
          <h2 className="section-label">{dict.diagnostics.doctorSectionTitle}</h2>
          <div className="diag-report-controls">
            <div className="segmented-control compact doctor-engine-tabs" role="tablist">
              {engines.map((eng) => (
                <button
                  key={eng.key}
                  id={`doctor-engine-${eng.key}`}
                  type="button"
                  role="tab"
                  aria-selected={doctorEngineKey === eng.key}
                  className={`segmented-btn${doctorEngineKey === eng.key ? " active" : ""}`}
                  onClick={() => onDoctorEngineChange(eng.key)}
                >
                  <EngineBrandIcon engine={eng.key} size={13} />
                  <span>{engineShortName(eng.key, eng.label)}</span>
                </button>
              ))}
            </div>

            <button
              id="btn-copy-doctor"
              type="button"
              className="btn btn-soft btn-sm"
              onClick={() => onCopyText(doctorReport)}
              disabled={!doctorReport}
            >
              <CopyIcon size={13} />
              <span>{dict.diagnostics.doctorCopy}</span>
            </button>
          </div>
        </div>

        <pre className="doctor-console" data-scroll="">
          {doctorReport || dict.diagnostics.doctorEmpty}
        </pre>
      </section>
    </div>
  );
}
