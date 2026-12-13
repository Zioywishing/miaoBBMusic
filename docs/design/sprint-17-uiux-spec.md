# MiaoBili Sprint 17 UI/UX 工艺与视觉规格（Design System v3.0）

- **适用分支**：`sprint/17-bili-core-next`
- **基准规范**：`docs/design/ui-craft-skill.md`、`docs/design/design-system-v3.md`、`packages/ui/src/tokens.css`
- **产品需求来源**：`docs/product/sprint-17-prd.md`
- **验收基准**：三端五档视口（Desktop `1440×900`、Pad `1138×710` & `710×1138`、Phone `390×844` & `320×640`）× 双主题（Obsidian Dark `#0E0F12` / Porcelain Light `#F6F7F9`），视觉终审 **`>= 90 / 100`** 且 **Part A 8/8 零违例**。

---

## 0. 全局基线、双色 Token 与 `320×640` 像素净宽数学铁律

### 0.1 双主题 4 阶表面色阶与语义克制约束（锁定 `packages/ui/src/tokens.css`）

| 层级 / 语义 | Obsidian Dark (`[data-appearance="dark"]`) | Porcelain Light (`:root`) | Sprint 17 落位组件 |
| :--- | :--- | :--- | :--- |
| **Canvas (`--bg-canvas`)** | `#0E0F12` | `#F6F7F9` | `PageFrame` 页面底布 |
| **Surface-1 (`--surface-1`)** | `#16171C` | `#FFFFFF` + `--shadow-sm` | 暂停历史提示条、`SpaceRelationsDrawer` 抽屉底面、隐私/空态/登录卡 |
| **Surface-2 (`--surface-2`)** | `#1F2128` | `#ECEEF2` | 服务端搜索框（`10px` 圆角）、直播分区未选胶囊、`已关注 / 互相关注` 胶囊、骨架占位 |
| **Surface-3 (`--surface-3`)** | `#272932` + `--shadow-md` | `#FFFFFF` + `--shadow-md` | 云端历史 `···` 浮层、清空历史确认 `UiDialog`、直播历史 `···` 删除浮层 |
| **Primary CTA (`--cta-bg` / `--cta-ink`)** | `#EDEEF0` / `#0E0F12` | `#181A1F` / `#FFFFFF` | 直播分区激活胶囊、抽屉「关注」胶囊、登录/重试主胶囊（**严禁暗色纯白 `#FFFFFF` 硬方砖**） |
| **Live Accent (`--live` / `--live-soft`)** | `#FB5A7A` / `rgba(251,90,122,0.14)` | `#DC3545` / `rgba(220,53,69,0.10)` | **仅限 `6px–7px` 直播圆点**（`SearchLiveCard`、`CloudHistoryView` 直播记录） |
| **Danger Accent (`--danger` / `--danger-soft`)** | `#F07A74` / `rgba(240,122,116,0.13)` | `#C53932` / `rgba(197,57,50,0.09)` | `···` 菜单「清空云端历史」、确认弹窗 `.ui-button.danger`（**严禁高饱和纯红大色块**） |
| **内描边 (`--border-inner`)** | `rgba(255,255,255,0.08)` | `rgba(15,23,42,0.08)` | 所有 `16:9` 直播/视频/PGC 封面 `::after` 1px 内发光线 |

### 0.2 `320×640` 极限窄屏净宽数学基准（`W_avail = 262px`）

基于 `PageFrame.vue` `@media (max-width: 480px)`（左右内边距各 `0.875rem = 14px`）与 `scrollbar-gutter: stable both-edges`（桌面/Playwright Chromium 两侧共占位 `30px`）：

- **Playwright Chromium `320×640` 实测最窄内容净宽**：`320 - 28 - 30 =` **`262px`**（`left: 29px .. right: 291px`）；
- **Android 叠层滚动条 `320×640` 净宽**：`320 - 28 = 292px`；
- **`UiDrawer` `320×640` 内部净宽**（`ModalDialog.vue` `.modal-body` 左右内边距各 `1.25rem = 20px`）：`320 - 40 =` **`280px`**。

> **设计硬纪律**：Sprint 17 所有窄屏水平排布与 Tab 预算，**一律以最恶劣的 `262px`（页面内）与 `280px`（抽屉内）为绝对红线验算**，确保在桌面 Chromium 自动化实拍与真机 Android WebView 双双达成 `truncated === false` 且 `document.documentElement.scrollWidth === 320`！

### 0.3 防 320px 撑破红线：CSS Grid 强制 `minmax(0, 1fr)` 清单

汲取 Sprint 16 `05-search-b23-error` 的 P0 教训：**凡包含横向滚动条（如直播分区条）、长文本、或自适应工具条的单列 `display: grid` 祖先，必须显式声明 `grid-template-columns: minmax(0, 1fr); min-width: 0;`**，否则隐式 `auto` 轨道会按 `min-content` 撑爆 `262px` 视口！

Sprint 17 必须逐一加固以下容器：
1. `apps/web/src/pages/history/index.vue` → `.history-shell`
2. `apps/web/src/pages/history/components/CloudHistoryView.vue` → `.cloud-history-page`、`.cloud-history-content`、`.history-groups`、`.history-group`
3. `apps/web/src/pages/live/components/LivePageView.vue` → `.live-content`（**极其关键**：其子元素 `.live-area-rail` 是横向滚动条，若 `.live-content` 缺少 `grid-template-columns: minmax(0, 1fr)`，分区条会直接把整页撑宽至 `700px+`！）
4. `apps/web/src/pages/search/components/SearchPageView.vue` → 保持 `.search-position` 与 `.search-content` 的 `grid-template-columns: minmax(0, 1fr); min-width: 0;`
5. `apps/web/src/pages/space/components/SpaceRelationsDrawer.vue` → `.relations-drawer-body`、`.relation-list`

