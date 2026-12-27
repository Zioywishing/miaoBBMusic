# LIM 跨端基础设施与语言绑定架构蓝图

> **负责人已拍板冻结决议（施工硬约束）**：
> 1. **Wave 0 风险前置验证与 Wave 1 立即启动**；严格按本蓝图与 `AGENTS.md` 执行。
> 2. **保留极薄原生 `lim-text`**：直接使用 `skia_safe::textlayout::{FontCollection, ParagraphBuilder, ParagraphStyle, TextStyle, Paragraph}` 对接 `CustomLayout`（分离 `RunMode::ComputeSize`）与 `Reactive<sk::Picture>`，**严禁**引入任何 RichText / Span 二次 DSL。
> 3. **Video / Image 硬件解码 + 框架内统一渲染（绝不搞多套渲染）**：尽可能调用各平台原生硬件解码（macOS `VideoToolbox`/`AVFoundation`/`ImageIO`、Android `MediaCodec`/`AHardwareBuffer`/`SurfaceTexture`/`ImageDecoder`、Web `WebCodecs`/`HTMLVideoElement`/`createImageBitmap`），但解码结果一律导入为原生 `sk::Image` 交由 **`lim-ui-core` 唯一统一渲染管线**（`DrawOp::Image` + `Slot<Option<sk::Image>>` + `DrawOp::Backdrop` 液态玻璃折射）呈现，**严禁**外挂 `AVPlayerLayer` / `VideoView` / DOM `<video>` 浮层等第二套渲染系统。

**设计基线**：`AGENTS.md`、当前 Workspace、`lim-ui-core`、`lim-input-router`、`lim-scroll`、`verre-design-spec.md`。  
**目标平台**：macOS Apple Silicon、Android ARM64、Web Emscripten。  
**旗舰验证应用**：VERRE，使用 `rquickjs` + `@lim/vue-runtime`。  
**文档性质**：架构决策与接口冻结草案，可作为后续 Paseo 并行施工基准。

本次已完整阅读指定文件，并额外核对本机 Cargo Registry 中的 Taffy、Skia、QuickJS 源码，以及 Flutter 和各平台公开接口。全程只读，未修改文件，未运行构建或测试。

---

# 一、总架构决策

## 1.1 最终设计原则

在 `AGENTS.md` 基础上，将项目负责人的补充要求落实为一条工程判断规则：

> **纯逻辑保持独立，原生能力直接接入原生系统。耦合必须有明确的资源、生命周期或性能依据。**

具体执行如下。

| 能力 | 必须耦合的对象 | 必须保持独立的对象 |
|---|---|---|
| UI Core | Taffy、Skia | OS、VM、所有插件 |
| Pointer 采集 | 原生 View、窗口事件系统 | 业务手势、滚动 |
| IME | 原生 View、系统输入法、焦点 | Vue、具体文本组件 |
| Hardware Keyboard | 原生键盘事件、窗口焦点 | 快捷键业务策略 |
| 命中与拓扑路由 | `SpatialSnapshot` | OS、VM、手势算法 |
| Gesture Arena | 指针序列、识别器状态 | UI 树、业务组件 |
| Scroll | 偏移、边界、速度、可选物理 | Pointer Router、平台、VM |
| 图片解码 | Skia Codec 或平台解码器 | 网络、业务缓存策略 |
| 视频播放 | 播放时钟、解码后端 | Vue、具体视频 UI |
| 硬件纹理 | GPU Context、平台资源、同步协议 | 业务调用方、UI Core 内部 |
| Fetch | 系统网络栈 | 图片、视频、JSON |
| Vue Runtime | Vue Runtime Core、LIM 原生绑定 | DOM、CSSOM、平台实现 |

这里允许原生 Shell 直接实现 IME 接口，允许视频后端直接持有平台解码器和 GPU 资源，允许 Android 使用 Kotlin/Java 编写必要的 View 接入代码。

禁止为了形式上的统一，将这些能力绕行到通用消息总线、CLI 子进程、跨语言反射系统或模拟原生环境。

