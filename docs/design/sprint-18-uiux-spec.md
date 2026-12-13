# MiaoBili Sprint 18 UI/UX 工艺与视觉规约（Design System v3.0）

- **适用分支**：`sprint/18-bili-core-polish`
- **基准规范**：`docs/design/ui-craft-skill.md`、`docs/design/design-system-v3.md`、`packages/ui/src/tokens.css`
- **产品需求来源**：`docs/product/sprint-18-prd.md`
- **验收标准**：五档视口（Desktop `1440×900`、Pad `1138×710` & `710×1138`、Phone `390×844` & `320×640`）× 深浅双主题（Obsidian Dark `#0E0F12` / Porcelain Light `#F6F7F9`），视觉终审 **`>= 90 / 100`** 且 **Part A 8/8 零违例**。

---

## 0. 全局工艺基线、`320×640`（`262px`）数学红线与工程避坑铁律

### 0.1 双主题色阶与语义克制约束（锁定 `packages/ui/src/tokens.css`）

| 语义层级 | Obsidian Dark (`[data-appearance="dark"]`) | Porcelain Light (`:root`) | Sprint 18 落位组件 |
| :--- | :--- | :--- | :--- |
| **Canvas (`--bg-canvas`)** | `#0E0F12` | `#F6F7F9` | 页面主底布 |
| **Surface-1 (`--surface-1`)** | `#16171C` | `#FFFFFF` + `--shadow-sm` | 定位评论置顶卡、消息动态抽屉底面、搜索筛选面板、UP 空间收藏夹/隐私卡 |
| **Surface-2 (`--surface-2`)** | `#1F2128` | `#ECEEF2` | 「原评论已删」静音提示条、`每周必看` `UiSelect` 触发胶囊、`加入队列` / `订阅收藏夹` 未订阅态 |
| **Surface-3 (`--surface-3`)** | `#272932` + `--shadow-md` | `#FFFFFF` + `--shadow-md` | `UiSelect` 300+ 期下拉菜单、云端收藏 `···` 浮层、取消订阅二次确认 `UiDialog` |
| **Primary CTA (`--cta-bg` / `--cta-ink`)** | `#EDEEF0` / `#0E0F12` | `#181A1F` / `#FFFFFF` | 收藏夹详情「播放全部」主胶囊、登录引导按钮（**严禁暗色纯白 `#FFFFFF` 方砖**） |
| **Accent (`--accent` / `--accent-soft` / `--accent-border`)** | `#FB7299` / `13%` / `28%` | `#E04E78` / `10%` / `24%` | **严格限量**：① 目标定位评论左侧 `2px` 指示条与 `2.4s` 柔和消退底色；② 「已订阅」收藏夹激活胶囊 |
| **Danger (`--danger` / `--danger-soft`)** | `#F07A74` / `13%` | `#C53932` / `9%` | 云端收藏 `···`「取消订阅」菜单项与确认弹窗 `.ui-button.danger` |

### 0.2 `320×640` 净宽数学基准与 CSS Grid 防撑破清单

沿用 Sprint 16–17 经 Playwright Chromium 实测验证的最窄净宽红线：
- **`PageFrame` 内部净宽**：`320 - 28 (padding) - 30 (scrollbar-gutter: stable both-edges) =` **`262px`**（`29..291px`）；
- **`UiDrawer` 内部净宽**：`320 - 40 (.modal-body 左右 1.25rem) =` **`280px`**。

**强制 `grid-template-columns: minmax(0, 1fr); min-width: 0;` 清单（阻断隐式 `auto` 轨道撑爆 `262px`）**：
1. `apps/web/src/pages/search/components/SearchPageView.vue` → **`.search-content`**（现状 L859 缺显式列轨道！）与 **`.filter-panel`**（现状 L861 缺显式列轨道！放入 14 项横向分区条前**必须补齐**）；
2. `apps/web/src/pages/ranking/components/RankingPageView.vue` → **`.ranking-content`**（现状 L209 缺显式列轨道！放入 `UiSelect` 前**必须补齐**）；
3. `apps/web/src/pages/space/components/SpacePageView.vue` → `.space-page`、`.favorites-section`、`.space-fav-detail`；
4. `apps/web/src/components/comments/CommentSection.vue` → `.comment-section`、`.located-comment-card`、`.located-comment-body`。

