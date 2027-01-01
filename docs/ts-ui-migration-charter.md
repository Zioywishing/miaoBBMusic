# MiaoBili 0.4.1 纯 TS Signals UI 全量迁移总体章程

> **基线提交**：`refactor/0.4.0`（`6d8dfcadf1c041ff101e9b6ec061bf6bc3f515af`）  
> **工作分支**：`refactor/0.4.1`（隔离 Paseo Worktree，严禁触碰原 `refactor/0.4.0` 本地工作区）  
> **适用角色**：本文件为顶层章程（架构规范、阶段边界、前置风险清单、验收门禁与 Paseo 调度规则）。各阶段（含 M0）的具体代码实现设计由执行时的**总调度 Agent** 自主细化，并通过 **Paseo MCP** 调度子 **Gemini Neon (Extra)** 并行落地。

---

## 一、总目标与永久职责边界

将当前滞留在 Rust 侧的 **~4.5 万行业务 UI 绘制与手工排版代码** 全量迁至 **LIM TS Signals**，并在迁移过程中**渐进收敛直至彻底移除 `WidgetTree`、`Plan.rows`、`src/ui.rs`、`src/components.rs` 与 `scene.actions`**。

### 1. 永久留在 Rust（宿主引擎与底层服务）
- LIM 渲染内核（Skia / Taffy 0.16）与跨语言官方适配器（`lim/bindings/adapters/*`）
- 视频解码与视频帧表面、全屏/画中画、音频播放引擎
- 渐进图片解码与多级缓存（`src/images.rs`：ThumbHash T0 / LQIP / AVIF / 磁盘与内存 LRU / 160 ms 淡入）
- 120Hz 物理滚动、弹簧、液态透镜、共享元素时钟采样（通过原生 Slot 驱动，零每帧 JS 重入）
- 系统手势区保护、原生 IME 组合态、SQLite/网络/下载器、MBX 3 插件隔离宿主

### 2. 全部迁至 TS（应用 UI 与业务层）
- 全部 24 个业务页面与全局壳层（液态玻璃导航栏、顶栏、迷你播放器、菜单、弹窗、提示、抽屉外围控件）的节点树、布局约束、视觉样式、状态派生、交互事件与 Scope 生命周期。

---

## 二、四大核心架构规范

### 1. 布局与渲染选型规范（杜绝“全手算绝对坐标”与“万物硬塞 Flex”双极端）

| 机制 | 原则 | 适用场景 | 明确禁止（反模式） |
|---|---|---|---|
| **Taffy Flexbox**<br>(`display: Flex`) | 一维、由内容驱动（Content-out） | 单轴行/列：列表行、按钮图文、工具栏、表单项、卡片内部结构、标签栏、页面纵向区块流 | 禁止用多层 Flex 嵌套 + 手算百分比宽度硬凑二维多列网格对齐 |
| **Taffy CSS Grid**<br>(`display: Grid`) | 二维、由结构驱动（Layout-in） | 双轴严格对齐：视频卡片多列网格、等分快捷入口矩阵、宽屏双栏分屏（左视频 + 右信息栏）、表情网格 | 禁止在简单单行图文上滥用 Grid |
| **绝对定位**<br>(`position: Absolute`) | 脱离文档流、叠层锚定 | 封面角标/进度条、红点徽标、悬浮导航/迷你播放器、居中弹窗/锚点菜单/抽屉、模糊背景遮罩、转场共享元素壳 | **禁止拿 `Absolute` + 手算 `y += h` 拼常规页面文档流**（不允许把旧 Rust 坐标公式直译进 TS） |
| **合成层 Slot**<br>(`Matrix / Scalar / Vec2`) | 零重排、120Hz 合成期更新 | 一切逐帧变化的位移、缩放、透明度、滚动偏移、下拉进度、液态玻璃光学与透镜参数 | **禁止在动效或滚动过程中每帧修改 Taffy 布局属性**（`width`/`height`/`inset`/`margin`/`padding`） |
| **原生表面 / 虚拟窗口** | 重图形留宿主、长列表按视口挂载 | 视频帧、弹幕画布、逐行歌词采样、大图双指缩放画布、渐进图片槽；长列表仅挂可视窗口切片 | 禁止 TS 软解图片或逐帧画弹幕；禁止将数百上千条数据全量 `For` 挂进 Taffy 树 |

