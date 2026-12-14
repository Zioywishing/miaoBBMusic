# MiaoBili Sprint 25 UI/UX 视觉与交互工艺规约

- **关联文档**：`docs/product/sprint-25-prd.md` · `docs/architecture/sprint-25-tech-spec.md`（分支 `sprint/25-bili-next`）
- **遵循基线**：`docs/design/design-system-v3.md` · `docs/design/ui-craft-skill.md`（Obsidian Dark + Porcelain Light 双色北极星，延续 Sprint 22–24 连续三轮 `98 / 100` 工艺标准）
- **覆盖视口**：Desktop `1440×900` · Pad 横屏 `1138×710` · Pad 竖屏 `768×1024` · Phone `390×844` · 极限小屏 `320×640`（全双主题）
- **放行门槛**：Gate 3 真 Chromium 实拍 Part A **8/8 PASS** + Part B **`>= 90 / 100`**

---

## 0. 全局不可妥协红线（沉淀 Sprint 17–24 全部 Gate 3 实战铁律）

1. **零 `:global(:root)` / `:global(html)`**：Vue `<style scoped>` 优先消费原生语义 Token（`--surface-1/2/3`、`--cta-bg`、`--cta-ink`、`--border-subtle`）；确需暗色特调时仅允许写 `:root[data-appearance="dark"] .local-cls` + `@media (prefers-color-scheme: dark)` `system` 块，严禁套 `:global(...)`，构建产物 CSS 须 `0` 裸泄漏。
2. **零 `backdrop-filter`**：所有滚动容器、横向胶囊轨、弹窗/浮层严禁 `backdrop-filter`（Android WebView 60fps 铁律）。
3. **零 `contain: layout` 包裹浮层 / 零误伤 `content-visibility: auto`**。
4. **零组件级 `box-sizing`**：仅保留于 `packages/ui/src/styles.css`（`check:ui-rules` 硬门禁）。
5. **零 `:disabled` 发雾（Sprint 24 `S24-UI-01` 铁律）**：凡承担「当前选中/当前季」语义、仅禁用重复点击而非不可用的按钮（如当前番剧季胶囊），必须显式声明 **`.is-current, .is-current:disabled { opacity: 1; }`**，严禁继承全局 `button:disabled` 半透明发雾。
6. **横向轨道统一四件套（Sprint 24 `S24-UX1-02` 铁律）**：
   - 所有新增横向可滚条必须同时具备：① **`data-no-pull-refresh="true"`**；② `overscroll-behavior-x: contain; scrollbar-width: none; min-width: 0; max-width: 100%;`；③ 右侧 `1.5rem`–`1.75rem` 柔渐隐遮罩（`mask-image`）；④ 有初始激活项的横轨（番剧多季、直播二级分区、UP 主筛选）须在挂载/状态变化后用直接修改 `rail.scrollLeft` 的方式将激活项居中并保底避开右侧 **`24px`** 渐隐区（禁止调用会引发整页纵向跳动的 `scrollIntoView`）。
7. **移动端触控高度红线**：`@media (max-width: 600px), (pointer: coarse)` 下全部新增可交互芯片/胶囊严格守住 **`min-height: 2.75rem`（44px）**，并注意选择器权重不被子组件 `2.5rem` 规则覆盖（汲取 `S24-UI-02` 教训）。
8. **零封面贴纸 · 零闪烁动画 · 零新增主导航项 · 零在团队条堆叠关注按钮**。

---

## 1. Pillar 1 — 观看页「创作团队 (`staff`)」+「番剧多季切换 (`seasons`)」

### 1.1 联合投稿创作团队条（`VideoDetailView.vue`）

#### 严格 `0 DOM` 门控与位置
- **显示条件**：`v-if="!detail.pgc && (detail.staff?.length ?? 0) > 1"`（单 UP 投稿与 PGC 剧集严格 **`0 DOM`**，0 额外请求）。
- **页面位置**：紧贴 `<VideoInteractBar>` 下方、视频简介 `<UiAccordion class="description">` 上方（桌面/平板左主舞台、手机端紧接互动胶囊条下方，无需展开折叠即可直达合作 UP 主空间）。

