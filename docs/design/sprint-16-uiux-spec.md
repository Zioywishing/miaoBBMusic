# MiaoBili Sprint 16 UI/UX 工艺与视觉规格说明书

> **状态**：Design System v3.0 正式工艺交付规格（Engineering Ready）  
> **适用分支**：`sprint/16-bili-core-completeness`  
> **上游 PRD**：`docs/product/sprint-16-prd.md`  
> **工艺母规范**：`docs/design/ui-craft-skill.md` & `docs/design/design-system-v3.md`  
> **技术红线**：`docs/ui-guidelines.md`（`box-sizing` 唯一源、`0` 滚动层 `backdrop-filter`、`0` `v-html`、保留 `mediaTransition.ts`）

---

## 0. 全局视觉基准与五档视口红线

Sprint 16 全部新增与扩展界面严格继承 Design System v3.0 **4 级色调高程阶梯（Tonal Elevation）** 与 **95% 克制单色 + ≤5% 语义色** 标准：

| 阶梯 | Dark Obsidian（深色） | Light Porcelain（浅色） | Sprint 16 核心承载体 |
|---|---|---|---|
| **Canvas** (`--bg-canvas`) | `#0E0F12` | `#F6F7F9` | 搜索页、收藏页、关注/空间页画布 |
| **Surface-1** (`--surface-1`) | `#16171C` (`1px solid rgba(255,255,255,0.07)`) | `#FFFFFF` (`1px solid rgba(15,23,42,0.07)` + `--shadow-sm`) | `SearchPgcCard`、`PgcFollowCard`、`b23.tv` 直达条、动态评论 `UiDrawer` 抽屉壳、未登录/空态引导卡 |
| **Surface-2** (`--surface-2`) | `#1F2128` | `#ECEEF2` | `追番 \| 追剧` 分段轨道、静音评分与低饱和 `badge`、评论圆角胶囊输入框、活跃 Tab 胶囊 |
| **Surface-3** (`--surface-3`) | `#272932` (`--border-strong` + `--shadow-md`/`lg`) | `#FFFFFF` (`--border-strong` + `--shadow-md`/`lg`) | `PgcFollowCard` 右上角 `···` `UiPopover`、评论抽屉内表情 `UiPopover` |

**五档强制验收视口（深色 Obsidian + 浅色 Porcelain 全检，`0px` 横向溢流）**：
- Desktop：`1440×900`
- Pad 横屏 / 竖屏：`1138×710`（Xiaomi Pad 5 Pro 基准）、`710×1138`
- Phone 窄屏 / 常规屏：`320×640`（`PageFrame` 净宽 **`292.8px`** 极限红线）、`390×844`

---

## 一、Pillar 1 — 搜索 4 Tab、`SearchPgcCard` 与 `b23.tv` 短链直达条

### 1.1 搜索 4 Tab（`视频 | 番剧 | 影视 | UP 主`）与 `320px` 单行舒展校验

- **Tab 定义（`SearchPageView.vue` `SEARCH_TABS`）**：
  - `video`：`视频`
  - `bangumi`：`番剧`
  - `ft`：`影视`
  - `user`：`UP 主`
- **`320px` 像素级宽幅核验（零折行、零截断、零溢流）**：
  - `320px` 视口下 `PageFrame` 净宽 `320 - 27.2 = 292.8px`。
  - 4 个两字/三字 Tab 文本总宽约 `116px`；在 `.search-type-tabs` 下采用既有 `EditorialTabs` 柔和胶囊形态：
    - Desktop / Pad：`padding: 0 0.9rem; font-size: 0.85rem; gap: 0.35rem;`
    - Phone `<= 420px`：`padding: 0 0.65rem; font-size: 0.8125rem; gap: 0.25rem; min-height: 2.25rem;`
    - 实测总占宽：`116 + 4 × 20.8 + 3 × 4 = ~211px <= 292.8px`（净余 `~81px` 呼吸空间），**单行舒展居中/左对齐，绝不折行、绝不裁切**！
  - 保留 `.editorial-tabs` 既有 `overflow-x: auto; scrollbar-width: none` 作为大字号无障碍兜底，页面根容器严格 `0px` 横向溢流。
