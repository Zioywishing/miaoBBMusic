# LIM Rust 依赖

本目录从用户提供的 LIM 源码 `main` 的 `ee4ef601123d7775c22c4ec0c1499933e0ee01f2` 提取。保留应用使用的核心、绑定、插件及 Cargo 工作区依赖。TypeScript 模板与同版 Signals 发行物位于 [apps/lim](../../apps/lim)，见 [DIST_ORIGIN.txt](../../apps/lim/lim/DIST_ORIGIN.txt)。

本地调整包括裁剪工作区、在 `lim-input` 增加可复用的 [Android Editable 桥](plugins/platform/lim-input/android/README.md)，以及修复 Android 的无选区标记掩盖非法负偏移的情况。回归用例位于 `plugins/platform/lim-input/src/contract_tests.rs`。该桥由 Android 源集直接引入，不依赖 MiaoBili、Media3 或 UI 核心的私有接口。

升级时请同步两个目录的源码版本，保留 Android 桥和回归测试，重跑应用的 [Android 输入检查](../../apps/lim/tools/ime-probe/README.md)。
