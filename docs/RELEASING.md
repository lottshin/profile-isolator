# 发布多平台安装包（CI / Release）

仓库工作流：

- **持续集成**：`.github/workflows/ci.yml`（每次 `push` / `PR` 在 Ubuntu、macOS、Windows 上验证前端构建、`cargo fmt`、`cargo clippy`、`cargo test` 与 Tauri 编译）
- **多平台发版**：`.github/workflows/release.yml`（推送 `v*` tag 或手动 `workflow_dispatch` 时构建 Windows、macOS、Linux 全平台产物并生成统一 `SHA256SUMS.txt`）

---

## 一键发版（推荐）

1. 同步版本号（必须保持完全一致，CI 会自动校验）：
   - `desktop/package.json` → `version`
   - `desktop/src-tauri/tauri.conf.json` → `version`
   - `desktop/src-tauri/Cargo.toml` → `[package].version`
   - 同步更新 `desktop/src-tauri/Cargo.lock`（例如运行 `cargo check --manifest-path desktop/src-tauri/Cargo.toml`）
   - 更新 `RELEASE_NOTES.md`
2. 提交并推送 `main`，打版本 tag 并推送：

```bash
git checkout main
git pull origin main
git tag v2.0.0
git push origin v2.0.0
```

GitHub Actions（`.github/workflows/release.yml`）将自动并行构建并发布：

| 平台 | Runner | 构建产物 |
|------|--------|---------|
| Windows (x64) | `windows-latest` | `ProfileIsolator.exe`、`ProfileIsolator-windows-x64-portable.zip`、`ProfileIsolator-windows-x64-setup.exe` |
| macOS (Apple Silicon) | `macos-latest` (`aarch64-apple-darwin`) | `ProfileIsolator-macos-aarch64.dmg` |
| macOS (Intel) | `macos-latest` (`x86_64-apple-darwin`) | `ProfileIsolator-macos-x86_64.dmg` |
| Linux (x86_64) | `ubuntu-22.04`（glibc 2.35+ 兼容） | `ProfileIsolator-linux-x86_64.AppImage`、`ProfileIsolator-linux-x86_64.deb` |
| 全平台 | `ubuntu-latest` (`publish` job) | 统一 `SHA256SUMS.txt` + GitHub Release 页面 |

> 注：如果 tag 包含 `-`（例如 `v2.0.0-rc.1`），工作流会自动将 Release 标记为 Pre-release。

---

## 仅构建测试、不发版

在 GitHub 仓库页面：**Actions → Release → Run workflow**：

- `tag` 留空：只构建所有平台产物并上传到 Workflow Artifact `ProfileIsolator-all-platforms`（保留 14 天），不创建 Release。
- 填写已有 `tag`（如 `v2.0.0`）：将重新构建的产物覆盖上传至该 Release 并刷新 `SHA256SUMS.txt`。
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

### Windows

```powershell
cd desktop
npm ci
# 仅便携 exe
npm run tauri build -- --no-bundle
# 便携 exe + NSIS 安装包
npm run tauri build -- --bundles nsis
```

产物位于 `desktop/src-tauri/target/release/ai_cli_profile_isolator.exe` 与 `desktop/src-tauri/target/release/bundle/nsis/*.exe`。

### macOS

```bash
cd desktop
npm ci
# 当前架构 DMG
npm run tauri build -- --bundles dmg
# 或分别构建 Apple Silicon 与 Intel
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm run tauri build -- --target aarch64-apple-darwin --bundles dmg
npm run tauri build -- --target x86_64-apple-darwin --bundles dmg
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
```

产物位于 `desktop/src-tauri/target/release/bundle/appimage/*.AppImage` 与 `bundle/deb/*.deb`。

---

## 说明

- **macOS 未签名提示**：开源构建默认不附带 Apple Developer 公证签名；首次安装后如被 Gatekeeper 拦截，可将应用拖入 `/Applications` 后执行 `xattr -cr "/Applications/Profile Isolator.app"`（或右键 → 打开）。
- **应用内版本**：界面中 **About** 对话框读取编译期的 `CARGO_PKG_VERSION`。
