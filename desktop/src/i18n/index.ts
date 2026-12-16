import { createContext, useCallback, useContext, useEffect, useMemo, useState } from "react";
import type { Locale } from "../types/api";
import { en, type Dictionary } from "./en";
import { zh } from "./zh";

export const DICTIONARIES: Record<Locale, Dictionary> = { en, zh };

export function detectInitialLocale(): Locale {
  try {
    const saved = localStorage.getItem("pi-locale");
    if (saved === "en" || saved === "zh") return saved;
  } catch {
    /* ignore */
  }
  if (typeof navigator !== "undefined") {
    const lang = (navigator.language || "").toLowerCase();
    if (lang.startsWith("zh")) return "zh";
  }
  return "en";
}

export function interpolate(
  template: string,
  params?: Record<string, string | number | null | undefined>
): string {
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (_match, key: string) => {
    const val = params[key];
    return val == null ? "" : String(val);
  });
}

export interface I18nContextValue {
  locale: Locale;
  setLocale: (locale: Locale) => void;
  toggleLocale: () => void;
  dict: Dictionary;
  fmt: (
    template: string,
    params?: Record<string, string | number | null | undefined>
  ) => string;
}

export const I18nContext = createContext<I18nContextValue>({
  locale: "en",
  setLocale: () => {},
  toggleLocale: () => {},
  dict: en,
  fmt: interpolate,
});

export function useI18n(): I18nContextValue {
  return useContext(I18nContext);
}

export function useI18nState(): I18nContextValue {
  const [locale, setLocaleState] = useState<Locale>(detectInitialLocale);
  const dict = DICTIONARIES[locale];

  const setLocale = useCallback((next: Locale) => {
    setLocaleState(next);
    document.documentElement.lang = next === "zh" ? "zh-CN" : "en";
    try {
      localStorage.setItem("pi-locale", next);
    } catch {
      /* ignore */
    }
  }, []);

  useEffect(() => {
    document.documentElement.lang = locale === "zh" ? "zh-CN" : "en";
  }, [locale]);

  return useMemo(
    () => ({
      locale,
      setLocale,
      toggleLocale: () => setLocale(locale === "en" ? "zh" : "en"),
      dict,
      fmt: interpolate,
    }),
    [locale, setLocale, dict]
  );
}