#### 视觉与交互工艺（不堆大框、不堆关注按钮）
- **外层容器**（`<div class="video-staff-strip" role="list" aria-label="创作团队" data-testid="video-staff-strip" data-no-pull-refresh="true">`）：
  - `display: flex; align-items: center; gap: 0.5rem; margin: 0.65rem 0 0; min-width: 0; max-width: 100%; overflow-x: auto; overscroll-behavior-x: contain; scrollbar-width: none; padding: 0.1rem 1.5rem 0.1rem 0;`
  - 窄屏或溢出时右侧柔和渐隐：`-webkit-mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.5rem), transparent 100%); mask-image: ...`（在桌面 `>= 900px` 成员较少不溢出时同样自然无截断）。
- **成员芯片**（`<button type="button" role="listitem" class="staff-chip" data-testid="video-staff-item" :aria-label="\`查看 ${member.title} ${member.name} 的空间\`" @click="emit(openSpace, member.mid)">`）：
  - 尺寸与表面：`display: inline-flex; align-items: center; gap: 0.45rem; flex: 0 0 auto; min-height: 2.5rem`（桌面 `40px`） / **`min-height: 2.75rem`（移动端 `44px`）**，`padding: 0.25rem 0.7rem 0.25rem 0.35rem; border-radius: var(--radius-pill, 999px); border: 1px solid var(--border-subtle); background: var(--surface-1); box-shadow: var(--shadow-sm); cursor: pointer;`
  - Hover / Active：Hover `background: var(--surface-2); border-color: var(--border-strong);`；Active `opacity: 0.8;`；Focus-visible `outline: 2px solid var(--focus); outline-offset: 2px;`。
  - **头像（`.staff-avatar`）**：`1.625rem × 1.625rem`（`26px`）正圆，`background: var(--surface-2)` + `box-shadow: inset 0 0 0 1px var(--border-inner)`；破图/缺图优雅降级首字静音占位（`0.72rem; font-weight: 600; color: var(--muted)`）。
  - **双行静音文案（`.staff-meta`，`display: grid; gap: 0.04rem; text-align: left; min-width: 0;`）**：
    1. 昵称 `.staff-name`：`font-size: 0.78rem; font-weight: 550; line-height: 1.25; color: var(--ink); max-width: 6.5rem;` 单行省略；
    2. 分工角色 `.staff-role`：`font-size: 0.68rem; font-weight: 450; line-height: 1.2; color: var(--muted); max-width: 6.5rem;` 单行省略（如 `UP主`、`剪辑`、`策划`、`参演` — 严禁彩色徽章底块）。

#### 5 视口精确核算
| 视口 | 容器宽 | 单枚芯片宽 | 视觉表现与溢流 |
|---|---:|---:|---|
| `1440×900` | `~860px`（左主栏） | `100–136px` | 单行舒展呈现 6–8 位合作者，0 折行、0 溢流 |
| `1138×710` | `~680px`（左主栏） | `100–136px` | 单行舒展呈现 5–6 位，超长顺滑横滑 |
| `768×1024` | `~704px` | `100–136px` | 单行舒展，`44px` 触控 |
| `390×844` | `358px` | `100–132px` | 同屏可见 2.7–3 位，`data-no-pull-refresh` 顺滑横滑，`44px` 触控 |
| `320×640` | `288px` | `96–124px` | 同屏可见 2.2–2.6 位，右侧 `24px` 柔渐隐，`overflowPx: 0` |

---

### 1.2 番剧 / 影视多季无缝切换条（`WatchQueuePanel.vue`）

#### 严格 `0 DOM` 门控与位置
- **显示条件**：`v-if="isPgc && pgcSeasons.length > 1"`（单季番剧/电影及所有 UGC 视频严格 **`0 DOM`**，0 额外请求）。
- **页面位置**：位于 `.season-content` 顶部、`.season-header`（当前季标题 + 集数 + `加入队列`）正上方，作为整块选集面板的最高层级季数上下文切换器；桌面右侧栏、平板右侧栏与手机「选集」Tab 100% 共享同一组件。