### 2. 严格单向数据流与业务 Store 响应式通信标准

```text
             ┌────────────────────────────────────────┐
             │  Domain Store / Page Model（唯一写入者） │
             │  私有 Signal + computed + 公开语义方法   │
             └────────────┬───────────────▲───────────┘
      只读 Accessor<T>    │               │ 调用 Store 公开方法
      (响应式自动同步)     ▼               │（仅 Page / Feature 业务容器）
             ┌────────────────────────────┴───────────┐
             │      父容器 / 兄弟区块 / 跨页壳层        │
             └────────────┬───────────────▲───────────┘
     只读 props + 事件回调 │               │ onClick / onChange 语义意图
                          ▼               │
             ┌────────────────────────────┴───────────┐
             │     app/components/ 纯 UI 子组件        │
             │  （仅持自身 Scope 瞬态：hover / press）  │
             └────────────────────────────────────────┘
```

- **局部 UI 瞬态不外泄**：`pressed`、`hovered`、组件内部微动效进度只留在子组件自身 `Scope` 内消化。
- **通用 UI 组件保持纯净**：`app/components/` 下的通用原语与组件**严禁直接 import 或修改任何 `stores` / `features` / `layouts`**，一律只接收只读 props / `Accessor<T>`，并通过显式事件回调（`onClick / onSelect / onChange`）向上抛出语义意图。
- **真实需要“子影响父 / 兄弟 / 跨页”的业务场景 → 统一走业务 Store 响应式闭环**：
  - 凡属真实业务状态联动（如播放触发迷你栏更新、筛选改动驱动顶栏计数与列表刷新、列表勾选驱动底栏批量操作、编辑草稿影响保存按钮状态），**严禁子组件直接修改父级私有变量/Signal，严禁透传裸 Signal setter，严禁向父级可变 `Map` 反向注册句柄或坐标**（彻底淘汰旧 `tree.position` / `tree.handle` / `tree.outlet` 模式）；
  - 统一由 **Page 容器** 或 **`app/features/` 下的业务连接组件** 调用对应 **Domain Store / 页面域 Model** 的公开语义方法 → Store 内部校验并在 `batch()` 中更新私有 `Signal` → 父、子、兄弟各自只读订阅 Store 暴露的 `Accessor<T>` 自动同步更新。

### 3. 渐进收敛并彻底消灭 `WidgetTree`
- **入口分流**：在 `app/layouts/MainLayout.ts` 按路由区分“已迁纯 TS 页面（标准 `(scope, props) => LimChild`，不创建也不传入 `WidgetTree`）”与“待迁旧页”；
- **只减不增**：严禁向 `WidgetTree`、`Plan.rows`、`src/bindings/view.rs` 新增任何字段、方法或变体；
- **谁走谁删**：每迁完一个里程碑，立即删除已无消费者的 `Row` 变体、`outlet` 键和 `WidgetTree` 方法，不等到 M6 大爆破。

### 4. 视觉、动效与安全契约基准
- 严格遵守 `docs/ui-guidelines.md`（断点 `≤750` / `750–1280` / `≥1280`、4 dp 间距基准、12/16/20/28 dp 圆角、≥44 dp 热区、安全区、玻璃材质）与 `docs/motion-guidelines.md`（120 / 160 / 240–320 ms 三档时长、五条曲线、五条架构不变量、`reducedMotion`）；
- **视觉误差策略**：允许从旧 Rust 绝对坐标迁向 Taffy Flex/Grid 带来的 `≤ 1~2 dp` 非结构性细微误差，但**零破版、零重叠、零缺图/缺图标、零主题错色、零热区偏离**；
- 严格遵守 `tests/test_vm_contract.py` 与 `tests/refactor/ownership.py`，不向 TS 泄露私有本地路径、凭据或开放式泛型方法。

