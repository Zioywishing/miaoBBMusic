# MiaoBili Sprint 15 UI/UX 工艺与视觉规格说明书

> **状态**：Design System v3.0 正式工艺交付规格（Engineering Ready）  
> **适用分支**：`sprint/15-pgc-gestures-cloudfav`  
> **上游 PRD**：`docs/product/sprint-15-prd.md`  
> **工艺母规范**：`docs/design/ui-craft-skill.md` & `docs/design/design-system-v3.md`（已通过 `95/100` 深浅双色视觉验收）  
> **技术红线**：`docs/ui-guidelines.md`（`box-sizing` 唯一源、`0` 滚动层 `backdrop-filter`、保留 `mediaTransition.ts` 封面飞回动画）

---

## 0. 全局视觉基准与三端视口矩阵

Sprint 15 所有新增与改造界面必须严格继承 Design System v3.0 的 **4 级色调高程阶梯（Tonal Elevation）** 与 **95% 克制单色 + ≤5% 低饱和语义色** 铁律：

| 阶梯 | Dark Obsidian（深色） | Light Porcelain（浅色） | 本迭代主要承载体 |
|---|---|---|---|
| **Canvas** (`--bg-canvas`) | `#0E0F12` | `#F6F7F9` | 页面画布、视频页与收藏页底色 |
| **Surface-1** (`--surface-1`) | `#16171C` (`border: 1px solid rgba(255,255,255,0.07)`) | `#FFFFFF` (`border: 1px solid rgba(15,23,42,0.07)` + `--shadow-sm`) | 收藏夹左栏/右栏头部、PGC 试看提示条与错误卡片、设置页「播放体验」卡片、Watch 右侧选集面板 |
| **Surface-2** (`--surface-2`) | `#1F2128` | `#ECEEF2` | 弹窗内文本/多行输入框（`10px` 圆角）、已追番/已追剧柔和胶囊、选集行尾 `会员`/`预告` 低饱和标签、活跃选集行 |
| **Surface-3** (`--surface-3`) | `#272932` (`border-strong` + `--shadow-md`/`lg`) | `#FFFFFF` (`border-strong` + `--shadow-md`/`lg`) | 新建/编辑/删除收藏夹 `UiDialog`、`···` `UiPopover` 菜单 |
| **Cinema HUD**（影院浮层专用） | `rgba(22, 23, 28, 0.88)`（深浅双色统一暗色浮层，适配视频画面） | 同左（视频舞台恒为暗底） | 横滑 `seek` / 音量 / 亮度手势 HUD 胶囊、`videoshot` 预览框 |

**强制验收五档视口（深浅双色全覆盖）**：
- **Desktop**：`1440×900`
- **Pad 横屏 / 竖屏**：`1138×710`（Xiaomi Pad 5 Pro 基准）、`710×1138`
- **Phone 窄屏 / 常规屏**：`320×640`（零溢流红线）、`390×844`

---

## 一、Pillar 1 — PGC 剧集 UI 零冗余融入规格

> **核心设计原则**：零新增顶栏入口、零新增设置开关、零默认 UGC 画面新增像素。PGC 番剧/纪录片/电影/综艺与普通 UGC 视频共享同一套 `/video/:videoId` 空间骨架，仅在数据存在 `detail.pgc` 时平滑切换语义文案与状态提示。

### 1.1 `VideoDetailView.vue` — PGC 标题、试看轻提示与诚实错误态

#### A. 标题排版与 `0` 重复标题铁律
- **移动端顶栏（`AppShell.vue`）**：保持简洁单字/双字上下文 `视频`（绝不把长番剧名塞进顶栏导致与 `h1.video-title` 重复）。
- **页面主标题（`h1.video-title`）**：
  - 多集 PGC：`《{seasonTitle}》{episodeDisplayTitle}`（例如 `《人生一串》第 1 话 无肉不欢`）；若 `episodeDisplayTitle` 已包含 `seasonTitle` 前缀则自动去重，禁止出现 `《人生一串》《人生一串》第 1 话`。
  - 单集电影 / 特别篇（正片仅 1 集且副标题为空或与剧名相同）：仅展示 `{seasonTitle}`，不拼接无意义的 `第 1 话`。
  - 排版参数沿用 v3.0 基准：`font-size: var(--text-title)`（Desktop/Pad `20px` / Phone `17px`），`font-weight: 600`，`line-height: 1.38`，`letter-spacing: -0.015em`，`color: var(--ink)`。
- **元数据副行（`VideoInteractBar.vue` `.meta-strip`）**：
  - 展示播放数 · 上线日期 / 更新状态 · 弹幕数（`tabular-nums`，`13px`，`color: var(--muted)`），单行自然换行，零彩色徽章堆砌。

#### B. 大会员试看轻提示条（`.pgc-trial-banner`）
- **触发条件**：仅当非大会员播放且服务端明确返回试看流（`detail.pgc?.isPreview === true`）时出现；完整免费正片或大会员播放时 **0 DOM**。
- **落位**：直接复用 `.resume-banner` 下方/同级的紧凑行内卡位（位于 `VideoInteractBar` 下方、简介卡片上方），绝不做成刺眼的金色/粉色促销横幅，绝不遮挡视频画面。
- **精确视觉规格**：
  ```css
  .pgc-trial-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    margin-top: 0.65rem;
    padding: 0.55rem 0.9rem;
    border-radius: var(--radius-md, 12px);
    background: var(--surface-1);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-sm);
    font-size: var(--text-meta, 0.8125rem);
    line-height: 1.45;
    color: var(--ink-secondary);
  }

  .pgc-trial-info {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
  }

  .pgc-trial-info svg {
    width: 0.95rem;
    height: 0.95rem;
    color: var(--muted);
    flex-shrink: 0;
  }
  ```
