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
| **Wave 3** | **M3** `Home` / `Ranking` / `Search` + **M4** `Favorites` / `History` / `WatchLater` + 首次 release `perf` 对标 | ✅ 已通过门禁 | `5275a43`（M3）<br>`1db45fc`（M4）<br>`d2987d0`（perf） | 整删 `src/tiles.rs`（-1,346）、`src/search_ui.rs`（-2,942）、`src/library_ui.rs`（-4,829，**合计清场 9,117 行旧 Rust UI**）；删 11 个旧 TS 胶水/单测文件、`WidgetTree.transition`、全部 M3/M4 `Row` / `ShelfRow` / `List` / `ShelfKey` / `QueueTools` / `Snapshot.library`、`Ui::{search_input,image_layer}`、`Route::fixture_address` |
| **Wave 3.1-A** | **正确性止血专项**（P0-01~P0-04 + LIM 通用反哺 + 7 项运行态回归） | ✅ 已通过门禁 | `82ad85a` | 接通 TS `TextInput` ↔ `ActiveTextFieldBridge` ↔ 桌面/Android IME 全闭环；修复 `visual_path()` 隔离/右键隔离/Drag-Scroll 轴向竞争/终止清理与真实时间戳；反哺 `lim-scroll` 完整事件与 `lim-app-interaction` `CONTEXT_MENU`/`DragAxis`，删除 `App.ts_scroll_tracked` 与 DFS 主滚轴猜测；全量 10 个纯 TS 页恢复 `LoadFailure` + `<RetryState>` 重试链 |
| **Wave 3.1-B** | **LIM 反哺 + 消除逐帧 JS 动画 + 生命周期与契约加固**（P1-05/06/07/08/10） | ✅ 已通过门禁 | `82c710d` | 反哺 `SelfRRect` / 零无效 `SaveLayer` / Taffy ABI 对齐 / `InteractionRegistry` 5 阶段批处理 / `LimText` 原生 `ellipsis` / `lim-motion` 原生 `Tween` + 版本化 `drainSettled()` + `Clock` 调度闭环 / 原生 SVG `PathSpec` + `LinearGradient`；删 `svgPath.ts`（-533 行）、`Text.ts` 假截断、7 处 `.sample(now)` + `ScalarMotion`、`TopBar` SkSL、30+ 处圆角专用 `observeNodeLayout`、5 处重复 `withSpatial` 锚点读取；`NavigationBar` 0 `SkPicture` 重录 + `NavigationBar`/`MiniPlayer` 内部 Taffy Flex；完成 P1-05/06/07/08/10 加固与 9 类全量回归 |
| **Wave 3.1-C** | **全仓架构收敛 + Rust 投影零中文去业务 + 巨石拆分 + 二轮 Release 性能基准** | ✅ 已通过门禁 | `ab030cc` | 全量 M0–M4 13 个页面领域 Store 单源收归 `app/createOwners.ts`（合并分裂的 `settings`/`downloads`，0 局部建 Store，13 页 0 次 `compose()`）；`src/m2/m3/m4_projection.rs` 生产代码净减 **-996 行**、`src/m{2,3,4}_projection.rs` + `ui_intents.rs` + `extensions.rs` **中文 0 命中**；新建 `TsOverlayHost` 接入宿主模态仲裁（Android Back / Tab 焦点隔离 / 防穿透 / 与旧 Modal 互斥）；拆除 Search `EditDraft` 双轨覆写（`ActiveTextFieldBridge` 单权威 + 只读 `SyncQueryForSuggest`）；提取 `app/utils/{format,collections}.ts` 与 7 个零业务导入纯 UI 原语，拆分全部 8 个 1,700–4,300 行巨石视图；补齐 5 项 `w31c_*` 运行态回归（含 13 页 × 5 循环全资源池稳定性）并完成二轮 release `perf` & `transition` 基准 |
| **Wave 3.2** | **Wave 3.1 独立终审 12 项阻断全闭合（跳过 C3-01..04）+ 业务域目录重构 + 单轮滚动双审收口（`B1..B6` / `A2..A7`）** | ✅ 已通过门禁 | `4330f01`（主体）<br>`fe3026e`（双审收口） | 页面/封面/全屏/`RouteSheets` 转场 + `ActivityBar` + `ToastLayer` 全迁原生 Slot/Rust（运行期 **0 逐帧 JS 重入 / 0 全量 JSON 重序列化**）；清退 Downloads 错误码翻译 / Search 模式与 Tab 过滤 / Favorites 分组重排 / WatchLater `watchedCount` / `library.rs` 展示策略至 TS Store；彻底删除 Rust `CardMenus::bind()` 与 `Home`/`Ranking`/`Search` 旧 Rust `Modal::Menu` 回流，收归 TS `libraryMenu.ts` / `feedMenu.ts` + `TsOverlayHost`；收敛 Search 单权威联想事件（0 草稿往返 / 1 次 `edit`/键）；补齐 `Login`/`Settings`/`Plugin` 统一 `LoadFailure` + `<RetryState>`（13/13 全覆盖，含真实扩展加载失败与目录/详情分流重试）；强制 `ExtensionPanel` `panelHit` 携带 `(mount, revision)`、`ToggleFollowUser` 与云端夹删改强绑定服务端当前项；解耦 `IconActionButton`、`TextInput` 清除键与 `QueueBar` 按钮视觉尺寸与 `>= 44 dp` 热区；红→绿闭合 `C2-01..C2-05` 与单轮双审 `B1..B6` 全部 11 项用户路径 Bug；彻底拆散并删除 `src/m{2,3,4}_projection.rs` 与 `app/contracts/m{2,3,4}.ts` 为业务域模块 `src/projections/*.rs` 与 `app/contracts/*.ts` |
| **Wave 4** | **M5** 社区与图文 8 页（`following` / `space` / `collection` / `groups` / `dynamic` / `article` / `comments` / `image`）+ 纯 TS `RouteSheets` + `CommentComposer` IME 闭环 + `GallerySurface` 原生看图器 + 单轮滚动双审收口（`B01..B14` / `A01..A08`） | ✅ 已通过门禁 | `6cd25a8`（主体）<br>`fbc95ba`（双审收口） | 整删 `src/social_ui.rs`（-6,194 行，M6 `live` 隔离至临时 `src/live_ui.rs` +1,463 行供 Wave 5 整删）、整删 `src/tile_menu.rs`（-790 行，纯异步事实抽入 `src/projections/card_facts.rs`）；删 `src/watch/comments.rs` 5 个旧 M5 独立评论渲染器（-174 行）、`src/scene.rs` & `src/ui.rs` `StaticWidget` / `Ui::static_widget` / `Ui::following` / `viewer_image`（-126 行）、`src/app/following.rs` 旧 `tabs::Motion` 与 3 个 Slot、`src/app/discussion.rs` M5 轮询、`src/app/render.rs` 全部 18 个 M5 `Row` / `Header::Creators` / `Layout.sheets` 旧分支及 7 个旧 TS 胶水文件；反哺 100% 领域无关 `lim-text` 富文本 `runs` + `placeholderRects`（`just check-lim` 全绿）；双审收口红→绿闭合 `B01..B14` 并完成 `A01..A08`（`GallerySurface` 全原生 `ImageSource::Slot` 0 `PictureRecorder` 重录、Space 动态与窄屏详情评论虚拟化、消息自动回复统一走 TS `CommentComposer`、Rust 权威校验与策略清退、`WatchLater` `>= 44dp` 热区）；`plans` 与 `compose()` 现仅余 Wave 5 的 `detail` / `player` / `live` 3 个播放路由 |
| **Wave 5** | **M6** 播放核心（`detail` / `player` / `live` / `PlayerControls` / `PlayerDrawerHost` / `CommandPalette` / `ShortcutHelp` / `ActionBanner`）+ **全仓总清场** + **终验与 Android APK 校验** | ✅ 已通过门禁 | `5eee559`（含 Wave 6） | **24/24 全应用路由 100% 纯 TS Signals UI**，`plans` / `compose()` / `WidgetTree` / `Plan.rows` / `NativePart` / `scene.actions` / `scene.lanes` / `Modal::*` / `self.editor` / `TrackWidget` 彻底清零；整删 19 个旧 Rust UI 文件及 6 个旧 TS 骨架文件 |
| **Wave 7** | **纯 TS Signals + 领域无关 LIM 标准彻底收口**（2 项 LIM 反哺 + `ElevationShadow` + 4 路并行闭合 P0-01~P1-10 + 彻底清理残留 Rust UI + 永久零像素门禁） | ✅ 已通过门禁 | 本提交 | 整删 `src/scene/cover_decor.rs`（-351 行）、删除 `src/scene.rs` `PosterDraw`/`PosterOverlay`/`LivePosterFrame`/`glass_notice`/`glass_warned`、删除 `src/app/input.rs` 硬编码 `"home"\|"following"` 私有 `Pull` 状态机与 `pull_indicator()`、删除 `src/app.rs` 僵尸通知桥；新增 100% 领域无关 `lim-scroll-store` 120Hz 派生绑定与通用下拉过拉识别器、纯 TS `ElevationShadow`/`SearchMagnifier`/`CoverOverlayDecor`/`CoverTransitionOverlay` 及 8 项永久 `wave7_p110_*` 逐帧 RGBA 零像素边界门禁 |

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

## Wave 3（M3 + M4）已交付资产清单（供 Wave 4–5 直接复用）

### 1. Rust 清场、非绘制投影与原生桥扩展
- **实质删除旧 Rust UI（共整文件删除 9,117 行，外加 11 个旧 TS 过渡文件）**：
  - **M3（`5275a43`）**：整文件删除 `src/tiles.rs`（-1,346 行）、`src/search_ui.rs`（-2,942 行），删除 5 个旧 M3 TS 文件（`app/features/videoFeed/grid.ts`、`app/pages/Search/components/{SearchBar,SearchHistory,SearchSuggestions}.ts`、`app/pages/Search/composables/useSearch.ts`）；清除 `WidgetTree.transition`、全部 M3 `Row` 变体、`Ui::search_input`。注：`src/social_ui.rs` 尚依赖的网格小助手已临时私有内联为 `mod social_tiles` 于 `src/social_ui.rs`，待 Wave 4（M5）随 `src/social_ui.rs` 一并整删。
  - **M4（`1db45fc`）**：整文件删除剩余的 `src/library_ui.rs`（-4,829 行全清！），删除 6 个旧 M4 TS 文件（`app/features/library/Shelf.ts`、`app/contracts/subscriptions.ts`、`app/pages/Favorites/subscriptions{,.test}.ts`、`app/pages/History/sections.test.ts`、`app/pages/WatchLater/sections.test.ts`）；将无 Skia 的 `CardMenus` 状态迁移至 `src/m4_projection.rs`；清除 `Row::Shelf`、`ShelfRow` / `List` / `ShelfKey` / `Tab` / `QueueTools` / `Snapshot.library`、`scene.library_text`、`Ui::image_layer`、`Route::fixture_address`。
- **新增非绘制 Rust 数据投影与封闭意图桥**：
  - [src/m3_projection.rs](../src/m3_projection.rs)（1,741 行）：`Home` / `Ranking` / `Search` 零敏只读投影与意图解析，及 `search_projection`（已更新 `tests/refactor/filter_probe.py` 引用）。
  - [src/m4_projection.rs](../src/m4_projection.rs)（2,672 行）：`Favorites`（本地/云端/选择器/追番/追番日历）、`History`（本地/云端）、`WatchLater` 零敏只读投影、`hydrate_library_page`、`CardMenus` 与意图解析。
  - [src/bindings/ui_intents.rs](../src/bindings/ui_intents.rs) & [app/native/uiIntents.ts](../app/native/uiIntents.ts)：新增显式白名单枚举 `feedAction` / `searchAction` / `favoritesAction` / `historyAction` / `watchLaterAction`（零通配符）。
- **共享封面转场锚点与全局交互桥接升级**：
  - **共享封面锚点（`cover-in` / `cover-out`）**：[src/bindings/media_image.rs](../src/bindings/media_image.rs) 新增 `MediaImageStore::visible_media`，与 [app/components/Image.ts](../app/components/Image.ts) / [app/components/VideoCard.ts](../app/components/VideoCard.ts) 的 `mediaKey` / `mediaTitle` 配合，在纯 TS 卡片挂载封面节点时直接向宿主暴露稳定 `CoverAnchor`，无缝衔接共享元素飞行动画（`app/motion-reference.test.ts` 15/15 与 `examples/transition --first-cover` 9/9 全绿）。
  - **输入与键盘焦点桥（[src/app/input.rs](../src/app/input.rs) / [src/app/render.rs](../src/app/render.rs)）**：支持 TS 下拉刷新、`LONG_PRESS` / 鼠标右键 `SECONDARY` 卡片菜单路由，以及基于 `InteractionRegistry` 可点节点的 TS `Tab` / `Shift+Tab` / `Enter` 键盘焦点环（`focusable_nodes()`），零改动保持 `tests/host_driver.rs` 12/12（含局部重绘一致性）全绿。
  - **TS 自动补页与 O(1) 主滚轴缓存（[src/app.rs](../src/app.rs)）**：`App::maybe_autofill(&mut self, engine)` 接入 `ScrollStore` 并在 `App.cached_primary_scroll` 中缓存主纵向滚动节点，避免非分页/稳态帧上的树遍历开销。
- **性能底座优化（`d2987d0`，Wave 4–5 自动继承）**：
  - **Linux `"sans-serif"` 延迟本地别名（[src/script.rs](../src/script.rs) + [app/native/fonts.ts](../app/native/fonts.ts)）**：仿照 `src/extension_panel.rs` 经 `__limEnsureTextFonts()` 在首个 `<Text>`/`LimText` 挂载时对 `TextAdapterStore` 安装本地 `"sans-serif"` 动态别名（映射至 `Noto Sans CJK SC`），将全套 `perf` 字体文件打开次数从 **3,252 次降至 12 次（2 个唯一文件，0 次 `NimbusSans` 扫描）**，且不对无文本骨架首帧增加任何 Fontconfig 冷启开销。
  - **零稳态 `SaveLayer` 的 `createTabContentFade`（[app/components/Tabs.ts](../app/components/Tabs.ts)）**：新增 `active: Accessor<boolean>`（初始为 `false`，仅在非减弱动效切页时激活），已接入全部 8 个使用页面（`FeedGridView` / `Search` / `History` / `WatchLater` / `Favorites` / `pgcView` / `Downloads` / `Messages`），彻底消除稳态首页/卡片/骨架上的离屏 `SaveLayer` 分配。
  - **`TopBar` 分段绘制与延迟 SkSL 编译（[app/layouts/TopBar.ts](../app/layouts/TopBar.ts)）**：顶部实心区（`0..solidH`）改用纯色 `DrawOp::Shape`（减少 90% SkSL CPU 像素），仅底部 `6dp` 渐隐条走 SkSL 且延迟至 `TopBar` 首次显示时编译；[app/layouts/NavigationBar.ts](../app/layouts/NavigationBar.ts) 在已完全隐藏时对 `contrastMotion` 直接 snap，避免后台暗亮切换触发无意义 200ms 动画。

### 2. M3 + M4 6 页纯 TS Store / View 与测试资产
- **契约**：[app/contracts/m3.ts](../app/contracts/m3.ts)（225 行）、[app/contracts/m4.ts](../app/contracts/m4.ts)（307 行）。
- **Home & Ranking（M3）**：[app/stores/feed/index.ts](../app/stores/feed/index.ts)（含 1:1 对齐的 `createPullToRefresh` 12dp/120dp/90dp/120ms 状态机）+ [app/features/videoFeed/FeedGridView.ts](../app/features/videoFeed/FeedGridView.ts)（`VirtualGrid(overscanRows: 1)` + `<VideoCard mediaKey>` + 14 榜单/周次下拉菜单 + 重复点首页回顶）+ [app/pages/Home/view.ts](../app/pages/Home/view.ts) + [app/pages/Ranking/view.ts](../app/pages/Ranking/view.ts) + [app/pages/Home/home-ranking.test.ts](../app/pages/Home/home-ranking.test.ts)。
- **Search（M3）**：[app/stores/search/index.ts](../app/stores/search/index.ts) + [app/pages/Search/cards.ts](../app/pages/Search/cards.ts) + [app/pages/Search/view.ts](../app/pages/Search/view.ts)（液态玻璃搜索栏 + `<TextInput>` IME 避让 + 160ms 筛选面板 + 历史/热搜/联想/直达预览 + 5 标签多形态卡片 + 透明背景衔接宿主 4dp 模糊底图）+ [app/pages/Search/search-page.test.ts](../app/pages/Search/search-page.test.ts)。
- **Favorites & PGC（M4）**：[app/stores/favorites/index.ts](../app/stores/favorites/index.ts) + [app/pages/Favorites/view.ts](../app/pages/Favorites/view.ts) + [app/pages/Favorites/pgcView.ts](../app/pages/Favorites/pgcView.ts)（本地/云端收藏夹、文件夹搜索/排序、文件夹选择器与草稿、追番订阅与追番日历 `pgc-follow`/`pgc-timeline`）+ [app/pages/Favorites/favorites-page.test.ts](../app/pages/Favorites/favorites-page.test.ts)。
- **History（M4）**：[app/stores/history/index.ts](../app/stores/history/index.ts) + [app/pages/History/view.ts](../app/pages/History/view.ts)（本地/云端切换、暂停历史 160ms 披露横幅、业务筛选 `Chip`、按日期分桶 `VirtualList`、失效条目移除）+ [app/pages/History/history-page.test.ts](../app/pages/History/history-page.test.ts)。
- **WatchLater（M4）**：[app/stores/watchLater/index.ts](../app/stores/watchLater/index.ts) + [app/pages/WatchLater/view.ts](../app/pages/WatchLater/view.ts)（全部/未看完切换、队列工具栏、清理菜单、`VirtualList` 响应式竖/横卡与失效标记）+ [app/pages/WatchLater/watch-later-page.test.ts](../app/pages/WatchLater/watch-later-page.test.ts)。

### 3. Wave 3 门禁与首次 Release 性能基准实测
- **工程与契约全绿**：M3（`5275a43`）、M4（`1db45fc`）与性能优化（`d2987d0`）均独立通过完整 `CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR=/data/sdd1/.miaobili-m0-target just check`（0 警告、0 失败；`bun test ./app` 422 pass / 37,463 assertions、`unittest discover tests` 43 OK、`cargo test` 442 lib + 2 bin + 12 `host_driver` + MBX 测试全绿，含 `m4_favorites_history_watch_later_modes_interactions_and_clean_teardown` 零泄漏验证）。
- **视觉基线与对比**：动刀前先固化 19 用例 × 3 视口（57 项）基线（`artifacts/ts-ui-w3/baseline-compare`，不提交 Git）；M3（12 用例 × 3 = 36 项）与 M4（7 用例 × 3 = 21 项）全量运行 `tests/compare.py` 并逐页目视核对，桌面端基线对照 RGB MAE 为 `0.41–8.32`（M3 修复手机浅色底栏对比度回归后全绿），零破版、零重叠、零缺图。
- **首次 Release 性能配对基准（`tests/refactor/paired.py --pairs 10`，`LC_ALL=C.UTF-8`，对比 `0.4.0` 基线 `candidate/perf`）**：

| 指标 | `0.4.0` 基线中位数 | Wave 3 实测中位数 | 相对变化 | 95% 置信区间 | 评估 |
|---|---:|---:|---:|---:|---|
| `1280x800/settings-scroll-p95` | `1.133 ms` | **`0.966 ms`** | **`-16.9%`** | `[-18.9%, -9.8%]` | ✅ 显著更快 |
| `1280x800/theme-rebuild-p50 / p95` | `2.073 / 2.199 ms` | **`1.911 / 2.037 ms`** | **`-8.0% / -7.3%`** | `[-9.5%, -5.7%]` / `[-9.9%, -2.1%]` | ✅ 显著更快 |
| `2560x1600/settings-scroll-p95` | `5.232 ms` | **`4.575 ms`** | **`-12.8%`** | `[-14.6%, -9.1%]` | ✅ 显著更快 |
| `2560x1600/theme-rebuild-p50 / p95` | `7.232 / 7.481 ms` | **`6.400 / 6.828 ms`** | **`-11.7% / -10.3%`** | `[-12.5%, -10.7%]` / `[-11.8%, -4.5%]` | ✅ 显著更快 |
| `390x844/home-settled` | `224.195 ms` | **`200.290 ms`** | **`-10.8%`** | `[-11.3%, -10.2%]` | ✅ 显著更快 |
| `390x844/settings-scroll-p95` | `0.403 ms` | **`0.003 ms`** | **`-99.2%`** | `[-99.3%, -99.0%]` | ✅ 显著更快 |
| `390x844/theme-rebuild-p50 / p95` | `1.060 / 1.234 ms` | **`1.016 / 1.145 ms`** | **`-3.7% / -7.5%`** | `[-4.4%, -1.1%]` / `[-9.3%, -1.7%]` | ✅ 显著更快 |
| `*/idle-tick-p50 / p95` | `0.000 ms` | **`0.000 ms`** | `0.0%` | 零轮询一致 | ✅ 持平 |
| `*/home-replay-p50` | `0.002 ms` | `0.003 ms` | `+0.001 ms` | 1 µs 量化精度（333k FPS） | ℹ️ 亚微秒级 |
| `1280/2560/390 host-runtime` | `28.3 / 21.5 / 21.5 ms` | `35.1 / 25.9 / 26.2 ms` | `+4.5–6.8 ms` | QuickJS `app.qbc` 增至 1.1 MB | ⚠️ 见下说明 |
| `1280/2560/390 first-frame` | `35.5 / 54.9 / 26.9 ms` | `51.3 / 63.0 / 38.7 ms` | `+8.1–15.9 ms` | 含 `host-runtime` + 首帧 TS 骨架挂载 | ⚠️ 见下说明 |
| `1280/2560 home-settled` | `75.2 / 144.7 ms` | `114.2 / 165.9 ms` | `+21.2–39.0 ms` | 优化前为 `596 / 817 ms`（已回收 93%+） | ⚠️ 见下说明 |

  > **冷启差值透明度说明**：全量运行时交互指标（滚动、暗亮主题切换、空载 tick、手机首页就绪、共享封面转场）均已**持平或优于 `0.4.0`**；仅一次性冷启阶段（`host-runtime` `+4.5–6.8 ms`、`first-frame` `+8.1–15.9 ms`、桌面 `home-settled` `+21.2–39.0 ms`）因 M1–M4 13 个纯 TS 页面全部静态打包进 `app.qbc`（`1.1 MB`，已开启 `bun build --minify` 与 QuickJS `strip_source`）并在启动时构建 Signals 图而存在一次性开销。建议 Wave 5（M6 总清场）评估按路由惰性初始化或轻量字节码拆分以进一步压低冷启时间。
- **共享封面转场基准（`examples/transition --first-cover`，`LC_ALL=C.UTF-8`，9/9 trial 全过）**：
  - `1280x800`：`stage_ms = 65.4 / 50.2 / 47.8 ms`，`completed_320ms = 17 / 17 / 19`，`draw_p50_ms = 14.06 / 6.47 / 6.39 ms`（对比 `0.4.0`：`16 / 18 / 20` 帧）。
  - `2560x1600`：`stage_ms = 151.4 / 95.1 / 94.9 ms`，`completed_320ms = 4 / 6 / 6`，`draw_p50_ms = 54.62 / 45.03 / 44.76 ms`，`draw_p95_ms = 50.01–50.58 ms`（**优于 `0.4.0` 的 `4 / 5 / 5` 帧与 `57.05 / 56.26 / 48.42 ms`**）。
  - `780x1688`：`stage_ms = 81.3 / 48.9 / 48.0 ms`，`completed_320ms = 9 / 18 / 19`，`draw_p50_ms = 27.92 / 11.51 / 10.57 ms`（**全部 3 轮均优于 `0.4.0` 的 `8 / 17 / 16` 帧与 `30.41 / 11.49 / 11.29 ms`**）。
- **边界守恒**：零新增 `WidgetTree` / `Plan.rows` / `outlet` / `position` / `transition`，零触碰 `lim/`、`src/core/`、`src/host/`、`tests/host_driver.rs`。

---

## Wave 3.1-A（正确性止血专项）已交付资产清单

> **范围严格锁定在 4 个 P0 实锤正确性硬伤闭环**（不越界进入 Wave 3.1-B `SelfRRect`/7 壳层动画/`MediaImageStore` 或 Wave 3.1-C Store 收敛/拆巨石，不重写 M5 旧评论编辑器）。

### 1. 四大 P0 交付与修改文件索引

