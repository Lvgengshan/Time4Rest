# Phase 2 视觉变更说明（feat/ui-polish）

- **节律条**（`src/styles/bar.css`）：配色：浅色系统用方案 B（鼠尾草→蜂蜜→陶土），深色系统用方案 F（浅青→钢蓝→深青），随 prefers-color-scheme 切换，进度用 `clip-path` 揭示整条感知均匀渐变，头部颜色始终对应当前进度；超时层 900ms 交叉淡入珊瑚红并以 4s 正弦式呼吸；暂停态降饱和至 25% 并降低透明度；`prefers-reduced-motion` 下静止且无过渡。
- **设置面板**（`settings.html` / `settings.css`）：贴边位置改为带迷你屏幕示意的二选一卡片；品牌条改为纯色。所有元素 id 与 `settings.ts` 保持不变。
- **图标**（`src-tauri/icons/`）：极简单色圆角底 + 一条部分填充的节律条；托盘模板为同形黑色 alpha 条。`render_icons.py` 可重新生成全部尺寸；`tray-windows.png` 为备用浅色版本，`tray.rs` 未引用。
- 未改动 Rust 与 IPC 契约；无外部资源。
