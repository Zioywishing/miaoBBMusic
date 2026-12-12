# 人声分离插件 2.1.10 安装与验证（2026-11-01）

**2.1.10 已在用户的 Linux AppImage 和 Xiaomi Pad 5 Pro 上安装、激活并启用。** 两端使用同一份 `.mbplugin` 和统一 GPU 调度：每 4 个 dispatch 等待完成一次。没有新增设备、平台、视频或模型特判。

模型、FP32 内核、DSP、界面、缓存格式和其余插件资源均保持原样。对 2.1.9/2.1.10 的归档逐文件核对后，唯一变化的资源是 `compute.worker.mjs`，其压缩后代码也仅有 `%16===0` → `%4===0` 的一处变化。版本字段同步更新为 2.1.10。

## 产物与安装

- [同一份通用插件包](../../target/plugins/web/org.miaobb.separation-2.1.10-web.mbplugin)，27,921,087 bytes。
- 包 SHA-256：`61639f1a7da0fd9be3721cbd5522ac451cc08435f40fff6982add7304a9e2ccf`。
- 新计算脚本 SHA-256：`e13c591bbceec8a6bfa7a36dcc58625462b4af884bdb9994dd385553aa8cf97f`。
- 模型继续使用 UVR Karaoke Fast / FP32，SHA-256：`e3167c87333a48548413e972a286bf40bf5694001d2853861eb1435953f02d63`。

| 目标 | 安装前 | 当前激活版本 | 实际提供的脚本摘要 | 设置 |
| --- | --- | --- | --- | --- |
| Linux，用户现有 AppImage / 原数据目录 | 2.1.9 | **2.1.10** | 与上面新脚本摘要一致 | 保留 |
| Pad，M2105K81AC / Android 13 / WebView 147 | 2.1.9 | **2.1.10** | 与上面新脚本摘要一致 | 保留 |

通过宿主的 `plugins.import`、`plugins.activatePending` 完成升级，核对活动清单全部资源摘要，再从两端实际资源 URL 读取并计算新脚本摘要。旧版本保留，待激活版本为空。原缓存未清空；安装和验证结束恢复原节点、参数、播放位置与播放意图。Linux 返回原插件设置页和空闲状态，Pad 恢复原播放。

## 数值与 DSP

安装后的两端 GPU 均通过完整 CPU FP32 张量参考验证，每端另测 3 次 GPU 推理和 3 次完整 5.78 秒音频窗口处理：

| 指标 | Linux（AMD GCN 4） | Pad（Adreno 6xx） |
| --- | ---: | ---: |
| 相对 CPU FP32 的完整张量相对 L2 | 5.42359e-7 | 1.18185e-6 |
| GPU 完成/读回中位耗时 | 436.9ms | 1881.4ms |
| 完整 5.78s 窗口处理中位耗时 | 581.5ms | 2221.4ms |

参考差异与原方案一致。先前 [A/B 实验](android-gpu-scheduling-ab.md) 已确认三组完整张量、双声部和实际播放窗口 PCM 逐字节一致，本次归档核对确认实际安装代码就是相同的单处调度改动。

WASM 6144 / 5120 两种谱图重建最大误差分别为 1.79e-7 / 1.19e-7，SRC 通带往返约 86.2dB，抗混叠检查通过。构建、版本元数据、JavaScript 语法和补丁空白检查通过。

## 实际播放与已知限制

Pad 的安装后 45.151 秒实际视频采样推进 45.151 秒，完成 8 次真实推理、0 结果缓存命中，绘制 1353 帧、丢弃 1 帧，**0 主线程长任务、0 设备再缓冲**。rAF 间隔 p99 为 16.8ms，最大 99.9ms；实时比例调整约 295ms 生效且 epoch 不变，暂停检查通过。没有将前一轮 A/B 的“0 丢帧”视作对任意区间的保证。

**Linux 安装和数值验证通过，远端视频播放验证仍有供给缓冲，本轮没有记为全面播放验收通过：**

- 首轮 45.058 秒只推进 15.966 秒，61 次再缓冲，0 主线程长任务；分离窗口处理约 0.56–0.64 秒。同一媒体 `BV1PV4y1u7eT` 的另一区间复测也出现缓冲，失败记录完整保留。区间和媒体均以报告中的实际 `contentIdentity` 为准。
- 关闭效果的短基线可实时播放，但不能凭此将较长分离播放的异常归因到新等待间隔；补测原 **16 dispatch** 策略时，20.052 秒仅推进 9.875 秒，也出现 21 次再缓冲，主线程仍无长任务。因推理完成数不足，工具按原门槛终止该轮，没有放宽要求将它记为吞吐通过。
- 停止播放、没有推理时，直接经过同一宿主视频供给链路读取 4MB 实际视频区间，耗时 **25.215 秒**，最长读取间隔 **5.306 秒**；音频 4MB 则为 1.762 秒。确认存在独立于模型推理的视频供给异常，尚未将瓶颈进一步划分到宿主网关或上游链路。

两端保持统一策略，没有用平台回退、挑选能通过的视频、增加固定预缓冲或结果缓存来掩盖该失败。Linux 供给问题应作为通用媒体链路问题继续定位；本次交付完成插件升级与安装，保留这项验证限制。

## 原始记录

- [插件归档完整性与单处改动证明](../../artifacts/plugin-pipeline/release-2.1.10/package.json)
- [Linux 安装](../../artifacts/plugin-pipeline/release-2.1.10/linux/installation.json) · [Pad 安装](../../artifacts/plugin-pipeline/release-2.1.10/android/installation.json)
- [Linux 数值](../../artifacts/plugin-pipeline/release-2.1.10/linux/numerical/report.json) · [Pad 数值](../../artifacts/plugin-pipeline/release-2.1.10/android/numerical/report.json)
- [Pad 实际播放](../../artifacts/plugin-pipeline/release-2.1.10/android/smoke.json)
- [Linux 首轮失败](../../artifacts/plugin-pipeline/release-2.1.10/linux/smoke.json) · [复测失败](../../artifacts/plugin-pipeline/release-2.1.10/linux/alternate-media/smoke.json)
- [Linux 原策略复现与保留的门槛失败](../../artifacts/plugin-pipeline/release-2.1.10/linux/scheduling-audit/report.json)
- [独立媒体传输测量](../../artifacts/plugin-pipeline/release-2.1.10/linux/source-transfer.json)
