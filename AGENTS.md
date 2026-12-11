# AGENTS.md — Time4Rest 多模型协作契约

本文档是 **Time4Rest** 仓库的统一工程契约，所有参与开发的模型与工程师（DeepSeek harness / Claude Sonnet 5.5 / Codex GPT-6.2sol）在修改代码前必须完整阅读并严格遵守。

---

## 1. 产品红线（不可违背的边界原则）

1. **零强打断弹窗**：严禁使用系统通知（Notification）、模态弹窗（Alert/Modal）或任何居中遮挡元素。
2. **零锁屏**：严禁实现或调用任何锁屏、强制息屏或阻断用户输入的功能。
3. **零提示音**：严禁引入音频播放 API、系统蜂鸣声或音频权限。
4. **零账号、零联网**：严禁发起任何网络请求、遥测、埋点、自动联网更新检查；`Cargo.toml` 禁止引入 `reqwest`/`hyper`/`ureq` 等 HTTP 客户端库；Tauri CSP 必须锁定 `default-src 'self'; connect-src 'none'; img-src 'self' data:; style-src 'self' 'unsafe-inline'`。
5. **零焦点窃取**：节律条（`bar`）窗口在启动、刷新、显示/隐藏、显示器变更时严禁抢占前台焦点，且必须始终保持鼠标点击与滚轮穿透。

---

## 2. 技术栈与目录约定

- **框架**：Tauri v2（Rust 后端 + Vanilla TypeScript / CSS 前端，不引入重型前端框架）
- **目标平台**：macOS（Apple Silicon & Intel）+ Windows 10/11（x64）
- **目录结构**：
  - `src-tauri/src/`：Rust 核心逻辑（计时状态机、托盘、全局快捷键、本地持久化、双端原生窗口属性）
  - `src/`：前端轻量页面（`bar.html` 节律条视图、`settings.html` 本地设置面板、`styles/` 样式与动画、`scripts/` IPC 桥接）
  - `docs/`：产品与架构规格（`PLAN.md`）及各阶段模型任务书（`prompts/`）

---

## 3. 前后端统一契约（IPC & Schema）

DeepSeek（后端实现）、Claude（UI 美化）、Codex（测试审计）必须严格遵循以下数据结构与命令名，禁止私自改名或破坏向后兼容。

### 3.1 配置模型 `AppConfig`（`config.json`）
```json
{
  "cycle_minutes": 45,
  "edge": "top",
  "thickness_px": 4,
  "opacity": 0.85,
  "overtime_effect": "glow",
  "launch_at_login": false,
  "reset_shortcut": "CommandOrControl+Shift+R",
  "toggle_hide_shortcut": "CommandOrControl+Shift+H",
  "sleep_reset_threshold_sec": 300
}
```
合法范围校验（Rust 端强制 clamp 与向后兼容，防损坏配置崩溃）：
- `cycle_minutes`: `5..=180`（默认 `45`）
- `edge`: `"top" | "bottom"`（默认 `"top"`）
- `thickness_px`: `2..=12`（默认 `4`）
- `opacity`: `0.15..=1.0`（默认 `0.85`）
- `overtime_effect`: `"glow" | "snow" | "rain"`（默认 `"glow"`，必须使用 `#[serde(default)]` 兼容 v0.1 旧 `config.json`；非法值静默回退 `"glow"`）
- `sleep_reset_threshold_sec`: `60..=3600`（默认 `300`）

### 3.2 每日计数模型 `DailyStats`（`stats.json`）
```json
{
  "date": "2026-12-09",
  "rest_count": 0
}
```
规则：按设备本地时区 `YYYY-MM-DD` 存储；跨自然日自动重置为 `0`；连续 3 秒内的重复重置请求不重复累加计数（防抖）。

### 3.3 实时状态快照 `TimerSnapshot`（后端推送事件 `timer:tick`）
```json
{
  "elapsed_sec": 1350,
  "target_sec": 2700,
  "overtime_sec": 0,
  "progress": 0.5,
  "phase": "green",
  "is_overtime": false,
  "is_paused": false,
  "is_visible": true,
  "today_rest_count": 3
}
```
- `overtime_sec`: `u64`，未超时为 `0`，超时后为 `elapsed_sec - target_sec`（供前端驱动超时粒子渐强节奏）
- `phase`: `"green"`（`0.0 <= progress < 0.6`） | `"yellow"`（`0.6 <= progress < 1.0`） | `"overtime"`（`progress >= 1.0`）

### 3.4 Tauri Commands（前端可调用）
- `get_state() -> TimerSnapshot`
- `get_config() -> AppConfig`
- `update_config(patch: AppConfig) -> AppConfig`（即时持久化并热更新色带位置/粗细/透明度/快捷键/自启）
- `reset_timer() -> TimerSnapshot`（重置计时并触发今日计数防抖累加）
- `toggle_pause() -> TimerSnapshot`
- `toggle_visibility() -> TimerSnapshot`
- `hide_settings_window() -> ()`

### 3.5 Tauri Events（后端主动广播）
- `timer:tick` -> `TimerSnapshot`（每秒 1 次，状态变化时立即补发）
- `config:changed` -> `AppConfig`（配置变更后通知 `bar` 与 `settings` 同步）

---

## 4. 模型分工边界与分支规范

| 阶段 | 模型 | Git 分支 | 允许修改的主要区域 | 禁止越界 |
| :--- | :--- | :--- | :--- | :--- |
| v0.1 Phase 1 | **DeepSeek harness** | `feat/core-engine` | `src-tauri/`、`src/scripts/`、基础 HTML 骨架、`package.json` | 不做复杂视觉调优，保留清晰 CSS 变量接口 |
| v0.1 Phase 2 | **Claude Sonnet 5.5** | `feat/ui-polish` | `src/styles/`、`src/*.html`、图标资产（`src-tauri/icons/`） | 不改动 Rust 状态机逻辑与 IPC 契约 |
| v0.1 Phase 3 | **Codex GPT-6.2sol** | `test/adversarial-audit` | 测试文件、审计报告 `docs/AUDIT_REPORT.md`、高危 Bug 修复 | 不新增违背红线的功能 |
| v0.2 Phase 1 | **DeepSeek harness** | `feat/v0.2-overtime-canvas` | `src-tauri/`、IPC 桥接、设置页绑定与文案清理、`<canvas>` 骨架 | 不在 Rust 写渲染逻辑，保持零焦点窃取与全穿透 |
| v0.2 Phase 2 | **Claude Sonnet 5.5** | `feat/v0.2-particle-effects` | `src/scripts/effects.ts`、`src/styles/`、`src/*.html` | 不改动 Rust 与 IPC 契约，零外部资源/网络调用 |
| v0.2 Phase 3 | **Codex GPT-6.2sol** | `test/v0.2-audit` | 回归测试、`docs/AUDIT_REPORT.md`、高/中危边界修复 | 不新增违背红线的功能 |

### Git 提交规范
- 遵循 Conventional Commits：`feat:` / `fix:` / `style:` / `test:` / `docs:` / `chore:`
- 每个阶段基于 `main` 切出独立分支，完成后通过 PR 合并回 `main`，合并前必须通过 `cargo test` 与构建检查。