### 5. Wave 3.1 起强制执行的 5 条硬架构红线 + 5 条运行态正确性不变量（一票否决）
1. **零 Rust 业务/文案回流**：`src/*projection*.rs` 与 `src/bindings/ui_intents.rs` 严禁包含中文 UI 文案、单位/时间/播放量格式化、错误码翻译、Tab 过滤、操作策略、下拉菜单/确认框文案拼装；严禁纯前端 UI 态（展开筛选、输入草稿、隐藏联想、打开选择菜单等）经 `ui_intents` 往返 Rust。Rust 只做 **脱敏 + `assetKey` 租约句柄化 + 权威能力写校验**。
2. **零时钟逐帧进 JS 与 `SkPicture` 重录**：`app/` 禁止新增时钟驱动的 `.sample(now)` / `ScalarMotion` / 靠 `elapsedMs` 每帧回调 JS 推演动画；`createPicture` 依赖禁止接入高频动画 signal；动画期间禁止 `src/app/render.rs` 回退到全量 JSON 序列化。所有时钟动效走原生 `lim-motion` Slot（`Spring`/`Elastic`/`Hero`/`LiquidLens`/`Tween`/`Clock`），仅在动画结束时通过带运行版本的 `drainSettled()` 单次通知 JS 清理。
3. **领域状态单源收敛（`createOwners.ts` 唯一图）**：应用级业务领域状态必须统一收口在 `app/createOwners.ts` 单例图（禁止同领域出现新旧双套 Store，如 `downloads`、`settings` 分裂）；页面 `view.ts` 禁止局部 `new` 业务 Domain Store，只允许接收注入的只读 `Accessor<T>` + 公开语义命令，视图内仅保留极薄的临时交互态（勾选集合、折叠开关、输入草稿）。
4. **布局纯净、按真实业务域组织目录与反巨石**：
   - 浮层/壳层**内部子元素**必须使用 Taffy Flex/Grid，禁止手算子项 `left/width`；禁止绕过 `app/components/` 在页面私造重复按钮/胶囊/锚点测量；新增/重构页面视图严禁堆砌 2,000–4,000 行巨石文件，按功能分区拆分清晰子模块；`SelfRRect` 反哺后禁止新增非必要的 `observeNodeLayout`；交互热区一律保证 `≥ 44 dp`；
   - **禁止按里程碑/波次编号命名源码文件或生产类型**（严禁出现 `src/m2_projection.rs`、`m3_projection.rs`、`m4_projection.rs`、`m5_*`、`m6_*`、`app/contracts/m2.ts`、`m3.ts`、`m4.ts`、`M4PageFrame` 等按施工波次命名的大杂烩文件）：**TS 与 Rust 双侧均须按真实业务域拆分并内聚归位到对应业务模块目录**（如 `settings` / `account` / `messages` / `downloads` / `plugins` / `feed` / `search` / `favorites` / `history` / `watch_later` 等），绝非简单重命名。
5. **纯 TS 页脱离旧 `Plan` 胶水 & 通用运行态不变量**：
   - **一个活动输入目标只有一个权威编辑会话**（桌面 IME 与 Android 原生编辑器全闭环，含 UTF-16 选区/composing/focus/blur/generation 互斥）；
   - **一次指针序列只有一条合法 `visual_path()` 及统一终止清理**（右键不误触发普通 `Click`，Drag 在确认方向后才抢占 Scroll，全分支释放 `Press`/`Drag` 并传递真实事件时间戳）；
   - **滚动实际位置以原生物理状态为唯一事实源**（禁止 `animateTo` 提前写 TS offset 导致白屏，边界夹紧/终态必回写，显式主滚动容器身份，扣除动态 Header 偏移）；
   - **跨语言资源有明确所有者、租约/版本与销毁失败可重试语义**（禁止在销毁成功前提前置空句柄，`MediaImageStore` 保护存活投影租约与清晰度升级，`ExtensionPanel` 清理图片缓存并校验 `(mount, revision)`）；
   - **所有纯 TS 页面统一承接 `LoadFailure`（首屏/刷新/追加）与重试入口**，不得再依赖旧 `legacyScrolling()` 专属重试卡。

