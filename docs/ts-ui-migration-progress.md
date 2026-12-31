# MiaoBili 0.4.1 纯 TS Signals UI 迁移交接进度

> **工作分支**：`refactor/0.4.1`（隔离 Worktree `/home/miaospring/.paseo/worktrees/2z2fruta/ts-ui-migration`，Paseo Workspace `wks_62b77089b1254056`）  
> **基线提交**：`6d8dfca`（`refactor/0.4.0`）  
> **统一编译目录**：`CARGO_TARGET_DIR=/data/sdd1/.miaobili-m0-target`（禁止在 `/` 下新建独立 target；子 Agent 禁止并发运行 `cargo build/test`）

---

## 阶段总览

| 波次 | 里程碑 | 状态 | Commit | 已清场的关键 Rust UI |
|---|---|---|---|---|
| **M0** | 原生底座 + L1 原语 + `Me` 试点 | ✅ 已通过审阅 | `116b669` | `src/me.rs`（-258 行）、`Row::Profile/Shortcuts/Links/Recent` |
| **Wave 1** | **M1** 全局壳层与浮层 + L2 公共原语 + `<TextInput>` + `VirtualGrid/List` + `<VideoCard>` | 🟡 即将启动 | — | 目标：`src/chrome.rs`、`src/chrome/navigation.rs`、`src/menu_ui.rs`、`src/app/popup.rs`、UI 侧 `src/glass.rs` |
| **Wave 2** | **M2** `Settings` / `Login` / `Messages` / `Downloads` / `Plugins` & `Plugin` | ⬜ 待启动 | — | 目标：`src/settings_ui.rs`、`src/extensions.rs`（UI）、对应 `Row` & `WidgetTree.position` |
| **Wave 3** | **M3** `Home` / `Ranking` / `Search` + **M4** `Favorites` / `History` / `WatchLater` | ⬜ 待启动 | — | 目标：`src/tiles.rs`、`src/search_ui.rs`、`src/library_ui.rs`、`WidgetTree.transition` + 首次 release `perf` 对标 |
| **Wave 4** | **M5** 社区与图文 8 页 | ⬜ 待启动 | — | 目标：`src/social_ui.rs`、`src/tabs.rs`、`WidgetTree.lane` |
| **Wave 5** | **M6** 播放核心 + 总清场 + 终验 | ⬜ 待启动 | — | 目标：`src/watch.rs`（UI）、`src/drawer.rs`、`src/controls.rs`、`src/tracks/panel.rs`、`src/ui.rs`、`src/components.rs`、`WidgetTree`、`Plan.rows`、`scene.actions` |

---

## M0 已交付资产清单（供 Wave 1–5 直接复用）

### 1. Rust 底座与原生桥接
- **已启用官方 LIM 适配器**（[src/script.rs](../src/script.rs)）：`lim-liquid-glass-rquickjs`、`lim-app-interaction-rquickjs`、`lim-scroll-rquickjs`、`lim-motion-rquickjs`（Wave 1 需补装 `lim-text-input-rquickjs`）。
- **渐进图片桥**（[src/bindings/media_image.rs](../src/bindings/media_image.rs)、[src/images.rs](../src/images.rs)）：不透明 `assetKey`（`"m:N"`），支持封面/头像/QR 等角色、160 ms 淡入与重挂载保留。
- **封闭意图桥**（[src/bindings/ui_intents.rs](../src/bindings/ui_intents.rs)）：`__lim_ui_intents.emit(intent)` 支持 `go` / `replace` / `back` 及静态白名单 `run`（后续按最小权限显式追加命令，禁止通配符）。
- **双轨输入与滚轮仲裁**（[src/app/input.rs](../src/app/input.rs)）：`InteractionRegistry`（Press/Hover/Click）+ `ScrollStore` 与旧 `scene.actions` 共存无冲突。

### 2. TS 主题、图标、原生封装与 L1 组件原语
- **Theme / Motion Tokens**：`app/theme/tokens.ts`（与 `Palette` 1:1 对齐，`#RRGGBBAA`）、`app/theme/motion.ts`（曲线与弹簧预设）。
- **全量 Lucide 图标（72 个）**：`app/components/icons/lucide.ts`、`app/components/Icon.ts`。
- **原生封装（`app/native/`）**：`scroll.ts`、`motion.ts`、`glass.ts`、`mediaImage.ts`、`uiIntents.ts`、`interactions.ts`。
- **L1 纯 UI 原语（`app/components/index.ts` 统一导出，零业务依赖）**：
  - 布局：`Flex` / `Row` / `Column` / `Spacer`、`Grid`、`ScrollView`
  - 展示：`Text`、`Icon`、`Image`、`Avatar`、`Skeleton`、`CoverCard`
  - 容器与交互：`Card`、`Button`、`ListRow`、`GlassSurface`
- **纯 TS 页面分流范式**：`app/router/pages.ts`（`isNativePage` / `mountNativePage`）+ `app/layouts/MainLayout.ts` + `app/stores/me/index.ts` + `app/pages/Me/view.ts`。

---

## 踩坑备忘（每波必读，避免重复踩坑）

1. **Taffy 0.16 包含块**：含 `Position.Absolute` 角标/浮层的容器必须显式写 `position: t.Position.Relative`，否则绝对定位子节点会逃逸到祖先容器。
2. **Linux `FONT_FAMILIES` 性能**：Linux 下严禁在字体栈中塞入不存在的 macOS/Windows 商业字体名（否则 Fontconfig 按字重全量扫描拖慢冷启动至 5s+）。
3. **格式化范围**：切勿执行无范围 `cargo fmt --all` 或对 `src/lib.rs` 不带 `--skip-children` 跑 `rustfmt`，以免波及 `lim/`、`src/core/`、`src/host/`；仅格式化本波改动文件。
4. **`compare.py` 主仓参考图位置**：`tests/compare.py` 默认读取 `artifacts/lim-migration/reference` 与 `artifacts/ui-acceptance`；隔离 worktree 如无本地参考图，可通过 `--reference /home/miaospring/Documents/code/javascript/miaoBBMusic/artifacts/lim-migration/reference` 指定，无需复制大文件。
5. **硬件与 `CARGO_TARGET_DIR`**：本机 4 核 CPU / 20 GiB 可用内存，子 Agent 严禁并发 `cargo build/test`；总调度统一使用 `CARGO_TARGET_DIR=/data/sdd1/.miaobili-m0-target` 并限制 `-j 2` 或默认安全并发跑编译测试。
