# MiaoBili 0.4.1 纯 TS Signals UI 迁移交接进度

> **工作分支**：`refactor/0.4.1`（隔离 Worktree `/home/miaospring/.paseo/worktrees/2z2fruta/ts-ui-migration`，Paseo Workspace `wks_62b77089b1254056`）  
> **基线提交**：`6d8dfca`（`refactor/0.4.0`）  
> **统一编译目录**：`CARGO_TARGET_DIR=/data/sdd1/.miaobili-m0-target`（禁止在 `/` 下新建独立 target；子 Agent 禁止并发运行 `cargo build/test`）

---

## 阶段总览

| 波次 | 里程碑 | 状态 | Commit | 已清场的关键 Rust UI |
|---|---|---|---|---|
| **M0** | 原生底座 + L1 原语 + `Me` 试点 | ✅ 已通过审阅 | `116b669` | `src/me.rs`（-258 行）、`Row::Profile/Shortcuts/Links/Recent` |
| **Wave 1** | **M1** 全局壳层与浮层 + L2 公共原语 + `<TextInput>` + `VirtualGrid/List` + `<VideoCard>` | ✅ 已通过门禁 | `59d24ee` | 整删 `src/chrome.rs`（-425）、`src/chrome/navigation.rs`（-757）、`src/menu_ui.rs`（-1,122）、`src/app/popup.rs`（-397）；去绘制 `src/glass.rs`（-784）、`src/controls.rs` 迷你栏（-466）、`src/app/overlay_motion.rs`（-262）、`src/app/render.rs` 弹窗与菜单（-187） |
| **Wave 2** | **M2** `Settings` / `Login` / `Messages` / `Downloads` / `Plugins` & `Plugin` | ✅ 已通过门禁 | `e8da631` | 整删 `src/settings_ui.rs`（-3,225）、`ActionList.ts`（-123）、`Guest.ts`（-99）；清零 `src/library_ui.rs` 消息/下载 UI（-1,383）；清除 `src/extensions.rs` 主页面绘制（仅保留 `drawer=true` 临时抽屉兜底于 `src/drawer_extensions.rs` 供 M6 随 `src/drawer.rs` 整删）；删全部 15 个 M2 `Row`、`Header::Messages`、`WidgetTree.position` / `Mounted.positions` |
| **Wave 3** | **M3** `Home` / `Ranking` / `Search` + **M4** `Favorites` / `History` / `WatchLater` | 🟡 即将启动 | — | 目标：`src/tiles.rs`、`src/search_ui.rs`、`src/library_ui.rs`、`WidgetTree.transition` + 首次 release `perf` 对标 |
| **Wave 4** | **M5** 社区与图文 8 页 | ⬜ 待启动 | — | 目标：`src/social_ui.rs`、`src/tabs.rs`、`WidgetTree.lane` |
| **Wave 5** | **M6** 播放核心 + 总清场 + 终验 | ⬜ 待启动 | — | 目标：`src/watch.rs`（UI）、`src/drawer.rs`、`src/controls.rs`、`src/tracks/panel.rs`、`src/ui.rs`、`src/components.rs`、`WidgetTree`、`Plan.rows`、`scene.actions` |

---

## M0 已交付资产清单（供 Wave 1–5 直接复用）

### 1. Rust 底座与原生桥接
- **已启用官方 LIM 适配器**（[src/script.rs](../src/script.rs)）：`lim-liquid-glass-rquickjs`、`lim-app-interaction-rquickjs`、`lim-scroll-rquickjs`、`lim-motion-rquickjs`。
- **渐进图片桥**（[src/bindings/media_image.rs](../src/bindings/media_image.rs)、[src/images.rs](../src/images.rs)）：不透明 `assetKey`（`"m:N"`），支持封面/头像/QR 等角色、160 ms 淡入与重挂载保留。
- **封闭意图桥**（[src/bindings/ui_intents.rs](../src/bindings/ui_intents.rs)）：`__lim_ui_intents.emit(intent)` 支持 `go` / `replace` / `back` 及静态白名单 `run`（后续按最小权限显式追加命令，禁止通配符）。
- **双轨输入与滚轮仲裁**（[src/app/input.rs](../src/app/input.rs)）：`InteractionRegistry`（Press/Hover/Click）+ `ScrollStore` 与旧 `scene.actions` 共存无冲突。

