# MiaoBili 0.3.0 上游 LIM 溯源、单语言隔离与五笔提交审计

- **审计目标**：为 MiaoBili 0.3.0 迁移建立可追溯、可复现的 LIM `ts-signals` 框架基线，明确 `lim/` 投影引入方式与单语言物理隔离约束，并逐笔对照 `lim/AGENTS.md` 宪章审查上游 `ee4ef60..565c5e6` 全部 5 笔提交。
- **不改写框架上游声明**：本审计与 0.3.0 迁移**未对 LIM 上游仓库（只读参考镜像 `artifacts/lim-migration/lim`）及本仓内投影目录 `lim/` 源码执行任何手工改写**；`lim/` 逐字节保持官方 `dist/ts-signals` 确定性投影 `ce723f6` 原貌。所有上游缺陷修复与宪章整改均作为反哺建议独立记录，待上游完成整改后再行同步。

---

## 一、上游 LIM 版本与投影链精确溯源

### 1.1 关键提交与分支对应关系

| 层级 / 分支 | 短 SHA | 完整 40 位 Commit SHA | 说明 |
| --- | --- | --- | --- |
| LIM `main`（旧基线） | `ee4ef60` | `ee4ef601123d7775c22c4ec0c1499933e0ee01f2` | 0.2.x 时期 `lim/DIST_ORIGIN.txt` 所宣称的旧基线 |
| LIM `dist/ts-signals`（旧投影） | `0d72cd1` | `0d72cd15aeade2aa585c6b79168172ccb1111903` | 由 `scripts/project-dist.py` 从 `ee4ef60` 生成的 `ts-signals` 单语发行树（244 个文件） |
| LIM `template/ts-signals`（旧模板） | `25639a0` | `25639a06f8f6b2bd4c473f22882d66966b2af8c3` | 对应本仓参考分支 `lim-template-ts-signals`，共 34 个条目，其子模块 `lim` 指向 `0d72cd1` |
| LIM `main`（当前基线） | `565c5e6` | `565c5e66217e8d915e1b29d64e6f525675ef5029` | 在 `ee4ef60` 之上叠加 5 笔提交（`5c6b822`、`bb164d6`、`11b363f`、`01ab15d`、`565c5e6`），共 329 个文件 |
| LIM `dist/ts-signals`（当前投影） | `ce723f6` | `ce723f66dfff99f71c72b19266c0b0da0b6fe851` | 由 `scripts/project-dist.py` 从 `565c5e6` 确定性投影的单语发行树（252 个文件） |
| LIM `template/ts-signals`（当前模板） | `cfc5f52` | `cfc5f52caf47ab0bb6bdbd884b2f8546faabab9c` | 相对 `25639a0` 仅变更 1 行：将子模块 `lim` 指针从 `0d72cd1` 推进到 `ce723f6` |

溯源链路如下：

```text
main: ee4ef60 ──(project-dist.py)──▶ dist/ts-signals: 0d72cd1 ◀──(submodule)── template/ts-signals: 25639a0
       │
       │  + 5c6b822 (lim-input Android Editable 桥与非法 UTF-16 端点校验)
       │  + bb164d6 (lim-image 有界扩容与宿主内存压力)
       │  + 11b363f (lim-ui-core Ganesh 嵌套矩形挖空裁剪与 ganesh feature)
       │  + 01ab15d (lim-ui-core profiling + tools/flame + lim-text LayoutCache)
       │  + 565c5e6 (lim-liquid-glass 物理像素采样)
       ▼
main: 565c5e6 ──(project-dist.py)──▶ dist/ts-signals: ce723f6 ◀──(submodule)── template/ts-signals: cfc5f52
                                              │
                                              │  (0.3.0 逐字节同步至本仓 lim/，零手工魔改)
                                              ▼
                                      miaoBBMusic/lim/ (252 files, DIST_ORIGIN.txt = 565c5e6)
```

### 1.2 0.2.2 基线 `lim/` 的历史漂移问题（已在 0.3.0 消除）

在 0.3.0 还原前（基线 `56ef921`），仓库内 `lim/` 仅有 138 个文件，相对标准 `dist/ts-signals` (`ce723f6`, 252 个文件) 存在两类严重漂移：