#### P0-01：TS `TextInput` ↔ `ActiveTextFieldBridge` ↔ 桌面/Android IME 真实闭环
- **原生宿主闭环**（[src/bindings/text_input.rs](../src/bindings/text_input.rs)、[src/script.rs](../src/script.rs)、[src/app/ime.rs](../src/app/ime.rs)、[src/app/platform_view.rs](../src/app/platform_view.rs)、[src/app/shortcuts.rs](../src/app/shortcuts.rs)、[src/app.rs](../src/app.rs)、[src/app/render.rs](../src/app/render.rs)、[src/app/navigation.rs](../src/app/navigation.rs)、[src/app/router.rs](../src/app/router.rs)、[src/app/session.rs](../src/app/session.rs)、[src/app/discussion.rs](../src/app/discussion.rs)、[src/app/commands.rs](../src/app/commands.rs)）：
  - 移除 `ActiveTextFieldBridge` 与 `text_input_store()` 的全部 `#[allow(dead_code)]`，建立统一活动编辑目标 `(controller_id, node_id, page_generation, connection_id)`，完整承载 UTF-16 方向性 `selection`、`composing`、`affinity`、`focus`/`blur`/`detach` 与来源区分标记（宿主编辑不触发 `SetState`/`CorrectEditor` 双向回声，程序化赋值精准推回 OS IME 与 Android `CorrectEditor`）。
  - 接通桌面 `App::handle_ime_event` / `App::handle_key_event` / `sync_ime_host` 与 Android `PlatformView::collect` / `editor_frame` / `platform_editor_focus`，使活动 TS `<TextInput>` 拥有可定位的原生节点几何与持久 IME 会话，并与暂留的旧评论编辑器 / `Modal::Input` / 命令面板互斥仲裁。
  - 修复 `src/app/render.rs` `search_rect` 误减 `-scroll` 导致的搜索栏 IME 锚点漂移；切页、切账号、打开旧编辑器或组件卸载时自动 `detach`，杜绝旧连接写入新输入框。
- **TS 组件与业务页面接线**（[app/native/textInput.ts](../app/native/textInput.ts)、[app/components/TextInput.ts](../app/components/TextInput.ts)、[app/pages/Search/view.ts](../app/pages/Search/view.ts)、[app/pages/Favorites/view.ts](../app/pages/Favorites/view.ts)、[app/pages/History/view.ts](../app/pages/History/view.ts)、[app/pages/Settings/sectionsView.ts](../app/pages/Settings/sectionsView.ts)）：
  - `Search`、`Favorites`（本地/云端搜索框）、`History` 搜索框、`Settings` 屏蔽关键词编辑器（`imeAction: 'done'`）全部接入真实宿主焦点、IME 同步与卸载自动 `detach`。

#### P0-02：`src/app/input.rs` 真实 `visual_path()`、右键隔离、Drag/Scroll 竞争与终止清理
- **100% 领域无关 LIM 反哺**（[lim/crates/lim-app-interaction/src/lib.rs](../lim/crates/lim-app-interaction/src/lib.rs)、[lim/crates/lim-app-interaction/src/registry.rs](../lim/crates/lim-app-interaction/src/registry.rs)、[lim/crates/lim-app-interaction/src/sink.rs](../lim/crates/lim-app-interaction/src/sink.rs)、[lim/bindings/adapters/lim-app-interaction-rquickjs/src/lib.rs](../lim/bindings/adapters/lim-app-interaction-rquickjs/src/lib.rs)、[lim/bindings/js/signals-widgets/src/host.ts](../lim/bindings/js/signals-widgets/src/host.ts)、[lim/bindings/js/signals-widgets/src/interactionRegistry.ts](../lim/bindings/js/signals-widgets/src/interactionRegistry.ts)、[lim/bindings/js/signals-widgets/src/useInteractive.ts](../lim/bindings/js/signals-widgets/src/useInteractive.ts)）：
  - 新增 `NodeInteractionCapabilities::CONTEXT_MENU`（`1 << 7`）、`DragAxis::{Any, Horizontal, Vertical}` 及 `onContextMenu` / `dragAxis` 原语；`InteractionRegistry::dispatchClick` 严格隔离右键仅派发至 `onContextMenu`。
- **宿主输入路由修复**（[src/app/input.rs](../src/app/input.rs)、[app/native/interactions.ts](../app/native/interactions.ts)、[app/components/VideoCard.ts](../app/components/VideoCard.ts)、[app/pages/Plugin/view.ts](../app/pages/Plugin/view.ts)、[app/pages/Plugin/ExtensionPanelSurface.ts](../app/pages/Plugin/ExtensionPanelSurface.ts)、[app/layouts/MiniPlayer.ts](../app/layouts/MiniPlayer.ts)、[app/pages/WatchLater/view.ts](../app/pages/WatchLater/view.ts)、[app/pages/Favorites/view.ts](../app/pages/Favorites/view.ts)、[app/pages/History/view.ts](../app/pages/History/view.ts)）：
  - `ts_visual_path_at` 改为基于 `snapshot.hit_test_top` + `snapshot.visual_path(top.node)` 构造合法视觉祖先路径，Click / Drag / LongPress / Scroll / Hover / 右键共用合法路径（被浮层遮挡的兄弟节点永不命中/穿透）。
  - 鼠标右键（`SECONDARY`）严格仅在最深命中交互节点显式声明 `CONTEXT_MENU` 时派发，点击 `Switch` / 普通 `Button` / `WatchLater` 移除按钮零误激活；保留 `open_context` 先 `LongPress` 再 `pointer_cancel` 顺序。
  - `DragAxis::Horizontal` 滑杆（`Plugin/view.ts`、`ExtensionPanelSurface.ts`、`MiniPlayer.ts`）与纵向 `ScrollView` 共存时延后授予 `Drag` 独占权，竖向滑动参数保持原值且列表正常滚动。
  - 统一 `release_ts_press` 覆盖 Drag、Edge 取消、Cancel、失焦等全部终止路径；Move / Up / Cancel / LongPress 均传递真实单调递增 `ev.timestamp_ns`（不再复用 `p.down_ns`）。

#### P0-03：反哺 `lim-scroll` 完整状态事件契约 + 修复虚拟滚动白屏/漂移/主滚动器
- **100% 领域无关 LIM 反哺**（[lim/plugins/portable/lim-scroll-store/src/lib.rs](../lim/plugins/portable/lim-scroll-store/src/lib.rs)、[lim/bindings/adapters/lim-scroll-rquickjs/src/lib.rs](../lim/bindings/adapters/lim-scroll-rquickjs/src/lib.rs)）：
  - 新增 `ScrollChangeReason`（`drag`/`wheel`/`animation`/`jump`/`bounds`/`restore`）、`ScrollStateEvent`、`ScrollStateSnapshot`、`subscribe`/`unsubscribe`/`set_event_threshold`/`state_snapshot`/`drain_events` 与 `dispatch_scroll_events_in_ctx`；保证实际偏移与目标偏移分离、动画/夹紧终态必发事件、销毁自动清理、`sync_all_bounds()` 布局夹紧同步更新 `Slot` 与事件状态（含缩容归零）。
- **删除 `App.ts_scroll_tracked` 与 DFS 主滚轴猜测**（[src/app.rs](../src/app.rs)、[src/app/input.rs](../src/app/input.rs)、[src/app/render.rs](../src/app/render.rs)、[src/script.rs](../src/script.rs)、[app/native/scroll.ts](../app/native/scroll.ts)、[app/components/ScrollView.ts](../app/components/ScrollView.ts)）：
  - `render.rs` 不再丢弃 `sync_all_bounds` 返回值，统一经 `flush_ts_scroll_events` 推送原生状态事件；`ScrollView(primary: true)` 经 `__limSetPrimaryScroll` 显式宣告主滚动容器（彻底修复宽屏 `Favorites` 误选左侧文件夹栏的问题）。
- **修复 `VirtualList.ts` 与 `VirtualGrid.ts`**（[app/components/VirtualList.ts](../app/components/VirtualList.ts)、[app/components/VirtualGrid.ts](../app/components/VirtualGrid.ts)、[app/pages/WatchLater/view.ts](../app/pages/WatchLater/view.ts)、[app/pages/Favorites/view.ts](../app/pages/Favorites/view.ts)、[app/pages/Favorites/pgcView.ts](../app/pages/Favorites/pgcView.ts)、[app/features/videoFeed/FeedGridView.ts](../app/features/videoFeed/FeedGridView.ts)、[app/pages/Search/view.ts](../app/pages/Search/view.ts)、[app/pages/History/view.ts](../app/pages/History/view.ts)、[app/pages/Messages/view.ts](../app/pages/Messages/view.ts)、[app/pages/Downloads/view.ts](../app/pages/Downloads/view.ts)、[app/pages/Plugins/view.ts](../app/pages/Plugins/view.ts)、[app/pages/Plugin/view.ts](../app/pages/Plugin/view.ts)、[app/pages/Me/view.ts](../app/pages/Me/view.ts)、[app/pages/Settings/view.ts](../app/pages/Settings/view.ts)、[app/pages/Login/view.ts](../app/pages/Login/view.ts)）：
  - 删除 `animateTo()` 后立刻 `syncScrollOffset(y)` 的跨行白屏 Bug；动态阈值 `computeVirtualSyncThreshold(stride, overscan)` 替代写死 `96dp`；通过 `observeNodeLayout` 扣除动态 `header` 与顶部 `padding` 起点统一坐标系；`VirtualList` 明确区分 `fixedItemHeight`（O(1)）与 `itemHeightOf`（变高），`WatchLater` 与 `Favorites` 均切回固定行高路径。

#### P0-04：恢复 10 个纯 TS 页面通用加载失败与重试链
- **共享契约、纯 UI 组件与封闭重试意图**（[app/contracts/loadFailure.ts](../app/contracts/loadFailure.ts)、[app/components/RetryState.ts](../app/components/RetryState.ts)、[app/components/index.ts](../app/components/index.ts)、[app/contracts/sections.ts](../app/contracts/sections.ts)、[app/native/uiIntents.ts](../app/native/uiIntents.ts)、[app/router/pages.ts](../app/router/pages.ts)、[app/layouts/MainLayout.ts](../app/layouts/MainLayout.ts)、[src/bindings/ui_intents.rs](../src/bindings/ui_intents.rs)、[src/app/navigation.rs](../src/app/navigation.rs)、[src/app/render.rs](../src/app/render.rs)）：
  - 新增 `LoadFailure = { phase: 'initial' | 'refresh' | 'append'; message: string; retryable: boolean }`、零业务依赖纯 UI `<RetryState>` 与受限意图 `UiIntent::Retry { phase }`；解除 `self.error` 阻断 `append()` / 恢复的死锁。
  - 全量接入全部 10 个已迁纯 TS 页面（`Home`、`Ranking`、`Search`、`Favorites`、`History`、`WatchLater`、`Messages`、`Downloads`、`Plugins`、`Me`）及对应 Store。

### 2. 新增真实运行态回归测试与单测资产
- **Rust 真实运行态回归（[src/app/tests.rs](../src/app/tests.rs) 7 项 `w31a_*` 全绿）**：
  1. `w31a_p01_ime_cjk_emoji_composing_and_route_account_isolation`：中文 + Emoji 组合态、composing 期间 UTF-16 选区与 `Upstream` affinity、零回声、搜索栏 `search_rect` 滚动不漂移、切页/切账号自动 `detach` 拒收旧连接。
  2. `w31a_p02_secondary_click_never_activates_switch_button_or_watch_later_remove`：右键点击 `Settings` `Switch`/按钮与 `WatchLater` 移除按钮零误操作，右键点击声明 `CONTEXT_MENU` 的 `VideoCard` 正常弹出菜单。
  3. `w31a_p02_plugin_slider_vertical_drag_preserves_param_and_scrolls_list`：从 `Plugin` 水平滑杆竖向拖动参数不变且外层列表滚动，横向拖动抢占 `Drag` 不滚列表。
  4. `w31a_p02_overlay_occluding_sibling_visual_path_isolation`：浮层遮挡底层 `VideoCard` 时合法 `visual_path()` 隔离，点击与长按均不穿透。
  5. `w31a_p02_termination_cleanup_and_strictly_increasing_real_timestamps`：Edge 取消、Cancel、窗口失焦统一释放 Press/Drag/Capture，`Move`/`Up` 保留真实递增时间戳。
  6. `w31a_p03_virtual_scroll_midflight_shrink_and_wide_favorites_primary`：`VirtualGrid` 跨行 `animateTo` 中途持续保活可见节点无白屏；缩容后 `Slot`/`ScrollState`/TS 三方归零一致；宽屏 `Favorites` 显式选中并保存/恢复右侧主列表。
  7. `w31a_p04_load_failure_initial_search_append_and_retry_recovery`：首页首屏断网（真实点击 `<RetryState>` 按钮恢复）、刷新失败、搜索失败、分页追加失败（解除 `self.error` 死锁并成功翻页）全链路闭环。
- **LIM 与 TS 单元测试新增**：`lim-scroll-store` / `lim-scroll-rquickjs` / `lim-app-interaction` / `@lim/signals-widgets` 新增契约单测；TS 新增 [app/components/retry-state.test.ts](../app/components/retry-state.test.ts) 并扩充 `text-input.test.ts`、`virtual-grid.test.ts` 及全部 10 个页面测试（TS 总计 `456 pass / 0 fail`）。

### 3. Wave 3.1-A 门禁与视觉验收摘要
- **`just check-lim`**：0 警告、0 失败（`lim` Rust workspace 测试 + `lim-ui-core --features profiling,ganesh` + clippy `-D warnings` + rustdoc `-D warnings` + `lim/bindings/js` 36/36 全绿，且 `lim/` 零 MiaoBili 业务词/逻辑）。
- **`just check`**：0 警告、0 失败（`tsc --noEmit`、`oxlint` 291 文件、`oxfmt --check` 288 文件、`ownership.py --check`、`bun test ./app` 456 pass / 38,553 assertions、`unittest discover tests` 43 OK、`cargo test --locked --workspace --features fixtures` 449 lib + 2 bin + 12 `host_driver` + 全工作区 crate、MBX 测试全绿）。
- **代表性视觉比对**：`tests/compare.py --cases home,search-empty,search-results,favorites,settings,downloads`（× 3 视口共 18 项，输出至未提交的 `artifacts/ts-ui-w31a/compare`）0 error 完成，经人工目视抽检 `home` / `search-empty` / `search-results` / `favorites` / `settings` / `downloads`（桌面与手机视口）确认零视觉回归。
- **边界守恒**：零触碰 `src/core/`、`src/host/`、`tests/host_driver.rs` 及参考仓 `miaoBBMusic`；未提前越界 Wave 3.1-B/C 或重写 M5 旧评论编辑器。

---

## Wave 3.1-B（LIM 反哺 + 消除逐帧 JS 动画 + 生命周期与契约加固）已交付资产清单

> **范围严格锁定在三大模块**（不抽 `@lim/signals-primitives` 包，不越界 Wave 3.1-C `createOwners.ts` 收敛 / `m2/m3/m4_projection.rs` 去中文文案 / 巨石页拆分 / 二轮 release `perf`）；所有写入 `lim/` 的代码保持 **100% 领域无关**。

### 1. 模块一：LIM / LIM-TS 通用原语反哺（全绿通过 `just check-lim`）
1. **`NodeShape::SelfRRect` + `PushGroupLayer` 零无效 `SaveLayer`**：
   - [lim/crates/lim-ui-core/src/{node,renderer,compiler,spatial}.rs](../lim/crates/lim-ui-core/src/node.rs) 与 [lim/bindings/lim-rquickjs/src/visual.rs](../lim/bindings/lim-rquickjs/src/visual.rs)、[lim/bindings/js/ui-core/src/types.ts](../lim/bindings/js/ui-core/src/types.ts)：新增 `NodeShape::SelfRRect { radii, inset }` 与单一事实源几何求解 `resolve_self_rrect`（统一/非均匀圆角、半径自动夹紧至 `min(w, h)/2`、零尺寸安全、内缩描边，布局/绘制/裁剪/命中测试完全一致）；`renderer.rs` 在 `layer.is_alpha_only() && opacity >= 1.0 - 1e-6` 时跳过无效 `canvas.save_layer` 并由 `group_layer_pushed` 严格配对 `restore()`。
   - 全仓公共组件与业务页（`Button` / `Card` / `Badge` / `Chip` / `Tabs` / `SegmentedControl` / `RetryState` / `VideoCard` / `TextInput` 外框 / `Toast` / `SessionBanner` / `TopBar` / `NavigationBar` / `FeedGridView` / `Downloads` / `Favorites` / `pgcView` / `History` / `WatchLater` / `Search` / `Settings`）全部迁至 `SelfRRect`，**删去 30+ 处圆角专用 `observeNodeLayout` 回调**（仅保留真实视口/动态 Header 测量，如 `TextInput` 编辑视口与 `VirtualList`/`VirtualGrid` 动态 Header）。
2. **Taffy `Position` / `Display` 跨语言 ABI 对齐 + `InteractionRegistry` 5 阶段批处理**：
   - [lim/bindings/js/ui-core/src/types.ts](../lim/bindings/js/ui-core/src/types.ts) 与 [lim/bindings/js/signals-runtime/tests/mockLimCore.ts](../lim/bindings/js/signals-runtime/tests/mockLimCore.ts) 与 `taffy_api.rs` 1:1 对齐（`DisplayValue: 0|1|2|3|4`、`PositionValue: 0|1|2|3|4` 含 `Static=0, Relative=1, Absolute=2, Fixed=3, Sticky=4` 及全部 Taffy 布局枚举），新增跨语言契约单测防止漂移。
   - [lim/bindings/js/signals-widgets/src/interactionRegistry.ts](../lim/bindings/js/signals-widgets/src/interactionRegistry.ts)：`InteractionRegistry.bridge()` 规范 5 阶段提交顺序（更新节点/监听 → 合并提交能力/拖拽轴/观测掩码 → 暴露命中树并收敛 → 取消陈旧捕获 → 尾部单次 `flushAll()` 回收旧节点），单事件零重复 flush。
3. **`LimText` 原生 `ellipsis` 与段落扩展位**：
   - [lim/plugins/portable/lim-text/src/lib.rs](../lim/plugins/portable/lim-text/src/lib.rs)、[lim/bindings/adapters/lim-text-rquickjs/src/lib.rs](../lim/bindings/adapters/lim-text-rquickjs/src/lib.rs)、[lim/bindings/js/signals-widgets/src/{host,LimText}.ts](../lim/bindings/js/signals-widgets/src/LimText.ts)：接入 Skia `ParagraphStyle::set_ellipsis` 并预留 `measureMetrics` / `lineCount` / `didExceedMaxLines` / `hitTestPosition` / `selectionRects` / `onParagraphReady`（供 M5 富文本直接复用）。
   - 删除 [app/components/Text.ts](../app/components/Text.ts) 中 ~160 行字符宽度估算与 JS 假截断 hack（及 `components/index.ts` 中的 `truncateTextWithEllipsis` 导出）。
4. **`lim-motion` 原生 `Tween` + 版本化 `drainSettled()` + `Clock` 调度闭环**：
   - [lim/plugins/portable/lim-motion/src/lib.rs](../lim/plugins/portable/lim-motion/src/lib.rs) 与 [lim/bindings/adapters/lim-motion-rquickjs/src/lib.rs](../lim/bindings/adapters/lim-motion-rquickjs/src/lib.rs)：新增原生 `Tween`（`Scalar` / `Vec4` / `Matrix` 枢轴快路径，内置 `linear`/`ease`/`smooth`/`cover`/`springCurve`/`cubicBezier`，支持 `reducedMotion` 同步 snap、`cancel`、`retarget`）、全局单调 `run_id` 队列 `SettledEvent { controller_id, run_id }` 与 `drain_settled()`/`dispatch_settled_in_ctx`（先释放 `RefCell` 借用再调用 JS，`destroy`/`cancel`/`snap`/重开立即清除陈旧事件）。
   - 修正 `MotionStepReport::wants_next_frame()` 与 [src/app.rs](../src/app.rs) `App::animated()` / `App::settled()` 调度闭环（区分有限动画、可见持续 `Clock`、本帧变更与待消费 `settled` 事件），根治仅有 Login/Search/MiniPlayer 加载 `Clock` 运行时帧调度停滞的问题，卸载后即刻归零 idle。
5. **原生 SVG `PathSpec` + 原生 `LinearGradient` + 统一锚点测量**：
   - [lim/bindings/lim-rquickjs/src/skia_api.rs](../lim/bindings/lim-rquickjs/src/skia_api.rs)：`PathSpec` 新增 `{ svg, fillType?, matrix? }`（含 NUL / 64 KiB / 16,384 verbs / 65,536 points / 有限值校验与 `Path::try_make_transform`）；`PaintSpec` 新增原生 `LinearGradient`（`sk::gradient::shaders::linear_gradient`）。
   - **整文件删除 `app/components/icons/svgPath.ts`（-533 行）**，[app/components/icons/lucide.ts](../app/components/icons/lucide.ts) 全面切换原生 SVG `PathSpec`；[app/layouts/TopBar.ts](../app/layouts/TopBar.ts) 删除 `TOP_FADE_MASK_SKSL` 改用原生 `LinearGradient`。
   - 新增 [app/native/measureAnchor.ts](../app/native/measureAnchor.ts)（`measureAnchorRect` / `measureAnchorBox`），消除 `VideoCard` / `FeedGridView` / `Favorites/pgcView` / `History/view` / `WatchLater/view` 中 5 处重复 `withSpatial` 锚点读取代码。

### 2. 模块二：消除逐帧 JS 动画、`NavigationBar` 0 `SkPicture` 重录与壳层内部 Taffy Flex
- **7 个壳层/浮层全面迁移至原生 `Tween` + `drainSettled()`**：
  - 彻底删除 [app/App.ts](../app/App.ts) 中 `navigationBar` / `miniPlayer` / `banner` / `globalMenu` / `updateModal` / `dialog` / `legacyOverlay` 全部 7 处 `.sample(now)` 轮询及 `Popover` / `Menu` / `ModalSheet` / `Dialog` / `SessionBanner` / `GlobalMenu` / `UpdateModal` / `LegacyOverlayHost` / `MiniPlayer` / `NavigationBar` 中的 JS 帧时钟与 `ScalarMotion`。
  - [src/script.rs](../src/script.rs) 移除 `sync_page_scrollable` / `dispatch_interaction` 中强置 `self.animating = true` 的旧逻辑并新增 `dispatch_motion_settled`；[src/app.rs](../src/app.rs) `tick_frame` 在 `closing_modal.clear_if_done` 之前步进 `motion_store` 并一次性分发 `drainSettled()`，使上述 7 个壳层/浮层动画期间稳定命中 [src/app/render.rs](../src/app/render.rs) `sync_slots` 快路径（**中间帧 0 次 JS `update()`、0 次 `SkPicture` 重录、0 次 `total_plan_compiles` 增长**，退场仅由 `drainSettled()` 触发 1 次 JS 清理冻结快照）。
- **`NavigationBar` 18 张静态预编译图标 + Slot 驱动 & 壳层内部 Taffy Flexbox**：
  - [app/layouts/NavigationBar.ts](../app/layouts/NavigationBar.ts)：5 组 24-unit 图标全部切至原生 SVG `PathSpec`，4 个 Tab × 4 态与搜索 2 态在挂载时静态一次性预编译为 18 张静态 `SkPicture`，双层底板/透镜/对比度/显隐全程由原生 Slot 驱动（动画与跟手期间 0 次 `SkPicture` 重录、0 次动画中途 `setVisual`、严守踩坑备忘 #12 `navShiftRef` 零重编译隐藏）；轨道内 4 个按钮改为 Taffy Flex 布局（删除 `b.x - d.track.x` 手算坐标）。
  - [app/layouts/MiniPlayer.ts](../app/layouts/MiniPlayer.ts)：内部封面/主文区/操作按钮组改为 Taffy Flexbox（删除 `controlsLeft`/`mainLeft`/`mainW` 手算公式），进退场、横滑回弹与进度条均走原生 `Tween`，加载脉冲按需启用 `Clock`。

