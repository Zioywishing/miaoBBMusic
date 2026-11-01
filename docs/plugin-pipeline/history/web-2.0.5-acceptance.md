> 归档：以下仅为 2.0.5 历史记录；当前结论见 [执行状态](../execution-status.md)。文中的“本轮/当前/最终”指当时版本。

# 上一版 2.0.5 历史验收

2026-11-01（Asia/Shanghai）：统一 Web 路线已实现，Linux AppImage 和 Android 应用 WebView 的本轮实际场景验收完成。Android 未执行锁屏操作，结束时为 Awake、接电、StayOn。

原生路线回退提交：`21ec36f90b6709ebd29b23dbfcc93a3b1eb281a3`。新实现保留在当前工作区，未推送远端。

## 已完成的实现

- Web Worker 解封装、WebCodecs 解码、原始音视频处理图、AudioWorklet 输出、设备呈现时钟、Canvas 视频与统一缓冲。
- 同一 Web 插件包用于 Linux/Android；本地导入、版本暂存/激活、GitHub Releases 订阅接口、二级插件面板、安装即信任的信息接口。
- 独立 WebGPU 分离插件 2.0.5：共享模型、NCHW 推理、插件自有 IndexedDB 缓存/任务、取消/续做、空闲预处理和分块 WAV 导出。ONNX Runtime 1.31.1 的许可证及第三方声明已随插件打包。
- 清除原生媒体工作进程、FFmpeg 自建工具链、平台纹理/音频桥、原生插件 ABI、MNN/原生推理实现、旧 MSE/原生探针及对应 CI/脚本入口。主应用源代码和契约没有分离业务引用，主缓存也没有人声/伴奏分类。

## 环境与覆盖

Linux：当前桌面，AMD RX 470 / Polaris、Electron 44.2.0，直接运行发布 AppImage。

Android：Xiaomi Pad 5 Pro（Android 13 / API 33），WebView 147.0.7727.111、Qualcomm Adreno 6xx；安装的是 profile APK，内置 Rust 宿主为 release 构建。本轮未执行签名正式 release APK 的分发认证。

真实媒体：Bilibili `BV1MRo5BwEru` / `37780521388`，1080P 与高品质 AAC。使用已有真实账号、实际搜索/详情/播放页面及媒体代理，测量选定片段和尾部跳转，没有声称连续播放完整 27 分钟。

Linux **12 组**、Android **13 组**场景全部通过，覆盖基础控制/画面、多插件顺序和重复实例、参数更新、分支混合、非法图拒绝、原始音视频插件、慢处理缓冲及等待时暂停/跳转、明确失败、WebGPU 分离、插件任务与双声部导出、真实系统保存对话框、列表/全屏、尾部结束重播、禁用/卸载恢复；Android 额外覆盖 Home、系统媒体按键与返回。

补充验收（数据删除记录来自 2.0.4，2.0.5 的同一插件实现仅补齐许可证资源）：插件删除数据后重新导入，配置、任务、缓存均为空；原始账号信息和应用快照可读。最终构建还验证了 `storage.getUsage` 和凭据读取，只记录布尔结果，未将凭据写入报告。测试示例插件已移除，分离插件保留启用，测试模型会话已释放。

## 检查结果

- Web：72 项通过；架构规则、UI 规则、TypeScript 与生产构建通过。
- Rust workspace：38 项通过，1 项依赖线上服务的测试按原条件忽略；线上行为由上述应用回归另行覆盖。最后的通用缓存清理另有 4 项通过。
- Flutter：15 项通过，包含真实 Rust FFI 集成；分析检查通过。FFI 测试需先构建 test-fixtures 宿主并设置 LD_LIBRARY_PATH。
- 桌面宿主：2 项通过。
- 6144 / 5120 点 STFT/ISTFT 最大往返误差均为 `8.940696716308594e-8`。
- AppImage 发布审计通过；APK 不含旧媒体 worker / MNN / 原生 ORT 插件库，仅有通用 `libmiaobb_native_host.so` 宿主。

## 实际性能

下表在真实播放页面采样，包含 CDP 采样开销。帧数和丢帧数是 Canvas 绘制及流水线丢弃计数，不是系统合成器的 present 统计；真实画面另有截图和像素检查。缓冲次数是观察到的状态切换次数；冷计算不会旁路插件、自动降质或伪造时间推进。