### 2. TS 主题、图标、原生封装与 L1 组件原语
- **Theme / Motion Tokens**：`app/theme/tokens.ts`（与 `Palette` 1:1 对齐，`#RRGGBBAA`）、`app/theme/motion.ts`（曲线与弹簧预设）。
- **Lucide 图标库**（M0 72 个 + M1 补齐至 83 个）：`app/components/icons/lucide.ts`、`app/components/Icon.ts`。
- **原生封装（`app/native/`）**：`scroll.ts`、`motion.ts`、`glass.ts`、`mediaImage.ts`、`uiIntents.ts`、`interactions.ts`。
- **L1 纯 UI 原语（`app/components/index.ts` 统一导出，零业务依赖）**：
  - 布局：`Flex` / `Row` / `Column` / `Spacer`、`Grid`、`ScrollView`
  - 展示：`Text`、`Icon`、`Image`、`Avatar`、`Skeleton`、`CoverCard`
  - 容器与交互：`Card`、`Button`、`ListRow`、`GlassSurface`
- **纯 TS 页面分流范式**：`app/router/pages.ts`（`isNativePage` / `mountNativePage`）+ `app/layouts/MainLayout.ts` + `app/stores/me/index.ts` + `app/pages/Me/view.ts`。

---

## Wave 1（M1）已交付资产清单（供 Wave 2–5 直接复用）

### 1. Rust 清场与原生桥扩展
- **实质删除旧 Rust UI（共清场 ~4,400 行）**：
  - 整文件删除（-2,701 行）：`src/chrome.rs`（-425）、`src/chrome/navigation.rs`（-757）、`src/menu_ui.rs`（-1,122）、`src/app/popup.rs`（-397）。
  - 剥离 Rust 绘制（-1,699 行）：`src/glass.rs`（822 → 38 行，仅留无绘制 `Mode`/`mode`/`tint` 档位工具）、`src/controls.rs`（-466 行，删 Rust MiniPlayer & PausePlate）、`src/app/overlay_motion.rs`（-262 行，删 MiniPlayer 动效）、`src/app/render.rs`（-187 行，删 UpdateModal/Menu/Chrome 绘制）。
  - 极简非绘制辅助：`src/chrome_metrics.rs`（纯几何/路由判定，零 Skia/UiEngine 绘制）、`src/app/overlays.rs`（纯状态投影与菜单触发锚点解析，零绘制）。
- **接入官方 `lim-text-input-rquickjs`**：已加入 `Cargo.toml` / `Cargo.lock`（离线 `--locked` 可编），注册于 [src/script.rs](../src/script.rs)，配最小桥接辅助 [src/bindings/text_input.rs](../src/bindings/text_input.rs)（`TextInputAdapterStore`、`ActiveTextFieldBridge`、UTF-16 IME 组合态/选区无回声辅助函数）。
- **输入与意图桥扩展**：
  - [src/app/input.rs](../src/app/input.rs)：补齐 `ts_drag_target`（Drag Down/Move/Up/Cancel 全阶段路由）、模态层 TS 命中/滚轮遮罩隔离、键盘事件直达 TS `GlobalMenu`（`dispatchMenuKey`）。
  - [src/bindings/ui_intents.rs](../src/bindings/ui_intents.rs)：新增封闭意图 `menuSelect`（按 `menuId + index` 查表触发）及壳层/播放器/更新命令白名单（零通配符）。

