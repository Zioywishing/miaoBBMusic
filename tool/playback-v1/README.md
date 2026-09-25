# Playback v1 自测入口

这些入口验证新媒体链路，不启动生产 fixture fallback，也不代表完整发行门禁。运行环境为仓库根目录。

## 桌面 M0

前置：已安装项目 Electron/Playwright/TypeScript 依赖、本机 FFmpeg（H.264/AAC）、PipeWire 的 pw-cli/pw-dump、可用桌面 DISPLAY。

```sh
node tool/verify-playback-v1.mjs --m0-desktop
```

脚本生成独立素材目录、创建只供该测试使用的虚拟输出，运行正常/静音/错轨三个场景并清理虚拟输出。不会采集麦克风，也不修改系统默认音频输出。错误注入场景的内部 runner 应失败；外部门禁只有在预期检测器确实失败时才判该项通过。

证据写入 `artifacts/playback-v1/<UTC runId>/`。`results.json` 的 scope 为 M0 desktop，releaseAcceptance 始终明确为 NOT_RUN。请勿把该脚本用于声称完整验收通过。

## 独立队列与网关

```sh
cargo test -p miaobb-native-core --release --test separation_queue --test media_gateway
```

## 真实模型分片

```sh
cargo run -p miaobb-native-core --release --example separate_segmented -- /absolute/input.wav /absolute/model.onnx /absolute/new-output-dir
```

输出目录必须不存在，防止混用前一次证据。该入口使用主机 FFmpeg，输出 `progress.json` 和原子提交的分片；不依赖播放会话。不证明歌曲效果或 Android 编码可用。

端到端模型 MSE probe 使用 `apps/desktop/cdp/run-mse-probe.mjs`，通过 `MIAOBB_REAL_MODEL` 指定模型、`MIAOBB_M0_MEDIA` 指定生成的媒体目录、`MIAOBB_M0_OUTPUT` 指定新的证据目录。当前该探针的真实输入固定为 `artifacts/playback-v1/m0/input.wav`（18 秒），应先按执行记录生成输入；不是通用播放器。

## Android Flutter/WebView M0

在 `apps/mobile` 构建独立 debug 包：

```sh
MIAOBB_MEDIA_PROBE=1 flutter build apk --debug --target=test_support/main_media_probe.dart --target-platform=android-arm64
```

包名为 `com.miaobb.music.miaobbmusic_mobile.mediaprobe`。仅在设备允许安装后安装；不要用清理用户数据或卸载正式应用解决安装限制。

通过 `adb -s DEVICE reverse tcp:18765 tcp:18765` 转发媒体服务，启动 probe 后将它的 `webview_devtools_remote_PID` 转发到本机 9228。在仓库根目录运行：

```sh
MIAOBB_PROBE_PORT=18765 MIAOBB_PROBE_CDP=http://127.0.0.1:9228 MIAOBB_M0_MEDIA=/absolute/generated/media MIAOBB_M0_OUTPUT=/absolute/new-evidence-dir node apps/desktop/cdp/run-mse-probe.mjs
```

该模式复用同套媒体逻辑，输出 audioCapture=NOT_RUN；需要额外真机声音采集才可验收音频。默认测试 URL 为 localhost，不暴露局域网媒体服务。

## 可重复 Android 输出门禁（新增）

用户已授权本次会话通过 ADB 修改设置及模拟点击。安装辅助脚本只确认已识别的 miaoBBMusic 安装/投屏提示，不清空数据或卸载正式应用。

```sh
python3 tool/build-media-toolchain.py android
python3 tool/playback-v1/android-probe.py DEVICE install
node tool/verify-playback-v1.mjs --m0-android DEVICE
```

新门禁自动完成 ADB 转发、应用自身 UID 的播放输出捕获及停止、基线/静音/错轨三组测量。debug 服务不读取麦克风；暂时将应用级捕获策略设为 ALLOW_CAPTURE_BY_ALL，结束时恢复。Chromium 某些版本初始化时会把该策略设为 SYSTEM，若不处理，会得到全零 PCM。仅允许 debug 包包含此服务。