- **文案规范**：`大会员专享，当前试看前段`（若接口提供试看时长可选附 `· 试看前 6 分钟`，使用 `tabular-nums`）。禁止出现诱导充值按钮或亮橙/亮粉渐变。

#### C. 版权 / 地区受限 / 仅大会员无试看 / B 站课堂诚实错误态
- **适用场景**：
  1. 地区版权受限（`-10403` / `PLAYBACK_PGC_GEO_BLOCKED`）
  2. 大会员专享且无试看流（`PLAYBACK_PGC_VIP_ONLY`）
  3. B 站付费课堂（`/cheese/play/`，`PLAYBACK_CHEESE_UNSUPPORTED`）
  4. 剧集信息加载失败 / 网络错误
- **承载规则**：
  - **详情级阻断**（如 `/cheese/play/` 或 `season` 接口本身失败）：在 `.detail-page` 主体区展示居中 `Surface-1` 卡片（`max-width: 28rem; margin: 2.5rem auto; padding: 2rem 1.5rem; border-radius: var(--radius-lg, 16px); border: 1px solid var(--border-subtle); box-shadow: var(--shadow-sm);`）。
  - **流级阻断**（剧集详情与选集已就绪，但当前单集因地区/大会员无可用流）：在播放器舞台 `.playback-error` 暗色覆层（`background: rgba(14, 15, 18, 0.84)`）内清晰展示原因，**右侧选集列表与评论区保持可浏览可切换**（用户可直接切到其他免费集，绝不整页锁死或无限转圈）。
- **视觉元素**：
  - 图标：`2rem` 低饱和 `--muted` 线条图标（版权/地区用 `GlobeLock` 或 `ShieldAlert`，大会员受限用 `Lock`，课堂用 `BookOpen`）。
  - 主文案（`15px` `font-weight: 600` `--ink`）：
    - 课堂：`B 站课堂内容暂不支持站内播放`
    - 地区版权：`当前地区暂无播放版权`
    - 无试看大会员集：`该剧集为大会员专享，暂无法播放`
  - 副说明（`13px` `line-height: 1.55` `--muted`）：1 句诚实说明（如「可切换其他免费分集，或在官方客户端查看」），绝不暴露原始 `-10403`、`PLAYBACK_PGC_UNSUPPORTED` 或 Rust 错误堆栈。
  - 操作按钮：仅在可恢复场景（网络波动）展示柔和次级胶囊 `重试`；不可恢复的版权/课堂态仅给 `返回上一页` 柔和胶囊（`border-radius: 999px`），严禁无效重试死循环。

#### D. 共享元素封面飞回动画保护（`mediaTransition.ts`）
- **零破坏硬约束**：
  - `.media-entry` 必须保持原有 `:data-media-key="presentation?.videoId"` 与 `data-media-kind="detail"` 结构；无论从 `BV` 自动重定向还是 `ep<id>`/`ss<id>` 进入，封面占位与 `<MediaCover>` 尺寸比例（`16/9`）、`border-radius: var(--radius-md, 12px)`（移动端 `0`）与 `stageHostRef` 挂载层级保持原样。
  - 禁止在 `.media-entry` 外层新增 `transform` 或 `filter` 包装层，防止破坏 `getBoundingClientRect()` 飞回坐标采样。

---

### 1.2 `VideoInteractBar.vue` — 出品方/番剧栏位复用与 `追番 / 追剧` 柔和胶囊

- **零新增像素复用**：保持桌面/平板单行 `.creator-action-strip`（左侧身份 + 追番胶囊，右侧 `赞 / 币 / 藏 / ···` 柔和胶囊），手机端自然折为两行，与已通过 `95/100` 验收的 UGC Watch 页布局完全一致。
- **左侧身份位（`.up-card` → PGC 模式）**：
  - 头像槽位（`36px × 36px`）：展示剧集出品方头像或剧集封面缩略图，保留 `1px solid var(--border-inner)` 细描边；若无 UP 主 `mid`，`.up-identity` 为 `disabled` 非跳转态（`cursor: default`，取消 hover 下划线）。
  - 名称与副标：
    - 主名称（`14px` `font-weight: 600` `--ink`）：优先展示出品方/剧集名（例如 `哔哩哔哩番剧` 或 `《人生一串》`），`max-width: 14rem` 单行省略。
    - 副信息（仅当有类型/完结状态且空间充裕，可选 `12px --muted`）：如 `纪录片 · 全 6 集`（`tabular-nums`）。
