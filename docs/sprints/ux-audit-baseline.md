# MiaoMusic UX 基线深度审计报告（操作路径 · 信息密度 · 对抗压测）

- **审计角色**：Chief Experience Officer（用户体验官 / `studio-uxo`）
- **基线版本**：`0b8013f`（Sprint 1 交付基线）
- **审计方法**：
  1. 真机（小米 Pad 5 Pro 横屏）与多端仿真 7 张实拍截图逐像素视觉与密度审查；
  2. 核心源码状态机走查（`PlayerView.vue`、`VideoDetailView.vue`、`AppShell.vue`、`mediaTransition.ts`、`PageTransition.vue`、`MediaPlayer.vue`、`useVideoDetailPage.ts`、`useWebPlayerPage.ts`、`WebPipeline.ts` 及全量页面视图）；
  3. 在 `kubuntu` 真 Headless Chromium 下针对生产构建 `apps/web/dist` + 真实 H.264/AAC MP4 媒体流执行 4 视口（`1440×900` Desktop、`1138×710` Pad 横屏、`710×1138` Pad 竖屏、`390×844` 手机竖屏）布局/触控/对抗混沌与性能压测。

---

## 0. 执行摘要（Executive Summary）

**总体评估**：Sprint 1 在**底层状态机韧性与播放引擎流畅度**上表现扎实——在剧烈的中途打断导航、异步乱序响应与真实 WebCodecs + 弹幕渲染压测下，实现了**零残留过渡遮罩、零隐藏封面、零乱序回写、零媒体源泄漏、零控制台报错、视频播放+弹幕滚动锁定 60fps (`rAF p99 = 16.8ms`)**。

然而，在**响应式控件排布、平板无悬停交互、播放器侧栏可用性、练唱核心路径效率与时间轴状态机边界**上，暴露出 **5 项可复现 P0 级体验阻断/功能失效** 与 **5 项 P1 级高摩擦/信息过载问题**：

| 严重级别 | 发现数 | 核心痛点一句话总结 |
| :--- | :---: | :--- |
| **P0（阻断 / 功能不可达 / 状态机卡死）** | **5** | 手机端全屏按钮被裁切出屏幕不可点；小米 Pad 竖/横屏内嵌播放器彻底隐藏「弹幕设置」与音量条；历史/收藏页单条删除按钮在平板上 `opacity: 0` 不可见；时间轴拖动后被外部跳转打断永久冻结进度条；顶栏「返回播放」在当前播放页自点会销毁并重启视频。 |
| **P1（高摩擦路径 / 控件拥挤 / 平板人因）** | **5** | 控制栏单行硬塞 14–15 个控件且 `···` 实为插件隐藏了王牌「人声分离」；侧栏打开锁死播放控制+截断图标+使面板内宣称的 `A/B/X` 快捷键失效；内嵌页双重返回键+重复标题浪费 Pad 横屏首屏空间；大量触控热区 `< 40px`（最低 `16px`）；离开播放页即断音（已纳入 Sprint 2）。 |
| **P2（微卡顿 / 内存卫生 / 视觉细节）** | **5** | 首页切分类偶发 `rAF p99 = 33.4ms`（超 Sprint 2 `<=24ms` 门禁）；`commentsStore.byVideo` 无 LRU 上限且 `KeepAlive` 内 `IntersectionObserver` 未休眠；空间页卡片重复展示 UP 主名；A-B 循环激活后缺少常驻区间徽标；后台切回暂停态仍触发全量 `restart()`。 |

> **关键排期建议**：**全部 5 项 P0 + 4 项高影响 P1（含控制栏重构、侧栏非阻塞交互、消除双返回键、基础触控热区放大、首页切类帧率优化）必须直接折叠进 Sprint 2 一并交付**，避免 Sprint 2 在已有拥挤控制栏上继续叠加「弹幕输入条」和「云端收藏」时放大雪球效应。

---

## 1. 已验证通过的基线强项（实测证据）

为确保审计客观，以下核心稳定性指标经真实 Chromium 混沌压测**全部通过**：