### 6. LIM / LIM-TS 反哺策略（Fix-Upstream-In-Wave）
- 自 Wave 3.1 起正式解除“禁碰 `lim/`”临时冻结：**后续波次凡遇到缺失的通用底层渲染/布局/动效/滚动/输入原语，必须直接在当前波次内反哺 `lim/`**，严禁再在 MiaoBili 应用层写绕路 hack（也不再因此另开专门清理波次）；
- **纯净边界**：写入 `lim/` 的代码必须 100% 领域无关，严禁混入任何 MiaoBili 业务命名、文案、主题硬编码或页面逻辑；
- **必过门禁**：凡触碰 `lim/` 的提交必须同时通过 `CARGO_BUILD_JOBS=2 CARGO_TARGET_DIR=/data/sdd1/.miaobili-m0-target just check-lim` 与 `just check`；
- **暂缓边界**：将 MiaoBili L1/L2 组件抽包为 `@lim/signals-primitives` 明确延后至 Wave 5（M6）全量收官后再议，Wave 3.1–5 不做抽包。

---

## 三、阶段划分：M0 试点 + M1–M6 全量接力

### 阶段 A：M0 试点（目标 1~2 小时，审阅放行后再开全量）

- **范围边界**：
  1. **原生底座就绪**：启用仓库已有 LIM 官方适配器（`lim/bindings/adapters/` 下的 `lim-liquid-glass-rquickjs`、`lim-app-interaction-rquickjs`、`lim-scroll-rquickjs`、`lim-motion-rquickjs`，同步更新根 `Cargo.lock`），打通 `src/app/input.rs` 交互双轨优先回退链（TS `InteractionRegistry` 优先，未命中回退旧 `scene.actions`）、受 `Scope` 管理的渐进图片槽绑定（复用 `src/images.rs`）与全量 Lucide TS 图标（对齐 `src/icons.rs`）；
  2. **第一批纯 TS 基础组件原语（`app/components/`）**：覆盖基础 Flex/Grid 布局、Text/Icon/Image/Avatar/CoverCard/Skeleton、Card/Button/ListRow、ScrollView、GlassSurface；
  3. **试点真实页面彻底拔管：`Me`（「我的」页面）**：纯 TS 实现头像资料卡、4 格快捷入口、设置入口、横向滚动「最近观看」封面与进度条/骨架屏、点击跳转与深浅色；**完整删除 `src/me.rs`**，删除 `src/app/render.rs`、`src/bindings/view.rs` 与 `app/contracts/sections.ts` 中 `Profile / Links / Shortcuts / Recent` 四个旧项。