### 0.4 Chromium 原生蓝色 `×` 消除通则（所有 `type="search"` 输入框强制生效）

`CloudHistoryView.vue` 与 `SpaceRelationsDrawer.vue` 的 `Surface-2` 搜索框均自带语义 `<X />` 清空按钮，**必须隐藏浏览器自带的蓝色原生清除叉号**，避免双 `×` 叠影：

```css
.server-search-field :deep(input[type="search"]::-webkit-search-decoration),
.server-search-field :deep(input[type="search"]::-webkit-search-cancel-button),
.server-search-field :deep(input[type="search"]::-webkit-search-results-button),
.server-search-field :deep(input[type="search"]::-webkit-search-results-decoration) {
  -webkit-appearance: none;
  appearance: none;
  display: none;
}
```

---

## 一、Pillar 1：云端历史全类型管理（`CloudHistoryView.vue`）

### 1.1 顶部工具区 `320×640`（`262px`）精确像素验算与标签锁定

#### 为什么必须锁定 2 字短标签？
在 `320×640` 窄屏下，工具区第一行承载「4 个类型 Tab + 右侧 `···` 菜单按钮」：
- 右侧 `···` `UiIconButton` 在 `@media (max-width: 600px)` 为触屏友好热区 `40px`（`2.5rem`，外扩点击区 `44px`），加间距 `8px`（`0.5rem`），占用 **`48px`**；
- 留给左侧 4 个类型 Tab 的最大净宽 = `262 - 48 =` **`214px`**。

对比两种文案方案在 `<= 360px`（`font-size: 0.75rem = 12px`、1px 描边每项占 `2px`）下的真实像素占用：

| 方案 | 标签序列 | 字数与文字宽 (`12px`) | 单侧内边距 / 项间距 | 4 Tab 总宽 | + `···` 钮 (`48px`) | 余量 (`262px` 基准) | 结论 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **锁定方案 A（推荐）** | `全部 \| 视频 \| 番剧 \| 直播` | `8` 字 = `96px` | `padding: 0 0.5rem` (`8px`) / `gap: 0.15rem` (`2.4px`) | `4×(24+16+2) + 3×2.4 =` **`175.2px`** | **`223.2px`** | **`+38.8px`（极宽裕）** | **视觉韵律完全对称，零截断零折行** |
| 兼容兜底 B（若 PRD 坚持 4 字） | `全部 \| 视频 \| 番剧影视 \| 直播` | `10` 字 = `120px` | `padding: 0 0.35rem` (`5.6px`) / `gap: 0.125rem` (`2px`) | `3×37.2 + 61.2 + 6 =` **`178.8px`** | **`226.8px`** | `+35.2px`（宽度不均） | 可用但不及 A 优雅 |

> **Design Director 最终定稿**：
> - 类型 Tab 标签统一采用 B 站历史原生 2 字短节奏：**`全部` / `视频` / `番剧` / `直播`**（其中 `番剧` 项设置 `aria-label="番剧与影视"`，语义完整涵盖番剧、国创、纪录片、电影等全 PGC 类型）。
> - 若前端必须使用 `番剧影视`，则 `@media (max-width: 360px)` 必须改用上表方案 B 的 `padding: 0 0.35rem; gap: 0.125rem; font-size: 0.75rem; min-width: max-content;`。无论 A 或 B，**均严禁在 `.editorial-tab` 上使用 `min-width: 0` 强压文字出省略号！**

### 1.2 顶部工具区双端响应式结构（`.cloud-toolbar`）

- **Desktop / Pad 横屏（`> 750px`）—— 单行一体工具栏**：
  - `display: flex; align-items: center; justify-content: space-between; gap: 0.75rem; min-width: 0;`
  - 左侧：4 类型 `EditorialTabs`（`variant="pill" compact`）；
  - 右侧聚类（`.cloud-toolbar-actions`，`display: flex; align-items: center; gap: 0.5rem; flex-shrink: 0;`）：
    - `Surface-2` 服务端搜索框（`width: 15rem` / `240px`，聚焦时边框加深至 `var(--border-strong)`，不跳变宽度）；
    - 单个 `···` `UiIconButton`（`36×36px`，`border-radius: var(--radius-pill)`，背景 `var(--surface-2)` + `1px solid var(--border-subtle)`，`aria-label="云端历史管理"`）。
- **Pad 竖屏 / 手机（`<= 750px`）—— 整洁两行堆叠**：
  - 使用 CSS Grid（`display: grid; grid-template-columns: minmax(0, 1fr); gap: 0.625rem;`）：
    - **第 1 行（`.cloud-toolbar-row`）**：`display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; min-width: 0;` → 左放 4 类型 Tab、右放 `···` 按钮；
    - **第 2 行（`.server-search-field`）**：`width: 100%; min-width: 0;` → 全宽 `Surface-2` 圆角 `10px` 服务端搜索框（在 `320×640` 精准铺满 `262px`）。

