# MiaoBili Sprint 19 UI/UX 工艺与视觉规约（Design System v3.0）

- **适用分支**：`sprint/19-bili-core-depth`
- **基准规范**：`docs/design/ui-craft-skill.md`、`docs/design/design-system-v3.md`、`packages/ui/src/tokens.css`
- **产品需求来源**：`docs/product/sprint-19-prd.md`
- **验收标准**：五档视口（Desktop `1440×900`、Pad `1138×710` & `710×1138`、Phone `390×844` & `320×640`）× 双主题（Obsidian Dark `#0E0F12` / Porcelain Light `#F6F7F9`），视觉终审 **`>= 90 / 100`** 且 **Part A 8/8 零违例**。

---

## 0. 全局基线、`320×640`（`262px`）数学红线与工程避坑铁律

### 0.1 双主题材质表面与语义克制约束（锁定 `packages/ui/src/tokens.css`）

| 层级 / 语义 | Obsidian Dark (`[data-appearance="dark"]`) | Porcelain Light (`:root`) | Sprint 19 落位组件 |
| :--- | :--- | :--- | :--- |
| **Canvas (`--bg-canvas`)** | `#0E0F12` | `#F6F7F9` | 直播间 / 动态 / 离线缓存页底布 |
| **Surface-1 (`--surface-1`)** | `#16171C` | `#FFFFFF` + `--shadow-sm` | 直播间可折叠简介卡、长图文阅读 `UiDrawer` 底面、批量缓存抽屉底面 |
| **Surface-2 (`--surface-2`)** | `#1F2128` | `#ECEEF2` | 直播 SC 强调卡、动态 `live_rcmd` / `pgc` 附卡、评论终态静音卡、长文引用块、`/downloads`「全部连播」轻胶囊 |
| **Surface-3 (`--surface-3`)** | `#272932` + `--shadow-lg` | `#FFFFFF` + `--shadow-lg` | 直播线路/画质菜单（舞台暗色浮层统一 `#22242C`）、批量缓存弹窗 |
| **Primary CTA (`--cta-bg` / `--cta-ink`)** | `#EDEEF0` / `#0E0F12` | `#181A1F` / `#FFFFFF` | 批量缓存底部主钮 `开始缓存 (N)`、故障覆层主钮 `切换至线路 N`（暗色舞台用 `#EDEEF0/#0E0F12`） |
| **Accent (`--accent` / `--accent-ink`)** | `#FB7299` | `#E04E78` / `#BD335D` | **克制限量**：仅用于 SC 左侧 `2px` 指示条与金额数值（**严禁荧光彩虹渐变背景！**） |
| **Live (`--live` / `--live-soft`)** | `#FB5A7A` / `14%` | `#DC3545` / `10%` | 仅用于 `6px` 直播圆点（`DynamicFeedCard` `live_rcmd` 附卡、直播控制栏状态点） |

### 0.2 `320×640` 净宽基准与 CSS Grid 防撑破清单

沿用 Playwright Chromium 实测最窄内容净宽红线：**`PageFrame` 净宽 `262px`（`29..291px`）**、**`UiDrawer` 内部净宽 `280px`**。

**强制 `grid-template-columns: minmax(0, 1fr); min-width: 0;` 清单**：
1. `apps/web/src/pages/live/components/LiveRoomView.vue` → `.room-stage-col`、`.room-desc-card`、`.chat-sc-card`
2. `apps/web/src/components/dynamic/DynamicFeedList.vue` → `.feed-stream`、`.skeleton-stream`
3. `apps/web/src/components/dynamic/DynamicFeedCard.vue` → `.dynamic-card`、`.card-body`、`.forward-quote`
4. `apps/web/src/pages/downloads/components/DownloadsPageView.vue` → `.downloads-page`、`.downloads-header`
5. `apps/web/src/pages/player/components/PlayerView.vue` → `.download-panel`、`.batch-dl-footer`