#### 视觉与交互工艺（零 `:disabled` 发雾、零 VIP 彩色角标）
- **外层容器**（`<nav ref="pgcSeasonRailRef" class="pgc-season-switcher" aria-label="切换系列季数" data-testid="pgc-season-switcher" data-no-pull-refresh="true">`）：
  - `display: flex; align-items: center; gap: 0.35rem; min-width: 0; max-width: 100%; overflow-x: auto; overscroll-behavior-x: contain; scrollbar-width: none; padding: 0.1rem 1.5rem 0.55rem 0; border-bottom: 1px solid var(--border-subtle);`
  - 右侧渐隐：`-webkit-mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 1.5rem), transparent 100%); mask-image: ...`
  - **自动定位激活季**：在 `onMounted` 及 `watch([() => props.activePgcSeasonId, () => props.pgcSeasons.length])` 后，直接计算并设置 `rail.scrollLeft`，确保当前季胶囊完整可见且右侧距渐隐区 `>= 24px`（禁止调用纵向 `scrollIntoView`）。
- **季数胶囊**（`<button type="button" class="pgc-season-pill" :class="{ is-current: isCurrent }" :disabled="isCurrent" :aria-current="isCurrent ? page : undefined" data-testid="pgc-season-pill" :data-season-id="item.seasonId" :title="item.seasonTitle">`）：
  - 默认态：`flex: 0 0 auto; max-width: 9.5rem`（`152px`，防止超长季名如 `第一季（中配修复版）` 撑破右栏或 `320px` 屏幕），`min-height: 2rem`（桌面 `32px`） / **`min-height: 2.75rem`（`<= 600px` 或 `(pointer: coarse)` `44px`）**，`padding: 0 0.75rem; border-radius: var(--radius-pill, 999px); border: 1px solid var(--border-subtle); background: var(--surface-2); color: var(--ink-secondary); font-size: 0.78rem; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; cursor: pointer;`
  - Hover（非当前季）：`background: var(--surface-hover); border-color: var(--border-strong); color: var(--ink);`
  - **当前季态（零发雾红线！）**：
    ```css
    .pgc-season-pill.is-current,
    .pgc-season-pill.is-current:disabled {
      opacity: 1;
      background: var(--cta-bg);
      color: var(--cta-ink);
      border-color: transparent;
      font-weight: 600;
      cursor: default;
    }
    ```
    （Dark Obsidian `#EDEEF0` 底 / `#0E0F12` 字；Light Porcelain `#181A1F` 底 / `#FFFFFF` 字，对比度 `> 14:1` 且 0 发雾；严禁叠加 `会员` 粉红/金色贴纸！）
- **容器防撑破守卫**：确认 `.queue-panel` 与 `.season-content` 均显式 `grid-template-columns: minmax(0, 1fr); min-width: 0;`，确保在 `1440×900`（右栏 `~352px`）、`1138×710`（右栏 `~320px`）与 `320×640`（`288px`）下 `overflowPx === 0`。

---

## 2. Pillar 2 — 直播广场官方二级细分区筛选条（`LivePageView.vue`）

### 2.1 严格 `0 DOM` 门控与主次聚类
- **显示条件**：`v-if="model.activeTab === popular && model.activeAreaId > 0 && model.activeSubAreas.length > 0"`（「全部推荐 `activeAreaId === 0`」、「关注主播」Tab、或无子分区的大类下严格 **`0 DOM`**）。
- **主次集群包裹**：将既有 `.live-area-rail` 与新增 `.live-sub-area-strip` 收入同一 `.live-area-cluster`（`display: grid; grid-template-columns: minmax(0, 1fr); gap: 0.45rem; min-width: 0;`），避免两行分区条被 `.live-content` 的 `1rem` 大间距拆散成割裂区域。

### 2.2 清晰主 / 次视觉层级（拒绝两行一样重的硬胶囊堆叠）
| 维度 | 一级大类（既有 `.live-area-pill`） | 二级细分区（新增 `.live-sub-area-pill`） |
|---|---|---|
| **默认底色 & 边框** | `var(--surface-2)` + `1px solid var(--border-subtle)` | **`transparent`** + `1px solid transparent`（轻盈无边框） |
| **文字色 & 字号** | `var(--ink-secondary)` · `0.8125rem` | `var(--muted)` · `0.78rem` |
| **激活态（Light）** | 反色主胶囊 `--cta-bg` (`#181A1F`) / `--cta-ink` (`#FFFFFF`) | 柔和二阶胶囊 **`var(--surface-2)` (`#ECEEF2`)** + `1px solid var(--border-subtle)` + `var(--ink)` `600` |
| **激活态（Dark）** | 反色主胶囊 `--cta-bg` (`#EDEEF0`) / `--cta-ink` (`#0E0F12`) | 柔和三阶胶囊 **`var(--surface-3)` (`#272932`)** + `1px solid var(--border-subtle)` + `var(--ink)` `600` |
| **触控高度（桌面 / 移动）** | `2rem` / 移动 `>= 2.125rem` | `1.875rem` / **`<= 600px` 或 `coarse`: `min-height: 2.75rem`（44px）** |
| **装饰物** | 无图标无角标 | **无图标、无「热」红角标**（热门子分区已由后端前置排序表达权重） |

