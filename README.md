# Profile Isolator

**中文** | [English](README.en.md)

<p align="center">
  <img src="docs/brand/icon-256.png" alt="Profile Isolator icon" width="120" />
</p>

<p align="center">
  <b>跨平台多 AI CLI 供应商配置隔离管理器</b><br/>
  支持 <b>Codex CLI · Claude Code · Gemini CLI · OpenCode · Qwen Code</b> —— 每个终端一套 API、模型与密钥，Windows / macOS / Linux 全平台互不串台
</p>

<p align="center">
  <img src="docs/screenshots/main-ui.png" alt="Profile Isolator 主界面（演示数据，已脱敏）" width="900" />
</p>

> 截图仅为界面示意：**profile 名 / 路径 / 接口地址均为示例**，不含真实 Key。

<p align="center">
  <a href="https://github.com/lottshin/profile-isolator/releases"><img src="https://img.shields.io/github/v/release/lottshin/profile-isolator?label=release" alt="release" /></a>
  <a href="https://github.com/lottshin/profile-isolator/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/lottshin/profile-isolator/ci.yml?branch=main&label=CI" alt="CI" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="license" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-blue" alt="platform" />
</p>

## 解决什么问题

并行使用多套 AI 编程 CLI 或多个模型供应商时，常见痛点是全局配置目录互相覆盖：

| 场景 | 默认全局配置 | 使用 Profile Isolator |
|------|--------------|-----------------------|
| 终端 A：Codex + 供应商 X | 修改 `~/.codex` | 启动 profile「供应商 X」 |
| 终端 B：Codex + 供应商 Y（同时） | 再改全局，终端 A 也被影响 | 启动 profile「供应商 Y」 |
| 同时并行使用 Claude / Gemini / OpenCode / Qwen | 反复覆盖全局环境变量或配置文件 | 在 **启动台** 一键启动 5 大 AI CLI 各自隔离配置 |
| 同一项目跨供应商 `resume` | 会话目录对不齐或全库慢扫 | 按需共享会话 + Codex 项目专属会话视图 + SQLite 严格隔离 |

**核心原理**：为每个 profile 维护独立配置目录，启动终端时注入隔离环境变量；支持会话共享的引擎按需通过 **Windows NTFS Junction** 或 **macOS / Linux 符号链接**共享会话目录，同时严格隔离 `state_5.sqlite` 与 `opencode.db`（含 `-shm` / `-wal` / `-journal`）防止并发写库损坏。

### 支持的 5 大 AI CLI

| CLI | 隔离环境变量 | 主配置 | 凭证 / 环境变量 | 会话策略 |
|-----|-------------|--------|-----------------|----------|
| **Codex CLI** | `CODEX_HOME` | `config.toml` | `auth.json`（默认 `cli_auth_credentials_store = "file"`） | 独立会话 / 项目视图 / 全局共享（`state_5.sqlite` 与 `.codex-global-state.json` 严格隔离） |
| **Claude Code** | `CLAUDE_CONFIG_DIR` | `settings.json` | `.credentials.json`（MCP OAuth） | 独立会话 / 共享会话 `projects/` |
| **Gemini CLI** | `GEMINI_CLI_HOME` | `.gemini/settings.json` | `.gemini/.env` | 独立会话 / 共享会话 `.gemini/tmp/` |
| **OpenCode** | `OPENCODE_CONFIG_DIR` + `XDG_CONFIG_HOME` / `XDG_DATA_HOME` / `XDG_STATE_HOME` / `XDG_CACHE_HOME` | `opencode.json` | `data/opencode/auth.json` | 每个配置独立 `data/opencode/opencode.db`（SQLite 隔离） |
| **Qwen Code** | `QWEN_HOME` | `settings.json` | `.env` | 独立会话 / 共享会话 `tmp/` |

> 说明：Claude 的 API Key / Base URL / 模型位于 **`settings.json` → `env`**（`ANTHROPIC_*`），而非 `.credentials.json`；OpenCode 启动时同时注入 `OPENCODE_CONFIG_DIR` 及全部 4 个 XDG 目录变量（`XDG_CONFIG_HOME` / `XDG_DATA_HOME` / `XDG_STATE_HOME` / `XDG_CACHE_HOME`），确保配置、凭据、状态、缓存与 `opencode.db` 彻底隔离。

## 功能一览