### 0.3 工程硬禁忌（100% 不可违背）
- **严禁 `contain: layout`** 包裹任何含 `UiPopover` / `UiSelect` 的网格或卡片容器（统一仅用 **`contain: style`**，守住 `S17-UX1-01` 铁律）；
- **0 滚动层 `backdrop-filter`**（长文阅读抽屉粘性底栏、批量缓存列表、直播聊天区均严禁 `backdrop-filter`）；
- **0 组件侧 `box-sizing: border-box`**（仅允许存在于 `packages/ui/src/styles.css`，`check:ui-rules` 100% PASS）；
- **0 `v-html`**（直播简介、SC 文本、长图文/专栏全文全部采用结构化 Vue 模板纯文本/节点渲染，杜绝 XSS）；
- **0 假过滤 / 0 越权 DOM**（单线路直播间 0 换线按钮、无简介直播间 0 简介卡、短动态 0「阅读全文」、单 P 视频 0 选集弹窗、`< 2` 已完成缓存 0「全部连播」）。

---

## 一、Pillar 1：直播间深度观影与互动闭环（`LiveRoomView.vue`）

### 1.1 舞台层叠顺序（`z-index` 严格规范 — 保障 `15%` 最低亮度下控件 100% 可读）

现状 `LiveRoomView.vue:708` 中 `.live-controls` 为 `z-index: 4`，加入全屏调光遮罩后**必须锁定如下 6 层严格层级**（与 Sprint 15 `PlayerView.vue` 完全对齐）：

| 层级 (`z-index`) | 元素 | 职责与红线 |
| :---: | :--- | :--- |
| `0` | `<video class="live-video">` | 直播画面本体 |
| `1` | `<DanmakuOverlay>` | 实时弹幕随画面一同被夜间遮罩柔和压暗，避免暗室刺眼 |
| **`2`** | **`.stage-brightness-dimmer`** | **光学调光层**：`position: absolute; inset: 0; background: #000; pointer-events: none; will-change: opacity;`；亮度 `15%–100%` 映射 `opacity: 0.85–0`（**严禁高于控件与 HUD！**） |
| `4` | `.stage-center-status` / `.stage-offline-overlay` | 加载中、未开播、流报错覆层（始终清晰可读） |
| **`5`** | **`.live-gesture-hud`** | 全屏触控音量/亮度居中偏上胶囊（复用 Sprint 15 规格，仅亮度与音量二态，**无横滑 seek**） |
| **`6`** | **`.live-controls`（含 `.line-menu` / `.quality-menu`）** | 播控底栏与向上弹出菜单，在 `15%` 亮度下依然 100% 锐利可点 |

### 1.2 多线路 CDN 切换与 `320×640`（`262px`）控制栏精确像素预算

1. **条件渲染（0 DOM 红线）**：仅当 `v-if="model.lines.length > 1"` 时，在 `.controls-right` 内「画质」按钮左侧渲染同源文字钮 `.ctrl-text-btn`（文案为当前线路：`主线` / `线路 2` / `线路 3` / `线路 4`）；单线路直播间严格 **`0 DOM`**。
2. **菜单互斥与工艺**：`.line-wrap` 复用 `.quality-wrap` / `.quality-menu`（向上弹出暗色 `Surface-3` `#22242C`、`1px solid rgba(255,255,255,0.13)`、`12px` 圆角、`--shadow-lg`），打开线路菜单自动关闭画质菜单（反之亦然），点击舞台外部或按 `Escape` 收起。
3. **播控出错覆层快捷换线**：在 `v-else-if="model.streamError"` 的 `.stage-offline-overlay` 中使用 `.offline-actions`（`flex-wrap: wrap; gap: 0.625rem;`）：
   - 当存在备用未试线路（`nextFallbackLine`）时：左侧软主胶囊 `.stage-action-btn` **`切换至{{ nextFallbackLine.label }}`** + 右侧轻透次胶囊 `.stage-link-btn` **`刷新流`**；
   - 无备用线路时：仅保留单一主胶囊 **`刷新流`**。
