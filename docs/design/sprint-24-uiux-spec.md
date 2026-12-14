# MiaoBili Sprint 24 UI/UX 视觉与交互工艺规约

- **关联 PRD**：`docs/product/sprint-24-prd.md`（分支 `sprint/24-bili-craft`）
- **遵循基线**：`docs/design/design-system-v3.md` · `docs/design/ui-craft-skill.md`（Design System v3.0 Obsidian Dark + Porcelain Light 双色北极星）
- **覆盖视口**：Desktop `1440×900` · Pad 横屏 `1138×710` · Pad 竖屏 `768×1024` · Phone `390×844` · 极限小屏 `320×640`（全部双主题验证）
- **放行门槛**：Gate 3 真 Chromium 实拍 Part A **8/8 PASS** + Part B **`>= 90 / 100`**

---

## 0. 全局不可妥协红线（汲取 Sprint 17–23 全部 Gate 3 血泪教训）

1. **零 `:global(:root)` / `:global(html)`**：Vue `<style scoped>` 中凡需区分暗色态，优先消费原生语义 Token（`--surface-1/2/3`、`--cta-bg`、`--accent-ink`、`--live`）；确需暗色覆写时仅允许裸写 `:root[data-appearance="dark"] .local-cls`，严禁套 `:global(...)`，并由构建产物 CSS 扫描兜底 `0` 裸泄漏。
2. **零滚动层 / 浮层 `backdrop-filter`**：所有滚动容器、横向轨道、卡片、`UiDrawer`、`UiPopover` 严禁 `backdrop-filter`（Android WebView 60fps 铁律）。
3. **零 `contain: layout` 与误伤 `content-visibility: auto`**：含 `UiPopover` / `UiSelect` / `VideoTile` 菜单的网格容器统一使用 **`contain: style`**，严禁 `contain: layout` 或未放行的 `content-visibility: auto` 劫持 `position: fixed` 包含块。
4. **零组件级 `box-sizing`**：仅保留在 `packages/ui/src/styles.css`（`check:ui-rules` 强门禁）。
5. **零封面贴纸 · 零闪烁霓虹 · 零新增主导航项**：所有 `16:9` 视频与直播缩略图 100% 纯摄影无角标；在播态禁止廉价脉冲/闪烁动画与大号 LIVE 贴纸；不新增顶栏/底栏主导航 Tab。
6. **防撑破与防误触铁律**：
   - 全部单列 Grid 必须显式写 `grid-template-columns: minmax(0, 1fr); min-width: 0;`；
   - 全部横向滚动轨道（搜索时间筛选、动态头像条、空间 6 Tab）必须挂 `data-no-pull-refresh="true"` + `overscroll-behavior-x: contain` + 隐藏原生滚动条；
   - 全部 `type="search"` 输入框必须屏蔽 `::-webkit-search-cancel-button`（杜绝 Chromium 双 `×`）；
   - `<= 600px` 或 `(pointer: coarse)` 下全部可点控件保持 **`min-height: 2.75rem`（44px）**。

---

## 1. Pillar 1 — 云端收藏夹服务端排序 + 搜索页发布时间服务端筛选

### 1.1 云端收藏夹排序栏（`CloudFavoritesView.vue`）

#### 显示条件与零冗余闸门
- **严格 `0 DOM` 条件**：`!model.authenticated || !model.selectedFolder || model.selectedFolder.mediaCount === 0 || !model.canSort`（未登录、无选中收藏夹、空夹或不支持 `/x/v3/fav/resource/list?order=...` 的非标准合集时，不渲染排序栏任何 DOM 节点）。
- **排序选项（与 B 站官方白名单 1:1 对齐）**：
  - `mtime`：`最近收藏`（默认）
  - `view`：`最多播放`
  - `pubtime`：`最新投稿`

#### 结构与视觉层次
- 在 `.detail-header` 下方将排序栏与既有 `.cloud-filter-row` 合并为统一控件行 `.cloud-controls-bar`（**桌面与平板 0 新增垂直行**）：
  - **桌面 `1440×900` & 平板横屏 `1138×710`**：单行弹性排布（`display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.65rem 1rem; min-width: 0;`）— 左侧为无边框 `EditorialTabs`（`variant="pill"`, `compact`, `borderless`, `data-testid="cloud-fav-sort"`），右侧为既有 `.cloud-filter-row`（`flex: 0 1 18rem; min-width: min(100%, 13rem);`）。
  - **平板竖屏 `768×1024`**：净宽 `~704px`，排序（`~236px`）+ 搜索（`~240px`）单行舒展不折行。
  - **手机 `390×844` & 极限小屏 `320×640`**：`flex-direction: column; align-items: stretch; gap: 0.55rem;` — 上行 `.cloud-filter-row`（`max-width: none; width: 100%;`），下行 `.cloud-sort-tabs` 左对齐单行呈现。

