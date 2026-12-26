# LIM Rust 依赖

本目录从用户提供的 LIM 源码 `main` 的 `ee4ef601123d7775c22c4ec0c1499933e0ee01f2` 提取。保留应用使用的核心、绑定、插件及 Cargo 工作区依赖。TypeScript 模板与同版 Signals 发行物位于 [apps/lim](../../apps/lim)，见 [DIST_ORIGIN.txt](../../apps/lim/lim/DIST_ORIGIN.txt)。

本地调整包括裁剪工作区、在 `lim-input` 增加可复用的 [Android Editable 桥](plugins/platform/lim-input/android/README.md)，以及修复 Android 的无选区标记掩盖非法负偏移的情况。回归用例位于 `plugins/platform/lim-input/src/contract_tests.rs`。该桥由 Android 源集直接引入，不依赖 MiaoBili、Media3 或 UI 核心的私有接口。

升级时请同步两个目录的源码版本，保留 Android 桥和回归测试，重跑应用的 [Android 输入检查](../../apps/lim/tools/ime-probe/README.md)。

可选的 `lim-ui-core/profiling` 在帧内按父子调用统计耗时，默认关闭。[离线火焰图工具](tools/README.md) 只需要 Python 标准库。文本插件的 [LayoutCache](plugins/portable/lim-text/src/cache.rs) 按条目数和文本长度限制布局复用，调用方负责把字体、字号、可用宽度、颜色等影响排版和绘制的属性纳入键，并在账号或字体环境改变时失效。
