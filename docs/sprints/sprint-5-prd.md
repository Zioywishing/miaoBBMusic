# MiaoMusic Sprint 5 PRD — 全端旗舰人因打磨与零卡顿性能加固（Desktop + Pad + Phone）

- **文档版本**：v1.1（已对齐 [`product-principles.md`](./product-principles.md) 永久产品宪章）
- **负责角色**：Product Director (`studio-pm`)
- **输入基线**：Sprint 1–4 功能闭环 + [`docs/sprints/ux-audit-baseline.md`](./ux-audit-baseline.md)（首席体验官 `studio-uxo` 深度审计报告）
- **核心定位**：**Desktop（`1440×900` / Linux Electron AppImage）**、**Pad（`1138×710` & `710×1138` / 小米 Pad 5 Pro）**、**Phone（`390×844` / `360×800` / `320px`）**三大形态全为一等公民，严格遵循 [`docs/ui-guidelines.md`](../ui-guidelines.md) 黑白灰极简美学与全链路 `border-box` 规范。

---

> **永久产品宪章约束（v1.1 修订）**：严格遵守 [`docs/sprints/product-principles.md`](./product-principles.md)：
> - **插件边界**：播放器侧栏绝不硬编码 EQ / 频谱等 DSP 标签；`[ ··· ]` 侧栏统一聚合「已安装 `.mbplugin` 插件（如 `org.miaobb.separation`、`org.miaobb.equalizer`、未来 `org.miaobb.visualizer`）」与 Core 轻量播控工具（`循环与书签` / `字幕歌词` / `定时关闭`）。
> - **视觉基准**：手机底部导航、桌面小窗、平板分栏与所有列表均贯彻 `A · 纯白` 无框细线极简美学（零边框卡片、零徽章汤、羽量级分隔线）。

## 0. 产品愿景与 Sprint 5 目标

经过 Sprint 1–4，MiaoMusic 已完成「B 站全功能生态 + 顶级唱练工具」的能力覆盖。**Sprint 5 的唯一主题是「匠心抛光与极致流畅」——让每个端都像原生为其量身定制，并把性能门禁从 `24ms` 进一步收紧至 `rAF p99 <= 20ms`、`0` 长任务、`0` 内存泄漏**：
1. **手机端拇指人因（Phone-First `<= 600px`）**：底部单手导航栏与 `MiniPlayerBar` 无缝堆叠、下拉关闭手势、`>= 44px` 拇指热区、零局促控件。
2. **桌面端效率旗舰（Electron Desktop）**：系统原生媒体键（`MediaSession` + Electron `globalShortcut`）、跨重启记住窗口尺寸位置、紧凑画中画/小窗模式切换、全列表键盘与悬停精雕。
3. **平板分栏与唱练效率革命（Pad Studio Ergonomics）**：整合极简播控与 `.mbplugin` 插件抽屉（1–2 步直达已安装音频插件 / A-B 循环与书签 / 字幕歌词，Core 零 DSP 堆砌）、舞台常驻 A-B 循环小胶囊、详情页互动栏直加队列及全站细节打磨。
4. **深度性能加固与自动化门禁（Zero-Jank Engineering）**：`commentsStore` 20 视频 LRU 淘汰、`CommentSection` `KeepAlive` 休眠断观察、`WebPipeline` 暂停态免重开、全长列表 `content-visibility: auto` / 虚拟化，以及覆盖 6 视口双主题的自动化性能基准脚本 `tool/perf-audit.mjs`。

---

## 1. 范围划分（P0 vs P1）