#### `320×640` 精确像素数学验证（可用内宽 `288px`，安全预算 `262px`）
| 项 | 文本宽 (`0.8125rem`) | 左右内边距 (`0.65rem × 2`) | 单项宽 |
|---|---:|---:|---:|
| `最近收藏` | `52px` | `20.8px` | `72.8px` |
| `最多播放` | `52px` | `20.8px` | `72.8px` |
| `最新投稿` | `52px` | `20.8px` | `72.8px` |
| **合计（含 `2 × 4px` 间距）** | — | — | **`226.4px <= 262px`（富余 `35.6px`，单行零折行、零截断、零溢出）** |

#### 双主题 Token 与细节约束
- **排序胶囊**：直接复用 `EditorialTabs` v3 `pill` 态（Light 激活 `--surface-1` + `--border-subtle` + `--shadow-sm`；Dark 激活 `--surface-3` `#272932` + `--border-strong`；未激活透明底 `--muted`，hover `--surface-hover`）。
- **防双 `×`**：补充 `.filter-input::-webkit-search-cancel-button { -webkit-appearance: none; display: none; }`。
- **状态连续性**：切换排序触发加载期间，保持排序栏常驻不闪退、不清空当前 `searchQuery`；切换收藏夹时复位回 `mtime`。
- **触控高度**：`@media (max-width: 600px), (pointer: coarse)` 下排序按钮保持 `min-height: 2.75rem`（`44px`）。

---

### 1.2 搜索页「发布时间」服务端筛选行（`SearchPageView.vue`）

#### 显示条件与零冗余闸门
- 置于既有 `v-else-if="!isIdle && model.activeTab === video"` 的 `.filter-panel` 内，**位于「时长」行之后、「分区」行之前**。
- 搜索空态（热搜/历史）及 `番剧 | 影视 | 直播 | UP 主` 四个非视频 Tab 严格 **`0 DOM`**。

#### 选项与像素对齐
- 标签列：`<span class="filter-label">时间</span>`（严格复用 `width: 2.25rem; font-size: 0.76rem; font-weight: 500; color: var(--muted);`，与 `排序` / `时长` / `分区` 垂直基准线完全对齐）。
- 选项组（`role="group" aria-label="发布时间" data-testid="search-pubtime-rail" data-no-pull-refresh="true"`）：
  - `all`：`全部时间`
  - `1d`：`一天内`
  - `7d`：`一周内`
  - `180d`：`半年内`
- 按钮样式：**100% 复用既有 `.filter-pill` / `.filter-pill.active`**（Light 激活 `--surface-2` `#ECEEF2` + `--ink`；Dark 激活 `--surface-3` `#272932` + `inset 0 0 0 1px var(--border-subtle)` + `--ink`，`min-height: 2rem` 桌面 / `2.5rem` 移动端）。

#### 5 视口精确像素核算
- 4 枚胶囊总宽（`0.8rem` 字号，`padding: 0 0.75rem`，`gap: 0.25rem`）：`75px + 62.4px + 62.4px + 62.4px + 12px = 274.2px`。
- **`1440×900` / `1138×710` / `768×1024` / `390×844`**：可用胶囊轨宽 `>= 290px`，4 枚单行 100% 完整展示零滚动。
- **`320×640`**：`.filter-panel` 内宽 `260.8px`，扣除 `时间` 标签 `36px` + 间距 `10.4px` 后胶囊轨宽 `214.4px`；沿用 `.filter-pills` 水平滑动并仅在 `@media (max-width: 420px)` 对 `.pubtime-pills` 补齐 `padding-right: 1.5rem` + 右侧柔渐隐遮罩（与 `.tid-pills` 同源）+ `overscroll-behavior-x: contain`，确保 `0px` 页面溢出、无字符硬裁。
- **重置联动**：`pubtimeRange !== all` 纳入 `model.hasActiveFilters`，激活时「分区」行末尾既有 `重置筛选` 按钮同步出现，一键复位全部 4 维筛选。

---