- **`追番 / 已追番` & `追剧 / 已追剧` 柔和胶囊（复用 `.follow-btn`）**：
  - 文案映射：
    - `seasonType === 1 || seasonType === 4`（番剧 / 国创）：未追 `追番` / 已追 `已追番`
    - 其余（纪录片 `3` / 电影 `2` / 电视剧 `5` / 综艺 `7`）：未追 `追剧` / 已追 `已追剧`
  - 图标与胶囊样式（**严格对齐 UGC `关注 / 已关注`，严禁亮粉/亮白 4px 砖块**）：
    - **未追态（`.follow-btn.primary`）**：柔和主胶囊 `background: var(--cta-bg)`（深色 `#EDEEF0` / 浅色 `#181A1F`），`color: var(--cta-ink)`，`border-radius: 999px`，`min-height: 2.125rem`（移动端 `2.5rem`），`padding: 0 0.95rem`，前置 `15px` `Heart` 或 `BookmarkPlus` 图标。
    - **已追态（`.follow-btn.is-following`）**：克制单色 `Surface-2` 胶囊 `background: var(--surface-2)`，`border: 1px solid var(--border-subtle)`，`color: var(--ink-secondary)`，`border-radius: 999px`，前置 `15px` `Check` 图标。
    - **加载态**：请求 `/pgc/web/follow/add|del` 时按钮进入 `:loading` 防重放，失败回滚并在下方 `.interact-feedback` 展示轻提示；未登录点击时显示「登录后即可追番/追剧」+ 行内 `去登录` 链接（复用现有 `feedbackNeedsLogin` 机制）。
- **右侧三连与更多**：复用现有 `Surface-2` 胶囊（`赞 / 币 / 藏 / ···`），活跃态严格遵守 Design System v3.0 抛光标准：**仅图标染 `var(--accent)` + 背景 `var(--accent-soft)` + 无边框 + 清晰 `var(--ink)` 数字**。

---

### 1.3 `WatchQueuePanel.vue` & `PlayerQueuePanel.vue` — 正片/预告分组与低饱和行尾标示

#### A. 面板标签与分组选择
- **Tab 文案**：当 `detail.pgc` 存在时，Tab 标题显示 `选集` + `tabular-nums` 总集数（复用现有 `season` Tab 槽位，不新增 Tab）。
- **正片 / 预告 / 花絮分组（`season.sections`）**：
  - 仅 1 个分区（如仅 `正片`）时：**0 分组选择器 DOM**，直接展示简洁剧集列表。
  - 存在 `>= 2` 个分区（如 `正片` + `预告` / `花絮`）时：
    - 复用现有 `.season-toolbar` 中的 `UiSelect` 柔和胶囊选择器（`正片（12）` / `预告（3）`），保持 `Surface-2` 胶囊触发器 + `Surface-3` `12px` 圆角下拉菜单；
    - 始终默认定位到当前播放集所在分区（常规默认 `正片`）；分区内 `>= 15` 集时自动启用合法全量筛选胶囊 `.list-filter-row`（`Surface-2` `999px` 圆角输入框，零裸下划线）。

#### B. 分集行排版与低饱和 `会员` / `预告` 行尾文本标示
- **严禁刺眼彩色角标**：绝对禁止使用 B 站官方那种荧光粉 `#FB7299` 实心块、亮橙 `#FF9212` 实心块或金色渐变 VIP 角标！
- **行布局（`.season-row`）**：
  - 结构：`[01 序号 (tabular-nums)]` `[剧集标题 (minmax(0, 1fr), 单行省略)]` `[低饱和 badge (可选)]` `[时长 (tabular-nums, 可选)]`
  - 高度：Desktop `42px`（`2.625rem`），Mobile `48px`（`3rem`），`border-radius: var(--radius-sm, 10px)`，`padding: 0 0.65rem`，`gap: 0.5rem`。
  - 活跃播放行（`.season-row.active`）：`background: var(--surface-2)`，`border: 1px solid var(--border-subtle)`，`color: var(--ink)`，`font-weight: 600`（在暗色全屏 `PlayerQueuePanel` 侧栏中使用 `background: rgba(255, 255, 255, 0.10); border-color: rgba(255, 255, 255, 0.12);`）。
- **行尾低饱和标示（`.episode-badge`）精确 CSS**：
  ```css
  /* WatchQueuePanel.vue（跟随深浅双色 Surface 阶梯） */
  .episode-badge {
    display: inline-flex;
    align-items: center;
    flex-shrink: 0;
    padding: 0.08rem 0.4rem;
    border-radius: var(--radius-xs, 6px);
    background: var(--surface-2);
    border: 1px solid var(--border-subtle);
    color: var(--muted);
    font-size: 0.6875rem; /* 11px 紧凑微标 */
    font-weight: 500;
    line-height: 1.35;
    white-space: nowrap;
  }

  .season-row.active .episode-badge {
    background: var(--surface-1);
    color: var(--ink-secondary);
  }

  /* PlayerQueuePanel.vue（恒暗播放器侧栏专用覆写） */
  .player-queue-panel .episode-badge {
    background: rgba(255, 255, 255, 0.07);
    border-color: rgba(255, 255, 255, 0.10);
    color: rgba(242, 243, 245, 0.66);
  }
  ```
- **文案收敛**：仅透传简短官方标签（`会员`、`预告`、`限免`、`付费`），长度超过 4 字时截取或省略，绝不挤压标题可读宽度（标题 `min-width: 0; flex: 1 1 auto;`）。

---

## 二、Pillar 2 — 移动端 / 平板影院手势浮层与亮度遮罩规格

> **核心设计原则**：手势交互必须「零存在感于常态、即刻响应于指尖、零布局抖动于拖动、100% 不遮挡不冲突于边缘」。所有动画与位置更新严格走 GPU 合成属性（`transform` / `opacity`），**严禁在任何滚动容器使用 `backdrop-filter`**。

### 2.1 播放器舞台严格 `z-index` 分层表（`PlayerView.vue`）