### 0.3 工程硬禁忌（汲取 Sprint 17 `S17-UX1-01` 教训）
- **严禁 `contain: layout` 包裹 `UiPopover` / `UiSelect` 宿主**：CSS `contain: layout` 会创建新的包含块，直接破坏 `position: fixed` 的 `UiPopover` 与 `UiSelect` 下拉定位！所有列表/卡片网格统一仅使用 **`contain: style`**（`SpacePageView`、`.space-grid`、`.collection-grid`、`.space-fav-grid`、`CloudFavoritesView` `.video-grid`、`RankingPageView` `.ranking-grid`、`SearchPageView` `.results` 均严禁 `contain: layout`）。
- **0 滚动层 `backdrop-filter`**（60fps Android WebView 铁律）；
- **0 组件侧 `box-sizing`**（仅允许存在于 `packages/ui/src/styles.css`，确保 `check:ui-rules` 100% PASS）；
- **0 `v-html`**（全站评论/收藏夹名/每周必看主题均纯文本插值）；
- **0 假本地搜索 / 0 越权 DOM**；
- **禁止在 `> 420px` 的桌面/平板卡片上对单行 meta 过度截断挤碎中文**（仅在 `<= 420px` 极限窄屏对易折行副信息做优雅单行收敛）。

---

## 一、Pillar 1：消息中心全链路精准定位闭环（`CommentSection.vue` + `MessagesPageView.vue`）

### 1.1 `CommentSection` 路径 A：首屏命中 / 自动展开楼中楼的「克制聚焦高亮态」

当路由参数 `?rpid=<id>&root=<rootId>` 命中当前首屏主评论，或自动展开该根评论楼中楼并命中子评论时：
1. **定位动线**：待目标 DOM 渲染完成后，调用 `el.scrollIntoView({ behavior: prefersReducedMotion ? auto : smooth, block: center })`（避免被顶部粘性区遮挡，配合 `scroll-margin-top: 4rem;`）。
2. **克制视觉高亮（严禁刺眼闪烁、严禁高饱和整框描边、严禁布局抖动！）**：
   - 使用 **`box-shadow: inset 2px 0 0 var(--accent)`**（`0px` 布局位移！）替代 `border-left`，搭配温和底色 `var(--accent-soft)`；
   - 通过 `margin-inline: -0.625rem; padding-inline: 0.625rem; border-radius: var(--radius-xs, 6px);` 让左侧 `2px` 强调条与底色柔和包覆评论行，不紧贴头像边缘；
   - **2.4s 平滑自然消退**（`@keyframes comment-focus-fade`：`0%` 维持柔和 `var(--accent-soft)` + 左侧 `2px` 指示条 → `70%` 保持可读 → `100%` 底色淡出至 `transparent`，左侧 `2px` 指示条同步淡出或收尾清除 `.is-focused` 类）；
   - **`prefers-reduced-motion: reduce`**：取消动画关键帧，静态展示 `var(--accent-soft)` + `inset 2px 0 0 var(--accent)` 后由计时器在 `2.4s` 平滑移除。

```css
/* CommentItem.vue — 精准定位柔和聚焦态（主评论 & 楼中楼子回复共用） */
.comment-item,
.sub-reply-item {
  scroll-margin-top: 4rem;
}

.comment-item.is-focused,
.sub-reply-item.is-focused {
  position: relative;
  margin-inline: -0.625rem;
  padding-inline: 0.625rem;
  border-radius: var(--radius-xs, 6px);
  animation: comment-focus-fade 2.4s var(--motion-easing) forwards;
}

@keyframes comment-focus-fade {
  0% {
    background-color: var(--accent-soft);
    box-shadow: inset 2px 0 0 var(--accent);
  }
  65% {
    background-color: var(--accent-soft);
    box-shadow: inset 2px 0 0 var(--accent);
  }
  100% {
    background-color: transparent;
    box-shadow: inset 2px 0 0 transparent;
  }
}

@media (prefers-reduced-motion: reduce) {
  .comment-item.is-focused,
  .sub-reply-item.is-focused {
    animation: none;
    background-color: var(--accent-soft);
    box-shadow: inset 2px 0 0 var(--accent);
  }
}
```

### 1.2 `CommentSection` 路径 B：首屏未命中时的顶部「定位评论」置顶卡

