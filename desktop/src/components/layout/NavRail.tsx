import type { AppView, PlatformInfo, PlatformOs, ThemeMode } from "../../types/api";
import { useI18n } from "../../i18n";
import {
  ActivityIcon,
  BrandLogo,
  GlobeIcon,
  HardDriveIcon,
  LaunchpadIcon,
  MoonIcon,
  SlidersIcon,
  SunIcon,
} from "../ui/Icons";

interface NavRailProps {
  activeView: AppView;
  onSelectView: (view: AppView) => void;
  totalProfiles: number;
  platform: PlatformInfo;
  theme: ThemeMode;
  onToggleTheme: () => void;
  isMockMode: boolean;
  onSwitchMockOs?: (os: PlatformOs) => void;
  hasUpdate?: boolean;
  versionBadge?: string;
}

export function NavRail({
  activeView,
  onSelectView,
  totalProfiles,
  platform,
  theme,
  onToggleTheme,
  isMockMode,
  onSwitchMockOs,
  hasUpdate = false,
  versionBadge,
}: NavRailProps) {
  const { locale, toggleLocale, dict } = useI18n();

  const navItems: Array<{
    id: AppView;
    label: string;
    icon: typeof LaunchpadIcon;
    badge?: number;
    dot?: boolean;
  }> = [
    {
      id: "launchpad",
      label: dict.nav.launchpad,
      icon: LaunchpadIcon,
      badge: totalProfiles,
    },
    {
      id: "storage",
      label: dict.nav.storage,
      icon: HardDriveIcon,
    },
    {
      id: "diagnostics",
      label: dict.nav.diagnostics,
      icon: ActivityIcon,
    },
    {
      id: "settings",
      label: dict.nav.settings,
      icon: SlidersIcon,
      dot: hasUpdate,
    },
  ];

  const isLight = theme === "light";
  const themeTooltip = isLight ? dict.nav.switchToDark : dict.nav.switchToLight;

  return (
    <aside
      className={`nav-rail${!platform.customTitlebar ? " macos-inset" : ""}`}
      aria-label="Primary navigation"
    >
      {/* On macOS, top area acts as the traffic-light safe drag zone */}
      {!platform.customTitlebar && (
        <div className="nav-macos-safezone" data-tauri-drag-region="" aria-hidden="true" />
      )}

      <div className="nav-brand" data-tauri-drag-region="">
        <BrandLogo size={24} />
        <div className="nav-brand-copy">
          <span className="nav-brand-name">{dict.appName}</span>
        </div>
        <span className="nav-version-pill">{versionBadge || dict.appVersionBadge}</span>
      </div>

      <nav className="nav-menu" aria-label="Views">
        {navItems.map((item) => {
          const Icon = item.icon;
          const active = activeView === item.id;
          return (
            <button
              key={item.id}
              id={`nav-${item.id}`}
              type="button"
              className={`nav-item${active ? " active" : ""}`}
              aria-current={active ? "page" : undefined}
              onClick={() => onSelectView(item.id)}
            >
              <span className="nav-item-icon">
                <Icon size={16} />
              </span>
              <span className="nav-item-label">{item.label}</span>
              {item.dot && (
                <span
                  className="nav-update-dot"
                  aria-label={dict.nav.updateAvailable}
                  title={dict.nav.updateAvailable}
                />
              )}
              {item.badge !== undefined && (
                <span className="nav-item-badge tabular">{item.badge}</span>
              )}
            </button>
          );
        })}
      </nav>

      <div className="nav-footer">
        <div className="nav-prefs-row">
          <button
            id="btn-theme-toggle"
            type="button"
            className="rail-util-btn"
            onClick={onToggleTheme}
            title={themeTooltip}
            aria-label={themeTooltip}
          >
            {isLight ? <MoonIcon size={14} /> : <SunIcon size={14} />}
          </button>

          <button
            id="btn-lang-toggle"
            type="button"
            className="rail-util-btn lang-pill-btn"
            onClick={toggleLocale}
            title={dict.nav.languageLabel}
            aria-label={dict.nav.languageLabel}
          >
            <GlobeIcon size={13} />
            <span>{locale === "zh" ? "中文" : "EN"}</span>
          </button>
        </div>

        {isMockMode && onSwitchMockOs && (
          <div
            id="os-preview-switcher"
            className="mock-os-switcher"
            role="group"
            aria-label={dict.nav.previewOs}
            title={dict.nav.previewOs}
          >
            {(
              [
                ["macos", "macOS"],
                ["windows", "Win"],
                ["linux", "Linux"],
              ] as const
            ).map(([osKey, label]) => (
              <button
                key={osKey}
                id={`os-preview-${osKey}`}
                type="button"
                className={`mock-os-btn${platform.os === osKey ? " active" : ""}`}
                onClick={() => onSwitchMockOs(osKey)}
              >
                {label}
              </button>
            ))}
          </div>
        )}
      </div>
    </aside>
  );
}
