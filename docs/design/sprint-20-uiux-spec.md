# MiaoBili Sprint 20 UI/UX 工艺与视觉规约（Design System v3.0）

- **适用分支**：`sprint/20-bili-polish-playback`
- **基准规范**：`docs/design/ui-craft-skill.md`、`docs/design/design-system-v3.md`、`packages/ui/src/tokens.css`
- **产品需求来源**：`docs/product/sprint-20-prd.md`
- **验收标准**：五档视口（Desktop `1440×900`、Pad `1138×710` & `710×1138`、Phone `390×844` & `320×640`）× 双主题（Obsidian Dark `#0E0F12` / Porcelain Light `#F6F7F9`），视觉终审 **`>= 90 / 100`** 且 **Part A 8/8 零违例**。

---

## 0. 全局基线、`320×640`（`262px`）数学红线与工程避坑铁律

### 0.1 双主题色阶与语义克制约束（锁定 `packages/ui/src/tokens.css`）

| 层级 / 语义 | Obsidian Dark (`[data-appearance="dark"]`) | Porcelain Light (`:root`) | Sprint 20 落位组件 |
| :--- | :--- | :--- | :--- |
| **Canvas (`--bg-canvas`)** | `#0E0F12` | `#F6F7F9` | 页面主底布 |
| **Surface-1 (`--surface-1`)** | `#16171C` | `#FFFFFF` + `--shadow-sm` | 稍后再看 `.wl-toolbar` 卡片、全站错误/空态卡 |
| **Surface-2 (`--surface-2`)** | `#1F2128` | `#ECEEF2` | 稍后再看 `···` 触发钮、全站终态静音提示卡、目标夹列表行 hover 前占位 |
| **Surface-3 (`--surface-3`)** | `#272932` + `--shadow-md` | `#FFFFFF` + `--shadow-md` | 云端收藏/稍后再看 `···` `UiPopover`、`VideoTileContextMenu`、「选择目标收藏夹」与危险确认 `UiDialog` |
| **Stage Floating Pill** | `rgba(22, 23, 28, 0.86)` + `1px solid rgba(255,255,255,0.12)` | 同右（视频舞台恒为暗色影院语境） | 直播间自动换线/自动降档无打扰静音状态胶囊（**零 `backdrop-filter`**） |
| **Danger (`--danger` / `--danger-soft`)** | `#F07A74` / `13%` | `#C53932` / `9%` | 稍后再看「清空稍后再看」菜单项、清理失效与清空稍后再看确认弹窗 `.ui-button.danger` |

### 0.2 `320×640` 净宽基准与 CSS Grid / Containment 强制加固清单

最窄实测净宽红线：**`PageFrame` 净宽 `262px`（`29..291px`）**、**`ModalDialog` 内部 `.modal-body` 净宽 `248px`**、**嵌入式 `16:9` 直播舞台净高 `147.4px`**。

**强制代码加固清单（防 320px 撑破与 `S17-UX1-01` 浮层漂移）**：
1. `apps/web/src/pages/favorites/components/WatchLaterView.vue:346` → **必须将 `.wl-grid` 的 `contain: layout style;` 修正为 `contain: style;`**（严禁 `contain: layout` 破坏 `VideoTileContextMenu` / `UiPopover` 定位！）；同时为 `.watch-later-page`、`.watch-later-content` 补齐 `grid-template-columns: minmax(0, 1fr); min-width: 0;`；
2. `apps/web/src/pages/favorites/components/CloudFavoritesView.vue` → 保持 `.video-grid` 仅用 `contain: style;`；为 `.target-folder-list` 显式声明 `grid-template-columns: minmax(0, 1fr); min-width: 0;`；
3. `apps/web/src/pages/live/components/LiveRoomView.vue` → 保持 `.room-stage-col` `grid-template-columns: minmax(0, 1fr); min-width: 0;` 与 `.live-controls` `<= 380px` 单行 `243.2px <= 262px` 防线；
4. **通用铁律**：0 组件侧 `box-sizing: border-box`（`check:ui-rules` 100% PASS）、0 滚动层 `backdrop-filter`、0 `v-html`、0 封面叠加按钮/角标。