当热门视频/动态首屏未包含 `targetRoot` 时，直调 `/x/v2/reply/reply`（`services.comments.replies`），在评论发布栏下方、主评论流上方渲染独立置顶卡 `.located-comment-card`：

- **容器工艺**：
  - `background: var(--surface-1);`
  - `border: 1px solid var(--border-strong);`（在 `Surface-1` 观看页右栏与 `UiDrawer` 中依靠 `--border-strong` + `--shadow-sm` 与柔和顶部栏清晰分层，在手机端 `Canvas` 上更显通透！）
  - `border-radius: var(--radius-md, 12px);`、`box-shadow: var(--shadow-sm);`、`overflow: hidden;`、`margin-bottom: 1rem;`
  - 网格加固：`display: grid; grid-template-columns: minmax(0, 1fr); min-width: 0;`
- **卡片头部（`.located-comment-head`）**：
  - `display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; padding: 0.5rem 0.75rem;`
  - `background: var(--surface-2); border-bottom: 1px solid var(--border-subtle);`
  - **左侧标签（严禁使用 `<h2>/<h3>` 以守住 0 重复标题铁律！）**：
    - `<span class="located-comment-label">`：`<CornerDownRight class="located-icon" aria-hidden="true" />`（`14px`，`var(--accent-ink)`）+ `定位评论`（`0.75rem`，`font-weight: 600`，`var(--ink)`）+ `<span class="located-sub">· 来自消息通知</span>`（`0.72rem`，`var(--muted)`；`<= 360px` 空间不足时自然省略不折行）；
  - **右侧关闭钮**：`<UiIconButton class="located-close-btn" aria-label="收起定位" title="收起定位" @click="dismissLocated"><X /></UiIconButton>`（`28×28px` 桌面 / `36×36px` 移动端命中区），点击立即收起定位卡并 `router.replace` 清理 `?rpid` / `?root`。
- **加载中状态**：定位请求进行中时，卡片体渲染简洁骨架（`1` 行头像 + 2 行文字骨架，高约 `4.5rem`），绝不阻断下方正常主评论流渲染。
- **卡片正文（`.located-comment-body`）**：
  - `padding: 0.75rem 0.85rem; min-width: 0;`
  - 复用 `CommentItem` 渲染 `root` 主评论 + 完整楼中楼回复（默认展开）；精确命中的 `targetRpid`（无论是主评还是子评）叠加 `.is-focused` 柔和聚焦态；
  - 100% 保留点赞、回复、复制、删评、图片灯箱、时间戳/BV 跳转及楼中楼「加载更多回复」。

### 1.3 `CommentSection` 路径 C：原评论已删 / 不可见的静音提示条

当 `/x/v2/reply/reply` 返回 `-404` / `12022` 或 `root == null` 时，**严禁弹出红色报错或阻断主评论流**，在评论流顶部渲染一条可关闭的静音信息条 `.located-comment-missing`：

```css
.located-comment-missing {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.625rem;
  padding: 0.55rem 0.75rem;
  margin-bottom: 0.85rem;
  border-radius: var(--radius-sm, 10px);
  border: 1px solid var(--border-subtle);
  background: var(--surface-2);
  color: var(--muted);
  font-size: var(--text-meta, 0.8125rem);
  line-height: 1.45;
  min-width: 0;
}
.located-missing-copy {
  display: inline-flex;
  align-items: center;
  gap: 0.45rem;
  min-width: 0;
}
.located-missing-icon {
  width: 0.9375rem;
  height: 0.9375rem;
  flex-shrink: 0;
  color: var(--ink-tertiary);
}
```
文案统一为：**`原评论可能已被删除或折叠`**，右侧配轻量 `<X />` 关闭钮。

### 1.4 `MessagesPageView.vue` 原地动态评论抽屉工艺

1. **复用 `UiDrawer` + `CommentSection`**：
   - 点击动态类通知（`target.kind === dynamic && target.oidStr && target.replyType`），原地懒挂载 `<UiDrawer v-if="activeDynamicDrawer" :title="drawerTitle" @close="closeDynamicDrawer">`；
   - **唯一标题铁律**：`UiDrawer` `:title` 传 `动态评论`（或存在清晰动态短标题时传 `评论 · ${shortTitle}`，并通过 `:deep(header h2)` 施加 `min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;` 防止撑破 `320px` 标题栏）；内嵌 `<CommentSection hide-heading force-show ... />`，确保抽屉内 **`h1/h2/h3` 总数严格 `=== 1`**！
