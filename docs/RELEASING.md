# 发布多平台安装包（CI / Release）

仓库工作流：

- **持续集成**：`.github/workflows/ci.yml`
  - 在 `main` 的 `push` / `pull_request`（自动忽略 `**.md`、`docs/**`、`.github/ISSUE_TEMPLATE/**`、`.github/PULL_REQUEST_TEMPLATE.md`、`LICENSE`）以及手动 `workflow_dispatch` 上运行。注意：`paths-ignore` 假设 `CI` job 未被设为 `main` 的严格必过状态检查（required status checks），否则仅改文档的 PR 会因跳过触发而一直处于 pending 状态。
  - 在 Ubuntu、macOS、Windows 上验证版本号一致性、安装包与图标资源、前端构建与测试、`cargo fmt`、`cargo clippy`、`cargo test`、Tauri 打包与 `pi` CLI 伴生二进制。
- **多平台发版**：`.github/workflows/release.yml`
  - 在推送 `v*` tag 或手动 `workflow_dispatch` 时构建 Windows、macOS、Linux 全平台产物、生成统一 `SHA256SUMS.txt`、发布 GitHub Release，并在正式版 tag 上自动同步 Homebrew Tap 与 Scoop Bucket。

---

## 仓库 Secrets 与包管理器同步

正式版 tag（匹配 `v*` 且**不含 `-`**，例如 `v2.1.0`）发布完成后，`publish` job 会自动执行以下两个可选步骤；若对应 Secret 未配置，步骤会打印提示并以退出码 `0` 跳过，不会阻断发版：

| Secret | 目标仓库与文件 | 同步内容 | 所需权限 |
|--------|----------------|----------|----------|
| `HOMEBREW_TAP_TOKEN` | `lottshin/homebrew-tap`<br>`Casks/profile-isolator.rb` | Apple Silicon / Intel DMG 版本与 SHA-256、`app "Profile Isolator.app"`、`binary "#{appdir}/Profile Isolator.app/Contents/MacOS/pi"`、`postflight_steps` 清除 quarantine | 目标仓库 `Contents: Read and write`（Fine-grained PAT） |
| `SCOOP_BUCKET_TOKEN` | `lottshin/scoop-bucket`<br>`bucket/profile-isolator.json` | `ProfileIsolator-windows-x64-portable.zip` 版本与 SHA-256、`"bin": ["ProfileIsolator.exe", "pi.exe"]` 与快捷方式 | 目标仓库 `Contents: Read and write`（Fine-grained PAT） |

用户端升级命令：

```bash
# macOS (Homebrew)
brew update && brew upgrade --cask profile-isolator
```

```powershell
# Windows (Scoop)
scoop update; scoop update profile-isolator
```

> 注：由于 Cask 位于第三方 tap（`lottshin/tap`），Homebrew 升级前需先执行 `brew update` 以拉取最新配方。

---

## `pi` CLI 伴生二进制打包与校验

`desktop/src-tauri/Cargo.toml` 已通过 `[[bin]] name = "pi"` 声明伴生命令行二进制。执行 `npm run tauri build` 时，Tauri CLI 会先按 `tauri.conf.json` 中的 `beforeBuildCommand` 自动构建前端，再向 Cargo 传入 `--bins`（以及 `tauri/custom-protocol`、Windows 下的 `STATIC_VCRUNTIME=true`、macOS 下的 `MACOSX_DEPLOYMENT_TARGET=11.0`），自动将 `pi` 与桌面主程序一同编译并打入 `.dmg`、NSIS、`.deb` 与 `.AppImage`（**无需**单独预编译 `pi`，也**无需**配置 `bundle.externalBin` sidecar 覆盖，避免重复编译和 NSIS 重复打包 `pi.exe`）。

CI 与 Release 的构建与校验流程：

1. 在 `desktop/` 下执行构建：Linux / Windows 直接运行 `npm run tauri build`（无需 `--config`；Windows 手动触发 `with_installer=false` 走 `--no-bundle` 时同样会编译产出 `pi.exe`）；macOS 保持 `aarch64-apple-darwin` 与 `x86_64-apple-darwin` 分别构建（不使用 `universal-apple-darwin`），先运行 `npm run tauri build -- --target "${TARGET}" --no-bundle` 并通过内联 `--config` 追加 `icons/Assets.car`，再对 `pi` 执行 `codesign --force --sign -` 预签名（`arm64` 下 `ld64` 会自动附加 linker ad-hoc 签名，而 `x86_64` 不会，Tauri 会先签主程序再签次级 `[[bin]]`），最后在重试循环中仅运行 `npm run tauri bundle -- --bundles dmg`。
2. 在构建完成后立即校验实际产物：
   - Linux：`./src-tauri/target/release/pi --version`。
   - Windows：`.\src-tauri\target\release\pi.exe --version`（并校验 `$LASTEXITCODE`）。
   - macOS：校验 `src-tauri/target/<target>/release/pi` 可执行并预签名，随后在 `scripts/verify-dmg.sh` 中对 DMG 内的 `Contents/MacOS/pi` 进行完整校验。