---

## 一、Pillar 1：直播间自动换线 / 降档状态反馈与多线路菜单克制工艺（`LiveRoomView.vue`）

### 1.1 自动换线 / 自动降档静音状态胶囊（`.stage-auto-notice`）

**核心原则**：0 弹窗打断、0 新增常驻按钮、0 红色闪屏报错、绝不遮挡中心加载圈（`50%`）、手势 HUD（`30–40%`）或底部 `.live-controls`！

1. **精准定位与层叠顺序**：
   - 锚定舞台顶部居中：`position: absolute; top: 0.75rem; left: 50%; transform: translateX(-50%); z-index: 5; pointer-events: none;`（严格高于 `.stage-brightness-dimmer (z:2)` 与 `.stage-center-status (z:3)`，低于全屏顶部交互或底部 `.live-controls (z:6)`）；
   - 当全屏态触控手势 HUD（`.live-gesture-hud`）正在显示时，隐藏或让位 `.stage-auto-notice` 防止视觉重叠。
2. **两态克制视觉（暗色静谧胶囊，零 `backdrop-filter`）**：
   - **切换进行态（Tier 1 换线 / Tier 2 降档中）**：左侧 `12px` `<UiSpinner />` + 单行静音文案，如 `正在切换至线路 2…` / `当前线路不兼容，正在切换备用线路…`；期间舞台保持平滑 `buffering`，**严禁闪出红色报错覆层**！
   - **切换完成轻提示（自动降档或换线成功起播后展示 `3s` 自动平滑淡出）**：左侧 `13px` `<Check />` 或 `6px` 柔和圆点 + `已自动切换至蓝光画质` / `已自动切换至流畅线路`（遵守 `prefers-reduced-motion` 无弹跳）。

```css
/* LiveRoomView.vue — 舞台顶部自动容错轻提示胶囊（0 backdrop-filter） */
.stage-auto-notice {
  position: absolute;
  top: 0.75rem;
  left: 50%;
  transform: translateX(-50%);
  z-index: 5;
  display: inline-flex;
  align-items: center;
  gap: 0.45rem;
  max-width: calc(100% - 1.5rem);
  padding: 0.375rem 0.8rem;
  border-radius: var(--radius-pill, 999px);
  border: 1px solid rgba(255, 255, 255, 0.12);
  background: rgba(22, 23, 28, 0.86);
  color: #F2F3F5;
  font-size: var(--text-micro, 0.75rem);
  font-weight: 500;
  line-height: 1.35;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  box-shadow: 0 6px 18px rgba(0, 0, 0, 0.36);
  pointer-events: none;
  user-select: none;
}

.stage-auto-notice-spinner {
  width: 0.75rem;
  height: 0.75rem;
  border-width: 1.5px;
  color: #B4B8C2;
  flex-shrink: 0;
}

.stage-auto-notice-text {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}

@media (max-width: 380px) {
  .stage-auto-notice {
    top: 0.5rem;
    padding: 0.25rem 0.65rem;
    font-size: 0.7rem;
  }
}
```

### 1.2 多线路菜单文案洁净度与 `320×640`（`147px` 舞台高度）防裁切规则