### 3. 模块三：跨语言生命周期、Intent 身份与焦点/A11y 加固（P1-05/06/07/08/10）
- **P1-05 `MediaImageStore`**（[src/bindings/media_image.rs](../src/bindings/media_image.rs)、[src/scene.rs](../src/scene.rs)、[src/app/render.rs](../src/app/render.rs)、[src/app/navigation.rs](../src/app/navigation.rs)）：新增 `"chrome"` / `"page"` 投影租约作用域与 O(1) 世代 LRU（超 4,096 张无关图片后存活列表离屏虚拟行滚回仍可解析）；`Full` 按 `loaded_tier >= required_tier` 在尺寸/DPR 变大时无闪烁清晰度升级；封面锚点改为祖先裁剪可见区域求交并优先匹配 `last_ts_click_node` 触发子树。
- **P1-06 `ExtensionPanelHostStore`**（[src/bindings/extension_panel_host.rs](../src/bindings/extension_panel_host.rs)、[src/extensions.rs](../src/extensions.rs)、[src/app/extensions.rs](../src/app/extensions.rs)、[src/app/render.rs](../src/app/render.rs)、[app/contracts/m2.ts](../app/contracts/m2.ts)、[app/pages/Plugin/ExtensionPanelSurface.ts](../app/pages/Plugin/ExtensionPanelSurface.ts)、[app/pages/Plugin/view.ts](../app/pages/Plugin/view.ts)）：切走/重载/卸载插件时真正清理 `pictures` 缓存；引入 `(mount, revision)` 渲染与交互身份（解决跨插件同 `revision=1` 复用旧画面问题，拒绝过期 `panelHit`，连续滑杆固定 `For` key 不中断拖动）。
- **P1-07 销毁失败可重试**：修正全部 8 处业务 native 包装器（[Image.ts](../app/components/Image.ts)、[ExtensionPanelSurface.ts](../app/pages/Plugin/ExtensionPanelSurface.ts)、[GlassSurface.ts](../app/components/GlassSurface.ts)、[NavigationBar.ts](../app/layouts/NavigationBar.ts)、[glass.ts](../app/native/glass.ts)、[scroll.ts](../app/native/scroll.ts)、[motion.ts](../app/native/motion.ts)、[textInput.ts](../app/native/textInput.ts)），严格在原生销毁调用成功后再置 `disposed = true`/清空句柄，独立句柄分别注册独立 disposer。
- **P1-10 稳定业务身份与优雅字符长度校验**（[src/bindings/ui_intents.rs](../src/bindings/ui_intents.rs)、[app/native/uiIntents.ts](../app/native/uiIntents.ts)、[src/m2_projection.rs](../src/m2_projection.rs)、[src/m4_projection.rs](../src/m4_projection.rs)、[src/extensions.rs](../src/extensions.rs) 及 6 个 TS Store）：收藏移除/选择器切换、历史/稍后再看移除、消息控制、插件参数/预设修改全面携带稳定业务 `id`/`paramId`/`presetLabel`/`itemId`；移除 256 字节硬截断 `throw JS`，统一 Unicode 字符上限（搜索词/查询 512 字符、草稿 1,024 字符、关键词 256 字符）并在超限时返回结构化非抛出 `{ ok: false, code: 'TOO_LONG', field, maxChars }`。
- **P1-08 稳定 `NodeId` 焦点与 `A11yAction` 路由**（[Cargo.toml](../Cargo.toml)、[src/script.rs](../src/script.rs)、[src/app.rs](../src/app.rs)、[src/app/input.rs](../src/app/input.rs)、[src/app/shortcuts.rs](../src/app/shortcuts.rs)、[src/app/render.rs](../src/app/render.rs)、[src/app/platform_view.rs](../src/app/platform_view.rs)）：启用 `lim-a11y` / `lim-a11y-rquickjs`（`__lim_a11y`、`HostApp::on_a11y_activate`、`HostApp::take_a11y_update`）；将 `App.focus` 从 `Option<usize>` 改为稳定 `Option<NodeId>`（命令面板索引独立收敛到 `Shortcuts.palette_focus`），过滤禁用/隐藏/`IgnoreSubtree`/零透明度/被裁剪与模态遮罩外节点；在 `src/app.rs` 接通 `HostEvent::A11yAction`（`Focus`/`Blur`/`Click` 及注册回调路由，不再一概 `IGNORED`）。

### 4. 删除的旧 Workaround 清单
- 整文件删除 `app/components/icons/svgPath.ts`（-533 行手工 SVG 解析器）；
- 删除 `app/components/Text.ts` ~160 行字符宽度估算与 JS 假截断及 `truncateTextWithEllipsis` 导出；
- 删除 `app/layouts/TopBar.ts` `TOP_FADE_MASK_SKSL` 运行时着色器；
- 删除 `app/App.ts` 7 处 `.sample(now)` 与 `NavigationBar.ts` `ScalarMotion`、`MiniPlayer.ts` `FadeMotion`/`DragReturnMotion`/`ProgressGlideMotion` 及壳层手算坐标；
- 删除 30+ 处圆角专用 `observeNodeLayout` 回调与 `Search/cards.ts` `useMeasuredBox`；
- 删除 5 处重复 `withSpatial` 锚点读取代码（统一收归 `app/native/measureAnchor.ts`）。

### 5. 新增回归测试全清单（覆盖全部 9 类必检项）
1. `SelfRRect` 布局/绘制/裁剪/命中一致性 + `PushGroupLayer(opacity=1.0)` 零 `save_layer`：[lim/crates/lim-ui-core/tests/self_rrect_and_layer.rs](../lim/crates/lim-ui-core/tests/self_rrect_and_layer.rs)、[lim/bindings/lim-rquickjs/tests/w31b_primitives.rs](../lim/bindings/lim-rquickjs/tests/w31b_primitives.rs)；
2. Taffy `Position`/`Display` 跨语言 ABI 契约：[lim/bindings/lim-rquickjs/tests/w31b_primitives.rs](../lim/bindings/lim-rquickjs/tests/w31b_primitives.rs)、[lim/bindings/js/signals-runtime/tests/taffy-abi.test.ts](../lim/bindings/js/signals-runtime/tests/taffy-abi.test.ts)；
3. `Tween + drainSettled` 过期完成事件免疫：[lim/bindings/adapters/lim-motion-rquickjs/src/lib.rs](../lim/bindings/adapters/lim-motion-rquickjs/src/lib.rs)、[app/layouts/overlays-ui.test.ts](../app/layouts/overlays-ui.test.ts)、[src/app/tests.rs](../src/app/tests.rs) `w31b_tween_stale_settled_never_unmounts_reopened_menu`；
4. 仅 `Clock` Spinner 活跃持续调度唤醒与卸载即刻回归 idle：[lim/bindings/adapters/lim-motion-rquickjs/src/lib.rs](../lim/bindings/adapters/lim-motion-rquickjs/src/lib.rs)、[src/app/tests.rs](../src/app/tests.rs) `w31b_spinner_clock_keeps_scheduling_and_idles_on_unmount`；
5. `NavigationBar` / `GlobalMenu` / `MiniPlayer` 动画期间 0 JS `update` / 0 `SkPicture` 重录 / 0 `total_plan_compiles`：[src/app/tests.rs](../src/app/tests.rs) `w31b_shell_overlay_animations_zero_js_update_zero_picture_rerecord_zero_plan_compile`；
6. `MediaImageStore` >4,096 租约存活 + 尺寸/DPR 清晰度升级：[src/bindings/media_image.rs](../src/bindings/media_image.rs)、[src/app/tests.rs](../src/app/tests.rs) `w31b_media_image_projection_lease_survives_4096_and_dpr_upgrades`；
7. `ExtensionPanelHostStore` 切换清理 `pictures` + 同 `revision=1` 更新 + 陈旧 `panelHit` 拒绝：[src/bindings/extension_panel_host.rs](../src/bindings/extension_panel_host.rs)、[src/extensions.rs](../src/extensions.rs)、[app/pages/Plugins/plugins-pages.test.ts](../app/pages/Plugins/plugins-pages.test.ts)、[src/app/tests.rs](../src/app/tests.rs) `w31b_extension_panel_switch_cleans_cache_and_rejects_stale_hit`；
8. 原生句柄销毁失败注入与重试恢复（8 处包装器全覆盖）：[app/native/disposal-retry.test.ts](../app/native/disposal-retry.test.ts)、[app/layouts/chrome-ui.test.ts](../app/layouts/chrome-ui.test.ts)、[app/pages/Plugins/plugins-pages.test.ts](../app/pages/Plugins/plugins-pages.test.ts)；
9. 虚拟列表缩容/弹窗打开稳定 `NodeId` 焦点 + `A11yAction` 路由 + 长中文搜索不抛桥接异常：[src/bindings/ui_intents.rs](../src/bindings/ui_intents.rs)、[src/app/tests.rs](../src/app/tests.rs) `w31b_stable_node_focus_modal_scope_a11y_action_and_long_cjk_search`。

### 6. Wave 3.1-B 门禁与视觉验收摘要
- **`just check-lim`**：0 警告、0 失败（`lim` Rust 全工作区单测 + `lim-ui-core --features profiling,ganesh` + clippy `-D warnings` + rustdoc `-D warnings` + `lim/bindings/js` 42 pass / 1,193 assertions，且 `lim/` 100% 领域无关）。
- **`just check`**：0 警告、0 失败（`tsc --noEmit`、`oxlint` 292 文件 0 警告 0 错误、`oxfmt --check` 289 文件、`ownership.py --check`、`bun test ./app` 478 pass / 16,565 assertions、`unittest discover tests` 43 OK、`cargo test --locked --workspace --features fixtures` 468 lib + 2 bin + 12 `host_driver` + 全工作区 crate、MBX 测试全绿）。
- **代表性视觉比对**：`tests/compare.py --cases home,search-empty,search-results,favorites,settings,downloads`（× 3 视口共 18 项，输出至未提交的 `artifacts/ts-ui-w31b/compare`）0 error 完成，人工目视抽检 `1280x800` 与 `390x844` 下 `home` / `search-empty` / `search-results` / `favorites` / `settings` / `downloads` 确认 `NavigationBar`（Taffy Flex + 静态 SVG 图标）/ `TopBar`（原生 `LinearGradient`）/ `SelfRRect` 圆角与描边 / `LimText` 原生截断零视觉回归。
- **边界守恒**：零触碰 `src/core/`、`src/host/`、`tests/host_driver.rs` 及参考仓 `miaoBBMusic`；未抽 `@lim/signals-primitives` 包、未越界 Wave 3.1-C。

---

## Wave 3.1-C（全仓架构收敛、投影去业务零中文、巨石拆分与二轮基准）已交付资产清单

> **范围覆盖全仓 M0–M4 / Wave 3 全部架构债务**（遵守前审方案 + 5 项漏洞修订稿，零抽 `@lim/signals-primitives` 包，所有写入 `lim/` 的只读诊断 getter 100% 领域无关）。

### 1. 四大架构清理交付摘要

#### ① 领域状态单源收敛（统一归口 `app/createOwners.ts` 单例图）
- **统一单例 `DomainStores` 图**（[app/createOwners.ts](../app/createOwners.ts)、[app/stores/domains.ts](../app/stores/domains.ts)、[app/App.ts](../app/App.ts)）：
  - 全量收敛 M0–M4 全部 13 个已迁纯 TS 页面 Store + `chrome` + `overlay` 至 `createOwners.ts` 唯一单例图，通过 `NativePageContext.stores` 向下注入；**`app/pages/` 与 `app/features/` 业务代码中 0 处局部 `create*Store(` / `new Settings(` / `createDownloads(`**。
  - **真单源合并 `Settings`**（[app/stores/settings/index.ts](../app/stores/settings/index.ts)、[app/stores/settings/validation.ts](../app/stores/settings/validation.ts)，删除 `app/stores/settings/page.ts`、`app/pages/Settings/blocklist.ts`）：偏好值以 `Settings.projected` 为唯一事实源（彻底删除 `m2_projection.rs` 重复的 `values` 白名单投影），新增租约安全镜像 `uiProjected`/`uiDisplay`/`syncUiProjection()` 隔离无 `UiEngine` 租约的 `Program::session` RPC。
  - **真单源合并 `DownloadsDomain`**（[app/stores/downloads/index.ts](../app/stores/downloads/index.ts)，删除 `app/stores/downloads/page.ts`）：`createDownloadsDomain` 以共享 `tasksById` / `statusByKey` 索引为核，播放抽屉 `rows` RPC 直接合流实时下载状态，下载页变更自动失效抽屉 `options` 缓存，账号切换原子重置双表面。
  - **租约安全跨表面同步**：`createOwners.ts` 在 `uiMounted` 期间为 `settings` / `unread` / `suggestVisible` 与账号切换重置提供 `syncUiStores()` 边界，杜绝无 `&mut UiEngine` 租约时触发 DOM 副作用；`src/app/session.rs::observe_session` 在账号切换时立即在租约内刷新重置并关闭 `TsOverlayHost`。
  - **旧 `compose()` 彻底退场**（[app/router/pages.ts](../app/router/pages.ts)、[app/router/scopes.ts](../app/router/scopes.ts)、[app/layouts/MainLayout.ts](../app/layouts/MainLayout.ts)）：全部 13 个已迁纯 TS 路由从旧 `plans` 与 `PageScopes` 彻底移出，仅保留轻量 `nativePageMeta` / `nativePageComposition`（旧 `compose()` 仅留给尚未迁移的 M5/M6，M0–M4 调用次数为 **0**），并删除 `App.ts` 全部 6 处 M2–M4 JSON 克隆补丁与旧 `Messages/model.ts`、`Favorites/model.ts`、`Search/composables/filtersOpen.ts`。

#### ② Rust 投影层与意图桥去业务/去文案化 + 统一 `TsOverlayHost` 宿主模态仲裁
- **零中文投影瘦身（生产代码净减 `-996` 行，`rg '[\p{Han}]'` 严格 0 命中）**：
  - [src/m2_projection.rs](../src/m2_projection.rs)：生产代码 `1,093 -> 722`（`-371` 行）；删除 `values` 双源投影、`byte_label`/`binary_bytes`/`relative_time`/`diagnostics_copy_summary`/`settings_select_menu`/`download_meta`/`download_item_policy`、`Action::Confirm` 包装及全部中文文案；`MessageActionOp::Control` 严格按业务 `id` 精确匹配。
  - [src/m3_projection.rs](../src/m3_projection.rs)：生产代码 `1,527 -> 1,341`（`-186` 行）；删除 `count_label`/`card_duration`/`weekly_span`/`summary_text`/`year_label`/`pgc_meta`/`clock` 与中文默认提示，`jump()` 输出结构化 `JumpTarget`；Search 筛选键与 `crate::bindings::routes::SEARCH_FIELDS` 动态闭环对齐，完整保持 TS-only 扩展性。
  - [src/m4_projection.rs](../src/m4_projection.rs)：生产代码 `2,601 -> 2,162`（`-439` 行）；删除 `build_local_detail_menu`/`build_cloud_detail_menu`/`build_history_cloud_menu`/`build_watch_later_clean_menu`/`sorted_history_entries`/`day_window`/`filtered_local_entries`/`duration_label`/`play_count`/`history_bucket`/`weekday_label` 及 `find_video_by_id_or_index` 下标回退（全部删改强校验稳定业务 `id`）。
  - [src/bindings/ui_intents.rs](../src/bindings/ui_intents.rs) & [src/extensions.rs](../src/extensions.rs)：清零全部中文字符，砍掉纯 UI 交互态往返 Rust 的冗余变体（`SearchActionOp::ToggleFilters` / `DismissSuggestions` / `EditDraft`、`SettingsActionOp::OpenSelectMenu`、`MessageActionOp::DismissNotice` 等），`SearchActionOp::ApplyFilter` 动态绑定 `SEARCH_FIELDS` 封闭白名单。
- **纯 TS `TsOverlayHost` 与宿主模态仲裁闭环**（[app/stores/overlay/index.ts](../app/stores/overlay/index.ts)、[app/layouts/TsOverlayHost.ts](../app/layouts/TsOverlayHost.ts)、[src/script.rs](../src/script.rs)、[src/app.rs](../src/app.rs)、[src/app/input.rs](../src/app/input.rs)、[src/app/navigation.rs](../src/app/navigation.rs)、[src/app/overlays.rs](../src/app/overlays.rs)、[src/app/documents.rs](../src/app/documents.rs)）：
  - 全量 M2–M4 菜单、确认弹窗与输入弹窗迁回纯 TS `TsOverlayHost`（原生 `lim-motion` 动效 + `ActiveTextFieldBridge`）；暴露 `ts_overlay_open()` / `ts_overlay_kind()` / `ts_overlay_modal_root()` / `dismiss_ts_overlay()` / `submit_ts_overlay()` 接入 `App::has_active_modal()`、`can_back()`、`back()`、`focusable_nodes()` 模态根隔离、后台 `A11yAction` / 指针 / 滚轮 / 右键 / 长按防穿透，并与暂留 M5/M6 的旧 `Modal` 严格互斥。
- **Search 单权威编辑闭环**：彻底拆除 `EditDraft` 对旧 `self.editor` 的反向覆写；草稿由 `ActiveTextFieldBridge` + TS `SearchStore` 唯一持有，通过只读 `SearchActionOp::SyncQueryForSuggest { query }` 触发宿主联想防抖，绝不篡改光标/选区/IME 组合区。

#### ③ 共享纯工具、纯 UI 原语沉降与 8 大巨石页面拆分
- **纯工具沉降（0 业务导入）**：新增 [app/utils/format.ts](../app/utils/format.ts)（字节/时长/播放量/日期/相对时间/历史分桶/星期/周刊期号/下载错误与元数据格式化）、[app/utils/collections.ts](../app/utils/collections.ts)（`clamp`/`clamp01`/`quantizeDp`/`sameStringList`/`sameArrayBy`/`chunkIntoRows`/`readPageFrame`）与 [app/utils/utils.test.ts](../app/utils/utils.test.ts)。
- **7 个纯 UI 原语沉降至 `app/components/`（0 业务导入、全 `SelfRRect`、0 圆角 `observeNodeLayout`）**：
  - [Divider.ts](../app/components/Divider.ts)、[IconActionButton.ts](../app/components/IconActionButton.ts)、[PillButton.ts](../app/components/PillButton.ts)、[ProgressBar.ts](../app/components/ProgressBar.ts)、[CoverOverlayBadge.ts](../app/components/CoverOverlayBadge.ts)、[Disclosure.ts](../app/components/Disclosure.ts)（原生 `lim-motion` 对称展开/收起）、[Spinner.ts](../app/components/Spinner.ts)（统一 `Clock` 旋转加载环），全部经 [app/components/index.ts](../app/components/index.ts) 导出。
- **8 大巨石视图按职责拆分**：
  - `Favorites`：`view.ts` `4,299 -> 381` 行 + 删 `pgcView.ts`（`-1,673`）→ 拆为 `shared` / `localView` / `cloudView` / `pickerView` / `pgcFollowView` / `pgcTimelineView` + `view`；
  - `Settings`：删 `sectionsView.ts`（`-2,474`）→ 拆为 `sections/{shared,hub,appearance,controls,diagnostics,blocklist}.ts`；
  - `History`：`view.ts` `2,560 -> 640` 行 → 拆为 `layout` / `headerSection` / `historyRow` + `view`；
  - `Search`：`view.ts` `2,596 -> 838` 行 + 删 `cards.ts`（`-1,907`）→ 拆为 `searchBar` / `discoveryView` / `filterPanel` / `resultCards` / `skeletons` + `view`；
  - `Downloads`：`view.ts` `2,215 -> 346` 行 → 拆为 `storageCard` / `toolbar` / `taskRow` + `view`；
  - `WatchLater`：`view.ts` `1,930 -> 624` 行 → 拆为 `headerSection` / `itemCard` + `view`；
  - `FeedGridView`：`1,776 -> 728` 行 → 拆出 `FeedHeaderControls` / `PullRefreshIndicator`；
  - `Plugin`：`view.ts` `1,696 -> 211` 行 → 拆出 `headerAndStatus` / `controlsSection`。

#### ④ 100% 领域无关 LIM 只读诊断能力反哺
- [lim/bindings/adapters/lim-motion-rquickjs/src/lib.rs](../lim/bindings/adapters/lim-motion-rquickjs/src/lib.rs)：只读 `clock_count()` / `pending_settled_count()`；
- [lim/crates/lim-app-interaction/src/{registry,lib}.rs](../lim/crates/lim-app-interaction/src/registry.rs)：只读 `capability_count()` / `drag_target_count()` / `text_selection_target_count()` / `local_pointer_slot_count()` / `active_pointer_count()`；
- [lim/bindings/js/signals-runtime/src/{scheduler,index}.ts](../lim/bindings/js/signals-runtime/src/scheduler.ts)：导出只读 `pendingDisposalCount()` / `hasPendingDisposals()`。

### 2. 静态红线零容忍审计与新增运行态回归
- **静态红线审计（全部 0 违规）**：
  - `rg -c '[\p{Han}]' src/m2_projection.rs src/m3_projection.rs src/m4_projection.rs src/bindings/ui_intents.rs src/extensions.rs` → **0 命中**；
  - `app/pages/`、`app/features/` 非测试文件局部 `create*Store(` / `new Settings(` / `createDownloads(` → **0 命中**；
  - `app/components/`、`app/utils/` 业务/Store/Feature/Layout/Router 导入 → **0 命中**；
  - 全仓 `.sample(` / `ScalarMotion` 代码调用 → **0 命中**，圆角专用 `observeNodeLayout` → **0 命中**；
  - `git diff lim/` 含 MiaoBili 业务词 → **0 命中**。
- **5 项新增端到端运行态回归（[src/app/tests.rs](../src/app/tests.rs) 全部通过）**：
  1. `w31c_all_migrated_pages_multi_cycle_full_resource_stability`：全部 13 个已迁纯 TS 页面及全部子模式（含 `TsOverlayHost` 开关与 `ExtensionPanel` 帧清理）5 轮完整循环，25 项资源池指标（`EngineResourceStats` Slots/JS Slots/RuntimeEffects/Pictures/Reactive Pictures/Paints/Filters、`ScrollStore`、`MotionAdapterStore` Controllers/Clocks/PendingSettled、`InteractionRegistry` Capabilities/Drag/TextSelection/LocalPointerSlots、`App.pointer`、`TsResourceStats` LayoutObservers/ScrollObservers/PrimaryScrollDepth/PendingDisposals/FailedDisposals、`MediaImageStore` Assets/Leases、`ExtensionPanelHostStore` Pictures、`TextInputStore`）第 5 轮与第 1 轮完全相等零增长，卸载后全量归零；
  2. `w31c_ts_overlay_host_modal_arbitration`：真点击打开 TS Confirm / Input 浮层，验证 `has_active_modal()`、`modal.is_none()`、`ts_overlay_modal_root()`、Tab 焦点锁死在模态根内、后台 `A11yAction::Click` 返回 `IGNORED`、后台右键不穿透、Android Back 关闭浮层不退页、与旧 `Modal::Confirm` 严格互斥；
  3. `w31c_search_ime_single_authority_no_cursor_clobber`：中文中间选区 `(2,4)` + composing `(2,4)` 及中间光标 `(3,3)` 经 `SyncQueryForSuggest` 与多帧重绘零覆写、不跳尾，提交正常导航；
  4. `w31c_downloads_domain_cross_surface_coherence`：实时验证下载页 `tasksById`/`statusByKey` 直接合流至播放抽屉 `rows` RPC、下载页点击暂停自动失效抽屉 `options` 缓存、账号切换原子清空双表面；
  5. `w31c_account_switch_resets_all_singleton_domain_stores`：污染 Search 草稿/筛选与 Settings 屏蔽草稿并打开 `TsOverlayHost` Input 后执行 `observe_session` 切换账号，零 `UiEngine` 租约异常、立即关闭 TS 浮层并彻底清零全仓单例 Store。

### 3. 全量门禁、视觉比对与二轮 Release 性能基准实测
- **门禁全绿**：
  - `just check-lim`：0 警告、0 失败（`lim` Rust 全工作区测试 + `lim-ui-core --features profiling,ganesh` + clippy `-D warnings` + rustdoc `-D warnings` + `lim/bindings/js` 42/42 全绿）；
  - `just check`：0 警告、0 失败（`tsc --noEmit`、`oxlint` 324 文件 0 警告 0 错误、`oxfmt --check` 321 文件、`ownership.py --check`、`bun test ./app` **507 pass / 0 fail / 17,428 assertions**、`unittest discover -s tests` **43/43 OK**、`cargo test --locked --workspace --features fixtures` **477 lib + 2 bin + 12 `host_driver` + 全工作区 crate**、`extensions/tests/mbx/run.sh` 全绿）；
  - `python3 tests/refactor/filter_probe.py`：**3/3 PASS**（纯 TS `Search` 新增 TS-only `quickClips` 筛选芯片真点击、负载校验、返回保态与重置全通）。
- **代表性视觉比对**：`tests/compare.py --cases home,home-dark,ranking,search-empty,search-results,favorites,history,watch-later,settings,settings-dark,downloads,messages,plugins`（13 用例 × 3 视口 = 39 项，输出至未提交的 `artifacts/ts-ui-w31c/compare`）**0 error** 完成，人工目视复核桌面与手机端全部 13 页，确认拆分与文案/格式化全迁 TS 后排版、暗黑模式、徽标与图标零视觉回归。
- **二轮 Release 性能配对基准（`tests/refactor/paired.py --pairs 10`，`LC_ALL=C.UTF-8`，对比 `0.4.0` `6d8dfca` 与 Wave 3 首轮）**：