| 压测项 | 压测方式（`1138×710` / `710×1138` / `390×844`） | 实测结果 |
| :--- | :--- | :--- |
| **中途打断导航锤击** | `首页 → 视频1 → 75ms 返回 → 视频2 → 110ms 跳视频3 → 70ms 返回 → 首页` × 3 轮 + 同卡片 `35ms` 极速进出 × 4 轮 | **0** 残留 `.media-transition` 遮罩；**0** 永久 `visibility: hidden` 封面；**0** 卡死 `inert` 页面帧；**0** 未释放媒体源；**0** Console/Page 错误 |
| **全屏中段连续打断** | 间隔 `55ms` 连点全屏/退出全屏 6 次 + `Esc` 逐层关闭侧栏与全屏 + 再次进出全屏 | **0** `topbar` 永久隐藏或 `inert` 锁定；`detail-page` 与 `shell.immersive` 100% 还原 |
| **异步乱序竞态防护** | 注入反向延迟队列（早请求 `380ms` 晚于新请求 `20ms`），极速切换首页 6 分类+换一换、评论「按热度↔按时间」、搜索连续输入 `晴→晴天→乐队` | **0** 过期数据回写；**0** 按钮永久禁用（`refreshBtnDisabled = false`）；最终展示严格匹配最新意图 |
| **播放+弹幕+评论滚动帧率** | `1138×710` 下播放 640×360 H.264/AAC + 60 条 Canvas 弹幕 + 滚动评论区 | **`rAF p50 = 16.7ms / p95 = 16.8ms / p99 = 16.8ms / max = 16.8ms`**；**0** Long Tasks (`>50ms`) |
| **长链路 DOM 与内存稳定性** | 连续 48 次 `Home ↔ Video 1..24` 往返 + CDP `HeapProfiler.collectGarbage` 强制 GC | `domNodes` 恒定 **`180 → 180`（Δ=0）**；媒体源 `resolve=50 / release=50`（零泄漏）；GC 后堆内存 `6.40 MB → 11.54 MB (24次) → 11.62 MB (48次)` 趋于平台期 |
| **全局页面横向溢出** | 全站 7 个路由 × 4 视口（`1440 / 1138 / 710 / 390`）检查 `documentElement` 与 `.page-frame` | **全部 0px 横向溢出**（注：播放器内部 `.control-row` 被 `overflow: clip` 掩盖的 `+57px` 溢出见 P0-1） |

---

## 2. P0 — 可复现阻断、功能不可达与状态机缺陷

### [P0-1] 手机竖屏（`390×844`）播放器控制栏溢出 `+57px`：「全屏」与「插件」按钮被裁切出视口不可点击
- **复现步骤**：
  1. 在 `390×844` 视口打开任意视频详情页 `#/video/video-1`；
  2. 观察内嵌播放器底部控制栏（播放器容器实测宽度 `320px`，`.control-row` 可用宽度 `296px`）。
- **实测证据（Headless Chromium `390×844`）**：
  - `.control-row` `scrollWidth = 353px` vs `clientWidth = 296px` → **`+57px` 溢出**，因 `.player-page { overflow: clip }` 被直接截断；
  - `插件列表 (···)`：`left = 300px, right = 332px`（超出右边界 **`+12px`**）；
  - **`全屏` 按钮**：`left = 333px, right = 365px`（超出右边界 **`+45px`**，完全不可见且用户无法触达！）；
  - 时间显示 `.time` 被挤窄至仅 `20px`；同时 CSS `@container player (max-width: 440px)` 直接隐藏了 `下一首`、`弹幕设置`、`播放速度`，且**没有任何二级入口兜底**。
- **定位代码**：`apps/web/src/pages/player/components/PlayerView.vue`（L669–L796、L998–L1013）。
- **修复建议**：重构 `.control-row` 为分级响应式结构——窄屏（`< 680px` / `< 440px`）把「画质 / 音质 / 倍速 / 弹幕设置 / 插件」收拢进统一的「更多设置」抽屉，确保主控行永不溢出、`全屏` 按钮 100% 锚定最右侧可见。
- **排期归属**：**立即折叠进 Sprint 2**（Sprint 2 还要在控制栏新增弹幕发送输入，必须先清障）。

### [P0-2] 小米 Pad 5 Pro（`1138×710` 横屏与 `710×1138` 竖屏）内嵌播放器彻底隐藏「弹幕设置」与音量滑块，无兜底入口
- **复现步骤**：
  1. 在小米 Pad 5 Pro 横屏（`1138×710`，两栏网格下播放器实测宽 **`644px`**）或竖屏（`710×1138`，播放器实测宽 **`640px`**）进入任意视频页；
  2. 尝试在内嵌播放态调整弹幕透明度/区域/屏蔽或调节音量大小。
- **实测证据**：
  - 因 `644px < 680px` 与 `640px < 680px`，小米 Pad 5 Pro **横竖屏双态全部命中** `@container player (max-width: 680px)`（`PlayerView.vue:1003`）：
    ```css
    .volume input, .danmaku-settings-btn { display: none; }
    ```
  - 实测 `hiddenByCss: ["弹幕设置"]`，且播放器内**不存在任何其他入口打开 `DanmakuPanel`**——Pad 用户若不先全屏，完全无法调整弹幕设置，也无法细调音量（只能静音/取消静音）。
