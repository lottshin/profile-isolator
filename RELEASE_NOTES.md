# Profile Isolator v2.2.0

Searchable model picker, per-profile notes & custom environment variables, batch connection testing, the standalone `pi` CLI companion, per-profile global instructions & MCP server management, and Node 24 CI/open-source polish.

## Highlights

- **Searchable model combobox**: reuses `/models` probe responses (deduplicated, capped at 1,000, preserving full-list `model_count` and `model_found`) across all 5 CLI forms (`Codex`, `Claude Code` + Opus/Sonnet/Haiku overrides, `Gemini CLI`, `OpenCode` with automatic `provider/` prefixing, and `Qwen Code`), while keeping free-form custom model input and inline model refresh.
- **Per-profile notes & custom `extraEnv`**: stores a short note (≤ 120 Unicode scalar values) and custom environment variables (≤ 100 entries) inside `.profile-meta.json` (`0600` on Unix, mutex-guarded alongside `sessionPolicy`). Displays truncated notes and `+{n} env` badges on profile cards (searchable, never exposing values in `ProfileSummary`), blocks 33 reserved isolation/hijack keys plus `LD_`/`DYLD_` and C0/C1 control characters identically in Rust and TypeScript, injects `extraEnv` after scrubbing in launches and copied shell commands, masks sensitive entries in interactive banners, supports redacted & encrypted backups (backward-compatible with `v2.1`, restoring real local values on overwrite), and respects profile/draft proxy overrides (`HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY`/`NO_PROXY`) during connection tests.
- **Batch connection test**: adds a `Test all` / `Stop` action in `WorkspaceBar` with bounded concurrency (3), cancellation on click or engine-tab switch, automatic pruning on delete/rename/save/import, a clearable summary chip, and progressive per-card status pills.
- **CLI companion (`pi`)**: ships a separate console-subsystem binary (`pi` / `pi.exe`) supporting `ls`, `env` (`posix` / `pwsh` / `cmd`), `run`, `test`, `doctor`, `--help`, and `--version` with no detached stdout on Windows and no GUI/GTK/Dock initialization on macOS/Linux. Automatically bundled across `.dmg` (`Contents/MacOS/pi`, linked via Homebrew `binary`), Windows NSIS (`$INSTDIR\pi.exe`) and portable zip (linked via Scoop `bin`), Linux `.deb` (`/usr/bin/pi`), and `.AppImage`, with a copyable `CLI Companion (pi)` install/usage card in Settings.
- **Global instructions & MCP management**:
  - Toggle each profile's global instruction file (`AGENTS.md`, `CLAUDE.md`, `.gemini/GEMINI.md`, `AGENTS.md`, `QWEN.md`) between `Isolated` and `Shared` (symlink on Unix, hardlink/symlink on Windows), backing up conflicting non-empty local edits to `.local.bak`, rolling back cleanly on link failure, and never touching the default target on unlink.
  - List, sync/import (from default CLI home or another profile), toggle (`Codex` & `OpenCode`), and remove MCP servers structurally without ever symlinking main config files or exposing API keys, args, headers, or URL credentials (`config.toml` `[mcp_servers]` with comment preservation, Claude `~/.claude.json` ↔ `$CLAUDE_CONFIG_DIR/.claude.json` `mcpServers`, Gemini `.gemini/settings.json` `mcpServers`, OpenCode `opencode.json`/`opencode.jsonc` `mcp`, Qwen `settings.json` `mcpServers`).