2. **三端容器尺寸**：
   - Desktop / Pad（`> 600px`）：右侧滑入 `width: min(26rem, 90vw)`、`height: 100dvh`、`Surface-1`、`--shadow-lg`；
   - Phone（`<= 600px`）：底部 `82dvh` Bottom Sheet、顶部拖拽把手、`padding-bottom: env(safe-area-inset-bottom, 0px)`；
   - 严禁在抽屉滚动体（`.modal-body`）或内部吸顶元素上使用 `backdrop-filter`。
3. **2-Step `Escape` + Top-Layer Lightbox + 零幽灵遮罩**：
   - `ImageGalleryLightbox` 为原生 `<dialog>` `showModal()`，在 `UiDrawer` 内点开配图天然处于 LIFO Top Layer 之上；按第 1 次 `Escape` 仅关灯箱或表情 `UiPopover`，第 2 次 `Escape` 关抽屉（沿用 `ModalDialog.vue` 既有 2-step 守卫）；
   - 监听 `CommentSection` 的 `@navigate-away` 与 `@open-video`：**必须先同步关闭抽屉（`closeDynamicDrawer()`），再执行 `router.push`**，杜绝路由跳转后原页面残留幽灵遮罩或焦点锁死！

---

## 二、Pillar 2：UP 主空间 4 Tab「公开收藏夹」+ 云端收藏夹「订阅 / 取消订阅」

### 2.1 `SpacePageView.vue` 4 Tab（`投稿 | 合集 | 收藏 | 动态`）`320×640` 像素数学证明

`SPACE_TABS` 扩展为 4 个对称 2 字 Tab：
`{ value: videos, label: 投稿 }`, `{ value: collections, label: 合集 }`, `{ value: favorites, label: 收藏 }`, `{ value: dynamics, label: 动态 }`。

#### `320×640`（`W_avail = 262px`）精确算账
- **桌面默认（`> 420px`）**：`EditorialTabs` 默认 `0.8125rem` (`13px`) + `padding: 0 0.875rem` (`14px`) + `gap: 0.35rem` (`5.6px`) → `4×(26+28+2) + 3×5.6 = 240.8px <= 262px`（连默认尺寸都已经放得下！）；
- **`<= 360px` 保险锁定规则**：显式设定 `font-size: 0.78rem` (`12.5px`)、`padding: 0 0.65rem` (`10.4px`)、`gap: 0.2rem` (`3.2px`)、`min-width: max-content`：
  - 4 项文字宽 = `4 × 25 = 100px`
  - 4 项左右内边距 = `4 × 20.8 = 83.2px`
  - 4 项 `1px` 描边 = `8px`
  - 3 处间距 = `9.6px`
  - **精确总宽**：`100 + 83.2 + 8 + 9.6 =` **`200.8px <= 262px`**（**富余 `+61.2px`！100% 单行零截断、`truncated: false`、零横向滚动**）。

```css
/* SpacePageView.vue — 空间 4 Tab 320px 零截断锁死 */
.space-primary-tabs-wrap {
  min-width: 0;
  max-width: 100%;
}

.space-primary-tabs :deep(.editorial-tabs.is-pill .editorial-tab) {
  min-width: max-content;
  flex-shrink: 0;
}

@media (max-width: 360px) {
  .space-primary-tabs :deep(.editorial-tabs.is-pill) {
    gap: 0.2rem;
  }
  .space-primary-tabs :deep(.editorial-tabs.is-pill .editorial-tab) {
    padding: 0 0.65rem;
    font-size: 0.78rem;
    min-height: 2.25rem;
  }
}
```

### 2.2 公开收藏夹一级列表态与 `22115` 中性锁态卡

与既有 `合集` Tab（`SpacePageView.vue:777-817`）保持 100% 一致的视觉语法，杜绝页面内风格割裂：
- **网格容器（`.space-fav-grid`）**：
  - Desktop / Pad：`display: grid; grid-template-columns: repeat(auto-fill, minmax(15.25rem, 1fr)); gap: 1.5rem 1.125rem; contain: style;`（**严禁 `contain: layout`！**）；
  - Mobile（`<= 600px`）：`grid-template-columns: 1fr; gap: 1rem;`。
