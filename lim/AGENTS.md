# AGENTS.md — LIM (Less is More) 设计宪章

本项目是 **LIM（Less is More）** 跨端框架架构仓库。  
任何参与本项目的开发者与 AI 必须严格遵守以下设计铁律，绝不偏离。

## 总纲

> **唯快立规，原生直出；不养废件，外挂解耦。**  
> **不擦屁股，错必明报；契约换速，内核自洁。**  
> **万物插件，一写多用；分端原生，寸土不越。**  
> **语由心选，直出无伪；不仿网页，少即是多。**  
> **实现各自独立，契约明确可验，组合只在入口，未选绝不入包。**

---

## 一、内核定界（UI Core）

1. **唯快立规（兼守不变量）**：内核仅允许为维护自身正确性、安全性、不变量及可证明的性能收益（脏标通道分离、零布局/零重编译快路径、字节码优化、O(1) 剔除/跳过、局部重绘）施加约束。任何业务偏好、平台策略或便利性限制不得进入内核。
2. **原生直出**：优先直接暴露 `taffy` 与 `skia-safe` 原生类型及语义（`Style`、`Layout`、`Paint`、`RRect`、`Path`、`Picture`、`SaveLayerRec`、`ImageFilter` 等）；仅允许为所有权、生命周期、保留式存储（如 `SaveLayerSpec`）、脚本作用域安全和可证明的性能优化引入必要适配，禁止有损替代、策略劫持（如 `GuardedStyle`）及重复 DSL。
3. **不养废件**：内核永不内置弹簧动画、滚动物理、虚拟列表、组件生命周期、HTML/div 抽象、媒体解码器或脚本运行时。
4. **外挂解耦**：一切上层能力全部剥离内核；插件与绑定只能消费内核公开 API，内核绝不反向引用任何插件、宿主或绑定。

## 二、契约与防御（Kernel Discipline）

1. **不擦屁股**：绝不为不守契约的调用方增加影响正常能力或拖慢热路径的运行时兜底（例如：不在 Release 替 `NativeDraw` 自动 `save/restore`、不强行 `reset_matrix()` 破坏宿主图集偏移、不替宿主追踪 `abort_frame` 后的 Surface 污染）。契约明文写死，责任自负。
2. **错必明报**：非法节点、跨视口挂接、结构环、视口根窃取、缺失 `CalcResolver`、显式坐标映射透视奇点等一律显式返回 `Err`，零静默吞错、零假值兜底（注：几何上无法命中的候选项跳过、无法证明有限绘制边界退回 `Unbounded` 属于合法保守语义，而内部承诺存在的缓存缺失属于内核不变量异常）。
3. **契约换速**：引擎无法自动证明的动态边界，由调用方显式提供契约（如 `BoundsPolicy::Envelope`）；未提供则诚实退回保守路径，不猜不骗。
4. **内核自洁**：防御机制仅用于守护内核自身不变量（树无环、世代句柄、失败原子回滚、O(1) 队列有界、引擎自建资源守卫、`#![forbid(unsafe_code)]`）。优化必须保持语义等价，无法证明安全时退回慢路径或全量，宁慢不错。
5. **节点视觉单一所有权**：节点 `VisualSpec` 由单一明确所有者维护，插件只产出 `NativeDraw`、`CustomLayout`、`Slot<T>` 或独立状态，未经授权不得跨插件覆写同一节点的完整 `VisualSpec`。

## 三、插件即一切 · AI 即生态（Plugin Architecture）

1. **万物插件**：`lim-input-router`、`lim-scroll`、`lim-image`、`lim-video`、`lim-input`、`lim-fetch`、`lim-host` 等一切上层能力全部以插件实现，UI 核心永不膨胀。
2. **按实现的可移植性分类（不按能力名一刀切）**：
   - `plugins/portable/` 放可跨端复用的纯 Rust 实现；
   - `plugins/platform/` 放平台原生实现与硬件加速适配（同一能力允许同时存在跨端逻辑与平台硬件后端，如 `lim-video` 与 `lim-video-apple`）；
   - `portable` 禁止依赖 `platform`；平台实现可单向依赖所属能力的最小公开契约；禁止为每个插件预建 `-core/-api/-traits/-runtime` 四件套。
3. **AI 即生态须过共同契约测试**：平台插件必须定义最小公开原语、可观察行为、错误语义、生命周期及共享行为契约测试。各端可由 AI 独立编写原生实现，未通过共同契约验证不得声明兼容。
4. **寸土不越**：每个插件只做本职能力的极轻暴露，绝不做任何脱离插件本身能力的附加封装（不夹带私货特效、UI 外壳、默认样式或上层业务假设）；独立能力插件之间默认零横向依赖，跨能力组合只在业务装配入口完成。
5. **跨边界资源契约**：跨线程、跨语言、跨 GPU Context 的外部资源（如解码图像/视频纹理）必须明确所有者、使用作用域、同步/释放时机与失效通知协议，绝不为此向 `lim-ui-core` 塞入媒体类型。

