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
| **Wave 2** | **M2** `Settings` / `Login` / `Messages` / `Downloads` / `Plugins` & `Plugin` | 🟡 即将启动 | — | 目标：`src/settings_ui.rs`、`src/extensions.rs`（UI）、对应 `Row` & `WidgetTree.position` |
| **Wave 3** | **M3** `Home` / `Ranking` / `Search` + **M4** `Favorites` / `History` / `WatchLater` | ⬜ 待启动 | — | 目标：`src/tiles.rs`、`src/search_ui.rs`、`src/library_ui.rs`、`WidgetTree.transition` + 首次 release `perf` 对标 |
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

## 踩坑备忘（每波必读，避免重复踩坑）

1. **Taffy 0.16 包含块**：含 `Position.Absolute` 角标/浮层的容器必须显式写 `position: t.Position.Relative`，否则绝对定位子节点会逃逸到祖先容器。
2. **Linux `FONT_FAMILIES` 性能**：Linux 下严禁在字体栈中塞入不存在的 macOS/Windows 商业字体名（否则 Fontconfig 按字重全量扫描拖慢冷启动至 5s+）。
3. **格式化范围**：切勿执行无范围 `cargo fmt --all` 或对 `src/lib.rs` 不带 `--skip-children` 跑 `rustfmt`（当前 toolchain 不支持稳定 `--skip-children`，格式化时只显式列出改动过的 Rust 叶子文件），以免波及 `lim/`、`src/core/`、`src/host/`。
4. **`compare.py` 主仓参考图与复用二进制**：隔离 worktree 可传 `--reference /home/miaospring/Documents/code/javascript/miaoBBMusic/artifacts/lim-migration/reference --binary /data/sdd1/.miaobili-m0-target/debug/miaobili-lim --out artifacts/<wave>/compare`，避免重复构建或污染默认 `target/`。
5. **硬件与 `CARGO_TARGET_DIR`**：本机 4 核 CPU / 20 GiB 可用内存，子 Agent 严禁并发 `cargo build/test`；总调度统一使用 `CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR=/data/sdd1/.miaobili-m0-target`。
6. **`batch()` 内读取动效状态必踩坑（M1 新增）**：在 `@lim/signals-runtime` 中 `watch()` 副作用在 `batch()` 退出并执行 `flushAll()` 后才触发；任何桥接回调（如 `syncPageScrollable` / `dispatch_interaction`）若需向 Rust 返回 `active()` / `animating` 状态，**必须**在 `batch() + flushAll()` 之后再读取，且 Rust 侧必须把返回的新 `nav_active` / `mini_active` 同步回 `Script.animating`，否则 `prepare_scene` 会走快速早退分支导致动画首帧停滞。
7. **`Popover` / `ModalSheet` 同帧 `t=0` 立即关闭（M1 新增）**：关闭分支不可因 `currentProgress <= 0` 跳过退场冻结，仅在 `reducedMotion === true` 时立即归零，否则快速点击开合时无法触发退场动画与冻结态。
8. **Wave 2 起手提示**：
   - `Settings` / `Login` / `Messages` / `Downloads` / `Plugins` & `Plugin` 可直接组合 M1 已交付的 `Switch`、`Tabs` / `SegmentedControl`、`TextInput`、`Badge` / `Chip`、`SectionHeader`、`EmptyState`、`VirtualList`、`ModalSheet`、`Menu`、`TopBar`（`MainLayout` 已内置固定顶栏，无需各页手写返回头）。
   - 纯 TS 新页继续遵循 `app/router/pages.ts`（`isNativePage` / `mountNativePage`）+ `app/stores/<page>/` 单向流模式；若页面内部有滚动容器且是一级 Tab（如 `Messages`），直接复用 `ScrollView` + `VirtualList` 即可，`Messages` 位于 `selectedIndex >= 2`，底栏自动采用浅色玻璃无需额外同步 `pageScrollable`。