### 2. 全局壳层与浮层（TS Signals + 原生 Slot）
- **`app/stores/chrome/index.ts`**：`createChromeStore`、`computeDockGeometry`（1:1 对齐旧 `Dock::at`）、`resolveGlassMode`、单向流导航拖拽状态机（手机横滑/平板竖滑跨轴容错、越界回弹、拖回/搜索键/取消保原页）及 `setPageScrollable` 动态对比度更新。
- **`app/layouts/NavigationBar.ts`**：常驻液态玻璃底/侧导航栏（4 一级页 + 独立搜索键 + 5 组 24-unit 矢量路径 + 未读红点），`lim-liquid-glass-rquickjs` 质量/性能/模糊/半透明四档与 `Reactive -> Effect -> Slot` 严格释放顺序，原生 Slot 驱动透镜与 `navShiftSlot` / `miniShiftSlot` 1:1 联动（换页/滚动/拖拽零重排）。
- **`app/layouts/TopBar.ts`**：零 `SaveLayer` 6 色标 SkSL 渐变遮罩 + 实心区命中拦截 + `44×44` 返回按钮 + `20dp` 粗体单行标题 + 纯状态栏渐隐模式（已接入 `MainLayout.ts`）。
- **`app/layouts/MiniPlayer.ts`**：双层合成变换（160ms 进退场与退场快照冻结 + 绑定 `navMiniShiftSlot` 12dp 间隙联动）、手机 72dp 胶囊 / 宽屏 64dp 圆角、非休眠横滑切歌（±36dp 限幅、`>= 48dp` 切上下曲、160ms 回弹）。
- **`app/layouts/GlobalMenu.ts`**：驻留词表投影 + `Menu` 锚点定位 + 上下/Tab/Shift+Tab/Home/End/Enter/Space/Escape 键盘焦点导航 + 退场几何与快照冻结。
- **`app/layouts/UpdateModal.ts`**：基于 `ModalSheet('dialog')`，对齐 `createUpdater` 投影（日志滚动卡片、进度/提示/错误、`blockDismiss`、退场冻结）。
- **`app/components/Dialog.ts` / `app/layouts/SessionBanner.ts` / `app/layouts/RouteSheets.ts` / `app/layouts/LegacyOverlayHost.ts`**：全量改写为纯 TS 驱动 120ms/160ms 动效与退场冻结（含 M6 前旧抽屉/编辑器平滑过渡壳）。

### 3. L2 公共组件库完整 API 索引（统一由 [app/components/index.ts](../app/components/index.ts) 导出，零业务依赖）

| 模块 | 导出组件 / 函数 | 导出类型 | 关键能力（供 Wave 2–5 复用） |
|---|---|---|---|
| **Text（扩展）** | `Text`, `truncateTextWithEllipsis` | `TextProps`, `TextAlignInput` | Unicode/CJK/Emoji 安全的单行/多行省略号截断 + Skia `ClipScope.Children` / Taffy `Overflow.Clip` 裁剪 |
| **Switch** | `Switch` | `SwitchProps` | `>=44×44` 热区、`40×22` 轨道 + `18dp` 滑块，120ms `SPRING_PRESETS.micro` Slot 零重排插值，`disabled` / `reducedMotion` / `A11yRole.Switch` |
| **Tabs** | `Tabs`, `SegmentedControl`, `createTabContentFade` | `TabItem`, `TabsProps`, `SegmentedControlProps` | 下划线/胶囊 160ms 滑动指示器（`Position.Relative` + `Slot<Matrix>` 零重排）、共享节拍内容淡入 Slot、切色不改字重 |
| **Badge / Chip** | `Badge`, `Chip` | `BadgeProps`, `BadgeTone`, `ChipProps` | 红点/数字/短文胶囊（含 `'overlay'` 封面深底白字）；`Chip` 筛选标签（`44dp` 热区 + `createTactileScale` 按压缩放） |
| **SectionHeader** | `SectionHeader` | `SectionHeaderProps` | `18dp` 粗体分组标题（`A11yRole.Heading`）+ 计数 `Badge` + 副标题 + 右侧 ghost 操作 `Button` |
| **EmptyState** | `EmptyState` | `EmptyStateProps` | `56×56` 柔和圆底图标 + 标题 + 说明 + 主/次操作按钮 |
| **Popover** | `Popover`, `computePopoverPlacement` | `RectBox`, `PopoverAlign`, `PopoverPlacement`, `PopoverProps`, `PopoverHandle` | 锚点视口钳制与上翻、`0.98→1.0 + -4→0dp` 160ms Slot 进退场、退场冻结几何与子树、打断重目标 |
| **Menu** | `Menu` | `MenuItemSpec`, `MenuProps`, `MenuHandle`, `MenuKey`, `MenuKind` | 基于 `Popover` + `ScrollView`，支持分组分割线、图标/勾选/危险/开关行、全套键盘焦点导航 |
| **ModalSheet** | `ModalSheet` | `ModalSheetVariant`, `ModalSheetProps`, `ModalSheetHandle` | 四变体 `dialog` / `bottom-sheet` / `side-sheet`（含 `embedded`）/ `lightbox`，独立 Slot 层级隔离、`blockDismiss`、退场冻结 |
| **TextInput** | `TextInput`（桥：`app/native/textInput.ts`） | `TextInputProps`, `TextInputInstance`, `TextInputControllerHandle` | 对接 `__lim_text_input`（含 UTF-16 安全纯 JS fallback）、IME 组合下划线、零重排选区高亮、`caretOpacitySlot` 闪烁、横向 `scrollMatrixSlot`、`filled/outlined/ghost` 外观 |
| **VirtualList** | `VirtualList`, `computeLinearWindow` | `VirtualWindow`, `VirtualListProps`, `VirtualListController` | 固定高 $O(1)$ / 变高前缀和二分 $O(\log N)$ 视口切片 + `overscan`，滑出自动卸载子 `Scope`、`onEndReached` 去重、`scrollToIndex` |
| **VirtualGrid** | `VirtualGrid`, `computeGridWindow` | `VirtualGridWindow`, `VirtualGridProps`, `VirtualGridController` | 基于 Taffy CSS Grid（`Display.Grid`）的二维可视行切片，响应式列数切换、`header/footer`、`scrollToIndex`、`onEndReached` |
| **VideoCard** | `VideoCard`, `formatPlayCount`, `formatDuration`, `formatPublishDate`, `computeVideoCardHeight` | `VideoCardAnchorRect`, `VideoCardProps` | 16:9 圆角封面、`Position.Relative + Absolute` 左下播放量/右下时长/左上标签/进度条、`98.4%` 按压与 `100.9%` 悬停弹性缩放、本地年份日期（缺省时作者占满整行）、长按/右键/桌面悬停更多按钮菜单意图回调 |