1. **0 协议技术词暴露**：混合 `hls-fmp4` + `hls-ts` 最多 `6` 条线路统一使用自然中文标签：**`主线` / `线路 2` / `线路 3` / `线路 4` / `兼容线路 5` / `兼容线路 6`**（或 `主线`–`线路 6`），**严禁向用户展示 `fmp4` / `ts` / `MSE` / `avc` / `hevc` / `hls`**！
2. **`320×640` 控制栏守卫**：保持 Sprint 19 验证通过的 `<= 380px` 紧凑控制栏规则（`243.2px <= 262px`，`btnsOverflowStage: []`），绝不因新增按钮或加宽线路标签撑破单行。
3. **6 条线路菜单在 `320×640` 嵌入式舞台（高仅 `147.4px`）防截断**：
   - `320×640` 非全屏下 `.stage-box` 高度仅 `147.4px` 且有 `overflow: hidden`，6 项 × `36px` = `216px` 直接向上展开必然切掉上方选项！
   - **必须为 `.line-menu` / `.quality-menu` 增加内部滚动高度封顶**：
     ```css
     .quality-menu,
     .line-menu {
       max-height: min(14rem, calc(100% - 3.25rem));
       overflow-y: auto;
       overscroll-behavior: contain;
     }
     @media (max-width: 480px) {
       .live-room-page:not(.is-fullscreen) .quality-menu,
       .live-room-page:not(.is-fullscreen) .line-menu {
         max-height: 5.75rem; /* 适配 147px 嵌入式舞台，内部丝滑滚动可见全部 6 线 */
       }
       .live-room-page:not(.is-fullscreen) .quality-opt {
         min-height: 1.85rem;
         padding: 0.25rem 0.55rem;
         font-size: 0.75rem;
       }
     }
     ```
4. **全线耗尽后的终态错误覆层**：仅当 Tier 1 换线 + Tier 2 降档全部失败时展示干净中文提示（如 `直播流暂时中断，请尝试切换画质或刷新`）+「刷新流」与可选「切换画质」柔和胶囊，绝不裸露 `HLS_PLAYLIST_HTTP_*` 或 `SOURCE_BUFFER_ERROR`。

---

## 二、Pillar 2：全站中文化错误提示视觉一致性规范（0 新增页面像素）

本支柱严格实现 **0 新增控件、0 布局变更**，统一收口全站 28+ 处异常文案的视觉与排版纪律：

| 错误类型 | 视觉容器规范 | 重试按钮规则 | 文案长度与洁净红线 |
| :--- | :--- | :--- | :--- |
| **可重试错误（断网 / 超时 / 风控 / 瞬时上游故障）** | 页面空态用 `Surface-1` 圆角 `16px` 卡（`var(--muted)` 文案）；已有列表顶部横幅用 `--danger-soft` + `var(--danger)` `12px` 圆角单行/双行条 | 保留轻量「重试」胶囊 | 单句收敛 **`<= 24` 汉字**（如 `请求过于频繁或触发安全校验，请稍后再试`、`网络连接异常，请稍后重试`），**0 英文异常栈 / API Code** |
| **鉴权失效（`-101` / `AUTH_REQUIRED`）** | 居中 `Surface-1` 引导卡 | 展示主胶囊「去登录」（隐藏无效「重试」） | 统一为 `请先登录 B 站账号` / `登录状态已失效，请重新登录 B 站账号` |
| **确定性终态（`-404` 已删 / `12002` 关闭评论 / `22115` 隐私限制）** | `Surface-2` 中性静音圆角卡（`var(--muted)` 文案 + 静音图标，**严禁红色 `--danger` 报警样式**） | **严格隐藏无效「重试」按钮** | 清晰克制中文（如 `内容已不存在或已被删除`、`该内容已关闭评论区`、`原评论可能已被删除或折叠`） |
| **行内轻提示 Toast（如 `11201` 重复收藏 / 配额提示）** | 复用 `Surface-3` 胶囊 Toast（`border: 1px solid var(--border-strong); box-shadow: var(--shadow-md);`） | 仅鉴权缺省时附轻量「去登录」 | 单行省略不爆宽（`<= 18` 汉字，如 `该视频已在目标收藏夹中`） |

---

## 三、Pillar 3：云端收藏夹整理 + 稍后再看清空闭环

### 3.1 云端收藏夹「清理失效视频」（`CloudFavoritesView.vue`）

