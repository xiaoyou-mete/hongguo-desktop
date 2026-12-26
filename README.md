> **ChatGPT / Codex、Gemini、Claude、Grok、Muse 等业务，**
> **有订阅、续费、升级需求的老板们，随时滴滴我～**
>
> **新用户提供免费辅助注册 验证 安装 开通 指导服务！**
>
> **vx：aiyouyou_pro**
>
> **网址：https://aitopvip.com/**

## 核心功能

| 能力 | 说明 |
| --- | --- |
| **轻量架构与原生硬解** | 基于 Tauri 2.0 + Rust，直接复用系统 WebView（macOS WKWebView / Windows WebView2），无需捆绑完整 Chromium 内核，安装包小、内存占用低，原生支持 H.264 / HEVC 硬解。 |
| **内置全集播放器** | 进入短剧详情页可先浏览简介与选集，点击「播放正片」或任意分集时进入播放器（亦支持在播放页自动接管或按 `U` 键一键进入）。内置 Rust 侧片源解析与流媒体解密代理，支持全集选集抽屉、画质切换（`自动` / `360P`–`1080P`）、`0.75×`–`3×` 倍速、自动连播与后续分集预取。 |
| **多路由编码回退** | 遇到仅提供 ByteVC2 编码的分集时，自动在 `video_tab`、`preload`、`player/v1`、`use_os_player=1` 以及 `fallback_api` 多编码参数间回退重试，尽量获取系统 WebView 兼容的 H.264 / HEVC 片源。 |
| **独立小窗模式** | 一键开启独立小窗播放（支持自动 / 竖屏 9:16 / 横屏 16:9 切换，快捷键 `R`），默认置顶、支持鼠标移开自动隐藏，播放进度与主窗口实时同步。 |
| **全局老板键与置顶** | 提供系统级全局快捷键：一键隐藏窗口并自动暂停+静音（老板键）、一键切换独立小窗、一键切换窗口置顶，办公摸鱼切换自如。 |
| **登录态与进度同步** | 直接访问 `https://hongguoduanju.com/`，完整支持官方手机号验证码及红果/抖音扫码登录，重启免重登；播放进度支持本地持久化与官方账号云端同步。 |
| **页面净化与轻提示** | 默认隐藏网页端“下载 App”导航项、下载引导按钮与扫码浮层；推荐页左上角留白区常驻 `按 U 进入播放器 · ? 快捷键` 轻提示，点击即可触发，不遮挡视频画面。 |
| **系统托盘与平台适配** | **macOS**：沉浸式 Overlay 标题栏、原生菜单栏、关闭隐藏保活、点击 Dock 图标恢复；**Windows**：深色原生标题栏、系统托盘常驻、中英文 NSIS 安装包支持。 |

## 下载与安装

本项目通过 GitHub Actions（`.github/workflows/release.yml`）自动构建以下平台的安装包：

| 平台 | 架构 | 安装包格式 | 备注 |
| --- | --- | --- | --- |
| **macOS**（10.15+） | Apple Silicon (`arm64`) / Intel (`x64`) | `.dmg` / `.app` | 云端构建未签名／未公证版，首次打开见下方提示 |
| **Windows** | `x64` | `.exe` (NSIS) / `.msi` | 自动引导安装 WebView2（如系统缺失） |

### 首次启动提示

- **macOS（未签名／未公证版）**：如提示「已损坏，无法打开」或「无法验证开发者」，先将应用拖入 `应用程序`，再在终端执行：
  ```sh
  xattr -cr /Applications/HongguoDesktop.app
  ```
  如仍被拦截，请前往 **系统设置 → 隐私与安全性** 点击 **仍要打开**。
- **Windows**：如遇 Microsoft Defender SmartScreen 拦截提示，点击 **「更多信息」→「仍要运行」** 即可。

## 快速上手

1. 启动应用后自动打开红果短剧网页版推荐流，左上角留白区会显示轻提示 **`按 U 进入播放器 | ? 快捷键`**。
2. 点进短剧详情页后可先浏览剧集简介与选集，点击「播放正片」或任意分集（或在推荐流/详情页按 `U` 键）即可进入内置全集播放器。
3. 播放时按 `E` 展开/收起选集侧栏，使用方向键或滚轮切集；随时按 `Cmd/Ctrl + Shift + M` 切入独立小窗播放。
4. 按 `?` 可在任意页面打开快捷键说明面板。

## 快捷键一览

| 功能 | macOS | Windows |
| :--- | :--- | :--- |
| 老板键（全局隐藏并暂停静音） | `Cmd + Shift + H` | `Ctrl + Shift + H` |
| 独立小窗播放（全局切换） | `Cmd + Shift + M` | `Ctrl + Shift + M` |
| 窗口置顶（全局切换） | `Cmd + Shift + T` | `Ctrl + Shift + T` |
| 进入 / 退出全集硬解播放器 | `U` | `U` |
| 下一集 / 上一集 | `↓` / `↑` · `J` / `K` · 滚轮 | `↓` / `↑` · `J` / `K` · 滚轮 |
| 小窗内横/竖方向（自动 / 竖 / 横） | `R` | `R` |
| 播放 / 暂停 | `Space` | `Space` |
| 快进 / 快退（5 秒） | `→` / `←` | `→` / `←` |
| 倍速调节（`0.75×` ~ `3×`） | `[` / `]` | `[` / `]` |
| 静音 / 清屏 / 全屏 / 选集 | `M` / `C` / `F` / `E` | `M` / `C` / `F` / `E` |
| 快捷键帮助浮层 | `?` 或 `Cmd + /` | `?` |