1. **手工删减 114 个标准发行文件**：
   - 删掉 16 个 QuickJS 适配器（39 个文件，含 `lim-host-rquickjs`、`lim-app-interaction-rquickjs`、`lim-liquid-glass-rquickjs` 等）；
   - 删掉 `crates/lim-app-interaction/`（9 个文件）与 13 个跨端/平台插件（54 个文件）；
   - 删掉 `lim/Cargo.lock`、`lim/justfile`、`lim/.gitignore`、`lim/.oxfmtrc.json`、`lim/.oxlintrc.json`、`lim/brand/*`、`lim/docs/*`（12 个文件），导致 `lim/bindings/js/package.json` 的 `lint`/`fmt`/`fmt:check` 因缺少 `../../.oxlintrc.json` 与 `../../.oxfmtrc.json` 直接失效，且 `just check-lim` 无法执行 `--locked` 验证。
2. **8 个共存文件发生内容漂移**：
   - `lim/DIST_ORIGIN.txt` 与 `lim/README.md` 仍声明 `source_commit=ee4ef60`，但实际源码已混入 `565c5e6` 绝大部分改动，溯源失真；
   - 丢失 `lim/crates/lim-ui-core/Cargo.toml` 的 `ganesh = ["skia-safe/ganesh"]`、`renderer.rs` 两处 `#[cfg(feature = "ganesh")]` 门控与 `lim-host/Cargo.toml` 的 `lim-ui-core/ganesh` 传递，并为了绕过编译错误被迫在 `lim/Cargo.toml` 全局硬开 `skia-safe = { version = "=0.158.0", features = ["gl"] }`，污染内核纯 CPU 依赖边界；
   - 丢失 `lim/plugins/portable/lim-liquid-glass/src/lib.rs` 中 89 行单元测试 `device_backdrop_preserves_single_pixel_stripes_at_fractional_and_integer_dpr`；
   - `lim/tools/README.md:18` 泄漏宿主业务名 `from the MiaoBili collector`。

0.3.0 已将 `lim/` 完整、逐字节还原为 `ce723f6`（252 个文件零差异），彻底消除上述漂移。

---

## 二、为何采用完整未魔改 `dist/ts-signals` 投影目录与单语言物理隔离保证

### 2.1 替代不可移植子模块路径的工程决策

标准模板 `template/ts-signals`（`25639a0` / `cfc5f52`）使用如下 `.gitmodules`：

```ini
[submodule "lim"]
    path = lim
    url = ./
    branch = dist/ts-signals
```

在当前尚未发布公开稳定 LIM 远端 Git URL 的阶段：

1. **禁止照搬 `url = ./`**：相对路径 `./` 仅在 LIM 同一裸仓库内部的多分支克隆中有效，放在 MiaoBili 独立仓库中会在 `git submodule update --init` 时直接失败，破坏任何外部克隆与 CI 复现性。
2. **禁止依赖本机 `artifacts/lim-migration/lim` 路径**：`artifacts/` 为 `.gitignore` 忽略的本机临时参考目录，既不可随 Git 分发，也违反单仓自包含原则。
3. **采用完整、未手工魔改的 `dist/ts-signals` 确定性投影目录（Vendoring）**：
   - **逐字节保真**：直接以 `git archive ce723f6` 输出填充 `lim/`，完整保留 `lim/DIST_ORIGIN.txt`、`lim/Cargo.toml`、`lim/Cargo.lock`、`lim/justfile`、`lim/.oxfmtrc.json`、`lim/.oxlintrc.json` 以及全部 44 个 Rust crates 与 JS packages，**严禁在 `lim/` 内打私有补丁**。
   - **未选绝不入包**：根 `Cargo.toml` 将 `lim` 置于 `workspace.exclude = ["lim"]`，仅按业务需要显式声明依赖（如 `lim-ui-core`、`lim-rquickjs` 及实际使用的插件/适配器）。未在根 `Cargo.toml` 引用的 `lim/` crate 不会进入 MiaoBili 最终编译与打包闭包，严格遵守 `lim/AGENTS.md` 总纲「组合只在入口，未选绝不入包」。
   - **独立可验、可无缝切换**：`lim/` 保持完整 workspace 与 `lim/Cargo.lock`，可通过根 `just check-lim` 独立验证 Rust + JS 全套测试、Clippy、rustdoc 与 `profiling,ganesh` 特性矩阵；未来上游公布稳定 Git 远端后，可直接替换为指向同一 `dist/ts-signals` SHA 的 Git 子模块，零源码结构迁移成本。