核验当前 `PlayerView.vue`、`DanmakuOverlay.vue`、`SubtitleOverlay.vue` 真实层级后，锁定以下**零冲突层叠栈**：

| `z-index` | DOM 归属 | 元素 | 职责与亮度关系 |
|---:|---|---|---|
| `0` | `.stage-surface` | `<WebVideoSurface>` | 视频画面与封面 |
| `1` | `.stage-surface` | `<DanmakuOverlay>` / `<AudioFocusStage>` | 弹幕画布 / 纯听舞台 |
| `2` | `.stage-surface` | `<SubtitleOverlay>` → **`.stage-brightness-dimmer`**（DOM 在后） | 亮度遮罩覆盖视频、弹幕与字幕（夜间 `15%` 亮度不刺眼），`pointer-events: none` |
| `3` | `.player-stage-column` | `.center-play`（从原 `2` 升至 `3`）、`.overlay-top` | 居中播放按钮与顶部栏，**严格位于亮度遮罩之上，15% 亮度下 100% 清晰可读** |
| `4` | `.player-stage-column` | `.hud-toast`、`.playback-wait`、`.playback-error` | 状态轻提示、缓冲与错误层，**100% 可读** |
| `5` | `.player-stage-column` | `.fast-forward-pill`（`2.0×`）、**`.gesture-hud`**（新增） | 手势 HUD 胶囊（与 `2.0×` 互斥，绝不同时出现），**100% 可读** |
| `6` | `.player-stage-column` | `.overlay-controls`（含 `.timeline-scrub-preview`） | 底部时间轴与播放控制栏，**100% 可读** |
| `7` | `.player-stage-column` | `.sidebar`（桌面/平板侧栏） | 设置/选集/弹幕侧栏 |
| `1199 / 1200` | `.player-page` | `.sidebar-dismiss.is-sheet-backdrop` / 移动端底部抽屉 | 移动端浮层抽屉 |

#### 亮度遮罩 `.stage-brightness-dimmer` 精确规格
- **条件渲染**：仅当 `stageBrightness < 0.999 && !audioFocusMode` 时渲染（默认 `100%` 亮度时 **0 DOM / 0 额外 GPU 合成层**）。
- **透明度公式**：`opacity = Math.max(0, Math.min(0.78, (1 - brightness) * 0.78))`（当亮度为最低 `15%` 即 `0.15` 时，最大遮罩透明度为 `0.663`，画面温柔压暗绝不全黑失控，上方控制栏与手势 HUD 依然 `100%` 清晰）。
- **精确 CSS**：
  ```css
  .stage-brightness-dimmer {
    position: absolute;
    inset: 0;
    z-index: 2;
    background: #000000;
    pointer-events: none;
    will-change: opacity;
  }
  ```

---

### 2.2 影院手势 HUD 胶囊（`.gesture-hud`）精确规格

#### A. 通用视觉容器与安全锚点（防撞顶部栏 + 防撞 320px 紧凑底栏）
- **视觉材质**（深浅双色统一暗色胶囊，适配任意明暗视频帧）：
  - 背景：`rgba(22, 23, 28, 0.88)`（纯半透暗色，**不使用 `backdrop-filter`**，确保 Android WebView 60fps 零掉帧）
  - 边框：`1px solid rgba(255, 255, 255, 0.12)`
  - 圆角：`var(--radius-md, 12px)`
  - 阴影：`0 12px 32px rgba(0, 0, 0, 0.48), 0 2px 6px rgba(0, 0, 0, 0.32)`
  - 文本颜色：`#F2F3F5`（主信息）/ `rgba(242, 243, 245, 0.68)`（副信息），全量强制 `font-variant-numeric: tabular-nums`
  - 交互穿透：`pointer-events: none; user-select: none;`
  - 显隐过渡：入场无延迟即时呈现（手指锁定方向即刻反馈），松手后保留 `180ms`（音量/亮度可保留 `240ms`）平滑淡出（`opacity 0.16s var(--motion-easing)`，`prefers-reduced-motion` 下 `0s`）。

- **安全位置计算（严格避开 `.overlay-top`、`52px` 标题栏、`.overlay-controls` 及 Squad 1 的 `320px` `63px` 紧凑底栏）**：
  - **常规/全屏舞台（容器高度 `>= 260px`：Desktop、Pad 横竖屏、Phone 全屏）**：
    - 水平居中：`left: 50%`（若桌面右侧栏 `.has-sidebar` 打开，则按 `.hud-toast` 同源居中公式 `left: calc((100% - min(22rem, 88%)) / 2)`）。
    - 垂直居中偏上：`top: clamp(3.5rem, 30%, 40%)`，`transform: translate(-50%, -50%)`（距离顶栏下沿至少 `16px`，距离底栏 `.overlay-controls` 上沿至少 `48px`）。
  - **紧凑嵌入式手机舞台（`320×180` / `390×219`，借助 `PlayerView.vue` 已有的 `container: player / size;`）**：
    - `@container player (max-height: 259px)`：
      - 垂直锚定：`top: 40%; transform: translate(-50%, -50%);`（确保位于 `63px` 紧凑 `.overlay-controls` 上方且不贴顶边）；
      - 有 `videoshot` 时缩略图自动缩放至 `112px × 63px`（`6px` 圆角），总高 `~98px`，净余 `82px` 安全空间；
    - `@container player (max-height: 195px)`（极小 `320×180` 手机横滑且控制栏可见时）：
      - 自动降级隐藏缩略图帧，展示极简纯时间胶囊（高 `44px`，居中 `top: 38%`），保证 **0px 重叠、0px 裁切**！