- **定位代码**：`apps/web/src/pages/player/components/PlayerView.vue`（L722–L729、L998–L1007）。
- **修复建议**：
  1. 将弹幕开关与设置合并（或提供紧凑设置入口/收纳进统一设置抽屉），确保任意宽度下 1–2 步可达 `DanmakuPanel`；
  2. 窄屏下点击音量按钮可展开紧凑音量浮层/滑杆，或在设置抽屉中保留音量调节。
- **排期归属**：**立即折叠进 Sprint 2**（Sprint 2 规定窄屏通过 `DanmakuPanel` 发弹幕，若入口在 Pad 上被 `display: none` 隐藏，将直接阻断 Sprint 2 弹幕发送验收！）。

### [P0-3] 观看历史页与收藏页的单条删除按钮在平板（`1138px` / `710px`）上 `opacity: 0` 完全不可见
- **复现步骤**：
  1. 在小米 Pad 5 Pro（横屏 `1138px` 或竖屏 `710px`，纯触控无悬停指针）打开「历史」或「收藏」页；
  2. 尝试删除单条观看记录或从收藏夹移除单个视频。
- **实测证据**：
  - 视觉确认：`history-page.png` 卡片右上角无任何删除按钮可见；
  - Chromium 实测（`1138×710`）：
    - `HistoryPageView.vue` `.remove-history`：`computed opacity = "0"`, 尺寸 `30×30px`；
    - `FavoritesPageView.vue` `.remove-video`：`computed opacity = "0"`, 尺寸 `29×29px`。
  - 根因：两处 CSS 均仅在 `:hover` 或 `@media (max-width: 600px)` 时设置 `opacity: 1`，**完全遗漏了 `@media (hover: none), (pointer: coarse)`**，导致所有宽度 `> 600px` 的平板触控设备完全无法看到单条删除按钮。
- **定位代码**：`apps/web/src/pages/history/components/HistoryPageView.vue`（L144–L156）、`apps/web/src/pages/favorites/components/FavoritesPageView.vue`（L229–L277）。
- **修复建议**：改为 `@media (hover: none), (pointer: coarse), (max-width: 600px) { opacity: 1; }`，并将按钮尺寸从 `29–30px` 提升至至少 `40×40px`（`min-width: 2.5rem; min-height: 2.5rem`），深浅双主题统一使用语义 token（`FavoritesPageView.vue:233` 还存在硬编码 `#ffffffde` / `#444` 导致暗黑模式下刺眼白块）。
- **排期归属**：**立即折叠进 Sprint 2**（Sprint 2 同步改造收藏页，举手之劳一并修复历史与收藏两页）。

### [P0-4] 进度条拖动/跳转状态机（`seekPhase`）缺少外部打断与超时恢复，导致时间轴与时间文本永久冻结
- **复现步骤**：
  1. 进入视频播放页；
  2. 触摸或拖动进度条至 `0:15`（触发 `pointerdown` / `input`，进入 `seekPhase = 'dragging'`），随后手指滑离/未触发 `change` 或此时点击评论区时间戳 `00:05`（或外部 `seek` / A-B 回弹 / 关键帧偏差 `>1000ms`）；
  3. 观察播放器进度条与时间显示。
- **实测证据（Headless Chromium 复现）**：
  - 实测 `seekAfterDragAndCommentJump`：`WebPipeline` 实际播放位置已准确跳转至 `snapPosMs = 5000ms`，但 UI 仍永久卡死在 **`uiSliderVal = 15000`, `uiTimeText = "0:15 / 0:20"`**！
  - 根因（`PlayerView.vue:231-255`）：
    1. `seekPhase === 'dragging'` 只监听 `<input>` 自身的 `change` 和 `pointercancel`，不监听 `window` 的 `pointerup` / `blur`，也未在 `props.epoch` 变化时重置；
    2. `seekPhase === 'pending'` 仅在 `Math.abs(props.session.positionMs - seekDraft) <= 1000` 时清除，**无超时兜底**——一旦真实定位落点偏差 `> 1s`（如关键帧对齐、片尾截断、A-B 区间覆盖或被外部跳转抢占），`seekDraft` 永远不会释放。
- **定位代码**：`apps/web/src/pages/player/components/PlayerView.vue`（L231–L262）。
- **修复建议**：
  1. 在 `previewSeek` 时注册一次性 `window` `pointerup` / `pointercancel` 兜底清理；
  2. 在 `commitSeek` 时启动 `1200ms` 安全超时，超时后强制 `cancelSeek()` 回归真实 `props.session.positionMs`；
  3. 当 `props.epoch` 发生变化且当前非按压态时，若与最新位置一致或超过 1 个 poll 周期即解除 `seekDraft`。