- **收藏夹卡片（`.space-fav-card`）**：
  - Desktop / Pad：无框透明卡片（对齐 `.collection-card`），上为 `16:9` 纯摄影封面 + 下为干净文案；
  - Mobile（`<= 600px`）：切换为横向 `grid-template-columns: 7.5rem minmax(0, 1fr); gap: 0.75rem; align-items: start;`；
  - **封面工艺（`.space-fav-cover`）**：`aspect-ratio: 16 / 9; border-radius: var(--radius-md, 12px)`（`<= 600px` 为 `8px`）、`background: var(--surface-2)`、`box-shadow: inset 0 0 0 1px var(--border-inner)`；**封面 100% 零叠字、零数量角标**！无封面图时居中展示低饱和 `<Folder />`（`24px`，`var(--ink-tertiary)`）；
  - **文案工艺**：标题（`0.875rem`，`font-weight: 550`，`-webkit-line-clamp: 2`，`var(--ink)`，纯文本）+ 副信息 `共 {{ folder.mediaCount }} 个视频`（`0.78rem`，`var(--muted)`，`font-variant-numeric: tabular-nums`）。
- **隐私受限态（`privacyHidden === true` / `22115`）**：
  - 居中克制 `Surface-1` 圆角卡片（`width: min(100%, 24rem); margin: 1.5rem auto; padding: 2rem 1.25rem; border-radius: var(--radius-lg, 16px); border: 1px solid var(--border-subtle); box-shadow: var(--shadow-sm);`）：
  - `<Lock />`（`22px`，`var(--muted)`）+ 主文案 `该 UP 主未公开收藏夹`（`0.875rem`，`var(--ink-secondary)`）+ 副说明 `受用户隐私设置保护`（`0.78rem`，`var(--muted)`）；**严禁红色错误样式**！
- **空态**：沿用 `.empty-state` 显示 `该 UP 主暂无公开收藏夹`。

### 2.3 公开收藏夹二级钻取态（详情页 + 他人专属「订阅 / 已订阅」胶囊）

直接对齐 `SpacePageView.vue:354-390` 的 `.collection-detail` 布局与触屏尺寸：
1. **顶部返回条**：`.collection-back-btn`（`<ArrowLeft />` + `返回收藏夹列表`，`min-height: 2.25rem` 桌面 / `2.75rem` 移动端）。
2. **收藏夹详情头（`.space-fav-detail-head`）**：
   - 左侧信息块：`<h2>{{ activeFavorite.title }}</h2>`（`1.05rem`，`font-weight: 600`）+ `共 {{ activeFavorite.mediaCount }} 个视频`（`tabular-nums`，`var(--muted)`）+ 可选简介（`activeFavorite.intro`，最多 3 行静音文案）；
   - 右侧操作行（`.space-fav-detail-actions`，`display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem;`）：
     - **`播放全部`**：`UiButton class="primary"`（软胶囊 `--cta-bg / --cta-ink`，`<Play />`）；
     - **`加入队列`**：柔和中性胶囊（`Surface-2`、`1px solid var(--border-subtle)`、`<ListPlus />`，对齐 `.collection-enqueue-btn`）；
     - **`订阅收藏夹 / 已订阅`（严格条件渲染：`v-if="!isSelf"`，本人空间严格 `0 DOM`！）**：
       - **未订阅态**：`background: var(--surface-2); color: var(--ink); border: 1px solid var(--border-strong); border-radius: var(--radius-pill); min-height: 2.25rem; padding: 0 0.9rem; font-size: 0.82rem; font-weight: 500;`（图标 `<BookmarkPlus />` + `订阅收藏夹`）；
       - **已订阅态（`isSubscribed === true`）**：`background: var(--accent-soft); color: var(--accent-ink); border: 1px solid var(--accent-border);`（图标 `<BookmarkCheck />` + `已订阅` — 克制玫瑰珊瑚态，符合 Design System v3.0 收藏激活语义）；
       - **未登录反馈**：点击触发温和行内提示（对齐 `.follow-message`）+ `去登录` 按钮；
   - **严禁新增假本地搜索框（0 DOM）**！
   - **`320×640` 布局验证**：3 个胶囊在 `262px` 下通过 `flex-wrap: wrap` 自然折为 2 行，按钮高度 `2.5rem`–`2.75rem` 便于单指点按，零横向溢流。