- **输入框占位符更新**：`placeholder="搜索视频、番剧、影视、UP 主或粘贴链接"`（在 `<= 380px` 可自然省略或简化为 `搜索视频、番剧或粘贴链接` 避免过长截断）。

---

### 1.2 `SearchPgcCard.vue` — `3:4` 纯摄影竖版海报卡工艺

> **核心纪律**：**纯摄影封面零叠字**（封面内不贴 VIP 标、不贴评分角标、不贴集数遮罩），所有结构化信息在右侧以清晰 4 级 CJK 排版层级安静呈现。

#### A. 网格与卡片容器
- **结果网格（`.pgc-results`）**：
  - Desktop (`>= 1024px`)：`grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.95rem;`（双栏大卡片，单卡宽 `~470px–560px`，兼顾 2 行简介舒展阅读）；
  - Pad 横屏 (`900px–1023px`) & 竖屏 (`710px`)：`grid-template-columns: repeat(auto-fill, minmax(21rem, 1fr)); gap: 0.85rem;`；
  - Phone (`<= 680px`)：`grid-template-columns: 1fr; gap: 0.75rem;`。
- **卡片外壳（`.pgc-card`）**：
  ```css
  .pgc-card {
    display: grid;
    grid-template-columns: 5.5rem minmax(0, 1fr);
    align-items: start;
    gap: 0.95rem;
    padding: 0.85rem;
    border-radius: var(--radius-md, 12px);
    background: var(--surface-1);
    border: 1px solid var(--border-subtle);
    box-shadow: var(--shadow-sm);
    cursor: pointer;
    text-align: left;
    transition:
      background var(--motion-duration) var(--motion-easing),
      border-color var(--motion-duration) var(--motion-easing),
      opacity var(--motion-duration) var(--motion-easing);
  }
  .pgc-card:hover {
    border-color: var(--border-strong);
    background: var(--surface-hover);
  }
  .pgc-card:active {
    opacity: 0.84;
  }
  ```

#### B. 左侧 `3:4` 纯摄影封面（`.pgc-poster`）
- 尺寸：Desktop/Pad `5.5rem`（`88px × 117px`），Phone `<= 420px` 收紧至 `4.5rem`（`72px × 96px`）。
- 几何与描边：`aspect-ratio: 3 / 4; border-radius: var(--radius-sm, 10px); overflow: hidden; background: var(--surface-2); position: relative;`（与外部 `12px` 卡片同心协调），内描边 `.pgc-poster::after { content: ''; position: absolute; inset: 0; border-radius: inherit; box-shadow: inset 0 0 0 1px var(--border-inner); pointer-events: none; }`。
- **零叠字铁律**：封面内部除 `<img>`（`object-fit: cover; width: 100%; height: 100%;`）及图片加载失败时的低饱和占位图标外，**严禁叠加任何文字、评分、集数或 VIP 角标**。
- 桌面细指针悬停微动：`@media (hover: hover) and (pointer: fine)` 下仅对内部 `<img>` 做 `transform: scale(1.03)`（`220ms`，`prefers-reduced-motion` 关闭）。