- **排期归属**：**立即折叠进 Sprint 2**（极小改动，彻底消除进度条“假死”隐患）。

### [P0-5] 在播放页点击顶栏右上角 `▷ 返回播放` 图标会卸载并重解析重启当前视频
- **复现步骤**：
  1. 打开 `#/video/video-1` 并开始播放（`resolveCalls = 1, epoch = 1`）；
  2. 观察 `AppShell` 顶栏右上角设置图标左侧仍显示 `▷`（`aria-label="返回播放"`）；
  3. 点击该 `▷` 按钮。
- **实测证据（Headless Chromium 复现）**：
  - 点击前：`hash = "#/video/video-1"`, `resolveCalls = 1`, `epoch = 1`；
  - 点击后：路由先跳 `/player`，再由 `player/index.vue:11` 执行 `router.replace('/video/video-1?play=1')` → 触发 `VideoDetailPage` 的 `onBeforeRouteLeave(actions.deactivate)` → **卸载 `MediaPlayer`、中断音画、重新调用 `media.resolve`**（`resolveCalls = 2, epoch = 3`）！
- **定位代码**：`apps/web/src/components/app-shell/AppShell.vue`（L15）、`apps/web/src/App.vue`（L28）、`apps/web/src/pages/player/index.vue`（L8–L12）。
- **修复建议**：在 Sprint 2 落地「全局常驻迷你播放器」时，彻底移除顶栏这个易误解的 `▷` 孤立图标（由底部迷你播放器统一承载回跳能力）；若需保留，当 `route.meta.mediaEntry && route.params.videoId === player.session?.videoId` 时必须隐藏或设为 no-op。
- **排期归属**：**立即折叠进 Sprint 2**（与迷你播放器架构天然统一）。

---

## 3. P1 — 高摩擦操作路径、控制栏杂乱与平板人因缺陷

### [P1-1] 播放器控制栏信息过载（单行 14–15 项）且「人声伴奏分离」深埋在反直觉的 `···` 图标下
- **现状诊断**：
  - Desktop 宽屏 `.control-row` 单行平铺 **14 项控件**（上一首、播放/暂停、下一首、时间、音量+滑块、弹幕开关、弹幕设置、EQ、A-B 循环、队列、画质、音质、倍速、`···`、全屏）；小米 Pad 5 Pro 实拍（`watch-pad-portrait.png`）与压测确认内嵌态单行硬塞 **13 项**，图标间距压缩到 `0.05rem (0.8px)`，按钮宽仅 `36px`。
  - 更致命的是语义错位：最右侧全屏旁的 `···`（`MoreHorizontal`）按行业惯例是“更多设置”，但实际**只打开插件列表**；而 MiaoMusic 最核心的音乐练唱王牌能力——**「人声伴奏分离」**——就藏在这个无标签 `···` 的二级路由里！
- **控制栏重整建议（极简黑白灰、冷静克制、高频 1 步直达）**：
  - **桌面宽屏（`> 820px`）**：`[播放/暂停] [下一首] [时间]` ← 留白 → `[弹幕开关] [弹幕输入条(S2)] [音量] [练唱/音效(EQ·A-B·分离)] [队列] [画质/倍速] [设置⚙(音质·弹幕设置·插件)] [全屏]` → 单行压减至 **9–10 项清晰控件**，留白充足；
  - **平板内嵌（`500px–820px`，覆盖小米 Pad 5 Pro 横竖屏 `640–644px`）**：`[播放/暂停] [时间]` ← 留白 → `[弹幕开关] [音效/练唱] [队列] [画质] [更多⚙(倍速·音质·弹幕设置·音量·插件)] [全屏]` → 从 **13 个拥挤按钮降至 8 个 `>= 44px` 舒适大热区**，且零功能缺失；
  - **手机竖屏（`< 500px`，如 `320px` 播放器）**：`[播放/暂停] [时间]` ← 留白 → `[弹幕] [音效/练唱] [更多⚙(队列·画质·音质·倍速·弹幕设置·插件)] [全屏]` → 仅 **6 个按钮**，`296px` 内宽绰绰有余，绝不裁切！
- **排期归属**：响应式收拢与 `⚙` 统一设置抽屉 **折叠进 Sprint 2**；统一「练唱工作室」多 Tab 抽屉（整合 EQ + A-B + 人声分离 + 升降调）归入 **Sprint 3**。