- **明确不做**：不动全局导航壳层、不动播放器/抽屉、不提前铺开其他 23 页。
- **6 个前置实坑提醒（总调度 Agent 必须提前纳入 M0 设计）**：
  1. **先拍基线图再动代码**：`tests/compare.py` 未内置 `me` 用例，但 `src/main.rs` 完整支持 `--fixture --route me --size WxH [--coarse] [--dark] --screenshot`。M0 动刀前必须在未改代码的基线上用 `just headless` 固化 4 组 `me` 基线 PNG（手机 `390x844` 浅/深 + 平板 `1138x711` 浅/深，保存至 `artifacts/ts-ui-m0/baseline/`）；
  2. **补齐 `Me` 视图数据投影**：当前 `account_facts` 仅在 `settings` 路由输出，「最近观看」仅在 Rust `page.extra["recent"]`（`src/library/activity.rs`）。需为 `Me` 提供受控、无私有路径/原始敏感 URL 的不透明视图数据投影；
  3. **纵向滚动接管**：脱离 `WidgetTree` 后，`Me` 不再经过 Rust `ui.mounted_lane`；其纵向滚动由 TS `ScrollView`（接 `lim-scroll-rquickjs`）由 Taffy 自动测高、Rust `ScrollStore` 驱动 120Hz 物理滚动，与旧 `WidgetTree` 页双轨共存；
  4. **升级耦合 `scene.actions` 的旧测试**：`src/app/tests.rs` 中 `me_opens_a_settings_section_and_returns_without_top_level_navigation` 直接断言内部 `scene.actions` 表，需升级为等价的真实点击/路由行为断言（不降覆盖度），同时保留原 `src/me.rs` 的“加载骨架态 → 就绪态高度零跳变”断言；
  5. **锁定离线依赖**：`just check` 运行 `cargo +1.95.0 test --locked`，新增引用 `lim/bindings/adapters/*` 本地 crate 后须同步更新根 `Cargo.lock`，不得引入新增外部 crates.io 依赖；
  6. **契约护栏兼容**：新增 UI 原生能力走 LIM 标准 global adapter 或同步更新 `entry!` + 契约测试，禁止往 `app/native/tasks.ts` 的 `Port` 塞入开放方法或禁止词。
- **M0 止步与交接**：跑通全部 M0 门禁、将代码整洁提交至 `refactor/0.4.1`，并输出简明复盘报告（耗时、删除 Rust 行数、4 组截图对比结论、组件复用度与发现的缺口）后**停止**，等待人工审阅放行再启动 M1–M6。

### 阶段 B：全量长程接力（M1 ~ M6，M0 获批后启动）

| 里程碑 | 迁移范围 | 必须清场的 Rust UI 与过渡胶水 |
|---|---|---|
| **M1 · 壳层与浮层** | 液态玻璃底/侧导航、顶栏、迷你播放器、右键/更多菜单、更新与全局弹层 | `chrome.rs`、`chrome/navigation.rs`、`menu_ui.rs`、`app/popup.rs`、UI 侧 `glass.rs` |
| **M2 · 设置、账号与工具** | `Settings`、`Login`、`Messages`、`Downloads`、`Plugins`、`Plugin` | `settings_ui.rs`、`extensions.rs`（UI）、对应 `Row` 与 `WidgetTree.position` |
| **M3 · 发现流与搜索** | 通用虚拟化网格 `VirtualGrid` + `Home`、`Ranking`、`Search`（接 `lim-text-input-rquickjs`） | `tiles.rs`、`search_ui.rs`、对应 `Row` 与 `WidgetTree.transition` |
| **M4 · 媒体库** | `Favorites`、`History`、`WatchLater`（选择器、追番日历、批选） | `library_ui.rs`、对应 `Row` |
| **M5 · 社区与图文** | `Following`、`Space`、`Collection`、`Groups`、`Dynamic`、`Article`、`Comments`、`Image` | `social_ui.rs`、`tabs.rs`、对应 `Row` |
| **M6 · 播放核心与总清场** | `VideoDetail`、`Player`、`Drawer`、`Live`（视频帧/弹幕画布/歌词采样槽留 Rust，全部布局与控件进 TS）；**总清场过渡层** | `watch.rs`（UI）、`drawer.rs`、`controls.rs`、`tracks/panel.rs`、`ui.rs`、`components.rs`、`WidgetTree`、`Plan.rows`、`scene.actions` |

---

## 四、统一 6 道验收门禁（高效、脚本化、禁止低效静态审计）

明确**严禁自造或运行类似 `tests/refactor/coverage.py` 的低信噪比全仓静态映射审计清单**。每棒（含 M0）统一只按以下门禁收口：

