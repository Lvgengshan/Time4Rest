# Phase 1 任务书 — DeepSeek harness（核心工程实现）

## 角色与分支
- 你负责 **Phase 1：Time4Rest 核心功能与跨平台底层实现**。
- 请从 `main` 切出分支：`git checkout -b feat/core-engine`。
- 动工前必须先完整阅读仓库根目录的 `AGENTS.md` 和 `docs/PLAN.md`，严格遵守所有红线与 IPC 契约。

## 核心交付目标
1. **初始化 Tauri v2 工程**：
   - 使用 Rust + Vanilla TypeScript + Vite（不引入 React/Vue 等重型框架）。
   - 配置 `tauri.conf.json`：锁定严格 CSP（`default-src 'self'; connect-src 'none'; img-src 'self' data:; style-src 'self' 'unsafe-inline'`），禁用所有网络与通知权限。
   - 集成 `tauri-plugin-single-instance`、`tauri-plugin-global-shortcut`、`tauri-plugin-autostart`。
2. **Rust 计时引擎（`src-tauri/src/timer.rs`）**：
   - 实现单调时钟计时、`is_paused` 与 `is_visible` 正交状态、休眠唤醒检测（墙钟差 > `sleep_reset_threshold_sec` 自动重置新一轮）、跨本地午夜自动清零今日计数、3 秒内重复重置与 `< 60s` 重置防虚增逻辑。
   - 每秒推送 `timer:tick` 事件（严格符合 `AGENTS.md` 中的 `TimerSnapshot` 字段）。
3. **本地配置与计数持久化（`src-tauri/src/storage.rs`）**：
   - 读写 `config.json` 与 `stats.json`，使用原子写（写临时文件后 rename）防止断电损坏。
   - 对所有配置字段执行范围 clamp，遇到 JSON 损坏或缺失时静默回退默认值。
4. **双窗口与双端原生穿透（`src-tauri/src/window.rs`）**：
   - `bar` 窗口：无边框、透明、置顶、不抢焦点、鼠标穿透、隐藏 Dock/任务栏图标；支持顶部/底部贴边与粗细/透明度热更新；监听显示器分辨率变化自动重排。
   - macOS 配置 `ActivationPolicy::Accessory` 及全空间置顶属性；Windows 配置 `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED` 并正确处理 DPI 缩放。
   - `settings` 窗口：关闭按钮仅隐藏不退出进程。
5. **系统托盘与全局快捷键（`src-tauri/src/tray.rs`, `hotkey.rs`）**：
   - 实现 `docs/PLAN.md` 定义的全部托盘菜单项及实时状态文案更新。
   - 注册全局重置与隐藏快捷键，冲突时静默降级不弹窗。
6. **最小可用前端骨架（`src/`）**：
   - 完成 `bar.html` 与 `settings.html` 的完整 IPC 交互联调，CSS 使用清晰的自定义变量（`--bar-color`, `--bar-opacity`, `--bar-height` 等），方便 Phase 2 的 Claude Sonnet 5.5 直接美化。
7. **单元测试**：
   - 为计时状态机、休眠检测、跨天清零、防抖计数、配置越界回退编写完整的 `cargo test` 单元测试。

## 验收自检
- `cargo test` 全部通过，`cargo check` 无 error/高危 warning。
- 确认 `Cargo.toml` 无任何网络库，前端无任何外链资源。
- 提交清晰 commit 并推送 `feat/core-engine`，准备合并前交接说明。