```css
/* CloudHistoryView.vue — 顶部工具栏精确 CSS */
.cloud-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.75rem;
  min-width: 0;
}

.cloud-toolbar-primary {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  min-width: 0;
  flex: 1 1 auto;
}

.cloud-type-tabs :deep(.editorial-tabs.is-pill) {
  gap: 0.25rem;
}

.cloud-type-tabs :deep(.editorial-tabs.is-pill .editorial-tab) {
  min-width: max-content;
  flex-shrink: 0;
}

/* 服务端搜索框（Design System v3.0 Surface-2 圆角 10px，严禁裸下划线） */
.server-search-field {
  position: relative;
  display: flex;
  align-items: center;
  gap: 0.45rem;
  width: 15rem;
  min-width: 0;
  min-height: 2.25rem;
  padding: 0 0.5rem 0 0.75rem;
  border-radius: var(--radius-sm, 10px);
  border: 1px solid var(--border-subtle);
  background: var(--surface-2);
  transition: border-color var(--motion-duration) var(--motion-easing), background var(--motion-duration) var(--motion-easing);
}

.server-search-field:focus-within {
  border-color: var(--border-strong);
  background: var(--surface-1);
}

.server-search-icon {
  width: 0.9375rem;
  height: 0.9375rem;
  color: var(--muted);
  flex-shrink: 0;
}

.server-search-input {
  flex: 1 1 auto;
  min-width: 0;
  width: 100%;
  min-height: 2.125rem;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: var(--text-meta, 0.8125rem);
  outline: none;
}

.server-search-input::placeholder {
  color: var(--ink-tertiary);
}

.server-search-clear {
  width: 1.75rem;
  height: 1.75rem;
  min-width: 1.75rem;
  min-height: 1.75rem;
  padding: 0;
  flex-shrink: 0;
  color: var(--muted);
}

.cloud-more-btn {
  width: 2.25rem;
  height: 2.25rem;
  min-width: 2.25rem;
  min-height: 2.25rem;
  border-radius: var(--radius-pill, 999px);
  border: 1px solid var(--border-subtle);
  background: var(--surface-2);
  color: var(--ink-secondary);
  flex-shrink: 0;
}

.cloud-more-btn:hover {
  background: var(--surface-hover);
  border-color: var(--border-strong);
  color: var(--ink);
}

@media (max-width: 750px) {
  .cloud-toolbar {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.625rem;
  }
  .server-search-field {
    width: 100%;
    min-height: 2.5rem;
  }
  .server-search-input {
    font-size: 0.875rem; /* 防止移动端 Safari/WebView 聚焦缩放且保证易读 */
  }
  .cloud-more-btn {
    width: 2.5rem;
    height: 2.5rem;
    min-width: 2.5rem;
    min-height: 2.5rem;
  }
}

@media (max-width: 420px) {
  .cloud-type-tabs :deep(.editorial-tabs.is-pill) {
    gap: 0.15rem;
  }
  .cloud-type-tabs :deep(.editorial-tabs.is-pill .editorial-tab) {
    min-width: max-content;
    padding: 0 0.55rem;
    font-size: 0.78rem;
    min-height: 2.25rem;
  }
}

@media (max-width: 360px) {
  .cloud-type-tabs :deep(.editorial-tabs.is-pill) {
    gap: 0.15rem;
  }
  .cloud-type-tabs :deep(.editorial-tabs.is-pill .editorial-tab) {
    min-width: max-content;
    padding: 0 0.5rem;
    font-size: 0.75rem;
    min-height: 2.25rem;
  }
}
```

> **提示**：为了实现桌面端「左 4 Tab | 右 搜索框 + `···`」与移动端「第 1 行 4 Tab + `···` | 第 2 行 全宽搜索框」，推荐用 CSS Grid 命名区域（`grid-template-areas: "tabs search more"` 桌面端 → `grid-template-areas: "tabs more" "search search"` `<= 750px`），**仅 1 份 DOM、零重复渲染、焦点不丢失**！

```css
/* 单份 DOM 命名 Grid 区域（最干净实现） */
.cloud-toolbar {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto auto;
  grid-template-areas: "tabs search more";
  align-items: center;
  gap: 0.625rem;
  min-width: 0;
}
.cloud-type-tabs { grid-area: tabs; min-width: 0; }
.server-search-field { grid-area: search; }
.cloud-more-wrap { grid-area: more; flex-shrink: 0; }

@media (max-width: 750px) {
  .cloud-toolbar {
    grid-template-columns: minmax(0, 1fr) auto;
    grid-template-areas:
      "tabs more"
      "search search";
    gap: 0.625rem 0.5rem;
  }
}
```

### 1.3 `···` 管理浮层（`UiPopover`）与清空二次确认弹窗（`UiDialog`）

1. **`···` `UiPopover`（`Surface-3`，`width: min(15.5rem, calc(100vw - 2rem))`，`padding: 0.45rem`，`border-radius: var(--radius-md, 12px)`）**：
   - **第 1 行 — 暂停开关行（`.cloud-menu-switch-row`）**：
     - `display: flex; align-items: center; justify-content: space-between; gap: 0.75rem; padding: 0.55rem 0.65rem; border-radius: var(--radius-xs, 6px);`
     - 左侧文案组：主标题 `暂停记录云端历史`（`0.8125rem`，`font-weight: 500`，`var(--ink)`）+ 极简副说明 `开启后不再同步新播放`（`0.72rem`，`var(--muted)`）；
     - 右侧：`UiSwitch`（绑定 `model.shadow`，禁用态 `shadowPending`，切换失败自动回滚）。
   - **分隔细线**：`height: 1px; margin: 0.35rem 0.3rem; background: var(--border-subtle);`
   - **第 2 行 — 清空云端历史危险操作（`.cloud-menu-danger-item`）**：
     - `<button type="button">` 满宽对齐：`min-height: 2.375rem; padding: 0.45rem 0.65rem; border-radius: var(--radius-xs, 6px); display: flex; align-items: center; gap: 0.55rem;`
     - 文字与 `<Trash2 />`（`15px`）：`color: var(--danger); background: transparent;`，hover：`background: var(--danger-soft);`。
     - 点击后先关闭 `UiPopover`，再打开 `UiDialog`。