各平台校验与分发位置：

- **Linux `.deb`**：自动打入 `/usr/bin/pi`（安装后直接进入 `PATH`），`dpkg-deb -c` 校验包内包含 `usr/bin/pi`；CI 预览产物额外上传 `pi-linux-x86_64`。
- **Linux `.AppImage`**：自动打入 `AppDir/usr/bin/pi`。
- **macOS `.dmg`**：自动打入 `Profile Isolator.app/Contents/MacOS/pi`；`scripts/verify-dmg.sh` 校验其存在、非空、可执行，并在 `arm64` runner 上对 `aarch64` DMG 执行 `pi --version`；Homebrew 安装时自动链接到 `PATH`。
- **Windows**：NSIS 安装包自动将 `pi.exe` 打入安装目录（`$INSTDIR\pi.exe`）；`ProfileIsolator-windows-x64-portable.zip` 内同时包含 `ProfileIsolator.exe`、`pi.exe` 与 `README-PORTABLE.txt`（Scoop 自动为两者创建 shim）；CI 预览产物额外上传 `pi.exe`。

---

## macOS 26 分层图标（`AppIcon.icon` / `Assets.car`）

- 源文件位于 `desktop/src-tauri/icons/AppIcon.icon/`（`icon.json` + 1024×1024 RGBA `Assets/*.png`），由 `desktop/make_macos26_icon.py` 生成（同时维护 44×44 单色 `tray-template.png`）。
- `ci.yml` 的 `Verify installer assets` 步骤会校验 `icon.json` 结构、所有引用图层的 1024×1024 RGBA 尺寸，以及 `tray-template.png`、DMG Retina 背景图（1320×800）和 NSIS BMP。
- 在 macOS 构建阶段，`scripts/build-macos-icon.sh` 调用 `xcrun actool`（失败时重置 `ibtoold` 最多重试 3 次）编译出 `desktop/src-tauri/icons/Assets.car`（已加入 `.gitignore`）。
- macOS 构建通过内联 `--config` 将 `icons/Assets.car` 附加到原有 `bundle.icon` 列表（保留 `icon.icns` 作为 macOS 11–15 回退图标）。
- `scripts/verify-dmg.sh` 会在打包后挂载 DMG 并严格校验：
  - `.app` 完整密封签名（`codesign --verify --deep --strict`）
  - `Contents/MacOS/pi`（存在、非空、可执行，以及 `arm64` / `aarch64` 下的 `--version`）
  - `Contents/Resources/Assets.car` 非空
  - `Info.plist` 中的 `CFBundleIconName` 与 `CFBundleIconFile`（及对应 `.icns` 文件）
  - `/Applications` 符号链接、`.background/background.png` 与 `.DS_Store` Finder 布局标记

---

## 完整发版检查清单（Release Checklist）

1. **前置验证**
   - `main` 分支 CI（`frontend`、`rust-checks`、4 个 `tauri-build`）全部通过。
   - 如有图标或安装包资源改动，已检查 macOS DMG 与 Windows NSIS 预览产物。
2. **同步版本号（CI 会自动校验完全一致）**
   - `desktop/package.json` → `version`
   - `desktop/src-tauri/tauri.conf.json` → `version`
   - `desktop/src-tauri/Cargo.toml` → `[package].version`
   - 同步更新 `desktop/src-tauri/Cargo.lock`（例如 `cargo check --manifest-path desktop/src-tauri/Cargo.toml`）
   - 更新 `RELEASE_NOTES.md`
3. **确认 Secrets**
   - 正式版发版前确认仓库已配置 `HOMEBREW_TAP_TOKEN` 与 `SCOOP_BUCKET_TOKEN`（如需自动同步）。
4. **打 tag 并推送**

```bash
git checkout main
git pull origin main
git tag v2.1.0
git push origin v2.1.0
```

> 注：将 `v2.1.0` 替换为实际目标版本。若 tag 包含 `-`（例如 `v2.2.0-rc.1`），工作流会自动将 Release 标记为 Pre-release，并跳过 Homebrew / Scoop 同步。

5. **发版后核对**
   - `Release` 工作流全部 job（`verify`、`build-windows`、`build-macos` × 2、`build-linux`、`publish`）均成功。
   - GitHub Release 页面包含下表全部产物与 `SHA256SUMS.txt`；如需补充人工撰写的版本亮点，可编辑 Release 正文。
   - 正式版 tag 下确认 `lottshin/homebrew-tap` 与 `lottshin/scoop-bucket` 已提交对应版本且其 CI 校验通过。
   - 按需在本机验证升级命令（`brew update && brew upgrade --cask profile-isolator` / `scoop update; scoop update profile-isolator`）及 `pi --version`。

### Release 产物清单

