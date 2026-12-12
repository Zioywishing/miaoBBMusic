# Android GPU 调度 A/B 实验报告（2026-11-01）

**建议采用 B4：每 4 个 GPU dispatch 等待完成一次，保留现有内核与任务大小。** 在本机 A→B→B→A 的实际视频复测中，两组各约 90 秒：主线程长任务从 25 次降到 0，应用丢帧从 30 降到 0；处理窗口中位耗时增加约 **12.2%**，仍有 **2.39× 实时**的吞吐。所测完整张量、双声部与播放链路 PCM 均与原方案逐字节一致。

这是实验阶段的结论；当时**没有把候选写入生产代码或安装包**，各轮临时脚本、独立缓存数据库和播放状态均恢复/清理。后续按用户要求已发布本地插件 2.1.10 并安装到 Linux、Pad，见 [安装与验证记录](separation-2.1.10.md)。

## 实验控制

- 同一 Xiaomi Pad 5 Pro（M2105K81AC），Android 13 / WebView 147 / Adreno 6xx，应用始终可见；每轮结束 Android Thermal Status 均为 0。
- 已安装插件 2.1.9，UVR Karaoke Fast，FP32；模型 SHA-256 为 `e3167c87333a48548413e972a286bf40bf5694001d2853861eb1435953f02d63`。重建本地基线后，先核对计算 Worker 摘要与已安装版本完全相同，避免比较不同版本。
- 同一真实视频 `BV1PV4y1u7eT`、1080P、相同音源和区间，起点 1202.240 秒（按 5.78 秒模型窗口对齐），1× 播放。各轮重新创建模型会话，以相同数值验证负载预热后开始播放，起播等待不计入稳态采样。
- 每轮计算缓存使用独立临时 IndexedDB，保留正常缓存查找与异步写入开销；用户缓存不清除。所有采样轮结果缓存命中数均为 0，确实执行模型推理。
- 页面探针记录长任务、rAF、Canvas 绘制与播放器计数；主结果不录完整 Chromium trace，另做附加轨迹实验。主线程 CPU 采样开销在 A/B 中相同。

## 候选筛选：每种约 20 秒

| 方案 | 改动 | 长任务 / 丢帧 | rAF 最大间隔 | 5.78s 窗口处理 p50 | 实时倍率 |
| --- | --- | ---: | ---: | ---: | ---: |
| A16（原方案） | 每 16 个 dispatch 等待；矩阵 64 平面，Winograd 最大 4096 tiles | 1 / 1 | 116.6ms | 2.150s | 2.69× |
| **B4** | **只把完成等待间隔改为 4** | **0 / 0** | **50.1ms** | **2.422s** | **2.39×** |
| C1 | 每个 dispatch 都等待完成 | 0 / 0 | 16.8ms | 3.748s | 1.54× |
| D4small | 每 4 个等待；矩阵拆为 16 平面，Winograd 最大 1024 tiles | 0 / 0 | 16.9ms | 3.134s | 1.84× |

各方案此轮均完成 4 次推理，0 结果缓存命中、0 设备再缓冲；窗口耗时各取 4 个完成样本，包含 DSP、GPU 完成/读回、重建及正常插件开销。C1、D4small 更平滑，但相对 A16 的处理耗时分别增加约 74% / 46%，吞吐余量损失明显，因此选择改动最小的 B4 继续复测。

## A→B→B→A 复测：每轮约 45 秒

反向切回原方案后卡顿重新出现，两轮 B4 均无长任务和应用丢帧。

| 轮次 | 方案 | 采样时长 | 长任务 | 丢帧 | rAF 最大间隔 |
| --- | --- | ---: | ---: | ---: | ---: |
| 1 | A16 | 45.129s | 13 | 18 | 149.9ms |
| 2 | B4 | 45.183s | 0 | 0 | 66.7ms |
| 3 | B4 | 45.094s | 0 | 0 | 50.1ms |
| 4 | A16 | 45.229s | 12 | 12 | 133.4ms |

合并同方案原始样本后：

| 指标 | A16 | B4 |
| --- | ---: | ---: |
| 采样时长 | 90.358s | 90.277s |
| 主线程长任务 | 25（最长 114ms） | **0** |
| Canvas 绘制 / 应用丢帧 | 2681 / 30 | **2708 / 0** |
| rAF 间隔 p99 / 最大值 | 66.7 / 149.9ms | **16.8 / 66.7ms** |
| 两次 Canvas 绘制间隔最大值 | 116.7ms | **49.8ms** |
| 模型执行 / 结果缓存命中 | 16 / 0 | 16 / 0 |
| 完成窗口处理 p50 / p95（各 16 个样本） | 2.158 / 2.216s | 2.421 / 2.628s |
| GPU 完成/读回 p50 | 2.006s | 2.255s |
| 处理实时倍率（5.78s ÷ 处理 p50） | 2.68× | **2.39×** |
| 设备再缓冲 | 0 | 0 |

B4 保留 313 个 dispatch/窗口与原有内核，只缩短连续提交的完成等待边界。约 12.2% 的处理时间代价换来了明显更稳定的呈现；仍不能承诺每个动画回调都在 16.7ms 内，也不能从短时数据推断多小时性能。

## 输出是否改变

**本次测试没有发现任何输出变化，验证强于“误差很小”：A/B 的 SHA-256 完全一致。**