2. **暂停状态提示条（`.shadow-paused-banner`，仅 `v-if="model.shadow"` 渲染）**：
   - `display: flex; align-items: center; justify-content: space-between; gap: 0.75rem; padding: 0.625rem 0.9rem; border-radius: var(--radius-md, 12px); background: var(--surface-1); border: 1px solid var(--border-subtle); box-shadow: var(--shadow-sm);`
   - 左侧：`<PauseCircle />`（`16px`，`var(--muted)`）+ `已暂停记录 B 站云端观看历史`（`0.8125rem`，`var(--ink-secondary)`）；
   - 右侧：轻量胶囊 `UiButton` `恢复记录`（`min-height: 2rem; padding: 0 0.8rem; font-size: 0.75rem; border-radius: var(--radius-pill); background: var(--surface-2); color: var(--ink); flex-shrink: 0;`）。
   - `<= 360px` 适配：`padding: 0.55rem 0.75rem; gap: 0.5rem;` 保证文案最多 2 行，右侧按钮绝不换行挤出视口。

3. **清空云端历史强确认弹窗（`UiDialog`，`title="清空 B 站云端历史"`）**：
   - 正文（`0.875rem`，`line-height: 1.6`，`color: var(--ink-secondary)`）：
     `确定永久清空你 B 站账号下的全部云端观看历史吗？此操作将同步至 B 站且不可撤销。`
   - 底部按钮行（`display: flex; justify-content: flex-end; gap: 0.625rem; margin-top: 1.25rem;`）：
     - 左侧：`UiButton` **`取消`**（**强制默认聚焦**：挂载后 `nextTick(() => cancelBtnRef.value?.focus())`，防止回车误清空！）；
     - 右侧：`UiButton class="danger"` **`确认清空`**（复用 `packages/ui/src/styles.css:72` `.ui-button.danger`：`color: var(--danger); background: var(--danger-soft);`，严禁刺眼高饱和纯红按钮！）。

### 1.4 三类云端历史卡片统一视觉规范（混合在 `.cloud-history-grid` 中）

| 历史类型 (`business`) | 复用 / 新增组件 | 封面工艺 | 副信息排版 (`#meta` / 副行) | 删除入口 |
| :--- | :--- | :--- | :--- | :--- |
| **`archive`（视频）** | 复用 `VideoTile` | `16:9` 纯摄影 `12px` 圆角（`<=600px` `8px`）、底边细进度条 | `{positionLabel} · {watchedTimeLabel}`（`tabular-nums`） | `VideoTile` 既有 `···` → `删除云端历史`（传 `item.kid`） |
| **`pgc`（番剧/影视）** | 复用 `VideoTile` | 同 `archive`；**封面零彩色角标 / 零 VIP 金标** | 若有 `showTitle` / 分集号：静音副行 `{showTitle} · {positionLabel} · {watchedTimeLabel}`（例：`第 3 集 · 看到 12:04 · 14:20`），若无分集则 `{badge} · {positionLabel}` | 同上 `···` → `删除云端历史`（传 `item.kid`） |
| **`live`（直播）** | `.live-history-card`（`CloudHistoryView` 内联或独立轻量组件） | `16:9` 纯摄影 `12px` 圆角（`<=600px` `8px`）+ `1px` `--border-inner` 内描边，**零封面叠字** | 标题（2 行截断，纯文本）+ 状态行：`[6px 圆点] 直播中`（`var(--live)` + `var(--live-soft)` 光晕）或 `[6px 静音圆点] 未开播`（`var(--ink-tertiary)` 55%）· `{authorName}` · `{watchedTimeLabel}` | 标题右侧齐平 `···` `UiIconButton`（对齐 `VideoTile` `.tile-menu-btn`）→ `UiPopover` 唯一项 `删除云端历史`（传 `item.kid`） |

**移动端（`<= 600px`）节奏强制对齐**：
`.live-history-card` 在 `@media (max-width: 600px)` 下**必须**切换为与 `VideoTile` 完全一致的横向紧凑行：
`display: grid; grid-template-columns: 7.5rem minmax(0, 1fr); gap: 0.75rem; align-items: start;`（封面 `120×67.5px`，`border-radius: var(--radius-xs, 8px)`），确保在「全部」Tab 中视频、番剧、直播卡片上下交错排列时，左图右文基线 100% 对齐！

### 1.5 搜索态、骨架屏与诚实空/错态
- **服务端搜索态**：输入关键词（防抖 `350ms` 或回车）进入搜索态，隐藏时间分组标题（`今天 / 昨天`），在结果顶部展示一行轻质状态行（`0.75rem`，`var(--muted)`）：`关键词“{keyword}”的云端历史结果` + 右侧可点 `清除搜索` 轻文本按钮；支持独立无限滚动分页。清空搜索框后 0 延迟切回原时间分组流。
- **搜索无结果**：`Surface-1` 圆角 `16px` 空态卡：`未找到与“{keyword}”相关的云端观看历史` + 轻量 `清除搜索` 胶囊。
- **搜索报错（严禁降级假本地过滤！）**：`Surface-1` 错误态卡（或已有列表顶部的 `--danger-soft` `.inline-banner`）：诚实展示服务端错误原因 + `重试` 胶囊。

---

## 二、Pillar 2：搜索 5 Tab + `SearchLiveCard` + 直播广场单行分区条

### 2.1 搜索 5 Tab（`视频 | 番剧 | 影视 | 直播 | UP 主`）`320×640` 精确像素验算

`SearchPageView.vue` 的 `SEARCH_TABS` 扩展为 5 项：
`{ value: video, label: 视频 }`, `{ value: bangumi, label: 番剧 }`, `{ value: ft, label: 影视 }`, `{ value: live, label: 直播 }`, `{ value: user, label: UP 主 }`。

