import { useEffect, useRef, type ReactNode } from "react";
import type { AppView, PlatformInfo, PlatformOs, ThemeMode } from "../../types/api";
import { NavRail } from "./NavRail";
import { Titlebar } from "./Titlebar";

interface AppShellProps {
  platform: PlatformInfo;
  activeView: AppView;
  viewTitle: string;
  onSelectView: (view: AppView) => void;
  totalProfiles: number;
  theme: ThemeMode;
  onToggleTheme: () => void;
  maximized: boolean;
  onMinimize: () => void;
  onToggleMaximize: () => void;
  onCloseWindow: () => void;
  isMockMode: boolean;
  onSwitchMockOs?: (os: PlatformOs) => void;
  hasUpdate?: boolean;
  versionBadge?: string;
  drawerOpen?: boolean;
  children: ReactNode;
  overlay?: ReactNode;
}

export function AppShell({
  platform,
  activeView,
  viewTitle,
  onSelectView,
  totalProfiles,
  theme,
  onToggleTheme,
  maximized,
  onMinimize,
  onToggleMaximize,
  onCloseWindow,
  isMockMode,
  onSwitchMockOs,
  hasUpdate = false,
  versionBadge,
  drawerOpen = false,
  children,
  overlay,
}: AppShellProps) {
  const canvasRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    canvasRef.current?.scrollTo({ top: 0 });
  }, [activeView]);

  return (
    <div
      className="app-shell"
      data-os={platform.os}
      data-custom-titlebar={String(platform.customTitlebar)}
      data-drawer-open={String(drawerOpen)}
    >
      {platform.customTitlebar && (
        <Titlebar
          platform={platform}
          viewTitle={viewTitle}
          maximized={maximized}
          onMinimize={onMinimize}
          onToggleMaximize={onToggleMaximize}
          onCloseWindow={onCloseWindow}
        />
      )}

      <div className="app-frame">
        <NavRail
          activeView={activeView}
          onSelectView={onSelectView}
          totalProfiles={totalProfiles}
          platform={platform}
          theme={theme}
          onToggleTheme={onToggleTheme}
          isMockMode={isMockMode}
          onSwitchMockOs={onSwitchMockOs}
          hasUpdate={hasUpdate}
          versionBadge={versionBadge}
        />

        <div className="canvas-column">
          {!platform.customTitlebar && (
            <Titlebar
              platform={platform}
              viewTitle={viewTitle}
              maximized={maximized}
              onMinimize={onMinimize}
              onToggleMaximize={onToggleMaximize}
              onCloseWindow={onCloseWindow}
            />
          )}

          <main ref={canvasRef} className="main-canvas" data-scroll="">
            <div className="main-canvas-inner">{children}</div>
          </main>
        </div>
      </div>

      {overlay}
    </div>
  );
}