3. **只读视频网格**：复用 `.space-grid`（确保 **`contain: style`** 而非 `contain: layout`）+ `VideoTile`（`menu-remove-label=""`，只读不出现删除/移出项）+ `useInfiniteScroll` + `UiSpinner`。

### 2.4 `CloudFavoritesView.vue`「订阅的收藏夹」取消订阅闭环

1. **头部零新增按钮（严格收进既有 `···` `UiPopover`）**：
   - 在 `CloudFavoritesView.vue:272-317` 既有 `.cloud-more-popover` 中，紧接 `<template v-if="isSelectedCreated">` 增加 `<template v-else-if="model.selectedFolder?.ownership === collected">`：
     - `<hr class="popover-divider" />`
     - `<UiButton class="popover-menu-item is-danger" data-testid="cloud-fav-unsubscribe-btn" @click="emit(openUnsubscribe)"><BookmarkMinus aria-hidden="true" /><span>取消订阅</span></UiButton>`
   - **绝不**为 `ownership === collected` 显示「编辑收藏夹」「删除收藏夹」或视频卡上的「移出收藏夹」。
   - 同步核查 `CloudFavoritesView.vue` 网格/详情容器**不存在 `contain: layout`**（只用 `contain: style`），保证 `···` `UiPopover` 锚定精准。
2. **取消订阅二次确认弹窗（`UiDialog`，`title="取消订阅收藏夹"`）**：
   - 文案（`0.875rem`，`line-height: 1.6`，`var(--ink-secondary)`）：
     `确定取消订阅「{{ model.selectedFolder?.title }}」吗？取消后将从你的订阅收藏夹列表中移除。`
   - 底部按钮行（`display: flex; justify-content: flex-end; gap: 0.625rem; margin-top: 1.25rem;`）：
     - 左侧：`UiButton` **`取消`**（**强制默认聚焦**：挂载后 `nextTick(() => cancelUnsubBtnRef.value?.focus())`，防止回车误退订！）；
     - 右侧：`UiButton class="danger"` **`确认取消订阅`**（克制 `--danger-soft`，支持 `:loading="model.unsubscribing"`）。

---

## 三、Pillar 3：视频搜索分区筛选（`tids`）+ 排行榜「每周必看」期数选择器

### 3.1 `SearchPageView.vue` 视频筛选区「分区 (`tids`)」单行横向胶囊条

1. **严格 0 DOM 边界**：
   - 仅在 `!isIdle && model.activeTab === video` 的 `.filter-panel` 内渲染第 3 行 `分区`；
   - 搜索空态（发现页）及 `番剧 / 影视 / 直播 / UP 主` 其余 4 Tab 下 **严格 0 DOM**。
2. **必须补齐的 CSS Grid 防撑破补丁（修复 `SearchPageView.vue:859-862` 隐患）**：
   ```css
   .search-content {
     margin-top: 1.25rem;
     display: grid;
     grid-template-columns: minmax(0, 1fr);
     gap: 0.85rem;
     min-width: 0;
   }

   .filter-panel {
     display: grid;
     grid-template-columns: minmax(0, 1fr);
     gap: 0.45rem;
     padding: 0.65rem 0.85rem;
     border-radius: var(--radius-md, 12px);
     background: var(--surface-1);
     border: 1px solid var(--border-subtle);
     box-shadow: var(--shadow-sm);
     min-width: 0;
   }
   ```
3. **第 3 行 `分区` 单行横向滚动条工艺（复用 `/live` 已验证方案，零 `backdrop-filter`）**：
   - 14 项精炼主分区：`全部 (0) | 动画 (1) | 游戏 (4) | 知识 (36) | 科技 (188) | 音乐 (3) | 生活 (160) | 美食 (211) | 影视 (181) | 纪录片 (177) | 鬼畜 (119) | 舞蹈 (129) | 运动 (234) | 汽车 (223)`；
   - 胶囊容器加 **`data-no-pull-refresh="true"`**，带平滑右侧边缘渐隐（`padding-right: 1.75rem;` + `mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.75rem), transparent 100%)`）；
   - 视觉高度：单行 `2rem` (`32px` 桌面) / `2.25rem` (`36px` 移动端)，与上方 `排序`、`时长` 两行 `.filter-pill` 100% 同款样式（未选透明静音文字，激活态柔和 `Surface-2` 胶囊或统一 `.filter-pill.active`）；
   - **「重置筛选」收敛落位**：当 `hasActiveFilters`（`order !== totalrank || duration !== 0 || tid !== 0`）为真时，保留在 `.filter-panel` 最末行右侧（或平板/桌面与 `分区` 行并排右对齐，手机 `<= 480px` 若空间不足则独立贴左显示轻质 `重置筛选` 按钮，绝不挤压分区横滑轨道！）。
   - **`320×640` 净宽验算**：`.filter-panel` 内宽 `262 - 22.4 = 239.6px`，减 `分区` 标签 `36px` + 间距 `10px` = **`193.6px`** 横向自滚动轨道，`overflowPx === 0`！