#### 逐字像素验算（`320×640`，`W_avail = 262px`）
- 文本宽度（`font-size: 0.75rem = 12px`，兼容 Noto Sans CJK / PingFang SC）：
  - `视频` `24px` + `番剧` `24px` + `影视` `24px` + `直播` `24px` + `UP 主` `33px`（含空格与大写宽容）= **`129px`**；
- 5 项左右 `1px` 描边 = **`10px`**；
- `@media (max-width: 360px)` 设定 `padding: 0 0.45rem`（`7.2px × 10 = 72px`）、`gap: 0.125rem`（`2px × 4 = 8px`）；
- **精确总宽**：`129 + 10 + 72 + 8 =` **`219px` ≤ `262px`**（**富余 `+43px`**，由 `flex: 1 1 auto` 均匀呼吸分配，每项均获 `+8.6px` 舒展感！）。

#### 必须替换 `SearchPageView.vue:991-999` 的精确覆盖 CSS
> **注意**：原 `SearchPageView.vue:690`（`padding: 0 .9rem; font-size: .85rem;`）与 `L995`（`padding: 0 .65rem; font-size: .8125rem;`）在 5 Tab 下总宽达 `276.4px > 262px` 会触发横向溢流！**必须用更高特异性选择器 `.search-type-tabs :deep(.editorial-tabs.is-pill .editorial-tab)` 精确覆盖**：

```css
/* SearchPageView.vue — 5 Tab 三端零截断规则 */
@media (max-width: 420px) {
  .search-type-tabs :deep(.editorial-tabs.is-pill) {
    width: 100%;
    gap: 0.15rem;
  }
  .search-type-tabs :deep(.editorial-tabs.is-pill .editorial-tab) {
    flex: 1 1 auto;
    min-width: max-content;
    padding: 0 0.5rem;
    font-size: 0.78rem;
    min-height: 2.375rem;
  }
}

@media (max-width: 360px) {
  .search-type-tabs :deep(.editorial-tabs.is-pill) {
    width: 100%;
    gap: 0.125rem;
  }
  .search-type-tabs :deep(.editorial-tabs.is-pill .editorial-tab) {
    flex: 1 1 auto;
    min-width: max-content;
    padding: 0 0.45rem;
    font-size: 0.75rem;
    min-height: 2.375rem;
  }
}
```

### 2.2 `SearchLiveCard.vue` 视觉与排版工艺

与 `LivePageView.vue` `.live-card` 保持 100% 统一视觉基因，直接复用 `SearchPageView.vue` `.results` 网格（`repeat(auto-fill, minmax(15.5rem, 1fr))` 桌面 / `1fr` `<= 600px`）：

1. **封面区（`.live-search-cover`）**：
   - `aspect-ratio: 16 / 9`，`border-radius: var(--radius-md, 12px)`（`<= 600px` 紧凑横排为 `8px`），`background: var(--surface-2)`，内发光线 `::after { box-shadow: inset 0 0 0 1px var(--border-inner); }`；
   - **封面零叠字、零彩色贴纸**（仅允许桌面细指针 hover 封面轻缓 `scale(1.025)`，`240ms`）；
   - 图片加载失败优雅退化为 `var(--surface-2)` 静默底块（无破图图标）。
2. **文案区（`.live-search-caption`）**：
   - **直播间标题**：`font-size: var(--text-body, 0.875rem)`、`font-weight: 500`、`line-height: 1.45`、`-webkit-line-clamp: 2`、**纯文本 `{{ room.title }}`，严禁 `v-html`！**
   - **主播行（`.live-search-anchor`）**：
     - `18×18px` 圆形主播头像（`border-radius: 50%`，`1px solid var(--border-subtle)`，缺失时隐藏不占位或显示首字圆点）+ 主播昵称 `<button type="button" class="anchor-link">`（`0.8125rem`，`var(--ink-secondary)`，hover 变 `var(--ink)` 并带下划线，单行省略号，点击 `@click.stop` 跳 `/space/:uid`）。
   - **状态与人气行（`.live-search-meta`）**：
     - `font-size: var(--text-micro, 0.75rem)`、`color: var(--muted)`、`font-variant-numeric: tabular-nums`、`display: flex; flex-wrap: wrap; align-items: center; gap: 0.3125rem;`
     - `liveStatus === 1`：`[6px --live 圆点 + --live-soft 2px 柔晕]` + `直播中`（`var(--ink-secondary)`）· `{onlineLabel}` · `{cateName}`
     - `liveStatus !== 1`：`[6px var(--ink-tertiary) 55% 静音圆点]` + `未开播`（`var(--muted)`）· `{cateName}`
3. **移动端（`<= 600px`）紧凑横排**：
   - `.search-live-card` 切换为 `grid-template-columns: 7.5rem minmax(0, 1fr); gap: 0.75rem; align-items: start;`（与 `.result-skeleton`、`VideoTile` 100% 同宽同距），`320px` 下右侧文案净宽 `262 - 120 - 12 = 130px`，2 行标题 + 1 行主播 + 1 行状态人气舒展不挤爆。

### 2.3 直播广场单行分区胶囊条（`LivePageView.vue`）

1. **严格条件渲染（0 DOM 红线）**：
   - 仅当 `v-if="model.activeTab === popular && model.areas.length > 0"` 时渲染 `.live-area-rail`；
   - 切至「关注主播」（`activeTab === followed`）时 **0 DOM**（绝不留空白占位高度）。