## 2. Pillar 2 — 动态页「正在直播」横向发现条 + 直播间「在播关注」快捷切房抽屉

### 2.1 动态页 `/following` 在播关注发现条（`FollowingPageView.vue`）

#### 显示条件与零冗余闸门
- **严格 `0 DOM` 条件**：`!model.authenticated || model.liveUsers.length === 0` 时，不渲染 `.up-live-group` 与 `.up-strip-divider` 任何 DOM；`following-header` 显示条件升级为 `v-if="model.ups.length || model.liveUsers.length"`（支持仅有人开播、暂无常看动态 UP 的边界）。

#### 结构、分组与语义无障碍设计
- 复用既有横向滚动轨 `.up-strip`（显式声明 **`data-no-pull-refresh="true"`**、`overscroll-behavior-x: contain`、`scrollbar-width: none`），内部按清晰语义分为两段，**在播主播排在最前**：
  1. **在播导航组**（`<div v-if="model.liveUsers.length" class="up-live-group" role="group" aria-label="正在直播的关注主播" data-testid="following-live-strip">`）：
     - 每项为普通导航按钮 `.up-chip.is-live-anchor`（`type="button"`，`data-testid="following-live-item"`，`aria-label="进入 ${up.name} 的直播间：${up.title}"`），点击直达 `/live/${up.roomId}`；
     - 避免把导航按钮混入 `role="tablist"` 内部，守住 ARIA 角色规范。
  2. **极细竖向分割线**（`<span v-if="model.liveUsers.length && model.ups.length" class="up-strip-divider" aria-hidden="true" data-testid="following-live-divider" />`）：
     - `width: 1px; height: 2.5rem; margin: 0.35rem 0.1rem 0; flex-shrink: 0; background: var(--border-subtle);`（与 `48px` 头像中心视觉对齐，克制不抢戏）。
  3. **既有动态筛选 Tab 组**（`<div v-if="model.ups.length" class="up-filter-group" role="tablist" aria-label="关注 UP 主筛选">`）：
     - 完整保留 `全部` + `model.ups` 既有逻辑与样式。

#### 在播头像克制视觉工艺（严禁闪烁霓虹 & 严禁大号 LIVE 贴纸）
- **头像尺寸**：与既有 `.up-avatar` 完全同尺寸（桌面/平板 `3rem × 3rem` / `48px`；`<= 600px` `2.75rem × 2.75rem` / `44px`）。
- **克制描边环**：
  ```css
  .up-chip.is-live-anchor .up-avatar {
    border: 2px solid var(--bg-canvas);
    box-shadow: 0 0 0 2px var(--accent);
  }
  ```
  与动态筛选选中态（`var(--cta-bg)` 冷静单色环）形成克制且一目了然的区分；**0 脉冲动画、0 阴影外发光**。
- **静谧右下角小圆点**（`.up-live-dot`，与右上角 `8px` 动态更新点 `.up-dot` 空间互斥）：
  ```css
  .up-live-dot {
    position: absolute;
    right: -1px;
    bottom: -1px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--live);
    border: 2px solid var(--bg-canvas);
  }
  ```
- **文案排版**：头像下方 `.up-name` 展示 UP 昵称（`0.74rem`，单行省略，`color: var(--ink)`），下方极简副标 `.up-live-sub` 显示 `直播中`（`0.66rem`，`line-height: 1.2`，`color: var(--accent-ink)`，`font-weight: 500`，**无底色胶囊、无背景贴纸**）。
- **`320×640` 滑动体验**：单卡最小宽 `4rem`（`64px`），整体 `.up-chip` 高度 `>= 72px`，`320px` 净宽内同时露出 3.6–4 位头像与极细分隔线，横向顺滑拖拽零溢流。

---

### 2.2 直播间顶栏按钮与「在播关注」快捷切房抽屉（`LiveRoomView.vue`）