4. **`320×640` 嵌入式舞台（`262px` 净宽）防挤爆精确算账**：
   - 若直接保留 `● 直播中` 文字（`~52px`）+ 原 `36px` 按钮，加入 `主线` 后总宽达 `306px > 262px` 会必然溢出！
   - **锁定窄屏降级规则**：
     - `@media (max-width: 480px)`：隐藏桌面音量滑块（保留静音图标钮），`.live-controls` 左右 padding 收至 `0.45rem`，`.ctrl-text-btn` 设为 `padding: 0 0.4rem; font-size: 0.72rem; min-height: 2rem;`；
     - **`@media (max-width: 380px)`**：隐藏控制栏内冗余 `.live-status-label`（主播栏开播时长与聊天头部已清晰标示直播状态），`.ctrl-btn` 设为 `width: 1.875rem; min-width: 1.875rem; min-height: 1.875rem;`（`30px`），`.controls-left/.controls-right` `gap: 0.125rem;`：
       - 左侧：`30 (播放) + 30 (刷新) + 2 = 62px`
       - 右侧：`30 (静音) + 30 (弹幕) + 36 (主线) + 36 (原画) + 30 (全屏) + 8 = 170px`
       - 左右内边距：`0.35rem × 2 = 11.2px`
       - **精确总宽**：`62 + 170 + 11.2 =` **`243.2px <= 262px`**（**富余 `+18.8px`，零截断零溢出！**）。

### 1.3 全屏触控手势 HUD 胶囊（仅全屏 + 仅 `touch|pen` + 无横滑 Seek）

100% 沿用 Sprint 15 `PlayerView.vue` `.gesture-hud` 工艺，严守 `top: clamp(3.5rem, 30%, 40%); left: 50%; transform: translate(-50%, -50%); z-index: 5;`：
- 容器：`background: rgba(22, 23, 28, 0.88); border: 1px solid rgba(255,255,255,0.12); border-radius: var(--radius-md, 12px); padding: 0.625rem 0.9rem; min-width: 9.5rem; box-shadow: 0 12px 32px rgba(0,0,0,0.48); pointer-events: none;`（**零 `backdrop-filter`**）；
- 内容行：`display: flex; align-items: center; gap: 0.625rem;`
  - 图标：`16px` `<Sun />`（亮度）或 `<Volume2 />` / `<VolumeX />`（音量）；
  - 细轨道：`flex: 1; height: 4px; border-radius: 999px; background: rgba(255,255,255,0.2);`，填充条 `#F2F3F5`；
  - 数值：`font-size: 0.78rem; font-variant-numeric: tabular-nums; min-width: 2.5rem; text-align: right;`（如 `65%`，亮度下限死锁 `15%`）；
- 松手后 `400ms` 淡出。

### 1.4 开播时长与可折叠直播间简介

1. **极简开播时长**：位于 `.anchor-sub` 末尾，仅 `v-if="model.isLive && model.uptimeLabel"` 渲染：
   `<span class="meta-sep" aria-hidden="true">·</span><span class="live-uptime">已播 {{ model.uptimeLabel }}</span>`（`font-variant-numeric: tabular-nums; color: var(--muted);`，如 `已播 2 小时 14 分`）。
2. **折叠简介手风琴（`.room-desc-card`）**：
   - **严格 `0 DOM`**：仅当 `v-if="!model.fullscreen && trimmedDescription"` 渲染，无简介零 DOM、零空白；
   - 外观：`Surface-1` 圆角 `12px` 卡片（`border: 1px solid var(--border-subtle); box-shadow: var(--shadow-sm); padding: 0.625rem 0.9rem; display: grid; grid-template-columns: minmax(0, 1fr); gap: 0.4rem;`）；
   - 收起态：单行省略预览（`0.8125rem; color: var(--muted); -webkit-line-clamp: 1;`）+ 右侧轻量切换钮 `展开`（`<ChevronDown />` `14px`）；
   - 展开态：完整纯文本（`font-size: 0.8125rem; line-height: 1.6; color: var(--ink-secondary); white-space: pre-wrap; overflow-wrap: anywhere;`，**0 `v-html`**）+ 右上/底部 `收起` 切换钮。

### 1.5 只读 `SUPER_CHAT_MESSAGE`（SC 醒目留言）克制卡片工艺

