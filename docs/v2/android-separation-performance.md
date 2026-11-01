> 历史方案：当前 Web 流水线以 [plugin-pipeline](../plugin-pipeline/README.md) 为准，本文不再作为实现或验收约束。

# Android 真机分离性能（2026-10-30）

> 当前策略已更正：下述 CPU 推理方案已撤回，CPU 数据仅作为历史诊断记录。当前版本要求模型通过硬件验证，否则禁用分离。请以 [硬件推理门禁与诊断](hardware-only-separation.md) 为准。

设备 M2105K81AC，SM8250，Android 13，ARM64，约 6 GB RAM，WebView 147.0.7727.111。无线 ADB 配对和连接成功。使用真实模型及上一轮苏打绿、周杰伦音乐片段，所有推理和编码均在设备本地执行。

**Fast 模型在真实 Android 播放器中边播放边分离达到约 1.68–1.74 倍实时，累计 40 次开关通过。** 初次安装遇到系统确认超时；用户明确要求代点后，及时点击了可见的 miaoBBMusic「继续安装」弹窗，安装成功。没有卸载或清空设备上的应用。

数据见 [android-separation-benchmark.json](android-separation-benchmark.json)。原始 stderr、JSONL 和安装日志保留在 `artifacts/android-separation/`。

## 实测结果

| 配置 / 样本 | 音频时长 | 完成耗时 | 首块 PCM | 处理速度 |
| --- | ---: | ---: | ---: | ---: |
| 原 CPU 回退，Fast，苏打绿 AAC | 18.03 s | 34.14 s | 10.18 s | 0.53× |
| 原 CPU 回退，Fast，周杰伦 AAC | 18.04 s | 32.15 s | 8.01 s | 0.56× |
| 优化 CPU，Fast，苏打绿 AAC 64k / 48kHz | 18.03 s | 9.60 s | 2.66 s | 1.88× |
| 优化 CPU，Fast，周杰伦 AAC 192k / 44.1kHz | 18.04 s | 9.52 s | 2.34 s | 1.89× |
| 优化 CPU，Fast，苏打绿现场持续片段 | 90.02 s | 40.75 s | 2.76 s | 2.21× |
| 上一项之后连续运行，周杰伦 MP3 96k / 32kHz 单声道 | 18.00 s | 11.06 s | 2.97 s | 1.63× |
| 接续运行，苏打绿 FLAC 24-bit / 48kHz | 18.00 s | 11.84 s | 2.94 s | 1.52× |
| **HQ 3，周杰伦 AAC，优化 CPU** | 18.04 s | 32.25 s | 7.75 s | **0.56×，不达标** |

Fast 的完整 Native worker 流程（解码、真实模型、分片编码、队列和落盘）处理 90.02 秒用了 **41.09 秒 / 2.19×**，任务最终 `completed`，没有错误。独立片段测试均产生非静音 PCM。

短片段最后不足整窗的部分仍执行一个完整推理窗口，因此短片段总速度会低于长片段。90 秒连续测试之后再运行两种格式，用于观察持续运行后的速度，不能据此推断数小时热稳定性。

上表 AAC、MP3、FLAC 是由上一轮真实音乐转码的受控输入；FLAC 不代表恢复了原始无损音质。上表独立基准没有网络下载，也没有并行运行 WebView 视频。第一次模型准备包含 NNAPI 失败和 CPU 会话创建，后续同进程复用模型。

## 真实 Android 播放器

使用安装包内置 Vue SPA、Flutter FFI、生产 Bilibili 数据源和真实 Fast 模型，无桌面推理或 fixture 代替。两首实际输入均为 AAC、44.1 kHz、双声道，容器码率估算分别为 130 / 133 kbps。

| 视频 | 首次产出 | 首次混入 | 边播放边分离的产出速度 | 开关 | 结果 |
| --- | ---: | ---: | ---: | ---: | --- |
| 苏打绿《无与伦比的美丽》合唱现场，BV1aF41177Zk | 18.2 s | 36.8 s | 1.74× | 20 | PASS |
| 周杰伦《晴天》MV，BV1Ph41147d7 | 6.5 s | 13.6 s | 1.68× | 20 | PASS |