#### C. 右侧排版层次与克制评分/标签
1. **标题行（`.pgc-head`）**：
   - `display: flex; align-items: flex-start; justify-content: space-between; gap: 0.5rem; min-width: 0;`
   - **剧名（`.pgc-title`）**：**严禁 `v-html`**（纯文本渲染清洗 `<em>` 后的标题）；`font-size: var(--text-section, 0.9375rem)`（`320px` 下 `0.875rem`），`font-weight: 600`，`line-height: 1.4`，`color: var(--ink)`，`-webkit-line-clamp: 2`。
   - **克制评分微标（`.pgc-score`，仅 `score > 0` 时渲染）**：
     ```css
     .pgc-score {
       flex-shrink: 0;
       display: inline-flex;
       align-items: baseline;
       gap: 0.12rem;
       padding: 0.12rem 0.45rem;
       border-radius: var(--radius-xs, 6px);
       background: var(--surface-2);
       border: 1px solid var(--border-subtle);
       color: var(--ink);
       font-size: var(--text-micro, 0.75rem);
       font-weight: 600;
       font-variant-numeric: tabular-nums;
       line-height: 1.35;
     }
     .pgc-score-unit {
       font-size: 0.6875rem;
       font-weight: 450;
       color: var(--muted);
     }
     ```
     展示为 `9.6 分`（单色极克制，**严禁荧光黄/亮橙星标色块**）。
2. **元数据副标行（`.pgc-meta`）**：
   - 单行自然折行或省略：`{seasonTypeName} · {year} · {areas} · {styles.slice(0,2).join('/')}`（缺省项自动过滤不留多余中点），`font-size: var(--text-micro, 0.75rem)`，`color: var(--muted)`，`font-variant-numeric: tabular-nums`。
3. **更新状态与低饱和徽章行（`.pgc-status-row`）**：
   - `display: flex; align-items: center; flex-wrap: wrap; gap: 0.4rem;`
   - `index_show`（如 `全 12 集` / `更新至第 8 话`）：`font-size: var(--text-micro, 0.75rem); font-weight: 500; color: var(--ink-secondary); font-variant-numeric: tabular-nums;`
   - 首条 `badge`（如 `会员专享` / `独播`，可选）：低饱和 muted 微标 `padding: 0.08rem 0.4rem; border-radius: 6px; background: var(--surface-2); border: 1px solid var(--border-subtle); color: var(--muted); font-size: 0.6875rem; font-weight: 500;`（**严禁高饱和亮粉/亮金角标**）。
4. **简介（`.pgc-desc`）**：
   - Desktop/Pad 最多 2 行截断（`font-size: 0.78rem; line-height: 1.5; color: var(--muted); -webkit-line-clamp: 2;`）；
   - **`320px` 手机紧凑保护（`@media (max-width: 420px)`）**：卡片内边距收紧至 `0.7rem`，列宽 `4.5rem minmax(0, 1fr)`（文字区净宽 `~185px`），`.pgc-desc` 收敛为 **1 行截断**（`-webkit-line-clamp: 1`），保证标题、元数据、状态、简介全部舒展不挤爆！

#### D. 骨架屏结构对齐（防 CLS 跳动）
- `.pgc-skeleton` 严格复用 `.pgc-card` 相同两列网格（左 `3:4` `<UiSkeleton />`，右 3 行 `<UiSkeleton :lines="3" />`），加载切换零高度跳动。

---

### 1.3 `b23.tv` / `bili2233.cn` 短链直达条（复用 `.quick-jump-row`）

- **防遮挡硬规则（修复既得层级陷阱）**：
  - 源码核验显示 `.suggest-panel` 为 `position: absolute; top: 3.35rem; z-index: 20;`，若在输入短链时仍展开搜索建议，`.suggest-panel` 会直接覆盖 `.quick-jump-row`！
  - **强制约束**：当 `model.quickJump` 存在（无论直达 ID、完整 URL 还是 `b23.tv` 短链）时，**必须抑制 `showSuggestions` 为 `false`**；同时 `.quick-jump-row` 保持 `position: relative; z-index: 21;` 双重兜底，确保直达条永远 100% 可见可点。