### [P1-2] 侧栏打开时锁死播控（`:inert="!!sidebar"`）、截断控制图标、且使面板内标注的 `A/B/X` 快捷键全部失效
- **实测与视觉证据**：
  1. **视觉截断**（`player-studio-eq-polished.png`）：`PlayerView.vue`（L981）使用 `mask-image` 硬渐变淡出控制栏，导致 `🎛️` EQ 图标正好被腰斩半截在侧栏边缘，且进度条继续穿透到半透明黑底侧栏下方。
  2. **播控锁死**：Chromium 实测打开 EQ 侧栏后，`controlsInertWhenSidebarOpen = true`，`.sidebar-dismiss` 铺满 100% 播放器宽度，且侧栏遮挡了右侧 **8 个（Desktop 41% 宽）/ 9 个（Pad 55% 宽）/ 10 个（Phone 90% 宽）** 控制按钮。练唱用户在调节 10 段 EQ 或微调 A-B 点（`-0.5s/+0.5s`）时，**无法直接按暂停或拖进度条试听**，只能先点空白关掉侧栏 → 拖进度 → 再重新打开侧栏！在各侧栏间切换（如 EQ → A-B 循环）也需 2 次点击。
  3. **快捷键自相矛盾**：`LoopPanel.vue`（L97–L105）按钮明确写着 **`设 A 点 (A)` / `设 B 点 (B)` / `清除循环 (X)`**，但 `PlayerView.vue`（L408）写死了 `active: () => !props.covered && !sidebar.value && !helpOpen.value`——**打开区间循环侧栏的瞬间，键盘按 `A` / `B` / `X` / `Space` 反而全部失灵！**
- **修复建议**：
  1. 当 `playerWidth > 680px`（Desktop & 全屏 Pad）打开侧栏时，将 `.overlay-top` 与 `.overlay-controls` 的 `right` 收缩为 `min(22rem, 90%)`（替代 `mask-image` 硬裁切），取消 `.overlay-controls` 的 `:inert`，并将 `.sidebar-dismiss` 底部避让控制栏（`bottom: 5.5rem`），实现“边调 EQ/A-B 边播控拖进度”；
  2. 打开 `'eq' | 'loop' | 'danmaku' | 'queue'` 侧栏时仍允许非文本输入态的播控快捷键（`Space`、`A`、`B`、`X`、`←/→`）。
- **排期归属**：**折叠进 Sprint 2**（大幅提升工作室 EQ/循环与 Sprint 2 弹幕侧栏交互品质）。

### [P1-3] 内嵌播放页存在「双重返回键 + 重复标题」，且小米 Pad 5 Pro 横屏首屏垂直空间浪费严重
- **实测与视觉证据**：
  - 在 `watch-pad-portrait.png` 及全量 4 视口压测中均确认：`outerBackVisible = true`（`VideoDetailView.vue:154` `← 返回`）与 `innerBackVisible = true`（`PlayerView.vue:585` `← 【4K 60帧】晴天...`）同时出现，纵向仅相隔 **`24px`**，且视频标题同时在播放器顶部遮罩和下方 `<h1>` 重复渲染。
  - 小米 Pad 5 Pro 横屏（`1138×710`）首屏高度预算拆解：
    `AppShell.topbar (80px)` + `PageFrame top padding (28px)` + `detail-topbar ← 返回 (52px)` + `16:9 播放器 (362px)` + `标题/UP/互动栏 (220px)` = **`742px > 710px`**！
    结果导致（见真机截图 `pad-real-watch-comments.png`）：**首屏 0 条评论可见**，用户只要往下滑 `150px` 看第一条评论，上方播放器就被顶出视口一半！
- **定位代码**：`apps/web/src/pages/player/components/PlayerView.vue`（L584–L594）、`apps/web/src/pages/video-detail/components/VideoDetailView.vue`（L153–L157）、`apps/web/src/components/app-shell/AppShell.vue`（L21）。
- **修复建议**：
  1. 在 `PlayerView.vue` 中，当 `embedded && !fullscreen` 时**隐藏 `.overlay-top` 里的返回按钮与标题**（仅保留简洁悬停或全屏时展示完整顶栏），彻底消除双重返回与重复标题；
  2. 针对短高横屏（`@media (max-height: 760px)`，精准命中小米 Pad 5 Pro 横屏 `710px`），将 `--bar-height` 从 `5rem (80px)` 精简至 `3.5rem (56px)`，`.page-frame` 顶距从 `1.75rem (28px)` 降至 `1rem (16px)`，`.detail-topbar` 紧凑化或与右侧栏对齐，立省 **`~60–76px`** 黄金高度。
- **排期归属**：**折叠进 Sprint 2**。

### [P1-4] 核心用户任务操作路径效率（Click / Tap Count）全链路盘点

