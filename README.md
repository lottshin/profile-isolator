<div align="center">

<img src="docs/brand/icon-256.png" alt="Profile Isolator" width="92" />

<h1>Profile Isolator</h1>

<p><strong>每个终端一套 AI 编程 CLI 配置，彻底告别覆盖与串台。</strong></p>

<p>
  支持 <b>Codex CLI</b> · <b>Claude Code</b> · <b>Gemini CLI</b> · <b>OpenCode</b> · <b>Qwen Code</b><br />
  基于 Tauri v2 + Rust 构建，原生支持 Windows · macOS · Linux
</p>

<p>
  <a href="https://github.com/lottshin/profile-isolator/releases/latest"><img src="https://img.shields.io/github/v/release/lottshin/profile-isolator?style=flat-square&color=2563eb&label=release" alt="Release" /></a>
  <a href="https://github.com/lottshin/profile-isolator/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/lottshin/profile-isolator/ci.yml?branch=main&style=flat-square&label=CI" alt="CI" /></a>
  <a href="https://github.com/lottshin/profile-isolator/releases"><img src="https://img.shields.io/github/downloads/lottshin/profile-isolator/total?style=flat-square&color=0ea5e9&label=downloads" alt="Downloads" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-10b981?style=flat-square" alt="MIT License" /></a>
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-475569?style=flat-square" alt="Platforms" />
</p>

<p>
  <b>简体中文</b> · <a href="README.en.md">English</a> · <a href="#安装">快速安装</a> · <a href="#界面预览">界面预览</a> · <a href="RELEASE_NOTES.md">更新日志</a>
</p>

<br />

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/main-ui-zh-dark.png" />
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/main-ui-zh.png" />
  <img src="docs/screenshots/main-ui-zh.png" alt="Profile Isolator 启动台（示例数据，不含真实密钥）" width="920" />
</picture>

</div>

---

## 安装

<table>
<tr>
<td width="50%" valign="top">

**macOS（Homebrew，推荐）**

自动区分 Apple Silicon / Intel，校验 SHA-256，并在安装后自动清除未公证应用的 `com.apple.quarantine` 属性。

```bash
brew install --cask lottshin/tap/profile-isolator

# 升级
brew update && brew upgrade --cask profile-isolator
```

</td>
<td width="50%" valign="top">

**Windows（Scoop）**

自动校验 SHA-256，注册 `ProfileIsolator.exe` 命令并创建开始菜单快捷方式。

```powershell
scoop bucket add lottshin https://github.com/lottshin/scoop-bucket
scoop install lottshin/profile-isolator

# 升级
scoop update; scoop update profile-isolator
```

</td>
</tr>
</table>