- **三态工艺规格**：
  1. **待解析态（默认）**：
     - 复用 `.quick-jump-row`（`Surface-1`、`12px` 圆角、`1px solid var(--border-subtle)`、`--shadow-sm`、`min-height: 2.75rem`、`padding: 0.5rem 0.9rem`）。
     - 左侧 `Link2` 或 `ArrowUpRight`（`15px`，`color: var(--ink-secondary)`），中间文案 `解析并打开 B 站短链 b23.tv/xxxxxx`（`font-weight: 550`，单行省略），右侧 `Surface-2` 胶囊提示 `Enter 直达`（移动端 `点击直达`）。
  2. **解析中（`resolving === true`）**：
     - 左侧图标平滑切换为 `14px × 14px` `<UiSpinner />`（`border-width: 1.5px`，`color: var(--muted)`），文案切换 `正在解析 B 站短链…`，按钮设 `:disabled="true"` `:aria-busy="true"` 防重放，右侧胶囊提示隐藏或变为 `解析中`，容器高度严格不变（0 布局抖动）。
  3. **安全拒绝 / 失效 / 不支持页面（诚实错误态）**：
     - 在 `.quick-jump-row` 正下方（`margin-top: 0.45rem`）展示克制错误条 `.quick-jump-error`（`role="alert"`）：
       ```css
       .quick-jump-error {
         display: flex;
         align-items: center;
         justify-content: space-between;
         gap: 0.65rem;
         padding: 0.55rem 0.85rem;
         border-radius: var(--radius-sm, 10px);
         background: var(--danger-soft);
         border: 1px solid color-mix(in srgb, var(--danger) 24%, transparent);
         color: var(--danger);
         font-size: var(--text-meta, 0.8125rem);
         line-height: 1.45;
       }
       ```
     - 文案直白诚实（如「仅支持解析 B 站官方短链」「该短链指向暂不支持的 B 站页面」「短链已失效或解析超时」），网络超时场景右侧可附轻量 `重试` 文字按钮，SSRF 拒绝与不支持页面绝不给无效重试。

---

## 二、Pillar 2 — 收藏 4 Tab 与 `PgcFollowView`（「追番追剧」）

### 2.1 `favorites/index.vue` 4 Tab 在 `320px` 的单行均衡规格

- **4 Tab 标签收敛**：`本地收藏` | `B 站收藏` | `稍后再看` | `追番追剧`（全部 4 字等宽视觉节奏！）。
- **`320px` 宽幅精算（杜绝第 4 个 Tab 裁切！）**：
  - 4 个四字标签在 `12.5px` 下纯文字总宽 `200px`。
  - 在 `favorites/index.vue` 中对 `.favorites-tabs` 施加响应式紧凑参数：
    ```css
    .favorites-tabs-bar {
      display: flex;
      align-items: center;
      min-width: 0;
      max-width: 100%;
    }

    @media (max-width: 420px) {
      .favorites-tabs :deep(.editorial-tabs) {
        gap: 0.15rem;
        width: 100%;
      }
      .favorites-tabs :deep(.editorial-tab) {
        flex: 1 1 auto;
        min-height: 2.25rem;
        padding: 0 0.4rem;
        font-size: 0.78rem;
      }
    }
    ```
  - 实测总宽：`200 + 4 × 12.8 + 3 × 2.4 = 258.4px <= 292.8px`（净余 `34px`），**4 个 Tab 在 `320px` 手机全量可见、零裁切、零横向滚动条、0px 页面溢流**！若用户开启系统超大字体，外层容器保留 `overflow-x: auto; scrollbar-width: none` + 右缘 `20px` 渐隐遮罩兜底。

---

### 2.2 `PgcFollowView.vue` — 顶栏工具条与无假筛选纪律

- **顶栏工具条（`.pgc-follow-toolbar`）**：
  - 单行水平布局：`display: flex; align-items: center; justify-content: space-between; gap: 0.75rem; min-height: 2.5rem;`
  - **左侧二态分段胶囊（`.follow-type-switch`）**：
    - `追番`（`type=1`）| `追剧`（`type=2`），严格采用 Design System v3.0 `Surface-2` 分段胶囊轨道（`padding: 3px; border-radius: 999px; background: var(--surface-2); border: 1px solid var(--border-subtle);`），活跃项深色 `Surface-3` + `--border-strong`、浅色 `Surface-1` + `--shadow-sm`，文字 `--ink` `font-weight: 600`，`min-height: 2rem`（移动端 `2.25rem`），`padding: 0 0.9rem`。
  - **右侧总数（`.follow-total`）**：
    - `共 {{ model.total }} 部`（`font-size: var(--text-meta, 0.8125rem); color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap;`）。
  - **铁律**：**绝不添加本地筛选/搜索框**（严格遵守 Q2，不造假本地过滤）。

