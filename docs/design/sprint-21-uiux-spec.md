# MiaoBili Sprint 21 UI/UX 视觉与交互工艺规约

- **关联 PRD**：[`docs/product/sprint-21-prd.md`](../product/sprint-21-prd.md)（分支 `sprint/21-bili-experience`，基线 `add8591`）
- **基线规范**：[`docs/design/ui-craft-skill.md`](./ui-craft-skill.md) · [`docs/design/design-system-v3.md`](./design-system-v3.md)（v3.0 97/100 验收水准）
- **覆盖矩阵**：5 档视口（`320×640` / `390×844` / `768×1024` / `1138×710` / `1440×900`）× 双主题（Dark Obsidian `#0E0F12` / Light Porcelain `#F6F7F9`）
- **视觉设计原则**：**0 新增顶栏导航 · 0 封面贴纸污染 · 0 嵌套双胶囊噪音 · 100% 服务端诚实反馈 · `320×640` 像素数学锁死**

---

## 0. 全局视口净宽基准与绝对不可妥协红线

| 视口 | 设备形态 | `PageFrame` 净宽 | `UiDialog` 内净宽 | `UiDrawer` 内净宽 |
| :--- | :--- | :---: | :---: | :---: |
| `1440×900` | Desktop | `1248px` | `400px` (`28rem - 48px`) | `368px` (`26rem - 48px`) |
| `1138×710` | Pad 横屏（小米平板 5 Pro） | `1044px` | `400px` | `368px` |
| `768×1024` | Pad 竖屏 | `704px` | `400px` | `368px` |
| `390×844` | Phone 标准 | `332px` | `318px` | `350px` (Bottom Sheet) |
| `320×640` | Phone 极限窄屏（含桌面滚动条槽） | **`262px`** | **`248px`** | **`280px`** (Bottom Sheet) |

### 全量硬红线（违背任意一条 = Gate 3 Part A 一票否决 HOLD）
1. **严禁组件级 `box-sizing`**（`check:ui-rules`）：全局仅允许 `packages/ui/src/styles.css` 声明。
2. **严禁滚动容器使用 `backdrop-filter`**：所有 `.hud-toast`、分组横向滚动条、弹窗滚动列表、抽屉主体均严格 `backdrop-filter: none`。
3. **严禁在 `UiPopover` / `UiSelect` 任何祖先容器写 `contain: layout` / `contain: content` / `contain: strict`**：卡片网格与卡片本身仅允许 `contain: style`（防止 `position: fixed` 坐标漂移）。
4. **严禁裸下划线输入框**：所有内联分组新建/重命名输入框必须采用 `Surface-2` 填充 + `1px solid var(--border-subtle)` + `border-radius: 10px`（`--radius-sm`），并隐藏 WebKit 原生蓝色 `×`。
5. **严禁 `v-html`**：全部用户/B 站文案（分组名、UP 主昵称、剧集标题、续播提示、报错文案）仅允许纯文本插值 `{{ }}`。
6. **破坏性二次确认默认焦点严锁「取消」**：删除自定义关注分组 `UiDialog` 打开后必须 `nextTick(() => cancelBtnRef.value?.focus())`，确认按钮使用克制柔和危险态（`--danger-soft` / `--danger`），严禁刺眼满屏红砖。
7. **所有单列网格/弹性容器防撑破**：显式声明 `grid-template-columns: minmax(0, 1fr)` 与 `min-width: 0`。
8. **严禁写错 `UiPopover` 触发钮选择器**（牢记 Sprint 20 `P2-1` 教训）：`UiPopover.vue` 触发按钮类名为 **`.ui-icon-button`**，绝非 `.ui-popover-trigger`！

---

## 一、Pillar 1：跨端 B 站云端续播闭环（零冗余 UI 规范）

### 1.1 视觉减法铁律
- **0 新增常驻按钮、0 新增设置开关、0 卡片封面进度角标/云朵贴纸**。
- 完全复用既有 `settings.resumePlayback`（自动续播）与 `settings.showResumePrompt`（手动续播横条）语义；未登录、离线播放或 `syncCloudHistory === false` 时 **0 云端请求、0 额外 UI**。

### 1.2 自动续播轻提示规范（`settings.resumePlayback === true`）
- **触发门槛（精确对齐 PRD）**：
  - 仅当最终仲裁采用云端/稍后再看进度，且满足 `targetPositionMs >= 5_000` 且 `durationMs > 0 ? targetPositionMs < durationMs - 10_000 : true`（排除片头 `< 5s`、距片尾 `<= 10s`、以及 PGC `last_time === -1` 已看完态）时触发；
  - 显式深链（`?t=` / `?p=` / 评论空降）与回归同视频 `MiniPlayerBar` **绝不触发**云端覆盖与续播 Toast。