#### 顶栏触发按钮（`.room-topbar`）
- **严格 `0 DOM` 条件**：`v-if="!model.fullscreen && model.authenticated"`（全屏态与游客态严格 **0 DOM & 0 请求**）。
- **布局与防挤压数学**：
  - `.room-topbar` 保持 `display: flex; align-items: center; gap: 0.5rem; min-width: 0;`；
  - `.room-topbar-title` 补齐 `flex: 1 1 auto; min-width: 0;` 确保直播间长标题优先优雅省略；
  - 右侧新增 1 枚轻质胶囊按钮 `.room-followed-btn`（`type="button"`，`data-testid="live-followed-switcher"`，`aria-label="在播关注"`）：
    - 内含 `<Radio class="room-followed-icon" aria-hidden="true" />`（`15px`）+ `<span>在播关注</span>`；
    - 样式：`display: inline-flex; align-items: center; gap: 0.35rem; flex-shrink: 0; min-height: 2.25rem; padding: 0 0.75rem; border: 1px solid var(--border-subtle); border-radius: var(--radius-pill, 999px); background: transparent; color: var(--ink-secondary); font-size: var(--text-meta, 0.8125rem); font-weight: 500; white-space: nowrap;`；
    - Hover：`background: var(--surface-2); border-color: var(--border-strong); color: var(--ink);`；
    - **`<= 600px` / `(pointer: coarse)` 触控与 `320×640` 预算**：`min-height: 2.75rem`（`44px`），`padding: 0 0.65rem`，`font-size: 0.78rem`（宽约 `88px`）。在 `320×640`（顶栏净宽 `288px`）下：`返回(44px) + gap(8px) + 标题(140px) + gap(8px) + 在播关注(88px) = 288px`，标题完整可读、按钮不折行零溢出。

#### 快捷切房抽屉（复用 `UiDrawer`，`data-testid="live-followed-drawer"`）
- **容器自适应（零新增弹层框架，零 `backdrop-filter`）**：
  - **Desktop `1440×900` & Pad `1138×710` / `768×1024`**：右侧滑出抽屉（`width: min(22.5rem, 90vw)` 即桌面 `360px`），`background: var(--surface-1)`，左侧 `1px solid var(--border-subtle)`，阴影 `var(--shadow-lg)`。
  - **Phone `390×844` & `320×640`（`<= 600px`）**：继承 `UiDrawer` 底部 Bottom Sheet（`width: 100%; height: 82dvh; border-radius: 16px 16px 0 0; padding-bottom: env(safe-area-inset-bottom, 0px)`）。
- **单一标题栏（守住 0 重复标题铁律）**：
  - 仅在 `UiDrawer` 顶栏显示唯一标题 `在播关注`；右侧紧邻关闭按钮放置 1 枚轻质刷新图标钮 `<RefreshCw />`（`aria-label="刷新在播关注"`，`data-testid="live-followed-refresh"`，`min-width: 2.25rem; min-height: 2.25rem`，移动端 `2.75rem`；刷新态图标缓旋并遵守 `prefers-reduced-motion`）。
- **在播列表行工艺（`.followed-live-row`，`data-testid="live-followed-row"`）**：
  - 网格结构：`display: grid; grid-template-columns: 6.25rem minmax(0, 1fr); gap: 0.75rem; align-items: center; width: 100%; min-height: 4rem; padding: 0.55rem 0.65rem; border: 1px solid transparent; border-radius: var(--radius-md, 12px); text-align: left; background: transparent; cursor: pointer;`（`64px >= 56px` 舒适触控行高）。
  - `@media (max-width: 360px)`（`320×640` 抽屉内宽 `~288px`）：收紧为 `grid-template-columns: 5.5rem minmax(0, 1fr); gap: 0.6rem; padding: 0.5rem;` → 缩略图 `88px × 49.5px` + 右侧正文 **`174px`**，单行可容 12–13 个汉字，绝不挤碎文字。
  - **纯净 `16:9` 缩略图（`.followed-live-thumb`）**：`aspect-ratio: 16 / 9; border-radius: 8px; overflow: hidden; background: var(--surface-2); box-shadow: inset 0 0 0 1px var(--border-inner);` — **封面零贴纸、零叠字**；缺图时优雅回落主播首字母或柔和占位图标。
  - **右侧 3 阶信息排版（`.followed-live-meta`，`min-width: 0`）**：
    1. **首行**（`display: flex; align-items: center; justify-content: space-between; gap: 0.4rem;`）：主播名（`0.84rem; font-weight: 600; color: var(--ink);` 单行省略）+ 仅当前房间显示静音小胶囊 `当前播放`（`0.68rem; padding: 0.1rem 0.45rem; border-radius: 999px; background: var(--surface-3); color: var(--muted); border: 1px solid var(--border-subtle); flex-shrink: 0;`）。
    2. **次行**：直播间标题（`0.78rem; color: var(--ink-secondary); line-height: 1.35;` 单行省略）。
    3. **底行**：`6px` 静态 `var(--live)` 圆点 + 分区名（如有）+ `·` + `tabular-nums` 在线人气（`0.72rem; color: var(--muted);` 单行省略）。
  - **交互与当前房状态**：
    - 非当前房：Hover `background: var(--surface-hover)`；Active `opacity: 0.8`；点击立即关闭抽屉并切房 `/live/${item.roomId}`。
    - 当前房（`.is-current`）：`background: var(--surface-2); border-color: var(--border-subtle); cursor: default;` + `disabled` / `aria-current="page"`，阻断重复点击且在深色（`#1F2128` 浮于 `#16171C`）与浅色（`#ECEEF2` 浮于 `#FFFFFF`）下均层次清晰。