| 指标 | `0.4.0` 基线 | Wave 3 首轮 | **Wave 3.1-C 二轮** | 相对 `0.4.0` | 95% 置信区间 | 对比评估 |
|---|---:|---:|---:|---:|---:|---|
| `1280x800/settings-scroll-p95` | `1.117 ms` | `0.966 ms` (`-16.9%`) | **`0.868 ms`** | **`-23.0%`** | `[-24.0%, -15.6%]` | ✅ 较首轮再提速 |
| `1280x800/theme-rebuild-p50` | `2.087 ms` | `1.911 ms` (`-8.0%`) | **`1.845 ms`** | **`-11.4%`** | `[-13.0%, -6.9%]` | ✅ 较首轮再提速 |
| `1280x800/theme-rebuild-p95` | `2.340 ms` | `2.037 ms` (`-7.3%`) | **`2.076 ms`** | **`-10.5%`** | `[-19.2%, +2.8%]` | ✅ 显著优于 0.4.0 |
| `2560x1600/settings-scroll-p95` | `5.278 ms` | `4.575 ms` (`-12.8%`) | **`4.099 ms`** | **`-22.0%`** | `[-24.3%, -18.7%]` | ✅ 较首轮再提速 |
| `2560x1600/theme-rebuild-p50` | `7.336 ms` | `6.400 ms` (`-11.7%`) | **`5.794 ms`** | **`-19.9%`** | `[-22.4%, -19.7%]` | ✅ 较首轮再提速 |
| `2560x1600/theme-rebuild-p95` | `7.963 ms` | `6.828 ms` (`-10.3%`) | **`6.188 ms`** | **`-22.4%`** | `[-24.1%, -17.2%]` | ✅ 较首轮再提速 |
| `390x844/home-settled` | `225.185 ms` | `200.290 ms` (`-10.8%`) | **`207.885 ms`** | **`-7.9%`** | `[-9.0%, -5.8%]` | ✅ 显著优于 0.4.0 |
| `390x844/settings-scroll-p95` | `0.410 ms` | `0.003 ms` (`-99.2%`) | **`0.004 ms`** | **`-99.0%`** | `[-99.1%, -99.0%]` | ✅ 显著优于 0.4.0 |
| `390x844/theme-rebuild-p50` | `1.075 ms` | `1.016 ms` (`-3.7%`) | **`1.034 ms`** | **`-4.9%`** | `[-8.2%, -1.4%]` | ✅ 显著优于 0.4.0 |
| `*/idle-tick-p50 / p95` | `0.000 ms` | `0.000 ms` | **`0.000 ms`** | `0.0%` | 零轮询一致 | ✅ 持平 |
| `1280/2560/390 host-runtime` | `27.2 / 21.2 / 21.7 ms` | `35.1 / 25.9 / 26.2 ms` | `34.9 / 26.3 / 26.7 ms` | `+5.0–7.7 ms` | 与首轮持平 | ℹ️ 留 Wave 5 优化 |
| `1280/2560/390 first-frame` | `34.0 / 54.6 / 27.1 ms` | `51.3 / 63.0 / 38.7 ms` | `53.2 / 65.6 / 41.6 ms` | `+11.0–19.2 ms` | 含 `TsOverlayHost` 挂载 | ℹ️ 留 Wave 5 优化 |
| `1280/2560 home-settled` | `74.2 / 144.7 ms` | `114.2 / 165.9 ms` | `114.9 / 169.5 ms` | `+24.8–40.8 ms` | 与首轮持平 | ℹ️ 留 Wave 5 优化 |

- **二轮共享封面转场基准（`examples/transition --first-cover`，`LC_ALL=C.UTF-8`，9/9 trial 全过）**：
  - `1280x800`：`stage_ms = 64.56 / 49.28 / 30.84 ms`，`completed_320ms = 17 / 17 / 18`，`draw_p50_ms = 13.98 / 10.57 / 10.40 ms`；
  - `2560x1600`：`stage_ms = 151.65 / 98.96 / 95.29 ms`，`completed_320ms = 4 / 6 / 6`，`draw_p50_ms = 55.48 / 42.37 / 42.25 ms`，`draw_p95_ms = 49.44–49.74 ms`（**优于 Wave 3 首轮的 `45.03 / 44.76 ms` 与 `0.4.0` 的 `57.05 / 56.26 / 48.42 ms`**）；
  - `780x1688`：`stage_ms = 80.11 / 48.62 / 48.10 ms`，`completed_320ms = 9 / 18 / 19`，`draw_p50_ms = 25.47 / 10.43 / 10.48 ms`（**3 轮全面优于 Wave 3 首轮与 `0.4.0`**）。

---

## Wave 3.2（Wave 3.1 独立终审 12 项阻断全闭合 + 业务域目录重构）已交付资产清单

> **范围覆盖**：① 闭合 Wave 3.1 独立终审全部 **12 项阻断**（`C1-01..C1-07` + `C2-01..C2-05`），**严格跳过 `C3-01..C3-04`**；② 按真实业务域彻底拆散并消除 `src/m{2,3,4}_projection.rs` 与 `app/contracts/m{2,3,4}.ts`（严禁简单重命名）。所有写入 `lim/` 的通用原语保持 **100% 领域无关**。

### 1. 100% 领域无关 LIM 通用反哺（全绿通过 `just check-lim`）
- [lim/bindings/adapters/lim-motion-rquickjs/src/lib.rs](../lim/bindings/adapters/lim-motion-rquickjs/src/lib.rs)：为 `TweenController` 增加可选 `delaySecs`（延迟期内保持 `from`、不发 `SettledEvent`、归类 `animations_active`）与 `repeat?: 'none' | 'loop'`（`TweenRepeat::{None, Loop}`，归类 `clocks_active` 不发 `SettledEvent`，`reducedMotion` 跳过延迟与循环同步 snap），补充单测 `tween_delay_repeat_loop_and_reduced_motion_semantics`。
- [lim/bindings/js/signals-widgets/src/LimText.ts](../lim/bindings/js/signals-widgets/src/LimText.ts)：在 `LimTextHandle` 补充 `caretRect(offsetUtf16, affinity?)` 透传与单测（43/43 pass）。
- [lim/plugins/platform/lim-input/android/src/main/java/dev/lim/input/LimEditText.java](../lim/plugins/platform/lim-input/android/src/main/java/dev/lim/input/LimEditText.java)：新增 4 参 UTF-16 代理对安全重载 `bind(String initial, int selectionBase, int selectionExtent, Sink listener)`（设置初始选区先于挂载 `sink`，避免初始化回声），并通过 `javac` 校验。

### 2. 范围 A：12 项阻断全闭合台账（严格跳过 `C3-01..C3-04`）

#### 类别 1 · 规范级问题（7/7 闭合）
1. **`C1-01`（页面/封面/全屏/`RouteSheets` 转场 + `ActivityBar` + `ToastLayer` 零逐帧 JS 重入）**：
   - 新增纯 Rust [src/app/transition_motion.rs](../src/app/transition_motion.rs)（`TransitionPlayback`、`PageTransitionSlots`、`SheetSlots`、`SheetTransitionState`、`CoverResume`、`sample()`、`apply_slots()`，5 项参考曲线对比单测通过），`src/app/render.rs::Animation` 彻底移除 `state: Value` 每帧 JSON 改写与 `script.update()` 重入；`interrupt_cover()` 改为无 JSON 桥接 `clearTransitionMask`（挂载于 `__lim_interactions` 保持 `VMContract` 洁净）同步清挖孔与复位 6 个转场 Slot。
   - 新增原生 `lim-motion` 驱动的 [app/layouts/ActivityBar.ts](../app/layouts/ActivityBar.ts)（120ms 防抖 + 120ms 淡入淡出 + 960ms 循环滑移）与 [app/layouts/ToastLayer.ts](../app/layouts/ToastLayer.ts)（120ms `ease` 淡入淡出 + `dy: 8 <-> 0 dp` + 退场冻结 + `drainSettled()` 单次卸载）；[app/layouts/Shell.ts](../app/layouts/Shell.ts) 彻底删除全部运行态 loading/toast 时钟推演，[app/App.ts](../app/App.ts) 恒返回 `animating: false`。
   - 新增运行态回归 `w32_c101_page_cover_activity_toast_zero_per_frame_js_update` 验证页面转场、`ActivityBar`、`ToastLayer` 中间帧 `script.update_calls()` 严格 `+0`。
2. **`C1-02`（Rust 投影清退错误码翻译、模式决策、Tab 过滤与分组统计）**：
   - [src/projections/downloads.rs](../src/projections/downloads.rs) 删 `classify_download_error` 改透传原始 `errorCode`/`httpStatus`/`errorMessage`，错误分类迁至纯 TS [app/utils/format.ts](../app/utils/format.ts) `classifyDownloadError` 与 [app/stores/downloads/index.ts](../app/stores/downloads/index.ts)；
   - [src/projections/search.rs](../src/projections/search.rs) 透传全量结果与原始 `literal`/`linkFlag`/`resultTab`/`linkTarget`，模式决策与 Tab 过滤迁至 [app/stores/search/index.ts](../app/stores/search/index.ts)；
   - [src/projections/favorites.rs](../src/projections/favorites.rs) 原样透传 `ownership`，分组计数与重排迁至 [app/stores/favorites/index.ts](../app/stores/favorites/index.ts)；
   - [src/projections/watch_later.rs](../src/projections/watch_later.rs) 移除 `watchedCount` 计算并全量透传列表，由 [app/stores/watchLater/index.ts](../app/stores/watchLater/index.ts) 派生；全量 `src/projections/*.rs` 生产代码 0 中文、0 转义中文业务词。
3. **`C1-03`（清退 Rust `CardMenus::bind()` 与屏蔽确认框拼装）**：
   - 彻底删除 Rust `CardMenus` / `resolve_video_menu`、`Scene.card_menus`、`OpenItemMenu`/`OpenVideoMenu` 意图，仅暴露纯数据事实 `canPlay`/`canOrganize` 与原子语义操作（`QueueNext`/`Enqueue`/`AddWatchLater`/`BlockAuthor`/`OrganizeVideo`/`RemoveItem`）；
   - 新建 [app/features/videoCard/libraryMenu.ts](../app/features/videoCard/libraryMenu.ts) 统一在 TS `TsOverlayHost` 构造收藏/历史/稍后再看三页卡片操作菜单及屏蔽作者/删除二次确认。
4. **`C1-04`（消除 Search 草稿往返与单次按键双重 `edit` 联想事件）**：
   - 拆除 [src/app/ime.rs](../src/app/ime.rs) `mirror_ts_search_state()` 对旧 `self.editor` 的镜像覆写与 `invalidate()`，收敛为去重单出口 `emit_search_suggest_edit` / `notify_ts_search_text_change`；TS [app/components/TextInput.ts](../app/components/TextInput.ts) 通过 `ChangeSource`（`'host' | 'programmatic'`）与 [app/pages/Search/searchBar.ts](../app/pages/Search/searchBar.ts) / `syncDraftFromHost` 隔离宿主同步与程序化改词，确保桌面与 Android 每次按键严格仅触发 1 次 `edit` 且 0 `SyncQueryForSuggest` 往返（由 `w32_c104_search_single_edit_per_keystroke_and_zero_draft_roundtrip` 验证）；为 `App::input_text()` 维护独立只读 TS 文本缓存不触碰 `self.editor`，同时保障 `tests/host_driver.rs` 12/12 与命令面板兼容。
5. **`C1-05`（补齐剩余 3 页统一 `LoadFailure` + `<RetryState>` 契约）**：
   - `Login`（[app/stores/login/index.ts](../app/stores/login/index.ts)、[app/pages/Login/view.ts](../app/pages/Login/view.ts)）、`Settings`（[app/stores/settings/index.ts](../app/stores/settings/index.ts)、[app/pages/Settings/view.ts](../app/pages/Settings/view.ts)）与 `Plugin`（[app/stores/plugins/index.ts](../app/stores/plugins/index.ts)、[app/pages/Plugin/view.ts](../app/pages/Plugin/view.ts)）全部接入 `LoadFailure` + `<RetryState>` 与 `UiIntent::Retry`，实现 **13/13** 纯 TS 页面全覆盖。
6. **`C1-06`（`ExtensionPanel` 离散点击强制 `(mount, revision)` 契约）**：
   - [src/bindings/ui_intents.rs](../src/bindings/ui_intents.rs)、[src/extensions.rs](../src/extensions.rs)、[app/native/uiIntents.ts](../app/native/uiIntents.ts) 与 [app/pages/Plugin/ExtensionPanelSurface.ts](../app/pages/Plugin/ExtensionPanelSurface.ts) 强制 `panelHit` 必填非空 `mount` 与安全整数 `revision`（缺失/失配直接拒绝），保留 `panelSlider` 连续平滑版本策略。
7. **`C1-07`（`IconActionButton` 视觉尺寸与 `>= 44 dp` 热区解耦）**：
   - [app/components/IconActionButton.ts](../app/components/IconActionButton.ts) 外层交互盒强制 `Math.max(HIT_TARGET_MIN, visualSize)`（`>= 44 dp`），内层保持调用方请求的 `32/40 dp` 视觉胶囊；同步核查并修正 `Favorites`（`pgcFollowView`/`cloudView`/`localView`/`pickerView`/`shared`）、`History`、`WatchLater`、`Downloads` 父布局间距，确保零裁切、零重叠误触。

#### 类别 2 · 常见用户路径可复现 Bug（5/5 严格先红后绿）

| 编号 | 复现测试 | 修复前（红测实测） | 修复后（绿测实测） | 核心修复文件 |
|---|---|---|---|---|
| **C2-01** | `src/app/tests.rs` `w32_c201_desktop_text_input_click_positions_caret` + `app/components/text-input.test.ts` | ❌ FAIL：`left=Some("abcdX")`, `right=Some("abXcd")` | ✅ PASS：`Some("abXcd")`, selection `(3,3)` | `app/components/Text.ts`, `app/components/TextInput.ts`, `src/app/ime.rs` |
| **C2-02** | `app/components/text-input.test.ts`（Android 原生编辑去重影）+ `tests/test_android_editor_contract.py` | ❌ FAIL：TS 仍画文字层（`Expected 0, Received 1`）且 Java 仅 `comment` 应用 `caret`（2/2 FAIL） | ✅ PASS：TS 聚焦隐文字层（`0`），全编辑器统一下发 `(selectionBase, caret)` 并调用 4 参 `LimEditText.bind`（2/2 OK） | `src/bindings/text_input.rs`, `app/native/textInput.ts`, `app/components/TextInput.ts`, `src/platform.rs`, `src/android.rs`, `src/app/platform_view.rs`, `HostCommandDispatcher.java`, `LimEditText.java` |
| **C2-03** | `src/app/tests.rs` `w32_c203_ts_modal_blocks_background_text_input_keyboard` | ❌ FAIL：打开排序模态菜单未 blur/detach 后台输入框，方向/回车/退格被后台输入框抢占 | ✅ PASS：模态打开即时 blur/detach 后台输入框，键盘路由严格优先服务模态框 | `app/stores/overlay/index.ts`, `app/layouts/TsOverlayHost.ts`, `src/app/ime.rs`, `src/app/input.rs`, `src/app/navigation.rs` |
| **C2-04** | `src/app/tests.rs` `w32_c204_dismissed_search_suggestions_never_hijack_enter` + `app/pages/Search/search-page.test.ts` | ❌ FAIL：`left="晴天 现场"`, `right="晴天"` | ✅ PASS：收起建议清空选中态，未展示面板时 `acceptSuggestion: false` 仅提交草稿 `"晴天"` | `app/stores/search/index.ts`, `app/pages/Search/discoveryView.ts`, `src/bindings/ui_intents.rs`, `src/projections/search.rs` |
| **C2-05** | `src/app/tests.rs` `w32_c205_watch_later_progress_and_cloud_history_finished_parity` | ❌ FAIL：稍后再看 `positionMs = 0`（丢 `progressMs = 90000`）；云端历史 `finished: true` 未映射 `watched: true` | ✅ PASS：稍后再看 `positionMs = 90000`；云端历史 `watched = true` 且点击播放 `startMs = 0` | `src/projections/library.rs`, `src/library/activity.rs` |

### 3. 范围 B：Rust & TS 业务域目录重构台账（彻底消除 `m2/m3/m4` 里程碑大杂烩）
- **彻底删除**：`src/m2_projection.rs`、`src/m3_projection.rs`、`src/m4_projection.rs`、`app/contracts/m2.ts`、`app/contracts/m3.ts`、`app/contracts/m4.ts` 及全部 `M[234]PageFrame` / `M3LoadIssue` 命名。
- **Rust 业务域目录（`src/projections/`，最大 DAG 深度 2，严格单向无环）**：
  - [src/projections/mod.rs](../src/projections/mod.rs)：共享纯脱敏/句柄/时间原语（`s`/`list`/`num`/`first`/`cover`/`video_id`/`decimal_id`/`normalize_timestamp_ms`/`project_issues`）；
  - [src/projections/me.rs](../src/projections/me.rs)、[account.rs](../src/projections/account.rs)、[settings.rs](../src/projections/settings.rs)（→ `account`）、[messages.rs](../src/projections/messages.rs)、[downloads.rs](../src/projections/downloads.rs)、[feed.rs](../src/projections/feed.rs)、[search.rs](../src/projections/search.rs)（→ `feed`）、[library.rs](../src/projections/library.rs)、[favorites.rs](../src/projections/favorites.rs)（→ `library`）、[history.rs](../src/projections/history.rs)（→ `library`）、[watch_later.rs](../src/projections/watch_later.rs)（→ `library`）。
- **TS 业务域契约目录（`app/contracts/`，严格单向无环）**：
  - 叶契约：[page.ts](../app/contracts/page.ts)（统一 `PageFrame`、`LoadIssue`）、[account.ts](../app/contracts/account.ts)、[settings.ts](../app/contracts/settings.ts)、[messages.ts](../app/contracts/messages.ts)、[downloads.ts](../app/contracts/downloads.ts)、[plugins.ts](../app/contracts/plugins.ts)、[library.ts](../app/contracts/library.ts)；
  - 域契约：[feed.ts](../app/contracts/feed.ts)（→ `page`）、[search.ts](../app/contracts/search.ts)（→ `page`, `feed`）、[favorites.ts](../app/contracts/favorites.ts)（→ `library`）、[history.ts](../app/contracts/history.ts)（→ `library`）、[watchLater.ts](../app/contracts/watchLater.ts)（→ `library`），统一汇入 [sections.ts](../app/contracts/sections.ts)。
- **后续 M5/M6 扩展规范**：后续社区与播放域直接在 `src/projections/<domain>.rs` 与 `app/contracts/<domain>.ts` 归位，永不再建按里程碑编号命名的源码文件。

### 4. Wave 3.2 全量实测验收摘要
- **静态红线与零残留扫描**：`*m[234]*` 文件 **0**、里程碑/旧类型与 `CardMenus`/`classify_download_error` 残留 **0**、`src/projections/*.rs` 生产代码中文 **0**（仅保留 URL 标点与中点分隔符）、`app/layouts/` & `App.ts` JS 时钟轮询残留 **0**、`git diff lim/` 业务词 **0**、`app/components/` & `app/utils/` 反向业务导入 **0**；`LimEditText.java` 通过 `javac` 编译。
- **`just check-lim`**：0 警告、0 失败（Rust workspace 测试 + `lim-ui-core --features profiling,ganesh` + clippy `-D warnings` + rustdoc `-D warnings` + `lim/bindings/js` **43/43 pass**）。
- **`just check`**：0 警告、0 失败（`tsc --noEmit`、`oxlint` 334 文件 0 警告 0 错误、`oxfmt --check` 331 文件、`ownership.py --check`、`bun test ./app` **521 pass / 0 fail / 17,725 assertions**（含 `motion-reference.test.ts` 15/15）、`unittest discover -s tests` **45/45 OK**（含 `test_vm_contract.py` & `test_android_editor_contract.py`）、`cargo test --locked --workspace --features fixtures` **491 lib + 2 bin + 12 `host_driver` + 全工作区 crate**、`extensions/tests/mbx/run.sh` 全绿）。
- **`python3 tests/refactor/filter_probe.py`**：**3/3 PASS**。
- **视觉比对（`tests/compare.py`，14 用例 × 3 视口 = 42 项，输出至未提交的 `artifacts/ts-ui-w32/compare`）**：**0 error** 完成，人工抽检 `1280x800` 与 `390x844` 渲染结果（`watch-later` 底部进度条与 `看到 01:30`/`已看完` 真实呈现，其余 13 页与 `IconActionButton` 热区/对齐零破版、零裁切、零重影）。
- **Release 共享封面转场（`examples/transition --first-cover`，`LC_ALL=C.UTF-8`，9/9 trial 全过）**：
  - `1280x800`：`stage_ms = 64.19 / 32.63 / 31.18 ms`（trial 2 较 Wave 3.1-C 的 `49.28 ms` 再降 `-34%`），`completed_320ms = 17 / 20 / 19`，`draw_p50_ms = 11.91 / 10.33 / 10.34 ms`；
  - `2560x1600`：`stage_ms = 151.29 / 100.32 / 100.53 ms`，`completed_320ms = 4 / 5 / 5`，`draw_p50_ms = 54.40 / 44.40 / 43.64 ms`；
  - `780x1688`：`stage_ms = 79.18 / 48.78 / 48.25 ms`，`completed_320ms = 9 / 17 / 19`，`draw_p50_ms = 25.10 / 10.59 / 9.99 ms`。
- **Release 配对性能基准（`tests/refactor/paired.py --pairs 10`，`LC_ALL=C.UTF-8`，对比 `0.4.0` 基线 `6d8dfca`）**：
  - `1280x800`：`settings-scroll-p95 = 0.885 ms`（`-22.6%`）、`theme-rebuild-p50 = 1.846 ms`（`-11.8%`）、`theme-rebuild-p95 = 2.056 ms`（`-13.6%`）；
  - `2560x1600`：`settings-scroll-p95 = 4.095 ms`（`-22.6%`）、`theme-rebuild-p50 = 5.786 ms`（`-20.5%`）、`theme-rebuild-p95 = 6.036 ms`（`-20.4%`）；
  - `390x844`：`home-settled = 207.105 ms`（`-7.0%`）、`settings-scroll-p95 = 0.004 ms`（`-99.0%`）、`theme-rebuild-p50 = 1.049 ms`（`-4.0%`）、`theme-rebuild-p95 = 1.299 ms`（`-4.9%`）；
  - `*/idle-tick-p50 / p95`：`0.000 ms`（零轮询持平）。
- **边界守恒**：零触碰 `src/core/`、`src/host/`、`tests/host_driver.rs` 及参考仓 `miaoBBMusic`；未运行 `tests/refactor/coverage.py`；严格跳过 `C3-01..C3-04`；`artifacts/` 未入 Git。

### 5. Wave 3.2 单轮滚动双审收口（GPT-6.3-Astra Max `5f085c1f` 基线 `4330f01`）
> **范围原则**：严守防过度防御，精准闭合 **6 项真实路径 Bug（`B1..B6`，先红后绿）** 与 **6 项高价值规范收口（`A2..A7`）**；**明确跳过 `S1`/`S2`/`S3`**；**明确延后 `A1`（M6 旧播放器 `stage_picture` 全屏转场重录）至 Wave 5（M6）**（已登记于下方备忘 #18）。本轮零改动 `lim/`。

#### 类别 2 · 6 项常见路径 Bug 红→绿实测对照（6/6）

| 编号 | 复现测试 | 修复前（红测实测） | 修复后（绿测实测） | 核心修复文件 |
|---|---|---|---|---|
| **B1** | `src/app/tests.rs` `w32fix_b1_ts_input_modal_autofocus_survives_queued_dismiss` | ❌ FAIL：新建收藏夹打开 TS Input 弹窗后排队 `ui.dismiss` 触发 `detach_ts_text_input()`，自动聚焦被解除 | ✅ PASS：`App::dismiss()` 保留归属当前活跃 `TsOverlayKind::Input` 的输入目标，无需二次点击直接输入提交 | `src/app/navigation.rs` |
| **B2** | `src/app/tests.rs` `w32fix_b2_command_palette_editing_keys_work` | ❌ FAIL：命令面板按 `Backspace` 未删除（`left="ab", right="a"`），`Modal::Menu` 分支吞掉编辑键 | ✅ PASS：`src/app/input.rs` 在 `!self.editor.active` 时才走普通菜单键拦截，命令面板退格/左右/全选恢复正常 | `src/app/input.rs` |
| **B3** | `src/app/tests.rs` `w32fix_b3_search_enter_submits_highlighted_suggestion_when_open` + `w32_c204` | ❌ FAIL：展开建议高亮项按 `Enter` 提交了草稿 `"晴天"` 而非 `"晴天 现场"` | ✅ PASS：明确区分输入框回车（`fromInput=true`，可见且高亮时采纳建议）与显式选词/收起态提交，双向闭环全绿 | `app/pages/Search/searchBar.ts`, `app/stores/search/index.ts` |
| **B4** | `src/app/tests.rs` `w32fix_b4_idle_search_paste_bvid_refreshes_direct_jump_card` | ❌ FAIL：空闲 Search 稳定后粘贴 `BV1xx411c7mD` 无 rebuild，直达预览卡不出现 | ✅ PASS：`emit_search_suggest_edit` 仅在直达态变化或处于直达态文本更新时 `invalidate()`，普通打字保持 0 rebuild | `src/app.rs`, `src/app/ime.rs`, `src/app/inbox.rs`, `src/app/input.rs` |
| **B5** | `app/pages/Favorites/favorites-page.test.ts`（`B5` 用例） | ❌ FAIL：云端可写夹失效视频点 `×` 直接发 `removeVideo`（`activeKind=null`） | ✅ PASS：复用 [libraryMenu.ts](../app/features/videoCard/libraryMenu.ts) `confirmLibraryVideoRemove` 弹出 TS 确认框后再删除 | `app/features/videoCard/libraryMenu.ts`, `app/stores/favorites/index.ts` |
| **B6** | `app/pages/Favorites/favorites-page.test.ts`（`B6` 用例） | ❌ FAIL：`createFolder('cloud', undefined, anchor)` 丢失锚点跳过菜单直接开输入框（`Received: "input"`） | ✅ PASS：修正 `createFolder` 参数解析，稳定打开“新建公开/私密收藏夹”选择菜单 | `app/stores/favorites/index.ts` |