> **美学红线**：彻底拒绝 B 站网页版低质高饱和蓝/金/红彩虹渐变大砖块！以 Design System v3.0 克制单色底 + 左侧 `2px` 微标呈现高信噪比层次。

```css
/* LiveRoomView.vue — 聊天区只读 SC 强调卡 */
.chat-sc-card {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.3rem;
  margin: 0.25rem 0;
  padding: 0.55rem 0.7rem;
  border-radius: var(--radius-sm, 10px);
  background: var(--surface-2);
  border: 1px solid var(--border-subtle);
  box-shadow: inset 2px 0 0 var(--accent);
  min-width: 0;
}

.chat-sc-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 0.5rem;
  min-width: 0;
}

.chat-sc-author {
  font-size: 0.78rem;
  font-weight: 600;
  color: var(--ink);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}

.chat-sc-price {
  font-size: var(--text-micro, 0.75rem);
  font-weight: 600;
  color: var(--accent-ink);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  flex-shrink: 0;
}

.chat-sc-body {
  margin: 0;
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.5;
  color: var(--ink-secondary);
  overflow-wrap: anywhere;
}
```

---

## 二、Pillar 2：动态流全形态 + 长图文阅读抽屉 + 评论终态文案

### 2.1 `DynamicFeedCard.vue`：`live_rcmd` 与 `pgc` 附卡工艺

两者统一沿用 `.video-attachment` 视觉家族（`Surface-2` 圆角 `10px`、`1px solid var(--border-subtle)`、hover `var(--surface-hover)` + `var(--border-strong)`、`display: grid; align-items: center; min-width: 0; width: 100%;`），且均同时支持原动态与转发 `.forward-quote`（`.is-orig`）：

1. **封面比例与防挤爆列宽**：
   - Desktop / Pad（`> 480px`）：`grid-template-columns: 10rem minmax(0, 1fr); gap: 0.85rem; padding: 0.6rem;`（`.is-orig` 为 `8.5rem minmax(0, 1fr)`）；
   - Phone（`<= 480px`）：`grid-template-columns: 6.75rem minmax(0, 1fr); gap: 0.65rem; padding: 0.5rem;`；
   - **`320×640`（`<= 360px`）**：`grid-template-columns: 6rem minmax(0, 1fr); gap: 0.55rem; padding: 0.45rem;`（`.is-orig` 为 `5.25rem minmax(0, 1fr)`），保证卡片内部文案净宽 **`>= 122px`**，标题 2 行与元信息完整可读、`overflowPx === 0`！
   - **纯摄影封面**：`aspect-ratio: 16 / 9; border-radius: 8px; overflow: hidden; background: var(--surface-2); box-shadow: inset 0 0 0 1px var(--border-inner);`，**封面 100% 零叠字、零角标**！
2. **`live_rcmd` 附卡文案**：
   - 标题（2 行截断，纯文本，`var(--ink)`，`font-weight: 550`）；
   - 元信息行（`0.75rem`，`var(--muted)`，`font-variant-numeric: tabular-nums`）：
     - 开播中（`liveStatus === 1`）：`[6px --live 圆点 + 2px --live-soft 柔晕]` `直播中`（`var(--ink-secondary)`）· `{areaName}` · `{watchedLabel}`
     - 已下播（`liveStatus !== 1`）：`[6px 静音圆点]` `已下播` · `{areaName}`
3. **`pgc` 附卡文案**：
   - 剧集标题（2 行截断，纯文本，`var(--ink)`，`font-weight: 550`）；
   - 元信息行：`{badge || 番剧}`（纯静音文字，绝不用亮金/彩色块）· `{playLabel}`。

### 2.2 长图文 / 专栏「阅读全文」入口与 `UiDrawer` 结构化阅读器