Linux 与手动安装包请前往 **[GitHub Releases](https://github.com/lottshin/profile-isolator/releases/latest)**（提供 `.dmg`、`.exe` 安装/便携版、`.AppImage`、`.deb` 及 `SHA256SUMS.txt`）。

<details>
<summary>查看全部安装包、macOS 手动放行说明、Linux 命令与 SHA-256 校验</summary>

<br />

| 平台 | 文件 | 说明 |
|------|------|------|
| **macOS (Apple Silicon)** | `ProfileIsolator-macos-aarch64.dmg` | M1 / M2 / M3 / M4（内置 macOS 26 分层图标） |
| **macOS (Intel)** | `ProfileIsolator-macos-x86_64.dmg` | Intel x86_64 Mac |
| **Windows (x64)** | `ProfileIsolator-windows-x64-setup.exe` | NSIS 安装包（开始菜单 / 卸载） |
| **Windows (x64)** | `ProfileIsolator.exe` | 免安装便携单文件（需 WebView2，Win11 自带） |
| **Windows (x64)** | `ProfileIsolator-windows-x64-portable.zip` | 便携版 + 简短说明 |
| **Linux (x86_64)** | `ProfileIsolator-linux-x86_64.AppImage` | 便携 AppImage（glibc 2.35+） |
| **Linux (x86_64)** | `ProfileIsolator-linux-x86_64.deb` | Debian / Ubuntu 安装包 |
| **全平台** | `SHA256SUMS.txt` | 统一 SHA-256 校验和 |

- **macOS 手动 `.dmg`**：安装包已做 ad-hoc 封包签名，但开源构建未经过 Apple 付费公证。拖入 `/Applications` 后若首次提示阻止，请在 **系统设置 → 隐私与安全性 → 仍要打开** 放行，或运行：
  ```bash
  xattr -cr "/Applications/Profile Isolator.app"
  ```
- **Linux**：
  ```bash
  # AppImage
  chmod +x ProfileIsolator-linux-x86_64.AppImage && ./ProfileIsolator-linux-x86_64.AppImage

  # Debian / Ubuntu
  sudo apt install ./ProfileIsolator-linux-x86_64.deb
  ```
- **校验下载**：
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

## 为什么做这个工具？

同时用公司账号、个人账号、中转站和多家模型供应商跑 AI 编程 CLI 时，全局配置目录很快就会打架：

| 常见场景 | 默认全局配置 | 使用 Profile Isolator |
|----------|--------------|-----------------------|
| 两个终端同时跑不同供应商 | 改 `~/.codex` 会把另一个终端覆盖 | 每个终端独立环境变量，互不干扰 |
| 宿主机残留 `OPENAI_API_KEY` | 静默劫持你刚切好的配置 | 启动前按引擎自动清理冲突环境变量 |
| 多账号混用 OAuth 登录态 | 写进系统钥匙串后跨配置串台 | Codex 默认文件凭据存储，按配置隔离 |
| 同一仓库跨供应商 `resume` | 历史目录对不齐或并发写坏 SQLite | 按需共享会话，SQLite 始终严格隔离 |

---

## 核心特性

<table>
<tr>
<td width="50%" valign="top">

**5 大 CLI 统一启动台**
官方品牌 SVG 图标直切 Codex、Claude Code、Gemini CLI、OpenCode、Qwen Code。支持 `⌘1–⌘5`（macOS）/ `Alt+1–5` 切换、`⌘K` / `Ctrl+K` 跨引擎搜索、拖拽排序，以及临时指定统一启动目录。

</td>
<td width="50%" valign="top">

**硬隔离与防串台**
启动 CLI 或复制命令前自动清除宿主机冲突环境变量；`state_5.sqlite`、`opencode.db`（含 `-wal` / `-shm`）绝不跨配置共享；根目录自动写入 `*` 规则的 `.gitignore`；敏感文件原子写入并设为 Unix `0600`。

</td>
</tr>
<tr>
<td width="50%" valign="top">

**一键连通性测试**
在配置抽屉里直接测试当前草稿（无需先保存），按引擎自动规整 `/models`、`/v1/models`、`/v1beta/models`，返回状态码、延迟与模型匹配结果。仅走请求头鉴权，禁止跨源重定向泄漏密钥。

</td>
<td width="50%" valign="top">

**脱敏 / 加密备份迁移**
一键导出全部 5 个 CLI 的配置：可选**脱敏模板**（新建时自动清空占位符，覆盖时字段级保留本地真实密钥）或 **AES-256-GCM 加密包**（PBKDF2-HMAC-SHA256 210,000 次迭代）。自动排除会话、缓存与 SQLite。

</td>
</tr>
<tr>
<td width="50%" valign="top">

**系统托盘 & 轻量更新**
常驻系统托盘 / macOS 菜单栏，直接一键启动任意配置，可选关闭窗口时最小化到托盘（Linux 缺失 AppIndicator 时自动降级不崩溃）。内置轻量更新检查与对应系统的升级命令复制。

</td>
<td width="50%" valign="top">

**可视配置 + 源码直编**
每个 CLI 均提供供应商预设与可视化表单，也可一键切到 Raw 模式实时编辑 TOML / JSON / JSONC / `.env`，内置语法校验、密钥脱敏只读保护与防掩码覆盖守卫。

</td>
</tr>
</table>

---

## 界面预览

<table>
<tr>
<td width="50%">
  <img src="docs/screenshots/inspector-test.png" alt="配置抽屉与一键连通性测试" /><br />
  <sub><b>配置抽屉 & 一键连通性测试</b> — 预设切换、实时草稿测速、文件凭据隔离</sub>
</td>
<td width="50%">
  <img src="docs/screenshots/settings-backup.png" alt="AES-256-GCM 加密备份与更新检查" /><br />
  <sub><b>备份与迁移</b> — 脱敏模板 / AES-256-GCM 加密导出导入与版本检查</sub>
</td>
</tr>
<tr>
<td width="50%">
  <img src="docs/screenshots/diagnostics-health.png" alt="隔离体检与 CLI 状态" /><br />
  <sub><b>隔离体检</b> — 检测冲突宿主机变量（不回显值）、Keyring 与 5 个 CLI 状态</sub>
</td>
<td width="50%">
  <img src="docs/screenshots/storage-view.png" alt="会话共享与缓存存储" /><br />
  <sub><b>会话与存储</b> — 批量会话共享、缓存清理与 Codex <code>.sandbox-bin</code> 迁移</sub>
</td>
</tr>
</table>

> 以上截图均使用脱敏演示数据，不含任何真实密钥或线上端点。

---

## 快速上手

1. **选择 CLI**：顶部栏点击或按 `⌘1–⌘5`（macOS）/ `Alt+1–5` 切换目标引擎。
2. **新建配置**：按 `⌘N` / `Ctrl+N`，挑选供应商预设或直接导入本机现有默认配置。
3. **填写并测试**：点击卡片滑出抽屉，填好 Base URL、模型与 API Key → 点击 **测试** 验证连通性 → `⌘S` / `Ctrl+S` 保存。
4. **并行启动**：点击 **启动**（或 `⌘↵` / `Ctrl+↵`）拉起独立终端；也可通过卡片 `⋯` 菜单 **打开隔离终端** 或 **复制启动命令**。

---

## 支持的 CLI 与隔离机制

| CLI | 注入环境变量 | 主配置 | 凭证 / `.env` | 会话策略 |
|-----|-------------|--------|--------------|----------|
| **Codex CLI** | `CODEX_HOME` | `config.toml` | `auth.json` | 独立 / 项目视图 / 共享（`state_5.sqlite` 严格隔离） |
| **Claude Code** | `CLAUDE_CONFIG_DIR` | `settings.json` | `.credentials.json` | 独立 / 共享 `projects/` |
| **Gemini CLI** | `GEMINI_CLI_HOME` | `.gemini/settings.json` | `.gemini/.env` | 独立 / 共享 `.gemini/tmp/` |
| **OpenCode** | `OPENCODE_CONFIG_DIR` + 4 个 `XDG_*_HOME` | `opencode.json` | `data/opencode/auth.json` | 每配置独立 `data/opencode/opencode.db` |
| **Qwen Code** | `QWEN_HOME` | `settings.json` | `.env` | 独立 / 共享 `tmp/` |

> **说明**：Claude 的 API Key / Base URL / 模型位于 `settings.json` 的 `env`（`ANTHROPIC_*`），优先使用 `ANTHROPIC_AUTH_TOKEN`（`Bearer`），其次 `ANTHROPIC_API_KEY`（`x-api-key`）。支持共享会话的引擎默认保持**独立会话**，手动开启后通过 **NTFS Junction**（Windows）或 **符号链接**（macOS / Linux）连接共享目录。

<details>
<summary>支持的终端列表</summary>

<br />

- **macOS**：iTerm2、Ghostty、Warp（独立临时启动配置防并发覆盖）、Kitty、Alacritty、WezTerm、Terminal.app
- **Windows**：Windows Terminal、PowerShell 7 (`pwsh`)、Windows PowerShell、Command Prompt
- **Linux**：`$TERMINAL`、`x-terminal-emulator`、GNOME Terminal、Konsole、Kitty、Alacritty、WezTerm、Ghostty、Foot、xfce4-terminal、Tilix、xterm
- 也可在 **偏好设置 → 默认终端** 中填写自定义命令模板。

</details>

<details>
<summary>默认存储路径</summary>

<br />

| 用途 | macOS / Linux | Windows |
|------|---------------|---------|
| Codex Profiles | `~/CodexProfiles/<name>` | `%USERPROFILE%\CodexProfiles\<name>` |
| Claude Profiles | `~/ClaudeProfiles/<name>` | `%USERPROFILE%\ClaudeProfiles\<name>` |
| Gemini Profiles | `~/GeminiProfiles/<name>` | `%USERPROFILE%\GeminiProfiles\<name>` |
| OpenCode Profiles | `~/OpenCodeProfiles/<name>` | `%USERPROFILE%\OpenCodeProfiles\<name>` |
| Qwen Profiles | `~/QwenProfiles/<name>` | `%USERPROFILE%\QwenProfiles\<name>` |
| 应用设置 | `~/.profile-isolator/` | `%USERPROFILE%\.profile-isolator\` |

可在 **会话与存储** 页面将全部配置根目录统一迁移到任意路径或磁盘。

</details>

<details>
<summary>从源码构建与项目结构</summary>

<br />

**依赖**：Node.js 20+（推荐 22 LTS）、Rust stable（含 `rustfmt` / `clippy`）。

- **macOS**：`xcode-select --install`
- **Windows**：Visual Studio Build Tools（C++ 桌面开发）+ WebView2 运行时
- **Linux (Debian / Ubuntu)**：
  ```bash
  sudo apt-get update && sudo apt-get install -y \
    libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
    librsvg2-dev libxdo-dev libssl-dev pkg-config patchelf
  ```

**常用命令**：
```bash
cd desktop
npm ci
npm run typecheck                                          # TypeScript 类型检查
npm test                                                   # 前端 Vitest 单测
cargo test --manifest-path src-tauri/Cargo.toml --locked   # Rust 后端单测
npm run tauri dev                                          # 桌面端开发预览
npm run dev                                                # 纯浏览器 Mock 预览
npm run tauri build -- --no-bundle                         # 构建原生发布二进制
```

图标资源生成脚本：`desktop/make_ios_icon.py` 与 `desktop/make_macos26_icon.py`（macOS 26 分层图标由 `scripts/build-macos-icon.sh` 在打包时编译为 `Assets.car`）。

```text
├── .github/workflows/  # 多平台 CI（ci.yml）与发布流水线（release.yml）
├── desktop/
│   ├── src/            # React + TypeScript 前端（启动台、抽屉、解析器、Vitest）
│   └── src-tauri/      # Tauri v2 + Rust 后端（5 引擎、连接测试、托盘、加密备份、隔离）
├── docs/               # 发版指南（RELEASING.md）、品牌图标与界面截图
├── scripts/            # macOS 图标编译与 DMG 校验脚本
└── packaging/          # Windows 便携版说明
```

> 早期仅限 Windows 的 PowerShell / Python 脚本已于 v2.0.0 归档在 [`v1.0.8`](https://github.com/lottshin/profile-isolator/tree/v1.0.8)。

</details>

---

## 许可证与相关文档

[MIT License](LICENSE) · [更新日志](RELEASE_NOTES.md) · [贡献指南](CONTRIBUTING.md) · [安全策略](SECURITY.md) · [发版流程](docs/RELEASING.md)
