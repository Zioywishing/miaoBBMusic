# MiaoBili Sprint 23 UI/UX 视觉与交互工艺规约

- **关联 PRD**：[`docs/product/sprint-23-prd.md`](../product/sprint-23-prd.md)（分支 `sprint/23-bili-power`，基线 `f75dff7`）
- **基线规范**：[`docs/design/ui-craft-skill.md`](./ui-craft-skill.md) · [`docs/design/design-system-v3.md`](./design-system-v3.md)（v3.0 `98/100` 验收水准）
- **覆盖矩阵**：5 档视口（`320×640` / `390×844` / `768×1024` / `1138×710` / `1440×900`）× 双主题（Dark Obsidian `#0E0F12` / Light Porcelain `#F6F7F9`）
- **核心设计纪律**：**0 `:global(:root` 编译污染 · 0 画布悬浮 AI 浮标 · 0 表情商业引流 · 0 滚动 `backdrop-filter` · 0 `v-html` · 全 5 视口 `0px` 溢出**

---

## 0. 全局视口净宽基准与绝对红线

| 视口 | 设备形态 | `PageFrame` 净宽 | 观看页简介/AI 面板内宽 | 表情浮层最大宽度 |
| :--- | :--- | :---: | :---: | :---: |
| `1440×900` | Desktop | `1248px` | `~796px`（左主舞台下） | `328px` (`20.5rem`) |
| `1138×710` | Pad 横屏（小米平板 5 Pro） | `1044px` | `~624px` | `328px` (`20.5rem`) |
| `768×1024` | Pad 竖屏 | `704px` | `~676px` | `328px` (`20.5rem`) |
| `390×844` | Phone 标准 | `332px` | `304px` | `328px` (`min(20.5rem, 100vw - 2rem)`) |
| `320×640` | Phone 极限窄屏（含滚动条槽） | **`262px`** | **`234px`** | **`288px`**（`calc(320px - 32px)`，距左右视口各 `>= 10px`） |

### 全量不可妥协红线（违背任一条 = Gate 3 Part A 一票否决 HOLD）
1. **严禁 `:global(:root` / `:global(html`**：全仓 Vue `<style scoped>` 严格 0 命中（由 `check:ui-rules` 静态拦截），生产 `dist/assets/*.css` 除全局 tokens 外零裸 `:root[data-appearance=dark]{...}` 污染。
2. **严禁组件级 `box-sizing`**（`check:ui-rules`）：全局仅允许 `packages/ui/src/styles.css` 声明。
3. **严禁滚动容器使用 `backdrop-filter`**：AI 总结列表、表情包网格、底部包切换条、评论区与抽屉严格 `backdrop-filter: none`。
4. **严禁在 `UiPopover` / `UiSelect` 任何祖先容器写 `contain: layout` / `contain: content` / `contain: strict`**：`.comment-section`、`.comment-item`、`.reply-composer`、`.watch-side-scroll` 仅允许 `contain: style`。
5. **严禁 `v-html`**：AI 摘要、分段要点、表情包名称与降级文本一律纯文本插值 `{{ }}`。
6. **所有单列网格防撑破**：显式声明 `grid-template-columns: minmax(0, 1fr)` 与 `min-width: 0`。

---

## 一、Pillar 1：全站 8 组件暗色修复视觉基准（Native Token 体系根治）

### 1.1 为什么优先使用 `packages/ui/src/tokens.css` 原生语义 Token？
Sprint 22 实证了 Vue `<style scoped>` 中 `:global(:root[data-appearance="dark"]) .xxx` 会被 Vite/LightningCSS 丢弃后代并涂黑 `:root`。将暗色差异全部收口至 `packages/ui/src/tokens.css` 的原生语义自定义属性（同时覆盖 `:root` 浅色、`:root[data-appearance="dark"]` 与 `@media (prefers-color-scheme: dark) { :root[data-appearance="system"] }`），可彻底做到：**组件 CSS 零主题分支、浅色 0 像素退化、暗色 100% 精准激活、永久免疫编译器差异**！