- **通道与视觉样式**：复用 `apps/web/src/pages/player/components/PlayerView.vue` 既有 **`.hud-toast`**（`role="status" aria-live="polite"`，不阻塞起播与画面首帧）：
  ```css
  /* 保持既有 .hud-toast 影院克制风格（确认零 backdrop-filter） */
  background: rgba(22, 23, 28, 0.88);
  border: 1px solid rgba(255, 255, 255, 0.12);
  border-radius: var(--radius-pill, 999px);
  color: #F2F3F5;
  font-size: var(--text-micro, 0.75rem);
  font-variant-numeric: tabular-nums;
  line-height: 1.35;
  padding: 0.35rem 0.85rem;
  max-width: calc(100% - 1.5rem);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  pointer-events: none;
  backdrop-filter: none;
  ```
- **安全定位**：在播放器舞台内位于 `.overlay-controls` 上方 `>= 12px`（绝不与进度条/控制栏、中心缓冲 spinner 或 `2x` 快进胶囊重叠）；进入长按倍速（`.is-boosting`）时沿用既有规则自动淡隐。
- **文案与时长规范（针对 `320×640` `262px` 舞台宽精确收敛）**：
  - **停留时长**：`2800ms` 自动淡出（不弹窗、不抢焦点、不需关闭按钮）。
  - **单 P / 同分集**：`已续播至 25:13`（`~88px`，`320px` 舞台内零截断）。
  - **UGC 跨分 P 续播**：`已续播至 P3 14:20`（`~112px`，`320px` 舞台内零截断）。
  - **PGC 续播**：`已续播至 14:20`（`~88px`；若自动切集则 `已续播至 第 3 话 14:20`，`~142px <= 238px` 零截断）。
  - **文案长度兼容说明**：若前端沿用架构规约完整文案（`已从云端进度 25:13 继续播放` / `已切至 P3 并从 14:20 继续播放`，`12px` 字号宽约 `156–176px <= 238px`），同样严格落在 `320×640` 单行安全区内，务必保留 `max-width: calc(100% - 1.5rem); white-space: nowrap; overflow: hidden; text-overflow: ellipsis;` 兜底。

### 1.3 手动续播横条复用规范（`!settings.resumePlayback && settings.showResumePrompt`）
- 复用 `apps/web/src/pages/video-detail/components/VideoDetailView.vue:707` 既有 **`.resume-banner`**（`Surface-1`、`1px solid var(--border-subtle)`、`12px` 圆角、`box-shadow: var(--shadow-sm)`）：
  - 单 P / 当前分集文案：`上次看到 25:13`；
  - 跨分 P 文案：`上次看到 P3 14:20`；
  - 右侧保持既有 `继续播放`（`Surface-2` 胶囊）+ `×` 关闭钮；
  - **`320×640` 守卫**：`.resume-info` 必须补充 `min-width: 0;` 且内部 `span` 具备 `overflow: hidden; text-overflow: ellipsis; white-space: nowrap;`，确保在 `262px` 净宽下 `上次看到 P12 1:04:20` + `继续播放` + `×` 绝不撑破页面宽度（`overflowPx: 0`）。

---

## 二、Pillar 2：追番追剧官方「想看 / 在看 / 看过」状态管理

### 2.1 `PgcFollowView.vue` — 顶部无边框状态筛选行与 `320×640` 像素预算

#### 视觉层次：避免双层厚重胶囊堆叠
现有 `.follow-type-switch`（`追番 | 追剧`）已使用 `Surface-2` 外框 + 内部激活胶囊（高权重一级分段）；因此新增的状态筛选（`全部` · `想看` · `在看` · `看过`）**严禁再套第二层 `Surface-2` 胶囊底框**！采用**极简无边框文字态 + 精细底线指示器**，一眼区分主次层级：

- **DOM 结构**（`data-testid="pgc-status-filter-tabs"`，`role="tablist" aria-label="追番状态筛选"`）：
  - 4 个两字项：`全部` (`0`) · `想看` (`1`) · `在看` (`2`) · `看过` (`3`)，按钮 `data-testid="pgc-status-tab-0|1|2|3"`。
- **双色样式 Token**：
  ```css
  .follow-status-tabs {
    display: flex;
    align-items: center;
    flex-wrap: nowrap;
    gap: 0.25rem;
    min-width: 0;
  }

  .follow-status-tab {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: 0 0 auto;
    min-height: 2.25rem;
    padding: 0 0.65rem;
    border: 0;
    border-radius: var(--radius-xs, 8px);
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: var(--text-meta, 0.8125rem);
    font-weight: 500;
    line-height: 1.3;
    white-space: nowrap;
    cursor: pointer;
    transition: color var(--motion-duration) var(--motion-easing),
      background var(--motion-duration) var(--motion-easing);
  }

  .follow-status-tab:hover:not(.is-active) {
    color: var(--ink);
    background: var(--surface-hover);
  }

  .follow-status-tab.is-active {
    color: var(--ink);
    font-weight: 600;
  }

  /* 极简 2px 居中底线指示器（不使用高饱和彩色条，严守 95% 静谧单色） */
  .follow-status-tab.is-active::after {
    content: '';
    position: absolute;
    left: 50%;
    bottom: 0.15rem;
    width: 1rem;
    height: 2px;
    border-radius: var(--radius-pill, 999px);
    background: var(--ink);
    transform: translateX(-50%);
  }

  .follow-status-tab:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  ```