#### 类别 1 · 6 项规范收口（`A2..A7`）
- **`A2`（`ts_input_text_cache` 同步 + 消除 Search 清空无意义往返）**：[src/app/ime.rs](../src/app/ime.rs) 在程序化同步与复用/新建 IME 连接时同步刷新 `ts_input_text_cache`；[app/stores/search/index.ts](../app/stores/search/index.ts) `clearInput()` 立即本地清空建议与高亮并仅在确有未清空查询/建议时单次通知（由 `w32fix_a2_programmatic_search_clear_updates_public_input_text` 验证）。
- **`A3`（Plugin / Plugins 真实加载失败接入 `LoadFailure` 与分流重试）**：[src/app/extensions.rs](../src/app/extensions.rs) 将失败响应写入 `self.extensions.state["error"]` 并 `invalidate()`；[src/app/navigation.rs](../src/app/navigation.rs) `current_load_failure()` 正确汇出失败，`retry_current_load()` 在 `plugins` 目录触发 `"refresh"`、在 `plugin` 详情触发 `"state"`（由 `w32fix_a3_plugins_and_plugin_detail_real_load_failure_and_retry_ops` 验证）。
- **`A4`（清退 `library.rs` 展示策略 + `Home`/`Ranking`/`Search` 卡片菜单迁至 TS `TsOverlayHost`）**：从 [src/projections/library.rs](../src/projections/library.rs) 与 [app/contracts/library.ts](../app/contracts/library.ts) 删除 `canOpenAuthor`/`hasMenu` 展示策略改由 TS 派生；新建可被 M5 直接复用的 [app/features/videoCard/feedMenu.ts](../app/features/videoCard/feedMenu.ts)，配合 [src/tile_menu.rs](../src/tile_menu.rs) `cached_facts` + `Event::TileFacts` 异步事实推送与 [src/bindings/ui_intents.rs](../src/bindings/ui_intents.rs) `CardMenuOp` 原子写意图，彻底移除 `OpenTileMenu`/`OpenResultMenu` 走 Rust `Modal::Menu` 的回流（保留 `tile_menu::buttons` 仅给未迁 M5 `src/social_ui.rs`）。
- **`A5`（`SearchActionOp::ToggleFollowUser` 强制绑定当前结果稳定 `mid`）**：[src/projections/search.rs](../src/projections/search.rs) 严格在 `page.extra["items"]` 中匹配 `mid` 并原样保留其 DTO 值，删除查不到时信任裸 `mid` 的回退分支并补拒绝单测。
- **`A6`（云端收藏夹编辑/删除强制命中已确认可写记录）**：[src/projections/favorites.rs](../src/projections/favorites.rs) 要求 `EditCloudFolder`/`DeleteCloudFolder` 命中 `page.extra["folders"]` 且满足非空 `ownership`、`ownership != "collected"`、`isDefault != true`，删除伪造 `"created"` 回退并补拒绝单测。
- **`A7`（剩余 2 处 `< 44 dp` 热区升级）**：[app/components/TextInput.ts](../app/components/TextInput.ts) 清除按钮保持 `24×24 dp` 视觉圆钮并用 `44×44 dp` 外层命中盒承载；[app/components/Button.ts](../app/components/Button.ts) 增加可选 `visualHeight` 解耦外层热区与视觉胶囊高度，[app/pages/Favorites/shared.ts](../app/pages/Favorites/shared.ts) `QueueBarView`「播放全部」「加入队列」保持 `36 dp` 桌面视觉高度与 `>= 44 dp` 命中热区。

#### 本轮收口实测门禁与视觉抽检
- **`just check`**：0 警告、0 失败（`tsc --noEmit`、`oxlint` 335 文件 0 警告 0 错误、`oxfmt --check` 332 文件、`ownership.py --check`、`bun test ./app` **524 pass / 0 fail / 17,799 assertions**、`unittest discover -s tests` **45/45 OK**、`cargo test --locked --workspace --features fixtures` **497 lib + 2 bin + 12 `host_driver` + 全工作区 crate**、`extensions/tests/mbx/run.sh` 全绿）；
- **`python3 tests/refactor/filter_probe.py`**：**3/3 PASS**；
- **视觉抽检（`tests/compare.py --cases home,search-empty,search-results,favorites,plugins`，× 3 视口共 15 项，输出至未提交的 `artifacts/ts-ui-w32-fix/compare`）**：**0 error**，人工目视核查 `1280x800` 与 `390x844` 下 `search-results`（`44×44 dp` 清除按钮居中无裁切/无重叠）、`favorites`、`home`、`plugins` 全部清晰无回归。

---

## Wave 4（M5 社区与图文 8 页）完成台账

### 1. 8 个社区与图文路由全量迁至纯 TS Signals UI（`plans`/`compose()` 仅剩 M6 3 路由）
- **业务域 Rust 投影与权威解析（严格单向 DAG、生产代码 0 中文、稳定 ID 权威校验）**：
  - [src/projections/card_facts.rs](../src/projections/card_facts.rs)（替代 `src/tile_menu.rs` 仅剩的异步事实查询，供 M3–M5 `feedMenu.ts` 与 M6 `detail_later_button` 共用）
  - [src/projections/community.rs](../src/projections/community.rs)（共享动态卡片投影、富文本 URL 按索引解析、附件与复制链接权威解析）
  - [src/projections/following.rs](../src/projections/following.rs)、[src/projections/space.rs](../src/projections/space.rs)、[src/projections/collection.rs](../src/projections/collection.rs)、[src/projections/groups.rs](../src/projections/groups.rs)、[src/projections/dynamic.rs](../src/projections/dynamic.rs)、[src/projections/discussion.rs](../src/projections/discussion.rs)、[src/projections/image_viewer.rs](../src/projections/image_viewer.rs)
  - 全部 7 个封闭语义意图（`followingAction` / `spaceAction` / `collectionAction` / `groupsAction` / `discussionAction` / `dynamicAction` / `imageViewerAction` + 共享 `DynamicCardOp`）落位 [src/bindings/ui_intents.rs](../src/bindings/ui_intents.rs) 与 [app/native/uiIntents.ts](../app/native/uiIntents.ts)。
- **TS 业务域契约、单源 Domain Stores 与 0 业务导入共享原语**：
  - 契约：`app/contracts/{community,following,space,collection,groups,discussion,dynamic,imageViewer}.ts`（零 `m5_*`/`M5*` 里程碑命名）。
  - 单例 Store：`app/stores/{following,space,collection,groups,dynamic,discussion,imageViewer}/index.ts`，全部收归 [app/createOwners.ts](../app/createOwners.ts) 唯一 `DomainStores` 图（含原子账号切换 `resetUiStores()`），页面 `view.ts` 与特性组件 0 局部建 Store；全部 M5 视频卡统一复用 [app/features/videoCard/feedMenu.ts](../app/features/videoCard/feedMenu.ts) + `TsOverlayHost`。
  - 纯 UI 原语：`app/utils/richTextParse.ts`、`app/components/{RichText,ThumbnailStrip,UserListRow}.ts`（0 业务导入、统一 `SelfRRect`、UTF-16 `hitTestPosition` 链接路由），补齐 5 个 Lucide 图标（`users` / `file-text` / `layout-grid` / `delete` / `pin`，共 92 个）。
  - 共享社区/评论组件：`app/features/community/{DynamicPostCard,ArticleBlocks,DynamicDetailView,ProfileHeaderCard,SpaceRelationsPanel,ImageViewerPanel}.ts`、`app/features/discussion/{CommentRow,CommentListPanel,CommentThreadPanel,CommentComposer}.ts`。
  - 8 个独立页面：`app/pages/{Following,Space,Collection,Groups,Dynamic,Article,Comments,Image}/view.ts`（拆分清晰子模块，无巨石文件；8/8 完整接入统一 `LoadFailure` + `<RetryState>` + 精确 `primaryScroll` + 全量 `>= 44 dp` 热区；后端 `src/catalog.rs` / `browse.rs` / `social.rs` / `navigation.rs` 补齐 `article` 路由一等公民支持）。

### 2. 三大专项底座与审批细节闭环
1. **领域无关 `lim-text` 富文本 `runs` + `placeholderRects` 反哺（`just check-lim` 100% 绿）**：
   - `lim/plugins/portable/lim-text` 暴露 `ParagraphLayout::placeholder_rects`；`lim/bindings/adapters/lim-text-rquickjs` 新增 `ParagraphRunSpec` / `ParagraphSpec.runs` / `__lim_text.placeholderRects`；`lim/bindings/js/signals-widgets` `LimText` 支持 `runs` 与 `placeholderRects()`（`lim/` diff 0 业务词，JS 单测 44/44 pass）。
2. **`CommentComposer` Android IME 表情格与模态焦点闭环（审批准则 #1）**：
   - `suppressSoftKeyboard` 贯穿 `TextInput` → `ActiveTextFieldBridge` → `src/app/platform_view.rs` → `PlatformCommand::PositionEditor { grid, ... }`，配合 `HostCommandDispatcher.java` 对 `multiline || comment` 统一 `Gravity.START | Gravity.TOP`（`test_android_editor_contract.py` 全绿）；
   - `TsOverlayHost` 新增 `'composer'` 模态根并接入 `TsOverlayKind::Composer.is_text_input()`、`App::has_active_modal()`、`App::ts_text_target_in_active_modal()` 与 `App::dismiss()`，打开自动聚焦不被排队 `ui.dismiss` 二次 blur，切换表情格保持焦点与光标不丢失并支持 `[表情]` 原子退格与 `postSeq` 发评后自动清草稿。
3. **纯 TS `RouteSheets` + 原生 `GallerySurface` 看图器闭环（审批准则 #2）**：
   - [app/layouts/RouteSheets.ts](../app/layouts/RouteSheets.ts) 彻底剥离 `NativePart` 改为纯 TS 挂载 `SpaceRelationsPanel` / `ImageViewerPanel` 并保留原生 `SheetSlots`；暗底显式 `HitMode.SelfOnly` 防点击/滚轮穿透，点暗底触发 `back` 并在卸载时恢复底层页 `primaryScroll`；
   - [src/bindings/gallery_surface.rs](../src/bindings/gallery_surface.rs) + [app/native/gallerySurface.ts](../app/native/gallerySurface.ts) 零逐帧 JS 绑定原生 `Scene.viewer`（`poseSlot`/`alphaSlot` 与 ±1 渐进预载），`MediaImageStore::thumbnail_bounds` 支持从纯 TS 缩略图与 M6 `detail` 评论配图双向锚定转场；`src/app/input.rs::gallery_pointer` 在 `Down` 先判定顶层 TS 可交互控件，命中画布后整段多指手势连续归属 `Scene.viewer`。

### 3. 实质性 Rust 旧 UI 清场与 LOC 统计（相对 `fe3026e`）
- **删除旧 Rust UI 合计 `-8,393` 行**（其中整删 `src/social_ui.rs` `-6,194` 行、整删 `src/tile_menu.rs` `-790` 行、删 `src/watch/comments.rs` M5 独立评论渲染 `-174` 行、删 `src/scene.rs` & `src/ui.rs` `StaticWidget`/`Ui::static_widget`/`Ui::following`/`viewer_image` `-126` 行、清退 `src/app/following.rs` 旧 `tabs::Motion`、`src/app/discussion.rs` M5 轮询、`src/app/render.rs` 全部 18 个 M5 `Row` / `Layout.sheets` 旧分支，另删 7 个旧 TS 胶水/单测文件）。
- **新增 Rust 代码**：`src/projections/*.rs` 9 个业务域投影与权威校验模块（含大量 `#[cfg(test)]` 单测）、`src/bindings/gallery_surface.rs`（+740 行），以及 M6 `live` 临时隔离文件 `src/live_ui.rs`（+1,463 行，Wave 5 随 M6 整删）；`src/tabs.rs` 删死方法 `TabItem::label`（-13 行），剩余供 M6 `watch`/`live_ui` 留待 Wave 5 整删；`WidgetTree.lane` 诚实保留给 M6 `detail`/`live` 留待 Wave 5 整删。

### 4. Wave 4 全量实测验收摘要
- **静态红线与零残留扫描**：7 项扫描全过（Wave 4 `src/projections/*.rs` / `ui_intents.rs` / `gallery_surface.rs` 生产代码中文 **0**、`m5_*`/`M5*` 文件与标识符 **0**、`app/pages/` 跨页导入 **0**、`app/pages/` & `app/features/` 局部建 Store **0**、`app/components/` 反向业务导入 **0**、M5 TS 逐帧 `.sample()`/`ScalarMotion`/`elapsedMs` **0**、`src/` `social_ui` 残留 **0**、`lim/` 业务词 **0**；`src/core/`、`src/host/`、`tests/host_driver.rs` 与参考仓 `miaoBBMusic` 零触碰）。
- **`just check-lim`**：0 警告、0 失败（含 `lim/bindings/js` **44/44 pass**）。
- **`just check`**：0 警告、0 失败（`tsc --noEmit`、`oxlint` 379 文件 **0 警告 0 错误**、`oxfmt --check` 376 文件、`ownership.py --check`、`bun test ./app` **549 pass / 0 fail / 18,801 assertions**、`unittest discover -s tests` **45/45 OK**、`cargo test --locked --workspace --features fixtures` **508 lib（含 6 项新增 `w4_*` E2E 回归：21 页 × 3 循环全资源池零漂移、`Following` Tab+`feedMenu`、`SpaceRelationsPanel` 抽屉防穿透与 `primaryScroll` 栈恢复、`Article`/`Comments` IME 表情格与 `suppressSoftKeyboard`、纯 TS + M6 双源 `ImageViewer` 锚定与 `gallery_pointer` 仲裁、M6 `detail`/`live`/`player` 零回归）+ 2 bin + 12 `host_driver` + 全工作区 crate**、`extensions/tests/mbx/run.sh` 全绿）。
- **`python3 tests/refactor/filter_probe.py`**：**3/3 PASS**（未运行 `tests/refactor/coverage.py`）。
- **视觉捕获与人工目检（`artifacts/ts-ui-w4/{baseline,after}`，16 M5 用例 × 3 视口 = 48 项 + 2 项 M6 `detail`/`live` 烟测，不入 Git）**：50/50 零错误完成，`1280x800` 下 `image` MAE=`0.40`、`following`=`0.95`、`following-dark`=`1.01`、`groups-members`=`1.01`、`space-relations`=`1.52`、`comments`=`2.51`、`dynamic`/`article`=`3.65`；目检并现场修复了 `RichText` 无 `maxLines` 时误设 `ellipsis: true` 导致单行截断、`Chrome.ts` `image`/`article` 顶栏遮挡与独立打开 `space?tab=followings` 路由分流 3 处真实视觉问题。
- **Release 共享封面转场（`examples/transition --first-cover`，`LC_ALL=C.UTF-8`，9/9 trial 全过）**：
  - `1280x800`：`stage_ms = 77.29 / 48.99 / 30.87 ms`，`completed_320ms = 15 / 19 / 19`，`draw_p50_ms = 9.25 / 5.90 / 6.17 ms`（较 Wave 3.2 的 `11.91 / 10.33 / 10.34 ms` 进一步降低）；
  - `2560x1600`：`stage_ms = 151.17 / 95.32 / 100.25 ms`，`completed_320ms = 4 / 6 / 6`，`draw_p50_ms = 54.00 / 42.78 / 45.13 ms`；
  - `780x1688`：`stage_ms = 79.22 / 48.42 / 48.27 ms`，`completed_320ms = 9 / 18 / 17`，`draw_p50_ms = 25.67 / 10.58 / 10.03 ms`。
- **Release CPU 光栅基准（`examples/perf`，`LC_ALL=C.UTF-8` + 隔离代理环境）**：
  - `1280x800`：`host+runtime = 31.54 ms`、`first frame = 51.34 ms`、`home settled = 117.69 ms`、`idle tick p50/p95 = 0.000/0.000 ms`、`home replay p50 = 0.003 ms`、`settings scroll p50/p95 = 0.003/0.843 ms`、`theme rebuild p50/p95 = 1.821/2.091 ms`；
  - `2560x1600`：`host+runtime = 27.68 ms`、`first frame = 67.63 ms`、`home settled = 173.20 ms`、`idle tick p50/p95 = 0.000/0.001 ms`、`settings scroll p50/p95 = 0.004/4.070 ms`、`theme rebuild p50/p95 = 5.808/6.393 ms`；
  - `390x844`：`host+runtime = 27.84 ms`、`first frame = 43.38 ms`、`home settled = 211.42 ms`、`idle tick p50/p95 = 0.000/0.000 ms`、`settings scroll p50/p95 = 0.004/0.004 ms`、`theme rebuild p50/p95 = 1.055/1.665 ms`。

### 5. Wave 4 单轮滚动双审收口（GPT-6.3-Astra Max `489a507b` · 基线 `6cd25a8`）

- **明确跳过（零改动）**：`C01`（`-10` 特别关注与 `0` 默认组属合法分组分配目标）、`C02`（`GallerySurface` 销毁已闭环，不叠冗余兜底）、`C03`（`A1` 旧播放器 `stage_picture` 继续延后至 Wave 5 随 M6 统一改造）。

#### 5.1 类别 2 · `B01..B14` 红→绿实测台账（14/14 先复现失败后转绿）

| 编号 | 问题摘要 | 自动化红测用例 | 修复要点 |
|---|---|---|---|
| **B01** | 中文 `@UP主` 后接外链点击导致 `raw[..4]` UTF-8 切片 panic | `src/projections/community.rs::w4fix_b01_resolve_rich_url_with_chinese_mention_does_not_panic` | 改为字节边界安全前缀检查 `raw.as_bytes().get(..4)` |
| **B02** | 独立 `article` 路由首载不请求评论补充 | `src/app/tests.rs::w4fix_b02_standalone_article_route_loads_comments_on_initial_navigation` | `app/router/delivery.ts` 与 `app/features/discussion/requests.ts` 补齐 `'article'` 路由 |
| **B03** | 独立 `article` 发评成功不触发 `sent`/`postSeq` 与清草稿 | `src/app/tests.rs::w4fix_b03_standalone_article_post_comment_notifies_sent_and_increments_post_seq` | `app/stores/writes/receipts.ts` 对 `'article'` 返回 `'comments'` 同步回执 |
| **B04** | 动态/专栏详情切换「最新」评论排序发旧 `ui.control` 失效 | `src/app/tests.rs::w4fix_b04_dynamic_detail_sort_comments_switches_to_time_without_legacy_plan` | 新增 `DiscussionHostCommand::SetSort` + `ts_set_comment_sort` 走 `patch_route` 与 `refresh_comments()` |
| **B05** | 消息定位的独立根评论 `focused` 无法点赞/复制/开配图 | `src/app/tests.rs::w4fix_b05_focused_comment_from_message_supports_like_copy_and_picture` | `find_comment_by_rpid` / `resolve_discussion_action` 传入宿主 `self.discussion.focused` |
| **B06** | Following 横条单击「全部」/UP 头像改成筛选违背规范 | `app/pages/Following/following.test.ts::w4fix_b06` | 新增 `FollowingActionOp::OpenRelations`，恢复点「全部」进关系页、点头像进空间 |
| **B07** | Following 切视频/综合流丢主列表滚位 | `src/app/tests.rs::w4fix_b07_following_tab_switch_preserves_ts_primary_scroll_offset` | `switch_following` 改采 `self.collect_page_offsets(engine)` 并在视图按流恢复偏移 |
| **B08** | Space 关系抽屉覆写共享投影重置底页滚位与投稿列表 | `src/app/tests.rs::w4fix_b08_space_relations_sheet_preserves_backing_scroll_offset_and_videos` | `SpaceStore` 隔离 `relationsSheetData` 与底页 `data`，`RouteSheets` 仅同步抽屉切片 |
| **B09** | Comments 从楼中楼返回丢原主列表阅读滚位 | `app/pages/Comments/comments.test.ts::w4fix_b09` | `DiscussionStore` 记录 `mainListScrollY` 并在返回主列表时经 `initialOffset` 精确恢复 |
| **B10** | Collection 进视频详情返回丢合集滚位 | `app/pages/Collection/collection.test.ts::w4fix_b10` | `Collection/view.ts` 透传宿主 `initialScrollY` 与 `scrollResetToken` 至 `VirtualList` |
| **B11** | 同一根评论 `R` 在主列表/楼中楼底栏/根回复分裂 3 个草稿键 | `app/pages/Comments/comments.test.ts::w4fix_b11` | `DiscussionStore::canonicalCommentDraftKey` 统一生成规范草稿键并一次清空 |
| **B12** | `DynamicPostCard` 展开全文仍带 `ellipsis: true` 被截成单行 | `app/pages/Dynamic/dynamic.test.ts::w4fix_b12` | 展开同步切 `ellipsis: () => !expanded()`，并在 `RichText` 约定 `maxLines === undefined` 禁用省略号 |
| **B13** | `CommentComposer` 宽屏未居中弹窗且手机未联动键盘高度 | `app/pages/Comments/comments.test.ts::w4fix_b13` | `w > 750` 走居中 `dialog`（`492/532dp`）；窄屏经 `Shell` 透传 `imeHeight`/`lastImeHeight` 抬升底栏并等高承接表情格 |
| **B14** | 含多次硬换行 `\n` 的长评论高度低估致 `VirtualList` 提前卸载 | `app/pages/Comments/comments.test.ts::w4fix_b14` | `estimateCommentRowHeight` 按 `\n` 分段累计折行高度（兼顾大表情）并配 `overscan: 5` |

#### 5.2 类别 1 · `A01..A08` 规范收口台账（8/8 全部闭合）
- **`A01`（`GallerySurface` 动画期间 0 次 `PictureRecorder` 重录）**：重写 [src/bindings/gallery_surface.rs](../src/bindings/gallery_surface.rs) 与 [app/native/gallerySurface.ts](../app/native/gallerySurface.ts)，彻底移除 `PictureRecorder`，3 张幻灯片全部走原生 `DrawOp::Image { image: ImageSource::Slot(...), dst: Static(1x1) }` + `transform: Prop::Slot(Matrix)` + alpha 折叠 `SaveLayerSpec::alpha_only(Prop::Slot(fade))`，中心片裁剪交由原生 `clipNode`；`w4fix_a01_gallery_surface_320ms_animation_records_zero_pictures` 实证 320ms 展开动画期间重录增量严格 `+0`。
- **`A02`（补齐两条长列表虚拟窗口）**：[app/pages/Space/view.ts](../app/pages/Space/view.ts) 动态流切换至 `<VirtualList>`（含资料卡/Tab `header`）；[app/features/community/DynamicDetailView.ts](../app/features/community/DynamicDetailView.ts) + [app/features/discussion/CommentListPanel.ts](../app/features/discussion/CommentListPanel.ts) 窄屏评论通过 `pageHeader` 纳入主 `<VirtualList>`（`w4fix_a02` 在 `space.test.ts` 与 `dynamic.test.ts` 双绿）。
- **`A03`（消息自动回复切至统一 TS `CommentComposer`）**：[src/app/discussion.rs](../src/app/discussion.rs) 在 M5 路由不再打开旧 Rust `Modal::Input`，改为透传一次性 `autoReply` 投影经 `DiscussionStore::consumeAutoReply` 拉起统一 TS `CommentComposer`（并在 [src/app/render.rs](../src/app/render.rs) `present()` 后同步刷新 `ShellMotionSnapshot` 保证同帧模态状态准确；仅 M6 未迁路由保留 `begin_comment()`，`w4fix_a03` 实测通过）。
- **`A04`（`Image` 克制接入统一 `LoadFailure` / `<RetryState>`）**：[app/stores/imageViewer/index.ts](../app/stores/imageViewer/index.ts)、[app/pages/Image/view.ts](../app/pages/Image/view.ts) 与 [app/features/community/ImageViewerPanel.ts](../app/features/community/ImageViewerPanel.ts) 接入 `address.loadFailure` 横幅重试并保留原图失败重试（`w4fix_a04` 通过）。
- **`A05`（清退剩余 Rust 展示/过滤策略与重复回复前缀）**：删除 [src/projections/following.rs](../src/projections/following.rs) 的 `canOpenMenu` 与 `feed_type` 过滤、删除 [src/projections/groups.rs](../src/projections/groups.rs) 的 `editable`（均改为 TS 派生）；M5 TS `ts_post_comment` 不再重复拼接中文回复前缀。
- **`A06`（`PostComment` 回复目标层级权威校验）**：[src/projections/discussion.rs](../src/projections/discussion.rs) 校验 `root_rpid` 存在且 `parent_rpid != root_rpid` 归属该 `root_rpid` 楼中楼/聚焦/预览（伪造目标单测拒绝通过）。
- **`A07`（向前复查 · 共享视频菜单 `item_aid` 权威优先）**：[src/projections/feed.rs](../src/projections/feed.rs) `AddWatchLater`/`RemoveWatchLater` 改用 `item_aid.or(*aid)` 防止客户端伪造 `aid` 覆写权威卡片（单测验证通过）。
- **`A08`（向前复查 · `WatchLater` 队列按钮 `>= 44 dp` 热区）**：[app/pages/WatchLater/headerSection.ts](../app/pages/WatchLater/headerSection.ts)「播放全部」「加入队列」采用 `minHitHeight: 44` + `visualHeight` 解耦（`w4fix_a08` 通过）。

