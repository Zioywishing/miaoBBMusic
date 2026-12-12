# Android 分离时的画面卡顿排查（2026-11-01）

结论：真机复现了分离时的短暂卡顿。当前证据指向 **GPU 推理与画面提交争用，渲染主线程被 GPU 同步等待阻塞**；没有发现分离数值计算跑在 UI 主线程，也没有发现主线程 CPU 满载。平均接近 30fps 和无音频再缓冲，仍会掩盖 100ms 左右的短暂停顿。

本轮新增诊断工具和记录，未修改生产线程、GPU 内核或调度参数，也不将这次定位记为修复完成。

## 条件与对照

- Xiaomi Pad 5 Pro，M2105K81AC，Android 13，WebView 147，Adreno 6xx；屏幕和应用持续可见。
- 设备实际安装的分离插件 **2.1.9**，UVR Karaoke Fast / FP32。
- 当前真实视频 `BV1PV4y1u7eT`，1920×1080，同一音视频源、同一播放区间分别关闭分离、实际分离、重播已缓存的分离结果。
- 不清除用户缓存。通过插件计数确认实际推理轮有 4 次模型执行、0 次结果缓存命中；缓存轮有 0 次模型执行、3 次命中。统计不包括各轮起播等待。
- 两轮对照各三组，每组约 20 秒。第一轮记录 Chromium trace；第二轮关闭完整 trace，保留相同的轻量页面探针、CDP 主线程 CPU 采样及 Performance 计数。

第二轮数据：

| 指标 | 关闭分离 | 实际推理 | 缓存播放 |
| --- | ---: | ---: | ---: |
| 采样时长 | 20.150s | 20.182s | 20.099s |
| Canvas 绘制 / 应用丢弃帧 | 605 / 0 | 601 / 5 | 603 / 0 |
| 超过 50ms 的主线程长任务 | 0 | 5（54–103ms） | 0 |
| rAF 回调间隔 p99 / 最大值 | 16.8 / 33.3ms | 66.7 / 150ms | 16.8 / 16.8ms |
| 两次 Canvas 绘制间隔最大值 | 42.6ms | 104.4ms | 43.9ms |
| `drawImage` 调用耗时 p99 / 最大值 | 3.9 / 7.9ms | 3.7 / 8.8ms | 3.7 / 5.4ms |
| 主线程任务忙碌比例 | 19.5% | 18.2% | 19.4% |
| 设备音频再缓冲 | 0 | 0 | 0 |

任务忙碌比例来自 CDP `TaskDuration`，包含浏览器任务及采样开销，不等于整个应用或设备 CPU 利用率。rAF 与 Canvas 统计也不是物理面板实际 present 计数。

## 直接证据

第一轮 trace 中：

- `CrRendererMain` 有 7 次 `CommandBufferProxyImpl::WaitForToken`，最长三次为 **82.205 / 79.105 / 59.451ms**，对应线程 CPU 时间仅 **5.787 / 2.514 / 3.566ms**。等待占据了绝大部分墙钟时间。
- 同期 `Chrome_InProcGpuThread` 的 Worker 命令刷新 `CommandBufferStub::OnAsyncFlush` 最长 **132.500ms**，对应 CPU 时间 **1.473ms**；38 次超过 16ms，19 次超过 50ms。
- 关闭分离和缓存播放均没有上述渲染主线程 token 等待；GPU 命令刷新最大分别约 **8.4 / 13.8ms**。
- 实际分离轮主线程有 4 次长任务，rAF 最长间隔 116.7ms；关闭分离和缓存轮均没有长任务。关闭完整 trace 后再次复现，排除了完整轨迹录制是唯一来源的解释。

`drawImage` 的 JS 包装计时不能涵盖浏览器后续的资源提交与同步，因此只检查这段函数耗时会漏掉卡顿。这里定位到了 GPU 提交和同步这一层；尚未把每次等待精确对应到单个模型算子，也未证明某个新的提交批次大小最优。

## 当前线程边界与优化方向

1. `apps/web/src/playback/pipeline.worker.ts` 执行解码和处理图；`plugins/separation/web/engine.js` 再创建插件自己的计算 Worker。SRC/STFT/ISTFT、模型准备、WebGPU 推理与缓存均在 Worker。主线程不执行这些数值循环。
2. `apps/web/src/playback/WebPipeline.ts` 的 `presentVideo()` 仍在主线程绘制 Canvas；音频包、播放时钟及反压消息也经过该线程。GPU 等待会拖延这些消息的处理，即使 CPU 计算量很小。
3. 优先实验 `plugins/separation/web/mdx-gpu.js` 的 GPU 工作粒度和提交边界。当前逐步提交、每 16 个 dispatch 等待完成；dispatch 的耗时差异很大，固定计数无法保证显示延迟。需要同时测 GPU 最长连续工作、rAF/绘制间隔、无缓存推理吞吐及 FP32 正确性，不能只看平均实时倍率或简单增加 Worker 数量。
4. 可另行评估 OffscreenCanvas 呈现与 Worker↔AudioWorklet 直连，减少 UI 主线程对媒体输送的影响。它们仍共享 GPU，不能据此保证消除视频卡顿；本轮没有引入这些架构改动。

## 工具与原始记录

`tool/plugin-pipeline/profile-frames.mjs` 默认只观察当前播放，不改变播放状态。对照模式暂时切换处理图和位置，在 `finally` 恢复原节点、位置和播放意图；不清空缓存、不替换安装包。选择尚未播放的区间，并检查报告中的模型执行/缓存命中差值，避免把缓存重播误记成实际推理。

```bash
node tool/plugin-pipeline/profile-frames.mjs --mode=observe --seconds=20 --cdp=http://127.0.0.1:9225
node tool/plugin-pipeline/profile-frames.mjs --mode=compare --seconds=20 --position=901680 --output=artifacts/plugin-pipeline/frame-profile/android-ab-no-trace
node tool/plugin-pipeline/profile-frames.mjs --mode=compare --seconds=20 --position=601120 --trace=true --output=artifacts/plugin-pipeline/frame-profile/android-ab
```

复测要更换未缓存区间；上述区间在本次测试后已缓存。每次使用新的输出目录保存独立报告。`--trace=true` 生成较大的 Chromium 原始轨迹和 GPU 等待摘要；每轮均保存主线程 `.cpuprofile`、原始 rAF/绘制/长任务样本与播放器/模型计数。

- [完整 trace 对照报告](../../artifacts/plugin-pipeline/frame-profile/android-ab/report.json)
- [关闭完整 trace 的对照报告](../../artifacts/plugin-pipeline/frame-profile/android-ab-no-trace/report.json)
- [分离轮 Chromium 轨迹](../../artifacts/plugin-pipeline/frame-profile/android-ab/separation.trace.json)
- [分离轮主线程 CPU 采样](../../artifacts/plugin-pipeline/frame-profile/android-ab-no-trace/separation.cpuprofile)

这些是本机诊断产物，不是新的发行验收。结论限于该平板、模型和所测区间；未覆盖其他安卓机型、首次模型冷加载或长时温控场景。

后续已完成 GPU 等待频率与任务粒度的对照实验，见 [A/B 实验报告](android-gpu-scheduling-ab.md)：每 4 个 dispatch 等待一次的候选在本机 ABBA 复测中明显改善卡顿，所测输出逐字节一致；实验结束仍恢复原生产策略。
