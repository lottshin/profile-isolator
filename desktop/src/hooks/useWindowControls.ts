import { useCallback, useEffect, useState } from "react";
import { isTauriRuntime } from "../lib/api";

export function useWindowControls() {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    let mounted = true;
    void (async () => {
      try {
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        const win = getCurrentWindow();
        const isMax = await win.isMaximized();
        if (mounted) setMaximized(isMax);
        unlisten = await win.onResized(async () => {
          try {
            const next = await win.isMaximized();
            if (mounted) setMaximized(next);
          } catch {
            /* ignore */
          }
        });
      } catch {
        /* ignore outside Tauri */
      }
    })();
    return () => {
      mounted = false;
      unlisten?.();
    };
  }, []);

  const minimize = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      await getCurrentWindow().minimize();
    } catch {
      /* ignore */
    }
  }, []);

  const toggleMaximize = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      const win = getCurrentWindow();
      await win.toggleMaximize();
      setMaximized(await win.isMaximized());
    } catch {
      /* ignore */
    }
  }, []);

  const close = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      await getCurrentWindow().close();
    } catch {
      /* ignore */
    }
  }, []);

  return { maximized, minimize, toggleMaximize, close };
}