#### B. 状态 1：横滑进度 `seek` 胶囊（有 `videoshot` 态 + 纯时间降级态）

**形态 1A — 有 `videoshot` 雪碧图预览态（`.gesture-hud.is-seek.has-thumb`）**：
- 整体内边距：`6px`（与外圆角 `12px` 严格同心：`12px - 4px ≈ 8px` 缩略图圆角！）
- 上部预览框（`.gesture-seek-thumb`）：
  - 桌面 / Pad / 全屏：**`160px × 90px`**，`border-radius: 8px`，`overflow: hidden`，`background: #0B0C0F`，`box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.08)`；
  - 复用 `resolveVideoshotTile` 的 `<img>` sprite 裁切位移（`transform: translate3d(...)`，严禁 `background-position` 引起重绘）。
- 下部时间行（`.gesture-seek-meta`）：
  - 布局：`display: flex; align-items: baseline; justify-content: space-between; gap: 0.75rem; padding: 0.45rem 0.4rem 0.2rem;`
  - 左侧目标时间：`03:42 / 12:15`（目标时间 `13px font-weight: 600 #F2F3F5`，斜杠与总时长 `12px rgba(242, 243, 245, 0.62)`）
  - 右侧有符号增量：`+00:18` 或 `-00:12`（`12px font-weight: 600 rgba(242, 243, 245, 0.88)`，`tabular-nums`；值为 `0` 时显示 `±00:00` 或隐藏增量保持画面干净）。

**形态 1B — 无 `videoshot` 纯时间降级态（`.gesture-hud.is-seek`）**：
- 整体尺寸：紧凑单胶囊 `min-width: 10.5rem; padding: 0.6rem 1rem; border-radius: 12px;`
- 排版（两行居中，零冗余图标堆砌）：
  - 第一行（差值，可选带极细方向箭头 `FastForward`/`Rewind` `14px`）：`+00:18` / `-00:12`（`15px font-weight: 650 #F2F3F5`）
  - 第二行（目标/总时长）：`03:42 / 12:15`（`12px font-weight: 500 rgba(242, 243, 245, 0.68)`）
- 可选底部 `3px` 细进度预览条（宽 `100%`，圆角 `999px`，轨道 `rgba(255,255,255,0.16)`，填充 `#EDEEF0`），无 `videoshot` 时依然提供明确的空间位置感。

#### C. 状态 2 & 3：音量 / 亮度调节胶囊（`.gesture-hud.is-meter`）
- **尺寸与布局**：单行横向紧凑胶囊，`min-width: 11.25rem`（`180px`），`height: 2.75rem`（`44px`），`padding: 0 0.9rem`，`display: inline-flex; align-items: center; gap: 0.65rem; border-radius: 12px;`
- **图标（`16px × 16px`，`color: #F2F3F5`，`flex-shrink: 0`）**：
  - 音量：`value === 0` 显示 `VolumeX`，否则显示 `Volume2`
  - 亮度：显示 `Sun`
- **进度细轨道（`.gesture-meter-track`）**：
  - `flex: 1 1 auto; min-width: 5.5rem; height: 4px; border-radius: 999px; background: rgba(255, 255, 255, 0.18); overflow: hidden;`
  - 填充条（`.gesture-meter-fill`）：`width: 100%; height: 100%; border-radius: 999px; background: #EDEEF0; transform-origin: left center; transform: scaleX(var(--meter-ratio, 0));`（**采用 `scaleX` GPU 合成更新，拖动时零 Layout / Reflow！**）
- **数值读数（`.gesture-meter-value`）**：
  - `min-width: 2.4rem; text-align: right; font-size: 0.78rem; font-weight: 600; color: #F2F3F5; font-variant-numeric: tabular-nums;`
  - 音量显示 `0%`–`100%`，亮度显示 `15%`–`100%`。

#### D. 拖动期间与控制栏/其他手势协同规则
- 进入 `seek / volume / brightness` 手势时，**不自动弹出**底部 `.overlay-controls`（保持沉浸无干扰）；若控制栏原本已展开，手势 HUD 位于其上方安全区零重叠。
- 从屏幕左右边缘 `<= 28px` 发起的滑动直接放行给 Android 系统边缘返回，**绝不显示 `.gesture-hud`**。
- 长按 `350ms` 触发 `2.0×` 快进后，`.fast-forward-pill` 独占显示，不再响应滑动手势；反之已锁定滑动手势后立即取消长按定时器。

---

### 2.3 设置页「播放体验」新增开关规格（`SettingsPageView.vue`）

- **归属分组**：严格放入 `SettingsPageView.vue` 现有的 **「3. 播放体验」** `Surface-1` 分组卡片（`.settings-group > .settings-card`），位于 `后台迷你播放条` / `断点续播` 同组开关行序列中，绝不单独建新卡片。
- **结构与文案**（100% 复用既有 `.setting-row.is-toggle` 与 `UiSwitch`）：
  ```html
  <label class="setting-row is-toggle">
    <span class="setting-label">
      <span class="setting-title">播放器触控手势</span>
      <small class="setting-hint">触屏观影时支持横滑调进度，全屏支持左滑亮度与右滑音量，不影响桌面鼠标与边缘返回</small>
    </span>
    <UiSwitch
      aria-label="播放器触控手势"
      data-testid="settings-player-gestures"
      :model-value="enablePlayerGestures"
      :disabled="isSwitchPending('enablePlayerGestures')"
      :aria-busy="isSwitchPending('enablePlayerGestures')"
      @change="value => toggleSwitch('enablePlayerGestures', value)"
    />
  </label>
  ```
