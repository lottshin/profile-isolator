<div align="center">

<img src="docs/brand/icon-256.png" alt="Profile Isolator" width="92" />

<h1>Profile Isolator</h1>

<p><strong>One isolated profile per terminal for your AI coding CLIs.</strong></p>

<p>
  <b>Codex CLI</b> · <b>Claude Code</b> · <b>Gemini CLI</b> · <b>OpenCode</b> · <b>Qwen Code</b><br />
  Native desktop app built with Tauri v2 &amp; Rust for Windows · macOS · Linux
</p>

<p>
  <a href="https://github.com/lottshin/profile-isolator/releases/latest"><img src="https://img.shields.io/github/v/release/lottshin/profile-isolator?style=flat-square&color=2563eb&label=release" alt="Release" /></a>
  <a href="https://github.com/lottshin/profile-isolator/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/lottshin/profile-isolator/ci.yml?branch=main&style=flat-square&label=CI" alt="CI" /></a>
  <a href="https://github.com/lottshin/profile-isolator/releases"><img src="https://img.shields.io/github/downloads/lottshin/profile-isolator/total?style=flat-square&color=0ea5e9&label=downloads" alt="Downloads" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-10b981?style=flat-square" alt="MIT License" /></a>
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-475569?style=flat-square" alt="Platforms" />
</p>

<p>
  <a href="README.md">简体中文</a> · <b>English</b> · <a href="#install">Install</a> · <a href="#screenshots">Screenshots</a> · <a href="RELEASE_NOTES.md">Changelog</a>
</p>

<br />

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/main-ui-dark.png" />
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/main-ui.png" />
  <img src="docs/screenshots/main-ui.png" alt="Profile Isolator Launchpad (demo data, no real keys)" width="920" />
</picture>

</div>

---

## Install

<table>
<tr>
<td width="50%" valign="top">

**macOS (Homebrew, recommended)**

Auto-detects Apple Silicon / Intel, verifies SHA-256, and clears `com.apple.quarantine` after install for non-notarized community builds.

```bash
brew install --cask lottshin/tap/profile-isolator

# Upgrade
brew update && brew upgrade --cask profile-isolator
```

</td>
<td width="50%" valign="top">

**Windows (Scoop)**

Verifies SHA-256, shims `ProfileIsolator.exe`, and creates a Start Menu shortcut.

```powershell
scoop bucket add lottshin https://github.com/lottshin/scoop-bucket
scoop install lottshin/profile-isolator

# Upgrade
scoop update; scoop update profile-isolator
```

</td>
</tr>
</table>