---

### 2.3 `PgcFollowCard` 竖版海报卡、取消追番菜单与空态/登录态

#### A. 卡片网格与结构
- **网格**：与 `SearchPgcCard` 共享统一双栏/响应密度（Desktop `repeat(2, minmax(0, 1fr))` 或 `repeat(auto-fill, minmax(21.5rem, 1fr))`，`gap: 0.9rem`；Phone `1fr`，`gap: 0.75rem`）。
- **左侧 `3:4` 纯摄影封面**：
  - Desktop/Pad `5.25rem`（`84px × 112px`），Phone `<= 420px` `4.5rem`（`72px × 96px`），`border-radius: 10px`，`1px` 内描边 `var(--border-inner)`，**封面零叠字**。
- **右侧信息区（`.pgc-follow-body`）**：
  1. **顶行（`.pgc-follow-head`）**：`display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: start; gap: 0.25rem;`
     - 左：剧名（`font-size: 0.92rem` / `320px` `0.875rem`，`font-weight: 600`，`line-height: 1.4`，2 行截断，`color: var(--ink)`）。
     - 右：轻量圆形 `···` `UiPopover`（`MoreHorizontal`，`align="right"`，`aria-label="更多操作"`，`32px × 32px` 视觉 / 移动端 `40px` 触控区，`margin: -0.25rem -0.25rem 0 0` 光学对齐标题第一行！）：
       - 菜单浮层 `Surface-3`、`12px` 圆角、`--shadow-md`；
       - **唯一清晰操作项**：`取消追番`（`type=1`）或 `取消追剧`（`type=2`），前置 `BookmarkX` 或 `X` `15px` 图标，hover 浮现 `var(--danger-soft)` + `color: var(--danger)`。
       - 乐观移除中给卡片加 `.is-removing { opacity: 0.42; pointer-events: none; }`，失败回滚并在列表顶部展示克制 `.notice-banner.is-error` 提示。
  2. **类型与更新状态行（`.pgc-follow-meta`）**：
     - `{seasonTypeName} · {newEpIndexShow}`（如 `纪录片 · 全 6 集` / `番剧 · 更新至第 10 话`），`12.5px`，`color: var(--muted)`，`tabular-nums`，单行省略。
  3. **续看进度行（`.pgc-follow-progress`）**：
     - 放在卡片底部对齐（`margin-top: auto; padding-top: 0.35rem;`），形成清晰视觉锚点：
       - 有观看记录（如 `看到第 3 话 04:12`）：前置 `13px` `Clock` 或 `Play` 图标（`color: var(--muted)`）+ `font-size: 0.78rem; font-weight: 500; color: var(--ink-secondary); font-variant-numeric: tabular-nums;`（深浅双色均通过 WCAG AA `>= 8:1`）。
       - 未看态（`尚未观看`）：`color: var(--muted); font-weight: 400;`。

#### B. 未登录引导卡与无追番空态
- **未登录引导卡（`.login-gate`）**：直接对齐 `CloudFavoritesView.vue` 的居中 `Surface-1` `16px` 圆角卡片（`max-width: 28rem; padding: 2.5rem 1.75rem;`），`Film` / `Tv` `2.1rem` `--muted` 图标 + `未登录 B 站账号` + `登录后同步查看你的追番与追剧清单及续看进度` + 柔和主胶囊 `去登录`。
- **无追番 / 无追剧空态（`.empty-state`）**：居中 `Surface-1` `16px` 卡片，文案 `还没有追番记录` / `还没有追剧记录` + 副文案 `可在搜索页「番剧 / 影视」或播放页一键加入` + 柔和 `Surface-2` 次级胶囊 `去搜索发现`（点击跳转 `/search?tab=bangumi` 或 `/search?tab=ft`）。
- **下拉刷新与无限加载**：完整复用 `usePullToRefresh` + `useInfiniteScroll` + `UiSpinner`（严禁复古“加载更多”大按钮，仅分页报错时显示行内 `重试` 胶囊）。