### 2.2 单语言主权与物理隔离保证

上游 `scripts/project-dist.py` 从 `main` (`565c5e6`, 329 文件) 投影至 `dist/ts-signals` (`ce723f6`, 252 文件) 时，确定性剔除了 78 个 Luau / `mlua` 与投影脚手架文件：

- `bindings/lim-mlua/`（11 个文件）
- `bindings/luau/`（21 个文件：`fusion`、`fusion-widgets`、`lim-ui-core`）
- `bindings/adapters/*-mlua/`（17 个适配器共 40 个文件）
- 根目录 Luau 配置与投影脚本：`.luaurc`、`lim_luau.yml`、`rokit.toml`、`selene.toml`、`stylua.toml`、`scripts/project-dist.py`（6 个文件）
- 同时过滤 `lim/Cargo.toml` 中所有 `mlua` 成员与依赖，并在 `lim/Cargo.lock` 清除所有不可达的 `mlua` / `lim-mlua` 条目。

本仓在根 `justfile` 的 `check-isolation` 目标中固化如下自动化门禁（并纳入 `just check`）：

1. 全仓扫描（排除 `.git`、`target`、`node_modules`、`artifacts`），确认不存在 `*.luau`、`*mlua*`、`selene.toml`、`stylua.toml`、`rokit.toml`、`.luaurc`、`lim_luau.yml`；
2. 确认 `lim/bindings/luau` 与 `lim/bindings/lim-mlua` 目录均不存在；
3. 确认根 `Cargo.lock` 与 `lim/Cargo.lock` 均不存在 `name = "mlua"` 或 `name = "lim-mlua"` 依赖条目。

---

## 三、`ee4ef60..565c5e6` 全部 5 笔上游提交逐笔审查（对照 `lim/AGENTS.md`）

### 审查总览

| Commit SHA | 主题 | `lim/AGENTS.md` 合规评级 | 核心风险 / 违背条款 | 上游反哺建议 | MiaoBili 0.3.0 处置 |
| --- | --- | --- | --- | --- | --- |
| `5c6b822` | `lim-input` Android Editable 桥与非法 UTF-16 端点校验 | 部分合规（有缺陷） | `LimEditText.java` 夹带水平拖光标手势（违背三.4）、缺 Java 编译/契约测试（违背三.3）；`correct()` 遇 `InputFilter` 越界风险与 `queued` 回环 bug；`flush()` 代理对静默丢弃 | Rust 修复直接反哺；Java 桥修复缺陷、移除硬编码手势并补齐契约校验后再反哺 | 保持上游原样于 `lim/`；业务层注意 `InputFilter` 长度边界 |
| `bb164d6` | `lim-image` 有界扩容与宿主内存压力 | 基本合规（轻度策略耦合） | `Default` 硬编码 256/512 MiB、`set_pressure` 硬编码 `/2,/4,/16` 单调棘轮且未接入 QuickJS/Luau 适配器；`max_bytes - bytes` 脆弱减法 | 移除业务硬编码默认预算、抽象可配置压力策略、改 `saturating_sub` 并补齐脚本适配器后反哺 | 保留供 `src/images.rs` 使用 |
| `11b363f` | `lim-ui-core` Ganesh 矩形挖空裁剪 | 不合规（缺差分神谕） | 修改内核渲染路径但 0% Ganesh 执行覆盖、缺失全部差分神谕、仅匹配顺时针先外后内单一路径、`ganesh` feature 未纳入上游 CI | 补齐 Ganesh 离屏像素差分神谕、泛化几何识别、将 `--features ganesh` 纳入上游 CI 后再反哺 | 恢复 `ganesh` feature 门控，撤销 `lim/Cargo.toml` 全局 `skia-safe/gl` 污染，并在 `just check-lim` 强制校验 `--features profiling,ganesh` |
| `01ab15d` | `lim-ui-core` profiling + `tools/` + `lim-text` 布局缓存 | 严重不合规（须拆分重构） | 3 个无关主题混入单笔提交；`tools/` 泄漏业务脚本名与私有字段；`LayoutCache` O(N) 线性扫描、非法宽度静默兜底 `0.0`（违背二.2）且零单测；`profile.rs` 乱序 Drop 坏栈（违背二.4）且未进上游 CI | **禁止原样反哺**：拆分为独立 PR，剥离 `tools/` 业务耦合，重写 `LayoutCache` 为 O(1)+明报错误+补测，修 `profile.rs` 栈不变量并纳入 CI | 短期兼容保留供现有 `src/` 调用；在 `just check-lim` 强制覆盖 `--features profiling,ganesh` |
| `565c5e6` | `lim-liquid-glass` 物理像素采样 | 高度合规（缺契约细节与测试） | `clamp_glass_dpr(dpr)` 对齐契约未写入文档且未在脚本侧明确；缺 `Balanced`/`Feather` 与真实高 DPR 逆缩放测试；脚本单测未渲染帧 | 补齐 `clamp_glass_dpr` 契约说明与完整测试后优先反哺上游 | 保留并已随 `ce723f6` 恢复此前误删的 89 行单元测试 |