### 1.2 `packages/ui/src/tokens.css` 新增原生语义 Token 对照表

| Token 名 | Light Porcelain (`:root`) | Dark Obsidian (`dark` & `system` dark) | 服务场景 |
| :--- | :--- | :--- | :--- |
| `--pill-track-bg` | `#ECEEF2`（`var(--surface-2)`） | `#16171C`（`var(--surface-1)`） | 顶栏 `.top-nav`、消息 `.messages-tabs` 胶囊底槽 |
| `--pill-active-bg` | `#FFFFFF`（`var(--surface-1)`） | `#1F2128`（`var(--surface-2)`） | 顶栏/消息/普通 `EditorialTabs` 激活胶囊 |
| `--pill-active-shadow` | `var(--shadow-sm)` | `inset 0 0 0 1px var(--border-subtle)` | 激活胶囊微浮雕（浅色柔影 / 暗色内发丝线） |
| `--pill-elevated-bg` | `#FFFFFF`（`var(--surface-1)`） | `#272932`（`var(--surface-3)`） | `EditorialTabs.is-stretch`、`PlayerQueuePanel` 激活子项 |
| `--pill-elevated-border` | `var(--border-subtle)` | `var(--border-strong)` | 高对比浮起激活胶囊描边 |
| `--chip-active-bg` | `#ECEEF2`（`var(--surface-2)`） | `#272932`（`var(--surface-3)`） | 榜单 `.board-tab.is-active`、搜索 `.filter-pill.active`、`.submit-btn`、`.keycap` |
| `--chip-active-shadow` | `none` | `inset 0 0 0 1px var(--border-subtle)` | 暗色活跃芯片/按钮细描边辨识度 |
| `--input-bg` | `#FFFFFF`（`var(--surface-1)`） | `#1F2128`（`var(--surface-2)`） | 搜索大框 `.search-field` 静态底色 |
| `--input-focus-bg` | `#FFFFFF`（`var(--surface-1)`） | `#272932`（`var(--surface-3)`） | 搜索框 / UP 空间搜索框聚焦态提亮 |
| `--focus-ring` | `var(--surface-2)`（`#ECEEF2`） | `rgba(255, 255, 255, 0.06)` | 聚焦外环柔光晕（无刺眼纯白框） |

> 注：若个别局部需组件级暗色微调（如 `.editorial-tabs.is-pill .editorial-tab.is-active` 在浅色有 `var(--shadow-sm)` 而暗色为 `none`），均已由上述 `--pill-active-shadow` / `--pill-elevated-*` 覆盖，**8 个组件可全部 100% 删净 `:global(:root` 规则**！
>
> **工程落地兼容说明（对齐架构规约）**：Wave 2 `Web-1` 若不改动 `packages/ui/src/tokens.css`，可将 8 组件内 `:global(:root[data-appearance="dark"]) .xxx` 替换为经实测验证编译无损的**裸 `:root[data-appearance="dark"] .xxx`**（及 `@media (prefers-color-scheme: dark)` 下的裸 `:root[data-appearance="system"] .xxx`）并指向既有 `--surface-1/2/3`、`--border-subtle/strong` Token；只要最终双色渲染色值与下表 100% 一致、且 `dist/assets/*.css` 零裸 `:root[data-appearance=dark]` 泄漏，均视为完全达标！

### 1.3 逐组件视觉修复验收基准（8/8 精确对照）

