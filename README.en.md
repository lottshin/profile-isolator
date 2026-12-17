# Profile Isolator

[**中文**](README.md) | **English**

<p align="center">
  <img src="docs/brand/icon-256.png" alt="Profile Isolator icon" width="120" />
</p>

<p align="center">
  <b>Cross-platform multi-provider profile manager for AI coding CLIs</b><br/>
  <b>Codex CLI · Claude Code · Gemini CLI · OpenCode · Qwen Code</b> — one terminal, one API, model &amp; key across Windows, macOS, and Linux
</p>

<p align="center">
  <img src="docs/screenshots/main-ui.png" alt="Profile Isolator main UI (demo data, redacted)" width="900" />
</p>

> Demo screenshot only — profile names, paths, and endpoints are placeholders with no real keys.

<p align="center">
  <a href="https://github.com/lottshin/profile-isolator/releases"><img src="https://img.shields.io/github/v/release/lottshin/profile-isolator?label=release" alt="release" /></a>
  <a href="https://github.com/lottshin/profile-isolator/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/lottshin/profile-isolator/ci.yml?branch=main&label=CI" alt="CI" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="license" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-blue" alt="platform" />
</p>

## Why Profile Isolator?

Running multiple AI coding CLIs or API providers in parallel breaks down quickly when everything writes to a single global folder:

| Scenario | Default global config | With Profile Isolator |
|----------|----------------------|-----------------------|
| Terminal A: Codex + provider X | Edit `~/.codex` | Launch profile “provider X” |
| Terminal B: Codex + provider Y **simultaneously** | Overwrites global config; Terminal A breaks | Launch profile “provider Y” |
| Mix Claude, Gemini, OpenCode, and Qwen side-by-side | Juggle conflicting env vars & dotfiles | Launch any of the 5 AI CLIs side-by-side from the **Launchpad** |
| `resume` the same project across providers | Session dirs drift or scan full history | Optional shared sessions + Codex project views + SQLite isolation |

**How it works**: each profile gets an isolated config directory injected via environment variables when launched. Session history can be shared using **Windows NTFS junctions** or **macOS/Linux symlinks** where supported, while SQLite state databases (`state_5.sqlite` and `opencode.db`, plus `-shm` / `-wal` / `-journal`) remain strictly isolated per profile to prevent concurrent write corruption.

### Supported AI CLIs (5 Engines)

| CLI | Isolation Env Var(s) | Primary Config | Credentials / Env | Sessions |
|-----|----------------------|----------------|-------------------|----------|
| **Codex CLI** | `CODEX_HOME` | `config.toml` | `auth.json` (`cli_auth_credentials_store = "file"` by default) | Isolated / Project view / Shared (`state_5.sqlite` & `.codex-global-state.json` isolated) |
| **Claude Code** | `CLAUDE_CONFIG_DIR` | `settings.json` | `.credentials.json` (MCP OAuth) | Isolated / Shared `projects/` |
| **Gemini CLI** | `GEMINI_CLI_HOME` | `.gemini/settings.json` | `.gemini/.env` | Isolated / Shared `.gemini/tmp/` |
| **OpenCode** | `OPENCODE_CONFIG_DIR` + `XDG_CONFIG_HOME` / `XDG_DATA_HOME` / `XDG_STATE_HOME` / `XDG_CACHE_HOME` | `opencode.json` | `data/opencode/auth.json` | Isolated per-profile `data/opencode/opencode.db` |
| **Qwen Code** | `QWEN_HOME` | `settings.json` | `.env` | Isolated / Shared `tmp/` |

> Notes: Claude API key, base URL, and model live in **`settings.json` → `env`** (`ANTHROPIC_*`), not `.credentials.json`. OpenCode injects `OPENCODE_CONFIG_DIR` plus all 4 XDG base directory variables (`XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_STATE_HOME`, `XDG_CACHE_HOME`) so config, auth, state, cache, and `opencode.db` stay isolated per profile.

## Features

