# Web 流水线工具

全部代码和废弃清理完成前，禁止执行测试、探针和基准。下列命令仅用于集中构建/验收阶段。

- `build-web-plugins.mjs --models=/directory`：编译插件 WASM DSP，生成静态 ONNX 元数据，打包同一版分离插件与示例；无产品 ORT 推理运行时。
- `check-spectral.mjs`：WASM 频谱重建、重采样通带与抗混叠验证，读取已构建 DSP。
- `verify-gpu.mjs --platform=linux --python=/path/to/reference/python`：在实际应用的 GPU 上核对完整张量及连续无缓存吞吐；Android 指定 `--platform=android --serial=exact-serial`，当前 WebView 需已转发 CDP 9225。参考环境需要 NumPy 与 ONNX Runtime CPU；默认各 5 次 GPU 与 DSP 全流程。`--batch/--commands` 仅为提交方式诊断，最终报告应使用产品默认路径。
- `generate-gpu-reference.py`：用相同实际输入谱图生成 CPU FP32 金标准；与产品 GPU 结果比对，不参与产品执行。
- `run-live-performance.mjs --platform=linux`：清空插件结果缓存，实际视频持续 45 秒并验证实时吞吐、设备缓冲事件与声部控制生效延迟；Android 指定准确 serial。
- `run-app-e2e.mjs --platform=linux`：连接真实 Electron CDP 9222。
- `run-app-e2e.mjs --platform=android --serial=exact-serial`：连接真实 WebView CDP 9225，全程保持亮屏，不锁屏。

实际报告同时覆盖自动子图、顺序约束、二级页面生命周期、UI、缓存未命中性能、输出正确性及原有基础功能。缓存命中性能不能代替 GPU 推理门禁。

Linux 系统导出验收由 `save-desktop-dialog.py` 操作 KDE 的实际 AT-SPI 对话框，需要系统 Python dbus 模块与桌面辅助功能总线；不依赖剪贴板或合成按键。此依赖仅属于测试工具。
