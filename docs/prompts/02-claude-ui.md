# Phase 2 任务书 — Claude Sonnet 5.5（UI 与视觉动效美化）

## 角色与分支
- 你负责 **Phase 2：Time4Rest 视觉美学、色彩科学、动效与图标打磨**。
- 请在 Phase 1 合并至 `main` 后切出分支：`git checkout -b feat/ui-polish`。
- 动工前必须阅读 `AGENTS.md` 与 `docs/PLAN.md`；**禁止修改 Rust 业务逻辑与 IPC 契约，禁止引入外部字体/CDN/网络资源**。

## 核心交付目标
1. **边缘节律条视觉升级（`src/bar.html` & `src/styles/bar.css`）**：
   - 使用感知均匀色彩（OKLCH / 精心校准的 HSL 关键帧）实现 0%→60%（柔和薄荷绿）→100%（暖琥珀黄）→超时（柔和珊瑚红）的细腻过渡，避免中间阶段发灰发暗。
   - 超时呼吸动效：约 4 秒周期的平滑正弦透明度呼吸，克制不刺眼；严格支持 `@media (prefers-reduced-motion: reduce)`（降级为静止柔和珊瑚红）。
   - 暂停态视觉：平滑降低饱和度与透明度，让用户一眼通过余光分辨“当前已暂停”。
   - 边缘柔和度：在 2–12 px 不同粗细下均保持干净利落，避免透明窗口边缘锯齿。
2. **纯本地设置面板精修（`src/settings.html` & `src/styles/settings.css`）**：
   - 打造极致克制、原生感强的紧凑型偏好设置面板（约 `360 × 440 px`），支持 macOS/Windows 系统深浅色模式自动适配（`prefers-color-scheme`）。
   - 优化控件交互：时长滑块 + 25/45/60m 快捷胶囊按钮、贴边位置可视化二选一卡片、粗细/透明度实时数值反馈、快捷键录入提示、开机自启开关。
   - 底部以极简柔和样式展示“今日已休息 X 次”与“纯本地运行 · 零联网”徽标。
3. **应用图标与托盘图标资产（`src-tauri/icons/`）**：
   - 设计简洁几何风格的 Time4Rest SVG 源图标（体现“极细节律条 / 舒缓呼吸”意象），并生成 Tauri 所需各尺寸图标及清晰的 macOS 模板托盘图标（单色自适应深浅菜单栏）与 Windows 托盘图标。

## 验收自检
- 零外部资源引用（无 Google Fonts、无远程 SVG/CSS），完全符合 CSP `connect-src 'none'`。
- 在浅色/深色壁纸、浅色/深色系统主题及 2px / 4px / 8px 粗细下均清晰克制。
- 不破坏任何已有 IPC 调用与快捷键交互；推送 `feat/ui-polish` 并附视觉变更说明。