- **全平台原生支持（Windows / macOS / Linux）**：原生路径与文件管理器打开（Explorer / Finder / `xdg-open`）、macOS 原生沉浸式红绿灯安全区与极简标题栏、OS 对应快捷键提示（`⌘` / `Ctrl`）
- **端到端隔离保障**：
  - **启动时清理冲突环境变量**：启动 CLI 或复制启动命令前，按引擎清除宿主机残留的 API Key、Base URL 与模型覆盖变量（POSIX `unset` / PowerShell `Remove-Item Env:` / `cmd` `set KEY=`），可在 **偏好设置 → 隔离策略** 中随时开关
  - **显式会话策略（`sessionPolicy`）**：每个配置通过 `.profile-meta.json` 明确记录 `独立会话` / `项目视图`（Codex）/ `共享会话`；标记为 `独立会话` 的配置启动时绝不会静默建立共享链接；Codex 会话回写采用文件锁（`.promote.lock`）+ 临时文件原子替换，避免并发竞争
  - **Codex 文件凭据隔离**：新建 Codex 配置默认写入 `cli_auth_credentials_store = "file"`（抽屉内提供开关），避免 OAuth 登录态写入系统钥匙串导致跨配置串台
  - **存储根目录 `.gitignore` 自动防护**：创建或迁移配置根目录时自动写入 `*` 规则的 `.gitignore`，防止凭据与本地 SQLite 数据库误提交
- **左侧导航栏 + 5 引擎直切启动台（Launchpad）**：
  - 顶部直切栏采用 **5 大 AI CLI 官方品牌矢量图标（SVG，含 2026 新版 Codex 图标）**：`Codex` | `Claude Code` | `Gemini CLI` | `OpenCode` | `Qwen Code`，记住上次停留引擎，支持 **`⌘1–⌘5`（macOS） / `Alt+1–5`** 切换引擎与 **`⌘N` / `Ctrl+N`** 直接为当前引擎新建配置
  - 顶部上下文栏集中呈现当前引擎根目录（点击直达文件管理器）、未安装 CLI 警告胶囊（点击直达诊断）、可选的**统一启动目录（Shared Project Folder）**覆盖与终端快捷选择
  - 支持**跨 CLI 搜索**（`⌘K` / `Ctrl+K`）：过滤当前引擎卡片的同时，若其他 CLI 也有匹配项即刻出现「其他引擎也有匹配」跳转条；支持手柄拖动排序、卡片目录芯片快选、`待配置` 芯片直达密钥输入，以及边缘自适应卡片 `⋯` 菜单（内置 **打开隔离终端** 与 **复制启动命令**）
- **右侧滑出式配置抽屉（Inspector Drawer）**：
  - 点击任意卡片滑出配置抽屉，完整支持 5 大 CLI 的**预设（自动高亮匹配项且保留已填密钥）、Base URL / 模型、API Key 掩码与显示（含 Qwen `DASHSCOPE_API_KEY` / `OPENAI_API_KEY` 切换、Codex `cli_auth_credentials_store = "file"` 开关）、工作目录与 CLI 参数、终端覆盖、分段式会话策略切换**
  - 底部 **启动分体按钮（Split Button）** 支持直接启动 CLI、**打开隔离终端** 或 **复制 OS 自适应隔离启动命令**（默认附带环境变量清理；OpenCode 自动包含 `OPENCODE_CONFIG_DIR` 与全部 4 个 `XDG_*_HOME` 变量），并内置 **连通性测试** 快速验证当前配置的接口与凭证可用性
  - 一键切换 **源码文件（Raw Files）** 模式，支持实时 **TOML / JSON / JSONC / `.env`** 语法校验、全引擎凭证脱敏只读保护与防覆盖守卫、实时配置名合法性/重名校验、未保存更改切换拦截、`⌘S` / `Ctrl+S` 原子写入（临时文件 + `fsync` + Unix `0600` 权限）与 `⌘↵` / `Ctrl+↵` 直接启动
- **系统托盘快捷启动**：常驻系统托盘 / macOS 菜单栏，直接呼出主窗口或一键启动配置（可在偏好设置开启关闭窗口时最小化到托盘）
- **多终端自动识别与多环境变量注入**：
  - **Windows**：Windows Terminal、PowerShell 7 (`pwsh`)、Windows PowerShell、Command Prompt
  - **macOS**：iTerm2、Ghostty、Warp（独立临时启动配置防并发覆盖）、Kitty、Alacritty、WezTerm、Terminal.app
  - **Linux**：`$TERMINAL`、`x-terminal-emulator`、GNOME Terminal、Konsole、Kitty、Alacritty、WezTerm、Ghostty、Foot、xfce4-terminal、Tilix、xterm
  - 启动台支持快捷切换终端，**偏好设置（Settings）** 支持自定义终端命令模板与占位符芯片