- **分隔与对齐**：自动继承 `.setting-row + .setting-row` `16px` 左侧内缩 `1px solid var(--border-subtle)` 细线；320px 手机下副文案自然 2–3 行折行，右侧 `UiSwitch` 保持垂直居中且 `flex-shrink: 0`。

---

## 三、Pillar 3 — B 站云端收藏夹 CRUD 减法设计规格

> **核心设计原则**：高密信息做减法，与本地收藏页 `FavoritesPageView.vue` 统一交互心智（主操作柔和胶囊 + 次级操作折叠进单个 `···` `UiPopover`），严禁按钮堆砌、严禁裸下划线输入框、严格区分「自建 / 默认 / 订阅只读」三态权限。

### 3.1 左栏（`.folder-rail`）分组与新建入口

#### A. 顶部栏（`.rail-header`）
- 布局：`display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; padding: 0 0.25rem 0.25rem;`
- 左侧分组标题：`.rail-title` 显示 `我的收藏夹 ({{ createdFolders.length }})`（`12px` `font-weight: 500` `color: var(--muted)` `tabular-nums`）。
- 右侧双图标操作组（`.rail-header-actions`，`display: inline-flex; align-items: center; gap: 0.25rem;`）：
  1. **新建按钮**（仅已登录时渲染）：`<UiIconButton class="rail-action-btn" aria-label="新建 B 站收藏夹" data-testid="cloud-fav-create-btn"><Plus /></UiIconButton>`
  2. **刷新按钮**：`<UiIconButton class="rail-action-btn" aria-label="刷新云端收藏夹列表"><RefreshCw /></UiIconButton>`
  - 视觉尺寸：桌面 `32px × 32px`（`2rem`），移动端 `40px × 40px`（`2.5rem`），`border-radius: 999px`，默认透明，hover 浮现 `var(--surface-2)`。

#### B. 订阅收藏夹极简分组（零订阅时 `0 DOM`）
- **存在条件**：`v-if="model.collectedFolders.length > 0"`（当用户无订阅收藏夹时，**禁止渲染空标题或占位分隔线**）。
- **分组小标题（`.rail-sub-header`）**：
  ```css
  .rail-sub-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-top: 0.5rem;
    padding: 0.75rem 0.25rem 0.25rem;
    border-top: 1px solid var(--border-subtle);
    font-size: var(--text-micro, 0.75rem);
    font-weight: 500;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  ```
  文案：`订阅的收藏夹 ({{ model.collectedFolders.length }})`。

#### C. 收藏夹列表条目（`.folder-item`）
- 保持 `Surface-1` 左栏内 `10px` 圆角条目，选中态 `.folder-item.active` 为 `Surface-2` + `1px solid var(--border-subtle)` + `--ink` 粗体。
- **元数据排版（`.folder-sub`）**：
  - 视频数：`{{ folder.mediaCount }} 个视频`（`12px`，`color: var(--muted)`，`font-variant-numeric: tabular-nums`）。
  - 私密锁图标：仅当 `folder.isPrivate` 为真时紧随计数展示 `12px × 12px` `<Lock />`（`color: var(--muted)`，`flex-shrink: 0`），绝不使用彩色“私密”贴纸。
  - 订阅项可维持克制单行计数（无需在左栏每行重复写「订阅」二字，分组标题已清晰归类）。

---

### 3.2 右栏头部（`.detail-header`）减法收敛

#### A. 标题与元信息区（`.detail-title-block`）
- 标题行（`.detail-title-row`）：`<h2>{{ selectedFolder.title }}</h2>`（`16px` `font-weight: 600` `--ink`）+ 可选 `<Lock />`（`14px`，`--muted`，仅 `isPrivate`）。
- 副信息行（`.detail-subtitle`）：`共 {{ selectedFolder.mediaCount }} 个视频`（`tabular-nums`）；若 `selectedFolder.ownership === 'collected'`，行尾缀克制文本 ` · 订阅`（`--muted`，零彩色标签）。
- 简介行（`.detail-intro`，仅当 `selectedFolder.intro?.trim()` 非空时渲染）：
  - `font-size: var(--text-meta, 0.8125rem); line-height: 1.5; color: var(--ink-secondary);`
  - `-webkit-line-clamp: 2; display: -webkit-box; -webkit-box-orient: vertical; overflow: hidden;`（最多 2 行，绝不撑爆头部）。

#### B. 操作区减法（严格对齐 `FavoritesPageView.vue`，守住 `320px` 零拥挤）
废弃当前 4 个平铺按钮（`播放全部` + `加入队列` + `导入到本地` + `刷新`），收敛为 **「2 个高频按钮 + 1 个 `···` 浮层菜单」**：

| 控件 | 视觉样式 | 显隐与状态 |
|---|---|---|
| **`播放全部`** | 柔和主胶囊 `.ui-button.primary`（`999px` 圆角，暗 `#EDEEF0` / 浅 `#181A1F`，`Play` 图标） | `disabled` 当 `validCount === 0` |
| **`加入队列`** | 轻质胶囊 `.ui-button.text-button`（hover `Surface-2`，`ListPlus` 图标） | `disabled` 当 `validCount === 0` |
| **`···` 更多菜单** | 圆形 `UiPopover`（`MoreHorizontal` 图标，`Surface-3` 浮层，`12px` 圆角，`1px solid var(--border-strong)`，`--shadow-md`，`min-width: 10.5rem`） | 始终可见，菜单项按权限动态显隐 |

