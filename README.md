# MiaoMusic

UI 实现遵守 [当前 UI 规范](docs/ui-guidelines.md)，全部 Web UI 统一使用 `border-box`，不设局部例外。

Bilibili 音视频客户端：Vue 界面与统一 WebCodecs / Web Audio / WebGPU 音视频流水线，Electron 和 Android WebView 复用同一套插件。Rust 仅提供账号、目录、存储、网络代理和插件包管理服务。

技术方案和实际状态见 [插件流水线文档](docs/plugin-pipeline/README.md)。原生媒体路线回退点为 `21ec36f`。

```sh
npm --prefix apps/web install
npm --prefix apps/desktop install
npm --prefix plugins/separation ci
npm run dev
npm run build:web
npm run build:plugins -- --models=/path/to/models
```

插件是 manifestVersion 2 的通用 `.mbplugin`，可本地导入或订阅 GitHub Releases。主应用不包含人声分离模型/推理依赖；分离插件包自行携带 FP32 WebGPU 内核、WASM SIMD DSP、模型及许可证。插件通过标准接口自动声明子图；设置和播放使用各自的独立二级页面。