1. **减法与收敛门禁**：目标清单中的 Rust UI 文件/绘制分支已实质删除；零新增 `WidgetTree` / `Plan.rows` / `outlet` / `position`，并在汇报中列出本棒删掉的具体文件、行数与胶水项。
2. **布局与单向流门禁**：符合五类布局选型表；新组件遵守“只读 props/Accessor 向下、语义意图向上、跨层级统一经业务 Store 响应式收敛”，零子改父。
3. **工程与契约门禁**：`just check` 全绿（`typecheck`、`lint`、`oxfmt`、`bun test ./app`、`tests/test_vm_contract.py`、`tests/refactor/ownership.py --check`、`cargo +1.95.0 test --locked --workspace --features fixtures`、MBX 测试）。
4. **显示对齐门禁（切片高速比对）**：
   - 已有 `compare.py` 用例页：运行 `python3 tests/compare.py --cases <本阶段页面>`（注：主仓参考资产位于 `/home/miaospring/Documents/code/javascript/miaoBBMusic/artifacts`）；
   - 未收录页（如 M0 的 `Me`）：对照动刀前拍下的 4 组 `just headless` 基线 PNG 做视觉 diff；
   - 覆盖手机 `390×844` + 平板 `1138×711` + 浅/深色；允许 `≤ 1~2 dp` 细微误差，零破版/重叠/错色/缺图/缺图标。
5. **动效与生命周期门禁**：
   - `app/motion-reference.test.ts` 全绿；
   - 真实 LIM 引擎测试覆盖核心点击、按压、滚动、路由进出与 `reducedMotion`，并断言 **Scope 卸载后原生节点、Slot、事件注册完全清零、无过期命中**。
6. **性能验收门禁（沿用 0.4.0 标准，分层执行）**：
   - **每波必检**：120Hz 滚动/弹簧/透镜/转场全走原生 Slot（零每帧 QuickJS 重入、零逐帧 Taffy 重排）；长列表走视口虚拟化；Scope 卸载零泄漏；
   - **Wave 3（M3+M4 收口后）与 Wave 5（M6 终验）跑 release 配对基准**：执行 `cargo +1.95.0 build --release --locked --features fixtures --example perf --example transition -j 2`，对标 `6d8dfca`（`refactor/0.4.0`）基线，沿用 `tests/refactor/paired.py` 配对采样标准（**95% 置信区间下界退化超过 `+3%` 即标红阻断**），并验证 `examples/transition` 通过；
   - **M6 全量终验加项**：全量 `tests/compare.py`（34 用例）+ `tests/motion_report.py` / `tests/android_perf.py` 帧时序 + 桌面/Android APK 构建与平板核心路径回归。

---

## 五、Paseo 调度、硬件保护与 5 波次高并行机制

- **隔离工作区**：位于 Paseo Worktree（`wks_62b77089b1254056`，分支 `refactor/0.4.1`），与原 `refactor/0.4.0` 工作区完全隔离。
- **强制经 Paseo MCP 派发子 Agent**：总调度 Agent 必须通过 **Paseo MCP 的 `create_agent`** 派发所有并行子 Agent（禁止使用隐式内置 subagent），确保每个子 Agent 在 Paseo 中独立可见、可追踪、可审计、可独立停止。
- **统一模型配置**：总调度 Agent 与所有 Paseo 子 Agent 统一使用：
  - `provider`: `"antigravity/gemini-4-neon"`
  - `settings`: `{ "modeId": "full-access", "thinkingOptionId": "xhigh" }`
  - `notifyOnFinish`: `true`
- **硬件护栏：写并行、编串行（本机 4 核 CPU / 20 GiB 可用内存 / 512 MiB Swap）**：
  - **严禁并行 Paseo 子 Agent 同时运行 `cargo test` 或 `cargo build`**（避免 4 核 OOM/颠簸）；
  - 子 Agent 仅负责各自互不重叠文件目录内的 TS/Rust 编码，并运行轻量 `bun run typecheck && bun test <本模块>`；
  - 统一由每波总调度 Agent 独占 `CARGO_TARGET_DIR=/data/sdd1/.miaobili-m0-target` 增量缓存、共享集成文件（`Cargo.toml`、`Cargo.lock`、`src/script.rs`、`src/app.rs`、`src/app/render.rs`、`src/app/input.rs`、`src/bindings/view.rs`、`src/bindings/ui_intents.rs`、`app/layouts/MainLayout.ts`、`app/router/pages.ts`、`app/App.ts`、`app/components/index.ts`），集中执行 `cargo test --locked`、`compare.py` 与 `git commit`。
