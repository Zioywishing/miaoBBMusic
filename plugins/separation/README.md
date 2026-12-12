# 人声分离 Web 插件

UVR Karaoke Fast 的实际资源名为 `UVR_MDXNET_KARA.onnx`，SHA-256 为 `e3167c87333a48548413e972a286bf40bf5694001d2853861eb1435953f02d63`，与旧原生 Fast 相同。默认精度保持 FP32。

2.2.0 在播放面板提供 −6 到 +6 半音的保速变调。混音输出使用独立的立体声 Signalsmith Stretch 实例，原调直接透传。调整音调沿用已分离的声部，离线导出保留原调。48 kHz 时变调器的输入和输出延迟合计 40 ms。

2.1 系列采用独立 Worker、WASM SIMD DSP 与静态 FP32 WebGPU 内核。实现及清理完成后才开始集中测试；最终验收状态与真实设备数据见 [执行状态](../../docs/plugin-pipeline/execution-status.md)，中间候选数据不代表完整交付通过。

2.1.10 将 GPU 完成等待间隔从 16 个 dispatch 缩短到 4 个，减少分离推理对画面提交的阻塞；模型、FP32 内核和任务大小不变。所测张量与双声部 PCM 逐字节一致，方案选择和吞吐代价见 [Android A/B 实验报告](../../docs/plugin-pipeline/android-gpu-scheduling-ab.md)。同一份插件已安装到 Linux 和 Pad，数值结果与 Linux 视频供给验证限制见 [2.1.10 安装记录](../../docs/plugin-pipeline/separation-2.1.10.md)。

插件 `createPlan` 返回分离→混合子图，显式声明主音频出口及阶段，宿主只负责通用组装。独立计算 Worker 共享模型/设备，插件内 WASM SIMD 执行 SRC/STFT/ISTFT，静态 FP32 WebGPU 执行网络。缓存/检查点归插件自身 IndexedDB；并发同键合并、两块内存复用、后台有界缓存写入。

播放二级页调整当前效果；设置二级页管理模型、缓存和自动任务。页面接收标准上下文，使用宿主主题；不持久化当前声部比例。

代码全部完成后：`npm --prefix plugins/separation ci`，`node tool/plugin-pipeline/build-web-plugins.mjs --models=/path/to/models`。构建器编译插件私有 Rust DSP 到同一份 SIMD WASM，生成 ONNX 静态图元数据并携带原始模型、许可证和运行所需资源。不存在 Android/桌面专用插件或宿主推理库。ORT 只用于构建期 ONNX 格式解析与开发参考，不进入产品推理链路。