---

## 三、Pillar 3 — 动态真实评论区抽屉（`DynamicFeedList` + `UiDrawer` + `CommentSection`）

### 3.1 `DynamicFeedCard.vue` 底栏评论按钮（`0` 新增卡片像素）

- **现状修复**：源码 `DynamicFeedCard.vue:457-471` 中，仅 `commentTargetVideoId` 存在时渲染 `<button class="footer-btn">`，其余图文/文字/转发动态渲染不可点 `<span class="footer-stat">`。
- **Sprint 16 工艺规范**：
  - 当动态具备合法评论入口（纯视频动态跳 `/video/:bvid?tab=comments`，或图文/纯文字/转发动态具备 `commentOid && commentType`）时，统一渲染为可点 `<button type="button" class="footer-btn" aria-label="查看评论" data-testid="dynamic-comment-btn">`；
  - 样式 **100% 复用既有 `.footer-btn`**（`min-height: 2rem` / 移动端 `2.25rem`，`padding: 0 0.65rem`，`border-radius: 999px`，`gap: 0.35rem`，默认透明、`--muted`，hover `background: var(--surface-2); color: var(--ink)`，active `opacity: 0.78`）——**常态零新增像素、交互反馈与点赞按钮完全对称**！
  - 仅在极端缺失 `commentOid` 且无视频关联的异常动态上，退化为只读 `.footer-stat`。

---

### 3.2 `UiDrawer` 评论抽屉容器与 `0` 重复标题铁律

- **抽屉挂载位置**：在 `DynamicFeedList.vue` 层单一懒挂载（`v-if="activeCommentItem"`），自动服务 `/following` 与 `/space/:mid` 两个页面零重复代码。
- **桌面 / Pad 右侧抽屉尺寸升级**：
  - 在 `UiDrawer.vue` 中将评论抽屉（可通过新增可选 class `.is-wide-drawer` 或统一 `UiDrawer` 桌面宽度）设为 **`width: min(26rem, 90vw)`**（`416px`，较原 `24rem` 多 `32px` 以给 CJK 楼中楼缩进与操作行提供舒展余量），`height: 100dvh`，`border-radius: 16px 0 0 16px`，`background: var(--surface-1)`，`border-left: 1px solid var(--border-subtle)`，`box-shadow: var(--shadow-lg)`，**零 `backdrop-filter`**。
- **手机 Bottom Sheet（`@media (max-width: 600px)`）**：
  - `inset: auto 0 0 0; width: 100%; height: 82dvh; max-height: 82dvh;`（固定 `82dvh` 防止评论加载骨架 → 列表 → 键盘收起时抽屉高度剧烈跳动），`border-radius: 16px 16px 0 0`，顶部居中 `36px × 4px` 拖拽握把（`.drawer-handle`）支持下滑关闭，底部预留 `padding-bottom: env(safe-area-inset-bottom, 0px)`。
- **`0` 重复标题铁律（Design System v3.0 Part A #3）**：
  - 抽屉标题（`UiDrawer :title`）：`activeCommentCount > 0 ? \`评论 · \${formatCompactCount(activeCommentCount)}\` : '评论'`（在 `ModalDialog header h2` 开启 `font-variant-numeric: tabular-nums`）。
  - 抽屉内部 `<CommentSection>` **必须传入 `hide-heading` 与 `force-show`**！
  - 核验 `CommentSection.vue:667`：`hideHeading` 生效时仅渲染紧凑右对齐排序条（`按热度 / 按时间`），彻底杜绝出现“抽屉头 `评论 · 126` + 内部又出现 `<h2>评论 126</h2>`”的双标题丑态！