## 项目结构

```text
hongguo-desktop/
├── src/
│   ├── index.html          # 主入口页面
│   └── mini.html           # 独立小窗播放器界面
├── src-tauri/
│   ├── tauri.conf.json     # Tauri 2.0 窗口与打包配置
│   ├── Cargo.toml          # Rust 依赖与编译配置
│   ├── inject/             # 网页注入脚本源码（标准 ESM 模块与独立 CSS，构建时由 esbuild 打包）
│   └── src/
│       ├── main.rs / lib.rs  # 桌面端窗口、托盘、全局快捷键与 IPC 命令
│       ├── state.rs          # 主窗口/小窗状态与进度管理
│       └── hg/               # Rust 片源引擎（设备签名、剧集列表、多路由取流、MP4 解密代理、云端进度）
└── .github/workflows/
    └── release.yml         # macOS (arm64/x64) + Windows (x64) 云端打包发版
```

## 本地开发与构建

### 环境要求

- **Node.js**：`22`（见 `.nvmrc`，`package.json` 要求 `>=22 <23`）
- **Rust**：`rustup` / `cargo`（stable）
- **macOS**：Xcode Command Line Tools
- **Windows**：Microsoft Edge WebView2 + Visual Studio C++ Build Tools

### 常用命令

```sh
# 安装依赖
npm install

# 启动桌面端开发模式（监听 src-tauri 改动自动重编译重启）
npm run dev

# 构建当前平台的发布安装包
# macOS 输出 .dmg / .app，Windows 输出 .exe / .msi
npm run build

# 交叉构建 macOS Intel (x64) 包（需在 macOS 上先添加目标）
rustup target add x86_64-apple-darwin
npm run tauri build -- --target x86_64-apple-darwin
```

> **提示**：由于 Tauri 强依赖目标系统的原生 WebView 与打包工具链，在 macOS 本机仅可原生打包 `macOS arm64` / `macOS x64`（及 Universal）；Windows 安装包请通过 Windows 环境或下方 GitHub Actions 构建。

### 自动发版（GitHub Actions）

推送版本标签（例如 `git tag v0.1.0 && git push origin v0.1.0`）或在 GitHub Actions 页面手动触发 **`Release Desktop Builds`** 工作流，即可自动并行构建 **macOS (`arm64` / `x64`)** 与 **Windows (`x64`)** 安装包并上传至 Draft Release。

## 常见问题

- **为什么某些分集仍然加载失败（`NO_COMPATIBLE_SOURCE`）？**
  系统 WebView 原生硬解不支持字节自研的 ByteVC2 编码。内置引擎已自动尝试多路由与 `use_os_player=1`、`fallback_api` 切换 H.264/HEVC；若上游对该分集仅返回不兼容编码或无有效片源，则暂时无法在原生硬解模式下播放。
- **需要同时支持下载、合并 MP4、自定义源或软解怎么办？**
  本项目定位为**轻量在线追剧桌面端**。如果你需要多线程下载、整剧 MP4 合并、西饭/河马/自定义源、弹幕表情或 WASM 软解回退，可以参考同系列的 Electron 全功能客户端 [`hongguo-drama`](https://github.com/jackotom/hongguo-drama)。
- **画质为什么有时回退到 720P？**
  客户端默认会持久化写入 `1080p` 画质偏好，但未登录状态或上游未提供 1080P 流时，网页端/接口会自动回退到可用最高画质。

## 致谢

感谢 [@jackotom](https://github.com/jackotom) 开源的 [hongguo-drama](https://github.com/jackotom/hongguo-drama) 项目，本项目参考并借鉴了该仓库的设计思路与实现，在此致以诚挚的感谢。

## 免责声明

本项目为个人学习与技术交流维护的非官方轻量桌面客户端，与红果短剧及其运营主体不存在隶属、合作、代言或官方授权关系。项目中提及的第三方名称与商标仅用于说明适配对象。

- **第三方内容与接口**：视频、图片、文字等内容的著作权归各自权利人所有，接口由对应平台控制，可能随时变更、限流或失效，不保证所有内容永久可播。
- **使用边界**：请遵守适用法律法规及平台服务条款，不得利用本项目绕过付费、访问权限或保护措施，也不得进行未经授权的复制、传播或商业使用。
- **责任范围**：本项目按现状提供，不作额外保证；如权利人认为涉及侵权或不当使用，请通过 Issue 提交说明与权属依据，维护者核实后将及时处理。
