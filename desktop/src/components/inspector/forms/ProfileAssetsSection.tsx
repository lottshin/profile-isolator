import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type {
  ConfirmOptions,
  EngineInfo,
  McpServerEntry,
  McpSourceInfo,
  PlatformInfo,
  ProfileAssetsStatus,
  ProfileSummary,
  ToastMessage,
} from "../../../types/api";
import { useI18n } from "../../../i18n";
import { api } from "../../../lib/api";
import { compactPath, formatInvokeError } from "../../../lib/format";
import {
  AlertIcon,
  ChevronRightIcon,
  DownloadIcon,
  ShieldIcon,
  TrashIcon,
} from "../../ui/Icons";

interface ProfileAssetsSectionProps {
  engine: EngineInfo;
  profile: ProfileSummary;
  platform: PlatformInfo;
  reloadNonce: number;
  configDirty: boolean;
  onReloadConfig: () => void;
  disabled?: boolean;
  onFlash: (kind: ToastMessage["kind"], text: string, ms?: number) => void;
  requestConfirm: (options: ConfirmOptions, onConfirm: () => Promise<void>) => void;
}

function sourceKey(source: McpSourceInfo): string {
  return source.kind === "default" ? "default" : `profile:${source.profile ?? ""}`;
}

export function ProfileAssetsSection({
  engine,
  profile,
  platform,
  reloadNonce,
  configDirty,
  onReloadConfig,
  disabled = false,
  onFlash,
  requestConfirm,
}: ProfileAssetsSectionProps) {
  const { dict, fmt } = useI18n();
  const [assets, setAssets] = useState<ProfileAssetsStatus | null>(null);
  const [loading, setLoading] = useState(false);
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [selectedSourceKey, setSelectedSourceKey] = useState("");
  const [pickerOpen, setPickerOpen] = useState(false);
  const [selectedServers, setSelectedServers] = useState<Record<string, boolean>>({});

  const loadSeqRef = useRef(0);
  const lastIdentityRef = useRef("");

  const touchesPrimary = assets
    ? assets.mcpConfigFile.replace(/\\/g, "/") === engine.primaryFile.replace(/\\/g, "/")
    : engine.key !== "claude";
  const mcpDirtyBlocked = configDirty && touchesPrimary;

  const configDirtyRef = useRef(configDirty);
  configDirtyRef.current = configDirty;
  const touchesPrimaryRef = useRef(touchesPrimary);
  touchesPrimaryRef.current = touchesPrimary;

  const pickDefaultSource = useCallback((status: ProfileAssetsStatus, currentKey: string) => {
    const nonEmpty = status.mcpSources.filter((s) => s.servers.length > 0);
    if (nonEmpty.length === 0) return "";
    if (currentKey && nonEmpty.some((s) => sourceKey(s) === currentKey)) {
      return currentKey;
    }
    return sourceKey(nonEmpty[0]);
  }, []);

  useEffect(() => {
    const identity = `${engine.key}:${profile.name}`;
    const switched = identity !== lastIdentityRef.current;
    lastIdentityRef.current = identity;

    const seq = ++loadSeqRef.current;
    setBusyKey(null);
    if (switched) {
      setAssets(null);
      setSelectedSourceKey("");
      setPickerOpen(false);
      setSelectedServers({});
      setLoading(true);
    }

    void api
      .getProfileAssets(engine.key, profile.name)
      .then((res) => {
        if (seq !== loadSeqRef.current) return;
        setAssets(res);
        setSelectedSourceKey((prev) => pickDefaultSource(res, switched ? "" : prev));
      })
      .catch((err) => {
        if (seq !== loadSeqRef.current) return;
        onFlash("error", formatInvokeError(err));
      })
      .finally(() => {
        if (seq === loadSeqRef.current) {
          setLoading(false);
        }
      });

    return () => {
      loadSeqRef.current += 1;
    };
  }, [engine.key, profile.name, reloadNonce, pickDefaultSource, onFlash]);

  const nonEmptySources = useMemo(
    () => (assets?.mcpSources ?? []).filter((s) => s.servers.length > 0),
    [assets]
  );

  const activeSource = useMemo(
    () =>
      nonEmptySources.find((s) => sourceKey(s) === selectedSourceKey) ??
      nonEmptySources[0] ??
      null,
    [nonEmptySources, selectedSourceKey]
  );

  const activeSourceSig = activeSource
    ? `${activeSource.kind}:${activeSource.profile ?? ""}:${activeSource.servers
        .map((s) => s.name)
        .join("\0")}`
    : "";

  // Reset per-server selection (defaulting to all checked) only when the chosen source or its server list changes
  useEffect(() => {
    if (!activeSource) {
      setSelectedServers({});
      return;
    }
    const next: Record<string, boolean> = {};
    for (const srv of activeSource.servers) {
      next[srv.name] = true;
    }
    setSelectedServers(next);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeSourceSig]);

  const maybeSyncOpenConfig = (status: ProfileAssetsStatus, flashedOk = false) => {
    const statusTouchesPrimary =
      status.mcpConfigFile.replace(/\\/g, "/") === engine.primaryFile.replace(/\\/g, "/");
    if (!statusTouchesPrimary) return;
    if (!configDirtyRef.current) {
      onReloadConfig();
    } else if (!flashedOk) {
      onFlash("warn", dict.inspector.assetsMcpDirtyWarn, 4200);
    }
  };

  const handleSetInstructionMode = async (shared: boolean) => {
    if (!assets || disabled || busyKey !== null) return;
    const isCurrentlyShared = assets.instruction.mode === "shared";
    if (shared === isCurrentlyShared) return;

    const seq = loadSeqRef.current;
    setBusyKey("instruction");
    try {
      const updated = await api.setInstructionShared(engine.key, profile.name, shared);
      if (seq !== loadSeqRef.current) return;
      setAssets(updated);
      onFlash(
        "ok",
        fmt(
          shared
            ? dict.inspector.assetsInstructionSavedShared
            : dict.inspector.assetsInstructionSavedIsolated,
          { file: updated.instruction.fileName }
        )
      );
    } catch (err) {
      if (seq !== loadSeqRef.current) return;
      onFlash("error", formatInvokeError(err));
    } finally {
      if (seq === loadSeqRef.current) {
        setBusyKey(null);
      }
    }
  };

  const handleToggleMcp = async (server: McpServerEntry) => {
    if (
      !assets ||
      !assets.supportsMcpToggle ||
      disabled ||
      busyKey !== null ||
      (configDirtyRef.current && touchesPrimaryRef.current)
    ) {
      return;
    }
    const seq = loadSeqRef.current;
    const key = `toggle:${server.name}`;
    setBusyKey(key);
    try {
      const updated = await api.toggleMcpServer(
        engine.key,
        profile.name,
        server.name,
        !server.enabled
      );
      if (seq !== loadSeqRef.current) return;
      setAssets(updated);
      maybeSyncOpenConfig(updated, false);
    } catch (err) {
      if (seq !== loadSeqRef.current) return;
      onFlash("error", formatInvokeError(err));
    } finally {
      if (seq === loadSeqRef.current) {
        setBusyKey(null);
      }
    }
  };

  const handleRemoveMcp = (server: McpServerEntry) => {
    if (
      !assets ||
      disabled ||
      busyKey !== null ||
      (configDirtyRef.current && touchesPrimaryRef.current)
    ) {
      return;
    }
    const seq = loadSeqRef.current;
    const configFile = assets.mcpConfigFile;
    const engineKey = engine.key;
    const profileName = profile.name;
    requestConfirm(
      {
        title: fmt(dict.inspector.assetsMcpRemoveTitle, { name: server.name }),
        message: fmt(dict.inspector.assetsMcpRemoveMsg, {
          name: server.name,
          file: configFile,
        }),
        confirmLabel: dict.inspector.assetsMcpRemoveBtn,
        cancelLabel: dict.common.cancel,
        danger: true,
      },
      async () => {
        if (seq !== loadSeqRef.current) return;
        if (configDirtyRef.current && touchesPrimaryRef.current) {
          onFlash("warn", dict.inspector.assetsMcpDirtyWarn, 4200);
          return;
        }
        setBusyKey(`remove:${server.name}`);
        try {
          const updated = await api.removeMcpServer(engineKey, profileName, server.name);
          if (seq !== loadSeqRef.current) return;
          setAssets(updated);
          setSelectedSourceKey((prev) => pickDefaultSource(updated, prev));
          onFlash("ok", fmt(dict.inspector.assetsMcpRemovedToast, { name: server.name }));
          maybeSyncOpenConfig(updated, true);
        } catch (err) {
          if (seq !== loadSeqRef.current) return;
          onFlash("error", formatInvokeError(err));
        } finally {
          if (seq === loadSeqRef.current) {
            setBusyKey(null);
          }
        }
      }
    );
  };

  const chosenServerNames = useMemo(() => {
    if (!activeSource) return [];
    return activeSource.servers
      .filter((s) => selectedServers[s.name] !== false)
      .map((s) => s.name);
  }, [activeSource, selectedServers]);

  const handleSyncMcp = async () => {
    if (
      !assets ||
      !activeSource ||
      disabled ||
      busyKey !== null ||
      (configDirtyRef.current && touchesPrimaryRef.current)
    ) {
      return;
    }
    if (chosenServerNames.length === 0) return;

    const seq = loadSeqRef.current;
    const allSelected = chosenServerNames.length === activeSource.servers.length;
    setBusyKey("sync");
    try {
      const res = await api.syncMcpServers(
        engine.key,
        profile.name,
        activeSource.kind,
        activeSource.profile,
        allSelected ? null : chosenServerNames
      );
      if (seq !== loadSeqRef.current) return;
      setAssets(res.status);
      setSelectedSourceKey((prev) => pickDefaultSource(res.status, prev));
      setPickerOpen(false);
      onFlash(
        "ok",
        fmt(dict.inspector.assetsMcpSyncToast, {
          added: res.added,
          updated: res.updated,
        })
      );
      maybeSyncOpenConfig(res.status, true);
    } catch (err) {
      if (seq !== loadSeqRef.current) return;
      onFlash("error", formatInvokeError(err));
    } finally {
      if (seq === loadSeqRef.current) {
        setBusyKey(null);
      }
    }
  };

  const inst = assets?.instruction;
  const instStatusLabel =
    inst?.mode === "shared"
      ? dict.inspector.assetsStatusShared
      : inst?.mode === "isolated"
        ? dict.inspector.assetsStatusIsolated
        : dict.inspector.assetsStatusMissing;
  const instStatusClass =
    inst?.mode === "shared" ? "pill-ok" : inst?.mode === "isolated" ? "pill-accent" : "";

  const controlsDisabled = disabled || busyKey !== null;
  const mcpControlsDisabled = controlsDisabled || mcpDirtyBlocked;

  return (
    <section className="inspector-section" aria-label={dict.inspector.assetsTitle}>
      <div className="inspector-section-head">
        <h3 className="inspector-section-title">{dict.inspector.assetsTitle}</h3>
      </div>

      {loading && !assets ? (
        <div className="assets-loading" role="status" aria-busy="true">
          <span className="spinner" aria-hidden="true" />
        </div>
      ) : !assets || !inst ? null : (
        <div className="assets-stack">
          {/* Global Instructions Sub-Block */}
          <div className="session-compact-card assets-subcard">
            <div className="assets-subcard-head">
              <div className="assets-subcard-title-group">
                <span className="assets-subcard-title">
                  {dict.inspector.assetsInstructionsTitle}
                </span>
                <code className="inline-code-pill mono">{inst.fileName}</code>
              </div>
              <span className={`pill-badge ${instStatusClass}`}>{instStatusLabel}</span>
            </div>

            <div
              className="segmented-control full-width compact"
              role="radiogroup"
              aria-label={dict.inspector.assetsInstructionsTitle}
            >
              <button
                id="btn-instruction-isolated"
                type="button"
                role="radio"
                aria-checked={inst.mode !== "shared"}
                className={`segmented-btn${inst.mode !== "shared" ? " active" : ""}`}
                disabled={controlsDisabled}
                onClick={() => void handleSetInstructionMode(false)}
              >
                <span>{dict.inspector.assetsModeIsolated}</span>
              </button>
              <button
                id="btn-instruction-shared"
                type="button"
                role="radio"
                aria-checked={inst.mode === "shared"}
                className={`segmented-btn${inst.mode === "shared" ? " active" : ""}`}
                disabled={controlsDisabled}
                onClick={() => void handleSetInstructionMode(true)}
              >
                <span>{dict.inspector.assetsModeShared}</span>
              </button>
            </div>

            <div className="kv-compact">
              <span className="kv-k">
                {inst.mode === "shared"
                  ? dict.inspector.assetsPathDefault
                  : dict.inspector.assetsPathProfile}
              </span>
              <span
                className="kv-v mono"
                title={inst.mode === "shared" ? inst.defaultPath : inst.profilePath}
              >
                {compactPath(
                  inst.mode === "shared" ? inst.defaultPath : inst.profilePath,
                  platform.homeDir
                )}
              </span>
            </div>

            {inst.mode !== "shared" && (
              <p className="field-hint assets-micro-hint">
                {dict.inspector.assetsInstructionBackupHint}
              </p>
            )}
          </div>

          {/* MCP Servers Sub-Block */}
          <div className="session-compact-card assets-subcard">
            <div className="assets-subcard-head">
              <div className="assets-subcard-title-group">
                <span className="assets-subcard-title">{dict.inspector.assetsMcpTitle}</span>
                <code className="inline-code-pill mono">
                  {assets.mcpConfigFile} · {assets.mcpSectionKey}
                </code>
              </div>
              {assets.mcpServers.length > 0 && (
                <span className="pill-badge tabular">{assets.mcpServers.length}</span>
              )}
            </div>

            <p className="sqlite-note assets-isolation-note">
              <ShieldIcon size={12} />
              <span>{dict.inspector.assetsMcpIsolationHint}</span>
            </p>

            {assets.mcpParseError && (
              <div className="inline-callout warn compact" role="alert">
                <AlertIcon size={13} />
                <span>{assets.mcpParseError}</span>
              </div>
            )}

            {mcpDirtyBlocked && (
              <div className="inline-callout warn compact" role="status">
                <AlertIcon size={13} />
                <span>{dict.inspector.assetsMcpDirtyWarn}</span>
              </div>
            )}

            {assets.mcpServers.length === 0 ? (
              <p className="field-hint">{dict.inspector.assetsMcpEmpty}</p>
            ) : (
              <ul className="mcp-server-list">
                {assets.mcpServers.map((srv) => (
                  <li
                    key={srv.name}
                    className={`mcp-server-row${srv.enabled ? "" : " disabled"}`}
                  >
                    <div className="mcp-server-info">
                      <div className="mcp-server-top">
                        <span className="mcp-server-name mono" title={srv.name}>
                          {srv.name}
                        </span>
                        <span className="pill-badge mcp-transport-pill mono">
                          {srv.transport}
                        </span>
                      </div>
                      {srv.detail && (
                        <span className="mcp-server-detail mono" title={srv.detail}>
                          {srv.detail}
                        </span>
                      )}
                    </div>

                    <div className="mcp-server-actions">
                      {assets.supportsMcpToggle && (
                        <button
                          type="button"
                          role="switch"
                          aria-checked={srv.enabled}
                          aria-label={fmt(dict.inspector.assetsMcpToggleLabel, {
                            name: srv.name,
                          })}
                          className={`toggle-switch toggle-switch-sm${srv.enabled ? " on" : ""}`}
                          disabled={mcpControlsDisabled}
                          onClick={() => void handleToggleMcp(srv)}
                        >
                          <span className="toggle-switch-thumb" aria-hidden="true" />
                        </button>
                      )}
                      <button
                        type="button"
                        className="btn-icon-ghost danger mcp-remove-btn"
                        disabled={mcpControlsDisabled}
                        onClick={() => handleRemoveMcp(srv)}
                        title={dict.inspector.assetsMcpRemoveBtn}
                        aria-label={dict.inspector.assetsMcpRemoveBtn}
                      >
                        <TrashIcon size={13} />
                      </button>
                    </div>
                  </li>
                ))}
              </ul>
            )}

            {/* Import / Sync Row */}
            <div className="mcp-sync-block">
              {nonEmptySources.length === 0 || !activeSource ? (
                <p className="field-hint">{dict.inspector.assetsMcpNoSources}</p>
              ) : (
                <>
                  <div className="mcp-sync-row">
                    <select
                      id="select-mcp-source"
                      className="select input-sm mcp-source-select"
                      aria-label={dict.inspector.assetsMcpSourceLabel}
                      value={sourceKey(activeSource)}
                      onChange={(e) => {
                        setSelectedSourceKey(e.target.value);
                        setSelectedServers({});
                        setPickerOpen(false);
                      }}
                      disabled={mcpControlsDisabled}
                    >
                      {nonEmptySources.map((src) => (
                        <option key={sourceKey(src)} value={sourceKey(src)}>
                          {src.label} ({src.servers.length})
                        </option>
                      ))}
                    </select>

                    <button
                      type="button"
                      className="btn btn-soft btn-sm mcp-select-btn"
                      aria-expanded={pickerOpen}
                      disabled={mcpControlsDisabled}
                      onClick={() => setPickerOpen((v) => !v)}
                    >
                      <span className={`disclosure-chevron${pickerOpen ? " open" : ""}`}>
                        <ChevronRightIcon size={12} />
                      </span>
                      <span>
                        {chosenServerNames.length === activeSource.servers.length
                          ? dict.inspector.assetsMcpSelectServers
                          : fmt(dict.inspector.assetsMcpSelectCount, {
                              selected: chosenServerNames.length,
                              total: activeSource.servers.length,
                            })}
                      </span>
                    </button>

                    <button
                      id="btn-mcp-sync"
                      type="button"
                      className="btn btn-primary btn-sm"
                      disabled={mcpControlsDisabled || chosenServerNames.length === 0}
                      onClick={() => void handleSyncMcp()}
                    >
                      {busyKey === "sync" ? (
                        <span className="spinner spinner-xs" aria-hidden="true" />
                      ) : (
                        <DownloadIcon size={12} />
                      )}
                      <span>
                        {busyKey === "sync"
                          ? dict.inspector.assetsMcpSyncingBtn
                          : dict.inspector.assetsMcpSyncBtn}
                      </span>
                    </button>
                  </div>

                  {pickerOpen && (
                    <div className="mcp-picker-list">
                      {activeSource.servers.map((srv) => {
                        const checked = selectedServers[srv.name] !== false;
                        return (
                          <label key={srv.name} className="checkline mcp-picker-item">
                            <input
                              type="checkbox"
                              checked={checked}
                              disabled={mcpControlsDisabled}
                              onChange={(e) =>
                                setSelectedServers((prev) => ({
                                  ...prev,
                                  [srv.name]: e.target.checked,
                                }))
                              }
                            />
                            <span className="mono mcp-picker-name">{srv.name}</span>
                            <span className="mcp-picker-transport mono">{srv.transport}</span>
                          </label>
                        );
                      })}
                    </div>
                  )}
                </>
              )}
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