---

### 提交 1：`5c6b82242a8a22b771c9b6b8c7e79d4934d1f2f9` (`5c6b822`)

- **提交信息**：`feat(input): provide the Android Editable bridge and reject invalid UTF-16 endpoints`
- **改动范围**：
  - 新增 `plugins/platform/lim-input/android/README.md`
  - 新增 `plugins/platform/lim-input/android/src/main/java/dev/lim/input/LimEditText.java`（188 行）
  - 修改 `plugins/platform/lim-input/src/android_bridge.rs`、`src/contract_tests.rs`、`src/lib.rs`
- **对照 `lim/AGENTS.md` 实证**：
  - **符合**：`android_bridge.rs:345-347` 提前拒绝 `< -1` 的任意 UTF-16 端点并返回 `Err(InputError::InvalidUtf16Range)`，配套契约测试验证 `ImeSession` 失败状态不变，符合 **二.2「错必明报」**；全部改动局限在 `plugins/platform/lim-input`，符合 **一.4 / 三.2 / 四.2**。
  - **违背 / 偏离**：
    1. **三.4「寸土不越」**：`LimEditText.java:151-187` 在输入桥上硬编码「单指水平拖拽移动光标」手势，并在 `ACTION_MOVE` 中伪造 `MotionEvent.ACTION_CANCEL`（`LimEditText.java:172-176`）注入 `super.onTouchEvent`，既夹带了上层交互偏好、无关闭开关，也会破坏单行超长文本原生横向拖动滚动。
    2. **三.3「AI 即生态须过共同契约测试」**：新增 188 行 Java 平台实现未接入 `lim/justfile` 的任何编译（`javac`/Gradle）或契约校验，形成 CI 盲区。
    3. **二.2 契约严谨性**：`android_bridge.rs:348, 355` 仍对半边 `-1` 搭配合法非负偏移（如 `(-1, 5)`）静默兜底而非显式报错，若属 Android 平台实测特例应补充契约说明与测试，否则应仅接受 `(-1, -1)`。
- **代码风险**：
  1. `LimEditText.java:104` 的 `correct()` 在 `value.replace(...)` 后直接调用 `setSelection(base, extent)`；当宿主挂载 `InputFilter`（如字数/单行截断）使 `value.length() < max(base, extent)` 时，将直接抛出 `IndexOutOfBoundsException` 崩溃。
  2. `LimEditText.java:96-109` 的 `correct()` 临时置空 `sink` 时未执行 `queued = false; removeCallbacks(update);`，若之前存在排队回调，恢复 `sink` 后会把刚修正的状态异步回写触发回环。
  3. `LimEditText.java:130-144` 的 `flush()` 在清空 `queued` 后遇到代理对分裂直接 `return`，若后续无新变更将静默丢弃该次编辑。
  4. `LimEditText.java:90-92, 105` 缓存了 `this.input`（`InputConnection`），在系统重建或关闭旧连接后向陈旧句柄调用 `setComposingRegion` 可能失效或异常。
- **反哺建议**：Rust 端修复可直接反哺；Java 端须先修复 `correct()` 越界与回环缺陷、将水平拖光标改为可选能力或剥离至宿主层，并纳入最小编译/契约测试后再合入上游。

