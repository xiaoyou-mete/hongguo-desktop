# hongguo-desktop 开发规则

Tauri 2.0 + Rust + 注入式前端（esbuild 打包），支持 macOS 与 Windows。

## 1. 环境与构建

- **Node 版本管理**：项目使用 `nvm` 管理 Node 版本，版本号声明在根目录 `.nvmrc`（当前为 Node 22）。执行任何 `node` / `npm` 命令前，先用 `nvm use` 切换到对应版本。
- **构建产物**：`src-tauri/src/generated/inject.bundle.js` 为自动生成文件，禁止手动编辑；修改 `src-tauri/inject/**` 后运行 `npm run build:inject` 重新生成。

## 2. 模块职责与拆分规范

- **单文件体积红线**：建议 ≤ 500 行，超过 800 行在新增功能前先按职责拆分，禁止出现上千行大文件。
- **Rust（`src-tauri/src/`）**：
  - `lib.rs` 仅做应用组装、`generate_handler!` 与 `run()`，不写业务逻辑。
  - `commands.rs` 统一放 `#[tauri::command]`；增删命令必须同步更新 `lib.rs` 和 `src-tauri/build.rs`。
  - `shell.rs`（托盘/菜单/快捷键/窗口）、`mini_player.rs`（迷你小窗）、`state.rs`（持久化状态）。
  - 大功能统一用目录模块（`updater/`、`hg/account/`、`hg/api/`、`hg/danmaku/`、`hg/mp4_decrypt/`）：`mod.rs` 只留类型与 `pub use`，子模块按职责拆分并用 `pub(super)` 共享，单测放 `tests.rs`。
- **注入前端（`src-tauri/inject/`）**：
  - `index.js` 仅做入口与桥接挂载；大模块拆为子目录（如 `full-player/`），原路径保留薄 barrel 导出（如 `full-player.js`）。

## 3. 验证与提交门禁

- 改 `src-tauri/inject/**` → `nvm use && npm run build:inject`（确认跨模块 `import` 无遗漏）。
- 改 `src-tauri/src/**` / `Cargo.toml` / `build.rs` → `cargo test --manifest-path src-tauri/Cargo.toml`（要求 **0 error、0 warning**、测试全过）。
- 结构重构与业务改动尽量分开；未经明确要求不主动 `git push`。