1. **零头部新增按钮**：仅当 `selectedFolder.ownership === created`（含默认收藏夹）时，在既有 `.cloud-more-popover`（`CloudFavoritesView.vue:313-333`）内、`编辑收藏夹` 与 `删除收藏夹` 之间新增 1 项：
   - 图标 `<Eraser aria-hidden="true" />` + 文案 `清理失效视频`（普通菜单项样式，非危险红，避免与下方 `删除收藏夹` 混淆；当 `selectedFolder.mediaCount === 0 || model.cleaningInvalid` 时禁用）；
   - 订阅他人收藏夹（`ownership === collected`）**严格 `0 DOM`**！
2. **清理失效二次确认弹窗（`UiDialog`，`title="清理失效视频"`）**：
   - 正文（`0.875rem`, `line-height: 1.6`, `var(--ink-secondary)`）：`将从「{{ model.selectedFolder?.title }}」中永久移除全部已失效视频，此操作不可撤销。`
   - 底部按钮行：左 **`取消`**（**默认焦点强制锁定在「取消」**，`nextTick(() => cancelCleanBtnRef.value?.focus())`），右 **`确认清理`**（`.ui-button.danger`，`:loading="model.cleaningInvalid"`）。

### 3.2 视频卡片「移至其他收藏夹 / 复制到收藏夹」与「选择目标收藏夹」弹窗

1. **封面 0 污染 + 严格 3 重前置条件（其他页面 0 DOM）**：
   - 仅当同时满足 ① 在 `CloudFavoritesView` 自建夹（`ownership === created`）、② 非失效视频且具备有效 `aid`、③ 用户拥有 **`>= 2` 个自建收藏夹** 时，在 `VideoTileContextMenu.vue` 既有单例 `···` 菜单的 `移出此收藏夹` 上方渲染：
     - `<FolderInput aria-hidden="true" /><span>移至其他收藏夹</span>`
     - `<Copy aria-hidden="true" /><span>复制到收藏夹</span>`
   - 首页、搜索、历史、空间、稍后再看、订阅他人收藏夹、仅 1 个自建夹用户均 **严格 `0 DOM`**！
2. **「选择目标收藏夹」`UiDialog` 工艺（`title = mode === move ? 移动至收藏夹 : 复制至收藏夹`）**：
   - 顶部明确操作语境：弹窗标题清晰标明 **`移动至收藏夹`** 或 **`复制至收藏夹`**，其下配 1 行静音源视频摘要（`.target-video-hint`，`font-size: 0.78rem; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap;`）；
   - 目标夹列表（`.target-folder-list`）：
     - `display: grid; grid-template-columns: minmax(0, 1fr); gap: 0.25rem; max-height: min(20rem, 48dvh); overflow-y: auto; overscroll-behavior: contain; padding: 0.15rem 0;`（**零 `backdrop-filter`**，仅列出 `folder.id !== currentFolderId` 的自建收藏夹）；
     - 单行按钮（`.target-folder-row`）：
       - `display: grid; grid-template-columns: 1rem minmax(0, 1fr) auto; align-items: center; gap: 0.625rem; width: 100%; min-height: 2.75rem; padding: 0.5rem 0.75rem; border: 0; border-radius: var(--radius-xs, 8px); background: transparent; color: var(--ink); text-align: left; cursor: pointer;`
       - hover / focus-visible：`background: var(--surface-hover);`；提交中禁用整表并在被点行右侧将计数切换为 `14px` `<UiSpinner />` 防重复提交；
       - 左列：`16px` `<Folder />`（`var(--muted)`）；
       - 中列：目标夹名称（`0.875rem; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0;`）+ 私密夹附 `12px` `<Lock />`；
       - 右列：`{{ folder.mediaCount }} 个视频`（`0.75rem; color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap;`）。
   - **`320×640` 弹窗净宽验算（`ModalDialog` 宽 `288px`，`.modal-body` 净宽 `248px`）**：
     - 图标 `16px` + 间距 `18px` + 右计数 `58px` + 左右 padding `24px` = `116px` → 文件夹名净宽 **`132px`**（~10 汉字从容省略），`overflowPx === 0`，完整支持 `Escape` / 遮罩点击 / 键盘上下回车关闭与提交。

