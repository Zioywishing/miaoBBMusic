# LIM · TypeScript Signals

本目录从用户提供的 LIM 源码 `main` 的 `ee4ef601123d7775c22c4ec0c1499933e0ee01f2` 提取。保留应用使用的核心、绑定、插件及 Cargo 工作区依赖。同版 [Signals 绑定](bindings/js) 与 Rust 依赖在此目录一起固定，见 [DIST_ORIGIN.txt](DIST_ORIGIN.txt)。

本地调整包括裁剪工作区、在 `lim-input` 增加可复用的 [Android Editable 桥](plugins/platform/lim-input/android/README.md)，以及修复 Android 的无选区标记掩盖非法负偏移的情况。回归用例位于 `plugins/platform/lim-input/src/contract_tests.rs`。该桥由 Android 源集直接引入，不依赖 MiaoBili、Media3 或 UI 核心的私有接口。

应用模板对应本仓库的 `lim-template-ts-signals`。当前直接跟踪经过裁剪的源码。升级时同步更新 Rust、JS 绑定和版本记录，并保留 Android 输入桥、玻璃物理像素采样、渲染及图片缓存改动。升级后重跑[输入回归](../tests/ime-probe/README.md)和框架工作区测试。

可选的 `lim-ui-core/profiling` 在帧内按父子调用统计耗时，默认关闭。[离线火焰图工具](tools/README.md) 只需要 Python 标准库。文本插件的 [LayoutCache](plugins/portable/lim-text/src/cache.rs) 按条目数和文本长度限制布局复用，调用方负责把字体、字号、可用宽度、颜色等影响排版和绘制的属性纳入键，并在账号或字体环境改变时失效。

## 解码图片缓存

[lim-image](plugins/portable/lim-image/src/cache.rs) 提供共享的 `DecodedImageCache::default()`。缓存初始为空，前台按需从 256 MiB 扩到 384 MiB、512 MiB。达到上限才按最近使用顺序逐出。不同应用可以直接用默认值，也可以通过 `with_growth(initial_bytes, growth_limit)` 自定范围。`new(bytes)` 和 `set_max_bytes(bytes)` 保持固定预算。

宿主通过 `set_pressure` 传入 `Reduced`、`Background`、`Critical`，默认分别缩到 128、64、16 MiB。重复通知只会收紧预算。恢复时传 `Normal` 重新允许扩容，不主动请求已淘汰的图片。缓存只释放自己的引用，当前可见节点、GPU 和视频缓冲另计。