1. **普通短动态严格 `0 DOM`**：仅当 `item.hasFullArticle === true` 时，在正文下方渲染轻质行内文本钮 `.read-full-btn`（`<FileText class="read-full-icon" aria-hidden="true" /><span>阅读全文</span>`，`color: var(--ink-secondary); font-size: 0.8125rem; font-weight: 500; padding: 0.25rem 0;`，hover `var(--ink)` + 下划线，移动端通过 padding 保障舒适触控高度，绝不做成厚重实心按钮）。
2. **`UiDrawer` 全文阅读抽屉（严守单标题、零 `v-html`、Top-Layer 灯箱）**：
   - 容器复用 `UiDrawer`（桌面/Pad 右侧 `min(26rem, 90vw)`，手机 `<= 600px` 底部 `82dvh` Bottom Sheet + `safe-area-inset-bottom`）；
   - **单标题零重复铁律**：`UiDrawer` `:title` 传极简类型标识（如 `专栏全文` / `动态全文`），抽屉正文内**严禁再写 `<h1>/<h2>/<h3>` 重复标题**；若文章含独立大标题（`detail.title`），使用语义 `<p class="article-headline">`（`1.0625rem`, `font-weight: 600`, `line-height: 1.45`, `color: var(--ink)`）完整多行呈现，搭配轻灰作者与发布时间行（`.article-byline`，`0.78rem`, `var(--muted)`）。
   - **结构化块排版（`blocks: ArticleBlock[]`，100% 零 `v-html`）**：
     - **正文段落（`paragraph` / `text`）**：`font-size: 0.9375rem`（`<= 360px` 收为 `0.875rem`）、**`line-height: 1.7`**（专为 CJK 长文呼吸感调校）、`color: var(--ink)`、`margin: 0 0 0.9rem;`、富文本链接/BV/ep 复用 `parseCommentRichText`（点击站内视频前先关闭抽屉再跳转，防幽灵遮罩！）；
     - **引用块（`quote`）**：`margin: 0.85rem 0; padding: 0.65rem 0.9rem; border-left: 2px solid var(--border-strong); border-radius: 0 var(--radius-xs, 6px) var(--radius-xs, 6px) 0; background: var(--surface-2); color: var(--ink-secondary); font-size: 0.875rem; line-height: 1.65;`；
     - **列表块（`list`）**：`margin: 0.6rem 0 0.9rem; padding-left: 1.25rem; display: grid; gap: 0.45rem; font-size: 0.9rem; line-height: 1.68; color: var(--ink);`；
     - **分割线（`divider`）**：`border: 0; height: 1px; background: var(--border-subtle); margin: 1.15rem 0;`；
     - **高清插图（`image`）**：满宽 `<button type="button" class="article-image-btn">`（`width: 100%; border-radius: var(--radius-sm, 10px); overflow: hidden; border: 1px solid var(--border-inner); background: var(--surface-2); margin: 0.75rem 0;`），点击唤起全站原生 `<dialog>` Top-Layer **`ImageGalleryLightbox`**（与 `UiDrawer` 保持完美 2-step `Escape`！）。
   - **底部直切评论操作条（`.article-drawer-footer`，严禁 `backdrop-filter`！）**：
     - `position: sticky; bottom: 0; background: var(--surface-1); border-top: 1px solid var(--border-subtle); padding: 0.75rem 0 0.15rem; margin-top: 1.25rem;`
     - 渲染满宽柔和中性胶囊按钮（`Surface-2`、`min-height: 2.5rem`、`<MessageSquare />` + `查看评论` / `查看评论 (${countLabel})`），点击后平滑关闭阅读抽屉并无缝切开同一动态的评论抽屉。

### 2.3 `CommentSection.vue` 确定性终态错误卡（零英文泄露 + 隐藏无效重试）

当评论加载返回确定性终态错误（`COMMENT_NOT_FOUND`：「原动态或评论区已不存在」；`COMMENT_CLOSED`：「该内容已关闭评论区」）：
- **视觉工艺（`.comments-terminal-state`）**：
  - `display: grid; justify-items: center; gap: 0.55rem; padding: 2rem 1.25rem; border-radius: var(--radius-md, 12px); background: var(--surface-2); border: 1px solid var(--border-subtle); text-align: center;`
  - 图标：`<MessageSquareOff />`（`22px`，`var(--ink-tertiary)`）
  - 文案：`font-size: var(--text-body, 0.875rem); color: var(--muted); line-height: 1.5;`
  - **严格隐藏「重试」按钮**（确定性终态重试无意义，且严禁使用 `--danger` 红色报警样式！）。