#### 5 视口响应式排布与 `320×640` 精确像素验算
1. **Desktop / Pad（`> 680px`：`768×1024` / `1138×710` / `1440×900`）**：
   - `.pgc-follow-toolbar` 单行排布：左侧 `.pgc-toolbar-primary`（`display: flex; align-items: center; gap: 1rem;` 内含 `.follow-type-switch` + `.follow-status-tabs`），右侧 `.follow-total`（`共 N 部`，`tabular-nums`）。
   - `768×1024` 净宽 `704px` 验算：`116px (追番|追剧) + 16px (gap) + 196px (4 状态项) + 60px (共 N 部) = 388px << 704px`（余量 `316px`）。
2. **Phone（`<= 680px`：`390×844` & `320×640`）**：
   - `.pgc-follow-toolbar` 切换为清晰两行结构（`display: grid; grid-template-columns: minmax(0, 1fr); gap: 0.45rem;`）：
     - **Row 1（`.pgc-toolbar-top`）**：`display: flex; align-items: center; justify-content: space-between;` → 左 `.follow-type-switch`（`112px`）+ 右 `.follow-total`（`~56px`）= `168px <= 262px`（余量 `94px`）。
     - **Row 2（`.follow-status-tabs`）**：`width: 100%; border-bottom: 1px solid var(--border-subtle); gap: 0.35rem;`；触控态 `.follow-status-tab` 保持 **`min-height: 2.75rem`（`44px` 触控区）**、`padding: 0 0.625rem`（`10px`）、`font-size: 0.8125rem`（`13px`）。
   - **`320×640`（净宽 `262px`）精确算账**：
     - 单个两字 Tab 宽度：`2 × 13px (中文宽) + 20px (左右 padding) = 46px`（`>= 44px` 触控宽度要求！）。
     - 4 个 Tab 总宽：`4 × 46px = 184px`。
     - 3 个间隙（`gap: 0.35rem ≈ 5.6px`）：`3 × 5.6px ≈ 17px`。
     - **总占宽：`184 + 17 = 201px <= 262px`**（剩余 **`61px` 安全余量**！严格满足单行、零折行、`truncated === false`、`overflowPx === 0`、触控 `46×44px`）。

### 2.2 `PgcFollowView.vue` — 纯摄影卡片与 `···` 状态切换弹层
- **封面 100% 零贴纸**：`.pgc-follow-poster`（`3:4` 竖版海报，`10px` 圆角，`1px` 内描边）保持纯摄影，**绝不叠加**「想看/在看/看过」角标或丝带。
- **元信息行克制呈现**：
  - 仅当 `model.followStatus === 0`（处于「全部」视图）且 `item.followStatus` 为 `1 | 2 | 3` 时，在既有 `.pgc-follow-meta` 末尾以中点 `·` 轻柔追加静音文字（如 `番剧 · 全12话 · 在看`），沿用 `color: var(--muted)`、`0.78125rem`；
  - 当已筛选在「想看 / 在看 / 看过」视图下，**不重复展示**当前状态字样（0 视觉冗余）。
- **卡片 `···` 弹层规范（复用现有 `.pgc-follow-menu-wrap` 内 `<UiPopover align="right">`）**：
  - **祖先容器检查**：`.pgc-follow-grid` 与 `.pgc-follow-card` 禁止添加 `contain: layout`（允许 `contain: style`）。
  - **菜单结构（`role="menu"`）**：
    1. `标记为想看`（`role="menuitemradio"`, `:aria-checked="item.followStatus === 1"`, `data-testid="pgc-card-status-1"`）
    2. `标记为在看`（`role="menuitemradio"`, `:aria-checked="item.followStatus === 2"`, `data-testid="pgc-card-status-2"`）
    3. `标记为看过`（`role="menuitemradio"`, `:aria-checked="item.followStatus === 3"`, `data-testid="pgc-card-status-3"`）
    4. `<hr class="popover-divider" />`（`margin: 0.25rem 0.35rem; border: 0; border-top: 1px solid var(--border-subtle);`）
    5. `取消追番` / `取消追剧`（`<BookmarkX />`，默认 `color: var(--danger)`，hover `background: var(--danger-soft)`，`data-testid="pgc-card-unfollow"`）
  - **选中态对齐工艺**：状态项左侧固定预留 `0.95rem`（`15px`）图标槽位（`<Check v-if="active" />` / 空占位 `<span class="menu-check-spacer" aria-hidden="true" />`），保证 3 项中文左边缘像手术刀一样垂直对齐；当前选中项 `color: var(--ink); font-weight: 600`（勾选图标 `color: var(--ink)`，不花哨染色）。
  - **空态文案**：当特定状态筛选为空时，文案精准对应（如 `暂无「想看」的番剧` / `暂无「看过」的影视`），不误导为“还没有追番记录”。

