> 历史方案：当前 Web 流水线以 [plugin-pipeline](../plugin-pipeline/README.md) 为准，本文不再作为实现或验收约束。

# 播放画质、音质与流畅度回归

> 当前策略已更正：下述 CPU 推理方案已撤回，CPU 数据仅作为历史诊断记录。当前版本要求模型通过硬件验证，否则禁用分离。请以 [硬件推理门禁与诊断](hardware-only-separation.md) 为准。

2026-10-30。本次回应桌面分离时视频卡顿、音轨质量选择和 Android 无声反馈。

## 桌面资源争抢

i5-4670K（四核四线程）、32 GB RAM、AMD Ellesmere（不能仅凭 PCI 标识确认具体 RX 型号）。同一实际 1080P/30fps AVC 视频，同时运行相同 90 秒苏打绿音频的 Native 推理，记录 `requestVideoFrameCallback`、`getVideoPlaybackQuality` 和 `/proc` CPU。结果见 [原始汇总](playback-contention-benchmark.json)。

| 配置 | 推理速度 | 丢帧 / 总帧 | 最大呈现间隔 |
| --- | ---: | ---: | ---: |
| WebGPU + HQ3 | 2.72× | 545 / 1354 | 1921.0 ms |
| CPU 三线程 + HQ3 | 1.04× | 0 / 2714 | 60.6 ms |
| CPU 三线程 + Fast | 3.63× | 0 / 1356 | 48.5 ms |

仅限制推理 CPU 线程不足以消除共享 GPU 的争抢；小批提交与 NCHW 布局也没有在这台机器上改善到可接受水平。Linux x86_64 默认采用 ONNX Runtime CPU，关闭线程自旋，使用可用逻辑核心数减一（最低 1，最多 4）个推理线程。本机为 3 线程。Windows DirectML 与 Android 的设备选择保持各自路径；Android CPU fallback 仍为 4 线程。

Linux 可用 `MIAOBB_INFERENCE_DEVICE=gpu npm run dev` 显式尝试 Vulkan，适合已验证的其他显卡或离线吞吐测试。在本机实时看视频建议 Fast；HQ3 的 1.04× 是余量很小的观测值，不能保证负载变化时持续追上播放。源音频下载仍先于推理，但不暂停视频。

还修正了 ort 2.0.0-rc.13 WebGPU 配置键重复前缀的问题：C API 会补 `ep.<provider>.`，应传裸参数键。依据 [ORT 的 provider registration](https://github.com/microsoft/onnxruntime/blob/rel-1.24.2/onnxruntime/core/session/provider_registration.cc)，并对照本地 ort 封装及真实运行比较验证。

之前的开关测试主要验证没有 pause/emptied 和媒体时钟继续前进，这不等于画面没有掉帧。桌面回归脚本已加入实际呈现间隔和丢帧统计。

## 完整桌面播放器回归

最终默认 CPU + Fast，真实 Bilibili 数据，前台 Electron 窗口，启用实际输出（没有静音）：

| 视频 | 反复关/开 | 首次混入 | 丢帧 | 最大呈现间隔 |
| --- | ---: | ---: | ---: | ---: |
| 苏打绿 / 鱼丁糸《小情歌》 | 20 | 10.762 s | 0 / 965 | 60.6 ms |
| 周杰伦《七里香》现场 | 20 | 12.252 s | 1 / 1008 | 78.8 ms |

两例均无 pause、waiting、emptied；视频 source 未替换，四个动态比例与伴奏数据实际生效，无 renderer crash/error。第一例实际 1080P，第二例实际 720P，详见 `artifacts/playback-quality-performance/desktop-live/report.json`。测试的 25 秒原声预缓冲用于排除 CDN 欠载；首次混入从启用分离开始计时，包含该独立分离任务的源下载与准备。

## 分辨率与音轨质量

播放器有独立的「分辨率」「音轨质量」选择框。Native 返回实际选中的档位以及该视频、该账户可取得的兼容 AVC/AAC 档位；不再把请求 1080P 当成实际拿到了 1080P。不存在或不兼容的档位不会伪装成可选。AAC 的标准、较高、高品质不是固定码率承诺，以源轨为准。

切换等待候选轨覆盖当前时间，保留当前播放位置、音量和用户播放意图。正在切换时禁用两个选择框；错误与异步过期资源继续清理。音轨选择不会替换视频标识，切换完成后分离消费回到原声，后台任务仍独立。

原声原先被固定重编码到 AAC 192 kbps / 44.1 kHz / 双声道。现在直接复制源 AAC 数据，保留码率、声道和采样率，减少 CPU 工作与有损重编码。通过首包与首个可呈现样本计算已有 priming；44.1/48 kHz 测试逐包比对 SHA-256，确认载荷不变且时间轴偏移正确。

## Android 音频

实机 M2105K81AC / Android 13。反馈后的现场检查中系统媒体音量非零，元素 `muted=false`，并能测到混音输出；没有把“默认静音”当成已证实的唯一根因。

补齐两处恢复：进入播放器显式清除继承的 `muted/defaultMuted`；播放或取消静音时恢复已经存在的 suspended AudioContext，不为正常原声额外创建图。已有 `setMediaPlaybackRequiresUserGesture(false)` 保留。

`check-quality-audio.mjs` 对《晴天》《无与伦比的美丽》完成原声、低/高音质、可用分辨率切换、五个混合比例、20 次关/开，以及退出再进的测试；所有比例和恢复原声都有非零最终增益节点 RMS。额外人为挂起 AudioContext，暂停/继续后回到 running，RMS 0.02128。系统 AudioFlinger 输出和截图另存于 artifacts。这是音频信号与系统输出链路验证，不是远程听感评审。

当前平板匿名会话实际取得 360P、480P，以及三个 AAC 档位；菜单按实际权限显示。测试记录位于 `artifacts/playback-quality-performance/android-quality-audio.json` 和 `android-audio-resume.json`。

## 检查

- 前端 105 项测试通过，生产构建、架构与 UI 检查通过。
- Native 音轨选择/下载 6 项、44.1/48 kHz 原声封装 2 项、媒体资源释放 1 项通过。DSP 时间轴与缓存运行时恢复 2 项也通过。
- Android 新 profile 测试包实际安装、原声/混音/切换与挂起恢复实测通过；最终商店包仍应关闭 CDP。


最终 APK：`artifacts/playback-quality-performance/miaoBBMusic-v2-playback-quality.apk`，附 SHA-256 文件，已经覆盖安装到实机。最终构建再次测得伴奏输出 RMS 0.04166、切回原声 0.03999；320px 页面控制行可用宽度与 scrollWidth 都是 292px，没有横向溢出。最终代码的 Web 构建 provenance 校验通过。桌面当前运行实例已使用 ONNX Runtime CPU，当前模型已选 Fast；HQ3 仍可在侧栏选择。

## 2026-10-30 更正：CPU 替代方案撤回

上述「默认 CPU」与 CPU 实时测试是上一轮的错误交付方向，不能作为硬件加速优化成果。按用户要求，当前实现已移除 ONNX CPU / tract 推理回退以及 Linux 默认 CPU；硬件模型初始化失败时，前端禁用人声分离，Native 拒绝任务提交、自动准备与已有队列的推理，原声播放器继续工作。上面的数据仅保留为历史诊断证据。

最新硬件诊断与验证见 [硬件推理门禁](hardware-only-separation.md)。