- **四态精确规范（懒加载：点击抽屉前 `0` 请求）**：
  - **Loading**：5 行结构镜像骨架（`6.25rem × 3.5rem` 圆角 `8px` `<UiSkeleton />` + 2 行文本骨架）。
  - **Empty**（`data-testid="live-followed-empty"`）：居中安静空态卡片，主文案 `暂无关注的 UP 主正在直播`（`--ink-secondary`），辅文案 `关注的主播开播后会显示在这里`（`--muted`）。
  - **Error**（`data-testid="live-followed-error"`）：`humanizeAppError` 柔和中文错误文案 + 次级 `<UiButton>` `重试`（严禁刺眼主色大砖块）。

---

## 3. Pillar 3 — 空间页「投币 | 点赞」官方 Tab（`SpacePageView.vue`）

### 3.1 6-Tab 横向 `EditorialTabs` 扩展与 5 视口精确像素数学

- **标签顺序**：`投稿 | 合集 | 收藏 | 动态 | 投币 | 点赞`（6 项等重 2 字纯中文标签，沿用 `EditorialTabs` `variant="pill" borderless`）。
- **5 视口宽度与交互核算**：
  | 视口 | 可用内容宽 | 6 Tab 样式规则 | 实测总宽 | 视觉表现 |
  |---|---:|---|---:|---|
  | `1440×900` | `>= 1088px` | 默认（`padding: 0 0.85rem; gap: 0.35rem`） | `359px` | 单行舒展，0 滚动 |
  | `1138×710` | `~1050px` | 默认 | `359px` | 单行舒展，0 滚动 |
  | `768×1024` | `~704px` | 默认 | `359px` | 单行舒展，0 滚动 |
  | `390×844` | `358px` | `<= 600px`: `padding: 0 0.65rem; gap: 0.25rem; min-height: 2.75rem` | **`312.8px`** | **6 项全量一屏可见，0 滚动、0 截断！** |
  | `320×640` | `288px` | `<= 380px`: `padding: 0 0.6rem; gap: 0.2rem; min-height: 2.75rem` + 右侧 `1.5rem` 柔渐隐遮罩 | `296px`（可横滑） | **单行顺滑横滑、0px 整页溢流、44px 触控不降级** |

- **必补 3 项工艺修正（`SpacePageView.vue`）**：
  1. 在 `.space-primary-tabs-wrap` 挂 **`data-no-pull-refresh="true"`**，内部 `:deep(.editorial-tabs)` 补齐 `overscroll-behavior-x: contain;`，杜绝手机横滑 Tab 误触发下拉刷新；
  2. 仅在 `@media (max-width: 380px)` 为 `.space-primary-tabs-wrap :deep(.editorial-tabs.is-pill)` 添加右侧渐隐遮罩（`padding-right: 1.5rem; -webkit-mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.5rem), transparent 100%); mask-image: ...`），防止 `320px` 最右侧标签生硬截断半字；
  3. **移除**旧 `@media (max-width: 360px)` 中把 `.editorial-tab` 压低到 `min-height: 2.25rem` 的规则，全移动视口统一守住 **`min-height: 2.75rem`（44px）**。

### 3.2 「投币」与「点赞」内容区工艺规范

- **列表容器（Ready）**：
  - 100% 复用既有 `.space-grid`（`contain: style`，严禁 `contain: layout`！）与 `<VideoTile>`（纯摄影 `16:9` 封面、`12px` 圆角、`0` 贴纸，完整继承 `···` 快捷菜单与 `blocklistStore` 屏蔽过滤）。
  - **元信息差异**：`投币` / `点赞` 列表内每条视频可能来自其他创作者，卡片副标题优先展示**原作者昵称 + 播放数**（复用 `VideoTile` 标准展示，不隐去作者名）。