### 3.2 `RankingPageView.vue`「每周必看」原位 `UiSelect` 期数选择器

1. **严格 0 DOM 边界与 0 新增垂直行**：
   - **仅当 `model.activeBoard === weekly` 时**在既有 `.ranking-meta-row` 左侧将静态纯文本期数标题原位升级为紧凑 `<UiSelect>`；
   - 其余 13 个榜单（全站热门、入站必刷、11 个分区榜）维持原 `<p class="ranking-summary">` 纯文本，**0 DOM、0 请求**。
   - **桌面 / Pad 横屏**：`.ranking-meta-row` 单行呈现 `[UiSelect: 第 295 期 · 那些让你热泪盈眶的瞬间 ▾]  04.04 - 04.10 · 共 32 个视频`，**相比重构前增加 `0px` 垂直行数**！
2. **选项排版与 300+ 期下拉菜单约束**：
   - 期数文案格式：`第 ${issue.number} 期 · ${issue.subject || issue.name}`（纯文本，`font-variant-numeric: tabular-nums`），清晰可读、零冗余括号堆砌；
   - 触发钮（`.weekly-issue-select :deep(.ui-select-trigger)`）：
     - 桌面/Pad：`min-height: 2.125rem; padding: 0.32rem 0.8rem; font-size: 0.8125rem; font-variant-numeric: tabular-nums;`
     - `max-width: min(22rem, 100%)`，超长主题在触发钮内优雅单行省略（`.ui-select-trigger > span` 已具备 `text-overflow: ellipsis`），展开菜单后每项支持 `overflow-wrap: anywhere` 完整阅读；
   - 下拉面板（`.ui-select-menu`）：确保存在合理可视上限 `max-height: min(20rem, 50dvh);`（`320px`，内部平滑滚动，零 `backdrop-filter`），避免 300+ 期撑满整个屏幕！
3. **`320×640`（`262px`）精准适配与 Grid 防撑破**：
   ```css
   /* RankingPageView.vue */
   .ranking-content {
     display: grid;
     grid-template-columns: minmax(0, 1fr);
     gap: 1.125rem;
     align-content: start;
     min-width: 0;
   }

   .ranking-meta-row {
     display: flex;
     align-items: center;
     justify-content: space-between;
     flex-wrap: wrap;
     gap: 0.5rem 0.75rem;
     padding: 0 0.2rem;
     min-width: 0;
   }

   .weekly-issue-picker {
     display: flex;
     align-items: center;
     flex-wrap: wrap;
     gap: 0.45rem 0.65rem;
     min-width: 0;
     max-width: 100%;
   }

   .weekly-issue-select {
     width: auto;
     min-width: min(11.5rem, 100%);
     max-width: min(22rem, 100%);
   }

   .weekly-issue-select :deep(.ui-select-trigger) {
     min-height: 2.125rem;
     padding: 0.3rem 0.8rem;
     font-size: var(--text-meta, 0.8125rem);
     font-variant-numeric: tabular-nums;
   }

   .weekly-issue-meta {
     margin: 0;
     font-size: 0.78rem;
     color: var(--muted);
     font-variant-numeric: tabular-nums;
     white-space: nowrap;
   }

   @media (max-width: 600px) {
     .weekly-issue-picker {
       width: 100%;
       flex-direction: column;
       align-items: flex-start;
       gap: 0.35rem;
     }
     .weekly-issue-select {
       width: 100%;
       max-width: 100%;
     }
     .weekly-issue-select :deep(.ui-select-trigger) {
       min-height: 2.5rem;
       width: 100%;
     }
   }
   ```
   - `320×640` 实测预算：`.weekly-issue-select` 精准铺满 `262px`（单行省略无溢流），下方轻灰一行 `04.04 - 04.10 · 共 32 个视频`，`overflowPx === 0`！
   - 核查 `.ranking-grid` 仅用 **`contain: style`**（严禁 `contain: layout`）。

