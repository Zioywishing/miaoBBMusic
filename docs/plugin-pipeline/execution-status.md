# Web 流水线整体验收：插件 2.1.7

当前人声分离插件已迭代到 **2.1.10**，同包安装并启用在 Linux 和 Pad。版本变化、安装摘要、数值检查与 Linux 视频供给验证限制见 [2.1.10 安装记录](separation-2.1.10.md)。下文保留 2.1.7 的整体迁移验收证据。

2026-11-01：本轮四项已一起完成并验收：P0 性能优化、插件自动设计图、独立设置/播放二级页面、现有 UI 风格统一。先完成阶段 A 的全部实现和废弃清理，随后才执行阶段 B 的构建、测试和设备验证；阶段 A 没有运行测试或试跑。

宿主：`workspace-sha256:00c9c919fbb0523372bb7999d6845b4ae277be27a4ddaea8dea733310f27eb03`。两端使用同一 Web 资源和通用分离插件 **2.1.7**；模型仍是 **UVR Karaoke Fast / FP32**，`UVR_MDXNET_KARA.onnx`，SHA-256 `e3167c87333a48548413e972a286bf40bf5694001d2853861eb1435953f02d63`。原生路线回退提交 `21ec36f90b6709ebd29b23dbfcc93a3b1eb281a3` 保留；本轮实现随此执行记录提交，未推送。

## 完成内容

- SDK 1.1 `createPlan` 由插件定义局部节点、分支/混合与显式出口。宿主只做通用组装和校验。声明约束优先，无声明关系保持启用顺序，支持简单列表调整；矛盾约束拒绝候选并保留原图，参数更新不重启 epoch。
- 播放器改为插件列表→独立 `/player/plugins/:pluginId` 页面，保持播放器实例与时间线；设置使用 `/plugins/:pluginId`。实时比例只在播放页，模型/缓存/自动任务只在设置页。主题、字体、内容宽度、返回、暗色和 320px 一致；产品图编辑器、原始 JSON 和内嵌详情已移除。
- 插件自己的计算 Worker、WASM SIMD SRC/STFT/ISTFT、FP32 静态 GPU 图/融合与向量矩阵内核、GPU 有界提交、共享模型/在途合并和异步缓存持久化。插件自己管理缓存、任务、续做及双声部导出，主应用没有分离业务引用。
- 重型窗口预计算，轻量尾链按 40ms 交付；比例更新约 0.3 秒生效。设备时钟也呈现到期视频，避免慢 rAF 连带阻塞音频；修复了倍速跨音频包插值、排序后返回焦点以及播放恢复后旧错误提示残留。
- 统一缓冲、暂停/seek 优先级、epoch、所有权/端口/时间正确性保留。没有 CPU 整模型回退、FP16/量化、跳过效果、固定睡眠限速或逐算子 CPU 等待。
- 宿主版本和独立插件摘要分别绑定；插件更新不要求重打宿主包，测试/文档改动不改变宿主运行指纹。环境 SDK 与安装器共用 1.1.0 常量。Cookie/Token、原始应用状态和存储接口两端均实际可读，只记录布尔结果。

## 数值与性能

下表为同一真实音频、热模型、**没有结果缓存**，5 次插件窗处理样本：5.78 秒 PCM→双声部，含 SRC、频谱、GPU 完成/读回和重建；不含首次模型初始化、网络和媒体解码。p95 是这 5 个样本的分位数，不是机型总体保证。

| 平台 | GPU 完成/读回 p50 | 插件窗 p50 | 插件窗 p95 | 范围 |
| --- | ---: | ---: | ---: | ---: |
| Linux | 0.333s | 0.531s | 0.558s | 0.478–0.564s |
| Pad | 1.680s | 1.921s | 1.974s | 1.885–1.987s |

Pad 已通过 2.8–3.0 秒目标。历史原生 Fast 的 Pad GPU 为约 2.16–2.30 秒；Linux 的原生 Fast 算子隔离记录为约 0.556–0.806 秒（零谱图）。它们是历史参考，条件不同，未重新做同条件原生 A/B，不宣称确认的原生百分比。

两端对 CPU FP32 的相对 L2 分别为 `5.42e-07` / `1.18e-06`，SNR 为 125.31 / 118.55 dB。真实导出声部跨端相对 L2 约 6.1e-7、SNR 约 124.3dB。WASM 频谱往返最大误差约 1.2–1.8e-7，SRC 通带往返约 86.2dB。

实际应用、真实视频、清空插件结果缓存的持续测量（完整窗起点 121.38 秒，媒体源保持不变）：

| 平台 | 墙钟 / 内容推进 | 绘制 / 丢弃帧 | 设备再缓冲 | 比例生效 |
| --- | --- | --- | ---: | ---: |
| Linux | 45.73s / 45.73s | 1372 / 0 | 0 | 296ms |
| Pad | 52.83s / 52.83s | 1567 / 18 | 0 | 327ms |