| 平台 | 场景 | 墙钟秒 | 内容推进秒 | 绘制帧 | 丢帧 | 缓冲 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| linux | 无插件 | 10.09 | 10.09 | 303 | 0 | 0 |
| linux | 普通增益插件 | 10.06 | 10.06 | 302 | 0 | 0 |
| linux | 冷分离 | 10.07 | 8.66 | 251 | 15 | 6 |
| linux | 相同起点重播（部分已有缓存） | 10.08 | 9.54 | 281 | 5 | 3 |
| android | 无插件 | 10.92 | 10.92 | 328 | 0 | 0 |
| android | 普通增益插件 | 11.10 | 11.10 | 333 | 0 | 0 |
| android | 冷分离 | 19.50 | 9.09 | 262 | 10 | 8 |
| android | 相同起点重播（部分已有缓存） | 15.85 | 10.82 | 320 | 5 | 3 |

普通重播不等于全命中：它可能继续计算尚未缓存的预取块。因此另做独立测试，先用插件离线任务预处理 57.8–86.7 秒的 5 个块，再从 60 秒播放，确认离线缓存能直接复用于实时图。

| 平台 | 墙钟秒 | 内容推进秒 | 绘制帧 | 丢帧 | 缓冲 | 新增推理 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| linux | 10.07 | 10.07 | 303 | 0 | 0 | 0 |
| android | 11.43 | 11.42 | 342 | 0 | 0 | 0 |

完全命中时两端约 30fps、零丢帧、零缓冲、零新增 GPU 推理。冷推理的端到端吞吐仍可能低于实时，按用户要求进入统一缓冲。

## 已修正的问题和证据

- 设备输出时间戳换算修正了音频渲染提前量导致的视频追帧。
- 去掉首播/跳转前的完整轨道时长扫描；将 sidx 转为小型虚拟随机访问索引。最终尾部跳转并重播流程：Linux 8.17 秒、Pad 4.23 秒，包含解码、结束及重播等待。
- Pad 的默认 GPU 布局曾静默输出错误结果。显式 NCHW 后，60–64 秒真实人声的跨端相关性为 `0.9999999999998758`，相对误差 SNR `131.17 dB`；这是跨端比对，不是 CPU 金标准。
- 修正签名地址 403/410 的识别与每事务一次刷新；仍失败则明确 error，不无限重试、不改变选择质量。
- 最新 AppImage 的系统音频回环已有实际声音波形，RMS 约 -21.96 dBFS。此记录证明系统数字音频输出，不代表扬声器声学回录。

## 产物与复现

最终两端代码指纹均为：`workspace-sha256:ceaeb47fe3cc000aa4af1e361a7768ac9d023883480c600da596592f1838e9cf`。

- [Linux AppImage](../../../apps/desktop/release/miaoBBMusic-0.1.0.AppImage)
- [Android 验收 APK（profile）](../../../apps/mobile/build/app/outputs/flutter-apk/app-profile.apk)
- [通用分离插件 2.0.5](../../../target/plugins/web/org.miaobb.separation-2.0.5-web.mbplugin)
- [产物 SHA-256](../../../artifacts/plugin-pipeline/web-e2e/artifacts.sha256)
- [Linux 完整报告](../../../artifacts/plugin-pipeline/web-e2e/linux-complete/report.json)、[Android 完整报告](../../../artifacts/plugin-pipeline/web-e2e/android-complete/report.json)
- [Linux 全命中报告](../../../artifacts/plugin-pipeline/web-e2e/linux-cached.json)、[Android 全命中报告](../../../artifacts/plugin-pipeline/web-e2e/android-cached.json)
- [跨端 PCM 比对](../../../artifacts/plugin-pipeline/web-e2e/parity.json)、[数据生命周期](../../../artifacts/plugin-pipeline/web-e2e/data-lifecycle.json)、[收尾状态](../../../artifacts/plugin-pipeline/web-e2e/cleanup.json)
- [系统音频回环](../../../artifacts/plugin-pipeline/web-e2e/linux-complete/output-loopback.wav)

真实回归入口：`npm --prefix apps/desktop run test:pipeline`；Android 使用 `npm --prefix apps/mobile run test:pipeline -- --serial=准确序列号`。需要启动对应应用的 CDP，重新安装 APK 后按当前 WebView PID 转发端口。Linux 保存对话框自动化当前适配 KDE（xdotool / qdbus）；这属于测试工具，不是产品依赖。

## 验收边界

本轮为当前 Linux 与上述 Pad 的 SDR/H.264/AAC、KARA 模型验收，不声明全部机型、模型或媒体格式覆盖。默认显示路径遇到 PQ/HLG 帧返回 HDR_DISPLAY_UNSUPPORTED。GitHub 订阅的注册/查询/资产选择及安装逻辑保留并有宿主测试；没有发布新的公共 Web 插件 Release，故不声明完成该新资产的线上订阅下载验收。未执行 Windows 验收，按用户修正以 Linux 为准。