| # | 组件文件 | 受影响元素 | 浅色基准（保持 0 变化） | 暗色修复后实效（告别死黑/错层） | 推荐替换 Token |
| :---: | :--- | :--- | :--- | :--- | :--- |
| **1** | `AppShell.vue` (`L721-736`) | `.top-nav` & `a.router-link-active` | 槽 `#ECEEF2`，激活项 `#FFFFFF` + 轻影 | 槽 `#16171C`（`Surface-1`），激活项 `#1F2128`（`Surface-2`）+ 内细描边，一眼可辨当前导航页 | `background: var(--pill-track-bg)` / `background: var(--pill-active-bg); box-shadow: var(--pill-active-shadow)` |
| **2** | `EditorialTabs.vue` (`L197-219`) | `.is-pill .editorial-tab.is-active` & `.is-stretch` | `#FFFFFF` + `--border-subtle` + 轻影 | 普通胶囊 `#1F2128` 无浊影；铺满 `.is-stretch`（如抽屉 `关注/粉丝`）升阶 `#272932` + `--border-strong` | `var(--pill-active-bg)` / `var(--pill-elevated-bg)` + `var(--pill-elevated-border)` |
| **3** | `SearchPageView.vue` (`L583-598, 655-662, 936-945`) | `.search-field` / `:focus-within` / `.submit-btn` / `.filter-pill.active` | 框 `#FFFFFF`、聚焦 `#ECEEF2` 环、提交 `#ECEEF2`、筛选激活 `#ECEEF2` | 框 `#1F2128`、聚焦提亮 `#272932` + `rgba(255,255,255,.06)` 柔环、提交钮 `#272932`、筛选激活 `#272932` + 内细线 | `var(--input-bg)` / `var(--input-focus-bg)` / `var(--focus-ring)` / `var(--chip-active-bg)` / `var(--chip-active-shadow)` |
| **4** | `RankingPageView.vue` (`L338-347`) | `.board-tab.is-active` | `#ECEEF2` 柔和底 | `#272932`（`Surface-3`）+ 内发丝线，与 `#0E0F12` 画布拉开清晰层次 | `background: var(--chip-active-bg); box-shadow: var(--chip-active-shadow)` |
| **5** | `MessagesPageView.vue` (`L587-602`) | `.messages-tabs` & `.messages-tab.is-active` | 槽 `#ECEEF2`，激活项 `#FFFFFF` + 轻影 | 槽 `#16171C`，激活项 `#1F2128` + 内细描边，彻底修复原暗色双层同色发闷问题 | `background: var(--pill-track-bg)` / `background: var(--pill-active-bg); box-shadow: var(--pill-active-shadow)` |
| **6** | `SpacePageView.vue` (`L1028-1035`) | `.space-search:focus-within` | 聚焦 `#FFFFFF` | 聚焦从 `#1F2128` 清晰提亮至 `#272932` + `--border-strong` | `background: var(--input-focus-bg)` |
| **7** | `PlayerQueuePanel.vue` (`L972-985`) | `.sub-tab.active` | `#FFFFFF` + `--border-subtle` + 轻影 | 播放器暗色面板及暗色主题下均为 `#272932` + `--border-strong` 无浊影 | `background: var(--pill-elevated-bg); border-color: var(--pill-elevated-border)`（保留 `.plugin-panel` 内强制暗色） |
| **8** | `ShortcutHelpDialog.vue` (`L158-166`) | `.keycap` | `#ECEEF2` 键帽底 | `#272932`（`Surface-3`）键帽浮起于 `#16171C` 弹窗内，按键字母清晰锐利 | `background: var(--chip-active-bg)` |

---

## 二、Pillar 2：AI 视频总结（`<UiAccordion>` 编辑风排版）

### 2.1 挂载位置与严格 `0 DOM` 门控（`apps/web/src/pages/video-detail/components/VideoDetailView.vue`）
- **严格 `0 DOM` 条件**：仅当 `canShowAiSummary === true`（`authStore.status === 'authenticated' && !detail?.pgc && Boolean(detail?.bvid) && activePartCid > 0`）时渲染；未登录游客、PGC 剧集或无效视频 **严格 `0 DOM` & `0` 请求**。
- **双端挂载位置（0 新增 Tab、0 画布浮标）**：
  - Desktop / Pad（`isDesktop`）：紧贴 `.description` `<UiAccordion>` 正下方（`margin-top: 0.65rem`）；
  - Phone（`!isDesktop`）：位于 `mobileTab === 'info'` 面板内、紧贴 `.description` `<UiAccordion>` 正下方（`RelatedVideosList` 上方）。