此时模型内存起初未加载，播放请求到首次输出约为 Linux 1.56s、Pad 6.03s；不声称清空了驱动编译缓存。已有模型时 Pad 另测约 2.57 秒首次输出。视频并行时插件窗 p50/p95：Linux 约 0.476/0.502 秒，Pad 约 2.238/2.310 秒。

非对齐冷跳转在短尾窗口后可能等待下一窗口，本轮确有该统一缓冲记录。另一次持续测量观察到一次约 29ms 等待，记录保留；不能由单块推理余量推断所有网络/呈现条件都不缓冲。未为此增加所有跳转都要等待的整窗预填。缓存命中成绩单独列在应用报告，未替代冷计算。

## 实际验收与产物

Linux **14 组**、Android **15 组**完整场景通过，覆盖真实搜索/详情/播放、基础控制和画面、多插件/重复实例/分支、声明约束和冲突保留原图、列表排序、二级页连续播放/Android Back、主题/窄屏、慢处理统一缓冲及暂停/跳转、错误恢复、WebGPU/缓存、任务/双声部导出/真实保存对话框、全屏、EOF/重播、禁用/卸载/重新导入，以及 Android Home/系统媒体控制。Android 本地导入经过真实 SAF；Linux 系统保存经过真实 KDE 门户，AT-SPI 自动化另外验证成功。

- Web：**81 项**；架构规则、UI 规则、TypeScript 和生产构建通过。
- Rust 工作区：**38 项通过，1 项按原条件忽略**；SDK 环境版本补充回归通过。Flutter：**15 项**（含真实 FFI），分析通过；桌面宿主：**2 项**。
- AppImage / APK 的结构、来源指纹和依赖审计通过。APK 没有旧媒体 worker、MNN 或原生模型推理库，仅保留通用宿主与应用壳。
- 测试示例插件与测试任务/导出文件已清理，分离插件启用、播放暂停、模型会话已释放。Android 全程未执行锁屏，结束为 Awake、StayOn，恢复原 StayOn=7。

[Linux AppImage](../../apps/desktop/release/miaoBBMusic-0.1.0.AppImage) · [Android 验收 APK（profile）](../../apps/mobile/build/app/outputs/flutter-apk/app-profile.apk) · [通用插件 2.1.7](../../target/plugins/web/org.miaobb.separation-2.1.7-web.mbplugin) · [产物摘要](../../artifacts/plugin-pipeline/artifacts-final.sha256)

[Linux 应用报告](../../artifacts/plugin-pipeline/web-e2e/linux-release/report.json) · [Android 应用报告](../../artifacts/plugin-pipeline/web-e2e/android-accepted/report.json) · [Linux 数值/独立吞吐](../../artifacts/plugin-pipeline/performance-v2/linux-clean/report.json) · [Android 数值/独立吞吐](../../artifacts/plugin-pipeline/performance-v2/android-clean/report.json)

[Linux 持续播放](../../artifacts/plugin-pipeline/live-final/linux-accepted/report.json) · [Android 持续播放](../../artifacts/plugin-pipeline/live-final/android-final/report.json) · [跨端 PCM](../../artifacts/plugin-pipeline/web-e2e/parity-final.json) · [信息接口](../../artifacts/plugin-pipeline/web-e2e/api-final.json) · [KDE 实际导出](../../artifacts/plugin-pipeline/web-e2e/desktop-save-atspi.json) · [收尾](../../artifacts/plugin-pipeline/web-e2e/cleanup-final.json)

## 边界

环境为 Linux i5-4670K / AMD RX 470（Polaris）、Electron 44.2.0，及指定 Xiaomi Pad 5 Pro / Android 13 / WebView 147 / Adreno 6xx。Linux 当前未连接显示输出；帧数是 Canvas 绘制/丢弃统计，不是物理显示器 present。实际视频为 Bilibili `BV1MRo5BwEru`、1080P/H.264/高品质 AAC，测量选定片段及远端 EOF，不声称播完整个 27 分钟视频。数字波形/PCM 不等于扬声器声学回录。

Android 为 profile APK，Rust 宿主为 release；未进行正式分发签名验收。GitHub 订阅注册、查询、选资产及安装契约保留并通过宿主测试；没有发布新的公共 Web 插件 Release，不宣称完成该新资产的线上下载验收。HDR 和其他机型/模型不在本轮实测范围；按用户修正使用 Linux，没有 Windows 验收。

中间失败和修复过程留在带版本的原始报告中；2.0.5 旧结论归档到 [历史记录](history/web-2.0.5-acceptance.md)，不替代本轮证据。性能原因和实现取舍见 [性能记录](performance.md)。
