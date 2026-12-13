# MiaoMusic 永久产品宪章（Permanent Product Charter）

- **生效日期**：2026-12-12（v2.0 增补第四、第五铁律，即时永久生效，高于一切单期 Sprint 规划）
- **制定依据**：用户直接指令 + 视觉基准图 `A · 纯白`（`ui-reference.png`）+ [`docs/ui-guidelines.md`](../ui-guidelines.md)
- **约束范围**：PM、Architect、UXO、Dev、QA 全员在设计、编码、评审、验收阶段均须 100% 遵守。违背以下任一铁律的方案或 PR **不得合入 `main`**。

---

## 第一铁律：插件优先架构（Plugin-First Universal Media Architecture）

> **用户原话**：「该用插件的用插件，别什么功能都堆在一起（尤其是均衡器 EQ 及其他音频/增强效果）」

MiaoMusic 的核心竞争力不是「把所有音效按钮塞进主应用」，而是**极致克制的主应用 + 通用 `.mbplugin` 插件生态**。

### 1.1 主应用（Core）与插件（`.mbplugin`）的绝对边界

| 归属层 | 允许存在的能力 | 严禁堆砌的能力 |
| :--- | :--- | :--- |
| **主应用 Core**<br>(`apps/web` + `native/core`) | 1. **B 站浏览与社区**：首页、搜索、历史、收藏夹、UP 空间、评论、以及可在设置按需开启的弹幕/CC 字幕/扩展流。<br>2. **基础播控与效率**：播放/暂停、进度、音量、倍速、画质/音质、分 P/队列、A-B 循环与书签、定时关闭、迷你播放器、静谧纯听模式（收纳于 `···`）。<br>3. **通用插件宿主**：WebAudio/WebGPU 处理图、`.mbplugin` 安装/启停/配置/播放侧栏承载与 `packages/plugin-sdk` 能力暴露。 | **禁止**在主应用内硬编码任何音频/视频 DSP 效果、均衡器（EQ）、响度/混响/变调、音频频谱/波形可视化、人声分离或画质滤镜 UI 与管线！ |
| **通用插件层**<br>(`plugins/*.mbplugin`) | 一切音视频信号处理、增强与分析能力：<br>• `plugins/separation`（`org.miaobb.separation`）：人声/伴奏分离与升降调<br>• `plugins/equalizer`（`org.miaobb.equalizer`）：10 段均衡器与声场<br>• `plugins/pitch`（`org.miaobb.pitch`）：独立升降调与智能音量均衡<br>• 未来扩展：频谱可视化、混响、视频滤镜等全部以独立 `.mbplugin` 交付。 | 插件必须自包含于 `plugins/<name>/`，遵守 `packages/plugin-contracts`、`packages/plugin-sdk` 与统一 `border-box` / 黑白灰主题变量同步规范。 |

### 1.2 架构裁决试金石（Litmus Test）
每当计划新增任何音视频处理、分析或增强能力时，先问一句：
> **「第三方开发者能否用 `.mbplugin` 实现这个能力？」**
- 若答案是 **可以** → **禁止写进 Core**，直接做成 `plugins/` 下的真实 `.mbplugin`。

---

## 第二铁律：编辑级极简美学（「A · 纯白」视觉宪章）

> **用户原话**：「UI 得努努力了，现在 UI 太丑了」

全站所有既有页面与新增页面必须全面贯彻 **`A · 纯白`（`ui-reference.png`）** 的静谧、克制、无边框编辑级极简美学，并在深色模式中呈现同等克制的纯暗镜像（Light `#ffffff` 纯白底 / Dark `#141414` 纯暗底，统一黑白灰语义令牌）。

### 2.1 八条视觉守则（Anti-Ugly Hard Checklist）
1. **禁止「框套框」与后台卡片边框**：用充沛留白与 `1px` 细线（`border-bottom: 1px solid var(--line)`）建立秩序，封面直接呼吸于纯底之上。
2. **禁止「徽章汤」**：严禁在卡片、评论、标题或迷你条堆叠多个胶囊标签（如 `LV6` / `IP属地` / `P1` / `EQ` / `BV1xxx`）；次级元数据统一以克制中点纯文本呈现。
3. **无框底线输入与轻量化控件**：搜索框与评论输入采用无外框底线样式；每个视觉区域内至多保留 **1 个** 主色填充按钮。
4. **用留白与字重代替灰色槽块**：页面标签切换采用无框文字 + 细下划线激活态，淘汰厚重灰色矩形槽。
5. **Frame-05 级纯净播放器**：默认底栏仅留 `播放/暂停 · 时间 · 细进度轴 · 音量 · ··· · 全屏`；播放器覆盖层在浅/深主题下始终保持深色半透明，严禁纯白方块压视频。
6. **羽量级迷你播放器**：极简纯色底面 + 顶部细进度线 + 轻边界 + 封面/单行标题/作者 + 简洁图标控制，不堆徽章。
7. **全站设置与插件页保持 Frame 07/08 极简行表**：左标签 + 右值/开关 + 底部分隔细线，零嵌套灰箱。
8. **Desktop / Pad / Phone 三端一等美学一致性**：窄屏列表优雅切换为左小图 + 右文字的极简细线行，零折行、零挤压、零溢出。

---

## 第三铁律：视觉与架构一票否决验收门禁

