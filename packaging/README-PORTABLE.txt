Profile Isolator — Windows Portable (x64)
=========================================

中文
----
1. 解压本目录（包含 ProfileIsolator.exe 桌面端与 pi.exe 命令行工具；也可仅保留 ProfileIsolator.exe）
2. 双击 ProfileIsolator.exe 启动（无需安装）
3. 需要 Microsoft Edge WebView2 运行时（Windows 11 默认已自带；Windows 10 可从微软官网安装）
4. 配置与 profile 数据独立存放，不保存在本目录内：
   - Codex CLI:   %USERPROFILE%\CodexProfiles\<name>
   - Claude Code: %USERPROFILE%\ClaudeProfiles\<name>
   - Gemini CLI:  %USERPROFILE%\GeminiProfiles\<name>
   - OpenCode:    %USERPROFILE%\OpenCodeProfiles\<name>
   - Qwen Code:   %USERPROFILE%\QwenProfiles\<name>
   - 应用设置:     %USERPROFILE%\.profile-isolator\
   （可在应用内「存储与缓存 / Storage & Cache」统一迁移目录）
5. 内置 `pi.exe` 命令行伴生工具（可在当前目录运行，或将本目录加入 PATH；通过 Scoop 安装会自动注册 shim）：
   - pi ls        查看各 CLI 的 profile 列表
   - pi run       在隔离环境中启动指定 profile
   - pi env       输出隔离环境变量脚本
   - pi test      测试指定 profile 的接口连通性
   - pi doctor    检查 CLI 与隔离环境状态

用途：为 Codex CLI、Claude Code、Gemini CLI、OpenCode 和 Qwen Code 并行隔离多套
供应商配置与凭据，同时支持会话视图、跨供应商恢复、连通性测试与加密备份。

English
-------
1. Unzip this folder (contains ProfileIsolator.exe and the pi.exe CLI companion; you may also keep ProfileIsolator.exe standalone)
2. Double-click ProfileIsolator.exe to launch (no installation required)
3. Requires Microsoft Edge WebView2 Runtime (preinstalled on Windows 11; downloadable for Windows 10)
4. Profiles and settings are stored outside this folder by default:
   - Codex CLI:   %USERPROFILE%\CodexProfiles\<name>
   - Claude Code: %USERPROFILE%\ClaudeProfiles\<name>
   - Gemini CLI:  %USERPROFILE%\GeminiProfiles\<name>
   - OpenCode:    %USERPROFILE%\OpenCodeProfiles\<name>
   - Qwen Code:   %USERPROFILE%\QwenProfiles\<name>
   - App settings: %USERPROFILE%\.profile-isolator\
   (You can migrate profile directories together via Storage & Cache inside the app.)
5. Bundled `pi.exe` CLI companion (run from this folder or add this folder to PATH; Scoop creates shims automatically):
   - pi ls        List profiles across supported CLIs
   - pi run       Launch a profile in its isolated environment
   - pi env       Print isolated environment exports
   - pi test      Test endpoint connectivity for a profile
   - pi doctor    Inspect CLI availability and isolation health

Purpose: Isolate provider configs and credentials in parallel for Codex CLI,
Claude Code, Gemini CLI, OpenCode, and Qwen Code, with project session views,
cross-provider resume, connection checks, and encrypted backups.

macOS (.dmg) and Linux (.AppImage / .deb) builds are available on GitHub Releases:
https://github.com/lottshin/profile-isolator/releases
