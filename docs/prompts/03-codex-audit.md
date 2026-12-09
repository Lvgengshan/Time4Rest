# Phase 3 任务书 — Codex GPT-6.2sol（攻击检验与边界加固）

## 角色与分支
- 你负责 **Phase 3：Time4Rest 对抗性测试、红线合规审计与边界条件加固**。
- 请在 Phase 2 合并至 `main` 后切出分支：`git checkout -b test/adversarial-audit`。
- 动工前必须阅读 `AGENTS.md` 与 `docs/PLAN.md`。你的目标是像最苛刻的安全/QA 审计员一样，尝试击穿本软件的红线与稳定性。

## 攻击检验清单（逐项验证并给出证据）
1. **产品红线静态与动态审计**：
   - 扫描 `Cargo.toml`、`Cargo.lock`、`package.json`、`tauri.conf.json` 与全部源码：确认无网络库、无 `fetch`/`XMLHttpRequest`/`WebSocket`、无 Notification/Audio API、CSP 严格锁定 `connect-src 'none'`。
   - 检查是否存在任何可能弹出原生对话框或抢占焦点的代码路径（包括异常/panic/快捷键冲突分支）。
2. **时间与状态机攻击**：
   - 系统时钟回拨（倒退 1 小时）与快进（前进 10 分钟）：验证单调时钟不受影响且不 panic（无下溢）。
   - 休眠/合盖唤醒（墙钟突跳 > 5 分钟）：验证自动重置且不误增今日休息次数。
   - 跨午夜边界（`23:59:58` → `00:00:02`）：验证日期切换与计数清零准确。
   - 高频连击攻击：1 秒内连续触发 20 次 `reset_timer`、并发调用 `update_config` + `toggle_pause`：验证无死锁、无数据竞争、计数不虚增。
3. **本地文件与配置畸形注入**：
   - 注入空文件、非法 JSON、超大文件、负数/NaN/Infinity/`cycle_minutes: 0`、`thickness_px: 9999`、`opacity: -5`、`edge: "../../etc/passwd"`：验证自动安全回退默认值，不崩溃且不写坏磁盘。
4. **跨平台窗口与资源泄漏检查**：
   - 审查 macOS 与 Windows 原生窗口穿透、置顶、隐藏 Dock/Taskbar、多屏 DPI 缩放代码是否存在空指针/unwrap panic 或内存泄漏。
   - 检查定时器与事件监听器在暂停/隐藏状态下是否有多余渲染或 CPU 空转。

## 交付物
1. 新增/补齐自动化测试套件（覆盖上述全部边界与畸形注入用例），确保 `cargo test` 100% 通过。
2. 对发现的每一个 High/Medium 级别问题直接提交最小化修复补丁。
3. 输出 `docs/AUDIT_REPORT.md`：按严重程度列出审计发现、复现方式、修复提交哈希与最终放行结论。