**`···` `UiPopover` 菜单项清单（严格权限门控）**：
1. `导入到本地`（`Download` 图标）—— 自建 / 订阅均可见（无视频或导入中 `disabled`）
2. `刷新收藏夹`（`RefreshCw` 图标）—— 自建 / 订阅均可见（刷新中 `disabled`）
3. *分割线*（`1px solid var(--border-subtle)`，仅当 `ownership === 'created'` 时渲染）
4. `编辑收藏夹`（`Pencil` 图标）—— **仅 `ownership === 'created'` 可见**（含默认收藏夹，可改简介/私密）
5. `删除收藏夹`（`Trash2` 图标，危险语义文案 `color: var(--danger)`，hover `background: var(--danger-soft)`）—— **仅 `ownership === 'created' && !isDefault` 可见**

- **`320px` 手机适配**：`.detail-actions` 为 `display: flex; align-items: center; gap: 0.45rem; flex-wrap: nowrap;`；在 `<= 380px` 下 `播放全部` (`padding: 0 0.85rem; font-size: 0.8125rem`) + `加入队列` (`padding: 0 0.7rem; font-size: 0.8125rem`) + `···` (`36px` 圆按钮) 总宽 `~230px`，在 `320px` 手机头部一行轻松放下，**0 折行、0 挤出、0 裁切**！

---

### 3.3 新建 / 编辑 / 删除弹窗工艺（`UiDialog` / `ModalDialog` `Surface-3`）

> **强制守住 Squad 2 `SQ2-04` 红线**：复用 `<UiDialog>`（即 `ModalDialog.vue`），利用其原生 `flex-direction: column; max-height: 85dvh;` 固定头部（`header` + `X` 关闭按钮绝不随滚动移出视口）与 `.modal-body` 内部可滚容器。

#### A. 新建 / 编辑云端收藏夹弹窗
- **弹窗标题**：新建态 `新建 B 站收藏夹` / 编辑态 `编辑收藏夹`。
- **表单垂直节奏**：`.folder-crud-form { display: grid; gap: 1rem; min-width: 0; }`
- **字段 1 — 收藏夹名称**：
  - 标签行（`.field-label-row`）：`display: flex; align-items: baseline; justify-content: space-between; gap: 0.5rem;`
    - 左：`名称`（`13px font-weight: 500 color: var(--ink-secondary)`）
    - 右：`{{ titleDraft.length }} / 20`（`12px color: var(--muted) font-variant-numeric: tabular-nums`；超限或空值提交时转 `var(--danger)`）
  - 输入框：使用 Design System v3.0 标准 `.ui-field`（`Surface-2` 背景，`border: 1px solid var(--border-subtle)`，`border-radius: var(--radius-sm, 10px)`，`min-height: 2.5rem`，`padding: 0.55rem 0.85rem`，focus 切换 `border-color: var(--focus); background: var(--surface-1);`）—— **绝对禁止裸下划线输入框！**
  - **默认收藏夹只读态（`isDefault === true` 编辑时）**：
    - 输入框设 `readonly` / `disabled`（视觉上 `opacity: 0.65; cursor: not-allowed; background: var(--surface-2);`），紧跟一行 `12px --muted` 轻提示：`默认收藏夹名称不可修改`。
- **字段 2 — 简介（选填）**：
  - 标签行：左 `简介（选填）` / 右 `{{ introDraft.length }} / 200`（`tabular-nums`）。
  - 多行输入框（`.crud-textarea`）：继承 `.ui-field` 工艺（`Surface-2`，`10px` 圆角，`min-height: 4.75rem`，`max-height: 8rem`，`line-height: 1.55`，`resize: vertical`），placeholder `为这个收藏夹写一段简介…`。
- **字段 3 — 隐私开关卡片行（`.privacy-switch-row`）**：
  - 放入精致的圆角内嵌容器，避免裸开关悬浮：
    ```css
    .privacy-switch-row {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 0.85rem;
      padding: 0.75rem 0.9rem;
      border-radius: var(--radius-md, 12px);
      background: var(--surface-2);
      border: 1px solid var(--border-subtle);
      cursor: pointer;
    }
    .privacy-switch-title {
      display: block;
      font-size: var(--text-body, 0.875rem);
      font-weight: 500;
      color: var(--ink);
    }
    .privacy-switch-hint {
      display: block;
      margin-top: 0.15rem;
      font-size: var(--text-micro, 0.75rem);
      color: var(--muted);
      line-height: 1.4;
    }
    ```
    主文案 `私密收藏夹`，副文案 `仅自己可见，他人无法访问`，右侧 `<UiSwitch />`。
- **错误反馈**：服务端校验或网络失败时，在表单底部、按钮上方展示 `UiInlineMessage error`（`padding: 0.55rem 0.8rem; border-radius: 10px; background: var(--danger-soft); color: var(--danger); font-size: 13px;`），**不关闭弹窗、不清空已填内容**。
- **底部动作行（`.dialog-actions`）**：
  - 右对齐双胶囊（`gap: 0.5rem; margin-top: 0.25rem;`）：`取消`（默认 `Surface-2` 胶囊）+ `创建` / `保存`（柔和主胶囊 `.primary`，提交中 `:loading`）。

