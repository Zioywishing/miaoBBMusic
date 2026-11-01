> 历史方案：当前 Web 流水线以 [plugin-pipeline](../plugin-pipeline/README.md) 为准，本文不再作为实现或验收约束。

# Pad OpenCL 人声分离

> 后续现场发现另一首 MV 的原声播放启动问题，GPU 推理仍正常；原因、修复及同片实测见 [Pad 当前播放卡住的诊断](pad-playback-gap-diagnosis.md)。本文的 GPU 通过记录不代表所有媒体时间轴都已覆盖。

2026-10-31。M2105K81AC（SM8250 / Android 13）已通过完整 Fast 模型的 GPU 推理及真实音乐流式分离。原 NNAPI 失败的判断仅适用于那条后端路径。

## 实现

- Android 使用固定版本 [MNN 3.6.2](https://github.com/alibaba/MNN/tree/7e3c6fb5225d3ccf22807ee641332669df34650d) 的 OpenCL buffer 后端，FP32 精度；桌面硬件后端保持原路径。
- 首次使用时，在设备上将已校验的 ONNX 转成 MNN 图。转换是一次性图处理，不是音频推理；转换文件按原模型 SHA-256 和运行库版本缓存，原始模型和许可不改变。
- `tool/patches/mnn-gpu-only.patch` 在运行库创建实际执行算子时拒绝 CPU 回退，检查发生在执行包装与数据拷贝前。`MIAOBB_GPU_TRACE=1` 可记录实际算子后端。
- C ABI 边界位于 `native/gpu`，核心 Rust crate 继续禁止 unsafe。动态加载库、句柄和销毁集中在这个边界，调用方通过模型 Mutex 串行使用会话。
- 初始化须通过实际 GPU warm-up 才上报可用；编译失败、执行失败或非有限输出均返回硬件错误，不切 CPU。
- Android 处理版本增加 `opencl-fp32-v1`，避免用旧 CPU 分离 checkpoint 代替 GPU 实测。播放器仍由原视频提供时钟，分离在后台生成音轨。

构建入口 `apps/mobile/tool/build-rust-android.sh` 会调用 `tool/build-android-gpu.py`，获取并核对固定源码 commit、应用禁止回退补丁、编译 GPU 运行库和本机转换器。运行库许可及 protobuf 许可随 APK 打包。Android 清单声明可选的 `libOpenCL.so`，没有该驱动的设备仍可安装并得到不可用状态。

## 算子与精度

完整 Fast 图的实际执行记录包含 175 个算子，全部 `backend=3`（OpenCL）：Raster 48、Convolution 62、Scale 22、ReLU 22、BinaryOp 16、Deconvolution 5。22 个原 MatMul 经转换被表示为 GPU 卷积。记录在 `artifacts/pad-gpu/strict-fp32.log`。

固定随机输入与原 ONNX FP32 参考输出比较：相对 L2 误差 `3.3852e-6`，最大绝对误差 `1.0908e-5`，输出全部有限。参考路径仅用于离线数值对照。普通混合精度误差较大，因此产品采用 FP32；数据在 `strict-accuracy.json`、`accuracy-high.json`，未把速度更快的低精度结果当作最终成绩。

## 无播放器的真实音乐基准

数据在 `artifacts/pad-gpu/music-benchmark.json`。全部生成非静音 PCM，provider 为 `MNN OpenCL GPU`、`accelerated:true`。AAC / MP3 / FLAC 是受控转码输入，FLAC 不表示恢复源音频的无损信息。

| 输入 | 音频时长 | 全流程速度 | 后续输出速度 |
| --- | ---: | ---: | ---: |
| 苏打绿 AAC 64k / 48kHz，首次编译 | 18.03 s | 0.77× | 1.75× |
| 周杰伦 AAC 192k / 44.1kHz，已加载模型 | 18.04 s | 1.94× | 1.77× |
| 周杰伦 MP3 96k / 单声道，已加载模型 | 18.00 s | 2.10× | 1.89× |
| 苏打绿持续片段，已有内核缓存、新进程 | 90.02 s | 2.29× | 2.47× |
| 周杰伦 FLAC 24-bit / 48kHz，已加载模型 | 18.00 s | 1.93× | 1.75× |

完整约 5.78 秒窗口的 FP32 GPU 执行约 2.16–2.30 秒；短片末块仍需整窗推理，会降低短片速度。首次模型准备约 13.9 秒，已有内核缓存后约 2.67 秒。安装包内首次读取插件状态（含本机转换、编译、warm-up）约 14.94 秒。不能把冷启动开销省略后声称立即可用。

## 播放器验证

真实安装包及内置 Native 已在 Pad 上返回 `MNN OpenCL GPU / accelerated:true`，且由应用自己的转换器创建了模型缓存。`artifacts/pad-gpu/app-first-probe.json` 记录首次检查；播放器持续播放、音轨混合及返回重进结果将在同目录的实机报告中记录。

实际播放器结果（Fast，GPU，测试前手动预缓冲；测量区间在预缓冲之后）：

| 视频 | 开关轮数 | 实际持续生产速度 | 视频帧 / 丢帧 | 暂停 / waiting / emptied | 混合最大时钟差 |
| --- | ---: | ---: | ---: | --- | ---: |
| 苏打绿《无与伦比的美丽》现场 | 20 | 2.20× | 1834 / 22（1.20%） | 0 / 0 / 0 | 38.04 ms |
| 周杰伦《晴天》MV，首次新 GPU 任务 | 20 | 2.17× | 1872 / 1（0.05%） | 0 / 0 / 0 | 37.68 ms |

苏打绿仍有少量掉帧，不能称零掉帧。周杰伦复测因已生成的 GPU checkpoint 重放得到了 4.39×，此值不作为新推理成绩。原始数据分别在 `live/report.json` 与 `live-initial/report.json`。首轮苏打绿观测脚本把预期的 `ARTIFACT_NOT_READY` 当成失败；已修正观察等待逻辑并完整重跑，失败记录保留。

`quality-reentry/android-quality-audio.json` 两首视频均 PASS：标准 / 高品质 AAC、低 / 高分辨率各实际切换；混合比例 0 / .25 / .5 / .75 / 1 均输出非零信号；各追加 10 轮开关；返回详情后重新进入同一视频，再次启用分离，硬件状态仍为 GPU，原声及伴奏混合信号均非零、视频未静音且在播放。GPU 可用性与音频测量同时验证，未把单纯可点击的开关当作成功。

最终安装包重新安装、进程重建后，第一次在视频播放期间打开侧栏，GPU 验证约 3.64 秒；原视频由 2.51 秒前进至 7.37 秒，期间没有 pause / waiting / emptied，混合输出 RMS 约 0.0235。返回后再次进入，模型验证约 40 ms，混合 RMS 约 0.0629，GPU 状态保持可用。最终报告 `final-installed-smoke.json` 的源码版本与安装包一致。该轮返回详情曾遇到一次视频信息请求失败，界面重试后恢复；此网络失败记录保留在报告中，没有将其作为 GPU 推理成功或失败的证据。

本轮核心 DSP / 能力状态测试 5 项通过，Native host 集成测试 15 项通过、1 项忽略；前端构建、类型和架构检查通过。Android 生产依赖树不再包含 ONNX Runtime 或 tract；旧 NNAPI 程序仅保留为开发诊断 example。