- **暗色规则合规写法（零 `:global(:root)`）**：
  ```css
  :root[data-appearance="dark"] .live-sub-area-pill.is-active {
    background: var(--surface-3, #272932);
    border-color: var(--border-subtle);
    color: var(--ink);
  }
  @media (prefers-color-scheme: dark) {
    :root[data-appearance="system"] .live-sub-area-pill.is-active {
      background: var(--surface-3, #272932);
      border-color: var(--border-subtle);
      color: var(--ink);
    }
  }
  ```
- **轨道属性与自动滚入可视区**：
  - 容器：`ref="subAreaRailRef"`、`role="tablist"`、`aria-label="细分直播分区"`、`data-testid="live-sub-area-strip"`、`data-no-pull-refresh="true"`；
  - 首项固定为 `全部`（`id = 0`），后接后端截断后的 `<= 24` 个子分区（每项 `data-testid="live-sub-area-pill"`、`:data-sub-area-id="sub.id"`）；
  - `height: auto; min-height: 2rem;`（移动端 `min-height: 2.75rem`，**切勿写死 `height: 2.25rem` 以防裁切 `44px` 按钮！**）；`padding-right: 1.75rem` + 右侧 `1.75rem` 柔渐隐遮罩；
  - 选中偏右子分区或路由恢复时自动 `rail.scrollLeft` 定位并保留 `>= 24px` 右侧渐隐安全距；5 视口全部 `overflowPx === 0`。

---

## 3. Pillar 3 — 搜索页 UP 主服务端排序与身份筛选（`SearchPageView.vue`）

### 3.1 严格 `0 DOM` 门控与同源视觉复用
- **显示条件**：仅当 `!isIdle && model.activeTab === user` 时渲染筛选面板（`data-testid="search-user-filters"`）；搜索空态及 `视频 | 番剧 | 影视 | 直播` 4 个 Tab 严格 **`0 DOM`**。
- **100% 复用 `.filter-panel` / `.filter-row` / `.filter-label` / `.filter-pills` / `.filter-pill` / `.reset-filter-btn`**：
  - 保持与视频筛选区**0px 偏差**的容器圆角（`12px`）、`Surface-1` 背景、`1px solid var(--border-subtle)`、`var(--shadow-sm)`、`.filter-label`（`width: 2.25rem` 精确左对齐）与暗色 `#272932` Surface-3 激活胶囊。

### 3.2 两行筛选枚举与 `320×640` 精确像素数学
- **第 1 行 — 排序**（标签 `排序`，`data-testid="search-user-order-rail"`，`data-no-pull-refresh="true"`）：
  - `default`：`默认排序`
  - `fans`：`粉丝数`（或 `粉丝数最多`，以架构/Web-3 最终文案为准）
  - `level`：`等级`（或 `等级最高`）
  - 每项挂 `data-testid="search-user-order-pill"` 与 `:data-user-order="item.value"`。
- **第 2 行 — 身份**（标签 `身份`，`data-testid="search-user-type-rail"`，`data-no-pull-refresh="true"`）：
  - 精确对应 B 站实测 `user_type` 白名单：`0`（`全部用户`）、`1`（`UP 主`）、`2`（`普通用户`，如 PRD 精简为 3 档可隐去，两者宽度均已在下表完成验算）、`3`（`认证用户`）；
  - 每项挂 `data-testid="search-user-type-pill"` 与 `:data-user-type="item.value"`；
  - 行尾在 `model.hasActiveUserFilters` 为真时呈现既有 `.reset-filter-btn`（`重置筛选`，`data-testid="search-user-reset-btn"`）。