2. **单行 `36px` 横向胶囊条工艺（复用 `RankingPageView.vue:224-239` 成熟方案，零 `backdrop-filter`）**：
   - **必须先加固父容器**：`.live-content { display: grid; grid-template-columns: minmax(0, 1fr); gap: 1rem; min-width: 0; }`；
   - 分区容器（`.live-area-rail`，务必加 **`data-no-pull-refresh="true"`** 防止横滑误触发下拉刷新！）：
     ```css
     .live-area-rail {
       display: flex;
       align-items: center;
       gap: 0.375rem;
       min-width: 0;
       max-width: 100%;
       height: 2.25rem; /* 36px 桌面单行 */
       padding-right: 2rem; /* 防止末项被右侧渐隐吃字 */
       overflow-x: auto;
       overscroll-behavior-x: contain;
       scrollbar-width: none;
       white-space: nowrap;
       -webkit-mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 2rem), transparent 100%);
       mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 2rem), transparent 100%);
     }
     .live-area-rail::-webkit-scrollbar {
       display: none;
     }

     .live-area-pill {
       display: inline-flex;
       align-items: center;
       justify-content: center;
       height: 2rem; /* 32px 视觉高度 */
       padding: 0 0.875rem;
       border-radius: var(--radius-pill, 999px);
       border: 1px solid var(--border-subtle);
       background: var(--surface-2);
       color: var(--ink-secondary);
       font: inherit;
       font-size: var(--text-meta, 0.8125rem);
       font-weight: 500;
       line-height: 1;
       white-space: nowrap;
       flex-shrink: 0;
       cursor: pointer;
       transition:
         background var(--motion-duration) var(--motion-easing),
         color var(--motion-duration) var(--motion-easing),
         border-color var(--motion-duration) var(--motion-easing);
     }

     .live-area-pill:hover:not(.is-active) {
       background: var(--surface-hover);
       border-color: var(--border-strong);
       color: var(--ink);
     }

     .live-area-pill.is-active {
       background: var(--cta-bg);
       color: var(--cta-ink);
       border-color: transparent;
       font-weight: 600;
     }

     .live-area-pill:focus-visible {
       outline: 2px solid var(--focus);
       outline-offset: 2px;
     }

     @media (max-width: 600px), (pointer: coarse) {
       .live-area-rail {
         height: 2.5rem; /* 40px 移动端舒适触控行高 */
       }
       .live-area-pill {
         height: 2.125rem;
         padding: 0 0.8rem;
         font-size: 0.8rem;
       }
     }
     ```
3. **切换分区骨架屏**：点击任一未缓存分区立即展示与 `.live-grid` 同列的 8 张 `.live-skeleton`（`<UiSkeleton cover />` + `<UiSkeleton :lines="2" />`），且保持 `.live-area-rail` 稳定不动，零整页闪烁。

---

## 三、Pillar 3：空间「关注 / 粉丝」关系抽屉（`SpacePageView.vue` + `SpaceRelationsDrawer.vue`）

### 3.1 `SpacePageView.vue:216-222` 头部零增量可点升级

将既有的 `粉丝 N` 与 `关注 M` 从静态 `<span>` 升级为语义 `<button type="button" class="stat-trigger">`，`获赞` 保持纯文本 `<span>`（诚实原则：不可点的文本绝不加 hover 假态！）：

```html
<p class="stats-inline" data-testid="space-stats-inline">
  <button
    type="button"
    class="stat-trigger"
    data-testid="space-fans-trigger"
    :aria-label="`查看粉丝列表，共 ${model.profile.fansLabel} 位粉丝`"
    @click="emit(openRelations, followers)"
  >
    <span class="stat-label">粉丝</span>
    <span class="stat-value">{{ model.profile.fansLabel }}</span>
  </button>
  <span class="stat-dot" aria-hidden="true">·</span>
  <button
    type="button"
    class="stat-trigger"
    data-testid="space-following-trigger"
    :aria-label="`查看关注列表，共关注 ${model.profile.followingCountLabel} 位 UP 主`"
    @click="emit(openRelations, following)"
  >
    <span class="stat-label">关注</span>
    <span class="stat-value">{{ model.profile.followingCountLabel }}</span>
  </button>
  <span class="stat-dot" aria-hidden="true">·</span>
  <span class="stat-static">获赞 <strong class="stat-value-static">{{ model.profile.likeNumLabel }}</strong></span>
</p>
```

**零新增视觉占地 + 移动端 44px 无形热区技巧**：
```css
.stat-trigger {
  position: relative;
  display: inline-flex;
  align-items: baseline;
  gap: 0.25rem;
  min-height: 0;
  padding: 0.125rem 0.35rem;
  margin: -0.125rem -0.35rem;
  border: 0;
  border-radius: var(--radius-xs, 6px);
  background: transparent;
  color: inherit;
  font: inherit;
  font-variant-numeric: tabular-nums;
  cursor: pointer;
  transition: background var(--motion-duration) var(--motion-easing), color var(--motion-duration) var(--motion-easing);
}

.stat-value {
  font-weight: 600;
  color: var(--ink);
  font-variant-numeric: tabular-nums;
}

.stat-trigger:hover {
  background: var(--surface-2);
  color: var(--ink);
}

.stat-trigger:hover .stat-label {
  text-decoration: underline;
  text-underline-offset: 3px;
}

.stat-trigger:active {
  opacity: 0.78;
}

.stat-trigger:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
}

/* 触屏端通过透明伪元素扩张至 >= 44px 命中区，视觉行高 0px 膨胀 */
@media (max-width: 600px), (pointer: coarse) {
  .stat-trigger::after {
    content: ;
    position: absolute;
    inset: -0.625rem -0.25rem;
  }
}
```

### 3.2 `SpaceRelationsDrawer.vue` 抽屉壳体、单标题红线与条件搜索框

