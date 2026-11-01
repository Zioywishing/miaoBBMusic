> 历史方案：当前 Web 流水线以 [plugin-pipeline](../plugin-pipeline/README.md) 为准，本文不再作为实现或验收约束。

# 硬件推理门禁与诊断

> 2026-10-31 更新：完整 Fast 模型已通过 Pad 的 OpenCL GPU 路径。以下 NNAPI 失败记录保留作诊断历史；当前实现与实测见 [Pad OpenCL 人声分离](android-gpu-separation.md)。

2026-10-30。CPU 推理替代方案撤回，当前产品仅接受通过所选模型验证的 GPU/NPU 推理路径。

## 策略

- 删除 Linux 默认 CPU、ONNX Runtime CPU fallback 和 tract CPU 模型执行依赖；FFT/音频解码等常规处理仍有 CPU 工作，模型推理不回退到 CPU。
- 后端启用硬件 provider 的 error-on-failure，关闭 ORT CPU fallback；NNAPI 同时禁用其 CPU 设备。
- 支持硬件 provider 不代表模型可运行。首次读取播放器侧栏的插件状态会在阻塞工作线程上验证所选模型，成功后才启用开关。
- `separation.configuration` 与 `separation.ensure` 再次验证；直接绕过 UI 调用会收到 `HARDWARE_ACCELERATION_UNAVAILABLE`，不创建分离下载任务。
- 老自动任务在下载前验证，老推理队列在启动编码器前验证。硬件运行失败的缓存被丢弃，本次分离禁用；失败不会写入模型缓存，后续重新检测会重新创建会话。
- 模型编译做单次并发控制，避免状态读取、模型激活和任务请求同时创建重复硬件会话。

## Pad 独立诊断

M2105K81AC / Android 13。测试程序 `native/core/examples/probe_hardware.rs` 只做会话编译与零输入张量推理，不启动 FFmpeg、网络下载或媒体播放；四种变体均在模型编译阶段失败，故这次初始化失败可独立于编解码调度复现。

| 参数 | NNAPI 接管节点 | 结果 |
| --- | ---: | --- |
| 默认、固定 batch=1 | 207 / 234，28 个分区 | 编译失败 |
| FP16 relaxation | 207 / 234，28 个分区 | 编译失败 |
| NCHW | 151 / 178，28 个分区 | 编译失败 |
| 仅基础图优化 | 207 / 234，28 个分区 | 编译失败 |

日志逐节点明确列出 22 个 MatMul 与 5 个 ConvTranspose 不受此 NNAPI 路径支持。设备可枚举 qti-default、qti-dsp、qti-gpu、qti-hta，不能因此认定模型已获得加速；编译器另外返回这些目标设备无法运行当前图。日志在 `artifacts/hardware-only/nnapi/`。这是当前模型与 NNAPI 实现的兼容性结果，不等同于整台设备没有 GPU/NPU 能力。