- **默认收起**：初始 `open = false`（仅展示一行与简介栏等高的克制标题条 `AI 视频总结`，切换视频或切换多 P 分 P 时自动折叠复位，用户首次点开才触发 `video.aiSummary` 请求）。

### 2.2 编辑风展开态视觉规范
- **标题栏样式**：100% 复用 `<UiAccordion class="ai-summary-accordion" label="AI 视频总结" :open="aiSummaryOpen" data-testid="ai-summary-accordion">`，`Surface-1` 圆角 `16px` + `1px solid var(--border-subtle)` + `var(--shadow-sm)`，**严禁使用花哨紫粉渐变 AI 发光边框**！
- **4 种内容状态排版**：
  1. **`loading`**：`<UiSkeleton :lines="3" label="正在加载 AI 视频总结" data-testid="ai-summary-loading" />`。
  2. **`available`**（`data-testid="ai-summary-content"`）：
     - **核心摘要（`.ai-summary-lead`）**：`font-size: var(--text-body, 0.875rem); line-height: 1.65; color: var(--ink-secondary); margin: 0; overflow-wrap: anywhere;`（仅当 `summary` 非空时渲染）。
     - **分段大纲列表（`.ai-summary-outline`）**：若 `outline.length > 0`，与上方摘要以 `margin-top: 0.85rem; padding-top: 0.75rem; border-top: 1px solid var(--border-subtle);` 轻柔分隔；每节 `.ai-outline-section` 间以 `1px solid var(--border-subtle)` 发丝线分隔（末节无底线）。
     - **小节标题行（`.ai-outline-head`）**：`display: grid; grid-template-columns: auto minmax(0, 1fr); align-items: start; gap: 0.55rem;`
       - 左侧时间戳胶囊（`.ai-ts-btn`，`data-testid="ai-summary-ts-btn"`）：
         ```css
         .ai-ts-btn {
           position: relative;
           display: inline-flex;
           align-items: center;
           justify-content: center;
           min-height: 1.625rem;
           padding: 0.1rem 0.45rem;
           border: 1px solid var(--border-subtle);
           border-radius: var(--radius-xs, 6px);
           background: var(--surface-2);
           color: var(--accent-ink); /* Dark #FB7299 (6.6:1 AA+) · Light #BD335D (5.5:1 AA+) */
           font-family: var(--font-mono);
           font-size: var(--text-micro, 0.75rem);
           font-weight: 550;
           font-variant-numeric: tabular-nums;
           line-height: 1.25;
           white-space: nowrap;
           cursor: pointer;
           transition: background var(--motion-duration) var(--motion-easing),
             border-color var(--motion-duration) var(--motion-easing);
         }
         .ai-ts-btn:hover {
           background: var(--accent-soft);
           border-color: var(--accent-border);
         }
         /* 触控端通过伪元素隐形扩充至 >= 44px 热区，不撑丑排版行高！ */
         @media (max-width: 600px), (pointer: coarse) {
           .ai-ts-btn::after {
             content: '';
             position: absolute;
             inset: -0.55rem -0.35rem;
           }
         }
         ```
       - 右侧小节标题（`.ai-outline-title`）：`font-size: 0.85rem; font-weight: 600; line-height: 1.45; color: var(--ink); overflow-wrap: anywhere;`
     - **细分要点（`.ai-outline-points`）**：`margin-top: 0.45rem; display: grid; grid-template-columns: minmax(0, 1fr); gap: 0.4rem;`；每条 `.ai-outline-point` 为 `grid-template-columns: auto minmax(0, 1fr); gap: 0.5rem;` → 左紧凑 `.ai-ts-btn.is-sub`（无外框浅 `Surface-2`）+ 右 `.ai-point-text`（`0.8125rem`, `line-height: 1.55`, `color: var(--ink-secondary)`, `overflow-wrap: anywhere`）。
  3. **`empty` / `unsupported`**（`data-testid="ai-summary-empty"`）：平静单行灰字（`0.8125rem`, `color: var(--muted)`）：`该视频暂无官方 AI 总结` / `该视频暂不支持 AI 总结`（严禁红色报错框！）。
  4. **`error`**（`data-testid="ai-summary-error"`）：`display: flex; align-items: center; justify-content: space-between; gap: 0.75rem;` → 左侧 `humanizeAppError` 中文化原因（`color: var(--muted)`）+ 右侧轻量次级 `重试` 胶囊（`Surface-2`）。

