<p align="center">
  <img src="apps/settings/assets/logo.svg" alt="H输入图标" height="96">
</p>

<h1 align="center">H输入（hspinput）</h1>

<p align="center"><strong>基于青简深度定制的自用跨端智能输入法（专注 Windows 与 Android 双端）。</strong></p>

<p align="center">
  <a href="https://github.com/hspmanbu/hspinput/releases/latest"><img src="https://img.shields.io/github/v/release/hspmanbu/hspinput?label=release" alt="latest release"></a>
  <a href="https://github.com/hspmanbu/hspinput/actions/workflows/ci.yml?query=branch%3Amain"><img src="https://img.shields.io/github/actions/workflow/status/hspmanbu/hspinput/ci.yml?branch=main&amp;label=CI" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="License: GPL-3.0-or-later"></a>
  <img src="https://img.shields.io/badge/Windows-10%2F11%20x64-0fa898" alt="Windows 10/11 x64">
  <img src="https://img.shields.io/badge/Android-8.0%2B%20arm64-0fa898" alt="Android 8.0+ arm64">
</p>

> **声明**：本项目 fork 自开源输入法 [qingjian-team/qingjian](https://github.com/qingjian-team/qingjian)（GPL-3.0-or-later），剥离原项目官网与非目标平台（macOS / Linux），独立为个人自用版本 **H输入（`hspinput`）**，所有安装包均由 GitHub Actions 自动构建并发布于本仓库 Releases。

---

## 核心特性与自用增强

### 1. 加密 WebDAV 跨端同步（Windows ↔ Android）
- 支持标准 HTTP / HTTPS WebDAV，基于独立同步密码进行端到端加密（密码仅存本机安全存储 / `.env`，不落明文配置）。
- 支持跨端互通配置子集、输入习惯（`habits.qjz` 双向合并）、自定义短语、屏蔽词、中文释义、用户词库及已下载词库；API 密钥可选独立开关同步。
- 触发策略：**开机后首次同步 + 可选定时间隔（30 分钟 ~ 24 小时）+ 手动立即同步**，避免每次唤出键盘频繁同步。

### 2. 局域网剪贴板与文件跨端互传
- Windows 端局域网配对与设备管理集中收纳至「设置 → 同步」，剪贴板主窗口仅保留「管理设备 →」快捷入口；开启局域网同步时若剪贴板未启用将自动开启并弹窗提示。
- Android 端支持展示 Windows 端复制的文件卡片（多文件折叠展示、一键展开或全部保存），并在软键盘剪贴板面板内也可点击直接流式拉取保存至 `/Download/hspinput/`（不限单文件大小；Android 11+ 自动引导申请所有文件访问权限）。

### 3. 双端离线语音识别（SenseVoiceSmall int8 + Silero VAD）
- Windows 与 Android 双端均内置 `sherpa-onnx` v2.0.4 原生推理运行库（Windows 隔离于安装目录 `sherpa-onnx\` 子目录，不与知意 `onnxruntime.dll` 冲突；Android 随包集成 `arm64-v8a` AAR）。
- Android 端采用 Silero VAD 实时分句伪流式预览 + 尾段 flush；Windows 端通过悬浮状态条 / 打字小猫底部的「语」话筒格一键开录、识别并自动上屏。
- 模型按需下载，支持配置**自定义自建模型下载服务地址**，优先读取 `manifest.json` 校验 SHA-256，并支持可选 **Bearer Token 下载口令校验**防盗链。

### 4. Windows 2D 打字小猫与桌面体验优化
- 默认启用 **KuroCat 风格 2D 桌面打字小猫**，内置 7 种猫咪品种实时切换（黑猫、布偶、暹罗、蓝猫、蓝白、美短、大橘）、大小自由调节、65% 迷你机械键盘灯效、左右分区落爪、连打脸红、密码框闭眼捂脸与空闲打盹零功耗待机；底部常驻 5 枚快捷格（中/英、全/半角、符号、语音、设置）。
- 同步优化经典悬浮条全/半角标点格宽度、符号弹窗空白处自动收回、设置窗口滚动裁剪不再遮挡标题栏拖拽与窗口按钮，移除冗余旧版 WinUI 设置程序与低频越南语/五笔/笔画随包数据。

### 5. Android 键盘与交互增强
- 优化虚拟键盘比例（50dp 紧凑工具栏/候选条、舒展键距、8dp 圆角与细腻高光/阴影质感），支持定制工具栏长按拖拽排序，横屏启用游戏键盘时自动记忆当前应用。
- Release 构建开启 R8 代码与资源压缩、Rust 原生符号剥离及 `.so` 压缩封装，显著减小安装包体积；采用固定自用签名（可通过 GitHub Secrets 覆盖），支持后续版本直接覆盖升级不丢数据。

---

## 下载与安装

所有安装包均发布在 [GitHub Releases](https://github.com/hspmanbu/hspinput/releases/latest)，App 内显示版本号与 Release 标签保持一致：

| 平台 | 安装包文件 | 说明 |
| --- | --- | --- |
| Windows 10 / 11 (x64) | `hspinput-<版本>-windows-x86_64-setup.exe` | 包含 64/32 位 TSF 输入法、Server、新版设置、剪贴板、`sherpa-onnx` 运行库与中英词库/完整语言模型 |
| Android 8.0+ (arm64) | `hspinput-<版本>-android-arm64.apk` | Release 优化构建，已内置 `sherpa-onnx` 运行库、中英词库与轻量语言模型 |

> 双端设置页的「检查更新」默认直连本仓库 GitHub Releases。

---

## 自建离线语音模型服务说明

双端离线语音支持指向任意提供以下 3 个文件（及可选 `manifest.json`）的 HTTP/HTTPS 静态服务：
- `model.int8.onnx`（SenseVoiceSmall int8）
- `tokens.txt`
- `silero_vad.onnx`
- `manifest.json`（可选，包含各文件字节大小与 SHA-256，用于增量跳过与完整性校验）

若服务端开启了鉴权（校验 `Authorization: Bearer <token>` 或 `X-Access-Token: <token>`），在 Windows「设置 → 离线语音」或 Android「语音识别 → 离线语音」的**下载口令（选填）**中填入对应口令即可。

---

## CI 与发布流程

- **日常 CI**（[.github/workflows/ci.yml](.github/workflows/ci.yml)）：仅运行共享核心校验（`rustfmt`、文件行数、`shellcheck`、`cargo-deny`、共享 crate Clippy/Rustdoc/单测）以及 `windows`、`android` 双端验证。
- **发布构建**（[.github/workflows/build-self.yml](.github/workflows/build-self.yml)）：推送 `v*` 标签（如 `v1.0.0`）自动同步双端版本号、拉取词库模型与 `sherpa-onnx` 运行库，并构建上传 Windows `.exe` 与 Android Release `.apk` 至对应 GitHub Release。
  - 若需使用自定义 Android 正式签名密钥，可在仓库 Secrets 配置 `HSPINPUT_ANDROID_KEYSTORE`（base64）、`HSPINPUT_ANDROID_KEYSTORE_PASSWORD`、`HSPINPUT_ANDROID_KEY_ALIAS`、`HSPINPUT_ANDROID_KEY_PASSWORD`；未配置时自动使用仓库内固定自用签名。

---

## 开源协议与致谢

- 感谢上游开源项目 [青简输入法（qingjian-team/qingjian）](https://github.com/qingjian-team/qingjian)、[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) 以及 [KuroCat](https://github.com/qianyiai/KuroCat) 带来的视觉动效灵感。
- 代码遵循与上游一致的 [GPL-3.0-or-later](LICENSE) 开源协议。
