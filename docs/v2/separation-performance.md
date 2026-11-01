> 历史方案：当前 Web 流水线以 [plugin-pipeline](../plugin-pipeline/README.md) 为准，本文不再作为实现或验收约束。

# 人声分离与连续混音验证

> 2026-10-30 补充：下面是上一轮 GPU 吞吐与开关测试，不能作为无掉帧证明。当前 Linux 默认推理策略、帧呈现测试、音质选择与安卓音频恢复见 [最新回归](playback-quality-and-smoothness.md)。

2026-10-29，Linux 本机，release Native，UVR-MDX-NET-Inst_HQ_3，WebGPU / Vulkan。显卡 PCI 标识为 AMD Ellesmere（RX 470/480/570/580/590 系列），不能仅凭该标识确定具体型号。数据见 [separation-benchmark.json](separation-benchmark.json)。

## 行为和实现

- 分离启动时继续原声播放；伴奏覆盖当前播放位置后渐入。开启、关闭和调整比例均不替换视频 `src`，不重建视频 MSE，也不主动暂停视频。
- 混合公式为 `(1 - 比例) × 原声 + 比例 × 伴奏`，范围 0–100%。40 ms 增益渐变抑制突变，统一主音量控制两路输出。
- 独立音频 MSE 只缓冲前方 12 秒、保留后方 6 秒，以视频时间为主。伴奏缺帧、尚未追上或不同步时退回原声。关闭增强释放音频消费者；取消后台任务仍是侧栏内独立操作。
- 异步操作有代次和取消保护；反复开关复用同一 AudioContext，释放旧 SourceBuffer、计时器和 artifact lease。
- Native STFT/ISTFT 复用 FFT 计划、窗口、归一化数组和工作缓冲，移除逐帧分配；保持现有模型与时间戳语义。增加 FLAC 解码支持。
- 音源下载最多尝试主地址及两个备用 CDN，取消后不继续重试；保留可识别的失败类别。
- `npm run dev` 默认构建并运行 release Native，前端仍热更新。调试 Rust 可设置 `MIAOBB_NATIVE_PROFILE=debug`。

## 四首真实视频

每首经历启动期间 4 次开关、伴奏就绪后 16 次开关；动态比例覆盖 25%、50%、75%、100%，采样确认真实音频图中这些增益均生效。请求 1080P / 720P 是视频画质；下面单独记录实际下载音轨，避免将视频画质当作音质。

| 音乐 | 类型 / BVID | 音轨容器估算码率 | 首次产出 | 首次混入当前播放位置 | 开关 |
| --- | --- | ---: | ---: | ---: | ---: |
| 苏打绿 / 鱼丁糸《小情歌》 | 官方 MV / BV1q44y1T79h | 130 kbps | 17.6 s | 20.8 s | 20 |
| 苏打绿《无与伦比的美丽》 | 合唱现场 / BV1aF41177Zk | 130 kbps | 18.1 s | 26.8 s | 20 |
| 周杰伦《晴天》 | MV / BV1Ph41147d7 | 133 kbps | 72.7 s | 127.1 s | 20 |
| 周杰伦《七里香》 | 现场 / BV1Fu41117eJ | 319 kbps | 17.5 s | 25.0 s | 20 |

实际输入均为 AAC-LC、44.1 kHz、双声道；码率取 ffprobe 容器总码率，包含封装开销。四份成功记录合计 80 次开关，视频时间持续推进，没有视频 pause、emptied、src 替换、页面异常或 renderer 崩溃。音频/视频媒体时钟采样最大差约 35.7–40.2 ms；这不是逐采样相位对齐的证明。

这是修复后的成功复测汇总，并非隐去早期失败后声称单次全绿：首次测试发现部分 CDN 下载失败，补上备用地址后复测；720P 测试曾把尚未完成的画质切换和网络缓冲暂停计入混音，现等待画质切换完成并预缓冲原视频后开始测量。早期失败报告保留在 artifacts 中。预缓冲不包含分离音频，分离仍在测量开始后启动。