#### B. 删除确认弹窗
- **弹窗标题**：`删除收藏夹`
- **正文文案**（`14px line-height: 1.6 color: var(--ink-secondary)`）：
  `确定删除 B 站云端收藏夹「{title}」吗？该操作会同步从你的 B 站账号中永久删除此收藏夹，不可恢复。`
- **错误反馈**：若删除失败（如服务端拒绝或断网），在弹窗内展示 `.danger-soft` 错误条。
- **底部动作行**：
  - `取消`（`Surface-2` 胶囊，默认焦点安全落位）
  - `确认删除`（**克制危险语义胶囊 `.ui-button.danger`**：`background: var(--danger-soft); color: var(--danger); border: 1px solid color-mix(in srgb, var(--danger) 28%, transparent); border-radius: 999px;` —— **严禁大面积刺眼纯红 `#FF0000` 实心块！** 提交中 `:loading`）。

---

### 3.4 单视频移出与已失效视频行规格

- **正常视频（`VideoTile`）—— `0` 新增卡片像素**：
  - `selectedFolder.ownership === 'created'` 时：传入 `menu-remove-label="移出此收藏夹"`，完全复用现有 `VideoTileContextMenu` 底部分割线 + 红色语义「移出此收藏夹」菜单项。
  - `selectedFolder.ownership === 'collected'` 时：**不传 `menu-remove-label`**（传 `""`），只读零误导。
  - 乐观移出期间给目标卡片附加 `.is-removing { opacity: 0.42; pointer-events: none; }`；失败自动回滚并在顶部 `.notice-banner`（带 `.is-error` 语义）提示真实失败原因。
- **已失效视频行（`.invalid-tile`）—— 严格对齐 `WatchLaterView.vue`**：
  - 仅当 `selectedFolder.ownership === 'created'` 时，在 `.invalid-caption-head`（`display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: start; gap: 0.25rem;`）右侧展示圆形移出图标按钮 `.invalid-remove-btn`（`32px × 32px` 视觉 / 移动端 `44px` 触控区，`border-radius: 999px`，`<X />` 图标，hover `background: var(--danger-soft); color: var(--danger);`）。
  - `selectedFolder.ownership === 'collected'` 时：**0 移出按钮 DOM**，保持纯只读展示。

---

## 四、验收自检红线清单（Sprint 15 Release Ship Gate）

所有 Sprint 15 前端改动合入前，必须通过以下全部硬性检查：

### 4.1 自动化与平台红线（任意 1 项失败即拒绝合入）
- [ ] **`check:ui-rules` 100% PASS**：`npm --prefix apps/web run check:ui-rules` 零报错；严禁在任何 `.vue`、组件 CSS 或插件中声明 `box-sizing`（唯一合法来源仍是 `packages/ui/src/styles.css`）。
- [ ] **零滚动层 `backdrop-filter`**：所有列表、网格、收藏夹左栏、选集侧栏、以及播放器手势 HUD 胶囊均**不得使用 `backdrop-filter`**（确保 Android WebView 60fps 零合成掉帧）。
- [ ] **手势拖动零布局抖动**：亮度遮罩仅改 `opacity`，音量/亮度轨道填充仅改 `transform: scaleX(...)`，`videoshot` 预览仅改 `transform: translate3d(...)`；`tool/perf-audit.mjs` 维持 `EXIT_CODE: 0`（`rAF p99 <= 20ms`，`0` LongTasks `> 50ms`）。
- [ ] **保留 `mediaTransition.ts` 封面飞回动画**：PGC（BV 重定向与 `ep`/`ss`）进入和返回播放页封面变形丝滑，无闪烁无错位。
- [ ] **守住 Squad 1 & Squad 2 既得成果**：
  - `320×640` 手机端 `PlayerView` 紧凑 `.overlay-controls` 与 `.gesture-hud` 零重叠、零挤压；
  - `320×640` 手机端云端收藏夹新建/编辑/删除 `UiDialog` 头部固定、关闭按钮 `X` 始终可见可点、内容可滚零裁切（`SQ2-04`）。

### 4.2 Design System v3.0 视觉工艺评分检查表（目标 `>= 90 / 100`，`0` P0 违例）
- [ ] **零重复标题**：Watch 页移动端无双标题；PGC 剧集标题无重复剧名拼接；云端收藏夹无重复分组标头。
- [ ] **零裸下划线输入框**：新建/编辑收藏夹名称框与简介框均为 `Surface-2` `10px` 圆角 `.ui-field`。
- [ ] **零刺眼高饱和砖块与角标**：`追番`/`追剧` 为柔和胶囊（`#EDEEF0` / `#181A1F`），`会员`/`预告` 为低饱和 `Surface-2` muted 微标，删除确认为克制 `.danger` 柔和胶囊，试看提示为低噪 `Surface-1` 行内条。
- [ ] **WCAG AA 与 `tabular-nums`**：所有时长、进度差值（`+00:18`）、百分比（`65%`）、收藏夹视频数、字数统计（`12 / 20`）均启用 `tabular-nums`，深浅双色文本对比度 `>= 4.5:1`。
- [ ] **五档视口 `0px` 横向溢流**：`1440×900`、`1138×710`、`710×1138`、`320×640`、`390×844` 深色 Obsidian + 浅色 Porcelain 全检通过，真实呈现视觉评分 **`>= 90 / 100`**。