| 优先级 | 模块 | 交付范围 |
| :--- | :--- | :--- |
| **P0（必须交付）** | 1. 手机端拇指人因（`<= 600px`） | 手机底部 5 项单手导航栏（`首页 / 动态 / 搜索 / 历史 / 收藏`）；`MiniPlayerBar` 紧贴底部导航上方无缝堆叠 + `PageFrame` 动态双重留白；抽屉下拉手势与迷你条横滑切歌；全手机高频控件 `>= 44px` 热区。 |
| **P0（必须交付）** | 2. 桌面端效率体验（Electron） | Chromium `navigator.mediaSession` + Electron `globalShortcut` 系统媒体键（防双触发、退出注销）；跨重启记忆窗口几何（`x/y/width/height/maximized` + 多屏离屏防丢校验 + 暗色首帧防白屏）；紧凑小窗/置顶 PiP 切换（0ms 断音）；全列表 `:focus-visible` 与键盘导航。 |
| **P0（必须交付）** | 3. 平板分栏与练唱工作室整合 | 统一极简 `[ ··· ]` 播控与插件抽屉（清晰分区聚合「已安装 `.mbplugin` 音频插件」与 Core「循环书签 / 歌词字幕 / 定时关闭」，1–2 步直达、非阻塞播控与快捷键、Pad 横屏全屏静谧分栏）；舞台常驻紧凑 `A-B` 循环胶囊（点击直达/一键清除）；`VideoInteractBar` 新增「加入队列」并次级化「复制 BV 号」；首页记忆末次分区、顶栏登录状态轻指示、UP 空间页去重作者名改显日期。 |
| **P0（必须交付）** | 4. 深度性能加固与 `tool/perf-audit.mjs` | `commentsStore.byVideo` 20 视频 LRU 淘汰；`CommentSection` `onDeactivated` 断开 `IntersectionObserver`；`WebPipeline` 暂停态切回前台免 `restart()`；全长列表 `content-visibility: auto`（超长列表按需虚拟化）；新增 `tool/perf-audit.mjs` 自动化压测 6 视口冷启动、滚动 `rAF p99 <= 20ms`、0 长任务、50 次导航零泄漏、0 横向溢出。 |
| **P1（弹性增强）** | 手机导航位置偏好设置 | 在 `SettingsPage` 提供「手机导航栏位置：自动（推荐）/ 底部 / 顶部」偏好项，默认 `自动`（`<= 600px` 底部，`> 600px` 顶部）。 |

---

## 2. 功能规格与验收标准（P0）

### 2.1 手机端拇指人因（Phone-First Thumb Ergonomics `<= 600px`）— P0

#### 用户故事
> 作为在 390px / 360px 手机上单手刷 B 站听歌的用户，我希望用大拇指在屏幕底部轻松切换「首页 / 动态 / 搜索 / 历史 / 收藏」，迷你播放器严丝合缝叠在底部导航栏上方，滑动即可切歌或收起队列，每个按钮都能一按即中绝不误触。

#### 交互与布局规格
1. **响应式导航切换（`AppShell.vue`）**：
   - **Phone（`<= 600px`，非全屏沉浸态）**：
     - **精简顶栏**（`height: 3.25rem`）：左侧展示极简当前页标题或 `MiaoMusic` 字标，右侧保留轻量登录状态点与 `设置` 图标按钮（热区 `>= 44px × 44px`）。
     - **底部单手导航栏**（`height: calc(3.5rem + env(safe-area-inset-bottom, 0px))`）：贴底固定，`background: var(--surface)`、`border-top: 1px solid var(--line)`，均分 5 栏（`首页` / `动态` / `搜索` / `历史` / `收藏`），每栏为单色图标（`1.15rem`）+ 两字标签（`0.68rem`），激活态呈现 `var(--ink)` 文字与顶部 `2px` 细激活条，非激活态 `var(--muted)`。
     - 单项触控热区在 `320px` 极窄屏下亦达 `64px × 56px`（远超 `44px` 拇指人因下限），0 拥挤、0 换行。
   - **Pad（`601px–1023px`）与 Desktop（`>= 1024px`）**：保持经典的顶部极简单色下划线导航栏，不出现冗余底部 Tab 栏。
2. **`MiniPlayerBar` 与底部导航栏无缝堆叠**：
   - 在 `<= 600px` 且迷你播放器激活时，`MiniPlayerBar` 紧贴底部导航栏正上方停靠（`bottom: calc(3.5rem + env(safe-area-inset-bottom, 0px))`，与底栏共享 `1px solid var(--line)` 分隔线，无漂浮缝隙、无重叠遮挡）。
   - `AppShell` 统一导出 CSS 变量 `--bottom-chrome-offset`（`= 底部导航高度 + 迷你播放器高度 + 安全区`），`PageFrame` 动态应用该底边距，保证所有可滚页面滚至最底仍留有 **`>= 12px`** 呼吸余量。