---

### 提交 2：`bb164d6e5d3bd6e3e8c625c850d804ec41a5ad37` (`bb164d6`)

- **提交信息**：`feat(image): support bounded cache growth and host memory pressure`
- **改动范围**：
  - 修改 `plugins/portable/lim-image/src/cache.rs`、`src/lib.rs`、`tests/image_tests.rs`
- **对照 `lim/AGENTS.md` 实证**：
  - **符合**：保持纯 Rust 与 `#![forbid(unsafe_code)]`，不轮询平台内存接口，由宿主单向推送 `ImageCachePressure`，零横向插件依赖（符合 **三.2 / 三.4**）；`with_growth` 对非法容量返回 `Err(ImageError::InvalidCapacity)`（符合 **二.2**）。
  - **偏离**：
    1. **三.4「寸土不越」**：`DecodedImageCache::default()`（`cache.rs:67-73`）将 MiaoBili 业务预算（256 MiB -> 512 MiB）硬编码为框架默认值，并将扩容步长（`+50%`）与压力缩容比（`/2`、`/4`、`/16`）写死在插件内部，缺少策略配置接口。
    2. **四.1 / 四.2 多语能力对齐缺口**：`bindings/adapters/lim-image-rquickjs/src/lib.rs:28`（及上游 `lim-image-mlua`）仍硬编码 `64 MiB`，未暴露 `with_growth`、`set_pressure` 或 `least_recent_key`，造成 Rust 与官方脚本适配器能力分裂。
- **代码风险**：
  1. `cache.rs:203` 的 `while self.current_bytes > self.max_bytes - bytes` 依赖前置分支保证 `max_bytes >= bytes`，重构时存在 `usize` 下溢风险，应改为 `self.max_bytes.saturating_sub(bytes)`。
  2. `cache.rs:316-329` 的 `set_pressure` 实际是单调收紧棘轮（`self.max_bytes.min(...)`）：先进入 `Critical`（1/16）再降为 `Reduced`（1/2）不会恢复至 1/2，只有收到 `Normal` 才会重置为 `initial_bytes`；直接透传系统 `onTrimMemory` 时可能长期锁死在极小预算。
  3. `cache.rs:197-200` 在插入单张超过 `initial_bytes` 的大图后会永久抬升 `max_bytes` 直至收到压力信号。
- **反哺建议**：改用 `saturating_sub`，移除 256/512 MiB 业务默认值假设，将压力与扩容曲线抽象为可配置策略并在 QuickJS / Luau 适配器同步暴露后再反哺上游。

---

### 提交 3：`11b363f59aecc3d1e2874829d2a06aa07a8febc1` (`11b363f`)

- **提交信息**：`perf(renderer): use Ganesh rectangle clips for strictly nested rectangular cutouts`
- **改动范围**：
  - 修改 `crates/lim-ui-core/Cargo.toml`（新增 `ganesh = ["skia-safe/ganesh"]`）
  - 修改 `crates/lim-ui-core/src/renderer.rs`（`rectangular_frame()` 及 Ganesh 双矩形裁剪快路径）
  - 修改 `plugins/platform/lim-host/Cargo.toml`（平台 GPU features 改为传递 `lim-ui-core/ganesh`）
- **对照 `lim/AGENTS.md` 实证**：
  - **已核查无问题**：`skia-safe 0.158.0` 的 `path.verbs()` 与 `path.points()` 为零拷贝切片借用，无热路径堆分配，且维持 `#![forbid(unsafe_code)]`。
  - **严重违背**：
    1. **工程验收红线（缺全部差分神谕与 CI 覆盖）**：修改 `lim-ui-core` 核心渲染路径却只编写了几何识别单元测试 `rectangular_frame_tests`。上游 `lim/justfile` 默认不启用 `--features ganesh`，导致 `renderer.rs:1301-1311` 既无编译/Clippy 覆盖；且单测运行在 Skia Raster 上下文，`canvas.recording_context()` 恒为 `None`，新快路径在测试套件中的**实际渲染执行覆盖率为 0%**，缺失「局部重绘 vs 全量重绘」「优化全开 vs 全关」的 Ganesh 像素差分神谕。
    2. **二.4「内核自洁：优化须保持语义等价」风险未证**：`clip_rect(outer, Intersect, true)` + `clip_rect(inner, Difference, true)` 在非整数坐标下与 `clip_path(p, Intersect, true)` 的抗锯齿覆盖及局部脏区边界接缝未经过 Ganesh 离屏像素差分证明；且 `PaintStats` 统计口径在 Ganesh（`clip_rect_calls += 2`）与 Raster（`clip_path_calls += 1`）之间静默分化。
    3. **一.1 / 一.2（内核定界与过度业务特化）**：`lim-ui-core` 引入了对 Ganesh 后端的感知；`rectangular_frame()` 仅匹配「顺时针、左上角起点、先外后内、8 点 10 verb」这一种构造序列（高度特化于单业务路径写法），逆时针或先内后外都会静默退化回慢路径。