硬件 provider 的 CPU 禁用标记语义参考 [ONNX Runtime NNAPI 文档](https://onnxruntime.ai/docs/execution-providers/NNAPI-ExecutionProvider.html)。当前测试组合尚不能执行完整硬件推理，需要继续处理图/驱动兼容性或尝试其他硬件后端；不会借 CPU 回退宣称修复。单批失败也不能替代对用户所述间歇成功的复现。

### 间歇可用问题的复测

用户报告 Pad 有时可用，故补充同进程释放/重建和新进程测试。每次都同时禁用 ORT CPU fallback 与 NNAPI CPU 设备，测试程序不保留上一会话。

| 场景 | 会话创建次数 | 编译并执行成功 |
| --- | ---: | ---: |
| Fast，视频暂停，同进程重建 | 10 | 0 |
| Fast，视频播放，同进程重建 | 10 | 0 |
| Fast，每次新建进程 | 10 | 0 |
| HQ3，视频暂停，同进程重建 | 5 | 0 |
| 小型卷积图，视频暂停，同进程重建 | 10 | 10 |
| 小型卷积图，视频播放，同进程重建 | 10 | 10 |

小型对照图输入 `[1,4,8,8]`，32 输出通道、3×3 卷积；每次创建后实际执行三次，说明该 Pad 的硬件推理路径可工作。将相同卷积输入扩大为 `[1,4,2048,256]` 后会编译失败，FP16 relaxation 三次也均失败。因此完整 MDX 图的失败不能仅归因于 MatMul / ConvTranspose 未覆盖，输入尺寸、驱动编译约束等仍需继续定位。该对照不能推导具体尺寸上限。

播放状态记录确认视频从 3.54 s 前进至 21.96 s，前后均为播放状态。复测时系统 Thermal Status 为 0。记录见 `artifacts/hardware-only/nnapi/repeat-summary.json`、`fresh-mdx-summary.json` 和 `repeat-playing-state.json`。

历史 `artifacts/android-separation/live/report.json` 的两次成功分离，实际 provider 均为 `ONNX Runtime CPU`、`accelerated:false`。这解释了已有记录中的成功，不代表已证明用户每次“能用”均发生 CPU 回退。目前尚未复现完整 MDX 模型在该 Pad 上间歇硬件成功的情形。

用户进一步明确触发路径为“首次进应用开启可用，退出视频后再进不可用”。旧版 `MdxNetSeparator::new()` 通过 `preferred_runtime()` 将 provider 的存在直接上报为 `accelerated:true`，在实际模型初始化失败并 CPU 回退后才更新运行时状态。该状态上报错误可以造成首轮与后续进入看到不同能力；这与现有 CPU 回退日志相符，尚不能据此断言用户此前每次听到伴奏的完整执行路径。

已修正默认状态为未验证，插件状态请求等待所选模型硬件验证后返回；页面销毁后的迟到响应不会覆盖重进页面的新状态。新增“新建分离器不得宣称加速”和“返回重进忽略旧侧栏迟到失败”的回归测试。

实际 Pad 已验证同一《晴天》三次进入（返回详情后重新播放），每次均如实禁用不可用的硬件分离，原声继续播放；连续点击重新检测十次也未暂停或卡在安装中。另实测 HQ3 激活失败后仍显示已安装且可重试，无下载进度残留。记录见 `artifacts/hardware-only/pad-recovery.json`；这组 PASS 只证明门禁、恢复和原声播放正确，不表示完整模型硬件推理或准实时性能通过。

播放器侧栏新增“重新检测”，重新获取插件状态并重试当前模型，无需删除或重新下载模型。同时修复模型激活请求在返回任务 id 前失败时，前端仍停留在“安装中”的状态；失败后从后端恢复文件与运行时状态。

## 桌面

恢复默认 WebGPU / Vulkan，保留 DirectML 等平台硬件路径。此前 CPU 3.63× 数据不再作为当前方案成绩。桌面的呈现争抢需继续依据硬件算子剖析与实际视频帧数据判断；不会由 CPU 替代测试推导 GPU 已流畅。


## 桌面 GPU 调度回归

Fast 的独立剖析记录了 555 个节点事件，provider 均为 `WebGpuExecutionProvider`；没有 CPU 模型节点。三次硬件执行约 0.806 / 0.572 / 0.556 秒，输入为零谱图，仅用于隔离算子、队列行为，不用于评价音乐分离质量。原始事件与时间戳在 `artifacts/hardware-only/webgpu/`。

流式 Linux GPU 生产保留头两块快速输出，随后最多约 2× 实时生产；已完成 checkpoint 的重放、离线 WAV 导出不等待。GPU 每个提交批次最多 1 个 dispatch，给显示队列让出调度机会。该调整不改变谱图、模型权重、音频输出或任务/播放器的独立生命周期。

同一实际 1080P《小情歌》开关 20 次：跑满 GPU 时 994 帧丢 163（16.4%），最大呈现间隔 534.8 ms；调度调整后 825 帧丢 62（7.5%），最大呈现间隔 193.9 ms，首混入 6.964 s。两次均无 pause / waiting / emptied。画面有所改善，但**仍有可见掉帧，不能宣称桌面 GPU 流畅度已完全修复**。后台其他桌面应用负载存在，因此这不是无噪声实验。

Pad 已实际安装门禁版并验证：侧栏开关 disabled，configuration 与强制 ensure 均返回 `HARDWARE_ACCELERATION_UNAVAILABLE`，任务数 7→7，原声视频继续前进且未暂停。记录见 `artifacts/hardware-only/pad-gate.json`。