---

## 四、五档视口 × 双主题对照矩阵

| 视口 | Pillar 1（消息抽屉 + 定位评论） | Pillar 2（空间 4 Tab + 公开收藏） | Pillar 3（搜索 `tids` + 每周必看） |
| :--- | :--- | :--- | :--- |
| **Desktop `1440×900`** | 右侧 `26rem` 抽屉；定位卡 `Surface-1` + `1px` 细边；2.4s 柔和消退 | 4 Tab 左齐舒展；多列纯摄影收藏夹网格；详情 3 钮单行 | `.filter-panel` 3 行紧凑单行渐隐；`.ranking-meta-row` 单行 `UiSelect`（0 新增行） |
| **Pad 横 `1138×710`** | 右侧 `26rem` 抽屉；视频观看页右栏置顶定位卡层次清晰 | 3–4 列收藏夹网格；`!isSelf` 订阅胶囊克制高亮 | 同 Desktop，0 新增行 |
| **Pad 竖 `710×1138`** | 右侧 `26rem` 抽屉；Top-Layer 灯箱居顶 | 2–3 列收藏夹网格；`22115` 中性锁卡居中 | 分区条平滑横滑；`UiSelect` 单行对齐 |
| **Phone `390×844`** | 底部 `82dvh` Bottom Sheet + 安全区；2-step `Escape` | 4 Tab 单行；`7.5rem` 左图右文收藏夹行 | 分区条 `data-no-pull-refresh` 横滑；`UiSelect` 全宽 `40px` 高 |
| **Phone `320×640`** | 抽屉内宽 `280px`，定位卡关闭钮与回复框 0 裁切 | **4 Tab `200.8px <= 262px`（`truncated: false`）**；详情按钮优雅折 2 行 | **`.search-content`/`.filter-panel` `minmax(0,1fr)` 锁死 `262px`**；`UiSelect` 满宽 `262px` 零溢流 |

---

## 五、Sprint 18 Gate 3-A 视觉与工程自检红线（100% 强制通过）

- [ ] **`check:ui-rules` 100% PASS**：零组件侧 `box-sizing: border-box`。
- [ ] **0 `contain: layout` 污染定位**：`SpacePageView`、`CloudFavoritesView`、`SearchPageView`、`RankingPageView` 所有含 `UiPopover` / `UiSelect` 的网格与卡片容器仅用 `contain: style`。
- [ ] **0 滚动层 `backdrop-filter`**（抽屉、定位卡、筛选栏、下拉菜单均严格禁用）。
- [ ] **0 `v-html`**（评论、收藏夹名/简介、每周必看主题纯文本渲染）。
- [ ] **0 重复标题**：`MessagesPageView` 动态 `UiDrawer` 严格单标题，`.located-comment-head` 用 `<span>` 非 `<h2>/<h3>`。
- [ ] **0 幽灵遮罩 & 2-Step `Escape`**：从消息动态抽屉内跳转 UP 空间/视频前先关闭抽屉；抽屉内点开图片灯箱与表情浮层均支持 2-step `Escape` 与 Top-Layer 居顶。
- [ ] **0 越权 DOM & 0 假本地搜索**：他人空间收藏夹严格只读无编辑/删/移出；本人空间收藏夹详情无「订阅」按钮（`0 DOM`）；搜索空态与其他 4 Tab 无分区条（`0 DOM`）；排行榜其余 13 榜无期数选择器（`0 DOM`）。
- [ ] **默认安全焦点**：`CloudFavoritesView` 取消订阅二次确认 `UiDialog` 默认焦点严格锁定 **`取消`**。
- [ ] **`320×640` 铁律**：全站 `overflowPx === 0`、空间 4 Tab 全部 `truncated === false`、所有单列 `display: grid` 祖先均声明 `grid-template-columns: minmax(0, 1fr); min-width: 0;`。
- [ ] **终审门槛**：五档视口 × 双主题 Playwright 实拍评审 **`>= 90 / 100`** 且 **Part A 8/8 PASS**。