1. **复用 `UiDrawer`（严守桌面/Pad/手机三端一致性）**：
   - Desktop / Pad（`> 600px`）：右侧滑入 `width: min(26rem, 90vw)`、`height: 100dvh`、`Surface-1`、`--shadow-lg`；
   - Phone（`<= 600px`）：底部 `82dvh` Bottom Sheet、顶部拖拽把手、支持下拉手势关闭、底部 `padding-bottom: env(safe-area-inset-bottom, 0px)`。
2. **零重复标题红线**：
   - `UiDrawer` `:title` 传 `isSelf ? 我的关注与粉丝 : `${ownerName}的社交关系``（注意：若 `ownerName` 过长，确保 `ModalDialog` 头部 `h2` 可在 `SpaceRelationsDrawer` 内用 `:deep(header h2)` 补齐 `min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;` 防止撑破 `320px` 标题栏！）；
   - **抽屉 `.modal-body` 内严禁再写任何 `<h1>`/`<h2>`/`<h3>` 标题！**
3. **抽屉顶部固定控制区（`.relations-sticky-head`，吸顶不带 `backdrop-filter`！）**：
   - `position: sticky; top: 0; z-index: 2; background: var(--surface-1); padding: 0 0 0.75rem; margin-bottom: 0.25rem; border-bottom: 1px solid var(--border-subtle); display: grid; grid-template-columns: minmax(0, 1fr); gap: 0.625rem;`
   - **2 态分段 Tab**：复用 `EditorialTabs`（`variant="pill" stretch` 或 `variant="underline" stretch`），两项为：
     - `{ value: following, label: 关注, badge: followingCountLabel }`
     - `{ value: followers, label: 粉丝, badge: fansCountLabel }`
     - 宽裕验算：`320px` 抽屉内宽 `280px`，2 项均分 `136px/项`，`关注 186` 与 `粉丝 1.2万` 宽度 `< 75px`，100% 无截断！
   - **条件服务端搜索框（严格 0 DOM 铁律）**：
     - **`v-if="isSelf && activeTab === following"`** —— 切到「粉丝」Tab 或查看任意他人空间时，**DOM 中严禁存在搜索框**！
     - 外观同 Pillar 1 `.server-search-field`（`width: 100%; min-height: 2.375rem` 桌面 / `2.625rem` 手机，`Surface-2`、`10px` 圆角、`1px solid var(--border-subtle)`，占位符 `搜索已关注的 UP 主…`，自定义 `<X />` 清空钮，**隐藏 Chromium 原生蓝色 `×`**）。

### 3.3 关系用户行（`.relation-user-row`）精确 `280px` 抽屉验算与交互工艺

- **列表容器（`.relation-list`）**：
  - 严禁在 `Surface-1` 抽屉内再给每一行套独立 `1px` 方框卡片（消除套娃网格噪点）！
  - 使用平铺分隔列表：`list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: minmax(0, 1fr);`，项间以极轻 `1px solid var(--border-subtle)` 分隔，整行 hover 时给 `border-radius: var(--radius-sm, 10px)` 柔和背景 `var(--surface-hover)`。
- **单行 3 列 Grid（`.relation-user-row`）**：
  - `display: grid; grid-template-columns: 2.5rem minmax(0, 1fr) auto; align-items: center; gap: 0.75rem; padding: 0.7rem 0.45rem; min-width: 0;`
  - **`320×640` 抽屉内宽（`280px`）像素证明**：
    - 头像列：`40px`（`2.5rem`，圆形 `border-radius: 50%`，`1px solid var(--border-subtle)`，`Surface-2` 占位）；
    - 间距（`<= 360px` 收紧至 `0.625rem`）：`10px × 2 = 20px`；
    - 行左右 padding（`<= 360px` 收紧至 `0.25rem`）：`4px × 2 = 8px`；
    - 右侧关系胶囊按钮（最长 4 字 `互相关注` at `12px` = `48px` + `padding: 0 0.65rem` `20.8px` + `2px` border = **`70.8px`**，`max-width: 76px`）；
    - **中间用户信息净宽**：`280 - 40 - 20 - 8 - 76 =` **`136px`（~10 个汉字宽度）**，昵称与单行简介从容省略不挤爆！
- **右侧关系按钮三态视觉规范（`.relation-follow-btn`）**：
  - **未关注 → `关注`**：软反色主胶囊（`background: var(--cta-bg); color: var(--cta-ink); border: 1px solid transparent;`），hover `var(--cta-hover)`；
  - **已关注（`attribute === 2`）→ `已关注`**：柔和中性胶囊（`background: var(--surface-2); color: var(--ink-secondary); border: 1px solid var(--border-subtle);`），hover `var(--surface-hover)` + `var(--border-strong)`；
  - **互相关注（`attribute === 6`）→ `互相关注`**：同 `已关注` 柔和中性胶囊（文字稍沉 `var(--ink-secondary)`，不花哨染色，保持列表 95% 单色克制）；
  - **本人行隐藏**：若列表中某条记录 `user.mid === currentUserMid`，右侧操作位不渲染关注按钮；
  - **取关防手滑体验**：在本人「关注」列表点击 `已关注` 取消关注后，**保留该行不移除**，按钮平滑切为 `关注` 主胶囊（同步更新空间头部关注数），用户手滑误点可原地 1 秒点回！
- **点击用户跳转动线**：点击左侧头像或中间昵称区域，**先调用 `emit(close)` 关闭抽屉，再路由跳转至 `/space/:targetMid`**（避免旧抽屉残留在新 UP 主空间上）。

### 3.4 抽屉内 5 种诚实状态规格