### 2.3 `VideoInteractBar.vue` — PGC 播放页「已追番/已追剧」状态弹层
- **未追番态（`!following`）**：100% 维持既有 `.follow-btn.primary`（`<Heart />` + `追番` / `追剧`），**一键直追，零弹窗阻力**。
- **已追番态（`following === true`）**：
  - 将按钮包裹在 `<div class="pgc-follow-wrap">`（`position: relative; flex-shrink: 0;`）：
  - **按钮文案与图标**：`<Check />` + 动态短标签（`followStatus === 1` → `想看`、`2` → `在看`、`3` → `看过`、`0/未知` → `已追番` / `已追剧`）+ 右侧轻量 `<ChevronDown class="follow-caret" aria-hidden="true" />`（`0.8rem` / `13px`，`opacity: 0.68`，展开时 `transform: rotate(180deg)`）。
  - **按钮样式**：延续既有 `.follow-btn.is-following` 柔和 `Surface-2` 胶囊（`border: 1px solid var(--border-subtle); color: var(--ink-secondary);`，绝不使用刺眼粉红底砖！）。
  - **弹层定位与 `320×640` 边界防裁切**：
    - 复用 `VideoInteractBar.vue` 已验证的固定视口/相对翻转策略（与 `.more-popover` 同源，`Surface-3` `#272932` Dark / `#FFFFFF` Light、`1px solid var(--border-strong)`、`12px` 圆角、`var(--shadow-md)`、**零 `backdrop-filter`**）：
    - `min-width: 9.25rem`（`148px`）、`max-width: calc(100vw - 16px)`、`right: 0;`、`top: calc(100% + 0.35rem)`（若下方可用高度 `< 200px` 则自动 `.is-above` 翻转向上 `bottom: calc(100% + 0.35rem)`）。
    - **全 5 视口边界验证**：
      - Desktop / Pad（`> 640px`）：`.up-card` 居左，追番按钮右边缘在 `x ≈ 240–380px`，`right: 0` 向左展开 `148px` → `left >= 92px`，100% 位于视口内；
      - Mobile（`<= 640px`，含 `320×640`）：`.up-card` 为 `justify-content: space-between; width: 100%`，追番按钮紧贴卡片右缘（`x = 291px`），`right: 0` 向左展开 `148px` → `left = 143px..291px`，**距左右视口边界各留 `>= 29px`，`0px` 溢出，`0px` 裁切**！
    - **`320×640` 行内按钮宽算账**：`.follow-btn.is-following`（`padding: 0 0.72rem`）宽约 `88px`（`已追番 ⌄`）或 `74px`（`在看 ⌄`），`.up-card` 总宽 `262px` 剩余 `162–176px` 给出品方头像与标题，绝不挤压换行！
    - **弹层内容（`data-testid="pgc-follow-status-menu"`，`role="menu"`）**：
      - `想看` / `在看` / `看过`（`role="menuitemradio"`，左留 `15px` `<Check />` 对齐槽位，移动端 `min-height: 2.75rem` / 桌面 `2.375rem`）
      - `<div class="more-divider" />`
      - `取消追番` / `取消追剧`（`<BookmarkX />`，`color: var(--danger)`，hover `var(--danger-soft)`）
    - **键盘与点击收起**：支持 `Escape` 关闭并归还焦点至触发钮、外部 `pointerdown` / `scroll` / `resize` 自动关闭（对齐 `.more-popover`）。

---

## 三、Pillar 3：B 站关注分组与「特别关注」完整服务端管理

### 3.1 `SpaceRelationsDrawer.vue` — 单行分组条、诚实搜索态与行内入口

#### 严格 `0 DOM` 渲染门控
- 当 `!model.isSelf || model.activeTab !== 'followings'`（他人空间或「粉丝」Tab）时：分组条、管理分组钮、搜索提示、行内分组钮均**严格 `0 DOM`** 且 **0 `relation.tags` 网络请求**。