- **独立的「会话与存储」「环境诊断」「偏好设置」视图**：
  - **会话与存储（Sessions & Storage）**：优先展示已有配置的 CLI 引擎（空引擎自动折叠）、批量开启会话共享、缓存清理（含 OpenCode `cache/`）、Codex `.sandbox-bin` 缓存目录迁移，以及附带实时目标目录预览的全引擎统一迁移
  - **环境诊断（Diagnostics）**：顶部新增 **隔离体检（Isolation Health）**（仅展示宿主机冲突环境变量名、检测 Codex keyring 模式、跨卷共享回退、工作区项目级覆盖文件与根目录 `.gitignore`），配合 5 大 CLI 并行路径/版本检测、已安装终端清单与分引擎 Doctor 报告
  - **偏好设置（Settings）**：**浅色 / 深色（Light / Dark）** 主题切换、语言切换、**隔离策略（启动时清理冲突环境变量）**、**关闭时最小化到托盘**、默认终端模板、**备份与迁移**（脱敏模板导出 / AES-256-GCM 加密备份与恢复，支持冲突跳过或覆盖）、**检查更新**与版本关于信息
- **明暗主题与语言切换**：首次启动跟随系统外观，左下角提供**浅色 / 深色**切换按钮与 **EN / 中文** 切换按钮

## 下载