### 2.3 `320×640` 像素预算验算（面板内净宽 **`234px`**）
- 时间戳胶囊（`01:24` 宽 `46px` / `1:04:20` 宽 `58px`）+ `gap: 8px` + 右侧要点列（`minmax(0, 1fr)` = `168–180px`，`overflow-wrap: anywhere`）= **`234px`**；
- 触控态 `::after` 热区高度 `26 + 18 = 44px`（达标 Apple HIG），`overflowPx: 0`、无断词溢出！

---

## 三、Pillar 3：`BiliEmotePicker.vue` 官方图形表情包面板

### 3.1 `UiPopover` 交互防关闭铁律（防 P0 缺陷必读！）
`apps/web/src/components/ui/UiPopover.vue` 在 `.ui-popover-content` 上绑定了 `@click="close(true)"`（点击任意子区会自动关闭弹层）。因此挂载 `BiliEmotePicker.vue` 时必须遵守：
1. **`BiliEmotePicker.vue` 根容器绑定 `@click.stop` 与 `@mousedown.prevent`**（保持下方评论输入框选区/光标与聚焦态不丢失，且切换底部表情包 Tab、滚动画布、点击重试时 **绝不误关浮层**！）；
2. **点击单个表情项**：触发 `emit('select', emote.text)`，父级按 `selectionStart / selectionEnd` 精确插入草稿并恢复光标，保持评论框展开；允许用户连续点选多枚表情，点击外部或按 `Escape` 收起浮层；
3. **2-Step `Escape` 安全**：`UiPopover` 已原生拦截 `Escape` 并写入 `data-popover-esc-ts`，在动态评论抽屉 `UiDrawer` 或楼中楼 `reply-composer` 内按 `Escape` 仅关闭表情面板，**绝不误关外层抽屉或销毁回复草稿**！

### 3.2 `BiliEmotePicker.vue` 三段式结构与精确尺寸

位于 `apps/web/src/components/comments/BiliEmotePicker.vue`：
- **外框尺寸（`.bili-emote-picker`）**：
  - Desktop / Pad：`width: 20.5rem`（`328px`）；
  - Phone `<= 420px`（含 `320×640`）：**`width: min(20.5rem, calc(100vw - 2rem))`** → 在 `320×640` 为 **`288px`**（叠加 `UiPopover` 左右 padding `8px` + 边框 `2px` = `298px <= 304px`，左右距视口边缘均 `>= 10px`，`overflowPx: 0`！）；
  - 高度上限：`max-height: min(19.5rem, 48dvh)`（`320×640` 下 `<= 307px`，不压死输入框），**0 `backdrop-filter`**！

#### 1. 中部可滚表情网格（`.emote-grid-scroll`）
- `max-height: min(13.5rem, 34dvh); overflow-y: auto; overscroll-behavior: contain; padding: 0.35rem; scrollbar-width: thin;`（**0 `backdrop-filter`**）。
- **最近使用区块（可选，仅在首包且 `recent.length > 0` 时渲染）**：
  - 静音微标题 `最近使用`（`0.7rem`, `color: var(--muted)`, `padding: 0.15rem 0.25rem 0.3rem`）+ 紧凑网格行 + 底部分隔 `margin-bottom: 0.45rem; padding-bottom: 0.45rem; border-bottom: 1px solid var(--border-subtle);`。