### 3.3 稍后再看 `WatchLaterView.vue` 工具栏收敛与 `320×640`（`262px`）数学锁死

1. **减法收敛策略（与 `CloudFavoritesView` 100% 视觉同源）**：
   - 将工具栏右侧操作统一收敛为 **2 主/次按钮 + 1 枚 `···` `UiPopover`**：
     - **`播放全部`**（主胶囊 `.primary`，`<Play />`）
     - **`加入队列`**（轻质胶囊 `.ghost-action`，`<ListPlus />`）
     - **`···` `UiPopover`**（`align="right"`，`aria-label="稍后再看更多操作"`，仅 `model.total > 0` 可用，内部收纳）：
       1. `<CheckCheck />` `清除已看完`（`:disabled="model.watchedCount === 0 || model.clearingViewed"`）
       2. `<hr class="popover-divider" />`
       3. `<Trash2 />` **`清空稍后再看`**（`.is-danger`，`:disabled="model.total === 0 || model.clearingAll"`）
2. **`320×640`（`W_avail = 262px`）单行精确像素算账**：
   - `.wl-toolbar` 内宽：`262 - 25.6 (左右 padding 0.8rem) - 2 (border) =` **`234.4px`**；
   - 第 1 行：`<span class="wl-count">共 {{ model.total }} 个视频</span>`（或桌面端左右分布，移动端自然占上行）；
   - 操作行 `.wl-actions`（`@media (max-width: 360px)` 设 `flex-wrap: nowrap; gap: 0.3rem;`）：
     - `播放全部`（`0.75rem`, `padding: 0 0.65rem`, `13px` 图标）= **`84px`**
     - `加入队列`（`0.75rem`, `padding: 0 0.5rem`, `13px` 图标）= **`78px`**
     - `···` 触发钮（`width: 2.375rem` = `38px`，`border-radius: 999px; background: var(--surface-2); border: 1px solid var(--border-subtle);`）= **`38px`**
     - 2 处间距 × `5px` = **`10px`**
     - **精确总宽**：`84 + 78 + 38 + 10 =` **`210px <= 234.4px`**（**富余 `+24.4px`！严格单行零换行、零截断、零页面溢流！**）。

```css
/* WatchLaterView.vue — 320px 单行锁死 + 修复 S17-UX1-01 containment 隐患 */
.watch-later-page,
.watch-later-content {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  min-width: 0;
}

.wl-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(13.5rem, 1fr));
  gap: 1.35rem 1rem;
  contain: style; /* 严禁 contain: layout，确保卡片与工具栏 Popover 定位精准 */
}

.wl-more-popover :deep(.ui-popover-trigger) {
  width: 2.25rem;
  min-width: 2.25rem;
  height: 2.25rem;
  min-height: 2.25rem;
  padding: 0;
  border-radius: var(--radius-pill, 999px);
  border: 1px solid var(--border-subtle);
  background: var(--surface-2);
  color: var(--ink-secondary);
}

@media (max-width: 600px) {
  .wl-actions {
    width: 100%;
    justify-content: space-between;
  }
  .wl-actions-primary {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }
  .wl-more-popover :deep(.ui-popover-trigger) {
    width: 2.5rem;
    min-width: 2.5rem;
    height: 2.5rem;
    min-height: 2.5rem;
  }
}

@media (max-width: 360px) {
  .wl-actions {
    flex-wrap: nowrap;
    gap: 0.3rem;
  }
  .wl-actions-primary {
    gap: 0.3rem;
  }
  .play-all-btn {
    padding: 0 0.65rem;
    font-size: 0.75rem;
    min-height: 2.375rem;
  }
  .ghost-action {
    padding: 0 0.5rem;
    font-size: 0.75rem;
    min-height: 2.375rem;
  }
  .wl-more-popover :deep(.ui-popover-trigger) {
    width: 2.375rem;
    min-width: 2.375rem;
    height: 2.375rem;
    min-height: 2.375rem;
  }
}
```