| 状态 | 触发条件 | 视觉工艺 |
| :--- | :--- | :--- |
| **隐私隐藏 (`22115`)** | 服务端 `privacyHidden === true` | 居中 `Surface-2` 柔角容器（`padding: 2rem 1.25rem; border-radius: var(--radius-md);`），`<Lock />`（`20px`，`var(--muted)`）+ 诚实中性文案 `该用户已设置隐私，暂不公开关注列表` / `暂不公开粉丝列表`（**严禁用红色报错样式**） |
| **5 页上限提示** | `!isSelf && !hasMore && total > items.length` | 列表底部居中轻字（`0.75rem`，`var(--ink-tertiary)`，`padding: 0.9rem 0 0.4rem`）：`B 站接口仅支持查看前 100 位粉丝`（或 `前 5 页列表`），无多余边框 |
| **未登录 (`-101`)** | 未登录点击他人或本人关系列表遇拦截 | 居中卡片 + `登录后查看完整关注与粉丝列表` + 软主胶囊 `去登录` |
| **空态 / 搜索无结果** | `items.length === 0` | `暂无关注` / `暂无粉丝` / `未找到名称含“{keyword}”的已关注 UP 主`（搜空时附轻量 `清除搜索` 文本钮） |
| **加载与触底翻页** | 首次加载 / `useInfiniteScroll` | 首屏 6 行匹配结构骨架（`40px` 圆骨架 + 2 行细条 + 右侧胶囊占位）；触底 `UiSpinner`（`14px`） |

---

## 四、五档视口 × 双主题布局对照矩阵

| 视口 | CloudHistoryView 顶部工具栏 | CloudHistoryView / SearchLiveCard 卡片 | SearchPageView 5 Tab | LivePageView 分区条 | SpaceRelationsDrawer |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Desktop `1440×900`** | 单行：`4 Tab \| 240px 搜索框 + ···` | 多列网格（`13.5rem` / `15.5rem`） | 左对齐舒展胶囊 | 单行 `36px` 胶囊 + 右渐隐 | 右侧 `26rem` (`416px`) 抽屉 |
| **Pad 横 `1138×710`** | 单行：`4 Tab \| 240px 搜索框 + ···` | 3–4 列网格 | 左对齐舒展胶囊 | 单行 `36px` 胶囊 + 右渐隐 | 右侧 `26rem` (`416px`) 抽屉 |
| **Pad 竖 `710×1138`** | 2 行：`4 Tab + ···` / 全宽搜索框 | 2–3 列网格 | 单行胶囊 | 单行 `36px` 胶囊 + 右渐隐 | 右侧 `26rem` (`416px`) 抽屉 |
| **Phone `390×844`** | 2 行：`4 Tab + ···` / 全宽搜索框 | 1 列 `7.5rem` 左图右文 | 单行均分 5 Tab（零截断） | 单行 `40px` 横滑 + `data-no-pull-refresh` | 底部 `82dvh` Bottom Sheet + 安全区 |
| **Phone `320×640`** | 2 行：`223.2px <= 262px` / `262px` 搜索框 | 1 列 `7.5rem` 左图右文 | **`219px <= 262px` 单行 5 Tab（零截断）** | 单行 `40px` 横滑（`.live-content` `minmax(0,1fr)` 锁死 `262px`） | 底部 `82dvh`，内宽 `280px` 行无挤爆 |

---

## 五、Sprint 17 Gate 3-A 视觉与工程验收自检红线

前端开发自检与 Gate 3-A 实拍评审**逐条必查**，任一红线失守立即 **HOLD**：

- [ ] **`npm --prefix apps/web run check:ui-rules` 100% PASS**：严禁在任何 `.vue` 组件或插件 CSS 中手写 `box-sizing: border-box`（仅允许存在于 `packages/ui/src/styles.css`）。
- [ ] **0 滚动容器 `backdrop-filter`**：`CloudHistoryView`、`LivePageView` 分区条、`SpaceRelationsDrawer` 吸顶头部均严禁使用 `backdrop-filter`（守住 60fps Android WebView 红线）。
- [ ] **0 `v-html`**：`SearchLiveCard` 标题、`CloudHistoryView` 搜索高亮、动态与空间签名一律纯文本插值（`<em>` 在 Rust 后端剥离）。
- [ ] **0 重复标题**：`SpaceRelationsDrawer` 仅在 `UiDrawer` 头部显示单一标题，`modal-body` 内 0 额外 `<h1>/<h2>/<h3>`；`CloudHistoryView` 无冗余页面主标题。
- [ ] **0 假本地过滤 & 0 越权搜索框**：云端历史搜索 100% 走 `history.cloud.search`；空间关系搜索框仅 `isSelf && activeTab === following` 渲染，他人空间与粉丝 Tab 严格 `0 DOM`；直播广场分区条在「关注主播」Tab 严格 `0 DOM`。
- [ ] **0 原生双 `×` 叠影**：所有新建 `type="search"` 输入框已隐藏 `::-webkit-search-cancel-button`。
- [ ] **0 误清空风险**：清空云端历史 `UiDialog` 默认焦点落在「取消」按钮，确认钮使用克制 `.ui-button.danger`。
- [ ] **`320×640` 铁律零破防**：
  - `document.documentElement.scrollWidth <= 320` 全页生效；
  - 搜索 5 Tab（`视频 | 番剧 | 影视 | 直播 | UP 主`）与云端历史 4 Tab（`全部 | 视频 | 番剧 | 直播`）全部 `scrollWidth <= clientWidth + 1`（`truncated === false`）；
  - 所有含横向滚动条或长文本的单列 `display: grid` 父级均已声明 `grid-template-columns: minmax(0, 1fr); min-width: 0;`。
- [ ] **最终 Gate 3-A 实拍评审**：五档视口 × 深浅双色 Chromium 实拍核验 **`>= 90 / 100`** 且 Part A **`8 / 8 PASS`**。