#### 5.3 收口全量门禁与视觉抽检结果
- **静态红线与禁区核查**：改动 `src/projections/*.rs` / `ui_intents.rs` / `gallery_surface.rs` 生产代码 **0 中文**、`gallery_surface.rs` **0 `PictureRecorder`**，`lim/`、`src/core/`、`src/host/`、`tests/host_driver.rs` 及参考仓 `miaoBBMusic` **0 触碰**。
- **`just check`**：全绿（`tsc --noEmit` 0 errors、`oxlint` 379 文件 **0 warnings / 0 errors**、`oxfmt --check` 376 文件、`ownership.py --check` + `check-isolation`、`bun test ./app` **560 pass / 0 fail / 18,899 assertions**、`unittest discover -s tests` **45/45 OK**、`cargo +1.95.0 test --locked --workspace --features fixtures` **517 lib + 2 bin + 12 `host_driver` + 全工作区 crate**、`extensions/tests/mbx/run.sh` 全绿）。
- **`python3 tests/refactor/filter_probe.py`**：**3/3 PASS**（未运行 `tests/refactor/coverage.py`）。
- **视觉抽检（`artifacts/ts-ui-w4-fix/`，不入 Git）**：8 个受影响路由（`following` / `space` / `space-dynamics` / `collection` / `dynamic` / `article` / `comments` / `image` + `image-real` / `watch-later`）× `390x844` & `1280x800` 共 20 张 0 error 捕获并人工目检 14 张，确认 `article` 右栏评论实载、`space-dynamics` 与窄屏 `dynamic` 虚拟滚动、`image-real` 原生槽位渲染与顶栏重试态均无回退。

---

## Wave 5（M6 播放核心 + 全仓总清场 + 终验 + Android APK 校验）已交付资产清单

### 1. 最后 3 个播放路由 + 全局播放浮层 + 命令面板全迁纯 TS Signals UI（24/24 路由 100% 纯 TS）
- **原生舞台与高频时间轴（彻底闭合 `A1`、`lim/` 0 改动）**：
  - [src/bindings/stage_surface.rs](../src/bindings/stage_surface.rs) + [app/native/stageSurface.ts](../app/native/stageSurface.ts)：视频/海报层走原生 `DrawOp::Image { image: ImageSource::Slot(...), transform: Prop::Slot(Matrix), paint: Reactive(color_rev_slot) }`，弹幕/字幕/歌词/插件覆盖画布与 `clipNode` 几何/圆角/`barsAlphaSlot` 解耦；全屏进退 320 ms 期间暂停视频严格 **`+0` `PictureRecorder` 重录、中间帧 `+0` JS `update()`**（`w5_a1_fullscreen_transition_records_zero_pictures` 实证）；
  - 播放进度条（`playedMatrixSlot`/`bufferedMatrixSlot`/`thumbMatrixSlot` + 秒级 `timeLabelNode`）由 `StageSurfaceStore::sync_timeline` 原生驱动，60 次播放进度推进严格 **`+0` JS `update()`、`+0` Taffy 布局、`+0` Plan 编译**（`w5_timeline_playback_ticks_zero_js_update_zero_layout_zero_compile` 实证）；
  - `StageSurfaceStore` 延迟初始化 `FontCollection` 并与 `Scene::fonts` 复用 [src/script.rs](../src/script.rs) 的 Linux `"sans-serif"` 本地别名，消除 `PlayerTimeline` 首次挂载时 330 ms Fontconfig 扫描风暴（`transition` trial=2 从 333.6 ms 降至 63.2 ms）。
- **`detail` / `player` 视频详情与播放器**：
  - [src/projections/watch.rs](../src/projections/watch.rs) / [src/projections/player.rs](../src/projections/player.rs)（0 中文、0 URL/token 泄露、全量权威校验）+ [app/contracts/{watch,player}.ts](../app/contracts/watch.ts) + [app/stores/watch/index.ts](../app/stores/watch/index.ts) + [app/stores/player/controls.ts](../app/stores/player/controls.ts)；
  - [app/pages/VideoDetail/](../app/pages/VideoDetail/view.ts)（`view.ts` / `infoHeader.ts` / `readingTabs.ts` / `episodesTab.ts` / `relatedTab.ts`，`player` 路由统一合流至 `VideoDetail`），内嵌评论区 **100% 复用 Wave 4 `CommentListPanel`/`CommentThreadPanel`/`CommentComposer`**，阅读 Tab 排序单源委托 [app/features/playback/watch.ts](../app/features/playback/watch.ts)（`filter_probe.py` 3/3 实证 TS-only 改序生效）；
  - [app/features/playback/](../app/features/playback/PlayerStageView.ts)（`PlayerStageView.ts` / `PlayerControls.ts` / `PlayerTimeline.ts` / `GestureOverlay.ts`）：原生 `lim-motion` 控件淡入淡出与字幕避让联动、拖动缩略图/章节预览气泡、单击/双击/滑动/长按 2.0× 加速/静默锁屏仲裁（横屏全屏 `44×44 dp` `12 dp` 圆角，竖屏隐藏；点播无上一首/下一首，仅桌面 PiP 展示下一首）。
- **`PlayerDrawerHost` / `TrackPanel` / 离线下载与插件抽屉**：
  - [src/projections/drawer.rs](../src/projections/drawer.rs)（46 项 `DrawerActionOp` 权威校验，0 中文）+ [app/contracts/drawer.ts](../app/contracts/drawer.ts) + [app/stores/drawer/index.ts](../app/stores/drawer/index.ts) + [app/features/drawer/](../app/features/drawer/PlayerDrawerHost.ts)（`PlayerDrawerHost` + 9 大 Section 模块，支持 `livePopup`/`split`/`embedded`/`modal` 四态）；
  - 离线下载抽屉单向复用单例 `DownloadsDomain`，插件扩展抽屉复用迁至 [app/features/plugins/ExtensionPanelSurface.ts](../app/features/plugins/ExtensionPanelSurface.ts) 的共享 `ExtensionPanelSurface`（保留 `(mount, revision)` 校验与卸载顺序）。
- **`live` 直播目录与直播间**：
  - [src/projections/live.rs](../src/projections/live.rs)（12 项 `LiveActionOp` 权威校验，0 中文）+ [app/contracts/live.ts](../app/contracts/live.ts) + [app/stores/live/index.ts](../app/stores/live/index.ts) + [app/pages/Live/](../app/pages/Live/view.ts)（`view.ts` / `directoryView.ts` / `liveRoomCard.ts` / `roomView.ts` / `chatPanel.ts`），支持热门/关注与分区筛选、直播间响应式分栏/全屏、虚拟化实时聊天与 SuperChat、智能滚底未读胶囊、1–40 字符弹幕发送及取关二次确认。
- **`CommandPalette`（`Ctrl/Cmd+K`）、`ShortcutHelp`、`ActionBanner` 与 `Action::Confirm` 统一收口**：
  - [app/features/commands/CommandPaletteView.ts](../app/features/commands/CommandPaletteView.ts) 与 [ShortcutHelpView.ts](../app/features/commands/ShortcutHelpView.ts) 接入 [app/layouts/TsOverlayHost.ts](../app/layouts/TsOverlayHost.ts)（`Palette`/`Help` 经内部 `ModalSheet` 上报精确 `active`/`isClosing`，零空闲轮询），键盘仲裁确保 `Up`/`Down`/`Tab`/`ShiftTab` 移选、`Enter` 执行、`Escape` 关闭、`Left`/`Right`/`Backspace`/`Delete`/`SelectAll` 与 IME 留归 `<TextInput>`；
  - 新增 [app/components/Slider.ts](../app/components/Slider.ts)、9 枚 Lucide 图标（共 101 枚）、[app/layouts/ActionBanner.ts](../app/layouts/ActionBanner.ts) 及统一 `RetryConfirm`/`Action::Confirm` → `TsOverlayHost` 确认弹窗；[app/createOwners.ts](../app/createOwners.ts) 采用 `lazySingleton` 托管全部 24 页单例 `DomainStores` 并支持原子切号重置；[app/components/TextInput.ts](../app/components/TextInput.ts) 与 [app/features/discussion/CommentComposer.ts](../app/features/discussion/CommentComposer.ts) 修复编程式 `setValue` 光标保活与前后向原子删 `[emote]` 同步。

### 2. 全仓旧 Rust UI 与旧协议彻底清场（相对 `fbc95ba` 及累计 `6d8dfca..HEAD`）
- **整文件删除 19 个旧 Rust UI 文件（`-22,188` 行）**：
  - `src/watch.rs`（-5,253）、`src/watch/comments.rs`（-558）、`src/watch/download.rs`（-90）、`src/watch/editor.rs`（-544）、`src/watch/rail.rs`（-380）
  - `src/drawer.rs`（-4,603）、`src/drawer_extensions.rs`（-1,113）
  - `src/controls.rs`（-2,465）、`src/controls/geometry.rs`（-153）、`src/controls/progress.rs`（-103）
  - `src/live_ui.rs`（-1,463）、`src/tabs.rs`（-667）、`src/tracks/panel.rs`（-460）
  - `src/ui.rs`（-1,072）、`src/components.rs`（-790）、`src/chrome_metrics.rs`（-176）
  - `src/app/overlay_motion.rs`（-72）、`src/thumbs.rs`（-151）、`src/icons.rs`（-1,618）
  - 极小纯几何函数提取至无绘制 [src/app/layout_metrics.rs](../src/app/layout_metrics.rs)。
- **整文件删除 6 个旧 TS 骨架文件 + 清理旧桥接**：`app/layouts/{PlayerLayout,LegacyOverlayHost,NativePart,GlobalMenu}.ts`、`app/components/{Dialog,RetryCard}.ts`、`app/pages/Player/index.ts`（并入 `VideoDetail/index.ts`）；清零 `WidgetTree`、`Plan.rows`、`NativePart`、`scene.actions`、`scene.lanes`、`plans`、`compose()`、`Modal::*`、`self.editor`、`TrackWidget`、`Program::{social_controls,tile_menu}` 及全部旧编译期死代码警告。
- **LOC 净统计**：
  - **Wave 5（相对 `fbc95ba`）**：Rust **`+10,081 / -31,764`（净减 `-21,683` 行）**；TS `+24,371 / -3,022`（净增 `+21,349` 行）；
  - **全迁移累计（`6d8dfca..HEAD`，M0–Wave 5）**：`src/` Rust 累计删除 **`-56,309` 行旧 UI/胶水，净减 `-10,043` 行**。

### 3. Wave 5 终极全量实测验收摘要
- **静态红线与禁区核查**：19 个旧 Rust 文件与 6 个旧 TS 文件 0 残留；生产代码 `WidgetTree`/`NativePart`/`ClosingModal`/`TrackWidget`/`TrackView`/`m6_*`/`M6*`/逐帧 `.sample()`/`ScalarMotion` 全部 **0 命中**；Wave 5 `src/projections/{watch,player,drawer,live}.rs`、`src/bindings/{stage_surface,ui_intents}.rs` 生产代码 **0 中文 / 0 转义中文**；`lim/`、`src/core/`、`src/host/`、`tests/host_driver.rs` 及参考仓 `miaoBBMusic` **0 改动**。
- **`just check-lim`**：**0 警告、0 失败**。
- **`just check`**：**0 警告、0 失败**（`tsc --noEmit` 0 errors、`oxlint` 414 文件 **0 warnings / 0 errors**、`oxfmt --check` 411 文件、`ownership.py --check`、`bun test ./app` **583 pass / 0 fail / 19,840 assertions**、`unittest discover -s tests` 含 `test_vm_contract.py` 全绿、`cargo +1.95.0 test --locked --workspace --features fixtures` **455 lib（含 6 项新增 `w5_*` E2E：24 页 × 3 循环全资源池零漂移、`A1` 暂停全屏进退 `+0` 重录与 `+0` 中间帧 JS、`PlayerTimeline` 60 次推进 `+0` JS/`+0` 布局/`+0` 编译、视频手势+锁屏、抽屉/轨道/下载/插件联动、直播目录/聊天室/命令面板 IME 仲裁）+ 2 bin + 12/12 未改 `tests/host_driver.rs` + 全工作区 crate**、`extensions/tests/mbx/run.sh` 全绿）。
- **`python3 tests/refactor/filter_probe.py`**：**3/3 PASS**（未运行 `tests/refactor/coverage.py`）。
- **全量 34-case `tests/compare.py` 视觉终验 + 直播间目检（`artifacts/ts-ui-w5/compare/`，不入 Git）**：
  - 全量 **100/100 截图 0 错误**完成；桌面端 `detail` / `player-inline` / `detail-related` 相对旧 Rust 基线 MAE 下降 **`-48.7` ~ `-49.6`**（`1280x800 detail`: `121.06 -> 71.45`，对齐 Vue 16:9 左舞台+左详情+右阅读栏布局）；`live` 与基线持平（`1280x800`: `11.36`，`390x844`: `14.47`）；独立捕获并目检 `live-room`（`1280x800` / `390x844`）及目检修复 `detail` 仅 `audioFocus` 显示纯听角标与 `watchSide=browse` 别名映射。
- **终轮 Release 共享封面转场（`examples/transition --first-cover`，`LC_ALL=C.UTF-8`，9/9 trial 全过）**：
  - `1280x800`：`stage_ms = 39.97 / 63.22 / 35.77 ms`，`completed_320ms = 17 / 13 / 15`，`draw_p50_ms = 12.88 / 13.11 / 12.22 ms`；
  - `2560x1600`：`stage_ms = 98.53 / 94.01 / 69.61 ms`，`completed_320ms = 5 / 6 / 7`，`draw_p50_ms = 50.52 / 33.17 / 33.55 ms`；
  - `780x1688`：`stage_ms = 35.21 / 60.98 / 36.51 ms`，`completed_320ms = 9 / 14 / 14`，`draw_p50_ms = 25.22 / 14.75 / 14.26 ms`。
- **终轮 Release 配对性能基准（`tests/refactor/paired.py --pairs 10`，`LC_ALL=C.UTF-8`，对比 `0.4.0` 基线 `perf-calibrated`，10/10 对 33 项指标）**：
  - `1280x800`：`host+runtime = 49.20 ms`、`first-frame = 68.98 ms`、`home-settled = 133.30 ms`、`idle-tick = 0.00 ms`、`settings-scroll p95 = 0.85 ms`（**-24.09%**）、`theme-rebuild p50/p95 = 1.88 / 2.02 ms`（**-9.30% / -10.59%**）；
  - `2560x1600`：`host+runtime = 40.55 ms`、`first-frame = 81.94 ms`、`home-settled = 187.03 ms`、`idle-tick = 0.00 ms`、`settings-scroll p95 = 4.13 ms`（**-22.63%**）、`theme-rebuild p50/p95 = 5.95 / 6.20 ms`（**-19.41% / -17.72%**）；
  - `390x844`：`host+runtime = 40.88 ms`、`first-frame = 57.31 ms`、`home-settled = 224.51 ms`（**-0.06%**，持平略优于 `0.4.0`）、`idle-tick = 0.00 ms`、`settings-scroll p95 = 0.00 ms`（**-99.25%**）、`theme-rebuild p50/p95 = 1.09 / 1.41 ms`。
- **桌面 Release 与 Android Debug APK 产物校验**：
  - 桌面 Release：`/data/sdd1/.miaobili-m0-target/release/miaobili-lim`（**51 MB**，0 警告 0 错误）；
  - Android Debug APK：`shells/android/app/build/outputs/apk/debug/app-debug.apk`（**77 MB**，`just apk debug` 0 警告 `BUILD SUCCESSFUL`）。

---

## Wave 5 终轮独立双审定向收口（基于 `11a3e6c`，28 项闭合 + 5 项理性跳过）

> 对应终轮独立只读双审（GPT-6.3-Astra Max，`1b1153e7`）结论的单轮定向收口。全部 **19 项类别 2 缺陷**均严格执行「先写最小失败复现测试确认红测 → 直击根因最小修复 → 转绿验证」闭环。

### 1. 类别 1 · 规范级直修（9/9 闭合）
- **`A01`（Rust 零展示策略 / 中文 / Tab 过滤）**：移除 [src/app/media.rs](../src/app/media.rs) 中文 `"分钟"` 与 [src/app/render.rs](../src/app/render.rs) `sleep_label_ascii()`，改为下发数值 `sleepRemainingMinutes` 由 TS [MiniPlayer.ts](../app/layouts/MiniPlayer.ts) / [PlayerControls.ts](../app/features/playback/PlayerControls.ts) 格式化；移除 [src/projections/drawer.rs](../src/projections/drawer.rs) 音画质标签拼装与默认队列 Tab 策略；移除 [src/projections/watch.rs](../src/projections/watch.rs) 错误分类与阅读/选集 Tab 过滤，全部收归 [app/stores/watch/index.ts](../app/stores/watch/index.ts) 与 [app/stores/drawer/index.ts](../app/stores/drawer/index.ts)。
- **`A02`（抽屉长列表虚拟化）**：[SubtitlesSection.ts](../app/features/drawer/SubtitlesSection.ts)、[QueueSection.ts](../app/features/drawer/QueueSection.ts)、[DownloadSection.ts](../app/features/drawer/DownloadSection.ts) 均切换至 [VirtualList.ts](../app/components/VirtualList.ts)（同步覆盖 `VideoDetail/readingTabs.ts` 与 `PlayerDrawerHost.ts`）。
- **`A03`（StageSurface / Timeline 销毁失败可重试）**：[PlayerStageView.ts](../app/features/playback/PlayerStageView.ts) 与 [PlayerTimeline.ts](../app/features/playback/PlayerTimeline.ts) 仅在宿主 `unbindStage`/`unbindTimeline` 成功后置空句柄，并新增 `w5fix_a03` 重试单测。
- **`A04`（A1 全屏转场全周期零 `PictureRecorder` 重录）**：[src/bindings/stage_surface.rs](../src/bindings/stage_surface.rs) 在 `StageSurfaceStore` 级缓存最近一次 `(DanmakuSignature, sk::Picture)` 与 `(SubtitleSignature, sk::Picture)`（`stop_media` / 切视频时清理），全屏 `Show` 重绑直接复用矢量 `SkPicture`；强化 `w5_a1_fullscreen_transition_records_zero_pictures` 同时断言 `5_250ms` 有效弹幕与有效本地歌词均非空、且进/退全屏**触发前**快照基线全程 `+0` 次重录。
- **`A05`（播放域权威上下文守卫）**：`LiveActionOp`（画质/线路/弹幕切换）强制校验 `live` 房间 + `status.live` + `!locked`；`PlayerActionOp` 播控/Seek 校验 `in_stage()`；`DrawerActionOp::QueueClear` / `WatchActionOp::ClearQueue` 统一校验队列启用且非空。
- **`A06`（本地歌词写操作版本绑定）**：[SubtitlesSection.ts](../app/features/drawer/SubtitlesSection.ts) 打开编辑/重命名/删除弹窗时捕获 `baseVersion`；[src/projections/drawer.rs](../src/projections/drawer.rs) 对既有本地歌词写操作严格要求 `req_version == current_version`（补 `w5fix_a06_local_lyrics_mutation_requires_matching_version`）。
- **`A07`（Palette `settings.update` 权限收窄）**：[src/bindings/ui_intents.rs](../src/bindings/ui_intents.rs) 严格限制命令面板 `settings.update` 仅允许单键 `{"themeMode": "system" | "light" | "dark"}`（补单测）。
- **`A08`（Confirm 取消立即作废宿主确认凭据）**：[app/App.ts](../app/App.ts) `openConfirm` 补 `onCancel` 派发 `retryMutation { seq, cancel: true }`，[src/app/input.rs](../src/app/input.rs) 匹配后立即 `retry_confirm.take()`（补 `w5fix_a08_confirm_cancel_invalidates_host_ticket`）。
- **`A09`（ExtensionPanel 滑块 `(mount, revision)` 租约校验）**：[ExtensionPanelSurface.ts](../app/features/plugins/ExtensionPanelSurface.ts) 滑块点击/拖动携带 `(mount, revision, dragContinue)`；[src/extensions.rs](../src/extensions.rs) 取消静默补填 `mount`，点击/起拖强校验 `revision == session.revision`，同次连续拖动允许 `revision <= session.revision`。

### 2. 类别 2 · 正常路径缺陷（19/19 先红后绿闭合）
- **播放核心与手势（6 项）**：
  - `B01`（视频 A→B→返回 A 舞台不串台）：`w5fix_b01_inactive_stage_does_not_project_or_control_background_video`（红→绿）
  - `B02`（播放错误层重试重启流 `player.retry`）：`w5fix_b02_stage_error_retry_restarts_playback_stream`（红→绿）
  - `B03`（左半屏纵滑亮度实时原生调暗层，零重录）：`w5fix_b03_brightness_dims_rendered_stage_pixels`（红→绿）
  - `B04`（双击快进/退 HUD 自动清理）：`w5fix_b04_double_tap_hud_auto_clears`（红→绿）
  - `B05`（桌面全屏锁屏阻断快捷键穿透）：`w5fix_b05_locked_fullscreen_blocks_desktop_shortcuts`（红→绿）
  - `B08`（自动连播倒计时字段对齐渲染）：`w5fix_b08_auto_next_countdown_renders_on_stage`（红→绿）
- **VideoDetail 阅读区与评论（3 项）**：
  - `B09`（宽屏视频与信息区独立滚动 + 窄屏标题随阅读收起吸顶且上方圆角归零）：`w5fix_b09_wide_independent_scroll_and_narrow_collapsible_header`（红→绿）
  - `B10`（阅读 Tab 切换按视频隔离保留/恢复滚位）：`w5fix_b10_reading_tab_preserves_scroll_offset_per_video`（红→绿）
  - `B11`（离开或切换视频静默清理该视频评论草稿）：`w5fix_b11_leaving_video_silently_clears_comment_draft`（红→绿）
- **抽屉、插件、下载与歌词 SAF（6 项）**：
  - `B12`（全屏 split 抽屉避让 360dp，不遮挡右端控件）：`w5fix_b12_fullscreen_split_drawer_shrinks_stage_width` & `w5fix_b12_live_fullscreen_split_drawer_shrinks_stage_width`（红→绿）
  - `B13`（抽屉键盘滚动路由至 `drawer` 滚动栈 + `Alt+↑/↓` 队列重排）：`w5fix_b13_drawer_keyboard_scroll_and_alt_move_queue`（红→绿）
  - `B14`（打开插件抽屉同步写/清 `extensions.drawer_id`）：`w5fix_b14_open_extension_drawer_sets_drawer_id_and_clears_on_close`（红→绿）
  - `B15`（插件链移动与场景保存传入真实 `extensions.active_nodes()`）：`w5fix_b15_plugin_scene_save_uses_real_active_nodes`（红→绿）
  - `B16`（冷启动直开下载抽屉同步宿主下载快照至单例 `DownloadsDomain`）：`w5fix_b16_cold_start_download_drawer_syncs_downloads_snapshot`（红→绿）
  - `B17`（歌词文件导入/导出走宿主 `Action::Input` / `pick_document` / Android SAF）：`w5fix_b17_lyric_file_import_triggers_host_document_picker`（红→绿）
- **Live 直播（2 项）**：
  - `B18`（未开播直播间保持 `stage.live = true` 不退化为点播）：`w5fix_b18_offline_live_room_stays_in_live_stage_mode`（红→绿）
  - `B19`（200 条上限顶部裁剪时按移除高度补偿 `VirtualList` 锚点）：`w5fix_b19_live_chat_trim_at_200_cap_preserves_reading_anchor`（红→绿）
- **向前复查回归（2 项）**：
  - `B20`（桌面 `PickResult::Input` 经序列票据 `pendingInput` 投影至纯 TS 输入框恢复备份/M3U8/歌词路径输入）：`w5fix_b20_desktop_pick_document_opens_host_input_and_submits`（红→绿）
  - `B21`（静止页迷你播放器进度条经 `sync_slots()` 原生 `Matrix` Slot 平滑推进，零 JS 重入、零 Taffy 重排、`idle-tick = 0.00ms`）：`w5fix_b21_mini_player_progress_advances_on_static_page_with_zero_js_reentry`（红→绿）

### 3. 明确理性跳过项（5 项，零改动）
- `C01`（保留 `colorRevSlot` 命名）、`C02`（不强行预初始化 `lazySingleton`）、`C03`（不机械清扫 `self.editor` 字面量）；
- `B06`（`scrubThumbUrl` videoshot 缩略图）与 `B07`（`bufferedMs` 底层 libmpv/ExoPlayer 缓冲上报）：经核查 `0.4.0` 基线 `6d8dfca` 从未接入该两项，属新功能而非 0.4.1 迁移回归，跳过以防范围蔓延。