- **5 波次高并行路线（严守 M1 → M6 提交顺序，Wave 3 后插队 Wave 3.1 清淤与独立终审）**：
  - **Wave 1**：M1 全局壳层与浮层 + 全局二级公共原语（`Switch`/`Tabs`/`Badge`/`Chip`/`SectionHeader`/`EmptyState`/`Text` 省略号）+ `lim-text-input-rquickjs` & `<TextInput>` + `VirtualGrid`/`VirtualList`/`<VideoCard>`（5 路并行 → 提交 M1）
  - **Wave 2**：M2 轻页面集群（`Settings`、`Login`、`Messages`、`Downloads`、`Plugins` & `Plugin`，5 路并行 → 提交 M2）
  - **Wave 3**：M3 发现与搜索（`Home`/`Ranking`/`Search`）+ M4 媒体库（`Favorites`/`History`/`WatchLater`）跨阶段 5 路并行 → 按章程顺序依次收口 **M3 commit**、**M4 commit**，并运行首次 release `examples/perf` 配对基准
  - **Wave 3.1（紧急止血、LIM 反哺与全仓含 W3 架构清淤 — 分 3 个干净上下文子波串行推进，完成后经 `codex/gpt-6.3-astra` High 独立只读终审并强暂停等人工拍板）**：
    - **Wave 3.1-A（正确性止血）**：`TextInput` ↔ `ActiveTextFieldBridge` ↔ 桌面/Android IME 真实闭环；`src/app/input.rs` 真实 `visual_path()`、右键隔离、Drag 方向竞争、全终止分支 `Press` 清理与真实时间戳；`lim-scroll` 完整状态事件契约（实际偏移、边界夹紧、终态回写、销毁清理 `ts_scroll_tracked`）、修复 `animateTo` 提前切窗白屏/动态 Header 偏移/固定行高分支/显式主滚动器；恢复纯 TS 页通用 `LoadFailure` + `RetryState`。
    - **Wave 3.1-B（LIM 反哺 + 消除逐帧 JS 动画 + 生命周期加固）**：反哺 `SelfRRect`（布局/绘制/裁剪/命中一致）、`lim-ui-core` `PushGroupLayer` `opacity >= 1.0` 跳过无意义 `save_layer`、Taffy `Position` 枚举与 Mock ABI 对齐、`LimText` 原生 ellipsis、`lim-motion` 原生 `Tween` + 带运行版本 `drainSettled()` + 修复 `Clock` 唤醒调度、`InteractionRegistry` 批处理、`PathSpec` SVG / `LinearGradient`；彻底替换 7 壳层/浮层 `.sample(now)` 逐帧 JS 循环、`NavigationBar` 图标拆静态节点 + Slot（0 `SkPicture` 重录）、`NavigationBar`/`MiniPlayer` 内部改 Taffy Flex、解除 `render.rs` 动画期整包 JSON 重序列化；修补 `MediaImageStore` 投影租约/清晰度重评估/裁剪锚点、`ExtensionPanelHostStore` 图片清理与 `(mount, revision)` 校验、8 个业务 native 包装器销毁失败可重试、关键删改 Intent 改稳定 `id` + 统一长度校验、稳定节点焦点与基础 `A11yAction` 路由。
    - **Wave 3.1-C（全仓含 M0–M4/W3 架构清淤 + 运行态回归 + 二轮 `perf`）**：收敛 `downloads`、`settings` 及已迁页面领域状态归口 `createOwners.ts` 单例图、`MainLayout`/`router/pages` 收紧纯 TS 页脱离旧 `compose()`；`m2/m3/m4_projection.rs` 与 `ui_intents.rs` 彻底去中文文案/去格式化/去过滤策略/去菜单拼装/去纯 UI 态往返；沉降重复原语到 `app/components/` 并合理拆分 2,000–4,000 行巨石视图；补齐运行态一致性与全资源计数回归 + 二轮 release `examples/perf` 配对基准（对比 Wave 3 首轮数据）。
  - **Wave 3.2（Wave 3.1 独立终审 12 项阻断清零 + 彻底拆散 `m2/m3/m4` 按真实业务域归位 TS+Rust 目录）**：一次性修完 `codex/gpt-6.3-astra` High 终审的 7 项规范级问题（`C1-01..07`）与 5 项常见路径 Bug（`C2-01..05`，严格先写复现用例再修再验，跳过 `C3-01..04` 边缘优化），并彻底拆散 `src/m2/m3/m4_projection.rs` 与 `app/contracts/m2/m3/m4.ts` 归位至清晰业务域模块目录。
  - **Wave 4**：M5 社区与图文 8 页（`Following`、`Space` & `Collection`、`Groups`、`Dynamic`/`Article`/`Comments`/`Image`，4 路并行，**从第一天起按真实业务域目录落地，严禁新建 `m5_*`** → 提交 M5）
  - **Wave 5**：M6 播放核心（`VideoDetail`/`Player`、`PlayerControls`、`Drawer`/`TrackPanel`、`Live`，4 路并行，**按真实业务域目录落地，严禁新建 `m6_*`**）+ 总清场（删除 `WidgetTree`/`Plan.rows`/`src/ui.rs`/`src/components.rs`/`scene.actions`、`src/chrome_metrics.rs`、`src/drawer_extensions.rs`）+ 终验全量 `compare.py` & release `examples/perf` & APK 校验 → 提交 M6
