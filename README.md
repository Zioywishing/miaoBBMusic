# MiaoMusic

UI 实现遵守 [当前 UI 规范](docs/ui-guidelines.md)，全部 Web UI 统一使用 `border-box`，不设局部例外。

本分支包含两个使用同一套 NativeHost 的客户端。

- [MiaoBili LIM](apps/lim/README.md) 在 Linux 和 Android 上使用 TS Signals、Rust 和 Skia 构建原生界面。这里可以找到构建、真机验证与迁移边界。
- 原有 Vue 客户端使用 WebCodecs、Web Audio 和 WebGPU。Electron 和 Android WebView 复用同一套插件。以下命令适用于原有客户端。

[Web 插件流水线](docs/plugin-pipeline/README.md)记录原有 Vue 客户端的方案。MiaoBili LIM 的[插件设计边界](apps/lim/README.md#应用插件)独立维护。

```sh
npm --prefix apps/web install
npm --prefix apps/desktop install
npm --prefix plugins/separation ci
npm run dev
npm run build:web
npm run build:plugins -- --models=/path/to/models
```

Vue 客户端的插件是 manifestVersion 2 的通用 `.mbplugin`，可本地导入或订阅 GitHub Releases。主应用不包含人声分离模型/推理依赖；分离插件包自行携带 FP32 WebGPU 内核、WASM SIMD DSP、模型及许可证。插件通过标准接口自动声明子图；设置和播放使用各自的独立二级页面。