3. **触控手势与 `>= 44px` 热区达标**：
   - 手机端底部弹出的队列抽屉与浮层面板支持**向下轻滑（`>= 60px`）跟手关闭**（`prefers-reduced-motion` 下瞬时收起）。
   - `MiniPlayerBar` 歌曲信息区支持**左右轻滑（`>= 50px`）快速切换下一首 / 上一首**（带轻量位移反馈，垂直滚动时自动取消防误触）。
   - 手机视口下，所有高频交互元素（`VideoInteractBar` 按钮、`Search` 筛选条与清除键、`VideoTile` `⋯` 快捷按钮、`History/Favorites` 删除键、`CommentItem` 赞/回复/删、`PlayerView` 播控按钮与进度条触控带）有效触控尺寸全部达到 **`>= 44px × 44px`**。

#### 验收标准（AC）
- [ ] **AC-PHN-1**：在 `390×844`、`360×800`、`320×640` 下自动呈现极简底栏 5 项导航，所有导航项与高频按钮实测触控区 `>= 44px`；在 `710×1138`、`1138×710`、`1440×900` 保持顶栏导航。
- [ ] **AC-PHN-2**：手机端迷你播放器激活时与底栏严丝合缝堆叠，全站任意页面滚底最后一项内容距迷你播放器上沿 **`>= 12px`**，零遮挡、零横向溢出。
- [ ] **AC-PHN-3**：手机端抽屉下拉关闭与迷你条左右滑切歌流畅跟手，不与纵向滚动冲突；双主题对比度清晰。

---

### 2.2 桌面端效率旗舰体验（Desktop Power-User Ergonomics — Electron）— P0

#### 用户故事
> 作为在 Linux / 桌面端使用 MiaoMusic AppImage 边写代码边听歌的用户，我希望直接按键盘物理媒体键暂停/切歌，重启应用后窗口自动回到我上次放的位置和大小，还能一键缩成置顶极简小窗放在屏幕角落边看边干活。

#### 交互与系统集成规格
1. **系统原生媒体键与 `MediaSession` 联动**：
   - 在 Web 层接入标准 `navigator.mediaSession`：实时同步 `MediaMetadata`（歌名、UP 主、封面图、专辑 `MiaoMusic`）、`playbackState`（`playing`/`paused`/`none`）与 `setPositionState`（时长/倍速/进度），完整响应 `play`、`pause`、`previoustrack`、`nexttrack`、`seekbackward`（`-10s`）、`seekforward`（`+10s`）、`seekto`、`stop`（同步惠及 Android WebView 与桌面 Linux MPRIS！）。
   - 在 Electron 主进程（`apps/desktop/src/main.mjs`）补强系统级 `globalShortcut` 媒体键桥接（`MediaPlayPause`、`MediaNextTrack`、`MediaPreviousTrack`、`MediaStop`），仅在存在活跃播放会话时透传至渲染进程，通过统一媒体指令去重窗口（`250ms`）杜绝与 Chromium 原生 MediaSession 重复触发；并在 `app.on(will-quit)` 时 100% 注销，绝不劫持退出后的系统快捷键。
2. **跨重启记忆窗口几何（`window-state.json`）**：
   - 在 `apps/desktop/src/main.mjs` 持久化 `{ x, y, width, height, isMaximized }` 至 `userData/window-state.json`（`resize` / `move` 300ms 防抖写入，`close` 强制落盘；处于小窗模式或全屏模式时不覆写常规窗口尺寸）。
   - 冷启动恢复时通过 Electron `screen.getAllDisplays()` 校验坐标可见性：若外接显示器已拔出导致原坐标离屏，自动安全回落并居中至当前主屏工作区。
   - 根据上次主题偏好同步设置 `BrowserWindow.backgroundColor`（深色 `#161616` / 浅色 `#ffffff`），彻底消除深色模式冷启动白屏闪动。
3. **紧凑置顶小窗 / PiP 模式（Electron Desktop 专属）**：
   - 通过受控 IPC `window.miniMode({ enabled: boolean })` 在桌面端播放器顶部控制栏（与快捷键 `Ctrl/Cmd + Shift + M`）提供 **`小窗置顶`** 切换：
     - 进入小窗模式：保存当前常规窗口几何，放宽最小尺寸至 `360×240`，缩放窗口至精巧 `420×276` 并开启 `alwaysOnTop(true, floating)`；前端响应进入「纯舞台紧凑态」（隐藏顶栏导航与详情下文，仅呈现无边框感 16:9 画面/频谱 + 悬停精简播控 + 右上 `还原窗口` 按钮），切换全程 **0ms 音视频断流**。
     - 点击 `还原窗口` 或再按快捷键：瞬时恢复 `alwaysOnTop(false)` 与原始窗口几何及完整页面布局，**0ms 断流**。
   - 非 Electron 环境（Web / Android）自动隐藏该桌面专属入口。
