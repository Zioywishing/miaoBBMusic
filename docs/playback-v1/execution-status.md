> 历史方案：当前 Web 流水线以 [plugin-pipeline](../plugin-pipeline/README.md) 为准，本文不再作为实现或验收约束。

# 实施与自测记录

> 日期：2026-09-13。总体状态：**未达到验收标准**。M0 部分通过，已完成 Android 安装和真实输出检测；同步测量、后台宿主和正式页面迁移仍未验收。

## 已落地代码

- `apps/web/src/playback/SegmentedPlayback.ts`：独立单 video MSE 适配器，串行 append/remove、媒体观察状态、世代隔离、播放意图顺序、seek、缓冲清理及资源释放。无任务/Host/页面依赖；尚未接入生产页面。
- `native/core/src/domain/separation.rs`、`application/separation.rs`、`infrastructure/separation_queue.rs`：无播放器依赖的任务身份和持久化队列。已验证内容/模型/处理版本去重、请求释放不取消任务、优先级老化、单生产者、租约和旧 worker fencing、边界暂停/取消、检查点恢复。
- `native/core/examples/separate_segmented.rs`：隔离的真实模型 CLI 验证，推理 PCM 进入连续 AAC 编码器，fMP4 完整分片原子发布。该示例不等于生产任务调度器，不支持完整恢复/后台策略。
- `native/core/src/infrastructure/media_gateway.rs`：本地文件按 64KiB 块限定范围流式读；补 suffix/open Range、416 和 HEAD 行为；不再按每个请求加载整文件。旧 live WAV 路径暂留，待新管线正式接入后删除。
- `apps/mobile/test_support/main_media_probe.dart`：独立 Flutter/WebView 测试入口，Gradle 通过显式 `MIAOBB_MEDIA_PROBE=1` 设置 `.mediaprobe` 包名，拒绝该模式 release 构建，不覆盖正式应用。
- `tool/verify-playback-v1.mjs`：M0 桌面结构化门禁，隔离虚拟音频输出并采集回环；静音/错轨故障注入必须被检测。完整发行验收明确为 NOT_RUN。

## 实际验证与证据

| 验证 | 当前结果 | 能证明的范围 |
| --- | --- | --- |
| 桌面 MSE 基线 9 项 | PASS | 帧内容更新、耗尽恢复、暂停意图、原位换轨、过期世代拒绝、play 拒绝、意图乱序、原声/替代音轨实际输出 |
| 静音/原声冒充伴奏故障注入 | PASS（各自触发预期失败） | 音频输出测试不会只凭播放时钟判成功 |
| 真实 ONNX 7 秒跨窗测试 | PASS，WebGPU/Vulkan | PCM 回调拼接等于最终 WAV；不证明真实音乐分离效果 |
| 真实模型 → 编码分片 → MSE | PASS | 模型进程未完成时 video 已播放分离分片，有帧更新及完成前的非静音回环输出；输入为确定性合成音频 |
| 独立任务队列 | 7 项 PASS | 无 player 的持久化、去重、隔离、租约、暂停/取消和公平性底座 |
| 媒体网关 | 8 项 PASS | HTTP 字节正确性；8GiB 稀疏文件尾部 1KiB 读取也通过 |
| Web 既有测试 | 68 项 PASS | 既有 UI/桥接回归；jsdom 不证明媒体输出 |
| Web 构建/类型/架构检查 | PASS | 兼容现有代码结构和构建；生产页面尚未切到新控制器 |
| Rust release 工作区 | 49 PASS，3 ignored；Clippy PASS | ignored 在线测试不计通过；真实 ONNX 另行显式执行 |
| Flutter probe build/analyze | PASS | arm64 debug 测试 APK 编译及静态分析 |
| Android probe 安装/播放/输出 | PASS（M0 范围） | 7 项 MSE 控制、原声/替代音轨实际输出、静音/错轨注入均通过；不等于发行验收 |

证据目录（仓库根目录下，不把原始音视频视为已发布素材）：

- `artifacts/playback-v1/2026-09-12T16-43-41.169Z/`：9 项桌面基线与两类故障注入结果、日志、截图、48kHz 单声道回环 PCM。UTC 目录时间对应本地 9 月 13 日。
- `artifacts/playback-v1/m0-real-playback-3/`：真实模型尚未结束时的播放证据、回环 PCM、发布时序及产物。此前 `m0-real-playback/` 为缺少动态库搜索路径的失败记录，保留用于追溯；测试 runner 已显式加入测试库目录。
- `artifacts/playback-v1/m0/real-separation/progress.json`：18 秒确定性输入；首次分片约 899ms，推理完成约 3080ms，总完成约 3291ms。这是本机单次样本，不是性能 P95 或已冻结预算。
- `artifacts/playback-v1/m0/`：工作区测试、队列测试、构建日志及基础素材。

## 设备与阻塞

已通过用户提供的配对信息连接 Xiaomi M2105K81AC（elish），Android 13 / API 33、Google WebView 147.0.7727.111。配对码不进入仓库文档。

用户已明确授权通过 ADB 修改设置及模拟点击。安装限制来自 MIUI 确认提示超时；辅助脚本识别 miaoBBMusic 提示后点击“继续安装”，独立 `.mediaprobe` 包已安装。正式应用未被覆盖。安装不再是阻塞点。

## 尚未实现/尚未验收

1. 最低支持设备组合与第二档真机；现有设备的 MSE 和实际音频捕获已通过 M0 用例。
2. Android 后台执行宿主；随包 FFmpeg 已编译、安装，并在应用 UID 下执行，正式 Host 管线仍待消费。
3. 带统一采集时基的音画偏差测量、500ms 错位/冻结画面/缺片等其余故障注入；当前帧哈希不等于同步偏差合格。
4. 真实音乐分轨素材集、批准的模型质量基线、各设备性能/资源预算。没有以正弦输入代替效果验收。
5. 产物仓库完整事务、coverage、租约回收、事件补拉、新版三语言协议和 Host 接线。
6. 任务 worker 与队列集成、自动规则/平台执行许可、暂停恢复中的编码 generation 和完整幂等控制命令。现有队列方法是底座，不能单独宣布后台调度已完成。
7. 正式播放页替换、真实源端到端、后台生命周期、两小时稳定性、最终 AppImage/APK 验收。

## 下一步

继续 M0 的音画判据、真实模型真机表现和后台执行验证，冻结选型/预算。达到 M0 出口后再将已单独测试的任务底座接入正式 Host 和新播放页。不要把本页的局部 PASS 改写为整体验收通过。

## 本轮新增实现与证据

- `native/core/src/infrastructure/fragmented_media.rs`：连续子进程输出、单轨 AVC/AAC-LC 初始化配置解析、时间基和 PTS 解析、文件校验和原子清单发布；拒绝截断字段、未知配置及多轨 init。真实编码/畸形输入/失败进程 3 项测试通过。
- `native/core/src/infrastructure/separation_worker.rs`：独立 worker 在输入持久化后入队；输入与模型执行前再次核验；租约续租、请求释放、暂停确认、重新打开数据库后新 generation 执行。2 项集成测试通过，编码器真实、测试推理为确定性 PCM。
- `native/core/examples/run_separation_job.rs`：真实模型执行上述 worker，不构造播放器。`artifacts/playback-v1/real-worker-result.json` 记录桌面 18 秒合成输入、9 分片、约 3323ms；不证明真实歌曲质量。
- `tool/build-media-toolchain.py`：FFmpeg 7.1.5 固定源码哈希，Linux/Android 构建。桌面打包路径和 Android nativeLibraryDir 路径已接至 Host 配置；发行检查要求媒体二进制与许可证。`artifacts/playback-v1/android-app-uid-ffmpeg.log` 证明随 APK 提取的工具由应用 UID 执行成功。
- Android debug 捕获服务只匹配自身 UID，不读麦克风。WebView 初始化设置的 SYSTEM 捕获策略临时调整后于结束时恢复；第一轮全零输出证据保留在 `android-m0-capture/`。服务不进入 release。
- `artifacts/playback-v1/2026-09-12T17-21-56.085Z/`：Android 整合基线和静音/错轨故障注入 PASS。上一轮 `2026-09-12T17-19-24.105Z/` 发现跨场景声音污染的测试漏洞，门禁正确报 FAIL；已改成按用例 PCM 字节区间检测并释放旧播放器。
- `artifacts/playback-v1/clippy-current.log`：Clippy 无警告；`workspace-current.log`：Rust 工作区测试通过，ignored 不计为通过。`flutter-tests-current.log`：10 项通过；`flutter-analyze-current.log`：无问题；`web-tests-current.log`：68 项通过；`web-build-current.log`：类型/架构/构建通过。

上述实现尚未接入正式播放页。任务恢复目前会在新 generation 重算，不能宣称已实现窗口级增量恢复。自动调度规则、完整产物仓库、Host 新协议、Android 后台生命周期、真实歌曲质量、音画同步、两小时稳定性和精确发行包验收仍待完成。


## 同步、后台及真实分轨补充