| 核心用户流 | 当前步数（桌面 / Pad / 手机） | 路径瓶颈与摩擦点 | 目标步数 & 归属 |
| :--- | :---: | :--- | :---: |
| **1. 首页发现 → 播放** | **1 步**（若切「音乐」区则 **2 步**） | 点击封面即原地变形自动播，体验极佳；但默认「推荐」是 B 站全站杂项（见 `pad-real-device-home.png` 的 GTA6/牛排/槟榔），未记忆用户上次分区 | **1 步**（记忆上次分区，Sprint 3） |
| **2. 阅读评论 → 跳时间戳** | 桌面/Pad横屏：滚屏 + **1 步**<br>Pad竖屏/手机：**2 步**（切评论 Tab → 点时间戳） | 跳时间戳会 `scrollIntoView` 滚回顶部播放器，丢失评论阅读位置；Pad 横屏评论区完全在折线以下 | 滚回顶部时提供「回到原评论」锚点或吸顶微缩画面（Sprint 3） |
| **3. 切换下一相关推荐** | 桌面/Pad：**1 步**<br>手机（`<440px`）：**滚动 + 1 步** | 手机端播放器 `SkipForward` 被 CSS 隐藏，必须滑到页面中部点击相关列表 | 窄屏保留或收纳切歌入口（Sprint 2） |
| **4. 开启 A-B 区间循环** | 触控：**4–5 步**（唤出控栏→点 `🔁`→设 A→等→设 B）<br>键盘：**2 键**（`A`→`B`，但开侧栏时失效！） | 练唱高频动作每次都要进抽屉；侧栏打开后无法按暂停/拖进度也无法用键盘 `A/B/X` | 侧栏不锁播控 + 恢复快捷键（**Sprint 2**）；支持控制栏快捷 A-B 胶囊（Sprint 3） |
| **5. 开启人声伴奏分离** | **4–5 步**（唤控栏→点无标签 `···`→选插件→跳详情页→开开关） | MiaoMusic 最强差异化卖点被藏在反直觉的 `···` 深层菜单中，手机端入口甚至被裁切 | **2 步**（Sprint 2 先解裁切并明确标识；Sprint 3 合并进「练唱工作室」一键切换原唱/伴奏/纯人声） |
| **6. 收藏当前视频** | **3 步**（点收藏→选文件夹单选→点确认） | 仅支持单选本地树，无云端收藏夹；互动栏占用了黄金位置给「复制 BV 号」却缺少「加入队列」按钮 | Sprint 2 实现本地+云端多选同步；Sprint 3 在互动栏补充「加入队列」并把「复制 BV 号」收入次级操作 |
| **7. 边逛其他页面边听歌** | **不可达（切页即断音）** | `VideoDetailPage` `onBeforeRouteLeave` 强制停播卸载 `MediaPlayer` | **1 步无断音**（**Sprint 2 P0 全局常驻迷你播放器**） |

### [P1-5] 多页面存在系统性过小触控热区（`< 40px`）
实测 Chromium 覆盖 `1138×710`、`710×1138`、`390×844` 发现以下高频触控元素未达到触控安全底线（`40×40px`）：

| 组件 / 页面 | 元素 | 实测尺寸（Pad / 手机） | 问题与修复建议 |
| :--- | :--- | :---: | :--- |
| `AppShell.vue`（L25–L46） | 顶栏导航 `首页/搜索/历史/收藏` 与 `.icon-link` | 导航 **`27×43px`** (Pad) / **`25×38px`** (手机)；图标 **`32×40px`** (手机) | 无左右内边距导致热区极窄。建议给 `nav a` 增加 `padding: .65rem .45rem`（宽 `>= 42px`），`.icon-link` 保持 `min-width: 2.5rem (40px)` |
| `PlayerView.vue`（L949） | 进度条 `<input type="range">` 与 `.player-button` | 进度条高 **`24px`**；按钮宽 **`36px`** (Pad) / **`32px`** (手机) | 触控拖进度条极易误触下方按钮。将 `.timeline` 触控高度扩至 `2.25rem (36px)`（视觉轨道保持 `3px`），控制栏按钮缩减数量后统一保持 `>= 40px` |
| `SearchPageView.vue`（L180–L184） | 搜索历史标签 `.chip-main` 与删除 `.chip-remove` | 主体高 **`34px`**；删除 `×` **`30×34px`** | `×` 紧贴标签右侧且偏小，触屏极易误删历史。将芯片 `min-height` 升至 `2.5rem (40px)`，`.chip-remove` 宽 `>= 2.25rem (36–40px)` |
| `HistoryPageView.vue` / `FavoritesPageView.vue` | 卡片删除按钮 `.remove-history` / `.remove-video` | **`30×30px`** / **`29×29px`** | 提升至 `40×40px`（兼解决 P0-3） |
| `VideoTile.vue`（L83–L89） | 卡片内 UP 主跳转按钮 `.author-link` | **`60–72 × 16–17px`** | 嵌在整卡点击区域内的 `16px` 高按钮极易误点进视频或误点进空间。建议放宽 `padding: .35rem 0` + 负外边距保持排版不动而热区达 `36px+` |
| `CommentItem.vue`（L548–L658） | 评论赞 / 回复 / 展开子回复按钮 | 高 **`32px`** (`2rem`) | 触控设备上提升至 `min-height: 2.35rem`–`2.5rem` 并增加水平间距 |
| `SettingsPageView.vue`（L81–L110） | `UiSwitch` `<input class="ui-toggle">` 与「管理插件」链接 | 开关本体 `36×20px`（外层 `<label>` 撑满整行故可点）；链接高 **`20px`** | 将 `.row-link` 设为 `min-height: 2.5rem; display: inline-flex; align-items: center` |