- **3 种自适应网格形态（根据当前包 `size` 与条目是否含 `url`）**：
  - **小表情图（`size === 1` 且含 `url`，如「小黄脸」）**：
    - Desktop / Pad：`grid-template-columns: repeat(7, minmax(0, 1fr)); gap: 0.15rem;`（单格 `~44×44px`）
    - Phone `<= 420px`：**`grid-template-columns: repeat(6, minmax(0, 1fr));`**（`320px` 下 `276 / 6 = 46px` 单格，`>= 44px` 触控区！）
    - 图片尺寸：**`2rem × 2rem`（`32×32px`）**，`object-fit: contain`，`referrerpolicy="no-referrer" loading="lazy" decoding="async"`。
  - **大表情图（`size === 2` 且含 `url`，如装扮/热词大图）**：
    - 全端：**`grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 0.25rem;`**（`320px` 下 `276 / 4 = 69px` 单格）
    - 图片尺寸：**`2.75rem × 2.75rem`（`44×44px`）**，下方附 1 行静音截断简称（`0.68rem`, `color: var(--muted)`），`referrerpolicy="no-referrer" loading="lazy" decoding="async"`。
  - **颜文字 / 纯文本包（无 `url`）**：
    - `display: flex; flex-wrap: wrap; gap: 0.3rem;`
    - 自适应圆角文本胶囊（`min-height: 2.25rem` 桌面 / `2.5rem` 手机，`padding: 0.25rem 0.55rem`，`border-radius: 8px`，`background: var(--surface-2)`，`font-size: 0.78rem`，`max-width: 100%`）。
- **破图优雅降级**：单图 `@error` 标记 `brokenIds`，当场替换为 `.emote-text-fallback` 纯文本（如 `[doge]`，`0.72rem`, `color: var(--ink-secondary)`），永不出现裂图图标！

#### 2. 底部横向表情包切换条（`.emote-pkg-bar`）
- `display: flex; align-items: center; gap: 0.25rem; padding: 0.35rem; border-top: 1px solid var(--border-subtle); overflow-x: auto; overscroll-behavior-x: contain; scrollbar-width: none;`（`data-no-pull-refresh="true"`，**0 `backdrop-filter`**）。
- 单个包按钮（`.emote-pkg-tab`，`role="tab"`，`:aria-selected`）：
  - `flex: 0 0 auto; min-width: 2.375rem; min-height: 2.25rem`（手机 `2.5rem`），`padding: 0 0.45rem; border: 0; border-radius: 8px; background: transparent; color: var(--muted);`
  - 优先展示 `1.375rem × 1.375rem`（`22×22px`）包图标（无图标或破图回落 2–4 字简称）；
  - 激活包（`.is-active`）：`background: var(--chip-active-bg); box-shadow: var(--chip-active-shadow); color: var(--ink);`（无刺眼彩色底块）。

#### 3. 加载态 & 无感降级态（离线/接口失败永不阻断发评论！）
- **加载态（`status === 'loading'`）**：12 枚 `32×32px` 圆角方块 `<UiSkeleton>` 占位网格（高度稳态无抖动）。
- **降级态（`status === 'error'` 或空包）**：无缝渲染既有 **12 项 `QUICK_EMOJIS`** 自适应胶囊网格（`[doge]`、`[妙啊]`…）+ 底部极轻单行提示条（`官方表情暂不可用` + 右侧次级文本钮 `重试`）。

### 3.3 双输入框接入规格与 `320×640` 验算
1. **主评论输入框（`CommentSection.vue`）**：
   - 原位替换 `<UiPopover ref="emojiPopoverRef" label="选择表情" align="left">` 内部 `.emoji-grid` 为 `<BiliEmotePicker v-if="emojiPickerLoaded" ... />`（仅首次点击笑脸按钮时才挂载并触发 `emoteStore.ensureLoaded()`，打开页面 0 请求！）。