- **可重试网络错态**：前端统一拦截任何 `Bilibili returned API code ...` 原始英文串映射为中文提示（如 `评论加载失败，请稍后重试`），仅此类瞬时错误保留轻量「重试」按钮。

---

## 三、Pillar 3：多集批量离线缓存与离线全部连播

### 3.1 单 P 零变化红线 & 多集批量选集缓存（`PlayerView.vue` `download-panel`）

1. **单 P 视频（`parts.length <= 1 && seasonEpisodes.length <= 1`）**：保持现有 `download-panel` 原样，**0 新增弹窗、0 新增像素**！
2. **多 P / UGC 合集 / PGC 剧集批量选集布局（三段式纵向弹性布局，确保 `320×640` 顶部选项与底部按钮永不裁切）**：
   - 容器 `.download-panel.is-batch`：`display: flex; flex-direction: column; gap: 0.85rem; min-width: 0; max-height: 100%;`
   - **顶部控制区（`.batch-dl-head`，`flex-shrink: 0`）**：
     - 模式切换分段条（复用 `.aspect-ratio-bar` `Surface-2` 圆角 `10px` 紧凑二态：`视频` | `仅音频`）；
     - 清晰度选择行（仅模式为 `视频` 时展示，复用既有 `.download-quality-list`）；
     - 选集工具栏（`.batch-dl-toolbar`）：`display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; padding-top: 0.15rem;`
       - 左：轻量文本按钮 **`全选未缓存`** / **`取消全选`**（`min-height: 2rem; font-size: 0.8rem; color: var(--ink-secondary);`）；
       - 右：已选计数 **`已选 {{ selectedCount }} / 30`**（`font-size: 0.75rem; color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap;`）。
       - *`320×640` 抽屉净宽 `280px` 验算*：`68px + 76px = 144px <= 280px`（极宽裕）。
   - **中部可滚动选集勾选列表（`.batch-dl-list`）**：
     - `flex: 1 1 auto; min-height: 0; max-height: min(20rem, 42dvh); overflow-y: auto; overscroll-behavior: contain; display: grid; grid-template-columns: minmax(0, 1fr); gap: 0.25rem; padding: 0.25rem; border-radius: var(--radius-sm, 10px); background: var(--surface-2); border: 1px solid var(--border-subtle);`（**零 `backdrop-filter`**）；
     - **单行选集（`.batch-dl-item`）**：
       - `display: grid; grid-template-columns: 1.25rem minmax(0, 1fr) auto; align-items: center; gap: 0.55rem; width: 100%; min-height: 2.625rem; padding: 0.45rem 0.6rem; border: 0; border-radius: 7px; background: transparent; text-align: left; color: var(--ink); cursor: pointer;`
       - 选中态（`.is-selected`）：`background: var(--surface-1); box-shadow: inset 0 0 0 1px var(--border-strong);`
       - 已缓存/下载中禁用态（`.is-disabled`）：`opacity: 0.52; cursor: default;`（复选框禁用，防重复入队！）
       - 左列：`18×18px` 圆角 `5px` 复选框指示器（选中填 `--cta-bg` + `--cta-ink` `<Check />`）；
       - 中列：分集号与标题（`0.8125rem; line-height: 1.35; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0;`）；
       - 右列（`flex-shrink: 0; font-variant-numeric: tabular-nums;`）：
         - 可选集：时长 `12:34`（`0.72rem; color: var(--ink-tertiary);`）；
         - 已缓存：柔和静音胶囊 **`已缓存`**（`font-size: 0.7rem; padding: 0.12rem 0.45rem; border-radius: 999px; background: var(--surface-1); color: var(--muted); border: 1px solid var(--border-subtle);`）；
         - 下载中：柔和胶囊 **`下载中`**（同上，文字 `var(--ink-secondary)`）。
   - **底部主行动区（`.batch-dl-footer`，`flex-shrink: 0`）**：
     - `display: grid; grid-template-columns: minmax(0, 1fr); gap: 0.45rem; padding-top: 0.5rem; border-top: 1px solid var(--border-subtle);`
     - 满宽柔和主胶囊按钮：**`开始缓存 ({{ selectedCount }})`**（`min-height: 2.625rem; border-radius: var(--radius-pill); background: var(--cta-bg); color: var(--cta-ink); font-weight: 600;`，`selectedCount === 0` 或入队中禁用）；
     - 诚实入队/配额反馈行（`font-size: 0.75rem; color: var(--muted); text-align: center;`）。