- **排期归属**：`AppShell` / `PlayerView` / `Search` / `History` / `Favorites` 热区修复 **折叠进 Sprint 2**；`VideoTile` / `CommentItem` / `Settings` 细节热区归入 **Sprint 3**。

---

## 4. P2 — 性能微抖动、内存卫生与页面视觉精致度

### [P2-1] 首页切换分类时偶发 `rAF p99 = 33.4ms`（超过 Sprint 2 `<= 24ms` 帧率门禁）
- **实测证据**：在 `1138×710` 首页连续滚动并切换 `热门 / 音乐 / 推荐` 分区时，测得 `homeScrollRaf: p50 = 16.7ms, p95 = 16.8ms, p99 = 33.4ms, max = 33.4ms`（完整 20 次导航会话累计 `CLS = 0.066`）。相比之下，播放页弹幕+评论滚动为 `p99 = 16.8ms`。
- **修复建议**：为 `.video-tile` 添加 `contain: layout style; content-visibility: auto; contain-intrinsic-size: auto 240px;`，减少切换分类瞬间整页 8–24 张卡片同时 layout/paint 的单帧尖峰，并给 `MediaCover` 占位锁死宽高比将 CLS 压至 `< 0.01`。
- **排期归属**：**折叠进 Sprint 2**（直接对齐 Sprint 2 门禁表 `rAF p99 <= 24ms`）。

### [P2-2] `commentsStore.byVideo` 无容量淘汰 + `KeepAlive` 内 `CommentSection` 的 `IntersectionObserver` 未随失活断开
- **实测证据**：`apps/web/src/stores/media.ts`（L13）已对 `previews` 做好 24 条 LRU 限制，但 `apps/web/src/stores/comments.ts`（L79）的 `byVideo` 字典永不回收，长会话浏览上百视频后将持续积攒评论树内存；同时 `apps/web/src/components/comments/CommentSection.vue`（L390–L441）仅在 `onBeforeUnmount` 断开 `IntersectionObserver`，未像 `useHomePage` 那样在 `onDeactivated` 中休眠。
- **修复建议**：为 `commentsStore.byVideo` 增加 20 视频 LRU 上限；在 `CommentSection.vue` 挂载 `onActivated` / `onDeactivated` 启停 `IntersectionObserver`。
- **排期归属**：**Sprint 3**。

### [P2-3] A-B 循环激活后缺少常驻区间时间戳提示
- **视觉证据**：`player-studio-eq-polished.png` 中，`A-B 循环已开启` Toast 1.4 秒后消失，之后播放器界面上仅剩进度条上的两条极细竖线，无法一眼获知当前循环区间起止时间（如 `0:05–0:12`）与循环次数。
- **修复建议**：当 `loopA !== null` 时，在控制栏左侧时间旁或播放器右上角显示极简黑白灰小胶囊（如 `A-B 0:05–0:12`），点击直接唤出 `LoopPanel` 微调。
- **排期归属**：**Sprint 3**（与「练唱工作室 Pro」联动）。

### [P2-4] 辅助页面信息层级与去冗余打磨
- **首页（`pad-real-device-home.png`）**：顶栏缺少登录态轻量指示（无法在不点进设置的前提下知道是否已登录），建议在设置齿轮旁或头像位提供极简登录态点/入口；并持久化首页最后选择的分区（方便音乐用户打开默认落在「音乐」或「现场」）。
- **历史页（`history-page.png`）**：封面底部进度条（`.cover-progress`）对比度偏低；`今天` 仅有 2 条记录时 3 列大卡片右侧大片留白且把 `昨天` 挤出首屏，建议略微收紧卡片最小宽度（`13.5rem`）以提升信息密度并提高进度条可读性。
- **UP 空间页（`space-page.png`）**：页内每张投稿卡片都重复显示该 UP 主自己的昵称，且点击还会跳回当前同一个空间页——建议在空间页隐藏卡片上的重复作者名，改展示发布日期。
- **排期归属**：**Sprint 3**。

