Profile Isolator — Windows Portable (x64)
=========================================

中文
----
1. 解压本目录（或直接单独保留 ProfileIsolator.exe）
2. 双击 ProfileIsolator.exe 运行（无需安装）
3. 需要 Microsoft Edge WebView2 运行时（Windows 11 默认已自带；Windows 10 可从微软官网安装）
4. 配置与 profile 数据独立存放，不保存在本目录内：
   - Codex profiles:  %USERPROFILE%\CodexProfiles\<name>
   - Claude profiles: %USERPROFILE%\ClaudeProfiles\<name>
   - 应用设置:         %USERPROFILE%\.profile-isolator\
   （可在应用内「存储与缓存 / Cache & Storage」统一迁移目录）

用途：为 Codex CLI / Claude Code 并行隔离多套供应商配置（API Base URL / 模型 / Key），
同时支持按项目构建会话视图与跨供应商 resume。

English
-------
1. Unzip this folder (or keep ProfileIsolator.exe standalone)
2. Double-click ProfileIsolator.exe to launch (no installation required)
3. Requires Microsoft Edge WebView2 Runtime (preinstalled on Windows 11; downloadable for Windows 10)
4. Profiles and settings are stored outside this folder by default:
   - Codex profiles:  %USERPROFILE%\CodexProfiles\<name>
   - Claude profiles: %USERPROFILE%\ClaudeProfiles\<name>
   - App settings:    %USERPROFILE%\.profile-isolator\
   (You can migrate both profile trees together via Storage & Cache inside the app.)

macOS (.dmg) and Linux (.AppImage / .deb) builds are available on GitHub Releases:
https://github.com/lottshin/profile-isolator/releases