- `sync-2026-09-12T17-33-36.227121+00-00/`（桌面）与 `sync-2026-09-12T17-35-39.673176+00-00/`（Android）：可重复 OS 时钟同步门禁通过；基线 P95 约 25ms/64ms，500ms 错位被识别。依据实际闪帧内容、合成器呈现时间及输出 PCM 时间戳；不含物理屏幕/扬声器延迟，不能代替发行/长时验收。
- `android-background/running.json`：测试包活动页面为 0，独立前台服务 isForeground=true；`completed.json`：真实模型任务约 34064ms 完成。worker 由 APK nativeLibraryDir 在应用 UID 下执行，未使用 shell UID 替代平台宿主。该服务仍为 debug 技术样例。
- `quality-rich/`：CC BY 3.0 授权真实人声/乐器构建的约 237.68 秒评测混音，含 5 个 30 秒片段。来源见 [素材署名](test-media-attribution.md)。单一来源组合不能代替多曲基线。
- `quality-rich-measure/quality.json`：渐进 AAC 相对模型 PCM 的 SI-SDR 下降约 0.06–0.08dB，无削波；但旧模型实现对真实伴奏的 SI-SDR 反而比混音低约 2.5dB，**模型质量不通过**，未以封装通过掩盖问题。
- 诊断发现 ISTFT 未去除 STFT 自身的中心填充，导致主输出相对原始混音延迟 n_fft/2 样本，差分伴奏出现相位错误。`stft-regression-before.log` 记录新增回归测试在旧实现上失败；修正后将推理版本升级，避免旧产物被当作修正结果复用。真实音乐复测进行中。

修复复测结果：`quality-rich-fixed-measure/quality.json` 中 5 段的模型 SI-SDR 为 7.07–12.24dB，比混音提升 7.07–8.16dB；整首提升 8.11dB。渐进编码下降 0.116–0.227dB，低于 0.5dB 门槛，输出有效长度按 -1024 样本 priming 映射恢复到 10,481,615 帧。`stft-regression-after.log` 验证三个模型配置的 STFT/ISTFT 保持采样位置。该结果证明修复及封装回归，尚不代表多歌曲、双硬件档位和最终 KTV 验收。


## 连续同步及资源生命周期（2026-09-13 凌晨）

- Android 603 秒基线采集得到 600 个连续逐秒有效样本，P95 58.52ms、最大 66.92ms；同次 500ms 错位注入测得 573.23ms 并被拒绝。证据：`artifacts/playback-v1/sync-2026-09-12T18-00-36.457400+00-00/results.json`。这是单 video 技术入口的 compositor/OS 捕获时钟证据，不能替代正式 APK 或外部物理音画测量。
- 桌面第一次 603 秒测试在约第 468 秒检测到额外音频脉冲，门禁 FAIL；不计入通过。保留 `artifacts/playback-v1/sync-2026-09-12T18-04-53.225122+00-00/`，复测增加逐秒 PipeWire 输入流拓扑以定位播放异常或捕获污染，未放宽脉冲连续性判据。
- 同步 runner 现在强制有效样本数至少为请求秒数减 3；检测视频标记丢失/重复。测量异常也写结构化 FAIL，避免只留下缺少报告的二次错误。
- FFI 运行时按规范化 dataDir 共享，平台可 retain 独立所有权。请求派发不再持有全局句柄锁；销毁 UI 句柄、平台保活、重新打开复用以及配置冲突拒绝的集成测试通过：`ffi-lifecycle-tests.log`。正式 Android 服务接线尚未完成。
- `artifact_leases.rs` 实现消费者租约、续期/过期/释放、同代清单单调追加验证、文件哈希/路径检查、排除编码 padding 的 coverage、轮询复用 URL。两个消费者相互隔离，释放不删除产物也不取消任务；2 项集成测试与 Clippy 通过。该模块还需资源服务接线、周期过期清理、缓存清退 admission 锁与崩溃对账，不能据此宣称完整产物仓库完成。


## 真机整首后台与模型一致性

`artifacts/playback-v1/android-rich-background/summary.json`：237.678 秒授权真实音乐，所有 probe Activity 已移除，前台服务执行真实 worker，340319ms 完成，118 个分片；41 次采样均看到 running 且 finalized=false 的已提交分片。模型处理 RTF 1.43，明确需要预缓冲或同步等待，不承诺该设备首次实时无停顿。

`android-rich-quality/quality.json`：5 段各 30 秒及整首，编码回归 PASS，五段相对模型 WAV 的 SI-SDR 损失 0.106–0.231dB；有效 10,481,615 帧一致。`android-rich-background/desktop-comparison.json`：同内容/模型/处理版本下，整首桌面与 Android PCM 最大误差 1/32768，差异信噪比 98.74dB。单首曲目的模型质量指标改善不能替代多歌曲质量基线或主观音质确认。

`android-probe-package-media-hashes.json` 对应这次安装 probe APK 哈希；正式发行验证已加入媒体工具实际字节、固定源码及许可证审计，破坏二进制的故障注入正确拒绝。尚未制作/验证最终 release APK、AppImage。

`workspace-artifact-leases.log`：新增模块后 Rust 工作区测试通过。未将 ignored 测试计为通过。


## 同步复核与测量宿主修正

- 桌面连续复测 `sync-2026-09-12T18-17-22.816191+00-00/results.json`：600 个样本，P95 26.68ms，500ms 注入测得 534.49ms 并拒绝；两阶段拓扑只观察到对应测试 Electron 输入流。首轮额外脉冲根因未确定，保留 FAIL 记录，不能声称已证明由系统通知造成。
- Android 后台测试结束后的新一轮测量暴露未附着 WebView/设备休眠问题，截图返回宽度 0。`sync-2026-09-12T18-25-00.417119+00-00/` 为 FAIL。旧 10 分钟采样保留作为 OS 时钟记录，因当时未连续验证窗口附着/屏幕状态，不能单独当作完整可视验收证据。
- 新增 debug 专用 `ProbePlayerActivity` 保持测试窗口唤醒；connect 检查唯一 attached WebView，CDP 按 targetId 选择；捕获先清理旧测量文件并确认新的 PCM 确实开始写入。正式 Activity 不增加保持唤醒策略。重跑结果随后补录。


## 原声准备流式化及当前阻塞

- 现有 Host 原声准备已消费 `SourceAdapter.download_audio_to`：Bilibili 原声选 AAC-LC，分块写独立 staging 文件；缓存通过 64KiB 读取、唯一临时文件、哈希、fsync 和 rename 发布。取消/失败不把半文件变成内容资源，8 个并发同内容缓存写入测试通过。
- 下载连接超时 10 秒、单次读取超时 30 秒；等待 body 数据期间每 200ms 检查取消，阻塞网络取消测试要求 1 秒内返回并清理文件。完整响应、截断响应、取消测试以及 Host 回归通过；`clippy-streaming.log` 无警告，`streaming-cache-tests.log`、`streaming-host-final-tests.log` 为证据。
- 上述改动只改善原声准备和基础设施。正式播放页仍使用旧实现，新任务/资源协议与正式平台宿主仍待接线，不能以本次回归通过宣布播放/KTV 已修复。
- 当前 Android 明确处于安全锁屏：`KeyguardServiceDelegate showing=true secure=true`，唤醒后因锁屏窗口 10 秒超时再次休眠。最新 `sync-2026-09-12T18-28-58.798896+00-00/` 在新 PCM 启动检查阶段失败，没有复用旧采集冒充通过。已请求用户在设备上解锁一次；不需要重复 ADB 授权，也没有修改密码或绕过安全锁。
- 新 connect 会在安全锁屏时明确失败，并只选择 attached、visible、非零尺寸的 WebView。解锁后先跑 35 秒滑动缓冲/同步门禁，再重新跑可视 10 分钟和后续正式双端用例。保持唤醒仅在 debug 测试 Activity 上生效。

## 解锁后的唤醒修复与 v2 原声资源接线

用户解锁后，测试会话设置为充电保持唤醒（7）及 24 小时休眠超时。原值保存在 `artifacts/playback-v1/device-session-192.168.124.10-46381.json`，`device-session.py restore` 可在全部工作结束后按值比较恢复；未修改安全锁凭证。debug 播放 Activity 另持有 KEEP_SCREEN_ON。MediaProjection 启动改用独立任务标记，避免 MIUI 将捕获 Activity 的 Intent 投递到旧播放器任务。

`sync-2026-09-12T19-01-49.956315+00-00/results.json`：Android 603 秒请求、600 对有效采样，基线 P95 41.99ms、最大 42.00ms；500ms 错位注入测得 566.97ms，按预期被拒绝。全程可见性检查 PASS（基线 188 次设备状态样本）。仍限定为 debug 单 video 入口的 compositor/OS 时钟证据，不等同正式发行或物理扬声器/屏幕验收。测量器退出 1 是错位注入的预期，runner 将其记录为门禁 PASS。

测试媒体新增逐次 AAC priming 标定：FFprobe 首包 SkipSamples=1024、PTS=-1024，MSE 映射到 -1024/48000；不以观测延迟反向修正测量。修正前的失败采样保留。`sync-2026-09-12T18-48-39.205268+00-00/` 的 OS 时钟通过，但其人工可见性审计启动过晚，因此不计完整可视通过。