4. **全列表键鼠悬停与键盘导航精雕**：
   - 统一全站列表（`VideoTile`、`CommentItem`、`WatchQueuePanel`、云端/本地收藏夹列表、`Search` UP 卡片、`Following` UP 筛选条）的 `:focus-visible` 焦点环（`2px solid var(--focus)`）与细腻单色悬停高亮。
   - 支持全列表键盘顺畅 `Tab` 遍历与核心列表（队列、命令面板、搜索建议、歌词行）`↑`/`↓` + `Enter` 无鼠标操作，0 焦点陷阱。

#### 验收标准（AC）
- [ ] **AC-DSK-1**：Electron 桌面端按下系统物理媒体键（播放/暂停/下一首/上一首）精准单次生效（无双触发）；系统媒体中心/MPRIS 正确展示当前歌曲标题、UP 主、封面与进度；应用退出后全局快捷键 100% 释放。
- [ ] **AC-DSK-2**：调整窗口尺寸/位置/最大化后重启 Electron，窗口精确恢复至原位置与状态；模拟离屏坐标配置文件时自动回落可见屏幕；深色冷启 0 白屏闪动。
- [ ] **AC-DSK-3**：桌面端一键切换「小窗置顶」与「还原窗口」往返 **0ms 音频断流**，小窗置顶可稳定悬浮于其他应用上方，播控与关闭完整可用。

---

### 2.3 平板分栏与唱练工作室人因（Pad Split-View & Studio Ergonomics）— P0

直接闭环 UXO 基线审计报告中的高影响摩擦项（`P1-1 Part 2`、`P1-4`、`P2-3`、`P2-4`）：

#### 交互与视觉规格
1. **统一「练唱工作室」多标签抽屉（1–2 步直达全部唱练能力）**：
   - 将原本分散在播放器底栏 4 个独立入口的唱练工具收拢为统一的 **「工作室」(`Studio`) 抽屉**（单色图标按钮，当人声分离 / EQ / A-B 循环任一能力开启时呈现清晰激活高亮点）：
     - 抽屉顶部嵌入极简细下划线三标签：**`插件`**（自动列出所有已安装 `.mbplugin`，如人声分离、均衡器、未来频谱插件，零 Core 硬编码）\| **`循环`**（A-B 区间、微调、练唱倍速与 SQLite 书签）\| **`歌词`**（交互 CC 字幕与「循环此句」）；定时关闭置于轻量底部行或工具项。
     - 同一会话内记住上次打开的子标签，1 步打开即回到刚才在调的面板；打开工作室抽屉期间**不锁死播放控制、不屏蔽 `Space / A / B / X` 快捷键**。
     - **小米 Pad 5 Pro 横屏全屏（`>= 960px`）与 Desktop 全屏分栏优化**：工作室抽屉以 `22rem` 清晰右栏分屏呈现（舞台平滑让出右侧宽度或贴边无遮挡停靠），边看画面/歌词边微调人声比例、EQ 滑杆与 A-B 节点，零反复开关面板！
2. **舞台常驻紧凑 `A-B` 循环胶囊（解决 UXO `[P2-3]`）**：
   - 只要 `loopA !== null`（仅设 A 点或已开启 A-B 循环），即在播放器舞台左上（或控制栏时间旁）常驻极简单色小胶囊：
     - 仅设 A 点：`A 01:12 – …`
     - 激活循环：`A-B 01:12–01:48 · ×3`（等宽数字 `tabular-nums`，随循环次数更新）
   - 点击胶囊主体直接展开「工作室 → `循环`」微调；右侧附微小 `×` 按钮（触控区饱满）一键清除循环。