每首包含启动期间 4 次开关、混入后 16 次开关，再持续观察 45 秒。确认 25%、50%、75%、100% 四档增益实际进入音频图。每首视频始终为同一个 `src`，没有 pause、waiting、emptied 事件，没有页面异常或崩溃，播放时间分别推进约 91.8 / 73.5 秒。测试结束后主动取消本轮后台生产任务并返回搜索页，因此任务记录中的 `cancelled` 是清理动作，不是播放失败。

测量前暂停并预缓冲原视频 25 秒，再恢复播放后启动分离，隔离原视频 CDN 欠载的干扰；预缓冲不包含伴奏。分离启动等待期间持续原声播放。首次混入仍包含音源下载及追赶当前播放位置，不代表点击即出伴奏。

音频和视频媒体时钟采样最大差约 40.0 / 39.0 ms，不能视作采样级相位对齐。测试静音输出但运行真实解码器及混音图，没有人工盲听评分。运行中应用 PSS 抽样约 1.26 GB，结束后约 1.22 GB；模型会话缓存保留以供复用，不能据此推断多小时或多模型切换的内存上限。

原始报告为 `artifacts/android-separation/live/report.json`，附每 100 ms 播放观测、各阶段产出记录、实际音轨格式和应用日志。没有声称完整播放完两首歌曲。

## 修复内容

1. 原 Android `profile` 构建使用 debug Rust，现生产 profile / release 均编译优化 Native；fixture profile 继续使用自己的测试配置。Android 打包仅编译所需 Rust 库。
2. 模型输入有符号维度 `batch_size`，实际处理始终为 1。Android 创建会话时固定它，不修改模型文件；这符合 [ONNX Runtime 的移动端固定形状说明](https://onnxruntime.ai/docs/tutorials/mobile/helpers/make-dynamic-shape-fixed.html)。
3. 本机高通 NNAPI 仍拒绝当前 MDX 模型，原代码会直接转到 tract CPU。现在 Android 优先回退到 ONNX Runtime 的优化 ARM CPU 内核，四个推理线程、一个 inter-op 线程，关闭空转等待；失败时仍保留原 portable 回退。
4. 运行状态如实报告 `ONNX Runtime CPU`、`accelerated: false` 和 NNAPI 失败原因，不把 CPU 结果显示为 GPU 加速。
5. 增加并执行 Android 真实数据源混音压力脚本，覆盖启动时开关、动态比例、视频连续性以及边播放边分离的产出速度。

三线程版本实测 1.01–1.42×，余量较低；改为四线程后采用表中配置。额外的仅大核 taskset 对照未明显改善三线程结果，生产代码没有固定 CPU 亲和性或修改设备调度设置。

## 构建和验证

- ARM64 优化 Native 和 Flutter profile APK 构建成功，包内确认存在新 CPU 后端和最新内置 SPA。
- Native 的全部模型配置波形重建/复用缓冲、模型缓存运行后端恢复、解码取消：3 项通过。
- 随包 Android FFmpeg 工具链完整性检查通过。
- Android 独立 Native worker 90 秒真实音乐任务完成。
- APK 安装、Android WebView 真实音乐混音、累计 40 次开关、边播放边推理：通过。
- 未完成：人工听感、Android 长时资源稳定性；HQ 3 实时性能未达标。

测试包在 `artifacts/android-separation/apk/miaoBBMusic-v2-android-performance.apk`。这是开启 CDP 的 profile 测试包，使用生产数据源、优化 Native；不是商店发行包。其 SHA-256 记录在上述 JSON 和 APK 目录的 `sha256.txt`。

```bash
npm run build:web
bash apps/mobile/tool/prepare-web-assets.sh
cd apps/mobile
flutter build apk --profile --target-platform android-arm64 --dart-define=MIAOBB_ENABLE_CDP=true
```

复测时安装该包、准备合法模型和所需账号，将对应 WebView 的调试 socket 转发到本机 9225，再执行：

```bash
node apps/mobile/cdp/run-separation-mix-stress.mjs
```

实时测试应明确选用 `UVR Karaoke Fast`。HQ 3 目前未在这台设备达到实时要求，不能沿用桌面 HQ 3 的性能结论。