原声路径新增 `OriginalMediaProducer` 与 `MediaResourceService`：只接受本 NativeMediaGateway 已登记的源 URL，使用固定 FFprobe/FFmpeg 获取 decoded PTS、保留轨道时间差、AVC remux 与连续 AAC 编码；动态清单映射在首片提交时原子确定，消费者租约独立释放、续期及过期。服务不引用模型、播放器或分离任务。工具链显式启用 HTTP/TCP，CLI 输入仍限定为本地登记 URL。当前尚缺落盘预算/完整 GC 与正式页面接线。

v2 协议由同一 proto 生成 Rust/TS/Dart DTO；Host、Electron 和 Flutter 桥已连接 `media.resolve/get/release`。能力声明仅公布已实现的 `segmented-original-v1`，任务/调度 schema 不代表 API 已实现。Host 无模型原声集成、资源双消费者释放、原始时间轴测试通过；Web transport 10 项、Flutter codec 4 项、Flutter analyze、Rust Clippy 通过。证据见 `media-v2-host-tests.log`、`media-service-tests.log`、`original-media-decoded-pts-tests.log`、`v2-*`。

新增 `NativePlaybackResources`（有界读取、SHA256 验证）和 `ResourcePlaybackController`（仅消费资源，6 秒起播/4 秒恢复、滑动缓冲、重建跳转、意图/代际隔离）。控制层 5 项单测通过：不足覆盖等待、延迟响应切换、暂停打断 play、跳转、资源代际拒绝。实际浏览器验证和正式页面接线仍在进行。总体状态仍未达到完整播放/KTV 验收。

## 资源控制层浏览器验证与下载前持久化

- `resource-browser-fixed/results.json`、`resource-android/results.json`：真实 Electron/Android WebView 中，新资源控制层读取校验后的分片，画面哈希随播放变化；暂停位置稳定、8 秒跳转保持时间线、释放租约通过。单次跳转含等待前进 0.2 秒约为 1024/1006ms，不是 30 次性能分布。该入口使用 fixture 资源元数据，不能算正式 Host 全链路或输出 PCM 验收。
- 初次浏览器失败保留在 `resource-browser/`、`resource-browser-diagnostic/`。测试元数据适配器遇到 FFprobe 首个 AAC 包缺少 duration，生成了无效首片时长；修正适配器后通过，控制层同时增加非法分片时间拒绝。未改真实媒体时间线来绕过失败。
- 桌面重新生成带 AAC priming 标定的媒体：`sync-2026-09-12T19-20-47.251679+00-00/results.json`，600 对逐秒样本，P95 21.16ms，500ms 注入测得 511.79ms 并拒绝；限定仍为 OS/compositor 单 video 技术入口。
- Host 移除启动时 `prepare_model`。带已安装模型时，用一旦被调用即失败的 separator 验证握手/启动不触发推理初始化；`host-lazy-model-tests.log` 7 项通过、1 项明确 ignored。
- v2 DTO 生成器新增只读 `--check`，固定 protoc 31.1、ts-proto 2.12.3、Dart protoc_plugin 25.0.0；当前字节校验通过。
- 新增 `SeparationPreparation`：下载前持久化 source/model/processing identity、请求去重、需求解除、优先级 aging、单准备租约、暂停/取消/恢复、过期代际隔离。`SeparationService` 在无 Host/player 的条件下重新解析源、下载和哈希校验，再交给已有推理队列；平台调度/API/前台服务尚未接入。长时间 staging 与短暂入队事务分开，取消必须在最终入队 fence 内再次检查；数据库事务失败可重试稳定请求 ID。

`resource-host-output/results.json`：新控制层通过真正的 Host v2 协议、FFprobe/FFmpeg 原声生产者和媒体网关（上游为明确 fixture）验证实际变动画面与输出音频。隔离 Pulse 输出中 440Hz 原声 RMS 0.0624、频率幅值 0.0441；暂停窗口 28,800 样本 RMS=0；跳转/释放通过。首次原生链路 `resource-host-browser/` 暴露尚未发布 init 时误报 timescale=0，已增加等待初始清单与回归测试。仍不是正式页面或发行包验收。

桌面 sidecar 增加协议版本匹配、60 秒请求超时、关闭/进程失败统一拒绝、损坏结果拒绝；2 项真实子进程测试通过。Native stdio 分发采用最多 32 个并发请求、单响应 writer，避免一个耗时媒体解析阻塞所有其他资源的续期/查询。`sidecar-lifecycle-tests.log` 为桥生命周期证据。

`preparation-fenced-tests.log`：准备仓库 5 项、已有 worker 2 项通过；`separation-service-tests.log`：Host 集成 8 项通过、1 项 ignored。验证无播放器、服务重建、实际下载字节哈希入队；stage_inputs 与最终 admission 分开，最终 admission 持准备事务检查租约后只执行短推理入队事务。平台调用和正式任务协议尚未开放，不能据此宣称 M4 完成。

移动 FFI 新增异步 start/poll/cancel：每个 opaque owner 最多 32 个待领取请求，Native 60 秒超时，结果仅可由同 owner 领取一次；destroy 清理该 owner 待回复请求，平台 retain 的运行时所有权独立。Dart 工作 isolate 使用短轮询领取结果，不再同步阻塞在媒体解析上。此变更需新 Native 库和 Flutter 一起打包，旧安装 probe 不能代表新桥；Android 库重建与真机桥验证进行中。

`workspace-resource-preparation-tests.log`：截至异步 FFI 改动前，工作区 release 配置测试通过。`preparation-crash-tests.log` 另验证子任务已提交、准备事务回滚后，重启仍按稳定 request ID 复用唯一推理任务。新增异步 FFI 使用自己的测试记录，不复用先前工作区结果声称覆盖。

`android-async-bridge/results.json`：安装新 debug APK 后，真实 WebView → Flutter channel → Dart isolate → 新异步 Rust FFI → NativeHost 的 12 个混合 v1/v2 请求全部正确关联，合计约 86ms；随后 bootstrap 查询和 WebView reload 后 v2 握手均通过。`ffi-async-tests.log` 3 项、Flutter analyze、Clippy 通过。安装包与设备实际 base.apk 的哈希比较记录在 `android-resource-package-hashes.json`，不代替发行包哈希。

`android-live-playback/results.json`：当前新调试包通过真实 Bilibili 搜索/详情解析，视频 `BV1LeWwz3EZU`、分 P `32526765897`，在设备自身 Native Host/FFprobe/FFmpeg/localhost 网关上生成原声资源；前端新 ResourcePlaybackController 消费。实际 video 呈现帧从 16 增至 168，媒体时间从 0.5s 到 5.567s，画面宽 384；暂停位置稳定并释放资源。不是桌面 Host 代理手机，也没有 fixture 上游。`output-nonsilence.json` 为该 APK UID 的实际输出采集，RMS 0.02765、峰值 0.515，证明不是静音；尚不包含错歌识别或该真实来源的精密同步校准。界面仍为诊断入口，不算正式播放页验收。

`android-live-visible/` 补充屏幕核对：`decoded-frame.png` 为实际解码帧，`device-screen.png` 为 ADB 屏幕合成截图，可见诊断 video 中正在播放同一真实来源。Android CDP 的 `page.screenshot()` 在此设备未包含视频硬件层（显示黑色/空白），因此不再把该截图单独作为视频可见性的依据；保留它以说明测量工具限制。元素 bounds 非零、document 可见、RVFC 前进与 ADB 实际画面交叉核对通过。

多曲回归：`quality-where`（273.60 秒）和 `quality-stay`（206.15 秒）为明确署名的新参考混音，真实模型分别约 36.14/26.66 秒完成。Stay 编码回归通过，但模型个别区间效果不如混音，人工效果基线仍 PENDING。Where 第 5 段无参考人声、模型非常接近原伴奏，AAC192 导致质量指标下降 18.70dB，整轮 **FAIL**；不删除该区间、不降低 0.5dB 门槛。补测 AAC320/512 仍下降 6.75/4.43dB，均不满足门槛。正在验证同一 fMP4/MSE 单时间线下的 FLAC 无损音轨；codec support=true 只算能力查询，必须继续验证解码、实际声音、seek/切换及同步后才能采用。

## 无损伴奏编码与独立任务、产物接口（继续实施中）

新增真实素材 Where you are now 暴露 AAC 192kbps 编码回归：其纯伴奏片段的模型输出已接近参考，AAC 评分损失约 18.70dB；320/512kbps 仍未达到 0.5dB 门槛。失败保留在 `quality-where-measure/`、`codec-quality-candidates/`，没有降低质量阈值。

固定 FFmpeg 工具链增加 FLAC encoder/decoder/parser；伴奏 worker 改用 s16 stereo FLAC/fMP4，时间偏移为 0。处理身份后缀改为 `-44100-stereo-flac16-v3`，入队和执行均拒绝不兼容处理版本，避免把旧 AAC 任务/缓存重新标记为无损产物。原声生产器仍使用 AAC。新增 `dfLa`/STREAMINFO 校验，不仅凭 `fLaC` 标签接受输入。