3. **观看页互动栏与全站信息层级精雕（解决 UXO `[P1-4]` / `[P2-4]`）**：
   - **`VideoInteractBar`**：在主操作行新增一键 **`加入队列`**（`ListPlus`，点击即时反馈 `已加入播放队列`）；将低频的 `复制 BV 号` 精简为紧凑图标按钮或折叠进次级操作，确保小米 Pad 5 Pro 横屏互动栏一行清爽排布、不凌乱换行。
   - **首页分区记忆**：持久化 `HomePage` 末次选中分区（`推荐 / 热门 / 音乐 / 翻唱 / 演奏 / 现场`），下次冷启直接落在用户偏爱的音乐分区。
   - **顶栏登录状态轻指示**：在 `AppShell` 右侧设置齿轮旁展示极简单色登录态指示（已登录显示紧凑迷你头像/实心状态点，悬停/点击进入账号设置；未登录显示克制空心账号图标，点击直达 `/login`）。
   - **UP 主空间页卡片去冗余**：在 `SpacePage` 视频网格隐藏与页面主体重复的 UP 主昵称，改以清晰发布日期（如 `2026-12-06`）呈现，提升浏览扫描效率。

#### 验收标准（AC）
- [ ] **AC-PAD-1**：从播放器任一状态 1–2 步内可在统一极简抽屉自由切换 `插件（含分离/均衡器等 .mbplugin）/ 循环 / 歌词`（Core 零硬编码 DSP），打开抽屉期间 `Space / A / B / X` 快捷键与播控保持可用；小米 Pad 5 Pro 全屏下分栏舒适不挡画面中心。
- [ ] **AC-PAD-2**：设定 A 点或激活 A-B 循环后，舞台立即常驻 `A-B` 单色胶囊并实时显示区间与循环次数；点胶囊开循环面板，点 `×` 立即清循环。
- [ ] **AC-PAD-3**：观看页可直接一键「加入队列」；首页重启后记住上次分类；顶栏一目了然当前登录态；空间页卡片无重复作者名且展示发布日期。

---

### 2.4 深度性能加固与自动化多端性能审计（Zero-Jank Engineering）— P0

#### 工程改造规格
1. **`commentsStore.byVideo` 20 视频 LRU 淘汰（解决 UXO `[P2-2]`）**：
   - 在 `apps/web/src/stores/comments.ts` 维护访问顺序队列 `lruKeys: string[]`，每次读取或写入评论状态将 `videoId` 置顶；缓存视频数超过 `20` 时自动淘汰最久未访问条目（绝不淘汰当前活跃视频），彻底封顶长会话评论内存增长。
2. **`CommentSection` `KeepAlive` 休眠断开观察器（解决 UXO `[P2-2]`）**：
   - 为 `CommentSection.vue` 增补 `onDeactivated`（立即 `disconnect()` 评论无限滚动 `IntersectionObserver` 并清理挂起计时器）与 `onActivated`（恢复观察），确保 `<KeepAlive :max="14">` 内所有非活跃详情页零后台观察器开销。
3. **`WebPipeline` 暂停态前台恢复免 `restart()`（解决 UXO `[P2-5]`）**：
   - 优化 `apps/web/src/playback/WebPipeline.ts`：当 `visible` 由 `false → true` 且当前 `desired === paused` 时，**禁止触发全量 `player.seek` / `restart()` 或缓冲指示闪动**；延迟至用户点击播放时平滑续播（或按需静默刷新当前帧），彻底消除暂停切后台回来的无意义重载卡顿。
4. **全站长列表 `content-visibility: auto` 与虚拟化防护**：
   - 在所有长列表容器与条目统一应用 `content-visibility: auto` + 与实测高度精确匹配的 `contain-intrinsic-size`（超 `200` 条评论/收藏/歌词列表结合轻量窗口化或分段渲染），覆盖：
     - `HomePage` 推荐流、`FollowingPage` 关注动态流、`SearchPage` 视频与 UP 列表、`HistoryPage` 本地/云端历史、`FavoritesPage` 本地/云端/稍后再看、`CommentSection` 评论列表、`SubtitleLyricsPanel` 歌词列表。
   - 严守 `contain-intrinsic-size` 精度，滚动条拇指无剧烈抖动，且不破坏 `MediaCover` 首屏可见封面坐标采集。
