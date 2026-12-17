import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { BatchTestEntry, ConnectionTestResult, ProfileSummary } from "../types/api";
import { api } from "../lib/api";
import { formatInvokeError } from "../lib/format";

const BATCH_CONCURRENCY = 3;
const MISSING_KEY_RE =
  /api key.*(?:missing|not set|empty|required)|(?:missing|no)\s+api key/i;

export function batchTestKey(engineKey: string, profileName: string): string {
  return `${engineKey}:${profileName}`;
}

export function isMissingKeyResult(result: ConnectionTestResult): boolean {
  return !result.ok && result.statusCode === null && MISSING_KEY_RE.test(result.message);
}

export interface BatchTestSummary {
  ok: number;
  failed: number;
  missingKey: number;
  total: number;
}

/**
 * Returns only batch test entries belonging to profiles currently present in the given engine.
 */
export function filterBatchResultsForProfiles(
  results: Record<string, BatchTestEntry>,
  engineKey: string,
  profileNames: readonly string[]
): Record<string, BatchTestEntry> {
  const allowed = new Set(profileNames.map((name) => batchTestKey(engineKey, name)));
  const filtered: Record<string, BatchTestEntry> = {};
  for (const [k, entry] of Object.entries(results)) {
    if (allowed.has(k)) {
      filtered[k] = entry;
    }
  }
  return filtered;
}

/**
 * Counts completed batch connection test entries by outcome.
 */
export function summarizeBatchResults(results: Record<string, BatchTestEntry>): BatchTestSummary {
  let ok = 0;
  let failed = 0;
  let missingKey = 0;
  for (const entry of Object.values(results)) {
    if (entry.status !== "done") continue;
    if (entry.result?.ok) {
      ok += 1;
    } else if (entry.result && isMissingKeyResult(entry.result)) {
      missingKey += 1;
    } else {
      failed += 1;
    }
  }
  return { ok, failed, missingKey, total: ok + failed + missingKey };
}

export function useBatchTest(activeEngine: string, activeProfileNames?: readonly string[]) {
  const [results, setResults] = useState<Record<string, BatchTestEntry>>({});
  const [running, setRunning] = useState(false);
  const seqRef = useRef(0);
  const invalidatedKeysRef = useRef<Set<string>>(new Set());

  // Cancel in-flight runs and clear stale results whenever the active CLI engine switches or unmounts
  useEffect(() => {
    seqRef.current += 1;
    invalidatedKeysRef.current.clear();
    setResults({});
    setRunning(false);
    return () => {
      seqRef.current += 1;
    };
  }, [activeEngine]);

  const removeEntry = useCallback((engineKey: string, name: string) => {
    const targetKey = batchTestKey(engineKey, name);
    invalidatedKeysRef.current.add(targetKey);
    setResults((prev) => {
      if (!Object.hasOwn(prev, targetKey)) return prev;
      const next: Record<string, BatchTestEntry> = {};
      for (const [k, entry] of Object.entries(prev)) {
        if (k !== targetKey) next[k] = entry;
      }
      return next;
    });
  }, []);

  const pruneMissing = useCallback((engineKey: string, names: readonly string[]) => {
    const prefix = `${engineKey}:`;
    const allowed = new Set(names.map((name) => batchTestKey(engineKey, name)));
    setResults((prev) => {
      const next: Record<string, BatchTestEntry> = {};
      let changed = false;
      for (const [k, entry] of Object.entries(prev)) {
        if (k.startsWith(prefix) && !allowed.has(k)) {
          invalidatedKeysRef.current.add(k);
          changed = true;
          continue;
        }
        next[k] = entry;
      }
      return changed ? next : prev;
    });
  }, []);

  const activeNamesSig = activeProfileNames ? activeProfileNames.join("\0") : null;
  useEffect(() => {
    if (activeProfileNames) {
      pruneMissing(activeEngine, activeProfileNames);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeEngine, activeNamesSig, pruneMissing]);

  const startBatch = useCallback((engineKey: string, profiles: ProfileSummary[]) => {
    if (profiles.length === 0) return;
    const seq = ++seqRef.current;
    invalidatedKeysRef.current.clear();
    const initial: Record<string, BatchTestEntry> = {};
    for (const p of profiles) {
      initial[batchTestKey(engineKey, p.name)] = { status: "queued" };
    }
    setResults(initial);
    setRunning(true);

    let cursor = 0;
    const concurrency = Math.min(BATCH_CONCURRENCY, profiles.length);

    const runWorker = async () => {
      while (seqRef.current === seq) {
        const idx = cursor;
        cursor += 1;
        if (idx >= profiles.length) return;
        const profile = profiles[idx];
        const key = batchTestKey(engineKey, profile.name);
        if (invalidatedKeysRef.current.has(key)) continue;

        setResults((prev) =>
          seqRef.current === seq && !invalidatedKeysRef.current.has(key)
            ? { ...prev, [key]: { status: "running" } }
            : prev
        );

        try {
          const res = await api.testConnection({
            engine: engineKey,
            baseUrl: null,
            apiKey: null,
            model: profile.model || null,
            profileName: profile.name,
            authHeader: null,
          });
          if (seqRef.current !== seq || invalidatedKeysRef.current.has(key)) continue;
          setResults((prev) =>
            seqRef.current === seq && !invalidatedKeysRef.current.has(key)
              ? { ...prev, [key]: { status: "done", result: res } }
              : prev
          );
        } catch (err) {
          if (seqRef.current !== seq || invalidatedKeysRef.current.has(key)) continue;
          setResults((prev) =>
            seqRef.current === seq && !invalidatedKeysRef.current.has(key)
              ? { ...prev, [key]: { status: "done", error: formatInvokeError(err) } }
              : prev
          );
        }
      }
    };

    void Promise.all(Array.from({ length: concurrency }, () => runWorker())).then(() => {
      if (seqRef.current === seq) {
        setRunning(false);
      }
    });
  }, []);

  const cancelBatch = useCallback(() => {
    seqRef.current += 1;
    invalidatedKeysRef.current.clear();
    setResults((prev) => {
      const kept: Record<string, BatchTestEntry> = {};
      for (const [k, entry] of Object.entries(prev)) {
        if (entry.status === "done") {
          kept[k] = entry;
        }
      }
      return kept;
    });
    setRunning(false);
  }, []);

  const clearBatch = useCallback(() => {
    seqRef.current += 1;
    invalidatedKeysRef.current.clear();
    setResults({});
    setRunning(false);
  }, []);

  const total = useMemo(() => Object.keys(results).length, [results]);
  const completed = useMemo(
    () => Object.values(results).filter((entry) => entry.status === "done").length,
    [results]
  );

  return {
    results,
    running,
    completed,
    total,
    startBatch,
    cancelBatch,
    clearBatch,
    removeEntry,
    pruneMissing,
  };
}