- `flac-quality-{where,stay,rich-fixed}/results.json`：固定 Linux 工具链离线往返三首模型 PCM，帧数与 SHA-256 均完全一致。
- `quality-{where,stay,rich}-flac-job/`：三首真实模型重新执行完整 worker，生成新处理身份下的分片；`quality-*-flac-measure-v2/quality.json` 编码评分差全部为 0，管线回归 PASS。模型质量批准仍为 PENDING；不能把编码无损等同模型效果批准。
- 测量器保留无参考人声区间参与编码质量回归，但不在这些区间用“必须与原声不同”判断假伴奏。该判断仅对有人声参考的区间适用。`quality-where-flac-original-injection/` 使用真实混音冒充输出作为负对照，必须返回 FAIL/退出码 1。先前误判报告保留。
- `flac-worker-final-tests.log`：4 项真实分片/损坏输入测试及 2 项独立 worker 生命周期测试通过，包括非整 FLAC block 的末尾逐字节往返。
- `flac-desktop-timing/`、`flac-android-timing/`：两端可见帧、暂停、跳转和 FLAC 440Hz 实际音频输出通过。仅属夹具控制层证据；新的长同步正在执行，不能沿用旧 AAC 同步结果当作新编码验收。

Native v2 增加 `separation.ensure/get/releaseRequest` 和 `artifact.acquire/get/release`。前者持久化源与模型身份，后者只取得指定产物的独立读取租约。任务入队不查询 PlayerSession，不初始化模型；播放器释放产物不停止生产者。`SeparationService.snapshot` 在准备到推理阶段保持同一任务 ID 和递增 revision。

`artifact-host-tests.log`：Host 测试 10 PASS、1 ignored；包括无播放器入队、重建 Host 后恢复任务、双消费者独立释放、真实 FFmpeg FLAC 产物经 NativeGateway 读取并验证 SHA。ignored 下载测试不计通过。新 API 尚未声明完整任务/调度能力，正式调度器与 Android 生产 FGS 仍待接线。

Web 增加独立 `NativeArtifactResources`；`ResourcePlaybackController.switchAudio` 在目标覆盖不足时保持原轨，提交时保留当前位置，失败时重建旧轨并暂停。单测共 10 PASS、类型检查 PASS。正式 UI 迁移及两端真实换轨输出正在继续验证，尚未达到完整发行验收。

### 2026-09-13：正式页面、FLAC 输出与后台规则继续验证

当前结论仍为 **未达到发行验收**，不得用下面的局部通过替代全部 P0。

- 工作设备 `192.168.124.10:46381` 持续保持 `Awake / mStayOn=true`；会话设置与原值由 `tool/playback-v1/device-session.py` 保存，尚未恢复，因为实机验证仍在进行。
- 正式桌面 Vue 页面使用单个 video，完成原声帧推进、暂停跳转、伴奏切换、切回原声。`artifacts/playback-v1/formal-desktop/results.json` 为页面操作记录；`captured-track-match.json` 为实际音频输出校验，伴奏相关性 0.923669，原声 0.311497。此项为开发启动的生产代码，尚非最终 AppImage 放行证据。
- FLAC 路径 10 分钟采集：Android `sync-2026-09-12T20-21-57.810814+00-00` 基线 P95 37.063 ms / 注入 500 ms 后 534.019 ms；桌面 `sync-2026-09-12T20-34-58.786746+00-00` 基线 P95 34.724 ms / 注入后 504.043 ms。桌面首次注入采集时钟标定失败记录保留，重测不覆盖失败。上述是 OS/合成器时钟采集，不冒充物理输出或最终发行物验证。
- Android 优化版 Native 的生产前台服务，在全部自有 UI 关闭后将真实分离产物从 2 片推进到 51 片并 finalized。证据目录 `android-production-background-optimized`。此前未优化 Native 的超时失败保留在 `android-production-background`。
- 修正原声选择无法取消伴奏预检的竞态，并在页面组合层阻止迟到的产物获取覆盖新的音轨意图。取消后重新请求伴奏会恢复持久化任务。`audio-intent-race-tests.log` 17 项通过；`scheduler-web-tests.log` Web 全量 86 项通过；`scheduler-web-build.log` 架构、类型和构建通过。
- 新增 Native 持久化调度策略、规则、运行原因、UTC 日预算；新增 `scheduler.get/update/rules/putRule` v2 契约和三语言生成物。规则以稳定请求 ID 跨库入队；停用规则使用 revision 隔离旧提交。`scheduler-persistence-tests.log` 3 项通过，覆盖跨库提交后失败重放、停用旧规则、预算持久化及回拨时钟；`scheduler-api-persistence-tests.log` 通过真实 Host 协议验证重启恢复。
- Android 新增 `NativeSeparationSession`，前台服务与 `SeparationJobService` 共用 Native 生命周期所有权。JobScheduler 提供持久化机会调度，系统停止回调同步撤销 Native 执行许可；充电、非计费网络、交互状态从平台读取，不允许 Web 声明运行条件。**这部分新代码已构建，系统 Job 实机验收尚在进行。**
- 正式 Android 页首次测试原声帧推进通过，跳转失败；发现脚本 `fill()` 后又显式触发 change，造成重复跳转，已修正并重跑。原失败保留在 `formal-android`，不能据此宣称移动端通过。