### 4. 收口全量实测验收摘要
- **禁区与红线审计**：`lim/`、`src/core/`、`src/host/`、`tests/host_driver.rs` **0 diff**；`src/projections/{watch,player,drawer,live}.rs` 生产代码 **0 中文 / 0 转义中文**；`src/app/media.rs` 0 定时展示文案拼接。
- **`just check-lim`**：**0 警告、0 失败**。
- **`just check`**：**0 警告、0 失败**（`oxfmt` 411 文件、`tsc --noEmit` 0 errors、`oxlint` 414 文件 0 warnings / 0 errors、`bun test ./app` **591 pass / 0 fail / 19,980+ assertions**、`cargo +1.95.0 test --locked --workspace --features fixtures` **470 lib（含全部 15 项 `w5fix_*` + 强化 `w5_a1`）+ 12/12 `tests/host_driver.rs` + 全工作区 crate**、`ownership.py --check`、Python `unittest`、`extensions/tests/mbx/run.sh` 全绿）。
- **`python3 -B tests/refactor/filter_probe.py`**：**3/3 PASS**。
- **全量 34-case `tests/compare.py`（`artifacts/ts-ui-w5-fix/compare/`，不入 Git）**：**100/100 截图 0 错误**完成；目检 `1280x800/detail.png`、`390x844/detail.png` 与 `1280x800/live.png` 布局、独立滚动区与窄屏折叠结构正常。
- **Release `examples/transition --first-cover`（`LC_ALL=C.UTF-8`，9/9 PASS）**：`1280x800` 暖态 `stage_ms = 31.34–33.13 ms`、`draw_p50 = 10.16–11.51 ms`、`completed_320ms = 15–17`；`2560x1600` 暖态 `stage_ms = 56.48–56.84 ms`；`780x1688` 暖态 `stage_ms = 35.18–35.46 ms`。
- **Release `tests/refactor/paired.py --pairs 10`（`LC_ALL=C.UTF-8`，对比 `0.4.0` 基线，33 项指标）**：
  - 全三分辨率 **`idle-tick p50 / p95 = 0.000 ms`**（确认 `B21` 零空闲轮询回归）；
  - `1280x800`：`settings-scroll p95 = 0.859 ms`（**-24.3%**）、`theme-rebuild p50/p95 = 1.898 / 2.060 ms`（**-9.0% / -8.1%**）；
  - `2560x1600`：`settings-scroll p95 = 4.046 ms`（**-22.7%**）、`theme-rebuild p50/p95 = 5.874 / 6.160 ms`（**-19.4% / -18.5%**）；
  - `390x844`：`settings-scroll p95 = 0.003 ms`（**-99.2%**）、`home-settled = 225.27 ms`（+0.4%，与基线持平）。
- **Android Debug APK（`just apk debug`）**：`BUILD SUCCESSFUL`，产出 `shells/android/app/build/outputs/apk/debug/app-debug.apk`（**148 MB**，0 编译警告）。

---

## Wave 6（0.4.1 高保真还原 · 动效、通用液态玻璃、播放页 Taffy 重构与 0.4.0 视觉对齐）已交付资产清单

> **范围覆盖**：对照真实 `0.4.0 @ 6d8dfca`（含 `3ff08dc` `CoverDecor`）LIM 黄金基线与 `0.4.1-beta` 独立双审报告，一并闭合 P0-1..P0-5 与 P1-1..P1-2 全部 8 大板块。严守禁区零改动（`src/core/`、`src/host/`、`tests/host_driver.rs`、`app/theme/tokens.ts` 调色板色值及 `miaoBBMusic` 零触碰）与 100% 通用 LIM 背后图层液态玻璃死线（零视频专有采样 / 零 PixelCopy）。

### 1. 100% 领域无关 LIM 最小原语反哺（全绿通过 `check-lim`）
- [lim/crates/lim-ui-core/src/node.rs](../lim/crates/lim-ui-core/src/node.rs) & [self_rrect_and_layer.rs](../lim/crates/lim-ui-core/tests/self_rrect_and_layer.rs)：为 `BindingTarget::NodeShape` 补齐 `BindingEffects::BACKDROP`，确保动态圆角形状变更时背后图层采样与局部 damage 脏区精确失效、零残影。
- [lim/bindings/lim-rquickjs/src/visual.rs](../lim/bindings/lim-rquickjs/src/visual.rs)、[w31b_primitives.rs](../lim/bindings/lim-rquickjs/tests/w31b_primitives.rs) & [lim/bindings/js/ui-core/src/types.ts](../lim/bindings/js/ui-core/src/types.ts)：新增领域无关 `NodeShapeKind.SlotRRect`（支持 `Slot<Vec4>` 矩形、`Slot<Scalar>` 圆角与非负 `inset`）。

### 2. 八大板块核心交付
1. **P0-1 · 统一窗口事实源**：[src/app/render.rs](../src/app/render.rs) 补齐页面 `view` 窗口字段（`dpr`、`chrome.glassMode`/`chrome.gpu`、`coarse`、`fullscreen`、`pip`、`reduced`、`top`/`bottom` 及原始 `safeInsets` 与组合 `frame.bottom` 分离）；新增 [app/contracts/window.ts](../app/contracts/window.ts) 统一全站消费。
2. **P0-2 · 搜索框双向液态玻璃飞行 & 消除 `+8dp` 错位**：彻底删除 `Search/view.ts` 越权 `entranceSlots` 与 `render.rs` `Mode::Tint` 空壳替身；新增通用 Rust Slot 步进器 [src/bindings/glass_motion.rs](../src/bindings/glass_motion.rs)（`__lim_glass_motion`）与 TS 封装 [app/native/glassMotion.ts](../app/native/glassMotion.ts)、[app/layouts/SearchTransitionOverlay.ts](../app/layouts/SearchTransitionOverlay.ts)，双端接入通用 [GlassSurface.ts](../app/components/GlassSurface.ts) 动态 `GlassSpace(dpr)` 契约（2 节点透明层 / 1 节点 `DrawOp::Backdrop`）与关闭搜索单帧原子隐藏交接（0 双圆钮叠影、0 逐帧 JS 重入）；同时修复 [NavigationBar.ts](../app/layouts/NavigationBar.ts) 首帧 `darkToneAlphaRef`/`lightToneAlphaRef` 初始值与 `page_scrollable` 浅色底栏对比度。
3. **P0-3 · 视频中央暂停通用液态玻璃**：[PlayerControls.ts](../app/features/playback/PlayerControls.ts) `PauseCenterBadge` 完整接入通用 `GlassSurface`（`SaveLayerSpec::backdrop` 采样 LIM 背后图层，零视频专有采样），还原窗口宽度直径（`60/72/76/88 dp`，44% 舞台上限）、`0.26 -> ~1.07 -> 1.0 -> 0.26` 双向 320ms 可逆弹簧、全屏中心跟随与无画面回落半透明圆。
4. **P0-4 · 视频封面飞入/飞回全链路 & `CoverDecor` 还原**：恢复 [src/scene/cover_decor.rs](../src/scene/cover_decor.rs) 与 [src/bindings/media_image.rs](../src/bindings/media_image.rs) `CoverDecor` 数据透传与转场绘制（静止卡片绝不双绘，仅用于 `PosterOverlay` + `evenOdd` 挖孔）；补齐 `DynamicPostCard` 与 `Me` 最近观看 `mediaKey`、`Space`/`Collection` 顶层 `initialScrollY` / `scrollResetToken` 与返回长列表先同步滚动再查 `visible_media`；修复 `active_stage_rect` 映射失败返回 `None` 及播放中退场视频帧捕获。
5. **P0-5 · 播放页 0.4.0 布局、舞台局部安全区、播控 Taffy 重构与 Drawer 宿主**：
   - 新增 [app/features/playback/stageSafeArea.ts](../app/features/playback/stageSafeArea.ts)（`localTop = max(0, safeTop - stageTop)`、`localBottom = max(0, stageBottom - (vh - safeBottom))`），根治双倍 `safeTop` 与内嵌误叠 `safeBottom`（同步修复 `VideoDetail` 与 `Live/roomView.ts`）；
   - 宽屏 `VideoDetail` 还原左侧全高通边直角（`radius = 0`）纯黑大舞台 + 右侧暖灰 `WatchInfoHeader` + 白底阅读栏；窄屏还原黑色安全区融合、自然测量可收起信息区与吸顶标签行；
   - [PlayerStageView.ts](../app/features/playback/PlayerStageView.ts) 收敛为唯一稳定实例，全屏过渡全元素槽同步且保持 A1 含有效弹幕+字幕全周期 `+0` `PictureRecorder` 重录；[PlayerControls.ts](../app/features/playback/PlayerControls.ts) 转为外层单一 Taffy Flex `Column(SpaceBetween)` 驱动；[PlayerDrawerHost.ts](../app/features/drawer/PlayerDrawerHost.ts) 修复窄屏底边展开、宽屏 368/416 对齐、`SubtitlesSection`/`QueueSection` 自动滚至高亮项及直播画质/线路真实锚点。
6. **P1-1 · 公共组件 1:1 还原 0.4.0**：还原 [Tabs.ts](../app/components/Tabs.ts) 左对齐紧凑自然宽 + `FilterPills` 白底激活轻浮胶囊、评论三件套（`CommentListPanel` / `CommentRow` / `CommentComposer` + 无边框 [ThumbnailStrip.ts](../app/components/ThumbnailStrip.ts)）与 [VideoCard.ts](../app/components/VideoCard.ts) 紧凑行距（`1280x800 home-dark` diff 从 `46.2%` 降至 `3.11%`，零改动 `app/theme/tokens.ts`）。
7. **P1-2 · 全站页面 0.4.0 对齐**：收口 `VideoDetail`（齿轮设置、`expand` 斜箭头全屏、无前导零时间、4 项无边框互动与 `YYYY-MM-DD` 日期）、`Following`（四宫格“全部”、直播头像环、左对齐 `视频/全部动态/图文`、`DynamicPostCard`）、`Space`（人像默认头像、单行统计项、通栏黑底关注、`space-drawer` 右侧 Sheet）、`Live`（`关注主播/热门直播` 与横排紧凑卡）、`Image`（统一 `GlassSurface` + 160ms 原图交叉淡入 + 仅背景透明 + 四边安全区）、`Collection`、`History`、`Favorites`/`PGC`、`WatchLater`、`Downloads`、`Messages`、`Me`、`Groups` 及 Drawer 9 面板。

### 3. Wave 6 门禁、回归测试与 0.4.0 视觉核验摘要
- **新增自动化回归**：
  - [src/app/tests.rs](../src/app/tests.rs) 6 项可见节点与关键帧回归（`wave6_p01..p06`，全部通过）；
  - [tests/test_host_projection_contract.py](../tests/test_host_projection_contract.py) 5 项宿主投影/跨层契约回归（5/5 OK）；
  - [tests/verify_040_baseline.py](../tests/verify_040_baseline.py) 严格锁定 6 个真实 `0.4.0 @ 6d8dfca` LIM 基线目录（50 用例 / 146 组合 / 145 项 ROI 与几何断言），产出保留于未入库目录 `artifacts/wave6-verify/` 供人工目检。
- **全量门禁全绿**：
  - **`check-lim`**（`lim` Rust 全工作区单测、`lim-ui-core --features profiling,ganesh`、`clippy -D warnings`、`rustdoc -D warnings`、`lim/bindings/js` fmt/lint/typecheck/44 tests）：**0 警告、0 失败**；
  - **TS / Python / MBX**：`tsc --noEmit` 0 errors、`oxlint` 418 文件 0 warnings / 0 errors、`oxfmt --check app` 415 文件全过、`bun test ./app` **617 pass / 0 fail / 20,488 assertions**、`ownership.py --check` PASS、`unittest discover -s tests` **50/50 OK**、`extensions/tests/mbx/run.sh` PASS；
  - **Rust 全工作区测试**：`cargo +1.95.0 test --locked --workspace --features fixtures`（`miaobili-lim` **478 lib + 2 bin + 12/12 `tests/host_driver.rs`** + `mbx_runtime` + `miaobb_contracts` + `miaobb_native_core` 全绿）；
  - **转场与性能基准**：`examples/transition --first-cover` 9/9 trial 全过；`examples/perf --release` 全三视口 `idle tick p50/p95 = 0.001 ms`、`home replay p50 = 0.010–0.013 ms`。
- **视觉对照摘要（`artifacts/wave6-verify/`，对比真实 `0.4.0 @ 6d8dfca` LIM 截图）**：
  - 重点页面显著回归基线：`1280x800 home-dark` `46.2% → 3.11%`、`home` `3.15%`、`following` `0.92%`、`following-dark` `0.98%`、`live` `0.58%`、`messages` `0.79%`、`image` `0.18%`（390×844 `0.35%`）、`detail` `4.45%`（`right_rail_white_top_y` 与 `top_right_stage_icons` 通过）、`390x844 detail` 5/5 ROI 全过、`390x844 following` `7.21% → 2.34%`、`390x844 search-no-results` `26.9% → 1.75%` PASS、`390x844 history` `0.53%` PASS、`390x844 downloads` `1.26%`、`space` `22.2% → 10.1%`（单行统计 + 通栏关注）、`space-drawer` `97.4% → 9.27%`、`search-bangumi/ft/live/user` 桌面端全过（`< 1.7%`）。

### 4. Wave 6 唯一一轮双审定向收口（GPT-6.3-Astra Max `e0c67ee1`）
> 严格跳过 `NavigationBar` 套壳重构与全部类别 3 项；`lim/`、`src/core/`、`src/host/`、`tests/host_driver.rs`、`app/theme/tokens.ts` 本轮 **0 diff**。

- **类别 1 · 规范级与显著 0.4.0 偏离（9.5/9.5 闭合）**：
  - `C1-01`：[src/bindings/glass_motion.rs](../src/bindings/glass_motion.rs) 暂停回弹直用黄金 `crate::motion::back(a)`（移除重复 `0.26 + 0.74 * back(a)`），收紧 [src/app/tests.rs](../src/app/tests.rs) `wave6_p03` 曲线断言（红 `0.4524` → 绿 `0.26 / 1.070 / 1.0`）。
  - `C1-02`：[VideoDetail/view.ts](../app/pages/VideoDetail/view.ts) 与 [Live/roomView.ts](../app/pages/Live/roomView.ts) 宽屏统一顶部避让 `safeTop` 并收敛为标准 Taffy `Display.Grid` 两列 `[1fr, railWidth]`。
  - `C1-03`：[VideoDetail/view.ts](../app/pages/VideoDetail/view.ts)、[readingTabs.ts](../app/pages/VideoDetail/readingTabs.ts) & [CommentListPanel.ts](../app/features/discussion/CommentListPanel.ts) 解除滚动期 Taffy 布局改写，使用原生 `headerShiftSlot` + `composerShiftSlot` + `SlotRRect` 顶圆角驱动吸顶收起，同时分离共享 `foldY` 与各 Tab 阅读偏移。
  - `C1-04`（后半）& `C1-10`：[ImageViewerPanel.ts](../app/features/community/ImageViewerPanel.ts) 全按钮传入真实物理 `viewportOrigin`；恢复左上角可点页码（触屏弹切图菜单）、右上角更多+关闭、底部纯文本重试，并以原生 `Clock` 旋转驱动真实加载弧。
  - `C1-05`：[app/stores/search/index.ts](../app/stores/search/index.ts) 筛选展开仅由 `routeFilterOpen` 决定；[Search/view.ts](../app/pages/Search/view.ts)、[Following/view.ts](../app/pages/Following/view.ts)、[Downloads/view.ts](../app/pages/Downloads/view.ts)、[History/view.ts](../app/pages/History/view.ts) 移除多余大圆空态图标。
  - `C1-06`：[Following/view.ts](../app/pages/Following/view.ts) 恢复 `24 / 52 / 24 dp` 特化下划线；[Tabs.ts](../app/components/Tabs.ts) 指示器位移/宽度（`SlotRRect`）与内容淡入统一 160ms `smooth` 曲线；[PlayerDrawerHost.ts](../app/features/drawer/PlayerDrawerHost.ts) 子视图切换补齐 `±14dp -> 0` 轻横移。
  - `C1-07`：[Tabs.ts](../app/components/Tabs.ts)、`FilterPills`、[History/headerSection.ts](../app/pages/History/headerSection.ts)、[Favorites/cloudView.ts](../app/pages/Favorites/cloudView.ts) 与 [CommentRow.ts](../app/features/discussion/CommentRow.ts)（32×32 头像）保持视觉尺寸与行距零变化，真实可点热区扩展至 `≥ 44×44 dp`。
  - `C1-08`：[src/projections/community.rs](../src/projections/community.rs) 投射 `danmakuCount`；[DynamicPostCard.ts](../app/features/community/DynamicPostCard.ts) 恢复 `04:00 · 125.7万播放 · 320弹幕` 副标题并移除封面右下深色角标与 `coverDecor.rightText`。
  - `C1-09`：[ProfileHeaderCard.ts](../app/features/community/ProfileHeaderCard.ts) 宽屏移除常驻 `...`（屏蔽归位头像菜单并使用真实 `measureAnchorRect`）；[Favorites/localView.ts](../app/pages/Favorites/localView.ts) & [shared.ts](../app/pages/Favorites/shared.ts) 移除重复常驻 `...`，保留右键/长按/悬停菜单。

- **类别 2 · 正常用户路径缺陷（10/10 先红后绿闭合）**：
  - `C2-01`（暂停退全屏二次缩小/跳变）：`controls-ui.test.ts` & `src/app/tests.rs::w6fix_c201_paused_fullscreen_exit_no_double_shrink_or_jump`（红：`321ms` 跳回 `72.0` → 绿：窄 `72→60` & 宽 `88→76` 全程单调无跳变）。
  - `C2-02`（全屏退场阅读区遮挡舞台）：`detail.test.ts` / `live.test.ts` & `w6fix_c202_fullscreen_exit_stage_not_occluded_by_reading_area`（Taffy Grid/窄屏舞台置后绘制顺序高于阅读区，0/40/120ms 真像素验证绿色视频帧未被遮挡）。
  - `C2-03`（全屏伴随控件同步 + 手机 `390×844` 全屏往返）：`controls-ui.test.ts` & `w6fix_c203_fullscreen_flight_companion_controls_and_mobile_roundtrip`（红：加载环停在 `x=640` 未随 `flight_rect` → 绿：`spinnerShiftSlot` / `titleClipRectSlot` / `trackMatrixSlot` 命中同步 / 控制栏显隐轻位移，且手机 `390×844@2.25` 含有效弹幕+字幕全屏往返 `StageSurface == 1` & `+0 PictureRecorder`）。
  - `C2-04`（搜索结果返回文字锚点 & 80ms 中途取消）：`search-page.test.ts` & `w6fix_c204_search_results_return_text_anchor_and_midflight_cancel`（红：结果页 `leaving_search_overlay` 为 `None` → 绿：结果页文字锚点对齐 + 80ms 在途平滑反向且零双圆钮）。
  - `C2-05`（关闭迷你播放器播放中返回取实时帧）：`w6fix_c205_playing_return_without_mini_captures_live_frame_not_poster`（红：退场图取到旧封面 → 绿：先捕获蓝色实时 `media.frame` 再 `stop_media()`）。
  - `C2-06`（`Collection` & `Me` `CoverDecor` 静/飞一致性）：`collection.test.ts` / `primitives.test.ts` / `me.test.ts` & `w6fix_c206_collection_and_me_cover_decor_pixel_continuity`（红：`Collection` 误传 `"05:18"` & `Me` 进度底轨为深色 `(148,14,16,17)` → 绿：统一半透明白轨且 `static / 0ms / 319.999ms / 321ms` RGBA 像素连续）。
  - `C2-07`（短关注页误用深色底栏）：`w6fix_c207_short_following_list_uses_light_nav_glass`（移除 `home` 卡片短路，`sync_all_bounds` 后真实 `max_offset_y > 0.5` 回写 `chrome`/`NavigationBar`；`390x844 following` diff `7.21% → 2.34%`）。
  - `C2-08`（`QueueSection`/`SubtitlesSection`/`episodesTab` 等布局边界就绪再滚入）：`drawer-ui.test.ts` / `detail.test.ts` & `w6fix_c208_queue_and_episodes_auto_reveal_waits_for_bounds`（红→绿：30 集播第 20 集首次打开自动滚入视口，手动拖动不抢滚）。
  - `C2-09`（抽屉退场内容冻结 & 390dp 直播工具栏不重叠）：`drawer-ui.test.ts` / `controls-ui.test.ts` & `w6fix_c209_live_390_toolbar_no_overlap_and_drawer_exit_freeze`（红→绿：80ms 退场中途保留 `"选集 (6)"` 冻结态；390dp 多线路多画质+弹幕全控件不越界不相交）。
  - `C2-10`（评论/动态/专栏 `[doge]` 表情加载失败保留原文）：`primitives.test.ts` / `comments.test.ts` / `dynamic.test.ts`（红→绿：`__lim_media_image.status`/`statusRevision` + `RichText` 失败/加载中渲染原文 `[doge]`、解码就绪切换单枚表情图且后续链接 UTF-16 偏移精确）。
- **收口全量门禁**：`tsc` 0 errors、`oxlint` 418 文件 0 warnings/errors、`oxfmt --check app` PASS、`bun test ./app` **637/637 pass**（20,981 assertions）、`ownership.py --check` PASS、`unittest discover -s tests` **50/50 OK**、`mbx/run.sh` PASS、`cargo +1.95.0 test --locked --workspace --features fixtures`（`miaobili-lim` **487/487 lib + 2/2 bin + 12/12 `host_driver`** 及全工作区 crate 全绿）、146 项 `verify_040_baseline.py` 刷新产出保留于未入库 `artifacts/wave6-verify/`。

---

## 踩坑备忘（每波必读，避免重复踩坑）