#### 单行横向可滚分组条（位于 `.relations-sticky-head` 内、搜索框下方）
```html
<div
  v-if="showSelfGroups"
  class="relations-tag-bar"
  :class="{ 'is-search-dimmed': isSearchingAll }"
  data-testid="relations-tag-bar"
>
  <div class="relations-tag-rail-wrap">
    <div
      class="relations-tag-rail"
      role="tablist"
      aria-label="关注分组筛选"
      data-no-pull-refresh="true"
      data-testid="relations-tag-rail"
    >
      <!-- 全部关注(null) -> 特别关注(-10) -> 默认分组(0) -> 自定义分组(>0) -->
    </div>
  </div>
  <button
    type="button"
    class="relations-manage-tags-btn"
    aria-label="管理关注分组"
    title="管理关注分组"
    data-testid="relations-manage-tags-btn"
  >
    <SlidersHorizontal aria-hidden="true" />
  </button>
</div>
```
- **精确布局与 CSS**：
  - `.relations-tag-bar`：`display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: 0.4rem; min-width: 0;`
  - `.relations-tag-rail-wrap`：`position: relative; min-width: 0; overflow: hidden;`；右侧附加 `1.5rem` 宽度纯渐变柔隐遮罩（`::after { background: linear-gradient(to right, transparent, var(--surface-3)); pointer-events: none; }` — 与抽屉底色同色、**零 `backdrop-filter`**！）。
  - `.relations-tag-rail`：`display: flex; align-items: center; gap: 0.35rem; overflow-x: auto; overscroll-behavior-x: contain; scrollbar-width: none; padding: 0.1rem 1.25rem 0.1rem 0;`（`&::-webkit-scrollbar { display: none; }`）。
  - `.relations-tag-pill`：
    - `display: inline-flex; align-items: center; gap: 0.3rem; flex: 0 0 auto; height: 2rem;`（触控端 `@media (max-width: 600px), (pointer: coarse)` 设为 `min-height: 2.25rem` 配合纵向呼吸留白，单行紧凑不过高）；
    - `padding: 0 0.7rem; border-radius: var(--radius-pill, 999px); border: 1px solid var(--border-subtle); background: var(--surface-2); color: var(--ink-secondary); font-size: var(--text-micro, 0.75rem); font-weight: 500; white-space: nowrap;`
    - **激活态（`.is-active`）**：沿用 Design System v3.0 柔和主胶囊反色 — Dark `background: #EDEEF0; color: #111216; border-color: transparent;` / Light `background: #181A1F; color: #FFFFFF; border-color: transparent;`（`font-weight: 600`）。
    - **特别关注图标**：仅 `tagId === -10` 在名称前展示 `0.75rem`（`12px`）单色 `<Star />`（跟随 `currentColor`，绝不使用刺眼亮黄！）。
    - **成员计数**：`<span class="tag-pill-count">{{ tag.count }}</span>`（`font-size: 0.7rem; opacity: 0.72; font-variant-numeric: tabular-nums;`）。
  - `.relations-manage-tags-btn`：`width: 2rem; height: 2rem; min-width: 2rem; min-height: 2rem;`（移动端 `2.25rem`），`border-radius: 999px; border: 1px solid var(--border-subtle); background: var(--surface-2); color: var(--ink-secondary);`（hover `background: var(--surface-hover); color: var(--ink);`）。
- **加载骨架态**：首次拉取 `relation.tags()` 时在同高度行渲染 4 枚圆角 `UiSkeleton` 胶囊（`height: 2rem`），杜绝抽屉内容垂直跳动。

#### 搜索词输入时的诚实语义视觉表现
- B 站 `/x/relation/followings/search` 为全量关注搜索，不支持按分组过滤。因此当 `model.appliedKeyword.length > 0`（或输入框有非空词且触发搜索）时：
  1. 分组条添加 `.is-search-dimmed`（`opacity: 0.52; transition: opacity 150ms ease;`），且高亮状态临时回归至「全部关注」（不再把某具体分组标为高亮，避免制造“仅搜当前分组”的错觉）；
  2. 在搜索框与分组条之间（或分组条正下方）渲染一行克制静音提示（`data-testid="relations-search-scope-hint"`, `role="status"`）：`正在全部关注中搜索`（`font-size: 0.72rem; color: var(--muted); padding-left: 0.15rem;`）；
  3. 用户在搜索态下点击任意分组胶囊时，自动清空搜索词并立即切入该分组；用户点击搜索框 `×` 清空搜索词后，无缝恢复搜索前选中的分组。