| 平台 | Runner | 构建产物 |
|------|--------|---------|
| Windows (x64) | `windows-latest` | `ProfileIsolator.exe`、`ProfileIsolator-windows-x64-portable.zip`（含 `ProfileIsolator.exe` + `pi.exe` + `README-PORTABLE.txt`）、`ProfileIsolator-windows-x64-setup.exe`（含 `pi.exe`） |
| macOS (Apple Silicon) | `macos-latest` (`aarch64-apple-darwin`) | `ProfileIsolator-macos-aarch64.dmg`（含 `Assets.car` 与 `pi`） |
| macOS (Intel) | `macos-latest` (`x86_64-apple-darwin`) | `ProfileIsolator-macos-x86_64.dmg`（含 `Assets.car` 与 `pi`） |
| Linux (x86_64) | `ubuntu-22.04`（glibc 2.35+ 兼容） | `ProfileIsolator-linux-x86_64.AppImage`、`ProfileIsolator-linux-x86_64.deb`（含 `/usr/bin/pi`） |
| 全平台 | `ubuntu-latest` (`publish` job) | 统一 `SHA256SUMS.txt` + GitHub Release 页面 |

---

## 仅构建测试、不发版

在 GitHub 仓库页面：**Actions → Release → Run workflow**：

- `tag` 留空：只构建所有平台产物并上传到 Workflow Artifact `ProfileIsolator-all-platforms`（保留 14 天），不创建 Release。
- 填写已有 `tag`（如 `v2.1.0`）：将重新构建的产物覆盖上传至该 Release 并刷新 `SHA256SUMS.txt`。
- `with_installer`：手动触发时可关闭 Windows NSIS 安装包构建以加速调试（推送 `v*` tag 时始终开启）。

---

## 校验下载文件

### Windows (PowerShell)

```powershell
Get-FileHash .\ProfileIsolator.exe -Algorithm SHA256
# 与 SHA256SUMS.txt 中对应行比对（不区分大小写）
```

### macOS

```bash
shasum -a 256 --ignore-missing -c SHA256SUMS.txt
```

### Linux

```bash
sha256sum --ignore-missing -c SHA256SUMS.txt
```

---

## 本地等价构建命令

### Windows (PowerShell)

```powershell
cd desktop
npm ci

# 便携 exe + NSIS 安装包（自动编译并打包 pi.exe）
npm run tauri build -- --bundles nsis
# 或仅便携 exe（不打包，同样会编译 pi.exe）
npm run tauri build -- --no-bundle

.\src-tauri\target\release\pi.exe --version
```

产物位于 `desktop/src-tauri/target/release/ai_cli_profile_isolator.exe`、`desktop/src-tauri/target/release/pi.exe` 与 `desktop/src-tauri/target/release/bundle/nsis/*.exe`。

### macOS

```bash
cd desktop
npm ci
bash ../scripts/build-macos-icon.sh

TARGET=aarch64-apple-darwin # 或 x86_64-apple-darwin
rustup target add "${TARGET}"

ICON_CONFIG='{"bundle":{"icon":["icons/32x32.png","icons/128x128.png","icons/128x128@2x.png","icons/icon.icns","icons/icon.ico","icons/Assets.car"]}}'
npm run tauri build -- --target "${TARGET}" --no-bundle --config "${ICON_CONFIG}"
test -x "src-tauri/target/${TARGET}/release/pi"
codesign --force --sign - "src-tauri/target/${TARGET}/release/pi"
npm run tauri bundle -- --target "${TARGET}" --bundles dmg --config "${ICON_CONFIG}"
bash ../scripts/verify-dmg.sh src-tauri/target/"${TARGET}"/release/bundle/dmg/*.dmg
```

产物位于 `desktop/src-tauri/target/<target>/release/bundle/dmg/*.dmg`。

### Linux (Debian / Ubuntu)

```bash
sudo apt-get update && sudo apt-get install -y \
  libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev libxdo-dev libssl-dev pkg-config patchelf libfuse2 squashfs-tools

cd desktop
npm ci

APPIMAGE_EXTRACT_AND_RUN=1 NO_STRIP=true npm run tauri build -- --bundles appimage,deb
./src-tauri/target/release/pi --version
dpkg-deb -c src-tauri/target/release/bundle/deb/*.deb | grep -E '(\./)?usr/bin/pi$'
```

产物位于 `desktop/src-tauri/target/release/bundle/appimage/*.AppImage` 与 `bundle/deb/*.deb`。

---

## 说明

- **macOS 未签名提示**：开源构建默认使用 ad-hoc 签名（未经过 Apple Developer 公证）。通过 Homebrew 安装会自动执行 `postflight_steps` 清除 quarantine；手动下载 `.dmg` 后如被 Gatekeeper 拦截，可将应用拖入 `/Applications` 后在 **系统设置 → 隐私与安全性 → 仍要打开** 放行，或执行 `xattr -cr "/Applications/Profile Isolator.app"`。
- **应用内版本**：界面中 **About** 页面读取编译期的 `CARGO_PKG_VERSION`。