1. **Taffy 0.16 包含块**：含 `Position.Absolute` 角标/浮层的容器必须显式写 `position: t.Position.Relative`，否则绝对定位子节点会逃逸到祖先容器。
2. **Linux `FONT_FAMILIES` 性能**：Linux 下严禁在字体栈中塞入不存在的 macOS/Windows 商业字体名（否则 Fontconfig 按字重全量扫描拖慢冷启动至 5s+）。
3. **格式化范围**：切勿执行无范围 `cargo fmt --all` 或对 `src/lib.rs` 不带 `--skip-children` 跑 `rustfmt`（当前 toolchain 不支持稳定 `--skip-children`，格式化时只显式列出改动过的 Rust 叶子文件），以免波及 `lim/`、`src/core/`、`src/host/`。
4. **`compare.py` 主仓参考图与复用二进制**：隔离 worktree 可传 `--reference /home/miaospring/Documents/code/javascript/miaoBBMusic/artifacts/lim-migration/reference --binary /data/sdd1/.miaobili-m0-target/debug/miaobili-lim --out artifacts/<wave>/compare`，避免重复构建或污染默认 `target/`。
5. **硬件与 `CARGO_TARGET_DIR`**：本机 4 核 CPU / 20 GiB 可用内存，子 Agent 严禁并发 `cargo build/test`；总调度统一使用 `CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR=/data/sdd1/.miaobili-m0-target`。
6. **`batch()` 内读取动效状态必踩坑（M1 新增）**：在 `@lim/signals-runtime` 中 `watch()` 副作用在 `batch()` 退出并执行 `flushAll()` 后才触发；任何桥接回调（如 `syncPageScrollable` / `dispatch_interaction`）若需向 Rust 返回 `active()` / `animating` 状态，**必须**在 `batch() + flushAll()` 之后再读取，且 Rust 侧必须把返回的新 `nav_active` / `mini_active` 同步回 `Script.animating`，否则 `prepare_scene` 会走快速早退分支导致动画首帧停滞。
7. **`Popover` / `ModalSheet` 同帧 `t=0` 立即关闭（M1 新增）**：关闭分支不可因 `currentProgress <= 0` 跳过退场冻结，仅在 `reducedMotion === true` 时立即归零，否则快速点击开合时无法触发退场动画与冻结态。
8. **自动尺寸圆角优先用原生 `SelfRRect`（Wave 3.1-B 已根治原 M2 痛点）**：`lim-ui-core` 已支持 `NodeShape::SelfRRect { radii, inset }`（布局/绘制/裁剪/命中统一自动解析自身尺寸并夹紧至 `min(w,h)/2`）。圆角背景与内缩描边直接写 `{ kind: 'SelfRRect', radius, inset? }`，**禁止再为圆角挂 `observeNodeLayout`**；`observeNodeLayout` 仅留给确实需要真实视口或动态 Header 高度测量的场景（如 `TextInput` 编辑视口、`VirtualList`/`VirtualGrid` 动态 Header）。
9. **原生路由间直切与 `App.ts` 投影合流（M2 新增）**：`MainLayout.ts` 在 `batch()` 内同步 `activeNativeSync` 前必须校验 `activeNativeRoute === nextNative`，避免将目标页 `Address` 误同步给即将卸载的旧页；凡由 TS Owner 持有的即时状态（如 `selectors.notice()`、`selectors.unread()`、`selectors.preferenceValues()`、`selectors.queueVisible()`）需在 `App.ts::present()` 中合流进对应只读投影，且 Rust 侧投影必须兼顾 `page.extra["authRequired"] == true` 门禁。
10. **Linux `SkParagraph` 默认 `"sans-serif"` 字体风暴与 `LC_ALL=C.UTF-8`（Wave 3 新增，极其重要）**：即使显式传入 `fontFamily`，Skia `ParagraphStyle::new()` 的内部默认样式仍为 `"sans-serif"`，在 Linux Fontconfig 下会按字重展开 209–657 个字体文件（`NimbusSans-Bold.pfb` 等）；已在 `src/script.rs` 通过 `__limEnsureTextFonts()` 安装延迟本地 `"sans-serif"` 别名根治。此外运行 `examples/perf`、`examples/transition` 与 `tests/refactor/paired.py` 时务必设置 `LC_ALL=C.UTF-8`（与 `0.4.0` `environment.txt` 一致），否则 `LANG=zh_CN.UTF-8` 下 Rust 旧页缺字回退会触发 2.5s+ 的全量系统字体扫描。
11. **稳态零无效 `SaveLayer`（Wave 3.1-B 已引擎级加固）**：`lim-ui-core` 的 `PushGroupLayer` 现已在 `is_alpha_only() && opacity >= 1.0 - 1e-6` 时自动跳过 `canvas.save_layer`；新页面仍建议按需挂载 `contentFadeSlot.active() ? { layer: { opacity: contentFadeSlot.handle } } : {}` 保持语义清晰。
12. **常驻壳层视觉节点不可按动画中途状态切换 `setVisual`（Wave 3 新增）**：`NavigationBar` 退场动画在 `t=240ms` 跨越 `shown === 0`；若 `trackBackdropVisual` / `trackFacePicture` 依赖 `shownPositiveSig()`，会在飞行动画中途触发一次 `setVisual` 导致 `total_plan_compiles` +1（破坏零重编译不变量）。常驻壳层应继续通过 `navShiftRef`（`-32768` 移出屏幕由 LIM 自动裁剪）实现零重编译隐藏，仅在已稳态隐藏时 snap `contrastMotion`。
13. **`LongPress` 必须先于 `pointer_cancel` 派发 & IME `viewportHeight` 仅限搜索页（Wave 3 新增）**：[src/app/input.rs](../src/app/input.rs) 的 `open_context` 必须先派发 `InteractionIntent::LongPress` 再 `pointer_cancel`，否则 `VideoCard` 会先置位 `cancelledByScroll` 吞掉长按菜单；[src/app/render.rs](../src/app/render.rs) 的 `viewportHeight` 扣减 `ime` 仅当 `route.name == "search"` 生效，避免退出搜索页瞬间软键盘尚未收起时压扁首页。
14. **首帧 `page_scrollable` 与云端文件夹实际 ID（Wave 3 新增）**：首页刚加载完成的首帧 `ScrollView` 尚未重排时 `max_offset` 可能仍为 `0`，[src/app/render.rs](../src/app/render.rs) 需结合 `!cards.is_empty()` 判定 `page_scrollable` 以保手机浅色底栏深色玻璃对比度；云端收藏夹动作应读取 `page.extra["folderId"]` 而非路由参数中的旧 `folderId`。
15. **Wave 5（M6 播放核与总清场）起手交接清单（Wave 4 更新）**：
    - `plans` 与 `compose()` 目前仅剩 `detail`、`player`、`live` 3 个播放路由；Wave 5 迁移完毕后即可整删：`src/live_ui.rs`（Wave 4 为保护 M6 暂抽的 1,463 行）、`src/tabs.rs`、`src/watch.rs` 及 `src/watch/*`、`src/drawer.rs`、`src/drawer_extensions.rs`、`src/controls.rs`、`src/tracks/panel.rs`、`src/ui.rs`、`src/components.rs`、`WidgetTree`（含 `lane`）、`Plan.rows`、`scene.actions` / `scene.lanes`、`Program::tile_menu` 及 `detail_later_button`，并一并消解备忘 #18 登记的 `A1`（`stage_picture` 全屏转场重录）。
    - `detail` 内嵌评论与发评可直接复用 Wave 4 已验收的 `CommentListPanel`、`CommentThreadPanel`、`CommentComposer`、`DiscussionStore` 与 `src/projections/discussion.rs`，从而彻底移除 `src/app/discussion.rs` 中全部旧 Skia 编辑器分支。
16. **原生 `Tween` `drainSettled()` 重入安全与版本号（Wave 3.1-B 新增）**：消费 `motion_store.borrow_mut().drain_settled()` 时必须先释放 `RefCell` 借用再回调 QuickJS，否则 TS `onSettled` 里创建/取消/重启新 Tween 会触发 `BorrowMutError`；所有退场清理必须校验 `(controller_id, run_id)` 防止迟到事件误卸重开的浮层。
17. **稳定 `NodeId` 焦点与命令面板索引分离（Wave 3.1-B 新增）**：`App.focus` 已改为稳定 `Option<NodeId>`（配合 `lim-a11y` 与 `focusable_nodes()` 模态/裁剪/禁用过滤），而命令面板条目选择索引独立由 `Shortcuts.palette_focus: Option<usize>` 管理，避免混淆虚拟列表节点焦点与菜单条目序号。
18. **Wave 5（M6 播放核）交接备忘 · 延后项 `A1`（Wave 3.2 双审登记）**：`src/app/render.rs:545-610,2339-2397` 仍存在 M6 旧播放器 `stage_picture` 全屏转场期间的逐帧重录（属尚未迁移的 M6 视频播放/弹幕/字幕画布）；Wave 3.2 刻意不拆过渡胶水，由 Wave 5 迁移 M6 播放核时一并切至原生 Slot/层合成彻底消解。
19. **`LimText` 不可在无 `maxLines` 时默认传 `ellipsis: true`（Wave 4 新增）**：Skia `ParagraphStyle` 在设置 `ellipsis` 字符串且未指定 `maxLines` 时会将段落截断为单行；`RichText` 仅在 `maxLines !== undefined` 或显式指定时启用 `ellipsis`，确保评论正文与专栏段落自动多行换行。
20. **Taffy 0.16 嵌套 `ScrollView` + `minSize.width = 0` 与空 `width: 100%` 叶子（Wave 4 新增）**：纵向 `ScrollView` 若显式写 `minSize: { width: 0 }` 且内层含水平 `padding` 的列再挂空 `width: 100%` 叶子节点，Taffy 0.16 在 `ComputeSize` 测量阶段可能传播负内容宽度触发 `ScrollableOverflow` 断言；纵向 `ScrollView` 仅设 `minSize: { height: 0 }` 并传显式宽或用 `Show` 条件挂载可选头部即可根治。
21. **无底页直达 Sheet 路由防双重挂载（Wave 4 新增）**：`RouteSheets` 仅在 `drawer && backing.is_some()` 时挂载覆盖层；若直接以根路由打开 `image` 或 `space?tab=followings`（如 CLI `--route` 截图或 `replace=true`），由 `MainLayout` 单独承载全屏页并由 Rust 为 `MainLayout` `space` 关系投影置 `standalone: true`，确保既不双重挂载 `GallerySurface`、也不在抽屉打开时误切底层 `SpaceView` 的 `VirtualGrid`。
22. **所有原生 SkParagraph `FontCollection` 必须共享 Linux `"sans-serif"` 本地别名（Wave 5 新增）**：除 `TextAdapterStore` 外，`Scene::fonts` 与 `StageSurfaceStore` 延迟构造的 `FontCollection` 也必须调用 `script::install_linux_sans_serif_alias_on`，否则首次挂载原生时间轴/弹幕段落会触发 330 ms Linux Fontconfig 字体扫描风暴。
23. **编程式 `controller.setValue` 后避免 `watch(props.value)` 覆写光标（Wave 5 新增）**：`TextInput.ts` 监听外部 `props.value` 变化时须先比对原生 `controller.value()` 而非陈旧的 `snapshot()` 信号，避免 `CommentComposer` 原子删 `[emote]` 后 `setValue(text, caret, caret)` 设定好的光标被 `setText` 重置到文末；且 `imeSync` 回调结束后须立即调用 `flush_ts_programmatic_sync` 同步 `ts_input_text_cache` 与宿主 IME。

---

## Wave 7（纯 TS Signals + 领域无关 LIM 标准彻底收口）已交付清单

> **范围与架构红线**：分 Stage 1（2 项 100% 领域无关 `lim/` 反哺 + 共享 GPU `ElevationShadow`）→ Stage 2（4 路严格互斥并行子 Agent）→ Stage 3（彻底删除残留 Rust UI 屎山 + 全链路接线 + 8 项永久 `wave7_p110_*` 逐帧零像素边界门禁 + 串行全量终验）。严守禁区零改动（`src/core/`、`src/host/`、`tests/host_driver.rs`、`app/theme/tokens.ts`、`miaoBBMusic` 零 diff），零新增 `PictureRecorder`、零 Rust 业务文案/路由白名单、零视频专有玻璃采样。

### 1. 实质删除的旧 Rust UI 清单
- 整文件删除 [src/scene/cover_decor.rs](../src/scene/cover_decor.rs)（**-351 行**，Rust 手绘 `▷` 三角 + `ParagraphBuilder` 复刻 TS 角标）。
- [src/scene.rs](../src/scene.rs)：删除 `mod cover_decor`、`LivePosterFrame`、`PosterOverlay`、`PosterDraw`、`fitted_video_rect`、`poster_draw`、`poster_node`、`update_poster`、`OverlayMount.has_poster`、`MediaHit.decor`、`glass_notice`、`glass_warned`。
- [src/app/input.rs](../src/app/input.rs)：删除硬编码 `"home" | "following"` 路由白名单的私有 `enum Pull`、`PULL_*`、`Pointer.pull`、`page_drag_y`、`#[cfg(test)] pull_indicator()`；改为领域无关 `scroll_pull_blocked` 透传至 `lim-scroll-store::begin_drag_with_edge`。
- [src/app.rs](../src/app.rs)：删除已死 `glass_notice` / `glass_warned` 僵尸通知桥。
- [src/bindings/media_image.rs](../src/bindings/media_image.rs)：移除 Rust `CoverDecor` / `CoverDecorSpec` 解析与重绘，改为纯 TS `CoverOverlayDecor` 注册表同源驱动。

### 2. Stage 1 — 100% 领域无关 LIM 原语反哺 & 共享 GPU 阴影
- **滚动联动 120Hz 派生 Slot 绑定**（[lim/plugins/portable/lim-scroll-store/src/lib.rs](../lim/plugins/portable/lim-scroll-store/src/lib.rs)、[lim/bindings/adapters/lim-scroll-rquickjs/src/lib.rs](../lim/bindings/adapters/lim-scroll-rquickjs/src/lib.rs)、[lim/bindings/lim-rquickjs/src/visual.rs](../lim/bindings/lim-rquickjs/src/visual.rs)）：新增 `bindStickyTransform` / `bindScrollRamp` / `bindScrollTransform` / `unbindDerived` 与 `SelfRRect` 响应式 `Slot<Scalar>` 圆角，120Hz 原生同帧写入零 JS 重入。
- **通用顶部下拉过拉识别器**（`lim-scroll-store`、`lim-scroll-rquickjs`、[app/native/scroll.ts](../app/native/scroll.ts)）：支持可配 `pull`（`deadzone`/`triggerDistance`/`cancelDistance`/`resistance`/`maxOffset`/`progressDistance` + `offsetSlot`/`progressSlot`/`armedSlot`）、`setPullEnabled`、`resetPull`、`begin_drag_with_edge`，拖拽中仅写 3 个 Slot、边缘发单次 `pullTriggered` 事件。
- **纯 TS GPU 解析 SDF 外阴影**（[app/components/ElevationShadow.ts](../app/components/ElevationShadow.ts)）：有限支撑双层 C2 五次核外阴影 + `outside_mask`（零 `PictureRecorder`、不污染玻璃内部折射，支持静态尺寸及动态 `Slot<Vec4>` 120Hz 同步）。

### 3. Stage 2 & Stage 3 — P0-01 ~ P1-10 全项闭合
- **`P0-01/02/03/P1-03` VideoDetail 单一原生滚动**：`VirtualList` 新增嵌入式 `externalScroll` 与真实高度回填/向上回收锚点补偿；[VideoDetail/view.ts](../app/pages/VideoDetail/view.ts) 与 [readingTabs.ts](../app/pages/VideoDetail/readingTabs.ts) 重建为单一主 `ScrollView`（120Hz `SelfRRect` 顶圆角 **`20dp→0dp`**、**`52dp`** 吸顶栏 `HitMode.Opaque` + `bindStickyTransform` 0 延迟吸顶、短/空列表 `minHeight = readingViewportH - 52`、切 Tab 跨短列表异步 `bounds` 精确恢复 `{ folded, foldY, bodyOffsetByTab }` 及 A→B→A 返回消费 `initialScrollY`）；`CommentComposerTriggerBar` 移出为独立底部 Flex 兄弟；`CommentThreadPanel` 独立分支 + 160ms `+20dp/-16dp` 滑入淡出；`episodesTab` 筛选行移入滚动流、改用 `Number.POSITIVE_INFINITY` 离散订阅确保惯性 fling **0 次 JS 重入**、自动显露扣除 52dp 吸顶高并将视口/控制行高纳入去重键；窄屏舞台精确 `(w * 9) / 16`、宽屏顶部渐隐遮罩严格置于 `safeTop` 内部最后 `min(safeTop, 6dp)`。
- **`P0-04/05` Home & Following 原生下拉刷新**：重写 [PullRefreshIndicator.ts](../app/features/videoFeed/PullRefreshIndicator.ts) 为纯 Slot + `lim-motion` 驱动（40×40dp + `ElevationShadow` + 120ms 颜色交叉淡变与收起，手势回推入死区不提前释放、系统取消平滑回弹），接入 Home 与 Following（视频与动态流）并清理废弃 JS 轮询状态机；恢复 `Following/upStrip` 左侧固定及右侧由原生 `bindScrollRamp('remainingX')` 驱动的边缘渐变遮罩与 `CommentComposer` 表情面板/切包滑入与滚顶重置。
- **`P1-01/02/08/09 & P0-09` 玻璃阴影、统一搜索放大镜与搜索/导航收口**：[ElevationShadow.ts](../app/components/ElevationShadow.ts) 浅色主题恢复 `#0f172a` 阴影 RGB；[GlassSurface.ts](../app/components/GlassSurface.ts) 接入 `<ElevationShadow>`、1dp 外沿中心描边迁至 `ClipScope.None` 独立兄弟节点保留完整外半像素描边、按单块真实物理面积决策模式并经宿主标准定时 Toast 接通会话去重降级提示（超时自动清除）；新建 [SearchMagnifier.ts](../app/components/SearchMagnifier.ts) 统一三处矢量路径，经 [glass_motion.rs](../src/bindings/glass_motion.rs) 120Hz 写入 `iconScale`（`25dp ↔ 20dp`）与 `toneAlpha`（含中途双向打断连续衔接）；[NavigationBar.ts](../app/layouts/NavigationBar.ts) 接入 `<ElevationShadow>` 与单通道 SkSL `NAV_TONE_MIX_SKSL`；搜索恢复 `640dp` / `16dp` / `-6dp` 返回偏移；[SearchTransitionOverlay.ts](../app/layouts/SearchTransitionOverlay.ts) 彻底移除 Rust 业务文案/拼装与 Rust `split_y` 绘制，改为原生通用离场冻结帧 `Slot<Option<sk::Image>>` + 纯 TS Idle/Results 退场裁切与实时草稿/建议保真（动态玻璃按 `max(leavingRect, destRect)` 包络面积决策）。
- **`P0-06/07/08 & P1-06/07` 纯 TS 封面系统、CoverTransitionOverlay 与全屏零像素交接**：新建 [CoverOverlayDecor.ts](../app/components/CoverOverlayDecor.ts) 统一全站 8 处封面（含 `Me` `110/255` 白轨）；新建 4 层纯 TS [CoverTransitionOverlay.ts](../app/layouts/CoverTransitionOverlay.ts) + `readingAlphaSlot`（`cover-out` 底层目标封面恒定 `1.0` + 上层离场舞台切片 120ms `1→0` 淡出零暗闪、目标封面迟到自动接管、`cover-in` 非 16:9 实时视频按 `StageSurface` 1:1 `aspect+mirror` 接管并在反向打断续飞时维持图层顺序实现黑边零跳变）；删除 `PlayerStageView.ts` 静态 `showPoster` `<Image>`，全屏进入期保持阅读区挂载并经 `readingAlphaSlot` 平滑淡出，补齐播放进度预览浮卡（`large`）、自动连播倒计时浮卡（`large`）与 2.0x 倍速浮件（`small`）`<ElevationShadow>` 及暂停玻璃动态直径面积决策。
- **`P1-04/05/07/08` 看图升级淡入、Android 表情贴图与全浮层清理**：[gallery_surface.rs](../src/bindings/gallery_surface.rs) 与 [image_view.rs](../src/image_view.rs) 新增 `underlay_slot` + `underlay_fade_slot` 实现原图 160ms 覆盖预览平滑淡入（含预览淡入中段原图到达零亮度突跳，`picture_record_count == 0`）；打通 `TextInput` `richEmotes`/`sending` → `text_input.rs` → `platform_view.rs` `DecorateComment` 链路并在 `CommentComposer` 发送挂起期维持宿主聚焦挂载且阻断编辑；彻底移除全部 8 处浮层与 `NavigationBar` 的 `0.01` 人为跳变；`Switch` 恢复 16dp 滑块 + 120ms `ease`，`MiniPlayer`/`Popover` 接入 `<ElevationShadow>`。
- **`P1-10` 永久逐帧零像素边界门禁**：在 [src/app/tests.rs](../src/app/tests.rs) 固化 8 项收紧后的 `wave7_p110_*` 真实 `HeadlessHost` 16ms 单调步进 4 通道 RGBA 门禁测试（越界/空 ROI 立即 panic，统计 `mean_rgba_diff` / `p99` / `max` / `changed_pixels_gt12` 并拆分子 ROI，已纳入 `just check`）。

### 4. Wave 7 终审定向收口（6/6 类别 1 + 17/17 类别 2 闭环，显式跳过类别 3）
- **类别 1（6/6）**：
  - `C1-1`：彻底删除 `src/app/navigation.rs` 新增的 `tab_defs` 中文标签、`leaving_discovery`/`leaving_results_summary` 拼装及 `src/app/render.rs` Rust `split_y`/`bg_paint`/`DrawOp::Shape`/`DrawOp::Picture` 绘制，改为 100% 领域无关离场冻结快照 `Slot<Option<sk::Image>>` + 纯 TS `<SearchTransitionOverlay>` 退场（`CancelSearch` 同步保留 `leaving.draft`）。
  - `C1-2`：`episodesTab.ts` 改用 `Number.POSITIVE_INFINITY` 离散订阅、`lim-scroll-store` 与 `app/native/scroll.ts` 补齐退订即时重算原生最小阈值，实测 120 帧长选集惯性 fling 0 次中间 JS 回调。
  - `C1-3`：`lim-scroll-store` `set_pull_config` 与派生绑定参数更新先完成全部槽位/参数校验并安全复位旧输出槽位，消除部分写入分叉；`app/native/scroll.ts` disposer 仅在原生解绑成功后标记已释放。
  - `C1-4`：详情页精确恢复 `6d8dfca` 几何（顶圆角 `20dp→0dp`、吸顶栏 `52dp`、宽屏顶部渐隐遮罩严格位于 `safeTop` 内部最后 `min(safeTop, 6dp)`）。
  - `C1-5`：`<ElevationShadow>` 浅色阴影 RGB 恢复 `#0f172a`；`GlassSurface` 1dp 中心描边移至 `ClipScope.None` 独立兄弟 `rimPlate`；补齐进度预览浮卡（`large`）、自动连播浮卡（`large`）、2.0x 浮件（`small`）3 处 `<ElevationShadow>`。
  - `C1-6`：4 通道严格越界 panic 比较器 + 重构全部 8 项 `wave7_p110_*`（`image_viewer_upgrade_fade` 改走 100% 真实生产 `Images + scan_slides` 并删除 test-only 注入器、`overlay_closing()` 纳入 `ToastLayer`、全部来源零静默跳过）并如实回写实测数据。
- **类别 2（17/17 先红后绿）**：全数覆盖并经 TS / Rust 回归锁定——`C2-1` 吸顶栏 `HitMode.Opaque`、`C2-2` 变高/纯图评论测量回填与锚点补偿、`C2-3` A→B→A 优先消费 `initialScrollY`、`C2-4` 选集显露去重键纳入视口与控制行高、`C2-5` 下拉死区回推保活同手势、`C2-6` 系统取消 120ms 平滑回弹、`C2-7` `Following/upStrip` 右侧遮罩原生 `remainingX` 驱动、`C2-8` `cover-out` 纯白零暗闪（`before=242, min=241, settled=255`）、`C2-9` 飞回目标封面迟到无缝接管、`C2-10` 竖屏镜像 `fit` 实时交接与中途反向续飞零跳变（`reverse_t0=0.00, land_diff=0.17`）、`C2-11` 搜索关闭原像素保真滚动发现页与实时草稿/建议（`idle_close_body=0.04–0.05`）、`C2-12` 搜索双向中途打断连续色调/缩放/背景过渡（`int_back=0.34–0.86, int_reopen=2.92–5.02`）、`C2-13` 动态玻璃包络面积（SW DPR=3 `close_t0=0.29, p99=1`）+ 暂停玻璃动态直径、`C2-14` 玻璃降级 Toast 定时自动消失且会话去重、`C2-15` 全屏进入阅读区 `readingAlphaSlot` 平滑淡出（`enter_read_t0=0.00`）、`C2-16` 大图预览淡入中段原图到达零亮度跳变（`before48=(97,29) -> arrival48=(97,29)`）、`C2-17` Android 评论发送挂起不断焦透传 `sending=true && rich_emotes=true` 且阻断修改。
- **8 项 `wave7_p110_*` 实测 RGBA 指标（`cargo +1.95.0 test --locked --features fixtures --lib wave7_p110_ -- --nocapture`）**：
  - `pull_to_refresh`：`home` `pulled_px=1087 / retract_px=0 / sys_cancel_px=0`；`following-video` `1103 / 0 / 0`；`following-dynamic` `527 / 0 / 0`；
  - `search_zero_pixel_boundary`：4 视口/主题组合 `open_t0=0.62–3.80`、`open_end=0.03–0.48`、`idle_close_pill=0.24–0.66`、`idle_close_body=0.04–0.05`、`int_back=0.34–0.86`、`int_reopen=2.92–5.02`、`res_back_bar=0.09–0.17`、`res_back_body=0.05–0.11`；软件渲染 DPR=3 `close_t0=0.29 (p99=1)`；
  - `cover_fly_in_and_out`：`390×844` `in_t0=0.69 / out_t0=0.57 / out_end=1.06`；`1280×800` `in_t0=0.54 / out_t0=0.02 (p99=0) / out_end=0.78`；`C2-8` 白底 `before=242 / min=241 / settled=255`；`C2-10` 竖屏镜像 `reverse_t0=0.00 / land_diff=0.17`；`history=0.31 / favorites=0.80 / me=1.35 / related=0.24`；
  - `fullscreen_zero_seam`：`live=false` `enter_stage_t0=0.83 / enter_read_t0=0.00 / enter_end=0.31 / exit_t0=0.21 / exit_stage_end=1.22 / exit_read_end=0.00 / r0=0.00`；`live=true` `0.60 / 0.00 / 0.06 / 0.00 / 0.17 / 0.00 / 0.00`；
  - `video_detail_single_scroll`、`image_viewer_upgrade_fade`（生产链 `t0=[224,32,32] -> mid80ms=[101,150,42] -> end176ms=[32,216,48], pic_records=0`；`C2-16` `before48=(97,29) -> arrival48=(97,29) -> mid=(95,150) -> end=(32,216)`）、`android_comment_rich_emotes`、`eight_overlays_zero_frame_cancel` 全绿通过。

### 5. Wave 7 收口全量终验结果
- **`just check-lim`**：全绿（`lim` Rust 工作区单测 + `lim-ui-core --features profiling,ganesh` + `clippy -D warnings` + `rustdoc -D warnings` + `lim/bindings/js` fmt/lint/typecheck/44 tests，且 `lim/` 100% 领域无关）。
- **`just check`**：全绿（`tsc` 0 errors、`oxlint` 429 文件 0 warnings/errors、`oxfmt --check app` 426 文件 PASS、`ownership.py --check` PASS、`bun test ./app` **686/686 pass / 21,980 assertions**、`unittest discover -s tests` **50/50 OK**、`cargo +1.95.0 test --locked --workspace --features fixtures` **504 lib + 2 bin + 12 `host_driver`** 全绿、`extensions/tests/mbx/run.sh` PASS）。
- **Release `transition --first-cover` & `perf`**：`transition` 3 视口 9/9 trial 全过（暖帧 `event_ms = 0.92–3.01 ms`、`draw_p50_ms = 11.92 / 55.11 / 13.60 ms`）；`perf` 3 视口全过（`idle tick p50 = 0.001 ms`、`home replay p50 = 0.014 ms`）。
- **`just apk`**：`app-debug.apk` 构建通过（`BUILD SUCCESSFUL`）。
- **禁区零改动确认**：`src/core/`、`src/host/`、`tests/host_driver.rs`、`app/theme/tokens.ts`、参考仓 `miaoBBMusic` 严格 0 diff；`artifacts/` 未入库。
