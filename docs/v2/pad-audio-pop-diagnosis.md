> 历史方案：当前 Web 流水线以 [plugin-pipeline](../plugin-pipeline/README.md) 为准，本文不再作为实现或验收约束。

# Pad 间歇爆响排查（2026-10-31）

结论：在这台 M2105K81AC / Adreno 650 上，GPU 分离负载会触发 Android 低延迟音频输出通路的 FIFO 欠载。问题发生在 Web Audio 混音输出之后，不能通过检查分离文件是否非零、或仅看应用 AudioTrack 是否欠载来排除。尚未把资源争用进一步归因到 CPU 调度、内存带宽或驱动内部。

## 输出对照与复现

使用《等》Live MV（BV15f4y1t7W7），先导出原音、完整 GPU 分离 FLAC，以及运行中的原音、分离音与最终混音 PCM。

- 已完成任务的连续播放取样约 30 秒，最终混音和分离输入逐样本相同；与离线 FLAC 重采样后的对应波形相关性大于 0.9999。该段没有混音增益切换或硬校时。此结果只覆盖软件采样点，不能证明扬声器输出无爆响。
- 清除**这个视频**的分离生成目录和窗口检查点；保留原始音频、模型、着色器缓存、登录信息和其他视频结果。应用停止后备份数据库，仅将对应已完成任务重置为 paused/checkpoint=0，再由正常 resume 重算。记录显示 generation 2、checkpoint 从 0 持续增长，确实不是播放已有分离文件。
- 初次接入时另有一次伴奏覆盖不足导致退回原音，并硬校时约 498ms；后续持续爆响不能仅用这一次接入切换解释。
- 稳定播放已缓存的《等》，在同一个 Native 实例后台分离未处理过的周杰伦《稻香》官方 MV（BV12W4y1z7iG）。这样改变推理负载时不会更换正在播放的音轨。

| 对照 | 系统快速输出 HAL FIFO 累计欠载计数 |
| --- | --- |
| 默认 interactive，开启新 GPU 推理 | 890 → 935 |
| 暂停推理约 22 秒，视频和伴奏继续播放 | 一直为 935 |
| 恢复同一任务推理 | 继续增长，最终达到 1063 |
| playback 输出，恢复同一任务（checkpoint 66 → 108） | 保持 1063；另一个实际使用的深缓冲输出 HAL 也保持 54 |
| balanced 输出，再启动一个新 GPU 任务 | 1063 → 1171，仍失败 |

原始记录在 `artifacts/pad-pop-audit/causal.json`、`latency-ab.json`、`balanced-ab.json` 及 AudioFlinger dumps 中。HAL 数据是设备累计诊断计数，不等同于人耳听到的爆响次数；应比较同一通路的增量。软件 PCM 干净、推理开关与硬件输出欠载同步、替换输出模式消除欠载三者共同支持上述定位。没有采集扬声器的麦克风回录。

## 修改与验证

`AudioStemMixer.prepare()` 创建共享 AudioContext 时指定 `{ latencyHint: 'playback' }`，让浏览器选择适合持续媒体播放的输出缓冲。GPU 模型、OpenCL FP32 推理、动态混音比例和原视频播放流程不变。按 Web Audio 规范，playback 优先持续播放稳定性，代价是输出延迟；参见 <https://www.w3.org/TR/webaudio/#enumdef-audiocontextlatencycategory>。

前端 114 项现有测试通过，架构检查、UI 检查、类型检查和生产构建通过。已构建并安装到同一 Pad；再次清除此视频分离缓存，重新推理和播放的记录分别在 `final-verify.json` 与 `final-hal.json`。前者初版采样程序误将 HAL 的 mean 解析为计数，已保留为 `halMeanParsed` 并标注，最终欠载计数以保留原始行的 `final-hal.json` 为准。

输出模式不是推理降级：仍为 MNN OpenCL GPU。不要把媒体元素间约几十毫秒的时钟误差称为端到端出声延迟：本机 playback 模式曾报告约 0.26–0.34 秒的输出延迟，音画同步仍需单独验证。不能凭此实验宣称所有设备、模型和音质都不再爆响。

最终安装包实测：85 秒内任务 checkpoint 0 → 85，仍在持续推理，视频没有 pause/waiting/error 事件；单独保留原始 HAL 行的约 52.8 秒观察内，全部输出计数始终为 `[1198, 54, 0, 0]`，应用实际使用的深缓冲 AudioTrack 也无欠载。前端错误列表为空。安装包 sourceRevision 与本地构建一致（`251afa510931b282b1c33bb67362df6aef45c4ca1afb454c7528dd99bca184e9`）。