### 3.2 `/downloads` 「已完成」Tab「全部连播」按钮与 `320×640`（`262px`）数学锁死

1. **严格 `0 DOM` 边界**：仅在 `v-if="model.activeTab === completed && model.completedCount >= 2"` 时于 `.downloads-tabs-wrap` 右侧渲染轻质胶囊按钮 `.play-all-offline-btn`（`<Play aria-hidden="true" /><span>全部连播</span>`）；`< 2` 项或切至「下载中」Tab 时严格 **`0 DOM`**！
2. **外观与克制度**：
   - 使用轻质 `Surface-2` 胶囊（`background: var(--surface-2); color: var(--ink); border: 1px solid var(--border-subtle); border-radius: var(--radius-pill); font-weight: 500;`，hover `var(--surface-hover)` + `var(--border-strong)`），不与页面主视觉抢戏。
3. **`320×640`（`W_avail = 262px`）像素数学验证与窄屏覆盖**：
   - 若沿用默认 `.downloads-tab` 的 `padding: 0 0.9rem`，左 Tab 轨道 `175.2px` + 右按钮 `96.2px` + 间距 `8px` = `279.4px > 262px` 将直接溢流！
   - **必须添加如下精准响应规则**：
     ```css
     /* DownloadsPageView.vue */
     .downloads-page {
       width: min(100%, 48rem);
       margin: 0.5rem auto 1.5rem;
       display: grid;
       grid-template-columns: minmax(0, 1fr);
       gap: 1.15rem;
       align-content: start;
       min-width: 0;
     }

     .downloads-tabs-wrap {
       display: flex;
       align-items: center;
       justify-content: space-between;
       gap: 0.5rem;
       min-width: 0;
     }

     .play-all-offline-btn {
       display: inline-flex;
       align-items: center;
       justify-content: center;
       gap: 0.35rem;
       min-height: 2.25rem;
       padding: 0 0.85rem;
       border: 1px solid var(--border-subtle);
       border-radius: var(--radius-pill, 999px);
       background: var(--surface-2);
       color: var(--ink);
       font: inherit;
       font-size: var(--text-meta, 0.8125rem);
       font-weight: 500;
       white-space: nowrap;
       flex-shrink: 0;
       cursor: pointer;
       transition:
         background var(--motion-duration) var(--motion-easing),
         border-color var(--motion-duration) var(--motion-easing),
         opacity var(--motion-duration) var(--motion-easing);
     }

     .play-all-offline-btn:hover {
       background: var(--surface-hover);
       border-color: var(--border-strong);
     }

     .play-all-offline-btn:active {
       opacity: 0.8;
     }

     .play-all-offline-btn svg {
       width: 0.85rem;
       height: 0.85rem;
       flex-shrink: 0;
     }

     @media (max-width: 380px) {
       .downloads-tabs {
         padding: 0.15rem;
         gap: 0.125rem;
       }
       .downloads-tab {
         padding: 0 0.55rem;
         gap: 0.25rem;
         font-size: 0.75rem;
         min-height: 2.25rem;
       }
       .play-all-offline-btn {
         padding: 0 0.65rem;
         gap: 0.25rem;
         font-size: 0.75rem;
         min-height: 2.25rem;
       }
     }
     ```
   - **精确总宽验算（`320×640`）**：左 Tab 轨道 `~136px` + 间距 `6px` + 右「全部连播」`~82px` = **`224px <= 262px`**（**富余 `+38px`，单行零折行、零截断、零页面溢流！**）。