### [P2-5] `WebPipeline` 切回前台标签页时，即便处于暂停态也触发全量 `player.seek` → `restart()`
- **定位代码**：`apps/web/src/playback/WebPipeline.ts`（L26）：
  ```ts
  else if (this.source) void this.request('player.seek', { positionMs: position * 1000 })
  ```
- **影响**：用户暂停视频后切去其他应用/标签再切回，会无故触发一次 Worker 重开与缓冲闪烁。建议仅在需要刷新画面或 `desired === 'playing'` 时重开，暂停态可按需仅补绘当前帧或延迟到恢复播放时定位。
- **排期归属**：**Sprint 3**（或 Sprint 2 涉及 `WebPipeline` 后台播放改造时顺手修掉）。

---

## 5. Sprint 2 vs Sprint 3 落地分流清单（Action Plan）

### 必须立即折叠进 Sprint 2（共 10 项，作为 Sprint 2 UX 验收前置门禁）
1. **[P0-1] 手机窄屏播放器控制栏溢出修复**：消除 `390×844` 上 `+57px` 裁切，保证「全屏」按钮与所有功能 100% 可达。
2. **[P0-2] 平板内嵌「弹幕设置」与音量入口恢复**：解除 `@container player (max-width: 680px)` 对 `.danmaku-settings-btn` 的硬隐藏，确保小米 Pad 5 Pro 横竖屏均可打开 `DanmakuPanel`（与 Sprint 2 弹幕发送强绑定）。
3. **[P0-3] 历史/收藏页平板单条删除可见化**：补充 `@media (hover: none), (pointer: coarse)` 显露删除按钮、修复暗色模式硬编码白底并放大热区至 `>= 40px`。
4. **[P0-4] 时间轴 `seekPhase` 状态机防冻结**：补齐 `window pointerup` 清理、`1200ms` 超时回退与外部 `epoch` 跳转解除。
5. **[P0-5] 消除播放页顶栏 `▷ 返回播放` 自点重启**：由 Sprint 2 全局迷你播放器接管回跳，避免播放页内重复触发卸载重载。
6. **[P1-1 (Part 1)] 播放器控制栏瘦身与统一「更多设置 `⚙`」抽屉**：内嵌 Pad 从 13 个拥挤按钮压缩到 `<= 8` 个清晰控件，消除 `···` 歧义。
7. **[P1-2] 侧栏非阻塞播控 + 恢复 `A/B/X/Space` 快捷键 + 移除 `mask-image` 图标腰斩**。
8. **[P1-3] 消除内嵌页双重返回键与重复标题 + 短高横屏（`<=760px`）顶栏紧凑化**（小米 Pad 5 Pro 横屏释放 `~60–76px` 首屏高度）。
9. **[P1-5 (Part 1)] 高频触控热区补齐 `>= 40px`**（`AppShell` 导航、`PlayerView` 进度条与按钮、`Search` 历史芯片 `×`）。
10. **[P2-1] 首页切分类单帧尖峰优化**（`content-visibility: auto`，将 `homeScrollRaf p99` 从 `33.4ms` 压至 `<= 24ms` 门禁内）。

### 排入 Sprint 3（差异化体验与精细打磨）
1. **[P1-1 (Part 2) + P1-4] 统一「练唱工作室」抽屉**：将人声伴奏分离、10 段 EQ、A-B 循环与升降调整合为一处 1–2 步直达，搭配常驻 A-B 区间小胶囊（**[P2-3]**）。
2. **[P1-4] 观看页互动栏增加「加入队列」**，次级化「复制 BV 号」；记住首页最后选中分区。
3. **[P1-5 (Part 2)] 次级触控热区打磨**（`VideoTile` UP 主链接、`CommentItem` 操作行、`Settings` 链接行）。
4. **[P2-2 + P2-5] 内存与后台切回卫生**：`commentsStore.byVideo` 20 视频 LRU 淘汰、`CommentSection` `KeepAlive` 休眠断观察、`WebPipeline` 暂停态切回免 `restart()`。
5. **[P2-4] 辅助页面层级打磨**：顶栏登录态轻指示、历史页高对比进度条与紧凑网格、UP 空间页隐藏卡片重复作者名改显示发布日期。