#### 列表行内分组按钮与 `320×640` 抽屉行宽验算
- **渲染门控**：仅在 `model.isSelf && model.activeTab === 'followings' && user.following` 时，在 `.relation-user-row` 右侧 `.relation-row-actions` 内渲染极简 `.relation-group-btn`（`<FolderCog />` 或 `<MoreHorizontal />` `0.9rem` 图标，`aria-label="设置关注分组"`，`data-testid="relation-row-group-btn"`）；取关瞬间平滑隐藏（`0 DOM`），保留该行便于一键回关。
- **`320×640`（抽屉净宽 `280px`）精确算账**：
  - 行内结构：`grid-template-columns: minmax(0, 1fr) auto; gap: 0.45rem; padding: 0.6rem 0.2rem;`
  - 左 `.user-identity-btn`：`avatar 36px`（`<= 360px` 略收至 `2.25rem`）+ `gap 8px` + `.user-copy`
  - 右 `.relation-row-actions`：`display: inline-flex; align-items: center; gap: 0.3rem;`
    - `.relation-follow-btn`：`max-width: 4.5rem`（`72px`）
    - `.relation-group-btn`：`2.125rem × 2.125rem`（`34×34px`，配合 `::after` 隐形热区扩至 `44px`、`border-radius: 999px`、`background: var(--surface-2)`、`border: 1px solid var(--border-subtle)`）
  - **剩余给昵称与签名宽度**：`280 - 6 (padding) - 44 (avatar+gap) - 7 (row gap) - 111 (72+5+34 actions) = 112px`（单行稳定呈现 8 个中文字符 + 省略号，`overflowPx: 0`）。

---

### 3.2 `SpacePageView.vue` — 他人已关注 UP 主空间快捷分组入口
- **严格 `0 DOM` 门控**：仅在 `!model.isSelf && model.profile.following === true` 时渲染 `.space-group-btn`（`data-testid="space-follow-group-btn"`，`aria-label="设置关注分组"`）；未关注、未登录或自己空间 **严格 `0 DOM`**。
- **视觉形态**：紧凑圆形/柔和胶囊次级按钮（`<FolderCog />` `0.95rem` 图标；桌面端 `min-height: 2.375rem; padding: 0 0.75rem;` 可显示纯图标或 `图标 + 分组`，**推荐桌面显示 `图标 + 分组`、手机 `<= 680px` 保持等高 `44×44px` 图标钮或紧凑 `分组` 胶囊**，视觉低噪不抢 `已关注` 主位）。
- **必改响应式 CSS 陷阱预防（`SpacePageView.vue:931, 1405-1406`）**：
  原代码在 `@media (max-width: 680px)` 中写了 `.profile-actions :deep(button) { width: 100%; }`，若直接加入第二个按钮会导致两个按钮双双拉满 100% 堆叠！**必须同步更新为**：
  ```css
  .profile-actions {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    flex-shrink: 0;
  }

  .space-group-btn {
    min-height: 2.375rem;
    min-width: 2.375rem;
    padding: 0 0.75rem;
    border-radius: var(--radius-pill, 999px);
    background: var(--surface-2);
    border: 1px solid var(--border-subtle);
    color: var(--ink-secondary);
    white-space: nowrap;
  }

  @media (max-width: 680px) {
    .profile-actions {
      grid-column: 1 / -1;
      display: flex;
      width: 100%;
    }
    .profile-actions .follow-btn {
      flex: 1 1 auto;
      width: auto;
    }
    .profile-actions .space-group-btn {
      flex: 0 0 auto;
      min-width: 2.75rem;
      min-height: 2.75rem;
      padding: 0 0.85rem;
    }
  }
  ```
- **`320×640` 算账**：卡片内净宽 `238px` → `.follow-btn`（`~154px` 弹性）+ `8px` gap + `.space-group-btn`（`~76px` `图标+分组` 或 `44px` 图标）= **`238px`**，单行齐整、`0px` 溢出！

---

### 3.3 新建 `FollowGroupDialog.vue`（基于 `UiDialog`，对齐 `CloudFolderMoveDialog` 工艺）

位于 `apps/web/src/pages/space/components/FollowGroupDialog.vue`，支持两种受控模式（`mode: 'assign' | 'manage'`），完全基于 `UiDialog`（`Surface-3` 弹窗、`16px` 圆角、居中固定头部 + `×` 关闭、支持 `Escape` 关闭）。