3. **「清空稍后再看」强确认弹窗（`UiDialog`，`title="清空稍后再看"`）**：
   - 正文：`确定清空全部 {{ model.total }} 个稍后再看视频吗？此操作将同步清空 B 站云端列表且不可撤销。`
   - 底部按钮行：左 **`取消`**（**强制默认聚焦**：挂载后 `nextTick(() => cancelClearAllRef.value?.focus())`），右 **`确认清空`**（`.ui-button.danger`，`:loading="model.clearingAll"`）。

---

## 四、五档视口 × 双主题对照矩阵

| 视口 | Pillar 1（直播自动容错 & 多线路） | Pillar 2（全站中文化错误） | Pillar 3（云端整理 & 稍后再看清空） |
| :--- | :--- | :--- | :--- |
| **Desktop `1440×900`** | 顶部静音胶囊不遮控件；6 线路菜单平滑可滚，零协议词 | 统一中文单句 `<= 24` 字；终态隐重试钮 | 收藏 `···` 含「清理失效」；卡片 `···` 含移动/复制；目标夹弹窗清爽；稍后再看 `播放全部 + 加入队列 + ···` |
| **Pad 横 `1138×710`** | 同 Desktop；全屏自动切换胶囊与亮度/音量 HUD 互不重叠 | 同 Desktop | 同 Desktop，触控行高 `>= 44px` |
| **Pad 竖 `710×1138`** | 舞台顶胶囊居中省略不折行 | 同 Desktop | 目标夹弹窗居中，稍后再看工具栏单行舒展 |
| **Phone `390×844`** | 控制栏单行；6 线路菜单内滚不越出舞台 | 窄屏中文不爆宽 | 稍后再看操作行单行；目标夹弹窗 `44px` 行高易点 |
| **Phone `320×640`** | **控制栏 `243.2px <= 262px`**；6 线菜单 `5.75rem` 内滚防截断 | 0 长串英文溢出 | **稍后再看操作行 `210px <= 234.4px` 单行零折行**；目标夹弹窗内宽 `248px` 零溢出 |

---

## 五、Sprint 20 Gate 3-A 视觉与工程自检红线（100% 强制通过）

- [ ] **`check:ui-rules` 100% PASS**：零组件侧 `box-sizing: border-box`。
- [ ] **0 `contain: layout` 污染浮层**：`WatchLaterView.vue` `.wl-grid` 已从 `contain: layout style` 修正为 `contain: style`；`CloudFavoritesView.vue` 保持 `contain: style`。
- [ ] **0 滚动层 `backdrop-filter`**（直播顶部提示胶囊、目标夹列表、确认弹窗与菜单均禁用）。
- [ ] **0 `v-html` & 0 裸露英文协议/错误码**：直播线路菜单零 `fmp4`/`ts`/`MSE`；全站错误提示零 `Bilibili returned API code` / `HLS_*` / `BOOTSTRAP_FAILED` / `Failed to fetch`。
- [ ] **严格 `0 DOM` 权限边界**：订阅他人夹 0「清理失效」、0「移动/复制」；单自建夹用户与非收藏页 0「移动/复制」；失效视频卡 0「移动/复制」；直播自动切换非触发态 0 胶囊 DOM。
- [ ] **高危安全默认焦点**：`清理失效视频` 与 `清空稍后再看` 二次确认 `UiDialog` 默认焦点**严格锁定在 `取消`**，确认钮使用克制 `.ui-button.danger`。
- [ ] **`320×640` 铁律**：全站 `overflowPx === 0`；直播控制栏 `<= 262px` 且 6 线路菜单可滚不裁切；稍后再看操作行 `210px <= 234.4px` 单行零换行；目标夹弹窗 `<= 288px` 零溢出。
- [ ] **终审门槛**：五档视口 × 双主题 Playwright 实拍评审 **`>= 90 / 100`** 且 **Part A 8/8 PASS**。