1. 完整模型输出：实际音乐谱图、全零谱图、同一音乐谱图乘 0.37 三种输入，每种输出 **2,097,152 个 FP32 值**。B4、C1、D4small 均与 A16 逐字节一致；ABBA 复测中 A、B 的重复运行也全部一致。
2. 固定真实音乐样本经过完整 `infer` 路径后的双声部：人声和伴奏各 **554,880 个 FP32 值**，所有候选及重复运行均逐字节一致。两声部重建原 PCM 的最大误差均为 **1.49e-8**。
3. 实际视频播放链路：每轮 B4 与首轮 A16 对比 **9 个相同媒体音频窗口**的缓存人声 PCM，**4,993,920 个 FP32 值**全部逐字节一致。另有 1 个固定数值样本也一致，原始比较记录因此显示 10 个公共窗口。窗口包含播放链路的有界预取，不代表额外播放了 52 秒。
4. CPU FP32 金标准交叉核对：实际音乐完整张量相对 L2 为 **1.18185e-6**，各候选与原方案相同。这个非零差异是原有 GPU 执行器相对 CPU 金标准的差异，没有因本次调度实验扩大。

实际音乐张量摘要为 `c60a89e1d4db998d0474f0c5143e97f57134c63977c0312df769560b9974db74`；人声为 `db1fabf08d2b262aecd9e0f12eef6d448a083aa8ed892a73e354db88259ec6f3`，伴奏为 `997f097aeeebf61813ef2a37e93eb2e1f3a302321dc9e9d817f1052512c85fda`。全部样本有限，没有 NaN/Inf。

B4 只改变等待频率，没有修改模型、权重、FP32 精度、算子、累加顺序、重采样、混音或时间戳。上述逐字节结论限于本机所测输入；不把有限样本视作对所有设备和输入的穷尽证明。

## 附加 GPU 轨迹

另以每组约 12 秒的短窗口记录 Chromium trace，只用于核对机制，不混入上面的无完整 trace 性能结果：

| 轨迹指标 | A16 | B4 |
| --- | ---: | ---: |
| 渲染主线程 `WaitForToken` | 2 次，最长 26.650ms | **0 次** |
| GPU 服务线程命令刷新 p99 / 最大值 | 13.839 / 104.425ms | 7.750 / 78.945ms |
| rAF 间隔最大值 | 83.4ms | 33.4ms |

这支持“缩短完成等待边界，减少 GPU 工作阻塞 UI 资源提交”的解释。B4 仍有 GPU 服务线程长刷新，不能据此声称所有 GPU 长任务都消失；这组短轨迹本身两轮均无主线程长任务，也没有替代 90 秒 ABBA 的尾部样本。详细原始轨迹保存在附加轨迹报告的各 trial 目录中。

## 复现与产物

工具只在当前调试会话中将插件的 `compute.worker.mjs` URL 指向临时脚本，通过插件自己的计算 Worker 执行候选。宿主、媒体解码、图、音频输出、呈现与 UI 使用当前实际应用。实验退出后卸载临时 Worker、还原宿主调用及原节点/位置/播放意图，并删除各轮实验数据库；没有安装或发布候选插件。

```bash
node tool/plugin-pipeline/experiment-gpu-scheduling.mjs --serial=adb-e9073cd6-n7orx0._adb-tls-connect._tcp --seconds=20 --order=A16,B4,C1,D4small --output=artifacts/plugin-pipeline/gpu-scheduling/screening
node tool/plugin-pipeline/experiment-gpu-scheduling.mjs --serial=adb-e9073cd6-n7orx0._adb-tls-connect._tcp --seconds=45 --order=A16,B4,B4,A16 --output=artifacts/plugin-pipeline/gpu-scheduling/confirmation-abba
node tool/plugin-pipeline/experiment-gpu-scheduling.mjs --serial=adb-e9073cd6-n7orx0._adb-tls-connect._tcp --seconds=12 --order=A16,B4 --trace=true --output=artifacts/plugin-pipeline/gpu-scheduling/mechanism-trace
```

先将该应用的 WebView CDP 转发至 9225，保持可见、1× 播放并关闭自动后台任务。默认 CPU 金标准输入读取自 `artifacts/plugin-pipeline/performance-v2/android-clean`；可用 `--reference=目录` 指定已生成的相同模型参考。复测使用新的输出目录，保留原始结果。

- [筛选原始报告](../../artifacts/plugin-pipeline/gpu-scheduling/screening/report.json)
- [ABBA 原始报告](../../artifacts/plugin-pipeline/gpu-scheduling/confirmation-abba/report.json)
- [附加轨迹报告](../../artifacts/plugin-pipeline/gpu-scheduling/mechanism-trace/report.json)
- [汇总数据](../../artifacts/plugin-pipeline/gpu-scheduling/summary.json)
- [实验工具](../../tool/plugin-pipeline/experiment-gpu-scheduling.mjs)

各报告另附实际执行 bundle 与摘要、完整 CPU profile、原始逐帧/长任务样本、模型运行计数、PCM 摘要和清理结果。Canvas 丢帧是应用统计，rAF 是浏览器回调，均不等同于物理面板 present。结果限于该平板、Fast 模型及所测区间；未覆盖其他安卓 GPU、冷启动/首次驱动编译、功耗或长时温控。建议下一步将 B4 作为最小生产候选，再做跨端回归；本次保留原生产策略。