平台行为依据：[Android JobService 生命周期](https://developer.android.com/reference/android/app/job/JobService)、[JobInfo 周期与持久化](https://developer.android.com/reference/android/app/job/JobInfo.Builder)、[网络计费与连通能力](https://developer.android.com/reference/android/net/NetworkCapabilities)。周期任务是 OS 机会窗口，不承诺精确唤醒时刻。

尚需完成：系统 Job 实机执行/停止证据、桌面平台条件适配、优先级边界抢占和真正检查点恢复、缓存回收/资源预算/事件补拉、旧路径清理、全部 P0 与 30 次性能采样、各平台 3 首真实完整渐进歌曲、最终发行物哈希对应验证、双平台 2 小时 soak、第二档 Android 真机及模型效果批准。保持原门槛。

### 后续进展：窗口恢复、规则运行与迁移清理

- `formal-android-seek-retry/results.json` 四项正式页面操作通过；`captured-track-match.json` 实际输出与伴奏相关性 **0.951082**，与原声 **0.308351**。重复 change 导致的首次失败记录保留。
- `android-system-job/results.json`：全部自有 Activity 关闭且没有前台服务时，生产 JobService 完成真实模型分离，60 次样本覆盖分片增长到 finalized。使用 `cmd jobscheduler run -s` 提供系统机会，尊重约束；不是自然定时唤醒延迟的验收。
- Linux Electron 主进程通过私有继承 FD 向 Native 传递电源/空闲/NetworkManager 网络计费状态，Web RPC 无此写入口。`formal-desktop-platform` 页面通过，输出相关性伴奏 0.926840 / 原声 0.314199；侧车协议测试 2 项通过。
- 清晰度切换在旧资源继续工作期间等待新资源覆盖当前位置，失败时回退旧资源并保持暂停；早先的迟到清晰度请求不能覆盖后来的选择。`quality-intent-tests.log` 20 项通过。
- `priority-boundary-tests.log` 10 项通过，包括边界抢占、旧 worker fencing 与后台任务 aging。分离窗口新增内容/模型/处理版本身份绑定的原子检查点及校验，编码仍使用新 generation。
- `window-resume-real/result.json`：真实音乐 20 秒，先中断、销毁模型实例、再恢复；已完成窗口 mtime 不变，两路 WAV 与不中断运行逐字节一致。`window-resume-real-test.log` 实测通过。新窗口缓存会增加任务磁盘占用，受新策略磁盘预算检查约束，尚需完整长时压测。
- `resource-cleanup-tests-fixed.log` 11 项通过（另 1 项需外部模型的测试未运行），验证原声 release 后目录回收；`resource-lease-tests.log` 2 项通过。伴奏消费 lease 无页面时也定时过期；旧 generation 回收跳过仍被消费的目录和当前 generation。当前 generation 和任务输入仍保留，不将此宣称为完整缓存清空策略。
- 删除旧 `usePlayerPage` 双元素实现、NativeServices 旧 player/separation 写入口及 Host 旧 PlayerState、分离回写和 growing-WAV 路由。v1 旧路由现在返回 MethodNotFound；bootstrap 只在第一次水合时恢复播放信息。对应旧假设测试删除，保留收藏、认证、模型、安全测试，并以新组合层/控制器测试替代播放覆盖。`legacy-removal-web-tests.log` 74 项通过，Web 架构/类型/构建通过；`legacy-removal-host-tests.log` 11 项通过、1 项忽略。
- Flutter analyze 无问题。Flutter 单测首次未配置动态库、第二次测试媒体工具路径不存在，均保留失败；补齐实际测试 Native 库与工具链后 `scheduler-flutter-tests-toolchain.log` **11 项通过**，不将测试环境失败隐藏。
- 任务变更日志、补拉与分页列表接口继续实施，准备验证断连/重启/gap；不宣称尚未验证的接口已通过。

剩余项不能从前述清单直接划除：磁盘满/缓存完整治理及资源竞争，Android 最新窗口恢复/系统停止回调，资源事件与全套故障注入，性能基线冻结和 30 次采样，3 首完整渐进播放，最终发行物及双端 2 小时 soak，第二档 Android 真机和模型质量批准。全部 P0 仍未放行。

### 打包后的完整歌曲回归：发现并保留失败

- `task-events-host-tests.log`、`task-events-journal-tests.log` 已通过：真实 Host 事件补拉/分页/重启要求 resync；SQLite 回滚不产生事件，日志保留 4096 条并报告 gap。资源事件仍未完成。
- 工作设备仍 `Awake / mStayOn=true`，AC 供电；防锁屏会话尚在使用，未恢复原设置。
- 预先冻结当前设备资源/性能门槛：见 [当前设备预算](current-device-budgets.md) 和 `m0-budgets-v1.json`。这不是实测通过，完整歌曲公网功能测试不计为本地性能样本。
- Linux 候选 r2 依赖/来源校验通过，但完整真实歌曲在首次切伴奏时失败。根因为 Electron IPC 丢失 Native 的结构化错误码，把 ARTIFACT_NOT_READY 误当成不可恢复错误。主进程现在传递结构化结果，preload 再还原错误；r3 成功进入任务 running / finalized=false 的实际音轨切换阶段。首次可执行文件名错误的脚本失败也保留。
- r3、r4 的完整歌曲测试暴露末尾挂起，**不计通过**。先修正不足 250ms 的已完成末尾被主动暂停；随后发现 SourceBuffer.remove 会重新打开 ended MediaSource，回收后需要恢复 EOS。r5 修复同时保留后向缓冲回收，不能以关闭回收绕过资源预算。规范依据：[MSE SourceBuffer remove](https://www.w3.org/TR/media-source-2/)。结束后重新播放也重建从零开始的缓冲，避免读取已被回收的开头。
- 声音负判据有效：第一首《日不落》前奏纯吉他，伴奏/原声相关性均约 1，`packaged-full-song-1-ipc-fixed/captured-track-match.json` 为 FAIL。新版脚本固定有人声窗口（日不落 18.5 秒、红日 3 秒、小孩 1 秒），在任务 running 且产物未完成时采集该窗口，然后从零完整播放伴奏。窗口来自素材内容检查，相关性门槛不变；无声或不可区分的前奏不能算去人声证据。
- Android 首个正式 release 候选（本地持久化验收签名，非发布者商店签名）SHA-256 `cf8d3cbfacdd6bbf5417eb2f53310195f3249437755f84a4e48b63d0e4df4a30`，包校验通过。首次 MIUI 安装提示超时失败保留；重试通过 ADB 点击明确的“继续安装”完成。`release-android-ui/` 保存无 CDP 的冷启、搜索固定真实视频、详情及两张可见视频帧截图。
- 正式 APK 模型下载未成功，KTV 提示必须先安装模型。此项不计通过，不能把已有诊断包模型复制当成正式包安装流程成功。已为模型下载补充连接/读取/总时限，并在超出固定文件大小时停止写入、清理临时文件；`model-download-bounds-tests-final.log` 四项通过，包括超大响应、截断重试、校验失败清理和取消。当前网络下载根因及正式 APK 输出捕获仍待解决。

当前仍未通过全部 P0；r5 完整歌曲、正式 APK 重测、30 次性能样本、双端 2 小时 soak、第二档 Android 和人工模型效果批准等不能记为已完成。

### r5 桌面真实完整歌曲验证通过

`packaged-r5-song-{1,2,3}/results.json` 均通过五项：原声帧推进、暂停跳转、任务仍 running 且 finalized=false 时切入伴奏、从零到自然 ended 的完整伴奏播放、跳回开头后切回原声。三条固定来源分别为 `BV1dB4y1H7Y8`（180.511s）、`BV194EMzrELX`（220.729s）、`BV1cQtvePE9D`（132.400s）。独立音频校验 `captured-track-match.json` 均 PASS：

| 来源 | 与伴奏相关性 | 与原声相关性 |
| --- | --- | --- |
| 日不落 | 0.999702 | 0.886999 |
| 红日 | 0.999826 | 0.704306 |
| 小孩 | 0.999274 | 0.207668 |

功能测试允许并行运行，不能把这些耗时混入冻结的独占本地性能样本。运行的是 electron-builder 的 linux-unpacked 正式内容，AppImage 静态校验通过；AppImage SHA-256 `34deea276d6cb092e67b998e8351ddca367b39a2164eb1b749580946792376e6`。仍需 AppImage 实际入口/Wayland及冷启动、完整性能和 soak 门禁，不能仅凭解包目录运行声明 RELEASE-01 全通过。

`current-web-tests-r5.log`：Web 全量 **77 项通过**。Android r5 release APK SHA-256 `b700e311062b0510dd6e480936b03697615087702b283cf84dde2373470bdfe9`，静态校验及覆盖安装通过。设备已有网络路由临时启用后模型下载仍失败，已恢复先前停止状态，记录于 `android-network-session.json`。防锁屏会话保持生效。

### 正式 Android APK 的实际原声输出

已使用设备自带 `com.miui.screenrecorder` 的“系统内录”，不启用 release CDP、不改变正式包 capture policy，录到真实播放页视频与音频。首次样本 `release-android-ui/actual-output-match.json` 为 FAIL（PCM RMS=0）；检查发现系统媒体音量为 0。将测试音量临时调至 30/150 后重录：`release-android-ui-volume-retry/actual-output-match.json` **PASS**，与固定真实来源 `BV1cQtvePE9D` 的原声相关性 **0.978176**、RMS **0.002972**。完整录屏及验证脚本保存在该目录，实际 APK 哈希为 r5 的 `b700e311...bdfe9`。音量已恢复 0，录制服务已停止。锁屏会话仍保持，因为后续工作未完。

这证明正式 APK 实际出声及来源身份；不把十秒原声样本扩充为 KTV、30 次性能或校准音画同步通过。首份长录制只保留自有应用播放区间，设置操作区间已排除；首次静音失败仍保留。


### 下载恢复、目录互斥与 r8 实机回归

- 模型下载新增固定内置模型的 HF-Mirror 回退；两处来源均检查同一固定长度和 SHA-256，模型与许可证一起处理，不允许 Web 任意指定镜像 URL。网络超时、连接失败、完整性失败、初始化失败和存储失败分别显示，取消不重试。`model-mirror-tests-final.log` 5 项通过；手机生产 Native 诊断 `android-model-mirror-diagnostic` 在约 55 秒完成下载、校验、初始化，但这不是正式 APK 页面通过。
- Native 数据目录增加进程生命期互斥和孤儿原声资源清理；只有独占目录后才清理 UUID 资源目录，保留非资源哨兵文件与任务产物。桌面回归通过。Android r8 冷启动失败：Rust 1.91 标准库显式不支持 Android `File::try_lock`。r9 改为 Android Bionic `flock(LOCK_EX | LOCK_NB)`，失败时区分占用和系统错误；正在重新打包与实机回归。失败不从报告删除。
- 通知栏停止分离现在关闭该应用的所有前台/系统执行许可并取消已登记 Job，防止另一个并发 Job 继续推理。编译完成，真实并发停止验收尚待运行。
- r8 Linux AppImage 静态校验通过，SHA-256 `bed9e16fbac78faba535c314613a6fb1ad553a9b0b3abad95a399df8f1f0fa82`。固定其打包内容运行 10 分钟预热加 2 小时桌面连续操作测试，证据目录 `desktop-soak-r8`；记录真实 PCM、帧推进、资源及控制操作，未完成前不标记 SOAK-01 通过。Android r8 来源校验检测到构建时源版本差异，已保留 `candidate-android-verify-r8.log`，不能充当最终候选。

工作期间设备保持 `stay_on_while_plugged_in=7`、`screen_off_timeout=86400000`，已确认 `Awake / mStayOn=true`；未修改安全锁。正式验收仍未全部通过。


### Android r11 正式页面与构建闭环

- Android `flock` 修复后正式 APK 冷启动恢复。r9 在正式模型页面实际下载/安装 KARA 成功；其 Native GPU 初始化不满足设备约束，已明确回退 tract CPU。原始错误长文字挤坏页面布局，保留 `release-android-r9-model/model-layout-failure.png`。r11 修正栅格宽度并显示简明 CPU 回退说明，原始原因仍保存在 Native 诊断。
- r8/r9 的来源校验失败揭示 `build-release.sh` 仅复用已有 Web dist。现默认重建 Web，自定义 dist 必须通过当前来源校验；打包完成自动执行正式 APK 校验。r11 校验通过，SHA-256 `8fbdb02937f5e2920db672168472691849a7d17b2c630e1508e91ee888f0f327`；仍为本机验收签名，不冒称商店发布身份。
- `native-workspace-r9.log` 全量 94 通过、4 忽略、0 失败；`flutter-analyze-r10.log` 无问题，`flutter-tests-r11.log` 11 通过。忽略项没有计作通过。
- r11 正式 APK 在真实《小孩(弹唱版)》分离尚未完成时已播放伴奏，系统内录与逐次页面采样保存在 `release-android-r11`，还需完整结束及独立输出比对后判断该项。桌面 r8 长测保持原包不变，Android 优化 Native probe 已更新至 r11，准备三首全曲的任务状态和实际输出联合取证。


### 三首移动完整歌曲与产物通知、真实写满故障

- `android-r11-song-3`（小孩）和 `android-r11-song-1`（日不落）：完整伴奏播放、生产未完成时实际出声、暂停/seek/回原声均通过；实际输出伴奏相关性分别 0.999942、0.999885，原声相关性 0.225832、0.877630。使用优化生产 Native 的 debug capture host，独立于正式 APK 的系统内录证据，不冒称 release 包的全部三首通过。红日继续运行。
- r11 正式 APK 的 `release-android-r11` 完整播放到 2:12 后停止，保留 172 秒系统内录；样本音轨身份 PASS。录制第 20 秒的画面匹配源约 14.4 秒，音频匹配约 16.96 秒。已排除解码 seek 和音频 packet gap；仍需校准系统录制时序并排查实际同步，不能凭身份 PASS 宣称该录制的 A/V 达标。
- `events.get` 增加 `artifact` topic，独立游标、同进程 epoch、4096 条上限、每批 256；在持久任务 journal 更新后读取原子产物清单，按 artifactKey/generation/revision 去重，重连/gap 仍要求快照 resync。读取失败不提前推进 journal 游标。真实 worker 生成清单后的重放、双 topic 相互独立已由 `artifact-events-integration-test.log` 验证；Host 12 通过、1 忽略。播放器仍使用权威快照，任务运行不依赖任何播放订阅。
- 在私有 user/mount namespace 内挂载 4 MiB tmpfs，真实 ENOSPC 测试通过（`real-enospc-test.log`）：旧清单与缓存内容保持、失败临时文件清除、随后可继续写入。修复 `atomic_write` 失败未清理临时文件；首次动态库路径环境失败保留。此项覆盖文件提交，不扩张为所有 CACHE-01 场景已通过。
- 存储展示开始计入 v2 任务/产物与原声资源目录；建议性扫描忽略并发回收消失的条目、不跟随子项符号链接。`storage-and-events-host-tests.log` 12 通过、1 忽略。新的 Linux 候选在独立目录构建，持续运行的 r8 长测包不被替换。


### r12 阻断回归与 r13 供片修复（未放行）

- `appimage-r12-wayland`：AppImage 实际入口通过完整《日不落》，使用独立 DBus/配置的嵌套 KWin Wayland 与强制 ozone Wayland，非用户现有桌面替换；不冒称独立 Wayland 登录会话性能通过。
- `appimage-r12-x11` 在 48.298667 秒停滞后超时；`android-r11-song-2` 在 219.374255 秒停滞后超时。两者都有可播区间却不再推进，均 FAIL。`desktop-soak-r8` 第 79 次动作之后检测声画停滞，约第 26 分钟结束为 FAIL，不计入后续版本所需两小时。
- 缓存完整产物重播 Android 红日能结束；桌面缓存诊断也捕获了真实 kEnded，但诊断脚本未跳过已关闭的 SourceBuffer 导致采样失败，该诊断不是 PASS。这些结果将范围缩到动态供片/恢复过程，而非直接认定模型输出损坏。
- 控制器原来在供片 tick 内等待 `video.play()`，而播放 Promise 可能等待后续数据/EOS 才解决，阻断后续 tick 和结束标记。r13 改为带 generation/意图 fencing 的异步播放请求，供片继续运行，EOS 先提交；UI 仅在媒体非暂停且 readyState≥3 时投影 playing。跳过无旧数据可移除的重复 SourceBuffer.remove，避免反复重开 EOS/重置 demuxer 读取。
- `play-promise-regression.log` 18 项通过，含真实 Promise 未解决时仍继续追加和提交 EOS、以及 decoder underflow 不冒报 playing。Web 全量继续验证。`native-workspace-r13.log` 94 通过、5 忽略；新增忽略项为需隔离挂载的 ENOSPC 测试，已单独实测通过。旧 lease 测试的 20 ms 存活期在构建负载中提前过期，改为 2 秒存活/2.1 秒等待后验证过期，不改变生产 120 秒 TTL；首次失败保留。
- r13 AppImage 校验通过，SHA-256 `06e86af6c321f6e13259b1f768c4b28270e075f012cfa571e04216255df0c97c`。重新从零运行 `desktop-soak-r13`（实际 AppImage 入口）、`appimage-r13-x11` 与 `android-r13-song-2`。尚未取得完整结果，不提前划除阻断项。

### r13 后续实测与 Android 通知缺口（2026-09-13）

- r13 实际 AppImage 入口：X11 小孩整曲 5 项通过，实际伴奏相关性 0.999233、原声 0.208568。嵌套 KWin Wayland 日不落整曲 5 项通过；首次 18.5 秒窗口因伴奏/原声差值 0.0933 不足冻结 0.1 门槛而失败，保留原报告。预先用独立参考选定 50 秒含人声窗口后重跑，伴奏 0.999920、原声 0.611114，通过；未放宽门槛。嵌套 Wayland 不等同原生登录会话性能。
- r13 Android 红日整曲通过，实际伴奏 0.999670、原声 0.721304；当前 Web 修复后另两首尚未重跑。
- r11 正式 APK 系统录屏进一步逐点核对：10～50 秒音频内容相对画面领先约 2.46～2.56 秒，原始结果保留。独立非周期闪光/音调 MP4 校准发现录屏固有偏差约 0.23～0.28 秒，加入 3 秒暂停后约 0.30～0.31 秒；不足以解释该差异，真实来源同步仍未通过。
- Android 通知操作实测暴露 manifest 未声明 POST_NOTIFICATIONS；修复声明和首次用户发起处理时请求。进一步调整为授权回调后启动服务，避免授权前首次通知被丢弃。拒绝不阻止合法 FGS 执行，应用内任务控制仍保留；拒绝后不反复弹窗。MIUI 通知操作入口仍在真机验证，r13/r14/r15 notification stop timeout 均保留，不能标为停止/恢复通过。
- r13 桌面 10 分钟预热加 2 小时长测仍运行；Android 长测尚未开始。设备 stay-on=7、timeout=86400000、Awake/mStayOn=true。

### r16 Android 后台停止/恢复与正式 APK 实测

- 通知增加标准 BigTextStyle 及操作图标。已掌握 MIUI 双指展开手势；旧超时证据没有改写。真机点击“停止处理”后，FGS/JobService 执行权均释放，scheduler.blockedReason=PLATFORM_NOT_RUNNING，产物 generation/revision 在 22 秒内保持不变（android-stop-all-r16-red）。强制 JobScheduler `-f` 仅用于让两个 owner 同时存在，不证明自然调度时机或系统约束满足；之前 `-s` 因系统约束拒绝的结果保留。
- 后续 harness 误用不完整 resume 请求失败；生产协议未更改。系统失去执行权会将任务回到 queued，重新 ensure 同一身份取得执行权；同一 taskId 从 checkpoint 11/generation 1 恢复并完成到 checkpoint 106/generation 2，产物没有跨任务重建（android-stop-all-r16-resume）。同时另一正式应用在前台播放，验证分离执行不依赖播放页面。
- r16 release APK SHA-256：6539522f81105145352b52147400d1e312336598a15c114dec2f5ece7d8e4814。升级安装、冷启、搜索、小孩已准备好伴奏整曲播放完成。首次通知权限拒绝后播放仍能继续。录屏 10 个抽样点伴奏相关性均 >0.998，音频相对画面约 0.25～0.35 秒，与独立系统录屏校准近似；没有复现 r11 的约 2.56 秒偏差。该次为缓存伴奏，不能代替渐进过程及 10 分钟同步门禁。见 release-android-r16/av-series.json。
- Android r16 诊断宿主长测于 2026-09-13 08:42:13（北京时间）开始，10 分钟预热加 2 小时，真实 Native/Web 与自己 UID 的连续音频捕获。尚无最终结果。正式包长测不能由此替代。

### Android 长测首轮资源失败与渲染调整

- android-soak-r16 首次采样即失败：PSS 1074.88 MiB 未越界，但 Graphics 315.625 MiB 超过冻结 256 MiB。之后 dumpsys 显示主要来自 EGL mtrack（约 318 MiB），并非把缺失值当零。首轮只有渐进启动证据，没有长测通过证据。
- 正在验证 r17 Android WebView 使用原生 Hybrid Composition，避免全屏页面经过 Flutter SurfaceTexture 的额外合成。Flutter analyze 通过；尚待实际资源和交互验证，不先认定已修复。此模式的代价与兼容限制参见 Flutter 官方平台视图文档：https://docs.flutter.dev/platform-integration/android/platform-views 。

### r18 交互解耦与补充故障验证

- r17 原生合成已将 Android 图形内存降至约 105 MiB，但长测第 4 次操作暴露后台任务运行期间切回原声后“伴奏”按钮一直禁用。r18 将音轨请求等待状态与任务执行状态分离；后台任务仍在运行时可以再次选择伴奏，不自动取消任务。回归先失败再修复通过，证据 background-mode-regression-{before,after}.log。
- 详情页处理路由参数变化，异步创建播放会话按用户意图排序；离页与迟到旧分 P 请求不会覆盖新会话。新增 100 个分 P 请求逆序返回及离页/路由替换回归。Web 82 项、Flutter 11 项通过；该单测不冒充 ARCH-03 真机 100 次完整输出验收。
- r18 AppImage SHA-256 fb713a0edb8e0417571eb1125334d7b06bbfaaca983598d709895e44c82807de；r18 release APK SHA-256 b74ea6b999a376a04f14c3e1399dc2c18ab9b28555d8e06d9a6072b456cc2ee9。
- r18 新版桌面与 Android 诊断宿主长测已启动；旧 r13 桌面长测仍保留，不能归为 r18 包结果。
- 独立显示冻结负对照 display-freeze-r18：解码画面 hash 与播放时钟仍变化时，屏幕覆盖冻结的像素差为 0；正常显示像素差 24.56，冻结判据拒绝错误输出。此项为测试入口故障注入，不是最终包物理屏幕验收。
- 模型试听材料见 model-quality-review.md，仍等人工结论。

### r18 输出复核、缓存租约与长任务预算缺陷

- r18 AppImage 实际入口三首完整渐进歌曲均通过。日不落（嵌套 Wayland）伴奏/原声相关性 0.999929/0.661357，红日（X11）0.999839/0.694898，小孩（X11）0.999300/0.219602。目录为 appimage-r18-wayland-song1、appimage-r18-x11-song2、appimage-r18-x11-song3。不是原生 Wayland 登录性能结论。
- cache-lease-r18：使用 r18 打包 Native、真实完整模型产物，缓存清理后存活租约可读；实际等待 141 秒，空闲租约 URL 返回 404，而持续续租消费者可读；重新 acquire 成功。没有将此扩张为全部缓存淘汰或界面恢复通过。
- artifact-faults-r18：真实 FLAC 产物的独立损坏发布者，正常清单通过；删除分片被连续覆盖/不可变清单判据发现，重复分片及半片发布被 Native 拒绝。此项不冒充可见输出或模型质量验证。
- local-performance-visible-r18-r2 完成 120 次，但合成器帧采样稀疏，不能证明首帧门槛。实际音频诊断的原声启动 P95 约 2.40 秒，seek/换轨约 0.71～0.76 秒，启动未达 2 秒门槛。后续窗口修正样本及失败全部保留；r3 缺少测试源环境配置失败，r4 启动超时，r5 四次诊断成功，r6 在资源尚未就绪的末尾换轨失败且仅完成 27 次。这些与并发分离/编译有资源竞争，不算独占本地性能通过。
- source-transitions-r18 在实际 AppImage 中完成 55 次切歌/多分 P 操作后失败：147 分钟后台任务触发磁盘预算反复中断，临时文件消失后又自动重试，generation 增长而 checkpoint 停在 337。保留原数据库、清单、PCM 和失败；未标 ARCH-03 通过。清理脚本首次 request 字段错误也保留，随后使用正确 requestId 取消测试任务。
- r19 正在修复上述预算循环：预算中断持久暂停当前任务、记录 DISK_BUDGET_EXHAUSTED，只有明确恢复才再执行；调度器在 fencing 后等旧工作退出，避免提前接纳下一 generation；原始音频解码增加取消检查。当前 r18 长测仍保持原包，结果不会归入 r19。

### r19/r20 回归中的限制与新增修复

- r19 Web 83 项通过；磁盘暂停两项持久化/fencing 回归与解码取消回归通过。disk-budget-live-r19 在原 147 分钟任务上证明：4 GiB 配置触发后，任务在同一 generation/检查点持久暂停两分钟，没有自动重试。随后改为 8 GiB 的独立恢复场景 180 秒内未取得新检查点，FAIL；不能将扩预算视为原门槛通过。
- 解码取消检查最初借用了产物检查点回调，导致空进度也进行 SQLite 写提交。r20 改为只读验证 owner/generation/有效期/停止请求；1000 次检查不改变任务 revision。另新增“解码阶段取消要及时确认”回归，先复现 Conflict 失败，再由 worker 确认 pending stop，避免等待租约过期。
- r19 的 48 分钟来源切换测试在 9 次后发现 generation 重启，仍 FAIL；不能以状态恰为 running 判正常。两轮 source-transitions 的清理均已核对 SQLite 最终 cancelled。r18 已完成的 55 次导航实际 PCM 身份比对全部通过，仍不等于 100 次门槛通过。
- desktop-soak-r13 在约 122 分钟、365 次操作后因画面未推进失败，未完成十分钟预热后两小时。365 个已记录音频窗口身份全通过；观察到的十分钟中位数内存斜率约 24.20 MiB/小时，但最后桶不完整，资源总门禁不计 PASS。测试期间另有 GUI 窗口与构建 I/O 竞争，后续可见窗口测试串行执行并补充可见性/错误诊断；不覆盖原失败。
- Android r19 构建后来源校验捕获构建期间源码变化，报告 mismatch，未安装、不可作为候选放行。待 r20 代码固定后重新构建。

### r21–r23 生命周期、真实停滞与当前验收缺口

- r21 修复平台停止后阻塞推理仍运行、快速 start 又接纳下一执行的问题。runner 保留单一循环，失去平台执行权先 fencing，再等待阻塞推理/编码退出；stop/start 不通过 abort 旧循环绕过排空。真实线程门闩测试包含旧 abort 行为负对照：旧行为最大并发 2，修复后最大并发 1。该测试使用标明的假推理，不冒充模型性能。证据 runner-drain-with-negative-r21.log。
- r22 页面重新绑定原声资源时同步原声标签；播放失败有明确“重新加载播放”入口，保留位置、释放旧资源并重新获取，不取消后台分离。Web 85 项通过。
- android-soak-r18 在约 78 分钟、231 次已完成操作后失败。231 个实际 PCM 窗口身份均通过，但未达到两小时，资源门禁亦不通过。设备始终 Awake/mStayOn=true，页面 visible，失败时 currentTime=1、paused=false、readyState=4、buffered=[0,31.346937]、已解码 9 帧却长期不推进，没有 Media pipeline error。不能归咎于锁屏或把 readyState 视为真实输出。
- android-stall-r18 保留完整 CDP 事件及音频服务状态。暂停/播放、轻微 seek 均未恢复；重建到原声再到伴奏可恢复连续时钟与画面。随机停滞的底层触发仍未完全定位。
- r23 控制器对已缓冲、期望播放的时钟进行观察：1 秒无推进投影 buffering，5 秒后保留原租约/音轨重建一次；同一操作再次持续停滞报 MEDIA_CLOCK_STALLED，由用户明确重试。此为有界故障恢复，不能把原始长测失败改记通过，也不替代 2 秒正常性能门槛。新增冻结时钟及正常推进/暂停回归，Web 87 项与构建通过。正式包及真机恢复路径继续验证。

### r24 真机重试位置修复与候选包

- r23 真机故障恢复第一轮脚本只改变 hash 路由而未重载旧页面；补充唯一导航 URL，并核对入口脚本和 build-provenance。旧两次失败不作为新版证据。持续速率冻结的故障注入还须跨越 load/loadedmetadata 的速率恢复，r3/r4 无法持续注入的失败均保留。
- r23-r5 真实持续冻结能触发一次重建后 MEDIA_CLOCK_STALLED，但明确重试错误地从零开始。原因为旧 media.load() 的 timeupdate=0 经页面直接写回会话；模拟资源替换测试未覆盖该浏览器事件。
- r24 在绑定开始保存恢复位置；页面时间更新使用控制器当前 generation 的位置，绑定期间不接受旧元素时间。新增对应回归先 FAIL（retry-position-before-r24.log），修复后 Web 88 项与构建通过。Native r23 全量 99 PASS、5 ignored；本轮 Native 未改变。
- android-recovery-r24：严格核对当前入口脚本，在现有真机诊断宿主中注入实际时钟冻结；一次自动重建保留伴奏，持续故障只重建一次后报错，明确重试从 20.411 秒恢复原声，原分离 taskId 未取消。独立 AudioPlaybackCapture PCM：恢复伴奏与伴奏/原声相关性 0.999999976/0.343441；恢复原声与原声/伴奏 0.999744/0.697823，均 PASS。此项是受控故障、已缓存素材，不冒充自然长测、完整渐进或模型质量放行。
- disk-budget-live-r23：真实 147 分钟任务在 4 GiB 下持久暂停 120 秒、generation/checkpoint 不变；明确调整为 8 GiB 的独立恢复场景，同一 taskId 检查点 337→343，通过。8 GiB 场景不能改写原冻结 4 GiB 门槛。
- r24 正式 APK SHA-256 7657632cfb1503b450dc7fdfaf1bf5c1cd6aa085446f4747279d3a79ce054dac；AppImage SHA-256 77399349e12df7a41effda8f43b62942632de0e2a8d7a20df3c2c0a720cc18b5。两者来源、依赖、签名/打包检查通过，workspace-sha256:658c301eea7b310ea13c736b3fccd1ce2003b6a45c00d377fe1fea32700ca9c8。APK 已从 r16 保留数据升级并冷启到搜索页。完整正式包验收继续，不标 RELEASE-02 或 SOAK-01 通过。

### r25 统计竞态与正式包输出复核

- source-transitions-r24 的 44 个已完成导航实际音频身份全部 PASS，但第 45 个动作观察到 generation 1→2，ARCH-03 仍 FAIL。最终取消已在 SQLite 确认。未将正确音轨局部结果扩张为 100 次通过。
- 定位到后台磁盘遍历的确定竞态：枚举临时文件后、stat 前发生原子 rename，会返回 NotFound；旧实现将其升级为 SCHEDULER_STORAGE_ERROR，runner 会中断并重新排队。真实 rename 的确定性回归先 FAIL，修复后 PASS。r25 只忽略已枚举子项正常消失；根目录缺失及其他 I/O 错误仍上报；另测子目录并发清理。Native 全量 102 PASS、5 ignored。此为已证实的重启触发路径，不声称缺失的历史 reason 日志已经存在。
- r25 AppImage SHA-256 dd56af40f4666407ae42e666bcad89bc780238b07579aa5a4f8f3700bc44f769；APK SHA-256 404850120a4779d31d8e6cad1c6e5778764ac4f2d96e06701ba3f81c41c120bd。打包、来源和签名检查通过，workspace-sha256:1273540a13a94cfa36bc89486d1246f1c5894cf5fcbf43b6100cf29b7241ecd8。正式 APK 已保留数据升级。播放 Web 源码与 r24 相同。
- desktop-soak-r18 完成 10 分钟预热加两小时、390 次动作，控制与瞬时资源检查通过；十分钟中位数内存斜率 -8.30 MiB/小时、RSS 峰值 1193.26 MiB。独立录音 389/390 通过，第 81 窗口整段相关性 0.736；四分之一秒拆分确认仍为原声，但约 21.333ms 的时间重复。保留 FAIL，不改原门槛或删除样本。GPU 补采仅部分时间段，不冒称全程采样。
- release-android-r24-song1（日不落）：渐进伴奏正常推进，但 230 秒播放等待截止时为 2:59/3:00，原 runner 保留超时 FAIL；后续 UI 为 3:00/3:00 且显示播放按钮。不得直接改成整轮 PASS。正常非缓冲窗口的录音匹配约 0.999，录屏偏置约 0.24–0.34 秒；暂停窗口的低相关性不能用于直接估算同步。
- release-android-r24-song2（红日）：真实已签名安装包，准备未完时切伴奏，正常到结束，327.8 秒包含启动、准备、暂停操作和录屏导出。初次分析误用了 16:9 裁剪，已另存 4:3 正确裁剪结果，不覆盖旧报告。正常窗口匹配 >0.996，缓冲跨越窗口仍须分别判定。
- release-android-r24-song3（小孩）：缓存对照正常结束，165.6 秒包含准备与操作；10 个录音窗口均匹配伴奏。缓存阶段连续推进支持进一步排查渐进生产/供片等待；不据此宣布完整同步门禁通过。
- 正式 Android 进程的 /proc/PID/fd 被系统拒绝；设备现有 Perfetto 文本配置也不支持 resolve_process_fds（android-fd-observability-r24）。仍记不可测，不按零。字段官方定义见 https://android.googlesource.com/platform/external/perfetto/+/refs/heads/ui-stable/protos/perfetto/config/process_stats/process_stats_config.proto 。

### r26 流式分离存储与消费端竞态

- r25 ARCH-03 在 43 次后因真实 4 GiB 存储预算暂停，generation 保持 1、checkpoint 1269，未再出现枚举改名竞态重启。43 个实际 PCM 窗口身份全部通过，但导航数量门禁仍 FAIL。
- 定位重复存储：48 分钟素材的窗口检查点约 1.8 GiB、冗余整轨 WAV 约 897 MiB、FLAC 约 273 MiB，运行时还有解码临时 PCM。r26 给 AudioSeparator 增加 separate_streaming，MDX 直接向 worker 输出 PCM，不额外落两个整轨 WAV；独立导出接口保留。真实模型取消/续跑/字节一致性通过，见 streaming-no-wav-r26.log。首次测试错误地使用非 64 位 checkpoint identity，失败单独保留，不算生产问题。历史完成任务中间文件回收仍待补齐。
- 拖动进度使正在进行的伴奏切换收到 AbortError，原页面把消费者被替换误记成分离失败。新增回归先 FAIL（seek-switch-before-r26.log），修复为保留伴奏意图并在新位置重试，不修改生产任务；Web 全量 89 PASS。
- android-release-soak-r25 在 5 个完整动作后，清晰度请求尚未提交就检查原声音轨而失败。保留原录屏和 FAIL；android-quality-diagnostic-r25 观测到切换约 9.25 秒完成（包括 ADB 点击/树采样开销及公网准备，不能用作本地 2 秒性能样本）。补充诊断从结束状态选择伴奏也出现错误，仍需定位，不能将整轮失败全部归给脚本。
- 设备复核 stay_on_while_plugged_in=7，Awake/mStayOn=true，正式长测失败不是锁屏。r26 脚本等待目标清晰度实际出现后再核对音轨；未放宽输出或性能标准。
- r26 AppImage SHA-256 c10064b72d8c2484a6edeee9b164eaf9857334138e3e7907bbb3daaac44a9fb4；来源 workspace-sha256:ae90b931c03e74053daac9b4a8bb31defb5c30946ca10b96ede3361fc6a47e54，打包与来源检查通过。新版 100 次实际切歌/分 P 复测已启动，尚无结论。

### r27 历史中间文件回收与结束后选择

- 已完成任务的窗口检查点、所有已 fencing 的旧 generation 临时 stems 目录不再永久占用预算。worker 在接纳新 generation 后、完成持久提交后清理；预算检查重新对账，覆盖升级遗留和提交后进程退出的清理缺口。当前运行 generation 的临时目录、未完成任务的 windows、输入身份文件和各 generation 的正式 instrumental 分片均保留。scratch-collection-r27 使用真实 SQLite 租约过期和文件目录验证上述边界与幂等，PASS；不声称此项等同于完整产物缓存淘汰。
- 结束后选择伴奏曾在 duration 位置触发 AUDIO_TARGET_NOT_READY；结束后清晰度切换同样无法满足剩余覆盖。两项均先复现 FAIL（ended-track-before-r27、ended-quality-before-r27），修复为在结束后为下一次重播准备位置零并保持暂停，不能擅自播放。Web 全量 91 PASS。真机复核与最终包构建继续。
- r26 正式 APK 已构建并保存，SHA-256 ffd1854743a5c4711d6690aed262dc4176ad68f35431e8c949e2edd10f8bc2e1，未用其代替后续 r27 结论。

### r27 正式包复核与继续发现的验收问题

- r27 APK SHA-256 020f1bfd53efa6ac22d92e28b33705e965b1d0a9c7f11b02d00e4f651fa85d9e，AppImage SHA-256 600b7e75b888d76dfcbfc5ac4566c43a69c11c87deaa132346dd3672f94f54e8，来源 workspace-sha256:b2c01f156d60abc31961e947492db6d0fee35d968564175ca9111227bf4e038c。依赖、来源、签名检查通过；APK 保留数据升级成功。Native 全量 103 PASS、6 ignored。
- android-ended-r27：正式 APK 真实完整结束后选择伴奏，停在 0:00 且不自动播放，明确点击后推进到 0:03，控制路径 PASS；此项未单独录音，不冒称声音验收。
- source-transitions-r26 后台 48 分钟任务在原 4 GiB 预算内正常完成，checkpoint 1379、generation 1。第 91 次 P1 播放启动失败，页面出现重试入口，测试保留 90 次后 FAIL；失败原因仍需补充诊断，不先归因网络或放宽 100 次门槛。
- android-release-soak-r27 仅完成 1 个动作后退出：换轨瞬间无障碍树省略时间节点，StopIteration 的字符串为空；保存树中确实无时间文本，同期截图可见 0:10/3:40。r27-r2 补有限等待与完整 traceback，并要求后台任务已进入渐进伴奏后再离页。原失败和录屏保留，未算长测通过。
- local-performance-visible-r27 的复制宿主缺少同版本 libwebgpu_dawn.so，加载器失败，未产生有效性能样本。r27-r2 已补依赖并通过 ldd，继续验证。播放命令前的本地准备单独记时，热播放样本要求原声/视频 finalized，不能将准备时间隐去后称冷启动通过。
- pipewire-capture-r27 原生录音路径目前不可信：无 monitor 属性时静音；补 stream.capture.sink 后出现缺段（整体相关性低，部分四分之一秒窗口约 1）。与导航运行重叠的诊断不用于性能或播放放行。后续须串行验证捕获，不将第二条录音存在视为可靠。

### 自动化收尾转人工回归

- 按 2026-09-13 的决定停止继续扩张收尾自动化，后续最终回归由人工执行，清单见 `manual-regression-handoff.md`。
- android-release-soak-r27-r2 被人工停止在约 4.5 分钟、13 个已完成动作；录屏、动作和资源采样已保存，不能计入两小时门禁。
- local-performance-visible-r27-r2 被人工停止在 111/120 个命令样本附近；没有完整结果，不计算 P95 放行结论。
- 所有相关测试进程均已停止。设备媒体音量恢复为 0，常亮设置恢复为原值 `stay_on_while_plugged_in=0`、`screen_off_timeout=600000`，MIUI 录屏画质恢复为 32Mbps。
