# Phase 2 视觉变更说明（feat/ui-polish）

- **节律条**（`src/styles/bar.css`）：OKLCH 色板（薄荷绿→暖琥珀→柔和珊瑚），进度用 `clip-path` 揭示整条感知均匀渐变，头部颜色始终对应当前进度；超时层 900ms 交叉淡入珊瑚红并以 4s 正弦式呼吸；暂停态降饱和至 25% 并降低透明度；`prefers-reduced-motion` 下静止且无过渡。
- **设置面板**（`settings.html` / `settings.css`）：贴边位置改为带迷你屏幕示意的二选一卡片；按钮过渡；快捷键提示文案；品牌条改用 OKLCH。所有元素 id 与 `settings.ts` 保持不变。
- **图标**（`src-tauri/icons/`）：新增 `app-icon.svg`、`tray.svg` 源文件与 `render_icons.py`（Pillow）生成脚本；重新生成 png/ico/icns、macOS 模板托盘 `tray.png`（黑色+alpha）、`tray@2x.png`、`tray-windows.png`（浅色字形，备用，`tray.rs` 未改动故尚未引用）。
- 未改动 Rust 与 IPC 契约；无外部资源。