- **代码风险**：上游 CI 不覆盖 `--features ganesh` 时，依赖升级可能静默破坏该分支；负缩放/镜像与局部脏区叠加场景缺少实测验证。
- **反哺建议**：本仓 0.3.0 已恢复 `ganesh` feature 门控并移除 `lim/Cargo.toml` 的全局 `skia-safe/gl` 污染，同时在 `just check-lim` 强制执行 `--features profiling,ganesh` 的 test 与 clippy。反哺上游前必须补齐 Ganesh 离屏像素差分神谕、泛化轴对齐嵌套矩形识别（或评估以显式几何原语替代路径逆向解析）并将 `--features ganesh` 纳入上游 CI。

---

### 提交 4：`01ab15d634494bcfbf76e86c3883b0d4defee251` (`01ab15d`)

- **提交信息**：`feat(profile): add opt-in frame scopes, offline flame graphs and retained text layouts`
- **改动范围**（11 个文件，+571 / -3，单笔提交混杂 3 个无关主题）：
  1. 内核 Profiler：`crates/lim-ui-core/Cargo.toml`、`src/lib.rs`、`src/engine.rs`、`src/profile.rs`（196 行）
  2. 离线火焰图工具：`tools/README.md`、`tools/flame.html`、`tools/flame.py`、`tools/test_flame.py`
  3. 文本布局缓存与既有单测修正：`plugins/portable/lim-text/src/cache.rs`（77 行）、`src/lib.rs`、`tests/text_tests.rs`
- **对照 `lim/AGENTS.md` 实证（5 笔提交中冲突最严重）**：
  1. **一.1 / 一.3（内核定界 / 不养废件）**：在纯 UI 核心内引入 `thread_local! { static RECORDER: RefCell<Recorder> }` 封闭式 64 节点全局状态机，并令 `lim-text` 直接耦合 `lim_ui_core::profile::scope(...)`。
  2. **仓库分层边界与业务去耦违背**：LIM 仓库分层定义中并无根目录 `tools/`；且 `tools/flame.py:5, 66, 78` 与 `tools/flame.html:27, 35` 直接硬编码 MiaoBili Android 采集脚本名（`android_perf.py`）、私有字段（`tick_ns`/`paint_ns`/`bridge_ns`/`surfaceflinger.refresh_period_ns`）与私有埋点名（`GpuSubmit`/`Label|Caption|Scene`）。
  3. **二.2「错必明报，零假值兜底」**：`lim-text/src/cache.rs:45-47` 对 `NaN`/`Infinity`/负宽度静默钳制为 `0.0`，与同 crate `ParagraphLayout::validate_width` 显式返回 `Err(TextError::InvalidLayoutWidth)` 的契约直接矛盾。
  4. **二.4「内核自洁」**：`profile.rs:133-136` 在 `Scope` 守卫乱序 Drop（如先释放外层再释放内层）时仅标记 `truncated = true` 并直接返回，未恢复 `r.current` 栈指针，导致后续所有同帧 `scope()` 挂接到已关闭节点且帧栈永不归零。
  5. **工程验收红线盲区**：上游 `lim/justfile` 未测试/检查 `--features profiling`，导致 `profile.rs` 及其中 3 个单测长期处于未编译盲区；`lim-text/src/cache.rs` 零单元测试；`tools/test_flame.py` 未接入上游 CI。