- **抽屉内边距与 `320×640` 触控区适配**：
  - 桌面/Pad `.modal-body`：`padding: 0 1.25rem 1.5rem;`；
  - Phone `<= 420px`（`320px` 手机）：抽屉评论体 `.dynamic-comment-drawer .modal-body` 收紧水平内边距至 `padding: 0 0.85rem 1.25rem;`（净宽 **`292.8px`**），确保：
    - 圆角胶囊评论输入框（`发一条友善的评论...`）`width: 100%`，聚焦展开后底部 `.composer-bar` 的表情触发器（`<Smile />` `36px` 圆按钮）与发送胶囊（`<SendHorizontal />` / `发送`）完整落于 `292.8px` 内，**100% 触手可及、0 裁切、0 溢流**；
    - 评论内楼中楼回复框聚焦时不被虚拟键盘或底部安全区遮挡，并自动支持 `scrollIntoView({ block: 'nearest' })`（仅滚动 `.modal-body`）。

---

### 3.3 关键层级与 Top-Layer 防遮挡架构红线（必读！）

源码核验发现 `UiDrawer.vue` 底层复用 `ModalDialog.vue` 的 **原生 `<dialog>.showModal()`**（位于浏览器 **Top Layer**，高于一切普通 DOM `z-index`）。为彻底杜绝抽屉内浮层被裁切或压底，强制执行以下 **4 条层级硬规**：

| 抽屉内交互元素 | 潜在风险（已从源码核实） | Sprint 16 强制工艺与层级方案 |
|---|---|---|
| **1. 回复/评论输入框聚焦** | `ModalDialog` 移动端 `swipeDismiss` 触摸监听可能抢占输入焦点或误触下滑关闭 | 复用 `ModalDialog.vue` 既有 `INTERACTIVE_EXCLUDE_SELECTOR`（已排除 `input, textarea, select`），且确保评论子回复框与主框均为原生 `<textarea>`；`CommentSection` 内部严禁添加阻断键盘输入的捕获事件。 |
| **2. 快捷表情 `UiPopover`** | (a) 若 `dialog.ui-drawer` 存在常驻 `transform`/`contain: paint`，会劫持 `.ui-popover-content` 的 `position: fixed` 导致被 `overflow: hidden` 裁切；(b) `320px` 手机 `.emoji-grid` 过宽会溢出右缘 | (a) 严禁对 `dialog.ui-drawer`、`.dialog-body` 或 `.modal-body` 设置常驻 `transform`/`filter`/`contain: paint`（`swipeDismiss` 仅拖动瞬间设行内 `transform` 并在松手清零）；(b) `UiPopover` 渲染在 `<dialog>` 子树内，天然共享同一 Top Layer，`z-index: 60` 严格高于抽屉内滚动内容；(c) `@media (max-width: 420px)` 下 `.emoji-grid` 强制 `max-width: calc(100vw - 1.5rem); grid-template-columns: repeat(4, minmax(0, 1fr));`，并由 `UiPopover` 自动视口钳位与上下翻转（`flipUp`）。 |
| **3. 评论配图 `ImageGalleryLightbox`** | **致命 Top-Layer 陷阱**：当前 `ImageGalleryLightbox.vue` 是 `<div class="gallery-lightbox" style="position: fixed; z-index: 80">`。若留在 `UiDrawer` 内部渲染，会在桌面端受限于 `26rem` 抽屉上下文或被 `ModalDialog` 移动端 `swipeDismiss` 误拖关闭；若 `<Teleport to="body">` 则会被 `dialog.ui-drawer` 的浏览器 Top Layer **彻底压在下面看不见**！ | **强制解法**：将 `ImageGalleryLightbox.vue` 根容器升级为原生 `<dialog class="gallery-lightbox">` 并在 `open` 时调用 `showModal()`（`margin: 0; padding: 0; width: 100vw; height: 100dvh; max-width: none; max-height: none; border: 0; background: rgba(8, 9, 12, 0.92);`）。浏览器原生按 **LIFO 栈顺序**将后打开的 Lightbox `<dialog>` 置于 `dialog.ui-drawer` **正上方全屏 Top Layer**，彻底免疫宽度约束、`overflow: hidden`、`z-index` 与 `swipeDismiss` 冲突！按 `Esc` 或点击关闭仅关闭顶层 Lightbox 并精准还原焦点回抽屉内缩略图。 |
| **4. 抽屉内路由跳转** | 点击评论头像或 BV/番剧引用跳转后，若未先关抽屉会残留 `<dialog>` 遮罩层 | `CommentSection` 触发 `openUser` / `openVideo` 时，`DynamicFeedList` 必须先执行 `closeCommentDrawer()` 关闭 `<dialog>` 再导航；同时在 `onDeactivated` / 路由 `path` 变化监听中自动关闭抽屉，杜绝幽灵遮罩。 |

