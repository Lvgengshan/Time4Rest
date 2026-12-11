# Time4Rest Phase 3 对抗性审计报告

审计日期为 2026-12-09。分支为 `test/adversarial-audit`，基线为 Phase 2 合并提交 `03cbe6e`。修复和回归测试集中在提交 `e513b07d9d00e5a1b2459ae673032fcab1ad3d74`。

## 高危发现

| 编号 | 发现与复现 | 修复与验证 |
| --- | --- | --- |
| H1 | 基线在原生穿透属性设置前创建可见色带。沿锁定的 Tao 0.38.0 源码追踪 Windows 显示路径，窗口创建完成后清除初始化的免激活标记，后续 `show()` 可走激活窗口的 `SW_SHOW`。 | 两个窗口先隐藏创建。Windows 用 `SWP_NOACTIVATE` 显隐和定位，并在显示前核验扩展样式。macOS 用 `orderFrontRegardless` 并设置鼠标穿透、跨 Space、全屏辅助与忽略窗口切换标记。macOS 原生属性及前台应用采样通过，Windows 已交叉编译。 |
| H2 | 在不含 WebView2 的 Windows 上，Tauri 默认安装模式会下载 WebView2 引导程序。基线执行 `npm run build` 后，`dist/assets/ipc-*.js` 还包含 Vite 模块预加载回退生成的 `fetch`。 | 安装模式改为内嵌离线 WebView2 安装器。关闭模块预加载回退，生产前端扫描无外链或网络调用。补充窗口导航白名单与最小事件权限。实际 Windows 安装包仍待验证。 |
| H3 | 应用路径解析、窗口创建或托盘初始化失败时，基线可将错误推到 Tauri 的 setup 处理。锁定的 Tauri 2.13.0 会在其 Ready 回调中对 setup 错误触发 panic。 | 在受控启动路径中创建窗口和初始化托盘，捕获启动错误并静默退出。在隔离的 macOS 应用内注入初始化失败，观察到本地 stderr 诊断、退出码 `1` 和前台应用不变。 |
| H4 | 后台 tick 可持有托盘缓存锁，再通过菜单 API 等待主线程。此时主线程若正在处理托盘暂停或重置，也会等待同一把锁。基线同时存在旧 tick 与新操作交错发布的路径。 | tick、同步 IPC、托盘与快捷键更新在原生事件线程上有序执行，每次只等待一个 tick 完成。并发配置与暂停回归测试通过，macOS WebView 内 21 次配置更新与 21 次暂停切换均完成。 |
| H5 | 配置中的无修饰键或仅带 Shift 的组合能够通过原有 Rust 解析，可能把正常输入注册为全局快捷键。绑定重复组合时，优先级依赖底层平台。 | Rust 端拒绝无修饰键和仅带 Shift 的组合。重复组合保留已成功注册的重置操作，另一项仅给设置页内联状态。macOS 真实注册与降级测试通过。 |