- **First-class Windows, macOS & Linux support**: OS-native path conventions and file manager reveal (`Explorer` / `Finder` / `xdg-open`), native macOS traffic-light safe zone & minimal titlebar chrome, and OS-aware shortcut hints (`⌘` vs `Ctrl`)
- **Hardened isolation guarantees**:
  - **Launch-time env var scrubbing**: unsets conflicting host API key, base URL, and model override vars before launching a CLI or copying a shell command (`unset` on POSIX, `Remove-Item Env:` on PowerShell, `set KEY=` on `cmd`); toggleable in **Settings → Isolation**
  - **Explicit per-profile `sessionPolicy`**: persisted in `.profile-meta.json` (`Isolated` / `Project view` on Codex / `Shared`); `Isolated` profiles never auto-link on launch, `.codex-global-state.json` stays per-profile, and Codex session promotion uses a `.promote.lock` file lock + atomic temp rename
  - **Codex file-isolated credentials**: fresh stubs set `cli_auth_credentials_store = "file"` (with an Inspector toggle) so OAuth/login state does not leak across profiles via the OS keyring
  - **Auto root `.gitignore`**: automatically writes a `*` `.gitignore` in profile roots on create/list/migrate so credentials and local SQLite files are never committed accidentally
- **Left Navigation Rail + Direct 5-CLI Launchpad**:
  - **Official brand SVG icons** (including the **2026 Codex logo**) across a focused 5-CLI tab bar (`Codex` | `Claude Code` | `Gemini CLI` | `OpenCode` | `Qwen Code`) that persists your active CLI and switches via **`⌘1–⌘5` (macOS) / `Alt+1–5`** (`⌘N` / `Ctrl+N` opens New Profile pre-selected to the active CLI)
  - Active-CLI context row with clickable root folder pill, clickable missing-CLI warning chip (jumps straight to Diagnostics), optional **Shared Project Folder** override, and quick terminal picker
  - **Cross-CLI search** (`⌘K` / `Ctrl+K`) filters the active CLI and surfaces clickable `"Also matched in: …"` jump chips when matches exist in other CLIs; drag-handle reordering, interactive card WorkDir chips, clickable `Needs setup` chips, and edge-aware card `⋯` menus with **Open isolated terminal** & **Copy env command**
- **Right Slide-Over Inspector Drawer**:
  - Click any card to open a **Visual Setup** sheet tailored to all 5 CLIs: **Presets** (auto-highlighting the active preset while preserving your API key), **Base URL & Model**, inline **API Key** (reveal/copy, Qwen `DASHSCOPE_API_KEY` / `OPENAI_API_KEY` switcher, Codex `cli_auth_credentials_store = "file"` toggle), **Working Directory & CLI Arguments**, **Terminal Override**, and segmented **Session Policy** controls
  - Sticky footer **Launch split-button** (`Launch ⌘↵` + dropdown for **Open isolated terminal** and OS-aware **Copy env command** with env scrubbing and all 5 OpenCode XDG/config vars), plus a built-in **Connection test** to verify the active endpoint and credentials
  - Switch to **Raw Files** for live-validated **TOML / JSON / JSONC / `.env`** editing with secret masking & masked-overwrite guards, live profile name validation, unsaved-changes confirmation dialogs, **atomic writes** (temp file + `fsync` + Unix `0600` secret permissions) on `⌘S` / `Ctrl+S`, and `⌘↵` / `Ctrl+↵` launch
- **System tray quick-launch**: open the main window or launch saved profiles directly from the system tray / macOS menu bar (with an optional minimize-to-tray-on-close setting)
- **Multi-OS terminal detection & multi-env injection**:
  - **Windows**: Windows Terminal, PowerShell 7 (`pwsh`), Windows PowerShell, Command Prompt
  - **macOS**: iTerm2, Ghostty, Warp (unique per-launch config to prevent concurrent overwrites), Kitty, Alacritty, WezTerm, Terminal.app
  - **Linux**: `$TERMINAL`, `x-terminal-emulator`, GNOME Terminal, Konsole, Kitty, Alacritty, WezTerm, Ghostty, Foot, xfce4-terminal, Tilix, xterm
  - Quick terminal switcher pill on the Launchpad plus custom command templates with clickable placeholder chips in **Settings**