前往 [GitHub Releases](https://github.com/lottshin/profile-isolator/releases) 下载对应平台安装包：

| 平台 | 文件 | 说明 |
|------|------|------|
| **Windows (x64)** | `ProfileIsolator.exe` | 免安装便携单文件（需 WebView2，Win11 通常自带） |
| **Windows (x64)** | `ProfileIsolator-windows-x64-portable.zip` | 便携 exe + 简短使用说明 |
| **Windows (x64)** | `ProfileIsolator-windows-x64-setup.exe` | NSIS 安装包（开始菜单 / 标准卸载） |
| **macOS (Apple Silicon)** | `ProfileIsolator-macos-aarch64.dmg` | M1 / M2 / M3 / M4 |
| **macOS (Intel)** | `ProfileIsolator-macos-x86_64.dmg` | Intel x86_64 Mac |
| **Linux (x86_64)** | `ProfileIsolator-linux-x86_64.AppImage` | 便携 AppImage（glibc 2.35+） |
| **Linux (x86_64)** | `ProfileIsolator-linux-x86_64.deb` | Debian / Ubuntu 安装包 |
| **全平台** | `SHA256SUMS.txt` | 统一 SHA-256 校验和 |

### 平台安装提示

- **Windows（Scoop）**：自动校验 SHA-256，注册 `ProfileIsolator.exe` 命令并创建开始菜单快捷方式：
  ```powershell
  # 安装
  scoop bucket add lottshin https://github.com/lottshin/scoop-bucket
  scoop install lottshin/profile-isolator

  # 升级
  scoop update; scoop update profile-isolator
  ```
- **macOS（推荐 Homebrew）**：自动识别 Apple Silicon / Intel、校验 SHA-256；因开源构建未经过 Apple Developer 公证，安装后会通过 `postflight_steps` 自动移除 `com.apple.quarantine` 属性：
  ```bash
  # 安装
  brew install --cask lottshin/tap/profile-isolator

  # 升级
  brew upgrade --cask profile-isolator
  ```
- **macOS（手动 `.dmg`）**：安装包已做 ad-hoc 封包签名，但开源构建未经过 Apple 付费公证；首次拖入 `/Applications` 打开时，可在 **系统设置 → 隐私与安全性 → 仍要打开** 直接放行，或在终端执行：
  ```bash
  xattr -cr "/Applications/Profile Isolator.app"
  ```
- **Linux**：
  ```bash
  # AppImage
  chmod +x ProfileIsolator-linux-x86_64.AppImage
  ./ProfileIsolator-linux-x86_64.AppImage

  # Debian / Ubuntu (.deb)
  sudo apt install ./ProfileIsolator-linux-x86_64.deb
  ```
- **校验下载**：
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

维护者发版流程见 [docs/RELEASING.md](docs/RELEASING.md)。

## 快速使用（多供应商并行）

1. 打开应用，默认进入 **启动台（Launchpad）**，顶部栏通过官方品牌图标（或 `⌘1–⌘5` / `Alt+1–5`）直切 **Codex / Claude Code / Gemini CLI / OpenCode / Qwen Code**
2. 点击右上角 **+ 新建配置**（或按 `⌘N` / `Ctrl+N`，默认选中当前引擎；支持服务商预设或导入现有 `~/.codex` / `~/.claude` / `~/.gemini` / `~/.config/opencode` / `~/.qwen`）
3. 点击卡片或 **配置** 滑出右侧配置抽屉，在同一页面填写 Base URL、模型、API Key 与工作目录 → 保存（`⌘S` / `Ctrl+S`）
4. 通过卡片右上角 `⋯` 菜单快速复制配置、**打开隔离终端** 或 **复制启动命令**（便于直接在已有终端中执行 `codex mcp list`、`opencode auth login` 等命令）
5. 如需在同一个代码仓库中同时开启多个 CLI / 供应商，可在启动台上下文栏点击 **指定统一目录…** 设置临时统一启动目录（也可点击单张卡片的目录芯片快速调整该配置的默认目录）
6. 直接点击各卡片的 **启动**（或在抽屉内按 `⌘↵` / `Ctrl+↵`）→ 多个终端各自持有独立隔离环境变量并行运行
7. 在各 CLI 中输入对应恢复命令（如 `codex resume`、`claude --resume`、`gemini --resume`、`opencode --continue`、`qwen --resume`）即可继续会话

### 默认存储路径

| 用途 | Windows | macOS / Linux |
|------|---------|---------------|
| Codex Profiles | `%USERPROFILE%\CodexProfiles\<name>` | `~/CodexProfiles/<name>` |
| Claude Profiles | `%USERPROFILE%\ClaudeProfiles\<name>` | `~/ClaudeProfiles/<name>` |
| Gemini Profiles | `%USERPROFILE%\GeminiProfiles\<name>` | `~/GeminiProfiles/<name>` |
| OpenCode Profiles | `%USERPROFILE%\OpenCodeProfiles\<name>` | `~/OpenCodeProfiles/<name>` |
| Qwen Profiles | `%USERPROFILE%\QwenProfiles\<name>` | `~/QwenProfiles/<name>` |
| 应用设置 | `%USERPROFILE%\.profile-isolator\` | `~/.profile-isolator/` |

> 可在左侧导航进入 **会话与存储（Sessions & Storage）**，将全部 CLI 存储根目录统一迁移至任意路径。

## 从源码构建

通用依赖：**Node.js 20+**（推荐 22 LTS）与 **Rust stable**（含 `rustfmt` / `clippy`）。

- **Windows**：安装 Visual Studio Build Tools（C++ 桌面开发）与 WebView2 运行时
- **macOS**：安装 Xcode Command Line Tools（`xcode-select --install`）
- **Linux (Debian / Ubuntu)**：
  ```bash
  sudo apt-get update && sudo apt-get install -y \
    libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
    librsvg2-dev libxdo-dev libssl-dev pkg-config patchelf
  ```

运行、测试与构建：

```bash
cd desktop
npm ci
npm test                           # 前端 Vitest 单元测试（解析器、校验、命令生成）
npm run typecheck                  # TypeScript 严格类型检查
cargo test --manifest-path src-tauri/Cargo.toml --locked  # Rust 后端单元测试
npm run tauri dev                  # 桌面端热重载开发
npm run dev                        # 纯浏览器 UI 预览（按需加载 Mock 后端与三系统视图切换）
npm run tauri build -- --no-bundle # 编译 LTO + strip 优化后的原生可执行文件
```

可选：执行 `python3 desktop/make_ios_icon.py` 重新生成应用与品牌图标。

## 项目结构

```text
├── .github/workflows/  # 多平台 CI（ci.yml）与发版流水线（release.yml）
├── desktop/            # 主程序：Tauri v2 (Rust) + React + TypeScript
│   ├── src/            # 模块化前端（hooks、lib/parsers、分引擎表单、官方品牌图标、Vitest 测试）
│   └── src-tauri/      # 模块化 Rust 后端（5 引擎注册表、原子写盘、并行 CLI 探测、多变量终端启动器、SQLite 隔离）
├── docs/               # 发版指南、品牌图标与界面截图
├── packaging/          # 便携版打包说明
├── README.md           # 中文文档（默认）
├── README.en.md        # English README
├── CONTRIBUTING.md     # 贡献指南
└── SECURITY.md         # 安全策略
```

> 注：早期仅限 Windows 的 PowerShell / Python 旧版脚本已于 v2.0.0 清理，如需查阅仍完整保留在 git tag [`v1.0.8`](https://github.com/lottshin/profile-isolator/tree/v1.0.8) 中。

## 许可证

MIT — 见 [LICENSE](LICENSE)。安全漏洞反馈请参考 [SECURITY.md](SECURITY.md)。
