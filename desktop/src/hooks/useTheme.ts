import { useCallback, useEffect, useState } from "react";
import type { ThemeMode } from "../types/api";

function getSystemTheme(): ThemeMode {
  if (typeof window === "undefined") return "light";
  return window.matchMedia?.("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

function readSavedOverride(): ThemeMode | null {
  try {
    const saved = localStorage.getItem("pi-theme");
    if (saved === "light" || saved === "dark") return saved;
  } catch {
    /* ignore */
  }
  return null;
}

export function useTheme() {
  const [hasOverride, setHasOverride] = useState<boolean>(() => readSavedOverride() !== null);
  const [theme, setThemeState] = useState<ThemeMode>(
    () => readSavedOverride() ?? getSystemTheme()
  );

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", theme);
  }, [theme]);

  // Follow OS color-scheme changes seamlessly until the user explicitly toggles theme
  useEffect(() => {
    if (hasOverride) return;
    const mq = window.matchMedia?.("(prefers-color-scheme: dark)");
    if (!mq) return;
    const onChange = () => setThemeState(getSystemTheme());
    mq.addEventListener?.("change", onChange);
    return () => mq.removeEventListener?.("change", onChange);
  }, [hasOverride]);

  const setTheme = useCallback((next: ThemeMode) => {
    setHasOverride(true);
    setThemeState(next);
    try {
      localStorage.setItem("pi-theme", next);
    } catch {
      /* ignore */
    }
  }, []);

  const toggleTheme = useCallback(() => {
    setHasOverride(true);
    setThemeState((prev) => {
      const next: ThemeMode = prev === "dark" ? "light" : "dark";
      try {
        localStorage.setItem("pi-theme", next);
      } catch {
        /* ignore */
      }
      return next;
    });
  }, []);

  return { theme, resolved: theme, setTheme, toggleTheme };
}