## 四、多语直出 · 单语主权 · 不仿网页（Binding & CLI）

1. **框架多语可选，单项目单语言主权**：架构仓可维护 Rust / JS（`rquickjs`，可选 `@lim/vue-runtime`）/ Lua（`mlua`）绑定供建项目时互斥单选；每个业务产物必须且只能拥有一种业务语言主权，从依赖闭包上禁止同时编入多个业务 VM（Rust 宿主与原生插件属于基础设施，不计入业务语言）。
2. **M×N 依赖隔离（零反向依赖）**：
   - 基础语言绑定（`lim-rquickjs`、`lim-mlua`）只依赖对应 VM 与 `lim-ui-core`，对具体业务插件**零依赖**；
   - 插件本体对任何脚本 VM **零依赖**；
   - 插件语言适配（`bindings/adapters/`）独立存在，仅依赖对应插件与基础绑定，由业务装配入口显式静态注册；
   - 严禁引入通用 `Plugin` trait、全局 `PluginManager`、反射注册或重型跨语言 IDL/RPC 层。
3. **直出无伪，作用域可验**：即便接入 JS 或 `@lim/vue-runtime`，依然必须原生直出 LIM / Taffy / Skia 的真实概念与对象身份；Rust 借用对象（`SpatialSnapshot`、`PreparedFrame`、`&Canvas`）严禁逸出合法作用域，脚本回调不得破坏引擎当前执行阶段不变量。
4. **不仿网页**：严禁在脚本层或框架层构造伪 DOM、伪 CSSOM、`div` 语义、`window`/`document` 补丁等 H5 风格兼容层。
5. **CLI 轻量边界**：`cli/` 仅负责一次性项目脚手架生成、依赖选择与静态装配；生成工程必须脱离 CLI 即可使用原生工具链独立构建运行，模板不得复制框架/宿主源码，原生启动壳（`shells/`）不得承载业务逻辑。
6. **少即是多**：**LIM（Less is More）**——每新增一层封装、类型或概念，必须能自证“不可或缺且不扭曲底层概念”，否则宁缺毋滥。

---

## 仓库分层边界

```text
lim/
├── Cargo.toml                 # Cargo Workspace 根（统一锁定核心依赖版本）
├── AGENTS.md                  # 设计宪章、依赖红线与验收标准
├── crates/
│   ├── lim-ui-core/           # 纯 UI 核心（对应 @lim/ui-core；#![forbid(unsafe_code)]，零插件/平台依赖）
│   └── lim-app-interaction/   # 可选应用交互装配库（仅单向依赖所需原子插件，不反向污染内核/原子插件/基础绑定，未选绝不入包）
├── plugins/
│   ├── portable/              # 跨端可复用实现（如 lim-input-router, lim-scroll, lim-scroll-store, lim-image, lim-video, lim-liquid-glass）
│   └── platform/              # 分端原生实现与硬件适配（如 lim-host, lim-input, lim-fetch, 硬件后端）
├── bindings/
│   ├── lim-rquickjs/          # QuickJS 基础绑定（对具体插件零依赖）
│   ├── lim-mlua/              # Lua 基础绑定（对具体插件零依赖）
│   ├── adapters/              # 插件语言适配（仅实际需要时落地）
│   ├── js/                    # TS 绑定与可选运行时/组件（@lim/ui-core, @lim/signals-runtime, @lim/signals-widgets 等，原生直出，不仿网页）
│   └── luau/                  # Luau 可选运行时与组件（fusion, fusion-widgets 等，原生直出，不仿网页）
├── cli/                       # 轻量脚手架工具及内部模板（脱离 CLI 仍可原生构建）
├── shells/                    # 仅存无法由普通 crate 承载的移动端 / Web 原生工程入口
├── examples/                  # 端到端最小示例
└── benches/                   # 性能基准
```

未实际落地代码前，不预建空目录与空壳 crate。

---

## 工程验收红线

- 修改 `lim-ui-core` 优化 Pass、空间拓扑、脏区或帧协议时，必须同步通过全部差分神谕验证：
  1. 原生 `TaffyTree` 布局差分
  2. 局部重绘 vs 全量重绘像素差分
  3. 编译优化全开 vs 全关像素差分
  4. `GroupGuard` vs 暴力命中测试差分
- 提交前必须全绿：`cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`、`RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`。