- **代码风险**：
  1. `lim-text/src/cache.rs:51-56` 使用 `VecDeque` 做 O(N) 线性字符串+样式比对与 `remove(i)` 搬移，高容量缓存下退化明显，远逊于 `HashMap` + 双向链表 O(1) LRU。
  2. `profile.rs` 使用 `std::time::Instant::now()`，若在裸 `wasm32-unknown-unknown` 上开启 `profiling` 将运行时 panic；且 `MAX_NODES = 64` 内查重为线性扫描。
  3. `text_tests.rs:582-591` 的既有测试修正本身合理，但混入本提交破坏了提交原子性与可追溯性。
- **反哺建议（严禁原样反哺）**：必须拆分为独立 PR 并重构：(1) `text_tests.rs` 修正独立提交；(2) `LayoutCache<K>` 重写为 O(1) LRU、非法宽度返回 `Result<Rc<Paragraph>, TextError>` 并补齐单测（或迁回业务侧）；(3) `tools/flame.*` 彻底清除业务耦合，移回宿主测试工具目录或重写为通用中立格式；(4) `profile.rs` 修复乱序 Drop 栈不变量、增加 `wasm32` 防护，并将 `--features profiling` 纳入上游 CI。

---

### 提交 5：`565c5e66217e8d915e1b29d64e6f525675ef5029` (`565c5e6`)

- **提交信息**：`feat(glass): sample device-aligned layers at physical resolution in Rust, QuickJS and Luau`
- **改动范围**：
  - 修改 `plugins/portable/lim-liquid-glass/src/lib.rs`
  - 修改 `bindings/adapters/lim-liquid-glass-rquickjs/src/lib.rs`、`bindings/adapters/lim-liquid-glass-mlua/src/lib.rs`、`bindings/luau/lim-ui-core/plugins.luau`、`README.md`
- **对照 `lim/AGENTS.md` 实证**：
  - **符合（5 笔中架构最干净）**：改动严格局限在 `lim-liquid-glass` 插件及对应语言适配器，对 `lim-ui-core` 零修改、零反向依赖，保持 `#![forbid(unsafe_code)]` 与对 VM 零依赖（符合 **一.4 / 三.1 / 三.4**）；同步覆盖 Rust、QuickJS、Luau 三端且无跨 VM 耦合（符合 **四.1 / 四.2**）；`Ultra` (`downscale = 1.0`) 与 `Balanced`/`Feather` (`downscale = 0.5`) 在 `device_pixels = true` 下的 `effective_sigma`、裁剪框与 SkSL `coord_dp = coord / dpr` 数学自洽。
  - **缺口**：
    1. **二.3「契约换速」说明缺失**：`build_device_backdrop` 内部以 `clamp_glass_dpr(spec.dpr)` 将 `dpr` 钳制在 `[1.0, 4.0]`。若调用方按未钳制的原始 `viewport_dpr`（`< 1.0` 或 `> 4.0`）对节点施加 `scale(1/dpr)` 逆变换，物理像素空间将与 SkSL `u_dpr` 错位；但文档注释与 `README.md` 未明示此契约，QuickJS / Luau 侧亦未暴露 `clampGlassDpr`。
    2. **多语类型声明不对等**：更新了 Luau `plugins.luau`，但 JS 侧尚无对应插件类型定义更新。
- **代码风险**：
  1. `lim-liquid-glass/src/lib.rs:681-769` 的单测仅覆盖 `GlassTier::Ultra` + `GlassMaterial::Clear` 且视口 `dpr = 1.0`，未覆盖 `Balanced`/`Feather`（`downscale < 1.0`）、`Regular` 材质以及高 DPR（`2.25`/`3.0`）叠加 `scale(1/dpr)` 的端到端验证。
  2. QuickJS 与 Luau 适配器的测试仅创建 `bindDeviceBackdrop` 句柄后即销毁，未执行真实渲染帧校验。
  3. `README.md` 将前 4 笔提交的汇总说明并入第 5 笔提交，反哺上游时应按提交拆分。
- **反哺建议**：优先反哺上游——补齐 `clamp_glass_dpr` 契约文档（或对越界 `dpr` 改为显式报错）、扩展 `Balanced`/`Feather` 与真实高 DPR 逆缩放渲染测试及脚本端渲染帧测试即可合入主线。
