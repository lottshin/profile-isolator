# Contributing

Thanks for considering a contribution to **Profile Isolator**!

## Development Setup

Profile Isolator is a Tauri v2 + React + TypeScript desktop app living under `desktop/`.

### Prerequisites (All Platforms)

- **Node.js 20+** (22 LTS recommended) & `npm`
- **Rust stable** (`rustup`, including `rustfmt` and `clippy`)

### Platform-Specific Build Dependencies

- **Windows**: Visual Studio Build Tools (Desktop development with C++) + WebView2 Runtime (preinstalled on Windows 11).
- **macOS**: Xcode Command Line Tools (`xcode-select --install`).
- **Linux (Debian / Ubuntu)**:
  ```bash
  sudo apt-get update
  sudo apt-get install -y \
    libwebkit2gtk-4.1-dev \
    libgtk-3-dev \
    libayatana-appindicator3-dev \
    librsvg2-dev \
    libxdo-dev \
    libssl-dev \
    pkg-config \
    patchelf
  ```

### Running Locally

```bash
cd desktop
npm ci
npm run tauri dev
```

#### Browser UI Preview (Mock Mode)

To iterate quickly on frontend styling or test Windows / macOS / Linux chrome layouts in a standard browser without compiling Rust:

```bash
cd desktop
npm run dev
```

Open `http://localhost:1420` — when running outside Tauri, `desktop/src/lib/api.ts` lazily loads `desktop/src/lib/mockApi.ts`, an interactive in-memory mock backend with an OS preview switcher.

## Project Architecture

### Frontend (`desktop/src/`)

- `App.tsx` — thin top-level shell composing hooks, views, inspector drawer, and modals.
- `hooks/` — domain-focused React hooks (`useAllProfiles.ts`, `useInspector.ts`, `useLaunchActions.ts`, `useProfileActions.ts`, `useStorageDiagnostics.ts`, `useConfirmDialog.ts`, `useKeyboardShortcuts.ts`, `useTheme.ts`, `useToast.ts`, `useWindowControls.ts`).
- `lib/parsers/` — modular config parser, serializer, secret-masking, and preset modules (`types.ts`, `toml.ts`, `jsonc.ts`, `dotenv.ts`, `secrets.ts`, `presets.ts`, `index.ts`), re-exported by `lib/configParser.ts`.
- `lib/` — Tauri IPC wrapper (`api.ts`), browser mock backend (`mockApi.ts`), validation (`validation.ts`), OS-aware launch command formatting (`shellCommand.ts`), and Vitest unit tests (`__tests__/`).
- `components/inspector/forms/` — per-CLI visual configuration forms (`FormPrimitives.tsx`, `CodexForm.tsx`, `ClaudeForm.tsx`, `GeminiForm.tsx`, `OpenCodeForm.tsx`, `QwenForm.tsx`) wired into `VisualConfigForm.tsx` and `ProfileInspectorDrawer.tsx`.
- `components/` — launchpad (`launchpad/`), secondary views (`views/`), chrome/layout (`layout/`), modals (`modals/`), and shared UI primitives (`ui/`).
- `i18n/` & `styles/` — English / 简体中文 localization bundles and design-token stylesheets.

### Rust Backend (`desktop/src-tauri/src/`)

- `profiles/` — modular profile orchestration:
  - `mod.rs` — public facade and profile unit tests
  - `lifecycle.rs` — list, ordering, create, import, copy, rename, and delete
  - `files.rs` — config/auth reads & writes, masked-secret guards, stubs, and working directory metadata
  - `launch.rs` — session-view preparation, SQLite detach, environment assembly, and terminal/CLI launch
- `engines/` — per-CLI descriptors and config/secret helpers (`codex.rs`, `claude.rs`, `gemini.rs`, `opencode.rs`, `qwen.rs`, `dotenv.rs`, `secrets.rs`).
- `platform/` — OS abstractions (`cli.rs` parallel timeout-bounded CLI probing, `fs_link.rs` atomic file writes & symlinks/junctions, `terminal.rs`, `opener.rs`, `process.rs`).
- `sessions/`, `storage/`, `config/`, `diagnostics/`, `commands/` — shared session views & SQLite isolation guards, root migration, settings/path resolution, diagnostics, and Tauri IPC command handlers.

## Verification Before Opening a PR

CI (`.github/workflows/ci.yml`) runs these checks across Linux, macOS, and Windows:

```bash
# 1. Frontend typecheck, Vitest unit tests & production bundle
cd desktop
npm run typecheck
npm test
npm run build

# 2. Rust formatting, lints, and unit tests
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked
```

> From the repository root, pass `--manifest-path desktop/src-tauri/Cargo.toml` to the `cargo` commands (for example, `cargo test --manifest-path desktop/src-tauri/Cargo.toml --locked`). `npm test` runs the Vitest suite under `desktop/src/lib/__tests__/`. After frontend and Rust checks pass, CI also verifies a full `npm run tauri build -- --no-bundle` binary build on Linux, macOS, and Windows.

## Guidelines

- **Never commit secrets**: do not commit `auth.json`, `.credentials.json`, `.env`, API keys, or personal profile directories.
- **Cross-platform parity**: avoid OS-specific assumptions outside `desktop/src-tauri/src/platform/`. Keep Windows junctions, POSIX symlinks, path separators, and terminal launchers working cleanly across Windows, macOS, and Linux.
- **Preserve core isolation invariants**:
  - Never share `state_5.sqlite`, `state_5.sqlite-shm`, `state_5.sqlite-wal`, or `state_5.sqlite-journal` across profiles.
  - Use atomic file writes (`write_file_atomic`) for persisted config, auth, and metadata files.
  - Keep `Cargo.toml`, `Cargo.lock`, `tauri.conf.json`, and `package.json` versions in sync.
- **Testing**: add or update Vitest tests (`desktop/src/lib/__tests__/`) for frontend parser, validation, or shell-command logic, and Rust unit tests (`cargo test --locked`) for backend changes.
- **UI & i18n**: maintain both English and 简体中文 strings (`desktop/src/i18n/`) across all 5 CLIs (`Codex`, `Claude Code`, `Gemini CLI`, `OpenCode`, `Qwen Code`) and verify both Light and Dark themes.
- Prefer small, focused pull requests with a clear description of what changed and why.

## Reporting Issues

Please include your OS & architecture, app version (or commit hash), terminal emulator, and steps to reproduce. Always redact API keys and private endpoints.
