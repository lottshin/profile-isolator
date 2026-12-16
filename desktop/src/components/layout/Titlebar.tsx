import type { PlatformInfo } from "../../types/api";
import { useI18n } from "../../i18n";

interface TitlebarProps {
  platform: PlatformInfo;
  viewTitle: string;
  maximized: boolean;
  onMinimize: () => void;
  onToggleMaximize: () => void;
  onCloseWindow: () => void;
}

export function Titlebar({
  platform,
  viewTitle,
  maximized,
  onMinimize,
  onToggleMaximize,
  onCloseWindow,
}: TitlebarProps) {
  const { dict } = useI18n();

  if (!platform.customTitlebar) {
    // macOS: ultra-clean thin drag strip above the floating canvas, ZERO icon soup.
    return (
      <header
        className="titlebar titlebar-macos"
        data-os={platform.os}
        data-custom-titlebar="false"
        data-tauri-drag-region=""
      >
        <div className="titlebar-macos-drag" data-tauri-drag-region="">
          <span className="titlebar-view-label" data-tauri-drag-region="">
            {dict.appName}
          </span>
          <span className="titlebar-dot-sep" aria-hidden="true">
            ·
          </span>
          <span className="titlebar-view-sub" data-tauri-drag-region="">
            {viewTitle}
          </span>
        </div>
      </header>
    );
  }

  // Windows / Linux: sleek 36px drag bar with subtle muted app + view title on left,
  // ONLY native window controls on right (zero tool icons, zero duplicate logo!).
  return (
    <header
      className="titlebar titlebar-custom"
      data-os={platform.os}
      data-custom-titlebar="true"
      data-tauri-drag-region=""
    >
      <div className="titlebar-left" data-tauri-drag-region="">
        <span className="titlebar-view-label" data-tauri-drag-region="">
          {dict.appName}
        </span>
        <span className="titlebar-dot-sep" aria-hidden="true">
          ·
        </span>
        <span className="titlebar-view-sub" data-tauri-drag-region="">
          {viewTitle}
        </span>
      </div>

      <div className="titlebar-controls">
        <button
          id="btn-win-minimize"
          type="button"
          className="win-ctrl"
          onClick={onMinimize}
          aria-label={dict.titlebar.minimize}
          title={dict.titlebar.minimize}
        >
          <svg width="10" height="1" viewBox="0 0 10 1" aria-hidden="true">
            <rect width="10" height="1" fill="currentColor" />
          </svg>
        </button>
        <button
          id="btn-win-maximize"
          type="button"
          className="win-ctrl"
          onClick={onToggleMaximize}
          aria-label={maximized ? dict.titlebar.restore : dict.titlebar.maximize}
          title={maximized ? dict.titlebar.restore : dict.titlebar.maximize}
        >
          {maximized ? (
            <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
              <path
                d="M2 3h5v5H2V3zm1.5-1.5h5v5"
                fill="none"
                stroke="currentColor"
                strokeWidth="1"
              />
            </svg>
          ) : (
            <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
              <rect
                x="1"
                y="1"
                width="8"
                height="8"
                fill="none"
                stroke="currentColor"
                strokeWidth="1"
              />
            </svg>
          )}
        </button>
        <button
          id="btn-win-close"
          type="button"
          className="win-ctrl close"
          onClick={onCloseWindow}
          aria-label={dict.titlebar.closeWindow}
          title={dict.titlebar.closeWindow}
        >
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
            <path d="M1 1l8 8M9 1L1 9" stroke="currentColor" strokeWidth="1.2" />
          </svg>
        </button>
      </div>
    </header>
  );
}