- **Dedicated views**:
  - **Sessions & Storage**: active CLIs with profiles first (empty CLIs collapse cleanly), one-click Share All Sessions, per-profile or bulk cache cleanup (including OpenCode `cache/`), Codex `.sandbox-bin` relocation, and unified multi-CLI storage root migration with live target folder preview
  - **Diagnostics**: **Isolation Health** audit card (detects host conflicting env var names without exposing values, Codex keyring mode, cross-volume session links, project-dir overrides, and missing `.gitignore`), parallel timeout-bounded CLI binary & version checks, detected terminals, and copyable Doctor reports
  - **Settings**: **Light / Dark** theme selector, language switcher, **Isolation** env-scrubbing toggle, **minimize to tray on close**, default terminal preferences, **Backup & Migration** (redacted template or AES-256-GCM passphrase-encrypted export/import with skip/overwrite conflict handling), **update check**, and app info
- **Light / Dark theme & language toggle**: follows your OS appearance automatically on first launch, with a quick `Light ↔ Dark` toggle and `EN / 中文` switcher in the left rail footer

## Download

Prebuilt native bundles are published on [GitHub Releases](https://github.com/lottshin/profile-isolator/releases):

| Platform | File | Notes |
|----------|------|-------|
| **Windows (x64)** | `ProfileIsolator.exe` | Portable single-file exe (requires WebView2; preinstalled on Win11) |
| **Windows (x64)** | `ProfileIsolator-windows-x64-portable.zip` | Portable exe + quick-start readme |
| **Windows (x64)** | `ProfileIsolator-windows-x64-setup.exe` | NSIS installer (Start Menu & uninstall) |
| **macOS (Apple Silicon)** | `ProfileIsolator-macos-aarch64.dmg` | M1 / M2 / M3 / M4 Macs |
| **macOS (Intel)** | `ProfileIsolator-macos-x86_64.dmg` | Intel x86_64 Macs |
| **Linux (x86_64)** | `ProfileIsolator-linux-x86_64.AppImage` | Portable AppImage (glibc 2.35+) |
| **Linux (x86_64)** | `ProfileIsolator-linux-x86_64.deb` | Debian / Ubuntu package |
| **All platforms** | `SHA256SUMS.txt` | Unified SHA-256 checksums |

### Platform Notes

- **Windows (Scoop)**: verifies SHA-256, shims `ProfileIsolator.exe`, and adds a Start Menu shortcut:
  ```powershell
  # Install
  scoop bucket add lottshin https://github.com/lottshin/scoop-bucket
  scoop install lottshin/profile-isolator

  # Upgrade
  scoop update; scoop update profile-isolator
  ```
- **macOS (Homebrew, recommended)**: auto-detects Apple Silicon / Intel, verifies SHA-256, and clears macOS `com.apple.quarantine` via `postflight_steps` (community builds are not Apple-notarized):
  ```bash
  # Install
  brew install --cask lottshin/tap/profile-isolator

  # Upgrade
  brew upgrade --cask profile-isolator
  ```
- **macOS (manual `.dmg`)**: bundles are ad-hoc signed but not Apple-notarized. After dragging to `/Applications`, allow it in **System Settings → Privacy & Security → Open Anyway**, or run:
  ```bash
  xattr -cr "/Applications/Profile Isolator.app"
  ```
- **Linux**:
  ```bash
  # AppImage
  chmod +x ProfileIsolator-linux-x86_64.AppImage
  ./ProfileIsolator-linux-x86_64.AppImage

  # Debian / Ubuntu (.deb)
  sudo apt install ./ProfileIsolator-linux-x86_64.deb
  ```
- **Verify downloads**:
  ```powershell
  # Windows (PowerShell)
  Get-FileHash .\ProfileIsolator.exe -Algorithm SHA256
  ```
  ```bash
  # macOS
  shasum -a 256 --ignore-missing -c SHA256SUMS.txt

  # Linux
  sha256sum --ignore-missing -c SHA256SUMS.txt
  ```

Maintainers: see [docs/RELEASING.md](docs/RELEASING.md) for the multi-OS CI release process.

## Quick Start (Parallel Providers)

1. Open Profile Isolator — switch directly between **Codex**, **Claude Code**, **Gemini CLI**, **OpenCode**, and **Qwen Code** via the top brand-icon tabs (or `⌘1–⌘5` / `Alt+1–5`)
2. Click **+ New Profile** (or press `⌘N` / `Ctrl+N`, pre-selected to the active CLI — pick a provider preset or **Import** your existing `~/.codex`, `~/.claude`, `~/.gemini`, `~/.config/opencode`, or `~/.qwen`)
3. Click any card (or **Configure**) to open the **Unified Inspector Drawer**, set Base URL, model, API key, and working directory on one sheet → save (`⌘S` / `Ctrl+S`)
4. Use any card's `⋯` menu to duplicate, **Open isolated terminal**, or **Copy env command** (great for running `codex mcp list`, `opencode auth login`, or `claude /doctor` inside that profile's exact isolated env)
5. Optionally click **Set shared folder…** in the Launchpad ribbon to launch multiple cards in the exact same repository (or click a card's folder chip to update its saved directory directly)
6. Click **Launch** on each card (or press `⌘↵` / `Ctrl+↵` in the drawer) — every terminal runs in parallel with isolated environment variables
7. Use each CLI's built-in resume command (`codex resume`, `claude --resume`, `gemini --resume`, `opencode --continue`, `qwen --resume`) to pick up right where you left off

### Default Storage Locations

| Purpose | Windows | macOS / Linux |
|---------|---------|---------------|
| Codex Profiles | `%USERPROFILE%\CodexProfiles\<name>` | `~/CodexProfiles/<name>` |
| Claude Profiles | `%USERPROFILE%\ClaudeProfiles\<name>` | `~/ClaudeProfiles/<name>` |
| Gemini Profiles | `%USERPROFILE%\GeminiProfiles\<name>` | `~/GeminiProfiles/<name>` |
| OpenCode Profiles | `%USERPROFILE%\OpenCodeProfiles\<name>` | `~/OpenCodeProfiles/<name>` |
| Qwen Profiles | `%USERPROFILE%\QwenProfiles\<name>` | `~/QwenProfiles/<name>` |
| App Settings | `%USERPROFILE%\.profile-isolator\` | `~/.profile-isolator/` |

> All CLI profile roots can be migrated together to any folder or drive via **Sessions & Storage** in the left navigation rail.

## Build from Source

Prerequisites: **Node.js 20+** (22 LTS recommended) and **Rust stable** (`rustfmt`, `clippy`).

- **Windows**: Visual Studio Build Tools (C++ desktop workload) + WebView2 Runtime
- **macOS**: Xcode Command Line Tools (`xcode-select --install`)
- **Linux (Debian / Ubuntu)**:
  ```bash
  sudo apt-get update && sudo apt-get install -y \
    libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
    librsvg2-dev libxdo-dev libssl-dev pkg-config patchelf
  ```

Test, build & run:

```bash
cd desktop
npm ci
npm test                           # Frontend Vitest suite (parsers, validation, shell commands)
npm run typecheck                  # Strict TypeScript check
cargo test --manifest-path src-tauri/Cargo.toml --locked  # Rust backend test suite
npm run tauri dev                  # Full desktop dev server
npm run dev                        # Browser UI preview (lazy-loaded mock backend + OS switcher)
npm run tauri build -- --no-bundle # Optimized native release binary (LTO + stripped)
```

Optional: run `python3 desktop/make_ios_icon.py` to regenerate app and brand icons.

## Project Structure

```text
├── .github/workflows/  # Multi-OS CI (ci.yml) & Release pipelines (release.yml)
├── desktop/            # Main app: Tauri v2 (Rust) + React + TypeScript
│   ├── src/            # Modular frontend (hooks, lib/parsers, per-engine forms, brand SVGs, Vitest tests)
│   └── src-tauri/      # Modular Rust backend (5-CLI registry, atomic writes, parallel CLI probe, launchers, SQLite isolation)
├── docs/               # Release docs, brand icons, screenshots
├── packaging/          # Portable bundle readme
├── README.md           # Chinese README (default)
├── README.en.md        # English README
├── CONTRIBUTING.md     # Contribution guide
└── SECURITY.md         # Security policy
```

> Note: legacy Windows-only PowerShell and Python prototypes were removed in v2.0.0 and remain preserved in git tag [`v1.0.8`](https://github.com/lottshin/profile-isolator/tree/v1.0.8).

## License

MIT — see [LICENSE](LICENSE). To report security issues, see [SECURITY.md](SECURITY.md).