### 4. Wave 1 门禁验收摘要
- **工程与契约全绿**：`CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR=/data/sdd1/.miaobili-m0-target just check` 全程 0 警告、0 失败（`tsc --noEmit`、`oxlint` 258 文件、`oxfmt --check` 255 文件、`ownership.py`、`bun test ./app` 329 pass / 33,746 assertions 含 `motion-reference.test.ts` 15/15、`unittest discover tests` 43 OK 含 `test_vm_contract.py`、`cargo test --locked --workspace --features fixtures` 465 lib + 2 bin + 12 `host_driver` + 全工作区 crate、MBX 测试）。
- **视觉基线与对比**：重拍 12 组 `artifacts/ts-ui-m1/after/`（不提交 Git），`home` / `settings` 8 组基线对比 RGB MAE `0.037–0.233`（手机浅色 `home` 自动切换深色液态玻璃 + 白色图标，顶栏返航键与布局零破版）；定向 `tests/compare.py --cases home,home-dark,settings,settings-dark` 12 项 0 error 完成。
- **边界守恒**：零新增 `WidgetTree` / `Plan.rows` / `outlet` / `position`，零触碰 `lim/`、`src/core/`、`src/host/`。

---

## Wave 2（M2）已交付资产清单（供 Wave 3–5 直接复用）

### 1. Rust 清场、非绘制投影与原生桥扩展
- **实质删除旧 Rust UI 与 TS 过渡胶水（不含平移的临时抽屉兜底）**：
  - 整文件删除（-3,447 行）：`src/settings_ui.rs`（-3,225 行）、`app/components/ActionList.ts`（-123 行）、`app/pages/Messages/components/Guest.ts`（-99 行，彻底清除 `tree.outlet('messageIcon')`）。
  - 剥离旧 Rust UI 绘制：`src/library_ui.rs`（-1,383 行净删，全部 `Messages` 与 `Downloads` UI 控件与列表绘制清零）、`src/extensions.rs`（主页面 UI 绘制全部清零且移除 Skia/`Ui`/Components/Tabs 依赖，仅保留纯插件状态/授权/沙箱会话并新增 `catalog_projection` / `detail_projection` / `resolve_intent`；播放抽屉 `drawer=true` 临时兜底拆分至 `src/drawer_extensions.rs` 1,113 行，待 M6 随 `src/drawer.rs` 一并整删）。
  - 收敛中间桥接与死代码：`src/app/render.rs`（-150 行旧 M2 分支）、`src/bindings/view.rs`（-45 行，删 `Header::Messages`、`Mounted.positions`、`Composition.catalog` 及全部 15 个 M2 `Row` 变体）、`app/contracts/sections.ts`（-127 行，删 `WidgetTree.position`、`Plan.catalog`、`Plan.pinned: 'messages'`、`Snapshot.{account,login,catalog,extension}`、`List.{storageSummary,taskTabs,taskList}` 及 15 个 M2 `Row`）、`app/layouts/MainLayout.ts`（删除 `positions` Map、`tree.position` 及返回值 `positions`）、`src/components.rs`（删 `Avatar::Profile`）、`src/tabs.rs`（删 `Entry::with_dot`）、`src/scene.rs`（删 `settings_text`）、`src/bindings/mod.rs` + `app/App.ts`（删废弃 `bridge.preferences`）。