Flutter 的成熟之处就在于将平台接入、引擎能力和框架行为分开，同时承认 Embedder 必须真实拥有平台事件循环、渲染 Surface 和输入系统。[Flutter 架构总览](https://docs.flutter.dev/resources/architectural-overview) [Flutter Embedder API](https://github.com/flutter/flutter/blob/master/engine/src/flutter/shell/platform/embedder/embedder.h)

---

## 1.2 当前仓库事实与关键纠偏

当前 Workspace 只有三个实际 crate。

```text
lim-ui-core
lim-input-router
lim-scroll
```

`Cargo.lock` 实际解析版本为：

```text
taffy          0.16.1
skia-safe      0.158.0
skia-bindings  0.158.0
```

本机 Cargo Registry 已存在 `rquickjs`、`rquickjs-core`、`rquickjs-sys` 的 `0.15.0` 源码，目前尚未进入本项目依赖闭包。

### 必须在施工前确认的八项事实

| 编号 | 当前实现或依赖事实 | 架构处理 |
|---|---|---|
| P0-01 | `skia-safe 0.158` 的公开 RuntimeShader ImageFilter 接口只支持单个输入 | 补齐原生多输入绑定，三分支 DAG 列为前置验证 |
| P0-02 | `rquickjs-sys 0.15` 没有 Android ARM64 和 Emscripten 预生成绑定 | 两端启用并验证 `bindgen` |
| P0-03 | `Slot<Option<Image>>` 根据 `unique_id()` 判等 | 新内容必须具备正确的身份与失效协议 |
| P0-04 | `borrow_texture_from` 尚未公开 TextureReleaseProc 参数 | 外部纹理释放必须单独解决 |
| P0-05 | Metal、Vulkan 不能直接套用 EGL 的 `buffer_age` | 按后端建立可证明的缓冲内容历史 |
| P0-06 | `SpatialSnapshot` 已提供完整命中、视觉路径和坐标映射 | 禁止另建一套命中树 |
| P0-07 | `set_visual()` 会触发 RenderPlan 重编译及全量重绘 | 高频更新只能使用 Slot、已有 Reactive 或显式失效 |
| P0-08 | `lim-scroll` 已有可选惯性、弹簧与分页吸附 | 默认行为正确，状态边界及策略分离需要整改 |

**本轮建议冻结 `lim-ui-core` 的现有公开语义。** 当前需求基本可以在内核外完成。除非独立验证证明存在不可替代的内核缺口，否则不修改内核。

---

# 二、仓库分层与模块依赖 DAG

## 2.1 建议的最终仓库布局

以下为施工目标目录，实际落地时按需求逐个创建，禁止提前批量建立空壳。

```text
lim/
├── crates/
│   └── lim-ui-core/
│
├── plugins/
│   ├── portable/
│   │   ├── lim-input-router/       # 已有，拓扑路由
│   │   ├── lim-gestures/          # PointerRouter、Arena、识别器
│   │   ├── lim-scroll/            # 已有，滚动状态
│   │   ├── lim-image/             # 图片解码、缓存
│   │   ├── lim-video/             # 播放状态、媒体时间契约
│   │   ├── lim-text/              # SkParagraph
│   │   ├── lim-motion/            # 可选通用物理算法
│   │   ├── lim-router/            # 可选导航状态
│   │   └── lim-media-analysis/    # 需要独立复用时落地
│   │
│   └── platform/
│       ├── lim-host/
│       │   └── src/{macos,android,web}/
│       ├── lim-input/
│       │   └── src/{macos,android,web}/
│       ├── lim-fetch/
│       ├── lim-clipboard/
│       ├── lim-haptics/
│       ├── lim-sensors/
│       ├── lim-video-apple/
│       ├── lim-video-android/
│       └── lim-video-web/
│
├── bindings/
│   ├── lim-rquickjs/
│   ├── lim-mlua/
│   ├── adapters/
│   │   ├── lim-scroll-rquickjs/
│   │   ├── lim-input-router-rquickjs/
│   │   ├── lim-image-rquickjs/
│   │   ├── lim-video-rquickjs/
│   │   └── ...
│   └── js/
│       ├── @lim/ui-core/
│       └── @lim/vue-runtime/
│
├── shells/
│   ├── android/
│   └── web/
│
└── examples/
    └── verre/
```

macOS 优先采用普通 Rust crate + AppKit 原生接口实现。确实需要 Xcode 工程入口时再增加原生 Shell。

## 2.2 编译依赖 DAG

箭头表示左侧依赖右侧。

```text
                         VERRE 装配入口
                 ┌────────────┼─────────────┐
                 ▼            ▼             ▼
              lim-host    JS adapters    具体平台后端
                 │          │    │          │
                 │          │    │          ├─► lim-video
                 │          │    │          └─► OS / GPU SDK
                 │          │    │
                 │          │    └─► 对应插件
                 │          ▼
                 │     lim-rquickjs ──► rquickjs
                 │          │
                 ▼          ▼
               lim-ui-core ───────────► taffy
                    │
                    └─────────────────► skia-safe
```

独立插件关系：

```text
lim-input-router ──► lim-ui-core
lim-scroll       ──► lim-ui-core
lim-text         ──► lim-ui-core / 同版本 skia-safe
lim-image        ──► skia-safe
lim-video        ──► 标准库 / 必要媒体基础类型

lim-gestures     ──► 纯 Rust 数学与状态
lim-motion       ──► 纯 Rust 数学
lim-router       ──► 纯 Rust 状态

lim-input        ──► OS View / 原生输入接口
lim-fetch        ──► OS 网络接口
lim-clipboard    ──► OS 剪贴板接口
lim-haptics      ──► OS 触觉接口
```

### 关于 `lim-host` 与 `lim-input` 的必要耦合

推荐由 `lim-host` 的平台实现提供真实 View 接入点，装配入口选择是否安装 `lim-input`。

当某个平台要求必须在 View 类中实现特定协议时，允许：

- 在同一个原生 `NSView` 类内直接实现 `NSTextInputClient`。
- 在 Android View 中直接覆写 `onCreateInputConnection`。
- 在 Web Shell 中创建真实隐藏编辑元素。
- 通过编译期可选依赖，让 Host 的特定原生接入模块使用所属 Input 契约。

不为此发明跨平台的 `ViewManager`、`NativeServiceProvider` 或 `PlatformPlugin`。

若实际工程需要 `lim-host → lim-input` 的可选静态依赖，应仅存在于原生输入接入模块，且关闭该 feature 后输入实现不进入产物。`lim-input` 不得反向依赖完整 `lim-host`。

### 明确禁止的依赖

```text
lim-ui-core       ─X─► 任何插件
lim-scroll        ─X─► lim-input-router
lim-gestures      ─X─► lim-scroll
lim-image         ─X─► lim-fetch
lim-video         ─X─► lim-fetch
lim-video         ─X─► lim-media-analysis
lim-rquickjs      ─X─► 任意具体插件
任意插件           ─X─► rquickjs / mlua
portable/*        ─X─► platform/*
```

跨能力数据流由装配入口直接连接。

---

# 三、Shell / Embedder 原生接入契约

## 3.1 三端实际原生结构

```text
macOS
NSApplication
  └─ NSWindow
      └─ LimView : NSView<NSTextInputClient>
          ├─ CAMetalLayer
          ├─ NSEvent / NSTextInputContext
          ├─ TrackingArea
          └─ DisplayLink

Android
Activity
  └─ LimView
      ├─ SurfaceView / TextureView
      ├─ SurfaceHolder.Callback
      ├─ InputConnection
      ├─ MotionEvent / KeyEvent
      └─ Choreographer

Web
Browser
  ├─ HTMLCanvasElement
  ├─ WebGL2 / 已验证的 WebGPU
  ├─ Pointer Events / Keyboard Events
  ├─ 隐藏原生编辑代理
  └─ requestAnimationFrame
```

原生 View 的具体实现归平台接入层所有。`shells/` 只保留启动、系统回调接线、构建工程和必要的原生声明。

输入协议逻辑、媒体处理、网络实现应放回对应平台插件。

## 3.2 最小 Rust 契约

建议优先使用直接函数调用。只有真正跨越 JNI、C、Objective-C 或 Emscripten 边界时才导出 C ABI。

```rust
pub struct ViewMetrics {
    pub physical_size: [u32; 2],
    pub device_pixel_ratio: f32,
    pub view_padding: Insets,
    pub view_insets: Insets,
    pub system_gesture_insets: Insets,
}

pub struct FrameTiming {
    pub frame_time_ns: u64,
    pub target_time_ns: u64,
}

pub struct ViewToken {
    pub viewport: ViewportId,
    pub generation: u64,
}
```

```rust
fn attach_view(metrics: ViewMetrics) -> Result<ViewToken, HostError>;

fn update_metrics(
    view: ViewToken,
    metrics: ViewMetrics,
) -> Result<(), HostError>;

fn request_frame(view: ViewToken) -> Result<(), HostError>;

fn on_vsync(
    view: ViewToken,
    timing: FrameTiming,
) -> Result<(), HostError>;

fn detach_view(view: ViewToken) -> Result<(), HostError>;
```

`ViewToken::generation` 用于拒绝已销毁 View 的迟到回调，防止复用 `ViewportId` 后串入新窗口。

### 必要的 C ABI

```c
typedef struct LimInstance LimInstance;

typedef struct {
    uint32_t struct_size;
    uint32_t viewport;
    uint64_t generation;
} LimViewToken;

LimStatus lim_send_pointer_packet(
    LimInstance* instance,
    LimViewToken view,
    const LimPointerData* data,
    size_t count
);

LimStatus lim_notify_frame_available(
    LimInstance* instance,
    uint64_t texture_id,
    uint64_t serial
);
```

契约要求：

- `LimInstance` 是不透明实例句柄，无全局单例。
- 跨 ABI 的结构使用固定宽度类型、`#[repr(C)]`、`struct_size`。
- 不跨 ABI 传递 Rust `Vec`、`String`、trait object、Skia Rust 对象。
- 借用数据只在调用期间有效，需要异步保存时显式复制或转移所有权。
- Rust 异常、panic、JS 异常不得越过 ABI 边界。
- 错误返回稳定错误码，详细诊断通过实例自身的错误通道提供。

Flutter Embedder 的稳定结构体、平台消息以及外部纹理注册机制可以直接作为这里的工程参考。[Flutter embedder.h](https://github.com/flutter/flutter/blob/master/engine/src/flutter/shell/platform/embedder/embedder.h)

## 3.3 线程模型

第一阶段建议采用单 UI 引擎所有者线程。

| 执行域 | 所有权 |
|---|---|
| Platform/UI | 原生 View、IME、系统事件、窗口生命周期 |
| Engine Owner | `UiEngine`、Router、QuickJS、Slot 写入、帧调度 |
| GPU Owner | Skia DirectContext、纹理导入、Surface、提交 |
| IO / Decode | 网络、图片 CPU 解码、媒体解码、统计计算 |

第一版可以合并前三者，特别是 macOS 和 Web。异步解码与网络独立运行。

后续若 Android 需要独立渲染线程，应将 Engine 与 GPU 所有者一起迁移，并通过有界队列传递原生输入和编辑状态。

**禁止直接将 `UiEngine` 放入 `Arc<Mutex<UiEngine>>`，然后让平台回调、媒体线程、JS 和渲染线程竞争修改。**

当前内核允许非 `Send + Sync` 的 `NativeDraw`、`CustomLayout` 和 Reactive 闭包。该设计必须保留。

---

# 四、Input 总体架构

## 4.1 严格对齐 Flutter 输入分层

```text
平台原生事件
 NSEvent / MotionEvent / PointerEvent
              │
              ▼
┌────────────────────────────┐
│ Shell / Embedder          │
│ PointerDataPacket         │
│ 原生设备身份、时间、物理坐标 │
└─────────────┬──────────────┘
              ▼
┌────────────────────────────┐
│ lim-input                 │
│ PointerEventConverter     │
│ 逻辑坐标、按钮、序列归一化   │
└─────────────┬──────────────┘
              ▼
┌────────────────────────────┐
│ lim-input-router          │
│ SpatialSnapshot           │
│ HitTestResult / Target    │
│ Hover / Capture / Focus   │
└─────────────┬──────────────┘
              ▼
┌────────────────────────────┐
│ lim-gestures（可选）       │
│ PointerRouter             │
│ GestureArenaManager       │
│ GestureRecognizers        │
└─────────────┬──────────────┘
              ▼
        应用装配入口
    Scroll / Motion / Router
              │
              ▼
          engine.set_slot
```

Flutter 本身有两个容易混淆的概念：

- `HitTestResult` 决定哪些目标参与本次指针序列。
- `PointerRouter` 将指针事件发送给已经注册的监听者或识别器。

现有 `TopologyRouter` 更接近前者加上 Hover、Capture、Focus 拓扑维护。不能直接将其等同于 Flutter `PointerRouter`。

参考 [GestureBinding 生命周期](https://api.flutter.dev/flutter/gestures/GestureBinding-mixin.html)、[PointerRouter](https://api.flutter.dev/flutter/gestures/PointerRouter/route.html)、[GestureArenaManager](https://api.flutter.dev/flutter/gestures/GestureArenaManager-class.html)。

---

# 五、Pointer 管线

## 5.1 原生采集与 PointerDataPacket

原生层负责保留设备事实与原始采样顺序。

```rust
pub enum PointerDeviceKind {
    Touch,
    Mouse,
    Stylus,
    InvertedStylus,
    Trackpad,
    Unknown,
}

pub enum PointerChange {
    Add,
    Remove,
    Hover,
    Down,
    Move,
    Up,
    Cancel,
    PanZoomStart,
    PanZoomUpdate,
    PanZoomEnd,
}

pub enum PointerSignal {
    None,
    Scroll {
        delta: [f64; 2],
        unit: ScrollUnit,
    },
    ScrollInertiaCancel,
    Scale {
        factor: f64,
    },
}
```

```rust
pub struct PointerData {
    pub timestamp_ns: u64,
    pub device: u64,
    pub contact: u64,
    pub kind: PointerDeviceKind,
    pub change: PointerChange,

    pub physical_position: [f64; 2],
    pub physical_delta: [f64; 2],
    pub buttons: u64,

    pub pressure: Option<Pressure>,
    pub tilt: Option<[f32; 2]>,
    pub orientation: Option<f32>,
    pub radius: Option<[f32; 2]>,

    pub signal: PointerSignal,
    pub pan_zoom: Option<PanZoom>,
    pub synthesized: bool,
}

pub struct PointerDataPacket<'a> {
    pub view: ViewToken,
    pub metrics_revision: u64,
    pub data: &'a [PointerData],
}
```

`PanZoom` 直接包含累计平移、增量平移、累计缩放、累计旋转等原生语义。

三个身份必须分离：

| 身份 | 含义 |
|---|---|
| `device` | 输入设备或平台可识别的设备实例 |
| `contact` | 原生触点、指针通道 |
| `pointer` | 一次逻辑按下至释放的交互序列 |

同一鼠标设备可产生连续多个手势序列，多个手指也可来自同一设备。

### 三端采集

| 平台 | 原生输入来源 | 必须保留 |
|---|---|---|
| macOS | `NSEvent`、`NSTrackingArea`、scrollWheel、magnify、rotate | phase、momentumPhase、精确滚动、鼠标按钮、压力 |
| Android | `MotionEvent`、`KeyEvent` | pointerId、actionIndex、history、toolType、pressure、axis、buttons |
| Web | Pointer Events、WheelEvent | pointerId、pointerType、buttons、pressure、tilt、coalesced events、deltaMode |

Web 的 `deltaMode` 可能是像素、行或页。无法从原生数据直接确定对应逻辑像素时，应保留单位，由调用方显式提供行高或翻页尺度。

禁止在插件中写死 `1 wheel tick = 40dp`。

### 坐标转换

统一通过 `PointerEventConverter` 完成：

```rust
pub fn expand(
    &mut self,
    packet: PointerDataPacket<'_>,
    metrics: &ViewMetrics,
    emit: impl FnMut(PointerEvent),
) -> Result<(), InputError>;
```

- macOS AppKit point 先按真实 backing scale 转为物理坐标。
- Android 使用 View 本地物理像素。
- Web 使用 Canvas 内容区坐标及其实际 drawing-buffer 比例。
- 最终只除一次 DPR，得到 LIM 逻辑坐标。
- 原生窗口改变位置、尺寸或 DPR 后，需要匹配事件采集时的 metrics revision。
- 时间统一映射到单调时钟。
- 触控板原生惯性与应用自行计算的惯性不能重复叠加。

Flutter 同样在转换器阶段依据 View 对应的 DPR 将物理事件转换为逻辑事件。[PointerEventConverter.expand](https://api.flutter.dev/flutter/gestures/PointerEventConverter/expand.html)

---

## 5.2 `lim-input-router` 现状复核

当前实现值得保留，尤其以下部分已经符合 LIM。

| 已有能力 | 结论 |
|---|---|
| 直接消费 `SpatialSnapshot` | 保留 |
| `(ViewportId, pointer_id)` 隔离 | 保留 |
| `PointerEnter / PointerLeave` 最长公共祖先差分 | 保留 |
| 多按钮释放最后一个按钮时解除 Capture | 保留 |
| Capture 坐标映射失败时原子返回错误 | 保留 |
| `spatial_version` 驱动静止指针重新命中 | 保留 |
| `on_nodes_removed`、`on_viewport_destroyed` | 保留 |
| Focus/Blur | 保留为最小焦点身份管理 |
| Wheel 不创建虚假悬停指针 | 保留 |

### 必须整改的问题

源文件：[lim-input-router/src/lib.rs](plugins/portable/lim-input-router/src/lib.rs)

#### P0-A：缺少按下序列的固定命中路径

当前未 Capture 的 Move、Down、Up 都会重新调用 `hit_test_top`。

这会导致：

```text
Down 命中 A
Move 滑入 B
Up 命中 B
```

如果上层直接据此分发，A 的识别器可能丢失终止事件，B 收到未参与初始按下的 Up。

Flutter 会在 Down 时保存命中结果，后续序列继续分发给初始目标。

建议增加独立的序列命中记录。

```rust
pub struct HitTestEntry {
    pub target: NodeId,
    pub global_to_local: sk::Matrix,
}

pub struct HitTestResult {
    pub entries: SmallVec<[HitTestEntry; 8]>,
}

struct ActivePointer {
    initial_hit: HitTestResult,
    buttons: u64,
}
```

`entries` 采用目标到视觉根的分发顺序。

现有 `SpatialSnapshot::visual_path()` 返回根到目标，构建分发结果时反向遍历即可。

按下时保存坐标变换，使手势计算不受手指拖动引发的节点自身位移影响。需要实时坐标的显式 Capture、悬停及应用查询继续使用最新 Snapshot。

Flutter `HitTestEntry` 同样保存事件接收者对应的坐标变换。[HitTestEntry.transform](https://api.flutter.dev/flutter/gestures/HitTestEntry/transform.html)

#### P0-B：非法按钮被静默吞掉

当前 `button_mask()` 对越界移位返回 `0`。

```rust
1u32.checked_shl(u32::from(button)).unwrap_or(0)
```

这违反显式错误契约，并可能导致 Capture 错误释放。

整改为直接接收完整按钮位图，或对非法按钮显式返回错误。

```rust
pub enum RouterError {
    Spatial(SpatialError),
    InvalidButton(u8),
    InvalidSequence,
    UnknownPointer,
}
```

Flutter 风格的逻辑事件序列中，同一次鼠标交互：

- 第一颗按钮按下产生 Down。
- 中间按钮变化更新 buttons。
- 最后一颗按钮释放产生 Up。

原有多按钮接口可以保留兼容测试，转换层负责归一化。

#### P0-C：`reconcile()` 存在静默错误

当前约第 505 行：

```rust
snapshot.visual_path(h.node).ok()
```

随后使用 `unwrap_or_default()`。

如果命中结果存在而视觉路径读取失败，应报告内部不一致。

```rust
pub fn reconcile(
    &mut self,
    snapshot: &SpatialSnapshot<'_>,
) -> Result<SmallVec<[TopologyEvent; 8]>, RouterError>;
```

先完成必要查询，再提交状态变化，避免部分更新。

#### P0-D：Wheel 修改了已有指针的位置

当前约第 376、402 行，Wheel 会修改已存在的 `st.position`。

虽然没有立即触发 Hover，但后续 `reconcile()` 可能根据滚轮事件的位置错误更新悬停路径。

建议将 Signal 坐标与最后一次真实 Hover/Move 坐标分离。

#### P0-E：Capture 后离开视口再显式释放

当前 `LeaveViewport` 在 Capture 状态下清除位置并保留 Hover。随后显式释放 Capture 时，如果没有已知位置，不会清空原 Hover。

需要补充确定性规则：

```text
Captured → LeaveViewport → ReleaseCapture
    ⇒ PointerLeave(target ... root)
    ⇒ 清除 Hover
    ⇒ 无其他状态时回收 PointerState
```

#### P0-F：触摸设备不应残留鼠标悬停状态

当前 Router 没有设备种类，触摸 Up 后可能继续保留 `position` 和 Hover。

输入归一化或对应拓扑状态必须区分：

- 鼠标、支持 Hover 的笔。
- 普通 Touch。
- 独立的 Trackpad PanZoom 序列。

Touch 完成后必须回收临时拓扑记录。

---

## 5.3 冻结后的事件分发语义

| 事件 | 命中来源 | 是否新建初始路径 | 是否进入 Arena |
|---|---|---:|---:|
| Hover | 当前 Snapshot | 否 | 否 |
| Down | 当前 Snapshot | 是 | 可选 |
| Move | Down 缓存路径 | 否 | 是 |
| Up | Down 缓存路径 | 终止 | Sweep |
| Cancel | 已有路径 | 终止 | 全部取消 |
| Wheel | 当前命中或已有明确 Capture | 否 | 否 |
| PanZoomStart | 当前 Snapshot | 是 | 可选 |
| PanZoomUpdate | 缓存路径 | 否 | 是 |
| PanZoomEnd | 缓存路径 | 终止 | Sweep |

必须区分四类状态：

```text
Hover Path       当前指针下方的视觉对象
Down Hit Path    本次按下序列的初始接收目标
Capture Target   明确指定的捕获目标
Arena Winner     当前识别器竞争的胜者
```

Capture 不自动成为 Arena 胜者，Arena 胜者也无需自动触发平台 Capture。

当节点从视觉计划中消失、被移除或视口销毁时，相关序列接收 Cancel。已取消的序列不能中途改投另一个目标。

### 原生输入与 Router 之间的类型边界

`lim-input-router` 保留属于自身的轻量拓扑输入类型。

平台 `lim-input` 的完整事件由装配入口投影为 Router 所需字段，完整事件仍保留给识别器。

不要求 Router 引用平台 crate，也不要求多个插件分别复制压力、倾角等完整输入定义。

如果后续确认多个 portable 实现必须共同消费完整 Pointer 类型，才将实际共享的原语移入现有 portable 输入模块。

---

## 5.4 Snapshot 借用规则

```rust
let routed = {
    let snapshot = engine.spatial_snapshot(viewport)?;
    router.route_pointer(event, &snapshot)?
};

// Snapshot 已释放
dispatch(routed, &mut application)?;
```

必须遵守：

- 禁止将 `SpatialSnapshot<'_>` 存入事件队列。
- 禁止 Snapshot 存在期间修改节点或 Slot。
- 缓存 `NodeId`、矩阵、坐标等拥有所有权的数据。
- 对同一批无结构修改的事件可共享一次 Snapshot。
- 只有确实需要重新命中时才同步最新空间状态。

当前 `spatial_snapshot()` 会执行必要的布局、Reactive 求值和空间同步。禁止对 240Hz 的每一个历史采样点无条件重新同步全部空间状态。

---

# 六、Gesture Arena 与识别器

## 6.1 `lim-gestures` 的最小职责

实现 Flutter 已验证的四类能力：

```text
PointerRouter
GestureArenaManager
GestureRecognizer
VelocityTracker
```

不实现 Widget、手势组件树、业务动作系统或滚动逻辑。

```rust
pub struct PointerRouter {
    // pointer -> ordered routes
}

impl PointerRouter {
    pub fn add_route(
        &mut self,
        pointer: PointerId,
        route: RouteId,
    ) -> Result<(), GestureError>;

    pub fn remove_route(
        &mut self,
        pointer: PointerId,
        route: RouteId,
    ) -> Result<(), GestureError>;
}
```

```rust
pub enum GestureDisposition {
    Accepted,
    Rejected,
}

pub struct GestureArenaManager {
    // 每条交互序列拥有独立 arena
}

impl GestureArenaManager {
    pub fn add(
        &mut self,
        pointer: PointerId,
        member: RecognizerId,
    ) -> Result<ArenaEntry, GestureError>;

    pub fn close(&mut self, pointer: PointerId);
    pub fn hold(&mut self, pointer: PointerId);
    pub fn release(&mut self, pointer: PointerId);
    pub fn sweep(&mut self, pointer: PointerId);

    pub fn resolve(
        &mut self,
        entry: ArenaEntry,
        disposition: GestureDisposition,
    ) -> Result<(), GestureError>;
}
```

其中 `RouteId`、`RecognizerId` 为识别器内部世代句柄，避免暴露生命周期不明确的回调地址。

### Arena 规则

严格采用 Flutter 的基本竞争语义：

1. Down 时允许加入。
2. Down 分发完成后 `close`。
3. 第一个明确接受的成员优先。
4. 仅剩一个未拒绝成员时允许获胜。
5. Up 后未裁决则 `sweep`，按照加入顺序裁决。
6. `hold/release` 为双击等延迟识别提供必要能力。
7. Cancel 清理全部成员。
8. 获胜和失败通知最多一次。
9. 分发时移除的 route 立即失效，新注册的 route 从下一次分发开始生效。

### 第一批识别器

| 识别器 | VERRE 使用场景 |
|---|---|
| Tap | 导航、播放按钮 |
| DoubleTap | 图版快速放大 |
| LongPress | 光学放大镜 |
| HorizontalDrag | 导航扫选、分屏棱镜 |
| VerticalDrag | Cinema 分页、Inspector |
| Pan | 放大图片平移 |
| Scale | 双指缩放与旋转 |
| VelocityTracker | 惯性、可打断转场 |

手势阈值允许由接入层提供平台设置，具体业务覆盖由应用决定。

`x < 28dp` 的边缘返回、`p > 0.32` 的转场提交条件、`3.5s` 控制条隐藏均归 VERRE。

### Wheel 单独处理

参考 Flutter `PointerSignalResolver`，同一信号由最先登记的适用处理器消费。[PointerSignalResolver](https://api.flutter.dev/flutter/gestures/PointerSignalResolver-class.html)

嵌套滚动时：

```text
当前最深滚动容器
    ↓ consumed / remainder
父滚动容器
    ↓ remainder
外层应用策略
```

剩余量交接在应用装配代码完成，不让 `lim-gestures` 引用 `lim-scroll`。

---

# 七、Text Input / IME 完整契约

这是 Input 体系中必须首先实现真实原生接入的部分。

## 7.1 Flutter 对标关系

| Flutter | LIM |
|---|---|
| `TextInput` | 当前 View 的输入连接管理 |
| `TextInputConnection` | 编辑会话句柄 |
| `TextInputClient` | 全量编辑状态接收端 |
| `DeltaTextInputClient` | 增量编辑事务接收端 |
| `TextEditingValue` | 文本、选择区、组合区 |
| `TextInputConfiguration` | 原生输入法配置 |
| `TextInputAction` | Done、Search、Next 等动作 |
| `TextInputPlugin` | 各平台真实输入实现 |
| `setEditableSizeAndTransform` | 编辑区域和坐标变换同步 |

参考 [TextInput](https://api.flutter.dev/flutter/services/TextInput-class.html)、[TextInputConnection](https://api.flutter.dev/flutter/services/TextInputConnection-class.html)、[DeltaTextInputClient](https://api.flutter.dev/flutter/services/DeltaTextInputClient-mixin.html)。

## 7.2 编辑数据模型

### 统一使用 UTF-16 code unit 偏移

macOS `NSRange`、Android Java 字符串、Web DOM selection、QuickJS 字符串均与 UTF-16 偏移密切相关。

公共编辑协议统一采用 UTF-16 code unit 索引。

```rust
pub struct TextRange {
    pub start: u32,
    pub end: u32,
}

pub enum TextAffinity {
    Upstream,
    Downstream,
}

pub struct TextSelection {
    pub base: u32,
    pub extent: u32,
    pub affinity: TextAffinity,
    pub directional: bool,
}

pub struct TextEditingValue {
    pub text: String,
    pub selection: Option<TextSelection>,
    pub composing: Option<TextRange>,
}
```

规则：

- `TextRange` 为半开区间。
- Selection 保留 base 与 extent 的方向。
- `None` 表示无有效选择区或组合区。
- `Some(start == end)` 表示合法折叠位置。
- UTF-16 偏移不得当作 Rust `String` 字节索引。
- 转换到 UTF-8 时校验代理对边界。
- 用户可见字符删除、光标移动由文本编辑器结合 grapheme cluster 规则处理。
- 保留平台 `deleteSurroundingText` 与 `deleteSurroundingTextInCodePoints` 的语义区别。

如果需要完整保留平台暂时出现的未配对 UTF-16 代理项，应将编辑缓冲存储换为 `Vec<u16>`，禁止通过有损转换悄悄替换字符。

### 编辑增量

```rust
pub enum TextEditingDelta {
    Replace {
        range: TextRange,
        text: String,
        selection: Option<TextSelection>,
        composing: Option<TextRange>,
    },
    NonTextUpdate {
        selection: Option<TextSelection>,
        composing: Option<TextRange>,
    },
}

pub struct EditingBatch {
    pub connection: ConnectionId,
    pub base_revision: u64,
    pub revision: u64,
    pub deltas: Vec<TextEditingDelta>,
}
```

`Replace` 原语覆盖：

- 插入。
- 删除。
- 替换。
- 更新组合文本。
- 提交候选词。

每条 Delta 使用上一条 Delta 执行后的文本坐标。批次必须整体校验并原子应用。

这保留了 Flutter Delta 模型需要的全部编辑信息，同时可以使用 revision 验证基线，避免每个增量都重复复制全文。

---

## 7.3 输入配置

```rust
pub enum TextInputType {
    Text,
    Multiline,
    Number {
        signed: bool,
        decimal: bool,
    },
    Phone,
    EmailAddress,
    Url,
    DateTime,
    VisiblePassword,
    Name,
    StreetAddress,
    None,
}

pub enum TextInputAction {
    Unspecified,
    None,
    Done,
    Go,
    Search,
    Send,
    Next,
    Previous,
    Continue,
    Join,
    Route,
    EmergencyCall,
    Newline,
}
```

```rust
pub struct TextInputConfiguration {
    pub input_type: TextInputType,
    pub action: TextInputAction,

    pub obscure_text: bool,
    pub read_only: bool,

    pub autocorrect: bool,
    pub enable_suggestions: bool,
    pub capitalization: TextCapitalization,

    pub appearance: KeyboardAppearance,
    pub autofill: Option<AutofillConfiguration>,

    pub enable_delta_model: bool,
}
```

不支持的平台选项通过能力查询或显式 `Unsupported` 表达。不能伪造键盘支持，也不能在插件中预置 VERRE 搜索框的输入行为。

---

## 7.4 输入连接与客户端

```rust
pub struct ConnectionId {
    pub view: ViewToken,
    pub serial: u64,
}

pub struct TextInputConnection {
    id: ConnectionId,
}
```

```rust
impl TextInput {
    pub fn attach(
        &mut self,
        config: TextInputConfiguration,
        initial: TextEditingValue,
    ) -> Result<TextInputConnection, TextInputError>;
}
```

```rust
impl TextInputConnection {
    pub fn show(&self) -> Result<(), TextInputError>;

    pub fn hide(&self) -> Result<(), TextInputError>;

    pub fn set_editing_state(
        &self,
        revision: u64,
        value: &TextEditingValue,
    ) -> Result<(), TextInputError>;

    pub fn update_config(
        &self,
        config: &TextInputConfiguration,
    ) -> Result<(), TextInputError>;

    pub fn set_editable_size_and_transform(
        &self,
        size: [f32; 2],
        transform: [f32; 16],
    ) -> Result<(), TextInputError>;

    pub fn set_caret_rect(
        &self,
        rect: Rect,
    ) -> Result<(), TextInputError>;

    pub fn set_composing_rect(
        &self,
        rect: Option<Rect>,
    ) -> Result<(), TextInputError>;

    pub fn set_selection_rects(
        &self,
        rects: &[SelectionRect],
    ) -> Result<(), TextInputError>;

    pub fn close(self) -> Result<(), TextInputError>;
}
```

这里的 `Rect` 使用逻辑坐标。变换矩阵采用明确约定的列主序 4×4，可无损承载 LIM 的二维透视矩阵。

```rust
pub trait TextInputClient {
    fn update_editing_value(
        &mut self,
        id: ConnectionId,
        revision: u64,
        value: TextEditingValue,
    ) -> Result<(), TextInputError>;

    fn perform_action(
        &mut self,
        id: ConnectionId,
        action: TextInputAction,
    ) -> Result<(), TextInputError>;

    fn connection_closed(&mut self, id: ConnectionId);
}

pub trait DeltaTextInputClient: TextInputClient {
    fn update_editing_value_with_deltas(
        &mut self,
        batch: EditingBatch,
    ) -> Result<(), TextInputError>;
}
```

这些是具体能力的行为契约，不引入通用 Plugin trait。

### 必须冻结的生命周期

```text
Detached
   │ attach
   ▼
Attached ◄─────────────┐
   │ show              │ hide
   ▼                   │
Visible ────────────────┘
   │
   │ close / blur / view destroyed
   ▼
Closed
```

- 每个 View 同一时刻只有一个活跃输入连接。
- 此处的 View 仍受平台实际键盘焦点约束。
- `hide()` 不等价于销毁编辑连接。
- 重新 attach 会使旧连接失效。
- 迟到的旧连接消息不得写入新编辑器。
- revision 冲突返回明确的 `OutOfSync`，通过全量状态重新同步。
- 平台回传编辑状态后，未发生应用修正时不重复回写，以免触发 IME 回声循环。
- 组合期间避免应用未经明确编辑操作反复改写 composing。
- 连接关闭时明确区分提交组合、取消组合和平台已经完成处理的情况。

---

## 7.5 必须存在的平台编辑镜像

原生输入法包含大量同步查询。

例如：

```text
IME 查询当前 selection
IME 查询光标前后文本
IME 查询组合区域
IME 请求候选框定位
IME 查询指定字符的位置
```

这些操作不能等待 Vue 更新或 GPU 帧完成。

因此每个平台的 `TextInputPlugin` 应维护当前连接的原生编辑镜像：

```rust
struct EditingMirror {
    connection: ConnectionId,
    revision: u64,
    value: TextEditingValue,
    geometry: EditableGeometry,
}
```

平台同步查询直接读取镜像。编辑命令先以有序事务更新镜像，然后通知 Engine Owner。

镜像仅服务于输入法协议，不包含 Widget、布局树或业务文本组件。

---

## 7.6 macOS 实现

真实接入点：

```objc
@interface LimView : NSView <NSTextInputClient>
@end
```

最小实现面：

| AppKit 方法 | LIM 行为 |
|---|---|
| `acceptsFirstResponder` | 接受系统焦点 |
| `keyDown:` | 硬件键处理与 `interpretKeyEvents:` 协调 |
| `insertText:replacementRange:` | 提交文本替换事务 |
| `setMarkedText:selectedRange:replacementRange:` | 更新 composing 和相对选择区 |
| `unmarkText` | 结束组合 |
| `hasMarkedText` | 查询组合状态 |
| `markedRange` | 返回 UTF-16 范围 |
| `selectedRange` | 返回当前 selection |
| `attributedSubstringForProposedRange:actualRange:` | 同步返回指定文本 |
| `firstRectForCharacterRange:actualRange:` | 候选窗口定位 |
| `characterIndexForPoint:` | 屏幕坐标到文本位置 |
| `validAttributesForMarkedText` | 声明实际支持的属性 |
| `doCommandBySelector:` | 转交编辑器命令 |

特别注意：

- `NSNotFound` 的 replacementRange 依照原生 marked text / selection 语义处理。
- `selectedRange` 在 `setMarkedText` 中是相对 marked text 的范围。
- 候选窗矩形必须经过编辑器局部坐标、View、Window、Screen 的完整转换。
- 处理 AppKit 的 flipped coordinate 差异。
- 中文拼音、日文转换、死键、Emoji 面板均经过真实 AppKit 输入系统。

参考 [NSTextInputClient](https://developer.apple.com/documentation/appkit/nstextinputclient) 与 [Flutter macOS TextInputPlugin 实现](https://github.com/flutter/flutter/blob/master/engine/src/flutter/shell/platform/darwin/macos/framework/Source/FlutterTextInputPlugin.mm)。

---

## 7.7 Android 实现

由真实 Android View 实现：

```kotlin
override fun onCheckIsTextEditor(): Boolean

override fun onCreateInputConnection(
    outAttrs: EditorInfo
): InputConnection?
```

建议基于 `BaseInputConnection` 和原生 `Editable`，补齐下面的可观察行为。

| 方法族 | 必须支持 |
|---|---|
| Composing | `setComposingText`、`setComposingRegion`、`finishComposingText` |
| Editing | `commitText`、`setSelection` |
| Delete | `deleteSurroundingText`、`deleteSurroundingTextInCodePoints` |
| Query | `getTextBeforeCursor`、`getTextAfterCursor`、`getSelectedText`、`getExtractedText` |
| Batch | `beginBatchEdit`、`endBatchEdit` |
| Action | `performEditorAction`、`sendKeyEvent` |
| Geometry | `requestCursorUpdates`、`CursorAnchorInfo` |
| Lifecycle | `closeConnection`、`restartInput`、`updateSelection` |

关键规定：

- `newCursorPosition` 严格遵循 Android API 的相对定位语义。
- 支持嵌套 BatchEdit，最外层结束后再发送编辑事务。
- 文本更新优先 `updateSelection`，只有确实需要重启编辑连接时使用 `restartInput`。
- `InputConnection` 调用必须在约定的 Android Looper 上串行处理。
- 软键盘显示隐藏通过 `InputMethodManager` 或 WindowInsetsController。
- 键盘遮挡通过真实 WindowInsets 通知 Host。

参考 [Android InputConnection](https://developer.android.com/reference/android/view/inputmethod/InputConnection) 与 [Flutter Android TextInputPlugin](https://api.flutter.dev/javadoc/io/flutter/plugin/editing/TextInputPlugin.html)。

---

## 7.8 Web 实现

允许在 Web Embedder 内使用真实 DOM 原生输入元素。

```text
HTMLCanvasElement       LIM 绘制目标
HTMLTextAreaElement     原生 IME 编辑代理
HTMLInputElement        特定输入模式需要时使用
```

这项原生接入必须完全封闭在 Web 平台实现中。

```text
允许
  Web Embedder 内部创建 textarea
  设置 inputmode / autocomplete
  focus / selectionStart / selectionEnd
  定位编辑代理

禁止
  向 QuickJS 暴露 document
  向 Vue 暴露 DOM Node
  模拟 HTMLElement
  通过 CSS 管理 LIM 布局
```

事件处理：

- `beforeinput`
- `input`
- `compositionstart`
- `compositionupdate`
- `compositionend`
- `selectionchange`
- `keydown` / `keyup`
- `focus` / `blur`

隐藏代理不能采用导致无法获取真实输入焦点的方式，例如直接 `display:none`。

需要保留候选窗正确位置，并处理移动浏览器对用户激活、聚焦和软键盘弹出的限制。

`beforeinput` 对 IME 等编辑行为可能不可取消，最终必须依据 `input` 后的真实值和 selection 对账。`EditContext` 可以作为能力探测后的优化路径，目前不能作为唯一实现。[MDN beforeinput](https://developer.mozilla.org/en-US/docs/Web/API/Element/beforeinput_event) [MDN EditContext](https://developer.mozilla.org/en-US/docs/Web/API/EditContext)

---

## 7.9 IME 与 `lim-text` 的组合

```text
TextInputPlugin
      │ 编辑事务
      ▼
应用编辑器状态
      │
      ├──► lim-text / SkParagraph
      │       ├─ glyph position
      │       ├─ selection boxes
      │       └─ line metrics
      │
      └──► 更新输入法 geometry
```

候选框更新应在以下任一状态改变后执行：

- selection。
- composing。
- 文本重新排版。
- 滚动。
- 节点 transform。
- Portal 锚点。
- View 尺寸与 DPR。

`SpatialSnapshot::world_matrix()` 提供节点到视口的变换。

`lim-input` 不直接依赖 `lim-text`，应用编辑器将需要的文本几何与坐标变换组合后传入连接。

---

# 八、Hardware Keyboard

## 8.1 事件模型

完全采用 Flutter 的 Physical / Logical 双重身份。

```rust
pub struct PhysicalKeyboardKey(pub u32);
pub struct LogicalKeyboardKey(pub u64);

pub enum KeyEventType {
    Down,
    Repeat,
    Up,
}

pub struct KeyEvent {
    pub timestamp_ns: u64,
    pub device: u64,
    pub physical: PhysicalKeyboardKey,
    pub logical: LogicalKeyboardKey,
    pub kind: KeyEventType,
    pub character: Option<String>,
    pub synthesized: bool,
}
```

- Physical 使用 USB HID Usage Page + Usage ID 语义。
- Logical 表示键盘布局下的逻辑键、命名功能键或 Unicode 键。
- 未知平台按键保留独立的原生编码命名空间，禁止全部映射到相同的 Unknown ID。
- `character` 可以包含多个 Unicode 标量。
- Shift、Control、Alt、Meta 等保留左右键区别。

## 8.2 HardwareKeyboard 状态表

```rust
pub struct HardwareKeyboard {
    pressed: HashMap<
        (DeviceId, PhysicalKeyboardKey),
        LogicalKeyboardKey,
    >,
    locks: KeyboardLockModes,
}
```

```rust
impl HardwareKeyboard {
    pub fn handle(
        &mut self,
        event: KeyEvent,
    ) -> Result<KeyboardDispatch, KeyboardError>;

    pub fn focus_lost(
        &mut self,
    ) -> Vec<KeyEvent>;

    pub fn synchronize(
        &mut self,
        state: NativeKeyboardState,
    ) -> Result<Vec<KeyEvent>, KeyboardError>;
}
```

Flutter 的核心保证是：

```text
Down → Repeat* → Up
```

同一次按键序列中，Physical 和 Logical 身份保持一致，状态表先更新，再调用接收者。[HardwareKeyboard](https://api.flutter.dev/flutter/services/HardwareKeyboard-class.html)

### 防粘键规则

| 情况 | 处理 |
|---|---|
| 正常 Down | 记录 Physical → Logical |
| 原生 Repeat | 对应已按下键继续发送 Repeat |
| 布局切换后 Up | 使用最初 Down 的 Logical |
| 窗口失焦 | 对仍按下的键生成 synthesized Up |
| 设备断开 | 清除该设备的全部按键 |
| 恢复焦点 | 按平台可获得的真实状态同步 |
| 缺失 Down 的 Up | 显式诊断，并按定义进行状态修复 |
| CapsLock 等锁定键 | 使用独立 lock state |
| 异常重复 Down | 有平台重复依据时规范化，否则报告异常 |

合成事件用于恢复状态，默认不得触发业务快捷键动作。

## 8.3 硬件键与 IME 的消费顺序

```text
原生 Key Event
      │
      ▼
HardwareKeyboard 状态更新
      │
      ▼
焦点对象 / 快捷键处理
      │
      ├─ handled → 结束
      │
      └─ eligible for text input
                   │
                   ▼
           原生 TextInputPlugin
                   │
                   ▼
             编辑事务
```

注意原生平台有自己的事件分发顺序，具体实现必须遵循 AppKit、Android 和浏览器的消费约定。

**禁止根据 `KeyEvent.character` 再拼装一次文字。**

例如，中文输入法选词、死键、Emoji、粘贴、语音输入等都应通过 Text Input 编辑协议进入应用。

VERRE 的 `⌘1–4`、`Space`、`L`、`I`、`C`、`Esc` 由应用快捷键表注册。搜索框编辑期间的快捷键覆盖规则属于 VERRE。

---

# 九、系统原语归属

## 9.1 归属决策

| 能力 | 实现归属 | 原因 |
|---|---|---|
| SafeArea / ViewPadding | `lim-host` | View 几何 |
| ViewInsets | `lim-host` | 窗口遮挡状态 |
| SystemGestureInsets | `lim-host` | 原生窗口系统 |
| DPR / Resize | `lim-host` | Viewport 基础输入 |
| Platform Brightness | `lim-host` 的环境通知 | 窗口环境变化 |
| Reduced Transparency | `lim-host` 的环境通知 | 原生辅助功能偏好 |
| Clipboard | `lim-clipboard` | 独立系统服务 |
| Haptics | `lim-haptics` | 独立硬件能力 |
| Gyroscope | `lim-sensors` | 独立传感器能力 |
| Pointer / Keyboard / IME | `lim-input` | 原生输入系统 |

### Host 环境状态

```rust
pub enum Brightness {
    Light,
    Dark,
}

pub struct PlatformSettings {
    pub brightness: Option<Brightness>,
    pub reduced_transparency: Option<bool>,
    pub reduced_motion: Option<bool>,
}
```

不支持的属性返回 `None`。尤其不得把浏览器不支持 `prefers-reduced-transparency` 解释为用户明确关闭了该设置。

逻辑 SafeArea 可由调用方计算：

```text
padding = max(view_padding - view_insets, 0)
```

原始 `view_padding` 与 `view_insets` 必须同时保留。

### Clipboard

```rust
pub async fn read_text() -> Result<Option<String>, ClipboardError>;

pub async fn write_text(
    text: &str,
) -> Result<(), ClipboardError>;
```

- macOS：`NSPasteboard`。
- Android：`ClipboardManager`。
- Web：`navigator.clipboard`，遵循安全上下文、权限及用户激活约束。

### Haptics

```rust
pub enum HapticFeedback {
    Selection,
    LightImpact,
    MediumImpact,
    HeavyImpact,
}

pub fn perform(
    feedback: HapticFeedback,
) -> Result<(), HapticError>;
```

- macOS：AppKit 对应触觉 API。
- Android：`View.performHapticFeedback` 或必要的振动 API。
- Web：实际支持的 Vibration API，无法表达的反馈返回 `Unsupported`。

禁止 `pbcopy`、`pbpaste`、`curl`、`osascript`、`adb shell` 等子进程充当运行时系统服务。

---

# 十、`lim-scroll` 架构审计与整改

## 10.1 总体结论

**保留现有 crate，不推倒重写。**

当前默认配置实际为：

```rust
ScrollConfig {
    axes: ScrollAxes::Vertical,
    overscroll: OverscrollBehavior::Clamp,
    physics: ScrollPhysics::None,
}
```

不存在默认弹簧、默认惯性或默认 PageSnap。

现有 `sync_slot()` 只调用：

```rust
engine.set_slot(slot, self.offset)
```

符合 LIM 的零布局、零重编译原则。

`lim-scroll` 作为滚动能力插件，可以存在显式选择的滚动物理。需要处理的是最小偏移原语与可选求解器的边界，以及当前真实存在的状态缺陷。

## 10.2 已确认的状态问题

源文件：[lim-scroll/src/lib.rs](plugins/portable/lim-scroll/src/lib.rs)

| 优先级 | 位置 | 问题 | 整改 |
|---|---|---|---|
| P0 | `set_config`，约 227 行 | 切换轴或物理策略后未清除旧 velocity、target | 原子更新全部相关状态 |
| P0 | `step_sub`，约 529 行 | 显式弹簧目标分支没有执行 Clamp 约束 | 禁用轴永远归零，硬边界模式不得越界 |
| P0 | `drag_by`，约 408 行 | 已越界后反向拖动时可能重复乘 resistance | 对越界新增部分施加阻力 |
| P0 | `apply_wheel_with_remainder`，约 363 行 | Wheel 清理 target 却未清理旧惯性速度 | 明确取消旧运动 |
| P0 | `apply_wheel_with_remainder` | 已越界状态可能产生超过输入量的 consumed | 边界修复与输入消费分离 |
| P1 | `set_bounds`，约 294 行 | 拖动中缩小 bounds 时 Clamp 仍可暂时越界 | 明确处理尺寸修改 |
| P1 | `scroll_to`，约 322 行 | 取消 target 和 velocity 后仍可能保留 dragging | 明确 jump 的抢占语义 |
| P1 | `end_drag` | 非 dragging 时静默返回 | 非法状态显式错误，或明确声明幂等 |
| P1 | `step`，约 516 行 | 最大 240 子步，超过约 2 秒的时间被静默截断 | 明确暂停恢复或跳时契约 |
| P1 | 弹簧求解 | 任意有限正刚度与阻尼不保证 Euler 数值稳定 | 解析解或带稳定性约束的求解器 |

### 一个可直接添加的回归用例

```text
overscroll = Damped { resistance: 0.5, ... }

当前位置 = -20
反向拖动 = +5

合理结果 = -15
当前计算可能得到 = -7.5
```

因为原实现将已经施加过阻力的越界距离再次乘以 resistance，导致回拖速度异常。

另一个明确的问题：

```text
Horizontal → animate_to([300, 0])
          → set_config(Vertical)
          → step(dt)
```

旧 target 仍然可能推动 X 轴。

---

## 10.3 冻结后的最小滚动原语

建议保留 `ScrollState` 名称，内部拆分偏移状态和活动状态。

```rust
pub struct ScrollState {
    axes: ScrollAxes,
    viewport: [f32; 2],
    content: [f32; 2],
    offset: [f32; 2],
    activity: ScrollActivity,
}

enum ScrollActivity {
    Idle,
    Drag,
    Ballistic { velocity: [f32; 2] },
    Driven { /* 显式选择的求解状态 */ },
}
```

```rust
pub struct ScrollDelta {
    pub consumed: [f32; 2],
    pub remainder: [f32; 2],
}
```

```rust
impl ScrollState {
    pub fn set_bounds(
        &mut self,
        viewport: [f32; 2],
        content: [f32; 2],
    ) -> Result<(), ScrollError>;

    pub fn jump_to(
        &mut self,
        offset: [f32; 2],
    ) -> Result<(), ScrollError>;

    pub fn apply_delta(
        &mut self,
        delta: [f32; 2],
    ) -> Result<ScrollDelta, ScrollError>;

    pub fn begin_drag(&mut self);

    pub fn end_drag(
        &mut self,
        velocity: [f32; 2],
    ) -> Result<(), ScrollError>;

    pub fn cancel(&mut self);

    pub fn sync_slot(
        &self,
        engine: &mut UiEngine,
        slot: Slot<[f32; 2]>,
    ) -> Result<bool, ScrollError>;
}
```

原有无需破坏的接口允许继续保留。避免同时暴露一批功能完全相同的新旧方法。

### 求解器处置建议

```text
lim-scroll/
  offset.rs
  activity.rs
  inertia.rs       # 可选
  overscroll.rs    # 可选
  snap.rs          # 可选
```

- 默认仅直接偏移与 Clamp。
- 惯性属于可选滚动能力。
- 橡皮筋属于可选滚动能力。
- 分页吸附目标计算可以作为直接可用的可选函数。
- 通用弹簧若被多个能力实际复用，再归入 `lim-motion`，应用入口组合。
- 不因分页吸附默认引入通用动画插件。
- 移除硬编码的 `0.18` 秒分页投影等不可配置策略，或将其作为调用方显式参数。
- 单独处理原生滚动惯性与应用弹道运动。

### 硬验收

对任意合法输入及两轴分别满足：

```text
consumed + remainder = input

Clamp:
    0 ≤ offset ≤ max_offset

Disabled axis:
    offset = velocity = 0
    target 不得继续驱动

Idle:
    无残余 target
    无残余活跃速度
```

同时验证 NaN、Inf、极端 dt、动态缩小内容、切轴、拖动抢占动画、Wheel 抢占惯性和页面尺寸变化。

---

# 十一、`lim-image` 图片管线

## 11.1 最小原语

图片插件负责从编码数据获得可显示的图像资源，保持网络来源独立。

```rust
pub struct DecodeRequest {
    pub data: sk::Data,
    pub target_size: Option<sk::ISize>,
    pub subset: Option<sk::IRect>,
    pub frame_index: usize,
    pub color_space: Option<sk::ColorSpace>,
}

pub struct DecodedImage {
    pub image: sk::Image,
    pub original_size: sk::ISize,
    pub origin: sk::EncodedOrigin,
}
```

```rust
pub fn decode(
    request: DecodeRequest,
) -> Result<DecodedImage, ImageError>;
```

异步封装：

```rust
pub fn submit(
    &self,
    request: DecodeRequest,
) -> Result<DecodeId, ImageError>;

pub fn cancel(
    &self,
    id: DecodeId,
) -> Result<(), ImageError>;

pub fn poll_completed(
    &mut self,
) -> Option<DecodeCompletion>;
```

允许具体平台采用 Worker、线程池或原生解码 API。取消不能保证正在运行的同步 Codec 立即停止，但必须保证取消后的结果不会错误发布。

### 数据流

```text
lim-fetch
   │ bytes
   ▼
装配入口
   │
   ▼
lim-image
   │ CPU raster / decode completion
   ▼
Engine / GPU Owner
   │ upload, cache, set_slot
   ▼
Slot<Option<sk::Image>>
```

不在 `lim-image` 内置 URL 请求客户端。

---

## 11.2 Skia 0.158 原生解码边界

本机源码已核对以下实际公开 API：

```rust
sk::Codec::from_data(...)
codec.info()
codec.origin()
codec.get_scaled_dimensions(...)
codec.valid_subset(...)
codec.get_pixels_with_options(...)
codec.get_image(...)
codec.get_frame_count()
codec.get_frame_info(...)
```

以及：

```rust
sk::images::deferred_from_encoded_data(...)
sk::images::raster_from_data(...)
```

[Skia 0.158 Codec 源码](https://github.com/rust-skia/rust-skia/blob/0.158.0/skia-safe/src/codec/_codec.rs)

### 关键限制

| 能力 | 工程处理 |
|---|---|
| JPEG | 显式选择 `jpeg` feature |
| PNG | 使用实际构建包含的原生解码器 |
| WebP | 显式启用 `webp-decode` |
| GIF | 按帧信息和前序帧依赖解码 |
| AVIF | 逐端验证，必要时独立平台解码后端 |
| JPEG XL | 独立可选解码能力，不能假定默认支持 |
| EXIF Orientation | 明确编码坐标与显示坐标，避免双重旋转 |
| 任意局部解码 | 必须经 `valid_subset` 和实际 Codec 验证 |
| 增量解码 | 仅对真实支持的格式启用 |

特别注意：

1. `Image::from_encoded` 或 deferred image 可能将实际解码延迟到绘制阶段。
2. 若目标是后台解码，必须验证像素已经实际物化。
3. `Codec::get_image` 的接口说明包含方向转换语义。
4. `get_pixels_with_options` 要求目标缓冲区大小严格正确，应先做溢出及字节数检查。
5. 当前 Codec 的 subset 文档明确提示支持范围有限，不能承诺任意 JPEG、AVIF、JXL 都可原生按瓦片解码。

VERRE 的 8K 瓦片需求应优先采用服务器切片或明确支持随机区域解码的后端。

---

## 11.3 缓存边界

```text
Encoded Cache
    属于调用方或独立 HTTP 缓存

Decoded Raster Cache
    属于 lim-image

GPU Texture Cache
    属于 GPU Owner 或对应平台图片后端
```

建议缓存键：

```rust
pub struct ImageCacheKey {
    pub source: ContentId,
    pub revision: u64,
    pub target_size: Option<[u32; 2]>,
    pub subset: Option<[i32; 4]>,
    pub frame_index: u32,
    pub color_variant: ColorVariant,
}
```

GPU 缓存额外包含：

```text
ContextIdentity
GpuGeneration
TextureFormat
Mipmapped
```

缓存策略：

- 按字节预算管理。
- 同一请求允许共享执行。
- 取消单个消费者不能取消仍被其他消费者需要的任务。
- 淘汰缓存引用不代表正在被 Slot 或 GPU 使用的图像已释放。
- GPU Context Lost 只清除相应 GPU 缓存。
- CPU 原始数据或光栅资源根据实际缓存策略保留。

### VERRE 的渐进上屏

```text
T0: ThumbHash / 占位色
T1: 视口分辨率解码
T2: 高清瓦片按需加载
```

ThumbHash、240ms 显影、预加载距离、图片优先级和卡片池复用都由 VERRE 组合。

每个异步任务必须携带内容 revision 或绑定世代，避免虚拟列表复用节点后旧图片覆盖新图片。

---

# 十二、`lim-video` 与 ExternalTexture 契约

## 12.1 职责切割

```text
lim-video
    媒体时间、播放控制、状态转换、帧选择
    seek 世代、EOS、缓冲状态契约

lim-video-apple
    AVFoundation / VideoToolbox / CoreVideo / Metal

lim-video-android
    MediaCodec / SurfaceTexture / ImageReader / AHardwareBuffer

lim-video-web
    HTMLVideoElement / WebCodecs

应用装配入口
    播放器与画面 Slot、海报、导航、统计之间的连接
```

保留平台播放器直出的能力。使用 `AVPlayer` 或 `HTMLVideoElement` 时，采用平台权威媒体时钟，不再重复运行一个互相竞争的 A/V 同步器。

## 12.2 播放控制契约

时间使用整数时间基准。

```rust
pub struct MediaTime {
    pub value: i64,
    pub timescale: u32,
}

pub enum PlaybackState {
    Idle,
    Opening,
    Ready,
    Playing,
    Paused,
    Buffering,
    Seeking,
    Ended,
    Failed,
    Closed,
}
```

```rust
pub enum MediaCommand {
    Play,
    Pause,
    Seek {
        position: MediaTime,
        mode: SeekMode,
    },
    SetRate(f64),
    SetVolume(f32),
    Close,
}
```

```rust
pub struct FrameInfo {
    pub stream_epoch: u64,
    pub serial: u64,
    pub pts: MediaTime,
    pub duration: Option<MediaTime>,
    pub coded_size: [u32; 2],
    pub display_size: [u32; 2],
    pub color: VideoColorInfo,
}
```

```rust
pub trait VideoOutput {
    type Frame;

    fn acquire_frame(
        &mut self,
        target: MediaTime,
    ) -> Result<Option<Self::Frame>, VideoError>;
}
```

平台后端保留属于自己的具体 Frame 类型，避免在 portable 层建立所有平台纹理句柄的大枚举。

### 生命周期约束

- 新 source 或 seek 创建新的 `stream_epoch`。
- 旧 epoch 的迟到帧立即归还资源。
- 同一 epoch 内的 serial 标识实际内容版本。
- PTS 用于同步，serial 用于身份，两者不可互相代替。
- 播放暂停不必重复发布同一帧。
- 保留反向播放、逐帧、精确 seek 等能力的支持查询。
- `close()` 必须停止生产、断开回调、清理排队帧并启动未完成资源的安全退役。

---

## 12.3 ExternalTexture 接入模式

直接学习 Flutter ExternalTexture：

```text
register
   ↓
mark_frame_available
   ↓
GPU Owner acquire
   ↓
import / sample
   ↓
GPU completion + resource release
   ↓
unregister
```

Flutter 已有对应的外部纹理注册、帧可用通知和注销原语。[ExternalTexture Embedder API](https://github.com/flutter/flutter/blob/master/engine/src/flutter/shell/platform/embedder/embedder.h)

建议在具体平台媒体输出侧提供：

```rust
pub struct ExternalTextureId {
    pub index: u32,
    pub generation: u32,
}

pub struct FrameAvailable {
    pub texture: ExternalTextureId,
    pub stream_epoch: u64,
    pub serial: u64,
}
```

```rust
fn register_texture(
    source: NativeTextureSource,
) -> Result<ExternalTextureId, TextureError>;

fn mark_frame_available(
    frame: FrameAvailable,
) -> Result<(), TextureError>;

fn unregister_texture(
    texture: ExternalTextureId,
) -> Result<(), TextureError>;
```

这是一张专门管理外部纹理生命周期的资源表，禁止演化成通用插件注册中心。

`mark_frame_available` 只通知内容可用并唤醒渲染调度，可合并同一来源的连续通知。

解码线程不得直接调用 `engine.set_slot()`。

---

## 12.4 GPU 外部资源所有权

### 必须冻结的资源状态

```text
Producer owns frame
         │
         │ acquire + producer fence
         ▼
GPU Owner imports frame
         │
         ▼
Skia Image / Shader / Picture 引用
         │
         ▼
GPU submit
         │
         ▼
所有消费者释放 + GPU 完成
         │
         ▼
Release to producer
```

资源至少携带：

```rust
pub struct ExternalFrame<F, S> {
    pub info: FrameInfo,
    pub resource: F,
    pub acquire_sync: S,
}
```

具体平台 Frame 必须对原生资源提供明确的所有权管理。

| 资源 | 原生所有权要求 |
|---|---|
| CVPixelBuffer | 保留引用直到采样安全结束 |
| CVMetalTexture | Metal 导入期间持有对应对象 |
| AHardwareBuffer | acquire/release 成对 |
| AImage | 归还 ImageReader 前确保消费者完成 |
| SurfaceTexture | 所属 GL Context 上更新和采样 |
| WebCodecs VideoFrame | 使用完成或丢弃后 `close()` |
| GPU Texture | 遵守后端共享与同步契约 |

### 关键结论

**`commit_frame()` 不是 GPU 完成通知。**

同理，下面这些条件单独成立时也不足以归还外部纹理：

- `engine.set_slot()` 替换了上一帧。
- Rust 中某个局部 `Image` 变量被 drop。
- 当前帧已经 Present。
- 一个固定的三缓冲周期已经过去。

还可能存在 Reactive 缓存、Skia 延迟命令、其他 Viewport、Picture、GPU 队列等对资源的使用。

### Skia 0.158 的真实缺口

本机源码：

```text
skia-safe-0.158.0/
  src/gpu/ganesh/image_ganesh.rs
```

`gpu::images::borrow_texture_from` 目前公开签名没有 `TextureReleaseProc`，源码仍有补充该参数的 TODO。[对应版本源码](https://github.com/rust-skia/rust-skia/blob/0.158.0/skia-safe/src/gpu/ganesh/image_ganesh.rs)

因此冻结两条合法实现路线：

**路线 A，旗舰零拷贝**

在同版本 rust-skia 绑定层补齐带释放回调的原生纹理借用接口。回调触发后按照平台要求回投资源释放队列，并满足相应 GPU 同步要求。

**路线 B，能力受限的可验证实现**

先将平台帧复制或转换到由应用或 Skia 自己拥有的纹理，再按真实 GPU 完成信号归还输入资源。

路线 B 可以作为首轮媒体落地路径，但必须在能力报告中标注存在拷贝。

禁止使用不受约束的裸纹理指针加 `Image` 包装，随后提前归还解码缓冲。

---

## 12.5 `unique_id` 与内容失效协议

当前内核 [slots.rs](crates/lim-ui-core/src/slots.rs) 的实际判等逻辑：

```rust
a.as_ref().map(sk::Image::unique_id)
    == b.as_ref().map(sk::Image::unique_id)
```

因此：

```rust
engine.set_slot(video_slot, Some(image))?
```

当 ID 相同时返回 `false`，不会标记订阅者。

必须区分以下情况。

### 情况 A：同一内容重复展示

```text
stream_epoch 相同
serial 相同
image 相同
```

无需更新。24fps 视频在 120Hz 显示器上的重复刷新应走此路径。

### 情况 B：内容发生改变

优先使用新的、符合 Skia 不可变图像契约的 `sk::Image` 身份。

```rust
if frame.serial != last_serial {
    let image = import_immutable_frame(frame)?;
    let changed = engine.set_slot(slot, Some(image))?;

    if !changed {
        return Err(VideoError::UnexpectedImageIdentity);
    }
}
```

### 情况 C：平台必须复用同一纹理名称

例如 Android `SurfaceTexture` 使用同一 GL texture name。

**纹理名称相同，不表示可以修改一个仍被 Skia 当作不可变资源使用的 Image。**

处理次序：

1. 验证外部纹理可变性与采样契约。
2. 同步生产者和消费者。
3. 必要时重新导入新的 Image 身份，或复制到独立纹理。
4. 如果采用合法的实时 `NativeDraw`，在内容改变时调用：

```rust
engine.invalidate_node_visual(node, false)?;
```

对于多个消费节点，需要分别失效。

还必须注意，`invalidate_node_visual()` 只标记节点绘制状态，**不会自动重新求值依赖未变化 Image Slot 的 Reactive 缓存**。

如果图像被用于构建缓存 Shader 或 Picture，应重新发布独立 Image 身份，或通过显式版本依赖触发合法的资源重建。

不建议第一阶段向 Core 增加 `force_set_slot()`。它无法解决外部资源本身的不可变性和 GPU 同步问题。

---

## 12.6 三端视频实现

### macOS

```text
AVPlayerItemVideoOutput
    或 VTDecompressionSession
               ↓
          CVPixelBuffer
               ↓
       CVMetalTextureCache
               ↓
           MTLTexture
               ↓
         Skia GPU Image
```

- AVPlayer 路径优先复用系统播放、解复用和音频时钟。
- VideoToolbox 路径用于需要精确帧控制的场景。
- NV12、P010 等多平面格式保留色彩矩阵与范围元数据。
- 实际后端不支持直接采样时，显式增加 GPU 色彩转换步骤。
- 通过 Metal CommandBuffer completion 或对应同步机制安全退役资源。

参考 [AVPlayerItemVideoOutput](https://developer.apple.com/documentation/avfoundation/avplayeritemvideooutput)。

### Android

提供两条独立实现路径。

```text
GLES:
MediaCodec
  → Surface
  → SurfaceTexture
  → GL_TEXTURE_EXTERNAL_OES
  → Skia 兼容导入或 GPU 转换

Vulkan:
MediaCodec
  → ImageReader
  → AHardwareBuffer
  → Vulkan external memory
  → VkImage / YCbCr conversion
  → Skia 兼容导入或 GPU 转换
```

- `SurfaceTexture.updateTexImage()` 必须在拥有对应 GL Context 的线程执行。
- 每次更新后重新获取 transform matrix 和时间戳。
- `GL_TEXTURE_EXTERNAL_OES` 不能直接当普通 `GL_TEXTURE_2D` 使用。
- AHardwareBuffer 的格式、usage、同步 fence 和 Vulkan 扩展逐设备验证。
- 受保护媒体需要单独声明能力限制，不能默认支持抽帧或 SkSL 分析。

参考 [SurfaceTexture](https://developer.android.com/reference/android/graphics/SurfaceTexture) 与 [AHardwareBuffer](https://developer.android.com/ndk/reference/group/a-hardware-buffer)。

### Web

```text
HTMLVideoElement / WebCodecs VideoFrame
                ↓
      WebGL2 texImage2D / texSubImage2D
                或
      WebGPU copyExternalImageToTexture
                ↓
             GPU Image
```

- HTMLVideoElement 由平台插件内部持有。
- WebCodecs 需要实际的媒体解复用支持。
- 处理跨源视频的 CORS 与画布污染限制。
- WebGL/WebGPU 的导入路径不能一概宣称物理零拷贝。
- `VideoFrame` 在使用完成或丢帧后及时关闭。
- 浏览器自动播放限制必须显式反映到 `Play` 的结果。

参考 [WebCodecs](https://developer.mozilla.org/en-US/docs/Web/API/WebCodecs_API/Using_the_WebCodecs_API) 和 [VideoFrame.close](https://developer.mozilla.org/en-US/docs/Web/API/VideoFrame/close)。

---

# 十三、音频频谱与 RGB Parade

## 13.1 从主播放器剥离分析算法

VERRE 对音频 FFT 和图像统计有明确需求，但标准播放器不应默认执行这些工作。

建议：

```text
lim-video
    ├─ 可选 PCM tap
    └─ 可选 Frame tap

装配入口
    ├─ PCM → 频谱算法
    └─ 缩略图 / GPU 输入 → RGB 统计算法
```

初期可以直接在 VERRE 的原生装配模块中实现，确认跨项目复用价值后再落地 `lim-media-analysis`。

```rust
pub struct PcmBlock<'a> {
    pub pts: MediaTime,
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: &'a [f32],
}
```

```rust
pub fn spectrum_32(
    input: PcmBlock<'_>,
    output: &mut [f32; 32],
) -> Result<(), AnalysisError>;
```

PCM 应使用有界缓冲供后台分析，音频实时回调禁止阻塞等待 FFT 或引擎。

输出：

```rust
[Slot<[f32; 4]>; 8]
```

由应用一次性创建并连接到 Shader C。

### RGB Parade

建议区分两类统计。

```rust
pub struct RgbSummary {
    pub columns: [[ChannelSummary; 3]; 64],
}
```

```rust
pub struct RgbHistogram {
    pub columns: u32,
    pub bins: u32,
    pub counts: Vec<u32>,
}
```

规格书的 `64×3 RGBA16F` 纹理只有每列每通道四个标量，可以表达最小值、最大值、均值、分位数等摘要。

**它无法无损表达完整的亮度分布直方图。**

因此：

- 若目标是示波器轮廓，保留 `64×3`。
- 若目标是真实 RGB Parade 密度显示，建议 `64×64` 或 `64×128`，RGB 通道分别承载三色统计。

曝光调整后的示波器必须使用与画面一致的色彩转换阶段。

不能使用调整前的统计结果冒充调整后的亮度分布。

平台无法提供 PCM tap 或受保护内容采样时，应返回明确的能力缺失。

---

# 十四、`lim-fetch` 网络基础设施

## 14.1 最小公开原语

```rust
pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<Header>,
    pub body: Option<RequestBody>,
    pub range: Option<ByteRange>,
    pub timeout: Option<Duration>,
    pub redirect: RedirectPolicy,
}
```

```rust
pub enum ByteRange {
    From(u64),
    Inclusive { start: u64, end: u64 },
    Suffix(u64),
}

pub struct ResponseHead {
    pub status: u16,
    pub headers: Vec<Header>,
    pub final_url: String,
    pub content_length: Option<u64>,
}
```

```rust
pub struct FetchHandle {
    // 请求身份和取消权
}

impl FetchHandle {
    pub fn cancel(&self);

    pub async fn response_head(
        &mut self,
    ) -> Result<ResponseHead, FetchError>;

    pub async fn next_chunk(
        &mut self,
    ) -> Result<Option<ByteChunk>, FetchError>;
}
```

```rust
pub fn fetch(request: Request)
    -> Result<FetchHandle, FetchError>;
```

使用标准 `Future` 实现即可，不强制整个项目接入 Tokio。

`ByteChunk` 使用拥有所有权的不可变数据，例如 `Arc<[u8]>`。

禁止把指向原生临时接收缓冲的切片跨线程或跨 Promise 保留。

## 14.2 流式生命周期

```text
Created
  ↓
AwaitingHeaders
  ↓
Streaming
  ├── Completed
  ├── Cancelled
  └── Failed
```

要求：

- Headers 最多发布一次。
- Chunk 按序交付。
- 终止最多一次。
- Cancel 幂等。
- 有界内存。
- 消费者较慢时具有明确背压或暂停机制。
- 取消后停止向调用方发布新内容。
- HTTP 404/500 是有效 HTTP 响应，由调用方决定业务处理。
- DNS、TLS、连接失败、超时、CORS 等属于传输错误。

## 14.3 Range 契约

```text
Range: bytes=1024-2047
```

| 服务端响应 | 行为 |
|---|---|
| 206 | 校验 `Content-Range` 与实际载荷 |
| 200 | 保留实际全文响应，报告 Range 未被满足 |
| 416 | 保留状态及服务端提供的资源长度 |
| Range 不匹配 | 返回协议错误 |
| ETag 变化 | 不得与旧缓存分片拼接 |

多片缓存建议结合 `ETag`、`If-Range` 或等价资源版本。

同时处理编码表示与解压后字节偏移不同的问题。浏览器不能任意设置所有 HTTP 请求头，因此 Web 分片下载应由服务端提供可验证的字节表示与 CORS 暴露头。

参考 [RFC 9110 Range Requests](https://www.rfc-editor.org/rfc/rfc9110.html#name-range-requests)。

## 14.4 三端网络实现

| 平台 | 首选实现 | 取消 | 流式 |
|---|---|---|---|
| macOS | `NSURLSession` | `URLSessionTask.cancel()` | DataDelegate |
| Android | OkHttp | `Call.cancel()` | `ResponseBody` |
| Android 轻量备选 | `HttpURLConnection` | disconnect + 关闭流 | InputStream |
| Web | 原生 `fetch` | `AbortController` | `ReadableStream` |

macOS 直接使用 [URLSession](https://developer.apple.com/documentation/foundation/urlsession)。Web 使用浏览器 [Fetch API](https://developer.mozilla.org/en-US/docs/Web/API/Fetch_API/Using_Fetch)。

### 工程决策

- 默认不引入 OpenSSL。
- 原生网络栈负责 TLS、证书信任和连接复用。
- HTTP/2、HTTP/3 能力按实际平台和协商结果报告。
- 不承诺所有 Android 网络后端默认具有 HTTP/3。
- Web 不将浏览器 `fetch` 补丁注入 QuickJS 全局。
- 需要额外纯 Rust 网络后端时可独立评估 rustls，不能默认重复编入原生网络产物。

HTTP 磁盘缓存可以作为显式可选能力，首版允许调用系统原生缓存。图片 LRU、视频分片缓存和 JSON 解析不属于基础 Fetch 接口。

---

# 十五、`lim-host` 与精确帧协议

## 15.1 当前内核帧契约

本机 [engine.rs](crates/lim-ui-core/src/engine.rs) 已实现：

```rust
UiEngine::prepare_frame(...)
PreparedFrame::logical_damage()
PreparedFrame::viewport_size()
PreparedFrame::dpr()
PreparedFrame::spatial()
PreparedFrame::replay_frame(...)
PreparedFrame::commit_frame()
PreparedFrame::abort_frame()
```

其中 `PreparedFrame<'_>` 独占借用 `&mut UiEngine`。

Host 必须严格遵守这一借用边界。

```text
Vsync
  ↓
更新平台状态 / 消费输入
  ↓
应用结构低频变更
  ↓
Rust 动画 / 滚动 / 媒体 Slot 更新
  ↓
prepare_frame
  ↓
确定实际 repaint
  ↓
replay_frame
  ↓
GPU flush / submit
  ↓
Present 接受
  ├─ 成功 → commit_frame
  └─ 失败 → abort_frame
```

存在多个目标 Surface 时，可对同一 PreparedFrame 多次 replay，最终只提交一次。需要多个目标共同成功时，应由宿主定义主目标和部分成功后的恢复规则。

## 15.2 帧调度签名

```rust
pub struct HostFrameStats {
    pub logical_damage: Damage,
    pub repaint_area_px: u64,
    pub surface_generation: u64,
    pub present_serial: u64,
}
```

```rust
pub fn draw_frame(
    engine: &mut UiEngine,
    viewport: ViewportId,
    surface: &mut PlatformSurface,
) -> Result<HostFrameStats, HostError>;
```

参考伪代码：

```rust
let frame = engine.prepare_frame(viewport)?;

let damage = frame.logical_damage();
let size = frame.viewport_size();
let dpr = frame.dpr();

let mut target = surface.acquire()?;

let repaint = history.repair_region(
    &target,
    damage,
    size,
    dpr,
)?;

let result = (|| {
    frame.replay_frame(
        target.canvas(),
        ReplayRequest {
            repaint: repaint.as_region(),
            background: Background::Clear(background),
        },
    )?;

    target.flush_and_submit()?;
    target.present()?;

    Ok::<_, HostError>(())
})();

match result {
    Ok(()) => {
        frame.commit_frame();
        history.record_present(target.identity(), damage);
    }
    Err(error) => {
        surface.invalidate_target(target.identity());
        frame.abort_frame();
        return Err(error);
    }
}
```

以上是生命周期草案，实际实现必须处理 Surface 借用、失败后的 acquire 资源归还、GPU 异步失败及平台释放要求。

### 关键细节

1. `prepare_frame()` 失败时不产生可提交帧。
2. `replay_frame()` 失败可能已经污染 Surface。
3. GPU Submit 和 Present 失败同样需要按受影响目标作废内容。
4. `commit_frame` 只在宿主能够确认本次呈现已被平台接受时调用。
5. Metal、Web 等异步呈现路径不要求同步阻塞等待屏幕实际扫描输出。
6. 后续收到异步 GPU 失败时必须清除相关缓冲历史，重新全量恢复。
7. `Damage::Empty` 时若无需重新展示，可跳过 Surface 获取与 Present。确认内容等价时允许仅提交引擎基线，不推进交换链历史。
8. Surface 已失效时，即便逻辑 Damage 为空，也不能跳过必要的全量重建。

---

## 15.3 多缓冲 `buffer_age` 损伤环

必须区分：

```text
Dₙ    本帧相对上一提交帧的内容变化
Rₙ    被获取缓冲恢复到当前状态所需的区域
Wₙ    实际重放写入的区域
```

当前内核的 `Damage` 是：

```rust
pub enum Damage {
    Empty,
    Rect(sk::Rect),
    Full,
}
```

它只表达本帧逻辑内容变化，不表示完整缓冲修复区域。

### 正确公式

对于年龄 `a ≥ 1` 的有效缓冲：

\[
R_n = \bigcup_{i=0}^{a-1}D_{n-i}
\]

例如：

| buffer age | 修复范围 |
|---:|---|
| 0 / 未知 | Full |
| 1 | 当前 `Dₙ` |
| 2 | `Dₙ ∪ Dₙ₋₁` |
| 3 | `Dₙ ∪ Dₙ₋₁ ∪ Dₙ₋₂` |
| 超过历史容量 | Full |

```rust
pub struct DamageHistory {
    surface_generation: u64,
    present_serial: u64,
    entries: VecDeque<Damage>,
}
```

使用内核已有：

```rust
damage.to_device_irect(viewport_size, dpr)
```

向外取整，随后构造：

```rust
RepaintRegion::Rects(&device_rects)
```

### 必须遵守的历史管理规则

- 记录每次成功呈现的内容变化 `Dₙ`。
- 不把多缓冲修复区域 `Rₙ` 再写回内容历史。
- 中止帧不推进历史。
- 无 Present 的逻辑空帧不推进交换链年龄。
- Surface 换代、尺寸改变、DPR 改变、Context Lost 后清空历史。
- 单个确定受污染缓冲可以单独失效。
- 无法可靠识别受污染缓冲时，废弃整条可复用历史。

例如：

```text
上一帧 A→B 更新
当前帧 B→C 更新
获取到仍为 A 的缓冲

必须修复 A→B 和 B→C

下一帧历史只记录 B→C
```

EGL 的实际年龄定义参见 [EGL_EXT_buffer_age](https://registry.khronos.org/EGL/extensions/EXT/EGL_EXT_buffer_age.txt)。

---

## 15.4 `Background` 与实际重放行为

当前 [renderer.rs](crates/lim-ui-core/src/renderer.rs) 已经实现：

- 多矩形合并为 Skia Region。
- 单次不重叠重放。
- `Clear` / `Restore` 路径的 Backdrop 采样输入闭包扩展。
- 保留宿主 Canvas CTM。
- 内核内部 DPR 缩放。

因此：

```rust
Background::Clear(color)
```

作为独立应用的默认背景恢复策略最清晰。

```rust
Background::Restored
```

仅允许在 Host 已经提供完整干净背景且覆盖全部相关输入区域时使用。

**禁止先对 Canvas 手工乘 DPR，再交给当前内核。**

**禁止无条件 `reset_matrix()`。**

**禁止将初始 `RepaintRegion` 直接视为最终 GPU 写入区域。** 当前重放器可能为了 Backdrop 自动扩展写入范围。若平台要求提前声明精确 damage，而 Host 无法证明最终写入范围，应保守声明 Full 或采用自持有离屏 Surface 后再合成。

---

# 十六、三端 Host 真实工程方案

## 16.1 macOS Metal

### 首选配置

```toml
skia-safe = {
    version = "0.158",
    default-features = false,
    features = [
        "ganesh",
        "metal",
        "textlayout",
        "embed-icudtl",
        "jpeg",
        "webp-decode",
    ]
}
```

上面的 TOML 为特性组合示意。实际应在 Workspace 统一管理版本，并让选中的平台及插件按需启用各自 feature。

本机 `skia-safe 0.158` 已确认 Metal 必须与 `ganesh` 或 `graphite` 一同选择。[rust-skia 0.158 特性说明](https://github.com/rust-skia/rust-skia/blob/0.158.0/skia-safe/README.md)

### 渲染路径

```text
NSView
  → CAMetalLayer
  → MTLDevice
  → MTLCommandQueue
  → Skia Ganesh DirectContext
  → Surface
  → Present Drawable
```

优先使用：

```rust
gpu::direct_contexts::make_metal(...)
gpu::surfaces::wrap_backend_render_target(...)
```

具体 Metal BackendTexture、BackendRenderTarget 按 0.158 的 mtl 模块构建。

### 关键工程决策

Metal `CAMetalDrawable` 不能直接假定上次展示内容可用，更不能通过 drawable 数量推导 buffer age。

推荐首个可靠实现：

```text
持久离屏 Metal Texture
    ↑ 局部重绘
    ↓ 最终合成 / blit
CAMetalDrawable
```

持久 Surface 由 Host 控制，内容有效时视作 age=1。Drawable 用于最终展示。

该方案保留昂贵绘制和 Backdrop 的局部重绘收益，最终合成仍可能存在整屏带宽开销，需要实测。

直接渲染 Drawable 时，应验证其纹理用法。涉及读取 Drawable、截图或其他纹理访问时正确配置 `framebufferOnly`。[CAMetalLayer.framebufferOnly](https://developer.apple.com/documentation/quartzcore/cametallayer/framebufferonly)

Vsync 按部署版本选择合适的 DisplayLink。回调若位于非 UI 线程，必须回投 Engine Owner，禁止在回调线程直接跨线程操作 AppKit 和 UiEngine。

---

## 16.2 Android

### 本机有效环境

只读检查确认已存在：

```text
aarch64-linux-android

NDK 27.2.12479018
NDK 28.2.13676358
```

建议首选 NDK 28.2，27.2 作为兼容验证。

本机 `skia-bindings 0.158` 的 Android 构建脚本明确使用：

```text
ANDROID_NDK
ndk_api = 26
aarch64 → android26
```

[skia-bindings Android 构建实现](https://github.com/rust-skia/rust-skia/blob/0.158.0/skia-bindings/build_support/platform/android.rs)

因此第一版建议冻结：

```text
ABI           arm64-v8a
minSdk        26
Rust Target   aarch64-linux-android
```

若未来需要更低 API Level，必须单独验证或调整对应 Skia 构建配置。

### Vulkan 主路径

```text
SurfaceView
  → ANativeWindow
  → VkSurfaceKHR
  → VkSwapchainKHR
  → VkImage
  → Skia Ganesh Vulkan Surface
```

实际步骤：

1. 选择物理设备和图形/展示队列。
2. 创建 Swapchain。
3. 获取 image index 与 acquire semaphore。
4. 正确处理 Skia 与 Vulkan 的 image layout。
5. 在对应 image 上重放。
6. Flush 并建立展示等待信号。
7. `vkQueuePresentKHR`。
8. 成功后提交内核帧。
9. 根据 image index 和 present serial 更新内容历史。

`VK_KHR_incremental_present` 可用于提供展示损伤提示，不提供通用 buffer age 保证。[Vulkan incremental present](https://docs.vulkan.org/refpages/latest/refpages/source/VK_KHR_incremental_present.html)

只有能够证明 image 内容保留、布局转换未丢弃像素、相关同步充分时，才允许根据 image index 推导修复区域。

否则使用 Host 自持有离屏 Surface。

### OpenGL ES 路径

```text
SurfaceView
  → EGLDisplay
  → EGLContext
  → EGLSurface
  → Ganesh GL DirectContext
```

支持时使用：

- `EGL_EXT_buffer_age`
- `EGL_KHR_partial_update`
- `EGL_KHR_swap_buffers_with_damage`

必须转换 EGL 损伤坐标与 Skia 视口坐标的原点差异。

`SurfaceTexture` 可用于视频纹理输入。窗口显示采用 `TextureView` 时，其 SurfaceTexture 与视频解码 SurfaceTexture 是不同资源，必须分别管理。

### Android 工程坑点

- Rust、Skia、QuickJS 使用同一 NDK 工具链与 sysroot。
- 正确配置目标 C 编译器、C++ 编译器、`llvm-ar`、Rust linker。
- 不混用系统 clang 与 NDK clang 生成目标对象。
- 当前 Skia 构建脚本包含 `c++_static`、`c++abi` 相关链接处理。
- 优先汇聚到单个应用 JNI `.so`，避免多个相互传递 C++ 对象的共享库各自静态链接不同 C++ runtime。
- 检查最终 APK 内所有原生库的 16KB page size 兼容性，包括预编译依赖。

Android 16KB 页支持应作为实机交付门槛。[Android 16KB page size 指南](https://developer.android.com/guide/practices/page-sizes)

---

## 16.3 Web Emscripten

### 本机有效环境与风险

只读检查确认：

```text
wasm32-unknown-emscripten
/opt/homebrew/bin/emcc
Homebrew Emscripten 7.0.2
```

当前检查环境未看到已设置的 `EMSDK`、`ANDROID_NDK`、`LIBCLANG_PATH`。

本机实际存在：

```text
/opt/homebrew/opt/emscripten/libexec/emcc
/opt/homebrew/opt/emscripten/libexec/cache/sysroot/include
/opt/homebrew/opt/llvm@20/lib/libclang.dylib
```

Emscripten 的 `tools/shared.py` 声明 `EXPECTED_LLVM_VERSION = 24`，而本次发现的 Homebrew libclang 为 20。

这属于明确的前置验证风险，不能据此宣布构建成功或失败。

`skia-bindings 0.158` 的 Emscripten 构建脚本支持直接指向包含 `emcc` 的目录，因此本机首选候选配置为：

```text
EMSDK=/opt/homebrew/opt/emscripten/libexec
```

该脚本同时明确检查 libclang 与 Emscripten LLVM 版本差异。[skia-bindings Emscripten 构建实现](https://github.com/rust-skia/rust-skia/blob/0.158.0/skia-bindings/build_support/platform/emscripten.rs)

### WebGL2 基线路径

```text
Canvas
  → Emscripten WebGL2 Context
  → sk::gpu::interfaces::make_web_gl()
  → Ganesh GL DirectContext
  → 持久 FBO / Texture
  → Canvas
```

第一阶段要求确保：

```text
WebGL 2
SkSL RuntimeEffect
SkParagraph
图片解码
QuickJS
Vue Runtime Core
```

能够在同一个最终 Wasm 产物中完成真实链接和浏览器运行。

### WebGPU 路线

VERRE 的 WebGPU 优先目标保留。

需要明确，`skia-safe 0.158` 的 `wgpu` 采用 Graphite + WebGPU 适配，当前版本标明实验性，并且该配置尚无对应预编译 Skia 二进制缓存。[rust-skia wgpu 说明](https://github.com/rust-skia/rust-skia/blob/0.158.0/skia-safe/README.md)

因此建议：

```text
基线交付：Ganesh + WebGL2
并行验证：Graphite + wgpu / Emscripten WebGPU
验证通过：WebGPU 优先，按能力选择产物
验证失败：保留 WebGL2 正式兼容路径
```

避免默认同时打包两个完整 GPU 后端。

### Wasm 线程与内存

第一阶段建议单线程 Emscripten 主循环，独立 Web Worker 执行确实需要的后台工作。

线程版作为独立产物验证。

启用 pthread 时：

- 编译及链接阶段一致启用线程配置。
- 部署环境满足 SharedArrayBuffer 和跨源隔离要求。
- 禁止主线程同步等待 Worker。
- JS 保存的 Wasm 内存视图在内存增长后必须重新获取。
- 验证 Skia、QuickJS、Rust 标准库使用兼容的线程和异常处理 ABI。

参考 [Rust Emscripten Target](https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-emscripten.html) 和 [Emscripten Pthreads](https://emscripten.org/docs/porting/pthreads.html)。

### Web 局部重绘

默认 Canvas drawing buffer 的历史像素不能未经验证直接复用。

推荐使用自持有的持久 FBO。对 FBO 局部重绘，再合成到最终 Canvas。

`preserveDrawingBuffer` 属于可选择的宿主策略，不能把它当作零成本且跨浏览器一致的保证。

---

## 16.4 GPU Context Lost 与 Surface Lost

必须区分两类事件。

| 事件 | 处理 |
|---|---|
| Surface 被销毁，但 GPU Context 仍然有效 | 重建 Surface、清除缓冲历史 |
| GPU Context / Device 被销毁 | 清理全部相关 GPU 资源并通知内核 |

当前 `UiEngine::on_gpu_context_lost()` 会：

- 递增内部 `gpu_generation`。
- 使 `Dependency::GpuGeneration` 的绑定重新求值。
- 将纹理型 Image Slot 清为 `None`。
- 保留 CPU Raster Image。
- 请求所有 Viewport 全量重绘。

它不会自动重建平台解码器、外部纹理注册、所有静态 Picture 或静态 Paint 里的 GPU 资源。

正确恢复流程：

```text
停止旧 GPU 提交
    ↓
作废旧 Context 的外部资源
    ↓
engine.on_gpu_context_lost()
    ↓
清理 Host / 媒体 / 图片 GPU 缓存
    ↓
重建 Context 和 Surface
    ↓
重新导入可用资源
    ↓
Full repaint
```

Core 当前没有向插件开放独立的 `gpu_generation()` 查询方法。Host 应维护自己的 Context 世代并通知所选后端，Reactive 使用现有 `ResolveCtx::gpu_generation()`。

一个 UiEngine 如服务多个独立 GPU Context，需要明确资源归属。第一阶段建议一个资源共享域对应一个 Engine，避免将不可共享的 GPU Image Slot 直接用于其他 Context。

VERRE 的“两帧无黑屏恢复”应按最后有效海报或可重建 CPU 内容验收。硬件重新初始化和视频重新解码耗时需要单独统计。

---

# 十七、Skia 0.158 三分支 ImageFilter 的关键设计

这是 VERRE 液态玻璃最需要前置验证的部分。

## 17.1 当前版本 API 与规格书存在直接差异

规格书预期：

```rust
runtime_shader(
    builder,
    max_sample_radius,
    &["u_raw", "u_blur", "u_env"],
    &[None, Some(blur), Some(env)],
)
```

实际 `skia-safe 0.158` 的公开接口为：

```rust
pub fn runtime_shader(
    builder: &RuntimeShaderBuilder,
    child_shader_name: impl AsRef<str>,
    input: impl Into<Option<ImageFilter>>,
) -> Option<ImageFilter>;
```

以及：

```rust
pub fn runtime_shader_with_options(
    builder: &RuntimeShaderBuilder,
    sample_radius: f32,
    child_shader_name: impl AsRef<str>,
    input: impl Into<Option<ImageFilter>>,
    restrict_output_to_input_bounds: bool,
) -> Option<ImageFilter>;
```

二者都是单输入。

当前普通 `runtime_shader()` 对应默认采样半径 `0.0`，没有规格书设想的 `None` 可选半径语义。

已经核对对应 Skia `m158.4` C++ 头文件，原生层确实存在多输入重载。[Skia m158.4 SkImageFilters.h](https://github.com/rust-skia/skia/blob/m158.4/include/effects/SkImageFilters.h#L410-L446) [rust-skia 0.158 ImageFilters](https://github.com/rust-skia/rust-skia/blob/0.158.0/skia-safe/src/effects/image_filters.rs#L501-L553)

## 17.2 冻结实现方案

优先在匹配版本的 `skia-bindings` 与 `skia-safe` 补齐缺失原生接口，并争取上游合并。

允许使用经审计的临时版本补丁。整个 Workspace 必须保持唯一 Skia 类型身份。

```rust
pub fn runtime_shader_with_inputs(
    builder: &RuntimeShaderBuilder,
    sample_radius: f32,
    child_names: &[&str],
    inputs: &[Option<ImageFilter>],
    restrict_output_to_input_bounds: bool,
) -> Result<ImageFilter, RuntimeFilterError>;
```

注意这是**拟补齐的原生绑定接口**。

校验：

- 输入数量与名称数量一致。
- 名称无重复。
- 名称对应正确 Shader child 类型。
- 半径有限且非负。
- Rust/C++ 所有权转换正确。
- 失败时释放所有已取得资源。
- 不允许一份系统 Skia 配合另一份静态 Skia 的内部对象。

该工作应与外部纹理 TextureReleaseProc 绑定缺口由同一个依赖维护工作包负责。

不需要为此修改 `lim-ui-core` 或发明滤镜描述语言。

---

## 17.3 三分支真正组合方式

```rust
let blur_mid = image_filters::blur(
    (14.0, 14.0),
    TileMode::Clamp,
    None,
    crop,
).ok_or(FilterError::Construction)?;

let down = image_filters::matrix_transform(
    &Matrix::scale((0.25, 0.25)),
    sampling,
    None,
).ok_or(FilterError::Construction)?;

let blurred_env = image_filters::blur(
    (10.0, 10.0),
    TileMode::Clamp,
    Some(down),
    env_crop,
).ok_or(FilterError::Construction)?;

let env = image_filters::matrix_transform(
    &Matrix::scale((4.0, 4.0)),
    sampling,
    Some(blurred_env),
).ok_or(FilterError::Construction)?;
```

补齐绑定后：

```rust
let filter = runtime_shader_with_inputs(
    &builder,
    20.0,
    &["u_raw", "u_blur", "u_env"],
    &[None, Some(blur_mid), Some(env)],
    false,
)?;
```

随后直接接入：

```rust
DrawOp::Backdrop {
    filter: Reactive::dynamic(deps, resolve_filter),
    tile_mode: TileMode::Clamp,
    bounds: BoundsPolicy::Envelope(output_envelope),
}
```

`restrict_output_to_input_bounds` 只有在证明 Shader 满足透明输入对应透明输出等相关约束时才能启用。

## 17.4 必须修正规格书中的边界推导

### 问题一：42dp 不是完整的采样上界

当：

```text
RuntimeShader 最大采样位移 = 20dp
Blur σ = 14dp
```

仅考虑该分支，输入影响可能近似达到：

```text
20 + 3 × 14 = 62dp
```

`u_env` 还包含多级矩阵变换、模糊与裁剪。

完整边界必须使用实际 DAG 的：

```rust
filter.filter_bounds(
    output_rect,
    &device_ctm,
    MapDirection::Reverse,
    None,
)
```

并以实际像素差分验证。

`BoundsPolicy::Envelope` 声明输出覆盖范围，不能代替反向采样范围。

### 问题二：距离导航栏大于 48dp 不保证完全没有关联

这取决于当前 Shader、Blur、crop、矩阵及 DPR。

验收应采用已经证明处于反向采样范围之外的测试点，同时保留规格书 48dp 场景作为优化目标。

### 问题三：单节点五个依赖与当前 Uniform 表不完全一致

规格书列出了多个独立 Vec4 Slot，以及 `SelfSize`、可选 GPU 世代。

当这些参数都独立变化时，不能同时保证订阅数不超过五。

建议：

- 静态参数直接固化到构建阶段。
- 尺寸直接来自 `SelfSize`。
- 合并实际同频、同所有者的 Uniform。
- 不为达成任意数字而丢失依赖声明。
- 按实测决定是否继续压缩。

### 问题四：Backdrop 仍会被实际 Shape 裁剪

当前 Renderer 对 `DrawOp::Backdrop` 明确调用节点 Shape 的原生裁剪。

如果卫星球超出默认 `SelfBox`，仅扩大 `Envelope` 无法显示超出部分。

应调整真实宿主 Shape 或宿主布局范围，在足够大的原生几何内使用 SDF 控制光学边缘。

---

# 十八、`lim-text` 原生排版

## 18.1 最小公开面

直接使用 Skia TextLayout：

```rust
sk::textlayout::FontCollection
sk::textlayout::ParagraphBuilder
sk::textlayout::ParagraphStyle
sk::textlayout::TextStyle
sk::textlayout::Paragraph
```

不引入 RichText、Span DSL 或自定义字体样式解析器。

```rust
pub struct ParagraphLayout {
    // 持有真实 SkParagraph 与必要的布局缓存
}
```

```rust
impl ParagraphLayout {
    pub fn measure(
        &mut self,
        width: f32,
    ) -> Result<TextMetrics, TextError>;

    pub fn record(
        &mut self,
        width: f32,
    ) -> Result<sk::Picture, TextError>;
}
```

对接内核：

```text
CustomLayout
    → Taffy LayoutOutput

Reactive<sk::Picture>
    → DrawOp::Picture
```

推荐缓存键：

```text
Text revision
Paragraph style
Text runs
Font collection generation
Layout width
Locale / direction
```

### 必须遵守的现有内核布局契约

`CustomLayout::layout()` 在 `RunMode::ComputeSize` 时不得提交最终绘制状态。

测量阶段与真实排版阶段需要明确分离，避免缓存测量覆盖最终 Paragraph。

修改文本且尺寸不变时：

```rust
engine.invalidate_node_layout(node)?;
```

只能确保布局再次计算。若 Picture 使用 `Reactive::dynamic([SelfSize])`，而文本变更没有引起尺寸变化，还需要使 Picture 的实际依赖发生变化，或在低频结构更新中由唯一 VisualSpec 所有者重新安装绘制声明。

禁止依赖“文本变化一定引起 SelfSize 变化”。

### 三端字体

- macOS 使用系统字体集合及产品字体。
- Android 使用对应系统字体管理与明确的 fallback 字体。
- Web 显式加载字体数据并注册到 FontCollection。

本机 Skia Emscripten 构建配置启用了 custom empty font manager，因此 Web 不得假定浏览器 CSS 字体会自动成为 SkParagraph 可用字体。

---

# 十九、多语言 M×N 静态绑定架构

## 19.1 设计目标

```text
Rust 业务产物
    Host + Core + 选中插件

JS 业务产物
    Host + Core + QuickJS + 基础绑定
    + 选中插件 + 对应 JS adapters

Lua 业务产物
    Host + Core + Lua + 基础绑定
    + 选中插件 + 对应 Lua adapters
```

跨端框架仓允许同时维护多种绑定。

任意最终业务产物只选择一种业务 VM。

Web 中浏览器自身执行 Emscripten 接入胶水属于原生基础设施。VERRE 业务 JavaScript 仍只运行在 QuickJS 中，禁止额外再运行一份浏览器 Vue 应用。

---

## 19.2 `lim-rquickjs` 的最小共享上下文

不引入统一 Plugin trait。

建议基础绑定提供一个具体的引擎访问句柄。

```rust
#[derive(Clone)]
pub struct EngineHandle {
    inner: Rc<EngineCell>,
}

struct EngineCell {
    engine: RefCell<UiEngine>,
    phase: Cell<EnginePhase>,
}
```

```rust
pub enum EnginePhase {
    Idle,
    Script,
    SpatialQuery,
    Preparing,
    Replaying,
    Disposing,
}
```

```rust
impl EngineHandle {
    pub fn with_engine<R>(
        &self,
        f: impl FnOnce(&mut UiEngine)
            -> Result<R, EngineError>,
    ) -> Result<R, BindingError>;
}
```

实际实现应使用 `try_borrow_mut()`、阶段检查、RAII 阶段恢复。

`EngineHandle` 只存在于 JS 业务装配所需的基础设施中。纯 Rust 应用可以直接拥有 `UiEngine`。

### 基础绑定的对外接口

```rust
pub use rquickjs;
pub use lim_ui_core;

pub fn install_core<'js>(
    ctx: &rquickjs::Ctx<'js>,
    engine: EngineHandle,
) -> rquickjs::Result<()>;
```

### Adapter 独立注册

```rust
pub fn install<'js>(
    ctx: &Ctx<'js>,
    engine: EngineHandle,
    scrolls: Rc<RefCell<ScrollControllers>>,
) -> rquickjs::Result<()>;
```

`ScrollControllers` 属于 scroll adapter 或对应插件，基础绑定无需了解其存在。

业务入口：

```rust
context.with(|ctx| {
    lim_rquickjs::install_core(
        &ctx,
        engine.clone(),
    )?;

    lim_scroll_rquickjs::install(
        &ctx,
        engine.clone(),
        scrolls.clone(),
    )?;

    lim_video_rquickjs::install(
        &ctx,
        engine.clone(),
        players.clone(),
    )?;

    ctx.eval::<(), _>(application_bundle)?;

    Ok::<_, rquickjs::Error>(())
})?;
```

每个 adapter 只依赖：

```toml
[dependencies]
lim-rquickjs = { ... }
lim-scroll = { ... }
```

通过基础绑定重导出的 VM 和 Core 类型保持同一个版本与对象身份。

**不需要 `PluginManager`、inventory、动态扫描、反射注册、`HashMap<TypeId, Box<dyn Any>>` 或统一跨插件 RPC。**

---

## 19.3 句柄设计

直接包装原生类型：

```rust
pub struct JsNode {
    engine: EngineIdentity,
    node: NodeId,
}

pub struct JsSlot<T: SlotType> {
    engine: EngineIdentity,
    slot: Slot<T>,
}

pub struct JsPaint {
    paint: sk::Paint,
}

pub struct JsImage {
    image: sk::Image,
}
```

涉及显式释放、可复制引用或异步结果的对象，再使用必要的世代资源表。

注意当前：

- `Slot<T>` 已有 `engine_id` 和世代校验。
- `NodeId` 是 generational key，但本身没有完整的引擎实例身份。
- JS 绑定需要额外验证 Node 所属引擎。
- 不能将 `NodeId` 暴露成可随意构造的 JS Number。
- `u64` 身份使用不透明对象或 BigInt，不能经浮点 Number 无损传递的值不得直接转换。
- 原生可变 `Paint` 与安装到 VisualSpec 的 Rust 值拷贝要保持真实语义，后续修改 JS Paint 不能暗中修改已经安装的节点。

---

# 二十、`__lim_core` 原生直出 API

## 20.1 原生 API 边界

建议按实际原生模块组织：

```ts
declare const __lim_core: {
  engine: UiEngine
  taffy: Taffy
  skia: Skia
}
```

`@lim/ui-core` 提供该接口的 TypeScript 类型及直接导出。

避免设计另一套 CSS 属性、事件 DSL 和材质 DSL。

## 20.2 节点与视口

```ts
interface UiEngine {
  createViewport(
    id: ViewportId,
    size: Size,
    dpr: number,
    rootStyle: Style
  ): NodeId

  destroyViewport(id: ViewportId): readonly NodeId[]
  viewportRoot(id: ViewportId): NodeId
  setViewportRoot(id: ViewportId, root: NodeId): readonly NodeId[]

  createNode(
    viewport: ViewportId,
    style: Style,
    visual: VisualSpec
  ): NodeId

  appendChild(parent: NodeId, child: NodeId): void
  insertChild(parent: NodeId, index: number, child: NodeId): void
  insertBefore(parent: NodeId, child: NodeId, anchor: NodeId | null): void

  detachNode(node: NodeId): void
  removeNode(node: NodeId): readonly NodeId[]

  parent(node: NodeId): NodeId | null
  children(node: NodeId): readonly NodeId[]

  setStyle(node: NodeId, style: Style): void
  setVisual(node: NodeId, visual: VisualSpec): void

  style(node: NodeId): Style
  layout(node: NodeId): Layout

  invalidateNodeLayout(node: NodeId): void
  invalidateNodeVisual(node: NodeId, boundsChanged: boolean): void

  viewportStats(viewport: ViewportId): ViewportStats

  withSpatial<T>(
    viewport: ViewportId,
    callback: (snapshot: SpatialSnapshot) => T
  ): T
}
```

绑定还应覆盖现有 `contains_node`、`node_viewport`、视口迁移、round pixels 等公开能力。在 Host 管理 Viewport 的应用中，具体编辑权限由装配入口决定。

帧准备、重放和提交默认由 Host 负责，不提供允许业务 JS 任意跨事件循环持有的 PreparedFrame。

## 20.3 Taffy 0.16

真实 `Style` 字段直接镜像。

```ts
interface Style {
  display: Display
  boxSizing: BoxSizing
  direction: Direction

  position: Position
  inset: Rect<LengthPercentageAuto>

  size: Size<Dimension>
  minSize: Size<LengthPercentageAuto>
  maxSize: Size<LengthPercentageAuto>
  aspectRatio: number | null

  margin: Rect<LengthPercentageAuto>
  padding: Rect<LengthPercentage>
  border: Rect<LengthPercentage>

  overflow: Point<Overflow>
  scrollbarWidth: number

  flexDirection: FlexDirection
  flexWrap: FlexWrap
  flexBasis: Dimension
  flexGrow: number
  flexShrink: number

  gap: Size<LengthPercentage>

  gridTemplateRows: readonly GridTemplateComponent[]
  gridTemplateColumns: readonly GridTemplateComponent[]
  gridAutoRows: readonly TrackSizingFunction[]
  gridAutoColumns: readonly TrackSizingFunction[]
  gridRow: Line<GridPlacement>
  gridColumn: Line<GridPlacement>
}
```

以上为节选，冻结原则是覆盖当前启用 feature 下的实际 Style 完整字段集，包括 alignment、contain、float、grid named lines、areas、block 等。

```ts
const style = taffy.Style.default()

style.size.width = taffy.Dimension.percent(1)
style.size.height = taffy.Dimension.length(58)
style.display = taffy.Display.Flex
```

禁止：

```ts
style.width = "100%"
style.padding = "8px 16px"
style.display = "flex"
```

保留 Taffy 的真实数值表示、enum 及 `CalcHandle`。

`CalcHandle` 应为受控句柄，遵守 Taffy 0.16 的非零及低三位对齐约束，禁止将 JS 指针伪装成表达式地址。

缺失 resolver 时继续返回内核原有 `MissingCalcResolver`。

## 20.4 强类型 Slot

当前内核只有五类合法载荷。

```ts
type Vec2 = readonly [number, number]
type Vec4 = readonly [number, number, number, number]

interface SlotTypes {
  scalar: number
  vec2: Vec2
  vec4: Vec4
  matrix: Matrix
  image: Image | null
}

declare const slotBrand: unique symbol

interface Slot<K extends keyof SlotTypes> {
  readonly [slotBrand]: K
}
```

```ts
interface UiEngine {
  createSlot<K extends keyof SlotTypes>(
    kind: K,
    value: SlotTypes[K]
  ): Slot<K>

  getSlot<K extends keyof SlotTypes>(
    slot: Slot<K>
  ): SlotTypes[K]

  setSlot<K extends keyof SlotTypes>(
    slot: Slot<K>,
    value: SlotTypes[K]
  ): boolean

  destroySlot<K extends keyof SlotTypes>(
    slot: Slot<K>
  ): void
}
```

TS 类型检查之外，Rust 仍然要检查实际 slot kind、引擎身份和世代。

禁止新增：

```text
Slot<string>
Slot<JSValue>
Slot<any>
Slot<Paint>
Slot<Paragraph>
```

若业务需要动态 Paint、ImageFilter、Picture、NodeShape，通过当前 `Reactive<T>` 对合法 Slot 求值。

---

## 20.5 VisualSpec 和 DrawOp

```ts
interface VisualSpec {
  shape: Reactive<NodeShape>
  clip: ClipScope
  hit: HitMode

  transform: Prop<Matrix>
  transformBounds: BoundsPolicy

  scroll: Slot<"vec2"> | null
  layer: SaveLayerSpec | null

  zIndex: number
  portal: Portal | null

  underlay: readonly DrawOp[]
  content: readonly DrawOp[]
  overlay: readonly DrawOp[]
}
```

```ts
type NodeShape =
  | { kind: "SelfBox" }
  | { kind: "Rect"; rect: Rect }
  | { kind: "RRect"; rrect: RRect }
  | { kind: "Path"; path: Path }
```

```ts
type DrawOp =
  | ShapeOp
  | ImageOp
  | PictureOp
  | BackdropOp
  | NativeDrawOp
```

直接覆盖 Rust 现有字段：

| 类型 | 必须暴露 |
|---|---|
| `Shape` | geometry、paint、bounds |
| `Image` | ImageSource、src、SrcRectConstraint、dst、SamplingOptions、paint、bounds |
| `Picture` | picture、matrix、paint、bounds |
| `Backdrop` | filter、tileMode、bounds |
| `Custom` | Rust NativeDraw 句柄、bounds |
| `SaveLayerSpec` | opacity、paint、backdrop、tileMode、colorSpace、flags、boundsHint、bounds |
| `Portal` | target、anchor |

`BoundsPolicy` 维持现有 `Auto / Envelope / Unbounded`。

禁止将 `bounds_hint` 解释为实际裁剪。

---

## 20.6 Skia 原生公开面

第一版必须覆盖 VERRE 所需：

| 模块 | 最小公开能力 |
|---|---|
| 几何 | Point、Rect、IRect、Size、RRect、Matrix、M44、Path、PathBuilder |
| Paint | Color4f、ColorSpace、Style、Stroke、AA、BlendMode、Shader、各类 Filter |
| 图片 | Image、ImageInfo、SamplingOptions、TileMode |
| Picture | PictureRecorder、Picture、cullRect |
| Shader | 原生 Gradient、Image Shader、RuntimeEffect |
| ImageFilter | blur、crop、matrixTransform、compose、merge、colorFilter、RuntimeShader |
| 文本 | Typeface、Font、FontMgr、FontCollection、ParagraphBuilder、ParagraphStyle、TextStyle |
| Canvas | 作用域内真实绘制方法 |

### RuntimeEffect

```ts
interface RuntimeEffect {
  readonly uniforms: readonly UniformInfo[]
  readonly children: readonly ChildInfo[]
  readonly uniformSize: number
}

interface RuntimeShaderBuilder {
  setUniformFloat(name: string, data: Float32Array): void
  setUniformInt(name: string, data: Int32Array): void

  setChild(
    name: string,
    child: Shader | ColorFilter | Blender | null
  ): void

  makeShader(matrix: Matrix): Shader
}
```

多输入扩展：

```ts
interface ImageFilters {
  runtimeShaderWithInputs(
    builder: RuntimeShaderBuilder,
    sampleRadius: number,
    childNames: readonly string[],
    inputs: readonly (ImageFilter | null)[],
    restrictOutputToInputBounds: boolean
  ): ImageFilter
}
```

由 Skia 自身负责 SkSL 编译与实际效果定义。编译失败返回完整诊断，禁止悄悄换成普通模糊。

---

## 20.7 120fps 的原生 Reactive 绑定

这是 JS 架构最重要的一条红线。

下面的写法虽然容易实现，但无法满足 VERRE 热路径要求：

```ts
// 不用于高频动画
Reactive.dynamic([progress], ctx => {
  return buildPaint(ctx.read(progress))
})
```

它意味着 Rust 每次求值都必须重新进入 QuickJS。

建议 JS 首次装配时，将真实 Skia Effect、Uniform 名称和 Slot 来源注册到 Rust 原生求值闭包。

```ts
const effect = skia.RuntimeEffect.makeForShader(source)

const paint = skia.bindShaderPaint({
  effect,
  uniforms: {
    u_lens_geom: lensSlot,
    u_optics_a: opticsSlot,
    u_pointer_light: pointerSlot
  },
  children: {
    u_image: imageSlot
  },
  paint: basePaint
})
```

该函数是必要的脚本作用域及性能适配，产物直接是 Rust `Reactive<sk::Paint>`。

允许的内部工作：

1. 验证 SkSL Uniform 名称、类型、数据长度。
2. 验证 Slot 真实类型。
3. 构造准确的 `Dependency` 集合。
4. 缓存 RuntimeEffect 和静态输入。
5. 注册 Rust 的 `Reactive::dynamic`。
6. 变更时只在 Rust 中读取 Slot 和构建原生 Skia 对象。

禁止扩展成新的 Material Graph DSL。

三分支动态 Backdrop 同理，直接持有真实 ImageFilter 输入及具体 RuntimeShaderBuilder 所需的原生参数。

`SelfSize`、`GpuGeneration` 可作为原生解析器的明确输入，不向 JS 暴露内部 SlotStore。

---

# 二十一、`rquickjs 0.15` 作用域与三端编译

## 21.1 运行时约束

建议每个 JS 应用实例拥有独立 Runtime 和 Context，由单一 Engine Owner 使用。

```rust
let runtime = Runtime::new()?;

runtime.set_memory_limit(memory_limit);
runtime.set_max_stack_size(stack_limit);

let context = Context::full(&runtime)?;
```

依实际业务配置中断处理器与 GC 阈值。

不默认启用：

- `parallel`
- 全量 futures runtime
- 动态 native module loader
- 通用远程模块加载

JS 应用优先离线打包，作为明确的应用入口资源执行。

### Job Queue

本机 `rquickjs-core 0.15` 实际提供：

```rust
ctx.drain_jobs()
runtime.is_job_pending()
```

其中 `drain_jobs()` 会运行到队列为空或遇到错误。

宿主应在脚本事件处理阶段执行 Promise jobs，并使用执行时间限制处理异常长的任务链，避免将不受控的 Vue 刷新或 Promise 链塞入 Vsync 热路径。

[对应版本 Ctx 实现](https://github.com/DelSkayn/rquickjs/blob/v0.15.0/core/src/context/ctx.rs)

---

## 21.2 借用对象安全

以下类型必须受作用域限制：

```text
SpatialSnapshot<'_>
PreparedFrame<'_>
ResolveCtx<'_>
LayoutContext<'_, '_>
&sk::Canvas
```

建议：

```ts
engine.withSpatial(viewport, snapshot => {
  return snapshot.mapRect(node, null, rect)
})
```

脚本可以保留返回的 Rect、Matrix 等拥有所有权的值，但不能继续使用 Snapshot。

```ts
let leaked: SpatialSnapshot

engine.withSpatial(viewport, snapshot => {
  leaked = snapshot
})

leaked.hitTestTop(point)
// throws ExpiredScope
```

### Rust 实现要求

优先通过闭包或预先计算的只读结果避免借用逃逸。

确实需要 JS 临时调用借用对象时，使用经过独立安全审计的受限作用域桥接，确保：

- 每次调用验证 scope token。
- 回调返回后立即失效。
- 禁止 Promise/async 延长借用。
- 禁止回调重入当前执行阶段。
- 不将借用伪装成 `'static`。
- 无法通过安全绑定实现的能力暂不开放对应回调形式。

对于 `PreparedFrame`，首版直接封闭在 Rust Host。

对于 `Canvas`，JS 仅允许在明确的 Picture 录制作用域内调用已验证的同步绘制接口。实际帧重放期间使用 Rust `NativeDraw`。

### 重入安全

```text
读取 JS 参数
   ↓
完成可能触发 getter/proxy 的转换
   ↓
验证句柄
   ↓
短期借用 UiEngine
   ↓
执行原生操作
   ↓
释放借用
   ↓
返回 JS
```

禁止持有 `RefMut<UiEngine>` 时调用任意 JS 函数。

`Context::with` 已经持有运行时锁，不允许在其内部再次无条件进入同一 Context。

---

## 21.3 三端 QuickJS 构建矩阵

本机已检查 `rquickjs-sys-0.15.0/src/bindings/`。

| Target | 预生成绑定 | 建议 |
|---|---|---|
| `aarch64-apple-darwin` | 有 | 使用预生成绑定 |
| `aarch64-linux-android` | 无 | `bindgen` + NDK sysroot |
| `wasm32-unknown-emscripten` | 无 | `bindgen` + Emscripten sysroot |
| `wasm32-unknown-unknown` | 有 | 不用于本项目 |
| `wasm32-wasip1` 等 | 有 | 不用于本项目 |

[rquickjs-sys 0.15 build.rs](https://github.com/DelSkayn/rquickjs/blob/v0.15.0/sys/build.rs)

### macOS

- 系统 clang。
- 统一部署目标。
- 原生验证 QuickJS C 代码和 Rust ABI。
- 验证 Vue Bundle、Promise、异常、WeakRef 等实际使用能力。

### Android

- `rquickjs` 按目标启用 `bindgen`。
- C Compiler、libclang header search、NDK API Level 一致。
- 使用真实 `aarch64-linux-android` ABI。
- 避免将 NDK 的目标配置错误用于宿主 proc-macro 编译。
- 验证 `JSValue`、`size_t`、结构体对齐与回调调用约定。

### Emscripten

- QuickJS C 源码使用 `emcc`。
- 生成绑定时使用 Emscripten 对应目标及 sysroot。
- 确认 C 编译器与 bindgen 对 `EMSCRIPTEN`、指针宽度、QuickJS 值布局的判断一致。
- 验证实际使用的 Emscripten 版本与 Rust 标准库 ABI。
- 不使用 WASI 预生成绑定替代 Emscripten 绑定。
- 不混入 Wasm Unknown 路径的 libc shim。
- 分别验证 Wasm 栈容量和 QuickJS 栈限制。

必须跑通实际 JS 代码，包括：

```text
字符串 / Emoji
BigInt
TypedArray
ArrayBuffer
原生函数注册
JS Exception
Promise jobs
Vue createRenderer
原生对象 GC 与释放
```

仅 `cargo check` 通过不能声明兼容。

---

# 二十二、`@lim/vue-runtime`

## 22.1 采用 Vue 3 原生 Custom Renderer

```ts
import { createRenderer } from "@vue/runtime-core"
```

直接对接 Vue 官方的 `RendererOptions`。[Vue Custom Renderer API](https://vuejs.org/api/custom-renderer.html)

```ts
const renderer = createRenderer<HostNode, HostElement>({
  createElement,
  insert,
  remove,
  patchProp,

  createText,
  setText,
  createComment,

  setElementText,
  parentNode,
  nextSibling
})
```

推荐应用声明：

```vue
<LimNode
  :style="cardStyle"
  :visual="cardVisual"
/>
```

`LimImage`、`LimBackdrop`、`LimPortal` 只能是轻量声明适配，最终映射到真实 Node 或 DrawOp。

禁止构造平行的网页布局语义。

## 22.2 Renderer 映射

| Vue 方法 | LIM 行为 |
|---|---|
| `createElement` | `engine.create_node` |
| `insert` | `engine.insert_before` |
| `remove` | `engine.remove_node` |
| `patchProp(style)` | `engine.set_style` |
| `patchProp(visual)` | `engine.set_visual` |
| `parentNode` | `engine.parent` |
| `nextSibling` | `engine.children(parent)` 查找或 renderer 自有顺序索引 |
| `createText` | 显式文本能力映射，或合法 Fragment 锚点 |
| `createComment` | Vue 内部锚点 |
| `setElementText` | 显式文本插槽契约 |

### Fragment 与 Comment

Vue 需要维护 Comment、Fragment、文本锚点，但不应将其全部实现为真实 Taffy 节点。

建议 `HostNode` 包含：

```ts
type HostNode =
  | NativeNodeHandle
  | RendererAnchor
```

`RendererAnchor` 只用于 Vue 插入顺序和 Fragment 生命周期，不参与布局、绘制或命中。

当 anchor 是虚拟锚点时，向后找到实际 LIM 节点作为 `insert_before` 的目标。

这属于满足 Vue Renderer 必需的内部记录，不对业务开放 DOM 树接口。

### 文本

- 普通字符串内容仅在显式支持文本的 LIM 能力中有效。
- `LimText` 使用独立 `lim-text` adapter。
- `@lim/vue-runtime` 基础包不强制依赖具体文本插件。
- 未启用文本插件而使用文本能力时，明确报错。

---

## 22.3 VisualSpec 单一所有权

建议冻结：

```text
Vue Renderer / 应用节点所有者
    唯一负责安装 VisualSpec

Scroll Controller
    只写 scroll Slot

Motion Controller
    只写 transform / alpha Slot

Video Output
    只发布 Image Slot

Text Adapter
    提供 CustomLayout 和 Reactive<Picture>

Gesture Recognizer
    只发出手势结果
```

禁止插件各自读取一个完整 `VisualSpec`，修改其中某项再整体写回。

一个节点同一轮 Vue patch 对多个视觉属性的变化应合并成一次实际 `set_visual()`。

VisualSpec 通过显式不可变声明或 revision 判断是否发生结构变化。不得每帧重新安装内容等价的新声明。

---

## 22.4 高频 Slot 零 Vue 耦合

```ts
const scroll = useLimSlot("vec2", [0, 0])
const transform = useLimSlot("matrix", Matrix.identity())
const frame = useLimSlot("image", null)
```

这些返回值是原生句柄。

```ts
markRaw(scroll)
```

Vue 不追踪其每帧数值。

```text
允许 Vue 更新
  页面导航完成
  搜索文本变化
  网络结果完成
  页面断点变化
  主题切换
  组件挂载与卸载

禁止 Vue 参与
  每次 PointerMove
  120Hz 惯性步进
  Spring 每帧
  Video 每帧
  每帧 Shader Uniform 写入
  RGB / FFT 每次统计更新
```

应用高频动作应通过静态建立的原生控制器连接。

```ts
scrollController.bindOffset(scroll)
videoOutput.bindFrame(frame)
motionController.bindTransform(transform)
```

上述调用只建立 Rust 资源之间的联系。

实际帧执行：

```rust
scroll.sync_slot(engine, offset_slot)?;
engine.set_slot(image_slot, frame)?;
engine.set_slot(matrix_slot, transform)?;
```

### 单业务语言主权

VERRE 选择 JS 作为业务语言后：

- 页面结构、交互目标、路由策略、产品参数由 JS 声明。
- Rust 原生部分执行已选定的物理计算、手势识别、播放调度、Uniform 更新。
- VERRE 特有的光学公式和状态切换参数由应用配置或应用专属原生执行模块承载。
- 不在 Rust 与 JS 中重复实现完整的业务路由和页面状态机。

---

## 22.5 资源释放协议

当前内核的 `remove_node()` 会注销节点绑定，并返回被移除的完整 `NodeId` 列表。

它不会自动销毁外部创建的 Slot。

因此定义明确的节点与组件资源所有权：

```ts
interface ResourceScope {
  own<T extends Disposable>(resource: T): T
  dispose(): void
}
```

建议 `useLimSlot()` 结合 Vue `onScopeDispose` 建立资源归属，但实际删除 Slot 的时机必须晚于相应节点解绑。

### 正确卸载顺序

```text
1. 停止新的业务事件和回调
2. 取消手势、动画、异步请求及媒体订阅
3. 解除活动 IME 连接
4. 移除依赖本节点的 Portal 或重定向锚点
5. remove_node / destroy_viewport
6. 将 removed IDs 通知 Router 和相关适配器
7. 释放组件拥有的 Slot
8. 释放 Picture / Image / Paragraph 等引用
9. GPU 资源进入异步安全释放队列
10. 清理 JS 持久引用和资源表
```

共享 Slot 按实际所有者释放。

例如源卡片、Hero、目标页面共同使用视频 Slot，生命周期应归属于媒体会话或转场事务，不能由任一临时组件擅自销毁。

### `SlotInUse`

Core 的 `destroy_slot()` 已经显式检查订阅关系。

若返回：

```rust
EngineError::SlotInUse
```

必须报告尚未解除的资源关系。不得吞错、无限重试或者依赖 JS GC 最终解决。

JS Finalizer 只作为回收遗漏引用的补充机制，不能直接在任意 GC 阶段修改正在借用的 UiEngine。必要时进入安全阶段处理的释放队列。

---

# 二十三、VERRE 专属能力装配

## 23.1 `lim-router`

仅实现导航状态和事务：

```rust
pub fn push(route: Route);
pub fn pop() -> Result<Route, RouteError>;
pub fn replace(route: Route);

pub fn begin_interactive_pop()
    -> Result<TransitionId, RouteError>;

pub fn commit(id: TransitionId)
    -> Result<(), RouteError>;

pub fn cancel(id: TransitionId)
    -> Result<(), RouteError>;
```

L0–L4、Tab 内容、深链接业务路径、Hero 层级属于 VERRE。

## 23.2 `lim-motion`

仅提供稳定的通用求解：

```rust
pub struct Spring {
    pub stiffness: f32,
    pub damping: f32,
    pub mass: f32,
}

pub struct MotionState {
    pub position: f32,
    pub velocity: f32,
}
```

```rust
pub fn advance(
    spring: Spring,
    state: MotionState,
    target: f32,
    dt: f32,
) -> Result<MotionState, MotionError>;
```

允许解析二阶弹簧，支持欠阻尼、临界阻尼和过阻尼。

VERRE 导航透镜的 `340`、`28.5`、拉伸系数 `0.42` 等属于应用参数。

## 23.3 共享元素转场

```text
阶段 A：低频准备
  读取 R_src
  挂载目标页面
  同步 snapshot
  读取 R_dst
  安装 Hero Portal
  共享原有视频或图片 Slot

阶段 B：高频运行
  Rust 更新 progress / velocity
  写入 matrix / alpha / shape 参数 Slot
  无 Vue 更新
  无 set_visual
  无结构变更

阶段 C：完成提交
  卸载临时 Hero
  回收临时资源
  提交或取消路由
```

必须注意：

- `Layer opacity = 0` 不会自动让节点失去命中资格。
- 隐藏页面的 HitMode 或应用输入路由范围需要在准备阶段明确配置。
- `Portal` 的视觉父子关系与组件结构父子关系不同。
- `Position::Fixed` 和 `Portal` 的实际视觉路径应以 Snapshot 为准。
- 不得把 `z_index` 当作全局绝对 Z 值，当前排序发生在合并后的视觉兄弟之间。

## 23.4 虚拟列表

`lim-scroll` 不实现虚拟列表。

VERRE 通过应用节点池完成：

```text
固定节点数量
固定 VisualSpec
更新 Matrix Slot
更新 Image Slot
更新内容绑定世代
```

单纯套用 Vue `v-for`，在滚动期间连续创建和删除节点，无法通过当前零布局验收。

---

# 二十四、共享行为契约测试

所有平台插件必须拥有同一份可观察行为测试，平台实现使用实际原生驱动器参与。

不建立全局测试框架或统一 Plugin trait。每项能力在自己的测试模块中定义测试向量与断言。

| 能力 | 必须共享的行为测试 |
|---|---|
| Pointer | Down 路径固定、鼠标多按钮、多触点独立、取消、Capture、Hover、DPR |
| Router | Portal 命中路径、奇异矩阵、隐藏/迁移/销毁、Wheel 无虚假 Hover |
| Gesture | Arena 首接受、最后未拒绝、Sweep、Hold、取消、复合手势 |
| IME | UTF-16、方向选择区、组合提交、旧连接、批次原子性、候选窗 |
| Keyboard | Down/Repeat/Up、布局变化、失焦、防粘键、合成事件 |
| Scroll | 消费守恒、轴约束、越界回拖、惯性中止、尺寸变化 |
| Image | 损坏数据、方向、目标尺寸、缓存去重、取消、迟到结果 |
| Video | seek 世代、PTS、重复帧、取消、EOS、帧释放 |
| Texture | 生产者同步、消费者完成、重复注销、Context Lost、跨 Context 拒绝 |
| Fetch | 206/200/416、取消、背压、断流、超时、响应顺序 |
| Host | 三缓冲、空 Damage、失败 Present、Surface 污染、Context 恢复 |
| QuickJS | 句柄身份、跨引擎拒绝、作用域逃逸、重入、异常 |
| Vue | keyed move、Fragment、卸载、共享 Slot、重复挂卸 |
| Skia 扩展 | 三输入滤镜、非法名称、半径、反向边界、释放回调 |

### IME 必须使用的真实测试数据

```text
中文拼音候选
日文假名转换
韩文组合
组合附加符号
Emoji 代理对
ZWJ 家庭 Emoji
RTL 文本
逆向选择区
选中后替换
组合中切换焦点
软键盘出现时滚动
```

共享测试除了纯 Rust 模拟，还必须有 AppKit、Android Instrumentation、真实浏览器的端到端验证。

---

# 二十五、接口冻结清单

## F0：立即冻结，无需修改 Core

| 契约 | 冻结内容 |
|---|---|
| F0.1 | `UiEngine` 独占所有权与三阶段帧协议 |
| F0.2 | `SpatialSnapshot` 查询、版本、视觉路径、显式映射错误 |
| F0.3 | 五种 Slot 载荷与判等 |
| F0.4 | `VisualSpec` 单一所有权 |
| F0.5 | `DrawOp`、`SaveLayerSpec`、`BoundsPolicy` |
| F0.6 | 节点移除返回的完整 NodeId 列表 |
| F0.7 | `NativeDraw`、`CustomLayout` 现有契约 |
| F0.8 | GPU Context Lost 现有行为 |

## F1：首批跨模块公开契约

| 契约 | 唯一维护工作包 |
|---|---|
| `ViewToken`、`ViewMetrics`、`FrameTiming` | Host |
| PointerData、Packet、Converter | Native Input |
| HitTestResult、TopologyEvent | Input Router |
| PointerRouter、GestureArena | Gestures |
| UTF-16 EditingValue、Delta、Connection | Text Input |
| HardwareKeyboard | Native Input |
| ScrollDelta、活动状态 | Scroll |
| DecodeRequest、DecodeCompletion | Image |
| MediaTime、FrameInfo、播放状态 | Video |
| ExternalTexture 生命周期 | GPU / Video 接入 |
| Request、FetchHandle、ByteChunk | Fetch |
| EngineHandle、JS 来源句柄 | QuickJS |

## F2：完成技术验证后冻结

| 契约 | 前置条件 |
|---|---|
| Skia 多输入 RuntimeShader | 实际 C++/Rust 链接、像素差分 |
| TextureReleaseProc | 外部纹理释放测试 |
| Android Vulkan 零拷贝 | 实机 AHardwareBuffer 与同步验证 |
| WebGPU | Emscripten + Graphite 实际运行 |
| QuickJS Emscripten | ABI、Promise、Vue 实际运行 |
| `@lim/vue-runtime` 完整 TS | Core JS 基础绑定确定 |

---

# 二十六、面向 Paseo 多代理的并行工作包

## 26.1 施工波次

```text
Wave 0  依赖、ABI、GPU 高风险验证
                  │
                  ▼
Wave 1  Host、Input、Scroll、Fetch、媒体、基础绑定
                  │
                  ▼
Wave 2  平台真实接入、Skia 扩展、JS adapters
                  │
                  ▼
Wave 3  Vue Runtime、媒体组合、VERRE 垂直样例
                  │
                  ▼
Wave 4  三端性能、资源生命周期、正式验收
```

Wave 0 的各项可以同时推进。纯 Rust 算法工作包也可以在同一时期启动。

## 26.2 工作包分配表

| ID | 工作包 | 文件所有权 | 依赖 | 硬验收 |
|---|---|---|---|---|
| A0 | Workspace 依赖维护 | 根 Cargo.toml、Cargo.lock、构建配置 | 无 | 三端 feature 闭包清楚，无重复 Skia |
| A1 | Skia 原生绑定补齐 | 独立依赖补丁 | A0 | 三输入滤镜和释放回调可运行 |
| A2 | QuickJS 三端验证 | 基础绑定构建探针 | A0 | 三端真实运行 JS、TypedArray、Promise |
| A3 | Emscripten 验证 | Web 最小入口 | A0 | Canvas、WebGL2、Skia、CJK 实际绘制 |
| B1 | Router 整改 | `lim-input-router` | F0 | 原有测试全部保留，新增全部状态回归 |
| B2 | Gesture Arena | `lim-gestures` | F1 | 竞争时序与 Flutter 语义一致 |
| B3 | Scroll 整改 | `lim-scroll` | F0 | 状态不变量、属性测试、零布局 |
| B4 | Motion | `lim-motion` | 无 | 解析求解、不同 dt 一致性 |
| B5 | Navigation | `lim-router` | 无 | 可打断导航事务与回滚 |
| C1 | Host 公共协议 | `lim-host` 公共模块 | F0 | 模拟交换链和损伤环测试 |
| C2 | macOS Host | `lim-host/src/macos` | C1 | Metal 真机显示、Resize、恢复 |
| C3 | Android Host | `lim-host/src/android`、Android 启动接线 | C1 | Vulkan/GLES、生命周期、16KB |
| C4 | Web Host | `lim-host/src/web`、Web 启动接线 | C1、A3 | WebGL2、Context Lost、Resize |
| D1 | Input 公共协议 | `lim-input` 公共模块 | F1 | Packet、Keyboard、IME 状态测试 |
| D2 | macOS Input | `lim-input/src/macos` | C2、D1 | NSTextInputClient 真实中文输入 |
| D3 | Android Input | `lim-input/src/android` | C3、D1 | Gboard、BatchEdit、候选窗 |
| D4 | Web Input | `lim-input/src/web` | C4、D1 | IME、Pointer、软键盘 |
| E1 | Fetch | `lim-fetch` | 无 | 三端网络、Range、取消、背压 |
| E2 | Image | `lim-image` | A0 | 原生解码、LRU、取消与复用 |
| E3 | Text | `lim-text` | A0 | 中英文排版、测量、Picture |
| E4 | Video 公共契约 | `lim-video` | F1 | 播放状态机、时钟、seek 世代 |
| E5 | Apple Video | `lim-video-apple` | C2、E4 | AVPlayer、Metal、释放 |
| E6 | Android Video | `lim-video-android` | C3、E4 | MediaCodec、SurfaceTexture/AHB |
| E7 | Web Video | `lim-video-web` | C4、E4 | VideoFrame、逐帧回收、CORS |
| E8 | 媒体分析 | 分析模块 | E4 契约 | 32-band FFT、统计纹理正确性 |
| F1 | QuickJS 基础绑定 | `bindings/lim-rquickjs` | A2 | 无插件依赖，句柄、借用、作用域测试 |
| F2 | Taffy / Skia 绑定 | 基础绑定指定子模块 | F1、A1 | 无损 Style、Skia、滤镜、Slot |
| F3 | JS adapters | 各自独立 adapter | F1、对应插件 | 静态注册、无额外依赖 |
| F4 | Vue Runtime | `bindings/js/@lim/vue-runtime` | F1、F2 | Renderer、Fragment、释放、零热路径 |
| G1 | 系统服务 | 各自平台插件 | Host 接入 | Clipboard、Haptics、Sensors 实际调用 |
| G2 | VERRE 垂直集成 | `examples/verre` | 相关已完成包 | 最小闭环、性能及资源验证 |

表中 `F0/F1/F2` 同时用于接口阶段和工作包编号时，施工任务建议使用 `Freeze-F1` 与 `WP-F1` 区分。

## 26.3 多代理避免冲突的规则

1. A0 独占根 `Cargo.toml`、`Cargo.lock` 及统一构建参数。
2. A1 独占 rust-skia 绑定扩展。
3. C1、D1、E4、F1 分别独占各自公共契约入口。
4. 平台代理只修改本平台实现目录。
5. Android Gradle、Manifest、原生 View 的最终接线由 Android Host 维护者统一合并。
6. Web HTML、Emscripten 导出列表、入口 JS 由 Web Host 维护者统一合并。
7. 每个 Adapter 由独立工作包维护，不修改 `lim-rquickjs` 来注册自身。
8. 每项能力同步提交共同契约测试。
9. 所有内核变更需单独提交设计依据和差分验证结果。
10. 一旦公共接口冻结，其他工作包不得自行复制或重新命名其概念。

---

# 二十七、风险前置验证矩阵

## 最优先验证的八条实际链路

| 优先级 | 验证链路 | 成功依据 | 失败后的合法路径 |
|---|---|---|---|
| P0 | Skia 三分支 RuntimeShader | 三支实际独立采样，像素差分正确 | 补齐对应版本原生绑定 |
| P0 | QuickJS Emscripten | Wasm 浏览器运行真实 JS | 修正 bindgen、sysroot、ABI |
| P0 | Skia Emscripten | GPU Surface、SkParagraph、SkSL | 对齐 SDK、LLVM、GN 与最终链接 |
| P0 | Android QuickJS + Skia | 同一 JNI 产物实际加载 | 统一 NDK、C++ runtime、绑定配置 |
| P0 | ExternalTexture | 无提前释放、无永久持有 | 改为自有纹理转换路径 |
| P0 | 三端 IME | 中文真实候选、组合更新、回删、定位 | 修正原生 View 接入 |
| P1 | Vulkan AHB | 真机直接导入并正确同步 | GLES SurfaceTexture 或 GPU 转换 |
| P1 | WebGPU Graphite | 浏览器真实创建并渲染 | 已验证的 WebGL2 产物 |

不应等 VERRE 全部页面完成后，再发现三分支滤镜缺少绑定、Web QuickJS 无法链接或者视频纹理无法正确释放。

---

# 二十八、最终验收标准

## 28.1 架构验收

- Core 对插件、Host、VM 零依赖。
- portable 对 platform 零依赖。
- 基础语言绑定对具体插件零依赖。
- 原生插件对 VM 零依赖。
- 最终应用只有一个业务 VM。
- 未选择插件和未选择 GPU 后端不进入依赖闭包。
- 无 `PluginManager`、通用 Plugin trait、伪 DOM、伪 CSSOM。
- 无 CLI 子进程模拟系统服务。
- 不存在未经授权覆盖其他插件 VisualSpec 的行为。

## 28.2 VERRE 高频验收

在以下场景中运行稳定测量：

```text
L0 惯性滚动
Cinema 视频分页
导航透镜 120Hz 扫选
L0 → L2 Hero 动画
交互式返回打断与恢复
L2 60fps 视频
L3 RGB Parade
L4 双图 / 双视频棱镜拖动
```

必须满足：

```text
Δtotal_layout_passes = 0
Δtotal_plan_compiles = 0
ΔVue render count = 0
Δ业务 QuickJS 热路径调用次数 = 0
```

统计区间从挂载、测量和初始绑定完成后开始，到结构提交或卸载前结束。

实际显存上传和 Backdrop GPU 时间独立采样。

沿用 VERRE 已规定的目标预算：

| 阶段 | 120Hz | 60Hz |
|---|---:|---:|
| JS 热路径 | 0ms | 0ms |
| 物理与 Slot | ≤ 0.35ms | ≤ 0.50ms |
| Prepare | ≤ 0.45ms | ≤ 0.80ms |
| 媒体上传 | ≤ 0.40ms | ≤ 1.60ms |
| GPU 基础场景 | ≤ 2.20ms | ≤ 4.80ms |
| GPU 玻璃 | ≤ 2.60ms | ≤ 5.20ms |
| 提交及余量 | ≤ 2.33ms | ≤ 3.77ms |

这些为目标预算，尚未经过本次实测。

还应注意当前内核的空间求值与部分损伤计算仍含 O(V) 遍历。Slot 零布局、零重编译不意味着整帧计算复杂度为 O(dirty)。性能验收必须基于 VERRE 实际节点规模。

## 28.3 生命周期验收

- 连续 50 次 L0–L4 转场打断后，临时 Slot 数量回到基线。
- 活跃 Pointer、Arena、Capture、Focus、IME 连接全部正确清理。
- 旧请求和旧视频帧不得覆盖新绑定。
- 外部纹理帧 acquire/release 最终配平。
- Context Lost 后恢复期间无非法 GPU 访问。
- CPU 海报在可恢复条件下保持可见。
- 注销后不存在旧回调污染新资源的情况。
- `Damage::Empty`、多缓冲 age=0/1/2/3、失败 Present 全部通过像素对照。

## 28.4 内核红线

如后续确实修改 Core 优化 Pass、空间拓扑、脏区或帧协议，必须同步通过：

1. 原生 TaffyTree 布局差分。
2. 局部重绘与全量重绘像素差分。
3. 编译优化全开与全关像素差分。
4. GroupGuard 与暴力命中差分。

每个合并批次提交前要求：

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```

同时增加 Android 和 Web 最终产物的实际链接、加载和运行验证。

以上均为后续施工验收要求，本次严格只读，未执行上述命令。

---

# 二十九、总架构师最终裁决

建议按以下顺序执行。

### 第一优先级

1. 保持现有 UI Core 接口稳定。
2. 验证 Skia 0.158 三输入 RuntimeShader 和外部纹理释放回调。
3. 验证 Android、Emscripten 的 QuickJS 与 Skia 同产物运行。
4. 落实三个平台的真实原生 View 和 IME 接入。
5. 修正 `lim-input-router` 交互序列与 `lim-scroll` 状态缺陷。

### 第二优先级

6. 完成 Flutter 模式的 Gesture Arena。
7. 完成 Host 三阶段帧协议和多缓冲历史。
8. 完成图片、视频、网络、文本的独立原语与共同契约测试。
9. 完成 `lim-rquickjs` 零插件依赖基础绑定。

### 第三优先级

10. 逐项静态注册 JS adapters。
11. 完成 Vue Custom Renderer。
12. 以 VERRE 的视频背景、三分支液态玻璃、IME、惯性滚动、可打断 Hero 转场构成首个端到端验收场景。

最终架构可以概括为：

> **Shell 直接拥有原生世界，Core 只维护 UI 不变量。插件保持能力边界，绑定保留原生语义，应用入口完成静态组合。**
>
> **Input 必须真实接入 View，媒体必须真实接入 GPU，网络必须真实接入系统。纯算法保持可移植，高频执行留在 Rust，业务结构交给选定语言。**
>
> **必要耦合坦诚表达，非必要依赖彻底消除。**