音频检测按用例记录的文件字节区间采样，不能用上一场或后续场景的声音满足当前断言。`mse-probe.json` 记录控制用例和区间，`output.json` 记录实际输出频谱，顶层 `results.json` 才判断注入是否被准确识别。直接 CDP runner 的 `audioCapture=NOT_RUN` 指它未自行启动录音；Android 的独立采集结果以同目录 `output.json` 为准。

## 随包工具链和独立 worker

```sh
python3 tool/build-media-toolchain.py linux
cargo test -p miaobb-native-core --release --test fragmented_media --test separation_worker
cargo run -p miaobb-native-core --release --example run_separation_job -- /absolute/input.wav /absolute/model.onnx /absolute/bundled/ffmpeg /absolute/job-data
```

固定 FFmpeg 7.1.5 源码哈希，禁用 GPL/nonfree 和外部网络协议。Android 通过 nativeLibraryDir 执行随包 PIE，Linux 使用 resources/native/media；发行包携带对应源码、LGPL 文本、构建脚本和编译配置。单轨 AAC-LC / AVC 初始化和分片时间字段由 Native 校验，片段与清单落盘后原子发布。

worker 示例直接使用持久化队列，释放请求方后执行真实模型。暂停/进程重建使用新 generation 重新计算，不复用旧编码器状态；当前尚未实现利用 PCM 检查点跳过已推理窗口的优化。Host/自动规则/Android 前台任务服务仍待接入，不能以该 CLI 冒充后台执行验收。

## 音画同步技术门禁

```sh
python3 tool/playback-v1/run-sync-gate.py desktop
python3 tool/playback-v1/run-sync-gate.py android --device DEVICE
```

生成每秒一次的白帧/音频脉冲，按源序号配对，避免周期信号的最近邻匹配把 500ms 错位折返。画面依据实际 canvas 内容和 requestVideoFrameCallback 呈现时间；声音依据应用输出捕获 PCM。Android 使用 AudioRecord 单调时钟，桌面使用 FFmpeg Pulse wallclock PTS；先排除采集器前 2 秒的时钟收敛区间，时钟 P95 不确定度必须低于 10ms，媒体偏差仍要求 P95≤80ms、最大≤150ms。注入后必须有超过 400ms 的实测偏差，且增量在 500±60ms 内，不能用采集失败冒充“抓到了错位”。

这是操作系统输出与合成器时间戳的技术测量，不包含物理屏幕/扬声器传输延迟，不替代真实音乐、发行包和长时测试。

## 无 WebView 的 Android 后台模型技术样例

先执行 `bash tool/playback-v1/build-android-worker-probe.sh`，再构建安装 probe APK。debug 前台服务执行随包 worker；API 35+ 使用 mediaProcessing，旧版本使用 dataSync。输入为 probe 私有目录中的 `probe-input.wav` 和保留模型原始名称的 `UVR_MDXNET_KARA.onnx`。

启动 `.SeparationProbeActivity` 后移除该 probe 包的所有界面任务；`SeparationProbeService` 持有有超时的 CPU 唤醒锁执行真实 worker。结果写入 `files/probe-job-status.json`、`probe-job-output.json`。该样例用于证明平台执行方式，不代表正式任务调度、通知 UX 或进程被杀后的恢复已接线。


Production media integrity gate:

```sh
python3 tool/playback-v1/verify-media-toolchain.py target/media-toolchain/linux/bin target/media-toolchain/linux/bin/media-toolchain-notices
python3 tool/playback-v1/verify-media-toolchain.py apps/mobile/android/app/src/main/jniLibs/arm64-v8a apps/mobile/android/app/src/main/assets/media-toolchain-notices --android
```

Both release package verification scripts run the same audit on extracted package bytes. An appended-byte corruption test is recorded in `artifacts/playback-v1/media-hash-fault.json`. Passing this check alone does not approve a release.

For the continuous marker gate use `--seconds 603`; it requires at least 600 consecutive paired markers. Desktop runs preserve `audio-topology.jsonl` to identify other streams entering the isolated sink. Missing/duplicate audio or video markers fail the gate; they are not discarded as outliers.