- **新增非绘制 Rust 数据投影与原生宿主桥**：
  - [src/m2_projection.rs](../src/m2_projection.rs)（1,149 行，含单测）：4 页零本地路径/零凭证只读投影（`settings_projection`、`login_projection`、`messages_projection`、`downloads_projection`）与宿主权威 Intent 解析器（`resolve_settings_action`、`resolve_login_action`、`resolve_message_action`、`resolve_download_action`）。
  - [src/bindings/extension_panel_host.rs](../src/bindings/extension_panel_host.rs)（392 行）：为 MBX 3 隔离沙箱面板 `src/extension_panel.rs::Frame.picture` 提供 Scope 托管的响应式原生图片绑定（`__lim_extension_panel`），保留完整子 VM 隔离与权限边界。
  - [src/bindings/ui_intents.rs](../src/bindings/ui_intents.rs) & [app/native/uiIntents.ts](../app/native/uiIntents.ts)：将 `UiIntentStore` 升级为封闭枚举 `UiIntent`，新增 24 键静态设置白名单 `settingsUpdate` 及 `settingsAction` / `loginAction` / `messageAction` / `downloadAction` / `extensionAction`（零通配符）。
  - [src/library.rs](../src/library.rs)：`downloads.remove` 支持批量 `payload["batch"]` 删除。
  - **ScrollStore → VirtualList 视口同步桥**（[src/app/input.rs](../src/app/input.rs) `sync_ts_scroll_offset`、[src/script.rs](../src/script.rs) `sync_scroll_offsets`、[app/native/scroll.ts](../app/native/scroll.ts)、[app/components/VirtualList.ts](../app/components/VirtualList.ts)）：滚轮/手势滚动每累积 ≥96dp（或停止/滚轮 ≥24dp）节流回写偏移到 TS `VirtualList`，驱动视口切片与 `onEndReached` 且无逐帧 JS 重入。

### 2. 新增全局基础设施与 L2 增强（Wave 3–5 直接受益）
- **`app/native/layoutMeasure.ts`**（`observeNodeLayout` / `markObservedLayoutsDirty` / `syncObservedLayouts`）：解决 LIM `NodeShape::SelfBox` 直角与 `NodeShape::RRect` 需 Taffy 实测尺寸的全局难题。已接入 `Button`、`Card`、`Badge`、`Chip`、`Tabs`、`SegmentedControl`、`TextInput`、`VideoCard` 与 `App.ts`（仅在 `present()` / 视口变更 / 新节点挂载后通过单次 `withSpatial` 同步测量并批量回写，稳态 120Hz 动画/滚动/缓存封面帧零额外开销），卸载自动反注册零泄漏。
- **L2 组件扩展**：`lucide.ts` 补齐 `'qr-code'`（共 84 个图标）；`Avatar` 支持 `background` prop；`Tabs` 的 `TabItem` 支持红点 `dot`；`SegmentedControl` 支持 `pill: true` 全胶囊样式；`EmptyState` 放宽 `DESCRIPTION_MAX_WIDTH` 至 `380dp` 避免中文提示孤字换行。
- **纯 TS 路由安全隔离**：[app/router/pages.ts](../app/router/pages.ts) 新增 `resolveNativeRoute`（处理 `plugin` 缺省 `pluginId` 自动回退 `plugins`），全部 7 页（`me` + M2 6 页）接入 `isNativePage` / `mountNativePage`；[app/layouts/MainLayout.ts](../app/layouts/MainLayout.ts) 追踪 `activeNativeRoute`，防止原生页之间切换时把新页地址同步到即将卸载的旧页 `sync`。