- **Security & cross-OS hardening (3-agent independent cross-verification)**: eliminates Windows `cmd.exe` `%VAR%` banner expansion and overlapping-`unset` wipe of `extraEnv`; doubles all 5 PowerShell single-quote delimiters (`'`, `U+2018`–`U+201B`); escapes `;` in Windows Terminal (`wt.exe`) args and uses UTF-16LE Base64 `-EncodedCommand`; rejects unsafe `%`/`!`/`"` in `cmd.exe` export output; invokes `.cmd`/`.bat` shims directly in `pi run` (CVE-2024-24576 protection and spaced-path safety); quotes `sudo ln -sf` hints with `posix_quote`; preserves `0600` permissions on MCP-bearing config files; and guards async asset/MCP mutations and dirty primary configs in the Inspector Drawer.
- **CI & open-source polish**: adds `paths-ignore` for docs/templates/`LICENSE` in `ci.yml`, upgrades GitHub Actions to Node 24 (`checkout@v7`, `setup-node@v7`, `upload-artifact@v7`, `download-artifact@v8`), pre-signs macOS `pi` before `tauri bundle` for `x86_64` `codesign` compliance, fixes `brew update && brew upgrade --cask profile-isolator` in release notes, updates `docs/RELEASING.md` & `packaging/README-PORTABLE.txt`, and adds GitHub Issue Forms and a PR template.

---

## Profile Isolator v2.1.0

One-click connection testing, system tray quick-launch, lightweight update checks, encrypted/redacted config backups, Windows Scoop distribution, and a native macOS 26 layered app icon.

## Highlights