5. **多端自动化性能与溢出门禁脚本（`tool/perf-audit.mjs`）**：
   - 在仓库 `tool/perf-audit.mjs` 新增独立可执行基准脚本（面向 `apps/web/dist` + 真实本地媒体夹具，自动驱动 Headless Chromium + CDP）：
     - 覆盖 **6 大全端视口**：`320×640`、`360×800`、`390×844`（Phone）、`710×1138`、`1138×710`（Pad 竖/横）、`1440×900`（Desktop），覆盖 **Light & Dark 双主题** 及 **MiniPlayer 开关双态**。
     - 输出结构化 JSON + Markdown 摘要报告，并对全部硬性阈值做断言（任一超标以非 0 退出码阻断发布）：
       1. **冷启动可交互耗时**（`app-ready`）：`<= 1500ms`
       2. **全核心页面滚动帧率**（Feed / Comments / History / Favorites / Following）：**`rAF p99 <= 20ms`**
       3. **主线程卡顿长任务**（PerformanceObserver `longtask`）：**`0` 个 `> 50ms` 长任务**
       4. **50 次连续跨页导航内存与泄漏压测**：`commentsStore.byVideo` 键数严格 `<= 20`；第 10 跳与第 50 跳 GC 后 JS 堆净增 **`<= 15%`**；`0` 残留过渡遮罩、`0` 残留卡片弹出层 DOM、`0` 泄漏观察器/媒体源
       5. **全视口零横向溢出**：`scrollWidth <= innerWidth` 严格 **`0px`** 溢出
       6. **触控热区与统一盒模型检查**：手机端主控件 `< 44px` 数为 `0`；全 DOM + Shadow Root + 伪元素非 `border-box` 数为 `0`
       7. **运行时错误**：`0` Console Error、`0` PageError / Unhandled Rejection。

#### 验收标准（AC）
- [ ] **AC-PRF-1**：`commentsStore` 连续加载 30 个不同视频评论后，`Object.keys(byVideo).length === 20` 且最老 10 个已被淘汰；切离 `VideoDetailPage` 后 `CommentSection` 的 `IntersectionObserver` 已休眠。
- [ ] **AC-PRF-2**：暂停视频后切换浏览器标签页或进出纯听/迷你模式再返回，**不触发** `WebPipeline.restart()` 或缓冲圈闪动，恢复播放瞬时衔接。
- [ ] **AC-PRF-3**：运行 `node tool/perf-audit.mjs` 全部 6 视口 × 双主题项 **100% PASS（exit code 0）**：滚动 `rAF p99 <= 20ms`、`0` 个 `> 50ms` 长任务、50 次导航堆增长 `<= 15%`、`0px` 横向溢出、`0` 盒模型违规、`0` 报错。

---

## 3. 全端硬性验收矩阵（Hard Gates Summary）

| 验收维度 | Phone (`320 / 360 / 390`) | Pad (`710×1138 / 1138×710`) | Desktop (`1440×900` Electron) |
| :--- | :--- | :--- | :--- |
| **导航与底栏** | 5 项底栏 + 迷你条无缝堆叠，`>= 12px` 滚底余量 | 5 项顶栏 + 悬浮迷你条，紧凑短高适配 | 5 项顶栏 + 居中悬浮迷你条 + 小窗置顶 |
| **触控 / 键鼠人因** | 全高频控件 `>= 44px`，下拉关抽屉 + 横滑切歌 | 全高频控件 `>= 40px`，极简插件+循环+歌词分栏 | 原生媒体键 + 记窗口位置 + 全键盘遍历 |
| **帧率与长任务** | `rAF p99 <= 20ms`，`0` Long Task `> 50ms` | `rAF p99 <= 20ms`，`0` Long Task `> 50ms` | `rAF p99 <= 20ms`，`0` Long Task `> 50ms` |
| **内存与泄漏** | 50 跳堆增 `<= 15%`，评论 LRU `<= 20` | 50 跳堆增 `<= 15%`，评论 LRU `<= 20` | 50 跳堆增 `<= 15%`，评论 LRU `<= 20` |
| **溢出与盒模型** | `0px` 溢出，`0` 非 `border-box` | `0px` 溢出，`0` 非 `border-box` | `0px` 溢出，`0` 非 `border-box` |
| **音频连续性** | 切页 / 切纯听 / 返播放 `0ms` 断流 | 切页 / 切纯听 / 分栏调参 `0ms` 断流 | 切页 / 切小窗置顶 / 媒体键 `0ms` 断流 |
| **运行时纯净度** | `0` Console / WebView / Logcat 错误 | `0` Console / WebView / Logcat 错误 | `0` Console / Electron 主进程异常 |