#### Mode A：`mode === 'assign'` — 设置 UP 主关注分组（标题：`设置关注分组`）
1. **目标摘要行**（`data-testid="follow-group-target-hint"`）：单行静音截断展示目标 UP 主昵称（`0.78rem`, `var(--muted)`, `overflow: hidden; text-overflow: ellipsis; white-space: nowrap;`）。
2. **报错条**（仅出错时渲染，`role="alert"`）：`Surface` 柔和 `--danger-soft` + `var(--danger)` 圆角提示条（走 `humanizeAppError`，含 `22101–22104` 映射）。
3. **可滚多选分组列表**（`max-height: min(19rem, 44dvh); overflow-y: auto; overscroll-behavior: contain;`, **0 `backdrop-filter`**，`display: grid; grid-template-columns: minmax(0, 1fr);`）：
   - **置顶「特别关注」行**（`tagId === -10`，`data-testid="follow-group-special-row"`）：
     - 行高 **`min-height: 2.75rem`（`44px`）**，`display: grid; grid-template-columns: auto 1rem minmax(0, 1fr) auto; align-items: center; gap: 0.55rem; padding: 0.5rem 0.65rem;`
     - `UiCheckbox` + 单色 `<Star />`（选中时使用克制 `--accent` / `--ink`）+ `特别关注`（`font-weight: 550`）+ 右侧 `tabular-nums` 计数（`12`）；
     - 底部以 `1px solid var(--border-strong)` 与下方自定义分组做温和区分（不搞彩色边框卡片）。
   - **自定义分组复选行**（`tagId > 0`，`data-testid="follow-group-option-row"`）：
     - 行高 **`min-height: 2.75rem`（`44px`）**，行间发丝线 `1px solid var(--border-subtle)`（末行透明）；
     - `UiCheckbox` + `<Folder />`（`15px`, `var(--muted)`）+ 单行省略分组名（`min-width: 0`）+ 右侧 `tabular-nums` 成员数；
     - 整行 `<label>` 可点击切换勾选，hover `var(--surface-hover)`，`:focus-within` 柔和聚焦环。
   - **默认分组语义说明**（列表下方极简一行）：`未勾选任何分组时，将自动归入默认分组`（`0.72rem`, `var(--muted)`）。
4. **底部极简内联「+ 新建分组」行**（`data-testid="follow-group-inline-create"`）：
   - 布局：`display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 0.5rem; align-items: center; padding-top: 0.5rem; border-top: 1px solid var(--border-subtle);`
   - 输入框：**严禁裸下划线！** 必须为 `Surface-2` 圆角 `10px` 输入框（`min-height: 2.375rem; padding: 0 0.75rem; border: 1px solid var(--border-subtle); border-radius: var(--radius-sm, 10px); background: var(--surface-2); color: var(--ink); font-size: 0.8125rem;`），`maxlength="16"`，`placeholder="+ 新建分组（最多 16 字）"`；
   - 右侧紧凑 `添加` 按钮（`Surface-2` 次级胶囊，`min-height: 2.375rem; padding: 0 0.85rem;`，空串或提交中 disabled；新建成功自动追加到列表并默认勾选！）。
5. **底部操作栏（`.dialog-footer`）**：`display: flex; justify-content: flex-end; gap: 0.5rem; padding-top: 0.25rem;` → `取消`（次级胶囊）+ `保存`（`.primary` 柔和胶囊，提交中 `:loading`）。

#### Mode B：`mode === 'manage'` — 管理关注分组（标题：`管理关注分组`）
1. **可滚分组管理列表**（`max-height: min(21rem, 48dvh); overflow-y: auto; overscroll-behavior: contain;`）：
   - **系统内置分组行（`tagId <= 0`：`特别关注 -10`、`默认分组 0`）**：
     - 行高 `min-height: 2.75rem`（`44px`），`display: grid; grid-template-columns: 1rem minmax(0, 1fr) auto auto; align-items: center; gap: 0.55rem;`
     - `<Star />` / `<Users />` + 分组名 + `tabular-nums` 计数 + 静音徽文 `系统`（`0.72rem`, `var(--muted)`）。
     - **铁律**：系统分组行内 **严格 `0 DOM` 编辑图标按钮、严格 `0 DOM` 删除图标按钮**！
   - **自定义分组行（`tagId > 0`，`data-testid="follow-group-manage-row"`）**：
     - **浏览态**：`<Folder />` + 单行省略分组名 + `tabular-nums` 计数 + 右侧两枚紧凑图标按钮（`<Pencil />` `aria-label="重命名分组"`、`data-testid="follow-group-rename-btn"`；`<Trash2 />` `aria-label="删除分组"`、`data-testid="follow-group-delete-btn"`，hover `background: var(--danger-soft); color: var(--danger);`）。按钮尺寸桌面 `32×32px` / 手机 `34×34px`（配合触控留白），无拥挤。
     - **行内重命名编辑态**：点击 `<Pencil />` 后该行原地切换为 `Surface-2` `10px` 圆角输入框（`maxlength="16"`，自动聚焦，`Enter` 提交、`Escape` 取消编辑而不关闭外层弹窗！）+ 紧凑 `保存` / `取消` 图标或短按钮。