原始成功记录分别在：

- `artifacts/separation-mix-retest/report.json`：小情歌。
- `artifacts/separation-mix-four/report.json`：无与伦比的美丽、晴天。
- `artifacts/separation-mix-quality-settled/report.json`：七里香。

测试静音输出但运行真实视频/音频解码器和混音图；未进行人工盲听或分离质量评分。四首均只覆盖启动及开关测试时间段，没有声称完整听完四首。

## 不同格式和采样率

从《无与伦比的美丽》和《晴天》各取 45 秒起的 18 秒片段，生成受控转码输入。FLAC 是从已有有损源转码，用于验证 24-bit / 48 kHz 解码兼容性，不代表恢复了无损音质，也不是 Bilibili 原生无损音轨。

| 输入 | 苏打绿耗时 / 首块 PCM | 周杰伦耗时 / 首块 PCM |
| --- | ---: | ---: |
| AAC 64 kbps，48 kHz，双声道 | 9.210 / 2.502 s | 8.963 / 2.261 s |
| AAC 192 kbps，44.1 kHz，双声道 | 8.967 / 2.267 s | 8.968 / 2.269 s |
| MP3 96 kbps，32 kHz，单声道 | 8.953 / 2.250 s | 8.955 / 2.252 s |
| FLAC 24-bit，48 kHz，双声道 | 8.954 / 2.266 s | 8.981 / 2.267 s |

全部产生非静音 PCM，时长约 18 秒；总体处理速度 1.96–2.01 倍实时，包含最后一个不足整窗的片段。首样本包含本进程首次模型准备（0.185 s），后续复用模型；未清除驱动缓存，不能将它称为完全冷启动。解码约 15–31 ms。测试输入已在本地，不含网络下载及播放器追赶。

## 回归和复现

前端 101 项测试、类型检查、依赖边界、UI 规则和生产构建通过。Native 验证覆盖所有模型配置的波形重建、连续复用 FFT 后的静音污染、解码取消、任务恢复、下载备用地址及取消、生产 dispatcher。生产 dispatcher 14 项通过，1 项公网模型下载按原配置忽略。

真实视频压力测试要求已启动本地 Vite（4173），release Native、已安装模型和 FFmpeg。使用隔离数据目录；可选只读复制本机登录态，结束后删除隔离认证数据库，不修改原配置：

```bash
cargo build -p miaobb-native-host --release
MIAOBB_STRESS_MODELS="$HOME/.config/miaobbmusic-desktop/models" \
MIAOBB_STRESS_SESSION_DB="$HOME/.config/miaobbmusic-desktop/user-data.sqlite3" \
node apps/desktop/cdp/run-separation-mix-stress.mjs
```

本地片段基准（不下载模型）：

```bash
cargo build -p miaobb-native-core --example benchmark_separation --release
LD_LIBRARY_PATH="$PWD/target/release${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" \
target/release/examples/benchmark_separation \
  "$HOME/.config/miaobbmusic-desktop/models/UVR-MDX-NET-Inst_HQ_3.onnx" \
  artifacts/local-benchmark /absolute/path/to/audio.m4a
```

## 剩余边界

目前仍需下载完整音源并完成解码，再开始分块推理。最慢一次首次混入 127 秒表明端到端启动仍有优化空间；本地 2 倍实时不能等同于点击即出伴奏。等待期间原声持续播放。这里没有与旧版本进行同条件速度对照，因此不报告加速百分比。

网络导致原视频欠载仍可能暂停播放；本次消除的是分离开关主动暂停视频的路径。独立媒体时钟的混音未达到采样级同步，部分比例下的音色、相位感仍需听感验证。Windows、Android 真机、其他模型及更长时间资源稳定性未在本轮验证。

后续已完成 Android 真机独立推理、完整 Native worker 和播放器真实音乐 40 次开关测试，见 [Android 性能记录](android-separation-performance.md)。Fast 在边播放边分离时达到约 1.68–1.74 倍实时，HQ 3 未达标。
