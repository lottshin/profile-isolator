import { useEffect } from "react";

interface ShortcutHandlers {
  onSave?: () => void;
  onLaunch?: () => void;
  onSearch?: () => void;
  onNewProfile?: () => void;
  onOpenSettings?: () => void;
  onSwitchEngineIndex?: (index: number) => void;
  onEscape?: () => void;
  disabled?: boolean;
}

function getDigitShortcutIndex(e: KeyboardEvent): number | null {
  const codeMatch = /^Digit([1-5])$/.exec(e.code);
  if (codeMatch) return Number(codeMatch[1]) - 1;
  if (e.key >= "1" && e.key <= "5") return Number(e.key) - 1;
  return null;
}

function isEditableElement(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target.isContentEditable;
}

export function useKeyboardShortcuts(handlers: ShortcutHandlers) {
  useEffect(() => {
    if (handlers.disabled) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        handlers.onEscape?.();
        return;
      }

      // Direct 5-CLI switching: Alt+1..5 (all platforms) or ⌘1..5 (macOS)
      if (handlers.onSwitchEngineIndex && !e.shiftKey) {
        const digitIdx = getDigitShortcutIndex(e);
        if (digitIdx !== null) {
          const isCmdDigit = e.metaKey && !e.ctrlKey && !e.altKey;
          const isAltDigit = e.altKey && !e.metaKey && !e.ctrlKey && !isEditableElement(e.target);
          if (isCmdDigit || isAltDigit) {
            e.preventDefault();
            handlers.onSwitchEngineIndex(digitIdx);
            return;
          }
        }
      }

      const mod = e.metaKey || e.ctrlKey;
      if (!mod) return;
      const key = e.key.toLowerCase();

      if (key === "s" && handlers.onSave) {
        e.preventDefault();
        handlers.onSave();
        return;
      }
      if (e.key === "Enter" && handlers.onLaunch) {
        e.preventDefault();
        handlers.onLaunch();
        return;
      }
      if (key === "k" && handlers.onSearch) {
        e.preventDefault();
        handlers.onSearch();
        return;
      }
      if (key === "n" && !e.shiftKey && handlers.onNewProfile) {
        e.preventDefault();
        handlers.onNewProfile();
        return;
      }
      if (key === "," && handlers.onOpenSettings) {
        e.preventDefault();
        handlers.onOpenSettings();
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handlers]);
}