2. **底部内联「+ 新建分组」行**：与 Mode A 100% 同构复用。
3. **删除自定义分组二次确认弹窗（`data-testid="follow-group-delete-dialog"`）**：
   - 基于 `UiDialog`（标题：`删除分组`）；
   - 正文（清晰诚实 B 站语义）：`确定删除分组「{{ target.name }}」吗？删除分组不会取消关注 UP 主，原成员将自动归入默认分组。`
   - 底部双按钮：
     - **`取消`（`data-testid="follow-group-delete-cancel"`）**：打开弹窗时 **`nextTick(() => cancelBtnRef.value?.focus())` 严锁默认焦点**！
     - **`确认删除`（`data-testid="follow-group-delete-confirm"`）**：`.ui-button.danger`（柔和 `--danger-soft` 底 + `--danger` 文字与细边框，绝无刺眼纯红块）。

#### `320×640` 弹窗像素预算核验（`UiDialog` 内净宽 **`248px`**）
| 区域 | 组成拆分 | 像素合计 | 结论 |
| :--- | :--- | :---: | :---: |
| Assign 复选行 | `20px (checkbox) + 8px + 16px (icon) + 8px + 148px (名称 minmax) + 8px + 40px (计数)` | **`248px`** | ✅ 0 溢出、`44px` 行高 |
| Manage 自定义行 | `16px (icon) + 8px + 114px (名称 minmax) + 8px + 30px (计数) + 4px + 32px (编) + 4px + 32px (删)` | **`248px`** | ✅ 0 溢出、`44px` 行高 |
| 内联新建分组行 | `176px (Surface-2 输入框 minmax) + 8px (gap) + 64px (添加钮)` | **`248px`** | ✅ 0 溢出、零裸下划线 |
| 删除确认双按钮 | `72px (取消) + 8px (gap) + 92px (确认删除)` 右对齐 | **`172px <= 248px`** | ✅ 0 溢出、焦点锁「取消」 |

---

## 四、推荐 `data-testid` 契约清单（便于单测与 Gate 3 自动化核验）

| 组件 | 推荐 `data-testid` |
| :--- | :--- |
| `PlayerView.vue` / `VideoDetailView.vue` | 复用 `.hud-toast`、`resume-banner` |
| `PgcFollowView.vue` | `pgc-status-filter-tabs`、`pgc-status-tab-0..3`、`pgc-card-status-1..3`、`pgc-card-unfollow` |
| `VideoInteractBar.vue` | `pgc-follow-btn`（已有）、`pgc-follow-status-menu`、`pgc-bar-status-1..3`、`pgc-bar-unfollow` |
| `SpaceRelationsDrawer.vue` | `relations-tag-bar`、`relations-tag-rail`、`relations-tag-pill-all`、`relations-tag-pill-{tagId}`、`relations-manage-tags-btn`、`relations-search-scope-hint`、`relation-row-group-btn` |
| `SpacePageView.vue` | `space-follow-group-btn` |
| `FollowGroupDialog.vue` | `follow-group-dialog`、`follow-group-target-hint`、`follow-group-special-row`、`follow-group-option-row`、`follow-group-inline-input`、`follow-group-inline-submit`、`follow-group-save-btn`、`follow-group-manage-row`、`follow-group-rename-btn`、`follow-group-delete-btn`、`follow-group-delete-dialog`、`follow-group-delete-cancel`、`follow-group-delete-confirm` |

---

## 五、Gate 3 实屏视觉验收自检表（签发门槛：`>= 90/100` 且 Part A `8/8 PASS`）
- [ ] **Pillar 1**：自动续播 `.hud-toast` 在 `320×640` 嵌入舞台单行不截断、不撞 `.overlay-controls`、零 `backdrop-filter`；关闭自动续播时 `.resume-banner` 单/多 P 续播文案在 `320×640` `0px` 溢出。
- [ ] **Pillar 2**：`PgcFollowView` `全部 · 想看 · 在看 · 看过` 在 `320×640` 单行零折行（`201px <= 262px`）、触控高 `44px`、封面 100% 零贴纸、卡片 `···` 弹层左缘勾选对齐且零漂移；`VideoInteractBar` 已追番状态菜单在 `320×640` & `1440×900` 均零裁切零溢出。
- [ ] **Pillar 3**：`!isSelf` / `followers` / 未关注态严格 `0 DOM`；`isSelf + followings` 分组条单行可滑带右渐隐、搜索态淡化并明示「正在全部关注中搜索」；`SpacePageView` `<= 680px` `.follow-btn` + `.space-group-btn` 单行齐平不堆叠；`FollowGroupDialog` 在 `320×640`（`248px` 内宽）与 `1440×900` 下双模式均 `44px` 行高、`0px` 溢出、系统分组 `0 DOM` 删改钮、删除自定义分组确认框 `activeElement === follow-group-delete-cancel`。
- [ ] **工程与主题卫生**：`check:ui-rules` PASS（0 越界 `box-sizing`）、0 滚动 `backdrop-filter`、0 `contain: layout` 包裹 `UiPopover`、0 `v-html`、0 英文裸错泄漏、Dark Obsidian & Light Porcelain 对比度全部 `>= 4.5:1`。
