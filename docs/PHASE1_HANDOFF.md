# Phase 1 交接说明 — 核心引擎（DeepSeek harness）

分支：`feat/core-engine`（基于 `main`）
范围：Tauri v2 工程、Rust 核心状态机、原子持久化、双端窗口属性、托盘、全局快捷键、最小前端骨架与单元测试。未做视觉精修，CSS 变量与组件结构已为 Phase 2 预留。

## 1. 模块地图

| 文件 | 职责 |
| --- | --- |
| `src-tauri/src/timer.rs` | 纯状态机：单调时钟、phase 阈值、暂停/可见正交、休眠唤醒重置、跨日清零、3 秒防抖与 <60 s 防虚增 |
| `src-tauri/src/storage.rs` | `config.json` / `stats.json` 读写；临时文件 + flush + rename 原子写；损坏/超大文件静默回退 |
| `src-tauri/src/config.rs` | `AppConfig` Schema、默认值、全字段 clamp、快捷键字符串清洗 |
| `src-tauri/src/window.rs` | `bar`/`settings` 窗口：物理像素几何、工作区贴边、DPI、点击穿透、不抢焦点、Windows 扩展样式 |
| `src-tauri/src/tray.rs` | 托盘图标与完整菜单；状态文案、暂停/显示文案实时刷新；左键菜单 |
| `src-tauri/src/hotkey.rs` | 全局快捷键注册；冲突/非法 accelerator 静默降级为 `ShortcutStatus` |
| `src-tauri/src/actions.rs` | 命令、托盘、快捷键共用的状态迁移 + 事件广播 + 持久化 |
| `src-tauri/src/commands.rs` | `AGENTS.md` §3.4 IPC 命令（额外只读 `get_shortcut_status`） |
| `src-tauri/src/lib.rs` | 插件装配、单实例、1 秒 tick 线程、窗口关闭仅隐藏 |
| `src/scripts/ipc.ts` | 前端类型与 IPC 桥接（唯一调用点） |
| `src/scripts/bar.ts` | `timer:tick` → CSS 变量（`--bar-height` / `--bar-opacity` / `--bar-progress` / phase） |
| `src/scripts/settings.ts` | 配置表单、自动保存、防抖、快捷键冲突内联提示、今日计数 |

## 2. 契约实现情况

- `TimerSnapshot` 字段与事件名 `timer:tick`、`config:changed` 严格遵循 `AGENTS.md` §3.3/§3.5。
- 命令：`get_state` / `get_config` / `update_config` / `reset_timer` / `toggle_pause` / `toggle_visibility` / `hide_settings_window` 均按契约命名与返回；新增只读 `get_shortcut_status` 仅用于设置页内联提示，不改变既有契约。
- 配置范围 clamp：5–180 min、2–12 px、0.15–1.0、60–3600 s；非法 JSON/类型/枚举整体回退默认值，数值越界逐字段 clamp。
- 计数规则：本地日期 `YYYY-MM-DD`；跨日清零并落盘；手动重置需本轮 ≥60 s 且距上次重置 ≥3 s 才累加；休眠唤醒重置不计数。
- 重置语义：手动重置（托盘、全局快捷键、IPC）无论此前是否暂停，都会清零并**立即恢复计时**，直接开始新一轮；休眠唤醒的自动重置仍保持原有暂停状态，不擅自恢复。
- 前端零外链、零 `fetch`/XHR/WebSocket、零 Notification/Audio API；Tauri CSP 为任务书指定字符串；`Cargo.toml` 无任何 HTTP 客户端依赖。

## 3. 验证记录

在本机 macOS（Apple Silicon，Rust 1.100.1，Tauri 2.13.0）完成：

```text
cargo test                 50 passed, 0 failed
cargo check                clean (no warnings)
cargo clippy --all-targets clean (no warnings)
cargo check --target x86_64-pc-windows-msvc   clean
npm run build              tsc --noEmit + vite build 通过
npm run tauri build        生成 bundled Time4Rest.app（release，3.63 MiB）
```

运行时手工验证（release bundle + 系统辅助功能自动化）：

- 启动不抢焦点：节律条与托盘启动前后前台应用保持不变；`bar` 窗口 `focusable=false`、点击穿透验证通过。
- 顶部/底部贴边：工作区坐标正确（顶部 y=30，避开菜单栏；底部位于 Dock 之上），12 px 厚度在 Retina 下显示为 24 物理像素。
- 托盘菜单：只读状态行、重置、暂停/继续、隐藏/显示、投屏免打扰、偏好设置、退出均可用，文案随状态刷新。
- 全局快捷键：`Cmd+Shift+R` 重置并正确累加持久化计数；`Cmd+Shift+H` 隐藏/显示且不抢焦点。
- 设置页：`update_config` 自动保存后立即写入 `config.json` 并热更新色带位置/粗细；关闭或「完成」仅隐藏窗口，进程继续驻留托盘。
- 快捷键冲突：两个动作绑定同一 accelerator 时仅第一个生效，第二个静默降级，设置页显示非侵入式内联提示，无弹窗。
- 单实例：重复启动第二个进程会退出，并唤起已存在实例的设置窗口。
- 发布包加载内嵌前端资源正常（关闭 Vite dev server 后设置页仍可渲染）。

## 4. 给 Phase 2 / Phase 3 的注意事项

1. **持久化文件位置**：macOS `~/Library/Application Support/com.time4rest.app/`，Windows `%APPDATA%\com.time4rest.app\`。
2. **CSS 接口**：`src/styles/bar.css` 顶部定义 `--bar-height`、`--bar-opacity`、`--bar-progress`、`--bar-green`、`--bar-yellow`、`--bar-coral`；Phase 2 可直接替换配色/动效，不需要改 Rust。
3. **设置页高度**：窗口按任务书固定 360×440，快捷键与自启区域在内容超出时可滚动；Phase 2 可压缩间距或做分组折叠，但请保留所有控件与 `settings.ts` 的元素 id。
4. **图标**：`src-tauri/icons/app-icon.png` 为图标源文件，平台图标已生成；`tray.png` 同时用于 macOS 模板托盘与 Windows 彩色托盘。Phase 2 可替换同名文件。
5. **Cargo.lock 中的 `reqwest`/`hyper`**：它们仅来自 Tauri 对 iOS/tvOS 的 target-specific 依赖，不参与 macOS/Windows 构建。可用以下命令复核：
   ```bash
   cargo tree --target aarch64-apple-darwin -i reqwest   # nothing to print
   cargo tree --target x86_64-pc-windows-msvc -i reqwest # nothing to print
   ```
6. **Windows 交叉检查**：本机通过 `cargo check --target x86_64-pc-windows-msvc` 验证了 Windows 扩展样式代码与依赖；CI 的 Windows runner 仍需做一次真实 `cargo build` 与安装包冒烟测试。
7. **Phase 3 建议重点**：系统时钟回拨/快进、跨午夜、重复高频 reset、损坏 JSON、超大文件、睡眠阈值边界、快捷键注册冲突、显示器 DPI 变更。纯逻辑单测已覆盖主要路径，可在 `timer.rs` / `storage.rs` 测试模块上扩展。

## 5. 已知限制（非红线）

- 设置页的快捷键使用文本输入（`CommandOrControl+Shift+R` 形式），尚未做按键录制；Phase 2 可在不改变命令契约的前提下增强录入体验。
- 托盘菜单使用 Tauri 默认原生外观；颜色/图标模板由 Phase 2 统一打磨。