- **Loading 骨架**：复用 8 格 `.space-grid` `<UiSkeleton cover />` + `<UiSkeleton :lines="2" />`（与「投稿」Tab 100% 一致；严禁在进入空间默认「投稿」态时发起任何 `coinedVideos`/`likedVideos` 请求）。
- **隐私隐藏态（`status === privacy`，对应 B 站 `53013 / 53014 / 53015`）**：
  - **100% 复用既有 `.space-fav-privacy-card`（可提炼共享类名 `.space-privacy-card`）**：`width: min(100%, 24rem); margin: 1.5rem auto; padding: 2rem 1.25rem; border-radius: var(--radius-lg, 16px); background: var(--surface-1); border: 1px solid var(--border-subtle); box-shadow: var(--shadow-sm);` + 居中 `22px` `<Lock />` 静音图标。
  - 严禁报红框、严禁展示无效「重试」按钮！文案规范：
    - `投币`（`data-testid="space-coins-privacy"`）：标题 `该用户已隐藏最近投币的视频` · 副文 `受对方空间隐私设置保护`
    - `点赞`（`data-testid="space-likes-privacy"`）：标题 `该用户已隐藏最近点赞的视频` · 副文 `受对方空间隐私设置保护`
- **未登录引导态（`requiresLogin === true`，对应 `-101`）**：
  - 同源 `.space-privacy-card` 卡片容器 + 居中 `<Lock />` 图标 + 安静主文案（`登录后可查看最近投币的视频` / `登录后可查看最近点赞的视频`）+ 1 枚柔和胶囊 `<UiButton class="primary">` `去登录`（`data-testid="space-coins-login"` / `space-likes-login`）。
- **空态（`status === empty`）**：
  - 复用 `.empty-state` 安静单行文案：
    - 本人空间（`isSelf`）：`你近期还没有投币记录` / `你近期还没有点赞记录`
    - 他人空间：`暂无公开的最近投币视频` / `暂无公开的最近点赞视频`
- **网络异常态（`status === error`）**：
  - 复用 `.videos-error`（`role="alert"`），经 `humanizeAppError` 中文化提示 + 次级 `<UiButton>` `重试`。

---

## 4. `data-testid` 契约与 Gate 3 视觉验收检查表

### 4.1 必备 `data-testid` 清单
| 支柱 | 元素 | `data-testid` |
|---|---|---|
| Pillar 1 | 云端收藏夹排序分段 | `cloud-fav-sort` |
| Pillar 1 | 搜索页发布时间筛选轨 / 单项 | `search-pubtime-rail` / `search-pubtime-pill` |
| Pillar 2 | 动态页在播组 / 单项 / 竖向分割线 | `following-live-strip` / `following-live-item` / `following-live-divider` |
| Pillar 2 | 直播间顶栏切房钮 / 抽屉 / 刷新 / 行 / 空态 / 错误 | `live-followed-switcher` / `live-followed-drawer` / `live-followed-refresh` / `live-followed-row` / `live-followed-empty` / `live-followed-error` |
| Pillar 3 | 空间页投币与点赞 列表/隐私/空态/登录 | `space-coins-grid` / `space-coins-privacy` / `space-coins-empty` / `space-coins-login`；`space-likes-grid` / `space-likes-privacy` / `space-likes-empty` / `space-likes-login` |

### 4.2 Gate 3 真 Chromium 实拍硬红线
- [ ] **5 视口 × 双主题零横向溢出**：`1440×900` / `1138×710` / `768×1024` / `390×844` / `320×640` 全部 `overflowPx === 0`；
- [ ] **零 CSS 规则违规**：`npm run check:ui-rules` PASS + `dist/assets/*.css` `0` 裸 `:root[data-appearance=...]` 泄漏 + `0` `backdrop-filter` + `0` `contain: layout` 包裹浮层；
- [ ] **零多余 DOM**：非视频 Tab 无时间筛选、未登录/无人开播动态页无直播组与分隔线、游客/全屏直播间无「在播关注」按钮、进入空间默认 `0` 次 `coinedVideos`/`likedVideos` 请求；
- [ ] **零低质装饰**：`0` 封面角标贴纸、`0` 闪烁/脉冲直播动画、`0` 双搜索 `×`、`0` 隐私态红字报错；
- [ ] **触控与对比度**：移动端 `>= 44px` 触控高度、抽屉直播项 `>= 56px`、正文与次级文本满足 WCAG AA，终审总分 **`>= 90 / 100`**。