Windows 显示行为及安装模式依据 [Microsoft ShowWindow](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-showwindow)、[Microsoft SetWindowPos](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowpos) 与 [Tauri WebView2 安装模式](https://v2.tauri.app/reference/config/#webviewinstallmode)。

## 中危发现

| 编号 | 发现与复现 | 修复与验证 |
| --- | --- | --- |
| M1 | 连续两次采样间把墙钟快进 10 分钟，基线会清零正在运行的轮次。长休眠后若手动重置先于 tick，基线可能将唤醒后的请求计入休息次数。 | 日历日期仍取设备本地时区。计时继续使用 `Instant`，休眠根据平台独立于墙钟的时钟差判断，手动重置先检查休眠。覆盖回拨 1 小时、快进 10 分钟、阈值 300 秒与 301 秒、暂停隐藏状态下唤醒、唤醒后立即重置。 |
| M2 | 基线先探测路径大小再重新读取，检查与读取可命中不同文件。Windows 替换失败后，原逻辑有删除旧配置再重试的路径。配置写入失败仍可能返回成功，统计写入失败后不会重试。 | 对同一文件句柄检查类型并限制读取为 1 MiB 加 1 字节。使用同目录独占临时文件、刷盘、原子替换，失败时清理临时文件。配置写入失败时保留旧的运行状态并让设置页报错。未落盘的统计会重试。Windows 共享冲突回归用例已编译。 |
| M3 | 几何计算把屏幕工作区底部偏移从 `u32` 转成 `i32` 后再相加，极端尺寸可能回绕。暂停或隐藏时，色带仍每秒重复写入多项 DOM 属性。 | 几何计算先用宽整数相加。隐藏时跳过色带渲染，暂停时跳过所有未变的绘制属性，设置页也只在计数变化时更新 DOM。覆盖负坐标、极端工作区及 100%、125%、150%、200% 缩放。 |

休眠判定使用 macOS 的休眠包含与排除时钟，以及 Windows 的 biased 与 unbiased interrupt time。墙钟只影响本地日历取值。依据 [Apple 的单调时钟说明](https://developer.apple.com/documentation/driverkit/mach_continuous_time?language=objc) 与 [Microsoft Interrupt Time](https://learn.microsoft.com/en-us/windows/win32/sysinfo/interrupt-time)。

## 红线核查

| 红线 | 证据 |
| --- | --- |
| 零账号、零联网 | 核对应用源码、生产 `dist`、锁文件和两端目标依赖图。`Cargo.lock` 仍记录 Tauri 的移动端 `reqwest`、`hyper`，三个桌面目标的运行依赖图均无这两个 HTTP 客户端相关包。应用没有外部资源、账号入口、更新插件或遥测。CSP 保持 `default-src 'self'; connect-src 'none'; img-src 'self' data:; style-src 'self' 'unsafe-inline'`。开发服务器仅为本地构建链路。macOS 冒烟期间，应用 PID 和抽查的新增 WebKit 进程未观察到 IPv4 或 IPv6 套接字。 |
| 零强打断弹窗、零锁屏、零提示音 | 静态核对项目源码、Tauri 插件及 WebView 权限。没有系统通知、模态对话框、系统锁屏、强制息屏或音频 API 调用。设置页仅在显式操作时聚焦。启动失败、快捷键失败和 `--silent` 重复启动已在 macOS 验证。 |
| 零焦点窃取及鼠标穿透 | macOS 启动、重设几何、隐藏、重显与 `--silent` 重复启动的 31 次前台采样均保持同一外部应用。原生窗口报告 `ignoresMouseEvents=true`、`canBecomeKeyWindow=false`，行为位为 `0x151`。Windows 核对 `WS_EX_TOOLWINDOW`、`WS_EX_TOPMOST`、`WS_EX_TRANSPARENT`、`WS_EX_LAYERED`、`WS_EX_NOACTIVATE` 以及原生移动与显隐的免激活标志，运行时验证待完成。 |

## 验证记录

| 检查 | 结果 |
| --- | --- |
| `cargo test --locked --offline` | Apple Silicon 上 64 个单元测试和 1 个集成测试通过。包括空文件、非法 JSON、负数、NaN、Infinity、指数溢出、越界值、非法 `edge`、1 MiB 上限、符号链接、FIFO 及原子替换失败。损坏配置读取时不改写原文件，合法数值越界逐字段 clamp。 |
| 计时与本地状态 | 注入 `23:59:58 → 00:00:02`，在午夜后看到计数归零并验证落盘。20 次重置的 Rust 夹具跨度 855 毫秒。macOS WebView 并发发出 20 条 `reset_timer`，12 毫秒内完成且磁盘只记 1 次。并发更新后配置、计时目标与暂停状态一致。 |
| macOS 原生窗口 | 单台 2× 显示器上，设置为底边 12 逻辑像素后，窗口报告 `3840 × 24` 物理像素且位于工作区内。隔离的打包应用使用真实 WebView 和应用 IPC，额外诊断和 65 秒初始计时只用于该测试应用。主进程短时空闲采样为 0.0%–0.3% CPU。未做长时间资源监测。 |
| `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`npm run build` | 通过。 |
| macOS 打包 | release 通用 `.app` 构建通过，`lipo -archs` 确认含 `arm64` 和 `x86_64` 两种架构。 |
| Windows x64 | `cargo check --target x86_64-pc-windows-msvc --all-targets --features tauri/custom-protocol` 通过。编译覆盖 Windows 专用测试与原生窗口代码。 |

回归入口为 `src-tauri/src/timer.rs`、`state.rs`、`storage.rs`、`window.rs`、`hotkey.rs` 和 `src-tauri/tests/redlines.rs`。可用 `cargo test --manifest-path src-tauri/Cargo.toml --locked` 重跑。每个桌面目标可用 `cargo tree --manifest-path src-tauri/Cargo.toml --target <target> -i reqwest` 与对应的 `-i hyper` 核对依赖归属。

## 放行结论

**允许进入合并评审。双端发行待原生验收。** 本次发现的高危及中危问题均已提交修复，且相关自动化检查通过。仍需在 Windows 10/11 x64 上验证离线安装、真实焦点与点击／拖拽／滚轮穿透、快捷键冲突及文件共享冲突。macOS 仍需补 Intel 实机运行，以及实际合盖唤醒、全屏 Space 切换和多屏混合 DPI 热插拔。相关时间与几何边界已用可重复夹具覆盖。

## v0.2 扩展画布审计

审计日期为 2026-12-11。基线为 `main` 的粒子特效合并提交 `235c21b`，审计分支为 `test/v0.2-audit`。确认 4 项中危，修复与回归测试集中在提交 `a8c3d439c34b099e0156c9f0ed5691a78e66346d`。

### 发现、复现与修复

| 编号 | 发现与复现 | 修复 |
| --- | --- | --- |
| v0.2-M1 | macOS 分别设置尺寸和位置。锁定版本的 Tao 会用窗口当前所在显示器的缩放换算两笔物理坐标。底边扩缩会先改变尺寸再补位置，跨 DPI 时还可能用错比例。两端只缓存上次请求的矩形，系统移动窗口而目标矩形相同时无法纠正。 | macOS 直接根据主屏 `visibleFrame` 用屏幕点计算，在同一笔 AppKit 调用中更新矩形。Windows 保留免激活的 `SetWindowPos` 路径。两端比较实际矩形，只在几何或窗口样式需要修正时写入，显隐时先准备展开位置或先隐藏再缩回。 |
| v0.2-M2 | 对基线粒子模块送入 100 次非超时 tick 与 resize，可观测到 100 次清画布、200 次读取布局尺寸。减少动态效果时，每个超时 tick 也会重画静态光晕。全尺寸画布在停帧后仍保留。 | 停止时只取消一次帧请求，并将透明位图缩为 `1×1`。停止后不读尺寸、不重画，由 CSS 在减少动态效果时显示静态边缘柔光。色带呼吸动画只在系统允许动态效果时启用。 |
| v0.2-M3 | 在保留其他非默认字段的配置中写入合法 JSON 数字 `1e400` 或深嵌套的非法特效值，基线先把特效反序列化为 `serde_json::Value`，解析失败后整份配置回退。 | 只尝试将特效原始 JSON 解析为已知字符串。缺失、`"none"`、`123`、`1e400`、256 KiB 字符串及 200 层数组均单字段回退 `glow`，保留原有其他字段，读取过程不改写原文件。 |
| v0.2-M4 | 刷新色带后，基线先读取一次计时快照与配置，再注册监听。此期间发生的暂停、隐藏或设置变更可能漏收，后续显示旧状态。 | 先注册两个监听器再读取配置和快照。已收到对应事件时采用事件状态，避免延迟返回的初始读取覆盖它。 |

平台行为依据 [Apple 主屏选择](https://developer.apple.com/documentation/appkit/nsscreen/screens)、[Apple 原生窗口矩形](https://developer.apple.com/documentation/appkit/nswindow/setframe(_:display:animate:))、[Apple 鼠标命中查询](https://developer.apple.com/documentation/appkit/nswindow/windownumber(at:belowwindowwithwindownumber:)) 和 [Microsoft 分层窗口穿透说明](https://learn.microsoft.com/en-us/windows/win32/winmsg/window-features#layered-windows)。

### 零焦点与穿透

- Apple Silicon 的单台 2× 显示器上，隔离的打包应用从 4 点自然扩至 220 点，再经暂停、隐藏、投屏免打扰和重置缩回 4 点。顶边和底边均与工作区对齐。维持超时超过 3 秒时，原生 resize 事件数保持不变。
- 启动、扩缩、换边和显隐期间，前台进程的 307 次采样结果相同。原生窗口持续报告 `ignoresMouseEvents=true`、`canBecomeKeyWindow=false`、`isKeyWindow=false`。展开后在顶边与底边各测 25 个屏幕坐标，AppKit 的鼠标按下命中查询均返回下层窗口。
- 自动化覆盖 100%、125%、150%、200% DPI、负坐标、副屏方向及低于 220 点的工作区。Windows 原生代码已交叉编译，确认显示、隐藏和定位路径保留 `SWP_NOACTIVATE`，扩展区域沿用 `WS_EX_TRANSPARENT | WS_EX_LAYERED`。

### 停帧、兼容与构建

- macOS WebView 在正常计时、暂停、隐藏、投屏和重置后的观测点，待执行帧为 0，位图为透明 `1×1`。保持暂停、隐藏、重置或注入减少动态效果超过两个 tick，帧执行次数与清屏次数均保持不变。超时活跃时最多有 1 帧待执行。另在 Chromium 模拟减少动态效果，确认顶边和底边静态光晕正确贴边，色带无动画和过渡。
- 实际 IPC 读取缺少特效字段的配置后返回 `glow`，并保留原有时长与透明度。通过正常的 `update_config` 提交数值特效后也返回 `glow`，保留同一请求里的边缘和透明度。磁盘回归测试覆盖其他异常值。
- 扫描 `src/`、生产 `dist/` 和三个桌面目标的依赖树。生产代码与前端产物无外链、`fetch`、XHR、WebSocket 或新增通知与音频权限。CSP 仍锁定 `connect-src 'none'`。macOS 冒烟中，抽查的应用和新增 WebKit PID 未观察到 IPv4 或 IPv6 套接字。
- `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --locked`、`npm run build` 通过。Apple Silicon 上通过 78 项 Rust 测试和 7 项 Canvas 测试。Canvas 测试可用 `node --test tests/effects.test.mjs` 重跑，已接入现有 CI。macOS 通用 release `.app` 构建通过，含 `arm64` 与 `x86_64`。Windows x64 通过启用 `tauri/custom-protocol` 的 `cargo check --all-targets`。

### 放行结论

**可进入合并评审，发行仍待原生验收。** 当前 Mac 的系统事件注入权限关闭，鼠标验证覆盖 AppKit 的原生命中查询，实体拖拽选字和滚轮仍待验证。Windows 10/11 真机扩缩、前台与输入穿透、Intel Mac 运行以及实际混合 DPI 热插拔也仍待验证。