Linux packages and direct installers are available on **[GitHub Releases](https://github.com/lottshin/profile-isolator/releases/latest)** (`.dmg`, NSIS & portable `.exe`, `.AppImage`, `.deb`, and `SHA256SUMS.txt`).

<details>
<summary>All release files, manual macOS notes, Linux commands &amp; SHA-256 verification</summary>

<br />

| Platform | File | Notes |
|----------|------|-------|
| **macOS (Apple Silicon)** | `ProfileIsolator-macos-aarch64.dmg` | M1 / M2 / M3 / M4 (includes macOS 26 layered icon) |
| **macOS (Intel)** | `ProfileIsolator-macos-x86_64.dmg` | Intel x86_64 Macs |
| **Windows (x64)** | `ProfileIsolator-windows-x64-setup.exe` | NSIS installer (Start Menu & uninstaller) |
| **Windows (x64)** | `ProfileIsolator.exe` | Portable single-file exe (requires WebView2; built into Win11) |
| **Windows (x64)** | `ProfileIsolator-windows-x64-portable.zip` | Portable exe + quick-start readme |
| **Linux (x86_64)** | `ProfileIsolator-linux-x86_64.AppImage` | Portable AppImage (glibc 2.35+) |
| **Linux (x86_64)** | `ProfileIsolator-linux-x86_64.deb` | Debian / Ubuntu package |
| **All platforms** | `SHA256SUMS.txt` | Unified SHA-256 checksums |

- **macOS (manual `.dmg`)**: bundles are ad-hoc signed but not Apple-notarized. After dragging to `/Applications`, allow it in **System Settings → Privacy & Security → Open Anyway**, or run:
  ```bash
  xattr -cr "/Applications/Profile Isolator.app"
  ```
- **Linux**:
  ```bash
  # AppImage
  chmod +x ProfileIsolator-linux-x86_64.AppImage && ./ProfileIsolator-linux-x86_64.AppImage

  # Debian / Ubuntu
  sudo apt install ./ProfileIsolator-linux-x86_64.deb
  ```
- **Verify downloads**:
  ```bash
  # macOS
  shasum -a 256 --ignore-missing -c SHA256SUMS.txt

  # Linux
  sha256sum --ignore-missing -c SHA256SUMS.txt
  ```
  ```powershell
  # Windows (PowerShell)
  Get-FileHash .\ProfileIsolator.exe -Algorithm SHA256
  ```

</details>

---

## Why Profile Isolator?

Juggling work accounts, personal keys, and multiple API providers breaks down quickly when every CLI shares one global dotfile directory:

| Everyday scenario | Default global config | With Profile Isolator |
|-------------------|-----------------------|-----------------------|
| Two terminals on different providers | Editing `~/.codex` overwrites the other terminal | Isolated env vars per terminal, zero collisions |
| Lingering host `OPENAI_API_KEY` | Silently overrides the profile you meant to run | Conflicting host env vars scrubbed before launch |
| Multiple OAuth logins | OS keyring leaks state across profiles | Codex defaults to file-isolated credentials |
| `resume` the same repo across providers | Mismatched history dirs or corrupted SQLite | Opt-in session sharing; SQLite stays strictly isolated |

---

## Highlights

<table>
<tr>
<td width="50%" valign="top">

**Unified 5-CLI Launchpad**
Switch directly between Codex, Claude Code, Gemini CLI, OpenCode, and Qwen Code with official SVG brand icons (`⌘1–⌘5` on macOS / `Alt+1–5`), cross-CLI search (`⌘K` / `Ctrl+K`), drag reordering, and an optional shared working folder override.

</td>
<td width="50%" valign="top">

**Hardened Isolation**
Scrubs conflicting host env vars before launching or copying commands. Keeps `state_5.sqlite` and `opencode.db` (`-wal` / `-shm`) strictly per-profile. Writes a `*` `.gitignore` in profile roots automatically and saves secrets atomically with Unix `0600` permissions.

</td>
</tr>
<tr>
<td width="50%" valign="top">

**One-Click Connection Test**
Probe unsaved drafts right inside the Inspector Drawer. Automatically normalizes `/models`, `/v1/models`, and `/v1beta/models` per engine, reporting HTTP status, latency, and model availability. Uses header-only auth and blocks cross-origin redirects.

</td>
<td width="50%" valign="top">

**Redacted &amp; Encrypted Backup**
Export all 5 CLIs as a **redacted template** (strips placeholders on fresh import and merges non-secret updates while keeping local keys on overwrite) or an **AES-256-GCM encrypted archive** (PBKDF2-HMAC-SHA256, 210,000 iterations). Excludes sessions, caches, and SQLite.

</td>
</tr>
<tr>
<td width="50%" valign="top">

**System Tray &amp; Update Check**
Launch any profile straight from the system tray or macOS menu bar, with an optional close-to-tray toggle (gracefully skipped on Linux without AppIndicator). Includes quiet update checks with one-click OS upgrade commands.

</td>
<td width="50%" valign="top">

**Visual Forms + Raw Editing**
Configure provider presets, Base URL, models, keys, and session policies visually — or flip to Raw Files for live-validated TOML / JSON / JSONC / `.env` editing with secret masking and masked-overwrite protection.

</td>
</tr>
</table>

---

## Screenshots

<table>
<tr>
<td width="50%">
  <img src="docs/screenshots/inspector-test.png" alt="Inspector Drawer with one-click connection test" /><br />
  <sub><b>Inspector Drawer &amp; Connection Test</b> — presets, live draft probing, file-isolated credentials</sub>
</td>
<td width="50%">
  <img src="docs/screenshots/settings-backup.png" alt="Encrypted backup and update check in Settings" /><br />
  <sub><b>Backup &amp; Migration</b> — redacted templates, AES-256-GCM encryption, and update checks</sub>
</td>
</tr>
<tr>
<td width="50%">
  <img src="docs/screenshots/diagnostics-health.png" alt="Isolation Health and CLI diagnostics" /><br />
  <sub><b>Isolation Health</b> — detects conflicting host env vars (names only), keyring mode, and all 5 CLIs</sub>
</td>
<td width="50%">
  <img src="docs/screenshots/storage-view.png" alt="Sessions and Storage view" /><br />
  <sub><b>Sessions &amp; Storage</b> — bulk session sharing, cache cleanup, and Codex <code>.sandbox-bin</code> relocation</sub>
</td>
</tr>
</table>

> All screenshots use sanitized demo data — no real API keys or private endpoints.

---

## Quick Start

1. **Pick a CLI**: click the top tab bar or press `⌘1–⌘5` (macOS) / `Alt+1–5`.
2. **Create a profile**: press `⌘N` / `Ctrl+N`, choose a provider preset, or import your existing default CLI folder.
3. **Configure &amp; test**: click a card to open the drawer, set Base URL, model, and API key → click **Test** → save with `⌘S` / `Ctrl+S`.
4. **Launch side-by-side**: click **Launch** (`⌘↵` / `Ctrl+↵`) to open an isolated terminal, or use the card `⋯` menu to **Open isolated terminal** or **Copy env command**.

---

## Supported CLIs &amp; Isolation Map

| CLI | Injected Env Var(s) | Primary Config | Credentials / `.env` | Sessions |
|-----|---------------------|----------------|----------------------|----------|
| **Codex CLI** | `CODEX_HOME` | `config.toml` | `auth.json` | Isolated / Project view / Shared (`state_5.sqlite` isolated) |
| **Claude Code** | `CLAUDE_CONFIG_DIR` | `settings.json` | `.credentials.json` | Isolated / Shared `projects/` |
| **Gemini CLI** | `GEMINI_CLI_HOME` | `.gemini/settings.json` | `.gemini/.env` | Isolated / Shared `.gemini/tmp/` |
| **OpenCode** | `OPENCODE_CONFIG_DIR` + 4 `XDG_*_HOME` vars | `opencode.json` | `data/opencode/auth.json` | Isolated per-profile `data/opencode/opencode.db` |
| **Qwen Code** | `QWEN_HOME` | `settings.json` | `.env` | Isolated / Shared `tmp/` |

> **Note**: Claude stores its API key, Base URL, and model under `settings.json` → `env` (`ANTHROPIC_*`), preferring `ANTHROPIC_AUTH_TOKEN` (`Bearer`) ahead of `ANTHROPIC_API_KEY` (`x-api-key`). Profiles start **Isolated** by default; enabling **Shared** links history directories via **NTFS junctions** (Windows) or **symlinks** (macOS / Linux).

<details>
<summary>Supported terminals</summary>

<br />

- **macOS**: iTerm2, Ghostty, Warp (unique temp launch configs prevent concurrent overwrites), Kitty, Alacritty, WezTerm, Terminal.app
- **Windows**: Windows Terminal, PowerShell 7 (`pwsh`), Windows PowerShell, Command Prompt
- **Linux**: `$TERMINAL`, `x-terminal-emulator`, GNOME Terminal, Konsole, Kitty, Alacritty, WezTerm, Ghostty, Foot, xfce4-terminal, Tilix, xterm
- Custom terminal command templates are also supported in **Settings → Default Terminal**.

</details>

<details>
<summary>Default storage locations</summary>

<br />

| Purpose | macOS / Linux | Windows |
|---------|---------------|---------|
| Codex Profiles | `~/CodexProfiles/<name>` | `%USERPROFILE%\CodexProfiles\<name>` |
| Claude Profiles | `~/ClaudeProfiles/<name>` | `%USERPROFILE%\ClaudeProfiles\<name>` |
| Gemini Profiles | `~/GeminiProfiles/<name>` | `%USERPROFILE%\GeminiProfiles\<name>` |
| OpenCode Profiles | `~/OpenCodeProfiles/<name>` | `%USERPROFILE%\OpenCodeProfiles\<name>` |
| Qwen Profiles | `~/QwenProfiles/<name>` | `%USERPROFILE%\QwenProfiles\<name>` |
| App Settings | `~/.profile-isolator/` | `%USERPROFILE%\.profile-isolator\` |

All profile roots can be migrated together to another folder or drive from **Sessions &amp; Storage**.

</details>

<details>
<summary>Build from source &amp; project structure</summary>

<br />

**Prerequisites**: Node.js 20+ (22 LTS recommended) and Rust stable (`rustfmt`, `clippy`).

- **macOS**: `xcode-select --install`
- **Windows**: Visual Studio Build Tools (C++ desktop workload) + WebView2 Runtime
- **Linux (Debian / Ubuntu)**:
  ```bash
  sudo apt-get update && sudo apt-get install -y \
    libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
    librsvg2-dev libxdo-dev libssl-dev pkg-config patchelf
  ```

**Commands**:
```bash
cd desktop
npm ci
npm run typecheck                                          # Strict TypeScript check
npm test                                                   # Frontend Vitest suite
cargo test --manifest-path src-tauri/Cargo.toml --locked   # Rust backend tests
npm run tauri dev                                          # Desktop dev server
npm run dev                                                # Browser UI preview (mock backend)
npm run tauri build -- --no-bundle                         # Optimized native binary
```

Icon generators live at `desktop/make_ios_icon.py` and `desktop/make_macos26_icon.py` (`scripts/build-macos-icon.sh` compiles the macOS 26 layered `AppIcon.icon` into `Assets.car` during macOS builds).

```text
├── .github/workflows/  # Multi-OS CI (ci.yml) & Release pipeline (release.yml)
├── desktop/
│   ├── src/            # React + TypeScript UI (Launchpad, Inspector, parsers, Vitest)
│   └── src-tauri/      # Tauri v2 + Rust core (5 CLIs, probes, tray, encrypted backup, isolation)
├── docs/               # Release guide (RELEASING.md), brand icons, and screenshots
├── scripts/            # macOS icon compilation and DMG verification scripts
└── packaging/          # Windows portable bundle notes
```

> Legacy Windows-only PowerShell and Python prototypes were retired in v2.0.0 and remain available at tag [`v1.0.8`](https://github.com/lottshin/profile-isolator/tree/v1.0.8).

</details>

---

## License &amp; Links

[MIT License](LICENSE) · [Release Notes](RELEASE_NOTES.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Releasing Guide](docs/RELEASING.md)