- **前审方案 + 单次滚动双审 + 实测验收全自动闭环（Wave 3.2 起全量生效）**：
  1. **前审方案（Phase 0 只读禁写，不干净直接打回）**：每波总调度启动后严禁改代码、禁派子 Agent，必须先交干净的架构、业务域目录与文件所有权方案；护航协调器按 5 条硬架构红线 + 5 条运行态不变量 + 业务域组织规范审阅，有捷径/污染/里程碑大杂烩直接打回重改，彻底干净再放行编码。
  2. **完工单次双审（护航后审 + 1 轮 `codex/gpt-6.3-astra` High 独立只读审查，且升级为「当前波优先 + 向前滚动复查」）**：每波编码完工后先审当前波次，再向前滚动复查前序已迁波次是否存在漏网债务或回归（形成多重保险）。**每波严格只做 1 次双审**，绝不陷入无限多轮复审死循环。
  3. **双审意见严格三分流与理性防过度防御原则**：
     - **警惕 GPT 审阅偏保守导致的“过度防御”**：对 GPT 独立审阅意见必须做理性工程甄别与适度润色过滤——真正命中正确性、安全边界、架构红线、生命周期泄漏或性能回归的问题必须彻底闭环；对冗余边界兜底、不必要防御分支、过度抽象或徒增代码噪音/臃肿的保守建议，主动过滤舍弃，绝不照单全收把干净代码改臃肿；
     - **类别 1 · 规范级问题**：直接修正，保持代码精炼直白，修完确保原有功能无回归；
     - **类别 2 · 常见正常路径可复现 Bug**：必须先在常见路径上稳定复现（补自动化复现用例），修复后验证不再复现；
     - **类别 3 · 边缘优化 / 罕见理论边界 / 过度防御性建议**：一律跳过不做。
  4. **修正后强制实测验证、不再二次双审**：每一波及双审修正跑完后，护航协调器必须亲自实测核验代码 diff、复现用例、红线扫描、`just check-lim` + `just check` 与视觉/性能，确认问题真正解决后立即 `git push origin refactor/0.4.1` 上云备份，更新 `docs/ts-ui-migration-progress.md`，直接拉起全新干净上下文的下一波总调度推进。