### 3. M2 6 页纯 TS Store / View 与测试资产
- **契约**：[app/contracts/m2.ts](../app/contracts/m2.ts)（6 页零敏只读投影与 `M2PageFrame`）。
- **Settings**：[app/stores/settings/page.ts](../app/stores/settings/page.ts)（含与旧 Rust 1:1 对齐的 ReDoS 防护正则校验）+ [app/pages/Settings/sectionsView.ts](../app/pages/Settings/sectionsView.ts) + [app/pages/Settings/view.ts](../app/pages/Settings/view.ts) + [app/pages/Settings/settings.test.ts](../app/pages/Settings/settings.test.ts)（10 tests / 249 assertions），覆盖全部 9 分区。
- **Login**：[app/stores/login/index.ts](../app/stores/login/index.ts) + [app/pages/Login/view.ts](../app/pages/Login/view.ts)（QR 走 `Image(role: 'qr', fit: 'contain')`、SkSL `FrameClock` 旋转加载遵守 `reducedMotion`）+ [app/pages/Login/view.test.ts](../app/pages/Login/view.test.ts)（7 tests / 199 assertions）。
- **Messages**：[app/stores/messages/index.ts](../app/stores/messages/index.ts) + [app/pages/Messages/view.ts](../app/pages/Messages/view.ts)（未登录 `EmptyState`、吸顶 `Tabs` 桌面左对齐/手机等宽、不支持提示条、变高 `VirtualList` + 乐观点赞与回复跳转）+ [app/pages/Messages/messages.test.ts](../app/pages/Messages/messages.test.ts)（10 tests / 156 assertions）。
- **Downloads**：[app/stores/downloads/page.ts](../app/stores/downloads/page.ts) + [app/pages/Downloads/view.ts](../app/pages/Downloads/view.ts)（容量汇总卡 + 预设上限 `Chip` 展开动效 + 全胶囊 `SegmentedControl` + 全部连播/批量管理 + 5 态下载任务 `VirtualList` + `EmptyState`）+ [app/pages/Downloads/downloads.test.ts](../app/pages/Downloads/downloads.test.ts)（8 tests / 233 assertions）。
- **Plugins & Plugin**：[app/stores/plugins/index.ts](../app/stores/plugins/index.ts) + [app/pages/Plugins/view.ts](../app/pages/Plugins/view.ts) + [app/pages/Plugin/ExtensionPanelSurface.ts](../app/pages/Plugin/ExtensionPanelSurface.ts) + [app/pages/Plugin/view.ts](../app/pages/Plugin/view.ts) + [app/pages/Plugins/plugins-pages.test.ts](../app/pages/Plugins/plugins-pages.test.ts)（11 tests / 159 assertions）。

### 4. Wave 2 门禁验收摘要
- **工程与契约全绿**：`CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR=/data/sdd1/.miaobili-m0-target just check` 0 警告、0 失败（`tsc --noEmit`、`oxlint` 277 文件、`oxfmt --check` 274 文件、`ownership.py --check`、`bun test ./app` 375 pass / 35,390 assertions、`unittest discover tests` 全绿含 `test_vm_contract.py` 7/7、`cargo test --locked --workspace --features fixtures` 460 lib + 2 bin + 12 `host_driver` 含 Android 插件面板加载/重载与新增 `m2_all_six_pages_interactions_routing_reduced_motion_and_clean_teardown` 零泄漏验证、MBX 测试全绿）。
- **视觉基线与对比**：对 `settings`、`settings-dark`、`settings-navigation`、`settings-shortcuts`、`login-signed-in`、`messages`、`downloads`、`plugins` × 3 视口（24 张截图）跑 `tests/compare.py`（保存到未提交的 `artifacts/ts-ui-m2/{baseline,after}-compare`）并逐页人工目视比对：基线对照桌面端 `settings`/`settings-dark`/`login-signed-in`/`messages`/`plugins` RGB MAE `0.65–1.18`，零破版、零重叠、零错色、零缺图，全圆角/胶囊描边/暗色主题对齐基线（`downloads` 仅在空态引入了章程要求的 `EmptyState` 图标徽章）。
- **边界守恒**：零新增 `WidgetTree` / `Plan.rows` / `outlet` / `position`，零触碰 `lim/`、`src/core/`、`src/host/`。

---

## 踩坑备忘（每波必读，避免重复踩坑）

