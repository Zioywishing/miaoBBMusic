# Web 流水线工具

全部代码和废弃清理完成前，禁止执行测试、探针和基准。下列命令仅用于集中构建/验收阶段。

- `build-web-plugins.mjs --models=/directory`：编译插件 WASM DSP，生成静态 ONNX 元数据，打包同一版分离插件与示例；无产品 ORT 推理运行时。
- `check-spectral.mjs`：WASM 频谱重建、重采样通带与抗混叠验证，读取已构建 DSP。
- `verify-gpu.mjs --platform=linux --python=/path/to/reference/python`：在实际应用的 GPU 上核对完整张量及连续无缓存吞吐；Android 指定 `--platform=android --serial=exact-serial`，当前 WebView 需已转发 CDP 9225。参考环境需要 NumPy 与 ONNX Runtime CPU；默认各 5 次 GPU 与 DSP 全流程。`--batch/--commands` 仅为提交方式诊断，最终报告应使用产品默认路径。
- `generate-gpu-reference.py`：用相同实际输入谱图生成 CPU FP32 金标准；与产品 GPU 结果比对，不参与产品执行。
- `run-live-performance.mjs --platform=linux`：清空插件结果缓存，实际视频持续 45 秒并验证实时吞吐、设备缓冲事件与声部控制生效延迟；Android 指定准确 serial。
- `profile-frames.mjs --cdp=http://127.0.0.1:9225 --seconds=20`：观察实际播放的主线程 CPU、长任务、rAF 与 Canvas 绘制间隔。`--mode=compare --position=毫秒` 对比关闭分离、实际分离及缓存重播，结束恢复原播放状态，不清空用户缓存；应选未缓存区间并核对模型执行计数。`--trace=true` 另存 Chromium 原始轨迹及 GPU 等待摘要。当前 Android 定位证据见 [画面卡顿排查](../../docs/plugin-pipeline/android-frame-pacing.md)。
- `experiment-gpu-scheduling.mjs --serial=准确序列号 --order=A16,B4,B4,A16 --seconds=45 --output=独立目录`：在当前 Android 应用中临时替换计算 Worker，比较完成等待频率与任务粒度；不安装插件或改写生产文件。要求本地基线摘要与已安装版本相同、自动后台任务关闭；使用独立临时数据库，结束恢复原脚本/播放状态并删除实验数据库。以相同模型、三组完整 FP32 张量、双声部和实际播放窗口 PCM 哈希核对输出；记录无结果缓存的吞吐和帧间隔。`--trace=true` 可附加 GPU 同步轨迹。数值参考默认读取 `artifacts/plugin-pipeline/performance-v2/android-clean` 的谱图、PCM、CPU FP32 金标准及摘要。结果见 [A/B 实验报告](../../docs/plugin-pipeline/android-gpu-scheduling-ab.md)。
- `run-app-e2e.mjs --platform=linux`：连接真实 Electron CDP 9222。
- `run-app-e2e.mjs --platform=android --serial=exact-serial`：连接真实 WebView CDP 9225，全程保持亮屏，不锁屏。

`experiment-gpu-scheduling.mjs` 还支持 `--platform=linux --cdp=实际地址`，使用相同实验和缓存隔离逻辑；此时无需 Android serial。A16/B4 始终明确表示每 16/4 个 dispatch 的完成等待，与当前生产默认值无关。

实际报告同时覆盖自动子图、顺序约束、二级页面生命周期、UI、缓存未命中性能、输出正确性及原有基础功能。缓存命中性能不能代替 GPU 推理门禁。

Linux 系统导出验收由 `save-desktop-dialog.py` 操作 KDE 的实际 AT-SPI 对话框，需要系统 Python dbus 模块与桌面辅助功能总线；不依赖剪贴板或合成按键。此依赖仅属于测试工具。