---

## 四、五档视口 × 双主题对照矩阵

| 视口 | Pillar 1（直播间深度体验） | Pillar 2（动态全形态 & 长文阅读） | Pillar 3（批量缓存 & 离线连播） |
| :--- | :--- | :--- | :--- |
| **Desktop `1440×900`** | 左 `16:9` 舞台（线路+画质互斥菜单）+ 简介折卡；右聊天含克制 SC 卡 | `10rem` 纯摄影 `live/pgc` 附卡；右侧 `26rem` 长文阅读 `UiDrawer` | 右侧选集面板三段式可滚清单；`/downloads` 顶栏右侧「全部连播」 |
| **Pad 横 `1138×710`** | 同 Desktop；全屏触控左亮度/右音量 + 居中 HUD 胶囊 | 同 Desktop；支持 Top-Layer 灯箱与一键切评论抽屉 | 同 Desktop，单指勾选与批量入队顺滑 |
| **Pad 竖 `710×1138`** | 上舞台 + 主播栏 + 简介折卡 + 下聊天栏（含 SC 卡） | 右侧 `26rem` 阅读抽屉，`1.7` CJK 行高 | 三段式选集列表不遮底部主钮 |
| **Phone `390×844`** | 紧致控制栏含线路+画质；全屏调光不暗控件 | `6.75rem` 横排附卡；底部 `82dvh` 阅读 Bottom Sheet + 安全区 | 底部选集面板；`/downloads` Tab 与「全部连播」单行舒展 |
| **Phone `320×640`** | **控制栏 `243.2px <= 262px`（零挤爆）**；SC 与简介卡 `minmax(0,1fr)` 零溢 | `6rem` 附卡零溢；阅读抽屉内宽 `280px` 零重复标题 | 选集抽屉 `280px` 零裁切；**`/downloads` `224px <= 262px` 单行零溢** |

---

## 五、Sprint 19 Gate 3-A 视觉与工程自检红线（100% 强制通过）

- [ ] **`check:ui-rules` 100% PASS**：零组件侧 `box-sizing: border-box`。
- [ ] **0 `contain: layout` 包裹浮层**：所有涉及网格/卡片容器仅用 `contain: style`。
- [ ] **0 滚动层 `backdrop-filter`**（长文阅读抽屉底栏、批量缓存列表、直播聊天区与 HUD 均禁用）。
- [ ] **0 `v-html`**：直播简介、SC、长图文/专栏全文全部结构化纯文本/节点渲染。
- [ ] **0 重复标题**：长图文阅读 `UiDrawer` 严守单标题，正文不复用 `h1/h2/h3` 重复标题。
- [ ] **0 裸露英文 API 错误**：`CommentSection` 终态错误仅显中文（`原动态或评论区已不存在` / `该内容已关闭评论区`）且**隐藏无效「重试」按钮**。
- [ ] **0 刺眼彩虹 SC 渐变**：`SUPER_CHAT_MESSAGE` 仅用 `Surface-2` + 左侧 `2px` `--accent` + `tabular-nums` 金额。
- [ ] **光学层叠正确**：`.stage-brightness-dimmer`（`z-index: 2`）严低于 `.live-gesture-hud`（`5`）与 `.live-controls`（`6`），`15%` 亮度下控件 100% 清晰。
- [ ] **严格 `0 DOM` 边界**：单线路直播间 0 线路钮、无简介 0 简介卡、短动态 0「阅读全文」、单 P 视频 0 选集 UI、`< 2` 已完成缓存 0「全部连播」。
- [ ] **`320×640` 铁律**：全站 `overflowPx === 0`、直播控制栏 `<= 262px`、`/downloads` Tab+「全部连播」`<= 262px`、全部单列 `display: grid` 显式声明 `grid-template-columns: minmax(0, 1fr); min-width: 0;`。
- [ ] **终审门槛**：五档视口 × 双主题 Playwright 实拍评审 **`>= 90 / 100`** 且 **Part A 8/8 PASS**。