---

## 四、Sprint 16 验收自检红线清单（Release Ship Gate）

合入 `main` 前必须逐项通过以下硬性门禁：

### 4.1 自动化、安全与性能红线（任意 1 项失败即拒绝合入）
- [ ] **`check:ui-rules` 100% PASS**：`npm --prefix apps/web run check:ui-rules` 零报错；严禁在任何 `.vue`、组件 CSS 或插件中写 `box-sizing`（唯一来源 `packages/ui/src/styles.css`）。
- [ ] **零滚动层 `backdrop-filter`**：搜索结果网格、追番清单网格、`UiDrawer` 评论抽屉、`.ui-popover-content` 均**不得使用 `backdrop-filter`**。
- [ ] **零 `v-html` 安全红线**：`SearchPgcCard` 剧名、简介与动态评论富文本全部纯 Vue 模板/安全分段渲染，严禁 `v-html`。
- [ ] **性能零掉帧**：`tool/perf-audit.mjs` 维持 **`EXIT_CODE: 0`**（12/12 组合 `60fps / rAF p99 <= 20ms`、`0` LongTasks `> 50ms`、堆增长 `<= 15%`）。
- [ ] **Top-Layer 实测闭环**：在 `UiDrawer` 评论抽屉内依次实测：(1) 点击评论框弹起展开并输入；(2) 点击表情图标弹出 `UiPopover` 完整不被裁切且可插入；(3) 点击带图评论缩略图弹出全屏 `ImageGalleryLightbox` 覆盖在抽屉之上且 `Esc`/关闭仅关图库不关抽屉。

### 4.2 Design System v3.0 视觉工艺评分检查表（目标 `>= 90 / 100`，`0` P0 违例）
- [ ] **零重复标题**：动态评论抽屉顶栏 `评论 · {count}` + 内部 `CommentSection` `hideHeading` 严守单标题；搜索页与收藏页移动端无双标题。
- [ ] **零裸下划线输入框 & 零假本地搜索框**：`PgcFollowView` 顶栏无假本地搜索框；抽屉评论框为圆角 `Surface-2` 胶囊。
- [ ] **纯摄影竖版封面零叠字 & 零高饱和角标**：`SearchPgcCard` 与 `PgcFollowCard` `3:4` 封面无任何文字/角标叠加，评分与 `badge` 均为低饱和 `Surface-2` 克制微标。
- [ ] **`b23.tv` 直达条零遮挡**：粘贴 `b23.tv` 时 `.suggest-panel` 隐藏不覆盖 `.quick-jump-row`，loading 与错误态清晰克制。
- [ ] **五档视口 × 深浅双色 `0px` 横向溢流**：`1440×900`、`1138×710`、`710×1138`、`390×844`、`320×640` 下搜索 4 Tab、收藏 4 Tab、`SearchPgcCard`、`PgcFollowCard`、动态评论抽屉全部 `scrollWidth === clientWidth`，真实实拍视觉评分 **`>= 90 / 100`**。