#### 5 视口精确像素核算（`.filter-panel` 内宽 = 视口内宽 − `27.2px`，再减 `2.25rem` 标签 `36px` 与 `gap` `10.4px`）
| 视口 | 胶囊轨可用宽 | 排序行宽（3 项） | 身份行宽（3 项 / 4 项） | 视觉表现 |
|---|---:|---:|---:|---|
| `1440×900` | `~1014px` | `195px`（或 `246px`） | `218px` / `297px` | 双行极度舒展，含 `重置筛选` 无滚动 |
| `1138×710` | `~970px` | `195px` / `246px` | `218px` / `297px` | 双行舒展无滚动 |
| `768×1024` | `~630px` | `195px` / `246px` | `218px` / `297px` | 双行舒展无滚动 |
| `390×844` | `284.4px` | `195px` / `246px` | `218px` / `297px` | 3 项零滚动全显；4 项时右渐隐平滑横滑 |
| `320×640` | `214.4px` | `195px`（全显）/ `246px`（横滑） | `218px` / `297px`（横滑） | 仅 `<= 420px` 启用右侧 `24px` 渐隐 + `scrollActiveUserPillIntoView()` 避让 `24px` 渐隐区，`overflowPx: 0` |

- **关键移动工艺细节（继承 Sprint 24 `S24-UX1-02` + `S24-UI-02`）**：
  1. 将 `SearchPageView.vue:91` 既有的 `scrollActivePubtimeIntoView()` 抽成通用纯函数 `scrollActiveRailPillIntoView(rail, isDefault)`，同时服务 `pubtimeRailRef`、`userOrderRailRef`、`userTypeRailRef`，保证深链（如 `?tab=user&userOrder=level&userType=3`）在 `320×640` 下自动将激活胶囊滚入可视区且距右侧渐隐区 `>= 24px`；
  2. `@media (max-width: 600px), (pointer: coarse)` 下 `.search-user-filters .filter-pill` 强制 **`min-height: 2.75rem`（44px）**，触控舒适零误触；
  3. 当 `hasActiveUserFilters` 为真且 `320px` 身份行较窄时，`.reset-filter-btn` 在 `@media (max-width: 420px)` 允许折至筛选面板底部独立居中/左对齐轻文字行（与视频筛选区现有行为 100% 同源，绝不压缩胶囊轨宽！）；
  4. UP 主筛选结果为空且 `hasActiveUserFilters` 为真时，空态提供温和文字与次级按钮「重置筛选条件」，点击复位 `userOrder = default` & `userType = 0`。

---

## 4. 全量 `data-testid` 契约与 Gate 3 视觉验收表

### 4.1 统一 `data-testid` 清单（与 `docs/architecture/sprint-25-tech-spec.md` 100% 对齐）
| 支柱 | 元素 | `data-testid` |
|---|---|---|
| Pillar 1A | 观看页创作团队条 / 成员项 | `video-staff-strip` / `video-staff-item` |
| Pillar 1B | 选集面板多季切换条 / 季数胶囊 | `pgc-season-switcher` / `pgc-season-pill`（+ `data-season-id`） |
| Pillar 2 | 直播二级细分区条 / 子分区胶囊 | `live-sub-area-strip` / `live-sub-area-pill`（+ `data-sub-area-id`） |
| Pillar 3 | UP 主筛选面板 / 排序轨与项 / 身份轨与项 / 重置 | `search-user-filters` / `search-user-order-rail` / `search-user-order-pill` / `search-user-type-rail` / `search-user-type-pill` / `search-user-reset-btn` |

### 4.2 Gate 3 真 Chromium 实拍硬红线
- [ ] **5 视口 × 双主题零横向溢出**：`1440×900` / `1138×710` / `768×1024` / `390×844` / `320×640` 全部 `overflowPx === 0`；
- [ ] **零 CSS 规则违规**：`check:ui-rules` PASS、`dist/assets/*.css` `0` 裸 `:root[data-appearance=...]`、`0` `backdrop-filter`、`0` `contain: layout` 裹浮层；
- [ ] **零 `:disabled` 发雾**：多季切换当前季 `.pgc-season-pill.is-current:disabled` 实测 `opacity: "1"`；
- [ ] **严格 `0 DOM` 门控**：单 UP 视频无 `video-staff-strip`、单季 PGC/UGC 无 `pgc-season-switcher`、直播「推荐」与「关注主播」无 `live-sub-area-strip`、非 UP 主搜索 Tab 与空态无 `search-user-filters`；
- [ ] **触控与渐隐避让**：移动端新增胶囊全部 `>= 44px`，`320×640` 深链激活态自动避让右侧 `24px` 渐隐区，终审总分 **`>= 90 / 100`**。