- **One-click connection test (Inspector Drawer)**: probe live or unsaved drafts across all 5 CLIs (`Codex`, `Claude Code`, `Gemini CLI`, `OpenCode`, `Qwen Code`) with automatic endpoint normalization (`/models`, `/v1/models`, `/v1beta/models`), status code, latency, and model availability. Uses header-only authentication (matching Claude Code's `ANTHROPIC_AUTH_TOKEN` → `Bearer` precedence over `ANTHROPIC_API_KEY` → `x-api-key`), strips trailing `/chat/completions` & `/responses` suffixes, rejects embedded URL credentials, and blocks cross-origin redirects from leaking headers.
- **System tray / menu bar quick-launch**: native tray icon (`tray-template.png` monochrome template on macOS) with dynamic per-CLI profile submenus that auto-refresh on create/edit/rename/delete/reorder/import, plus an optional **Minimize to tray on close** toggle in Settings (`Cmd+Q` / Dock Quit still exits immediately, and clicking the Dock icon reopens the hidden window on macOS). On Linux, probes `dlopen` for `libayatana-appindicator3.so.1` / `libappindicator3.so.1` before creating the tray so minimal desktops never panic on startup (and adds `.deb` `Recommends`).
- **Lightweight update check**: quiet post-launch check against GitHub Releases with a subtle indicator dot on Settings, manual **Check updates** button, and copyable OS-specific upgrade commands (`brew update && brew upgrade --cask profile-isolator` on macOS, `scoop update; scoop update profile-isolator` on Windows).
- **Config backup & migration (Redacted or Encrypted)**: export and import all 5 CLIs' primary/secondary config files, explicit `sessionPolicy`, and sidebar order (excluding SQLite databases, WAL/SHM sidecars, sessions, and caches). Choose **Redacted template** (strips masked placeholders on fresh imports so unconfigured profiles show `Needs setup`, and performs field-level secret merging on overwrite so `Model` and `Base URL` update without clobbering local API keys) or **Encrypted** (`PBKDF2-HMAC-SHA256` 210,000 iterations + `AES-256-GCM` with AAD `profile-isolator-backup-v1`), with an unlock and conflict-preview modal (`skip` / `overwrite`) and case-insensitive duplicate validation.
- **Windows Scoop Bucket**: published `lottshin/scoop-bucket` alongside automated Scoop sync support (`SCOOP_BUCKET_TOKEN`) in `.github/workflows/release.yml`.
- **macOS 26 native layered icon**: added 3-layer `AppIcon.icon` compiled into `Assets.car` during macOS builds (keeping `icon.icns` fallback for earlier macOS versions), verified on both `aarch64` and `x86_64` DMGs in `scripts/verify-dmg.sh`.
- **Polish & reliability**: accurate real-credential `Needs setup` detection across all 5 CLIs, dynamic `v{major}.{minor}` sidebar version badge, and loading-state race protection when switching quickly between profiles in the Inspector Drawer.

---

## Profile Isolator v2.0.2

Fixes macOS bundle-level ad-hoc code signing and enforces signature verification in CI/Release `.dmg` builds.

## Highlights

- **macOS ad-hoc bundle signing**: enables `"signingIdentity": "-"` under `bundle.macOS` in `desktop/src-tauri/tauri.conf.json` so packaged `.app` bundles seal `Contents/_CodeSignature/CodeResources` instead of triggering Gatekeeper's misleading "damaged and can't be opened" dialog (overridden automatically when Apple Developer ID signing credentials are supplied).
- **Automated `codesign` DMG gate**: extends `scripts/verify-dmg.sh` to assert `Contents/_CodeSignature/CodeResources` and run `codesign --verify --deep --strict --verbose=2` on every macOS `aarch64` and `x86_64` `.dmg`.
- **Updated macOS install notes**: documents **System Settings → Privacy & Security → Open Anyway** for manual `.dmg` downloads alongside `brew install --cask lottshin/tap/profile-isolator` (auto-synced to `lottshin/homebrew-tap` on release) and `xattr -cr` fallback.

---

## Profile Isolator v2.0.1

Native installer polish, macOS DMG release verification, and Homebrew Tap distribution for macOS — building on the v2.0.0 multi-OS release.

## Highlights

- **Redesigned macOS `.dmg` installer window**: light porcelain Retina (`1320×800 @ 144.07 DPI`) background, symmetrical App → Applications drag layout (`660×428` window), offscreen `.VolumeIcon.icns`, and calibrated DPI to eliminate Finder's phantom scrollbar.
- **Branded Windows NSIS installer**: custom `164×314` sidebar and `150×57` header bitmaps, matching installer/uninstaller icon, and automatic English / Simplified Chinese locale selection.
- **CI & release hardening**: sets `TAURI_BUNDLER_DMG_IGNORE_CI=true` with Finder warmup/cleanup retries so macOS runners always apply Finder DMG styling, verified on every macOS build by `scripts/verify-dmg.sh` asserting `.DS_Store` and `.background/background.png` metadata.
- **macOS Homebrew Tap distribution**: one-line install and upgrade that auto-detects Apple Silicon / Intel, verifies SHA-256, and clears `com.apple.quarantine` via `postflight_steps` for non-notarized community builds:
  ```bash
  brew install --cask lottshin/tap/profile-isolator
  brew upgrade --cask profile-isolator
  ```

## Downloads

| Platform | File | Notes |
|----------|------|-------|
| Windows (x64) | `ProfileIsolator.exe` | Portable single-file executable (requires WebView2; preinstalled on Windows 11) |
| Windows (x64) | `ProfileIsolator-windows-x64-portable.zip` | Portable exe + quick-start readme |
| Windows (x64) | `ProfileIsolator-windows-x64-setup.exe` | Branded NSIS installer (Start Menu & uninstaller) |
| macOS (Apple Silicon) | `ProfileIsolator-macos-aarch64.dmg` | M1 / M2 / M3 / M4 Macs |
| macOS (Intel) | `ProfileIsolator-macos-x86_64.dmg` | Intel x86_64 Macs |
| Linux (x86_64) | `ProfileIsolator-linux-x86_64.AppImage` | Portable AppImage (glibc 2.35+) |
| Linux (x86_64) | `ProfileIsolator-linux-x86_64.deb` | Debian / Ubuntu package |
| All platforms | `SHA256SUMS.txt` | Unified SHA-256 checksums |

## Notes

- **macOS (Homebrew, recommended)**: install with `brew install --cask lottshin/tap/profile-isolator`; upgrade with `brew upgrade --cask profile-isolator`.
- **macOS (manual `.dmg`)**: community builds are not Apple-notarized — drag the app to `/Applications` and run `xattr -cr "/Applications/Profile Isolator.app"` before first launch.
- **Linux AppImage**: run `chmod +x ProfileIsolator-linux-x86_64.AppImage && ./ProfileIsolator-linux-x86_64.AppImage`.
- Close running AI CLI windows before renaming profiles or migrating profile directories.
- Never commit `auth.json`, `.credentials.json`, `.env`, or live API keys.
- Source: https://github.com/lottshin/profile-isolator

---

## Profile Isolator v2.0.0

Cross-platform desktop manager for multi-provider AI CLI profile isolation — supporting **5 AI coding CLIs** (**Codex CLI**, **Claude Code**, **Gemini CLI**, **OpenCode**, and **Qwen Code**) across **Windows, macOS, and Linux** with a ground-up UI & architecture overhaul.

### 5 First-Class AI CLIs + Multi-Env Isolation
- **Codex CLI** (`CODEX_HOME`): `config.toml` (with `cli_auth_credentials_store = "file"` default & toggle) + `auth.json`, explicit `Isolated` / `Project view` / `Shared` session policy, `.sandbox-bin` relocation, and strict `state_5.sqlite` & `.codex-global-state.json` isolation.
- **Claude Code** (`CLAUDE_CONFIG_DIR`): `settings.json` (`ANTHROPIC_*` env + Opus/Sonnet/Haiku tier overrides) + `.credentials.json` (MCP OAuth), explicit `Isolated` / `Shared` `projects/` policy.
- **Gemini CLI** (`GEMINI_CLI_HOME`): nested `.gemini/settings.json` + `.gemini/.env` (`GEMINI_API_KEY`, `GOOGLE_GEMINI_BASE_URL`), `.env` syntax validation & secret masking, and `~/.gemini` import / `.gemini/tmp` session policy.
- **OpenCode** (`OPENCODE_CONFIG_DIR` + `XDG_CONFIG_HOME` / `XDG_DATA_HOME` / `XDG_STATE_HOME` / `XDG_CACHE_HOME`): JSONC-tolerant `opencode.json` + `data/opencode/auth.json`, full 5-var XDG multi-env injection across all OS terminal launchers, cleanable `cache/` storage, and strict per-profile `opencode.db` SQLite isolation.
- **Qwen Code** (`QWEN_HOME`): `settings.json` + `.env` (`DASHSCOPE_API_KEY` / `OPENAI_API_KEY`, `OPENAI_BASE_URL`), DashScope/OpenRouter presets, `.env` validation & masking, and `~/.qwen` import.

### Hardened Isolation Guarantees
- **Launch-time conflicting env var scrubbing**: unsets conflicting host API key, base URL, and override variables per engine across POSIX (`unset`), PowerShell (`Remove-Item Env:`), `cmd.exe` (`set KEY=`), and copied env commands; toggleable in **Settings → Isolation** (default ON).
- **Explicit per-profile `sessionPolicy`**: stored in `.profile-meta.json` (`Isolated` / `Project view` / `Shared`); `Isolated` profiles never auto-link on launch, and Codex session promotion runs under a `.promote.lock` file lock with atomic temp-sibling renames.
- **Codex file-isolated credentials**: fresh stubs default to `cli_auth_credentials_store = "file"` with an Inspector toggle and keyring warning to keep OAuth/login state isolated per profile.
- **Diagnostics Isolation Health audit**: checks host conflicting env var names (never exposing values), Codex `keyring`/`auto` credential stores, cross-volume session links, project-dir override files (`.env`, `.claude/settings.local.json`, etc.), and missing root `.gitignore`.
- **Auto root `.gitignore` & concurrent Warp safety**: automatically adds a `*` `.gitignore` in profile roots on create/list/migrate, and writes unique per-launch macOS Warp configs with stale-file pruning.

### Full Multi-OS Support (Windows, macOS, Linux)
- **Native OS integration**: cross-platform home/path resolution, OS-aware file manager reveal (`Explorer` / `Finder` / `xdg-open`), native macOS overlay titlebar traffic lights, and OS-native keyboard shortcut hints (`⌘` vs `Ctrl`).
- **Multi-OS terminal picker & multi-env launchers**: detects and launches Windows Terminal, PowerShell 7, Windows PowerShell, cmd; macOS iTerm2, Ghostty, Warp, Kitty, Alacritty, WezTerm, Terminal.app; Linux `$TERMINAL`, GNOME Terminal, Konsole, Kitty, Alacritty, WezTerm, Ghostty, Foot, xfce4-terminal, Tilix, xterm — plus custom launch templates.
- **CLI availability diagnostics**: detects installed `codex`, `claude`, `gemini`, `opencode`, and `qwen` binaries and versions across standard OS install paths (including Homebrew, nvm, fnm, Volta, Bun, npm-global).
- **Cross-platform session sharing & SQLite guards**: uses NTFS junctions on Windows and POSIX symlinks on macOS/Linux while strictly isolating `state_5.sqlite` and `opencode.db` (plus `-shm`/`-wal`/`-journal`) across all platforms and auto-detaching legacy links on launch.

### UI & Workflow Overhaul
- **Light / Dark theme & native framing**: follows your OS appearance automatically on first launch, with a `Light ↔ Dark` toggle and `English / 简体中文` switcher in the left rail footer.
- **Official brand SVG icons (including 2026 Codex logo)**: vector marks for Codex, Claude Code, Gemini CLI, OpenCode, and Qwen Code across tabs, profile cards, inspector headers, the 5-CLI New Profile picker, Sessions & Storage, and Diagnostics.
- **Direct 5-CLI Launchpad Tabs & Cross-CLI Search**: focused 5-CLI switcher (`Codex | Claude Code | Gemini CLI | OpenCode | Qwen Code`, persisted across sessions) with instant **`⌘1–⌘5` / `Alt+1–5`** tab switching, **`⌘N` / `Ctrl+N`** pre-selected creation, an active-CLI context bar (clickable root path + missing-CLI diagnostic chip + shared project folder + terminal picker), and **`⌘K` / `Ctrl+K` cross-CLI search** with clickable `"Also matched in: …"` jump chips.
- **OS-Aware Env Commands & Isolated Shell**: **Copy env command** (POSIX single-quoted or Windows PowerShell `$env:` syntax, with env scrubbing and all 5 OpenCode XDG/config vars) and **Open isolated terminal** available directly from every card's edge-aware `⋯` menu and the Inspector Drawer's **Launch split-button**.
- **Right Slide-Over Inspector Drawer**: tailored **Visual Setup** forms for all 5 CLIs (active Preset highlighting that keeps API keys intact, Base URL & Model, inline API Key reveal/copy, Codex `cli_auth_credentials_store = "file"` toggle, WorkDir chips & clickable `Needs setup` jump, CLI Arguments, Terminal override, segmented Session Policy controls), live client-side profile name validation, **Raw Files** editor (`TOML / JSON / JSONC / .env`) with secret masking & masked-overwrite guards, and unsaved-changes confirmation dialogs across card/CLI/view switches and Escape.
- **Dedicated Views**: **Sessions & Storage** (active CLIs prioritized with collapsible empty CLIs, Share All Sessions, cache cleanup, Codex `.sandbox-bin` relocation, and live directory preview for unified root migration), **Diagnostics** (Isolation Health audit card, per-CLI refresh, quick Doctor switch, detected terminals, copyable reports), and **Settings** (Light/Dark, language, Isolation env-scrubbing switch, default terminal).

### Engineering, Reliability & CI Modernization
- **Atomic file writes & hardened backend**: crash-safe temp-file + `fsync` writes with `0600` secret permissions on Unix, parallel timeout-bounded CLI probing across all 5 engines, OpenCode Windows auth fallback import, least-privilege Tauri capabilities, and LTO + symbol-stripped release builds.
- **Modular architecture & automated testing**: decomposed frontend hooks/parsers/engine forms with lazy code-splitting (keeping `mockApi` out of production Tauri bundles), plus **Vitest** (`npm test`) and **Rust** (`cargo test --locked`) unit test suites verified in unified multi-OS CI (`ci.yml` + `release.yml` with `SHA256SUMS.txt`).
- **Legacy cleanup**: removed unmaintained Gen-1 PowerShell scripts (`cx*.ps1`, `*.cmd`, `install.ps1`) and Gen-2 Python GUI (`app/`, `build_exe.py`). Historical legacy scripts remain preserved in git tag [`v1.0.8`](https://github.com/lottshin/profile-isolator/tree/v1.0.8).