任何 Sprint 的产品验收（PM Sign-Off）与体验验收（UXO Sign-Off）强制执行以下否决项：
- [ ] **插件边界审查**：是否把本该是 `.mbplugin` 的音频/视频效果、EQ、可视化硬塞进 Core？→ **一票否决**。
- [ ] **「A · 纯白」美学审查**：是否存在框套框、徽章汤、厚灰槽、浅色纯白块盖视频、拥挤播放器底栏？→ **一票否决**。
- [ ] **真极简与自主选择审查**（第四、第五铁律）：是否存在复古 `换一换` / `加载更多` 按钮、多余悬浮图标、未给用户关闭开关、或把次级噪点功能默认强行开启？→ **一票否决（CHANGES REQUESTED）**。
- [ ] **性能与工程卫生**：保持全链路 `border-box`、0 横向溢出、60fps 流畅度与 0 控制台/Logcat 报错。

---

## 第四铁律：真极简 = 激进做减法 + 现代自然交互（Radical Subtraction + Modern Gestures）

> **用户原话**：「有些没必要显示的入口就不需要显示……首页那种点击换一换，太复古啦，下拉刷新以及无限下滑，这种应该都是很常规的事情。你知道什么叫做极简吗？你知道什么叫做页面元素不能太多、太花吗？」

1. **极简是做减法，不是「无边框的堆砌」**：
   - 把一堆按钮去掉边框平铺在白纸上，**不是极简**。每一个常驻屏幕上的元素都必须自证不可替代——能收进 `···` 的绝不常驻主屏，能通过自然手势触发的绝不摆出复古按钮。
2. **永久禁用复古手动 `换一换` 与 `加载更多` 按钮**：
   - 首页及全站信息流**严禁放置手动 `换一换` 与常驻 `加载更多` 按钮**！
   - 一律采用现代标准交互：**下拉刷新（Pull-to-Refresh）** + **真·无限下滑（Infinite Scroll，`IntersectionObserver` 提前预载）**；仅在网络异常时展示安静的行内「重试」文字按钮。
3. **播放器画面绝对纯净**：
   - 严禁在视频画面四角悬浮 `?` 快捷键图标、`纯听` 胶囊按钮、或默认压在视频上方的弹幕输入框！视频画面只属于影像本身，一切次级功能优雅收纳进 `[ ··· ]` 抽屉或设置页。

---

## 第五铁律：用户自主选择权与默认关闭原则（User Choice & Default-OFF）

> **用户原话**：「有些功能在设置页希望能提供开关。不要让用户没有选择……而且甚至我觉得很多功能它直接默认关闭，不需要开启就行了。」

1. **把选择权 100% 交还用户**：
   - 除应用运行必需的核心骨架（基础播放、首页推荐、搜索输入、历史、收藏、设置与插件管理）外，**一切可选模块、辅助栏、增强标签与扩展页面入口**，都必须在 `Settings` 设置页提供清晰直观的开关，并持久化于 SQLite `AppSettings.extra`。
2. **次级与噪点功能一律默认关闭（Default-OFF = `false`）**：
   - 首页分区栏、搜索热搜/历史、弹幕、CC 字幕与歌词、自动连播、续播横幅、评论等级与 IP 属地标签，以及未来迭代新增的可选扩展入口（如「关注动态」导航项、「稍后再看」标签等），**开箱默认全部为关闭（`false`）**！
   - **真关闭（Zero DOM & Zero Network）**：当某项开关关闭时，不仅隐藏 UI，更必须做到**零多余 DOM 渲染、零按钮占位、零无谓网络请求**——让默认态的 MiaoMusic 轻盈如白纸、快如闪电，同时让需要这些功能的高级用户一键即开！

---

## Law 6: Neutral General-Purpose Bilibili Client Identity (v2.1 — Direct User Mandate)

> **User Feedback (2026-12-13 11:20)**: The original vocal-separation module was only a small demo plugin — **MiaoMusic's core mission is to be a complete, rock-solid, minimalist cross-platform Bilibili client + general-purpose daily tools**, NOT a karaoke / singing-practice workstation!

### Mandatory Permanent Rules (ALL Roles Enforce With Veto Power)
1. **ZERO Karaoke / Singing-Practice Identity in Core**:
   - Core UI, Settings, Shortcuts, Command Palette, and Core Rust/Web APIs MUST use neutral, general-purpose Bilibili terminology (`扩展与工具`, `播放倍速`, `片段书签`, `播放与队列`) — **NEVER** `唱练`, `练唱`, `K歌`, or `KTV`!
   - Existing audio DSP plugins (`separation`, `pitch`, `equalizer`, `dynamics`, `reverb`) remain strictly optional plugins under `plugins/` with zero special prominence in Core; **DO NOT** build further karaoke/singing-practice features or audio DSP plugins unless explicitly requested by the user!
2. **Roadmap Priority = Complete Bilibili Ecosystem + High-Frequency Daily Utilities**:
   - Prioritize real everyday Bilibili capabilities across Desktop, Pad, and Phone: Long-press `2×` fast-forward, official `videoshot` scrub thumbnails, Video Tags click-to-search, full Comments (official emotes, UP-liked/pinned, `@reply` in sub-replies), full UP Space (collections, dynamic feed, stats), Following image/repost dynamics, Messages inbox, Danmaku appearance/filter settings, Content/UP blocklist, All-category rankings, Bilibili Live rooms, and offline cache/export.
