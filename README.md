# Time4Rest

一款零弹窗、零打断、纯本地运行的 macOS & Windows 桌面静默节律条，用屏幕边缘的极细渐进色带，温和提醒久坐活动、喝水与护眼。

## 核心原则
- **零强打断弹窗** · **零锁屏** · **零提示音** · **无账号无联网**
- 贴合屏幕顶部/底部边缘，常驻置顶且鼠标完全穿透，不打断心流、不干扰投屏与会议。

## 本地开发

前置条件：Node.js 20+、Rust 1.77.2+、macOS 需 Xcode Command Line Tools。

```bash
npm install            # 或 pnpm install
npm run tauri dev      # 启动桌面应用（Vite + Tauri）
npm test               # cargo test（核心状态机与持久化单测）
npm run check          # cargo check
npm run build          # TypeScript 类型检查 + Vite 生产构建
npm run tauri build    # 生成 .app / .dmg（Windows 上为 .msi / .exe）
```

应用数据目录：macOS `~/Library/Application Support/com.time4rest.app/`，Windows `%APPDATA%\com.time4rest.app\`；仅包含 `config.json` 与 `stats.json`。

## 规划与协作文档
- [AGENTS.md](./AGENTS.md) — 多模型协作契约、产品红线与 IPC 数据协议
- [docs/PLAN.md](./docs/PLAN.md) — 完整产品架构、跨平台要点与里程碑规划
- 阶段交接与审计记录：
  - [docs/PHASE1_HANDOFF.md](./docs/PHASE1_HANDOFF.md) — v0.1 Phase 1 核心实现交接说明
  - [docs/PHASE2_UI_NOTES.md](./docs/PHASE2_UI_NOTES.md) — v0.1 Phase 2 视觉美化说明
  - [docs/AUDIT_REPORT.md](./docs/AUDIT_REPORT.md) — 对抗性审计报告
- v0.2 任务书：
  - [v0.2 Phase 1 — DeepSeek harness（动态画布与配置升级）](./docs/prompts/v0.2-01-deepseek-canvas.md)
  - [v0.2 Phase 2 — Claude Sonnet 5.5（微粒子特效与设置页打磨）](./docs/prompts/v0.2-02-claude-particles.md)
  - [v0.2 Phase 3 — Codex GPT-6.2sol（扩展画布与性能审计）](./docs/prompts/v0.2-03-codex-audit.md)