1. **Taffy 0.16 包含块**：含 `Position.Absolute` 角标/浮层的容器必须显式写 `position: t.Position.Relative`，否则绝对定位子节点会逃逸到祖先容器。
2. **Linux `FONT_FAMILIES` 性能**：Linux 下严禁在字体栈中塞入不存在的 macOS/Windows 商业字体名（否则 Fontconfig 按字重全量扫描拖慢冷启动至 5s+）。
3. **格式化范围**：切勿执行无范围 `cargo fmt --all` 或对 `src/lib.rs` 不带 `--skip-children` 跑 `rustfmt`（当前 toolchain 不支持稳定 `--skip-children`，格式化时只显式列出改动过的 Rust 叶子文件），以免波及 `lim/`、`src/core/`、`src/host/`。
4. **`compare.py` 主仓参考图与复用二进制**：隔离 worktree 可传 `--reference /home/miaospring/Documents/code/javascript/miaoBBMusic/artifacts/lim-migration/reference --binary /data/sdd1/.miaobili-m0-target/debug/miaobili-lim --out artifacts/<wave>/compare`，避免重复构建或污染默认 `target/`。
5. **硬件与 `CARGO_TARGET_DIR`**：本机 4 核 CPU / 20 GiB 可用内存，子 Agent 严禁并发 `cargo build/test`；总调度统一使用 `CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR=/data/sdd1/.miaobili-m0-target`。
6. **`batch()` 内读取动效状态必踩坑（M1 新增）**：在 `@lim/signals-runtime` 中 `watch()` 副作用在 `batch()` 退出并执行 `flushAll()` 后才触发；任何桥接回调（如 `syncPageScrollable` / `dispatch_interaction`）若需向 Rust 返回 `active()` / `animating` 状态，**必须**在 `batch() + flushAll()` 之后再读取，且 Rust 侧必须把返回的新 `nav_active` / `mini_active` 同步回 `Script.animating`，否则 `prepare_scene` 会走快速早退分支导致动画首帧停滞。
7. **`Popover` / `ModalSheet` 同帧 `t=0` 立即关闭（M1 新增）**：关闭分支不可因 `currentProgress <= 0` 跳过退场冻结，仅在 `reducedMotion === true` 时立即归零，否则快速点击开合时无法触发退场动画与冻结态。
8. **自动尺寸圆角必须走 `observeNodeLayout`（M2 新增，极其重要）**：LIM 的 `NodeShape::SelfBox` 是直角，`NodeShape::RRect` 必须显式给出 `[0, 0, width, height]`；但在 `onMountNode` 回调执行时 Taffy 尚未排版，`engine().layout(handle)` 返回 `0×0`。任何依赖自动宽高的圆角/描边组件都必须使用 `app/native/layoutMeasure.ts` 的 `observeNodeLayout(handle, cb)` 并在 `onUnmountNode` 调用其清理函数（所有 L2 公共组件已统一接入）。
9. **原生路由间直切与 `App.ts` 投影合流（M2 新增）**：`MainLayout.ts` 在 `batch()` 内同步 `activeNativeSync` 前必须校验 `activeNativeRoute === nextNative`，避免将目标页 `Address` 误同步给即将卸载的旧页；凡由 TS Owner 持有的即时状态（如 `selectors.notice()`、`selectors.unread()`、`selectors.preferenceValues()`、`selectors.queueVisible()`）需在 `App.ts::present()` 中合流进对应只读投影，且 Rust 侧投影必须兼顾 `page.extra["authRequired"] == true` 门禁。
10. **Wave 3（M3 + M4）起手提示**：
   - `Home` / `Ranking` / `Search` / `Favorites` / `History` / `WatchLater` 可直接复用 M1+M2 已就绪且已修复自动圆角测量的 `VirtualGrid`、`VirtualList`（含原生 `ScrollStore` 偏移回写桥）、`VideoCard`、`TextInput`、`Tabs` / `SegmentedControl(pill: true)`、`Chip`、`SectionHeader`、`EmptyState`、`Menu`、`ModalSheet`。
   - 共享封面转场（`cover-in` / `cover-out`）是 M3 的核心难点：迁移 `Home` / `Ranking` / `Search` 时需在 `VideoCard` 挂载阶段向 Rust 暴露稳定的封面锚点句柄（对应现有 `scene.visible_media` / `CoverAnchor`），避免破坏 `app/motion-reference.test.ts` 与共享元素封面飞行动画。
   - M3+M4 完成后按章程执行 `src/tiles.rs`、`src/search_ui.rs`、`src/library_ui.rs`（剩余全部）与 `WidgetTree.transition` 清场，并执行首次 `release` `perf` 基线对标。
   - `src/drawer_extensions.rs` 是 M2 为隔离 `src/extensions.rs` 而暂留的 `drawer=true` 旧抽屉临时兜底，Wave 5（M6）迁移播放抽屉时需随 `src/drawer.rs` 一并整文件删除。