2. **楼中楼回复输入框（`CommentItem.vue` `.reply-composer-actions`）**：
   - 改为 `display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;`：
     - 左侧：轻量 `<UiPopover label="选择回复表情" align="left" class="reply-emoji-popover">`（`<Smile />` `16px` 图标，触发钮 `34×34px` 桌面 / `40×40px` 手机，同样懒加载复用 `BiliEmotePicker`）；
     - 右侧：既有 `取消` + `发送回复` 双按钮。
   - **`320×640` 验算**（楼中楼缩进后 `.reply-composer` 净宽 `~224px`）：左 `<Smile />` `36px` + 右 `取消` `46px` + `发送回复` `76px` + 间隙 `16px` = **`174px <= 224px`**（剩余 `50px`，单行零折行、`overflowPx: 0`；浮层 `UiPopover` 使用 `position: fixed` 自动贴齐视口左右边界 `[8px, 312px]` 零裁切！）。

---

## 四、推荐 `data-testid` 契约清单（单测 & Gate 3 验收对齐）

| 模块 / 组件 | 推荐 `data-testid` |
| :--- | :--- |
| **Pillar 1** 8 组件暗色修复 | 复用既有路由与元素（`top-nav`、`editorial-tab`、`search-field`、`board-tab`、`messages-tab`、`space-search`、`keycap` 等）+ 构建产物零裸 `:root[data-appearance=dark]` 检查 |
| **Pillar 2** `VideoDetailView.vue` | `ai-summary-accordion`、`ai-summary-loading`、`ai-summary-content`、`ai-summary-lead`、`ai-summary-outline`、`ai-summary-ts-btn`、`ai-summary-empty`、`ai-summary-error`、`ai-summary-retry` |
| **Pillar 3** `BiliEmotePicker.vue` | `bili-emote-picker`、`emote-loading-skeleton`、`emote-recent-section`、`emote-grid`、`emote-item`、`emote-pkg-bar`、`emote-pkg-tab-{id}`、`emote-fallback-grid`、`emote-retry-btn` |
| **Pillar 3** `CommentItem.vue` | `reply-emoji-popover` |

---

## 五、Gate 3 实屏视觉验收自检表（签发门槛：`>= 90/100` 且 Part A `8/8 PASS`）
- [ ] **Pillar 1**：全仓 `grep ":global(:root\|:global(html"` = `0`；`dist/assets/*.css` 零组件裸 `:root[data-appearance=dark]` 泄漏；暗色实拍 `AppShell` 顶栏激活项、`Search` 搜索框/筛选芯片、`Ranking` 榜单激活项、`Messages` 激活 Tab、`Space` 聚焦态、`EditorialTabs` 激活项、`PlayerQueuePanel`、`ShortcutHelpDialog` 全部清晰层次分明且浅色零退化。
- [ ] **Pillar 2**：游客态 & PGC 剧集 `ai-summary-accordion` 严格 `0 DOM`；登录态 UGC 默认折叠 0 请求；展开后摘要 `1.65` 行高 + 发丝线分段大纲 + `--accent-ink` 等宽时间戳胶囊（`320×640` `0px` 溢出、触控 `>= 44px`）；无总结/报错态平静诚实无红框。
- [ ] **Pillar 3**：未点击表情钮 `0` 请求；主评论框 & 楼中楼回复框均正常弹出 `BiliEmotePicker`（小黄脸 `32px` 6/7 列、大图 `44px` 4 列、颜文字胶囊、底部横向包切换条 `@click.stop` 不误关面板、破图回落 `[doge]`、断网无感降级 12 项快捷表情）；`320×640` 浮层严守 `[8px, 312px]` 零裁切零溢出、`Escape` 不误关外层抽屉。
- [ ] **工程卫生**：`check:ui-rules` PASS（含新增 `:global(:root` 规则）、0 越界 `box-sizing`、0 滚动 `backdrop-filter`、0 `contain: layout` 包裹弹层、0 `v-html`、全 5 视口 `overflowPx === 0`。
