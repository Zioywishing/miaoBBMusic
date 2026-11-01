> 历史方案：当前 Web 流水线以 [plugin-pipeline](../plugin-pipeline/README.md) 为准，本文不再作为实现或验收约束。

# 技术方案：单时间线播放与独立分离任务

> 本文为历史设计。最新目标见 [插件系统与原生音视频流水线技术方案](../plugin-pipeline/technical-design.md)，统一缓冲与异常行为见 [缓冲规范](../plugin-pipeline/buffering-and-errors.md)。旧 MSE 输出、分离专属宿主服务及账号信息边界以新方案为准；下文实施状态仅针对历史阶段。

> 性能优先修订已明确：以下完整下载／哈希、持久化发布、大固定水位及保守并发规则只描述旧方案，不进入新实时数据路径。历史算法与测量可参考，不能把旧保护机制整体迁入新内核。

> 状态：实施中，尚未完成整体验收。范围及决策见 [索引](README.md)，验收条目见 [验收方案](acceptance-plan.md)。

## 1. 当前问题与重构目标

审查基线：

- `apps/web/src/pages/player/hooks/usePlayerPage.ts` 吞掉部分 play 失败，前端、Host 快照和页面轮询同时修改播放状态，以 350ms 偏差阈值 seek 外部 audio。
- `apps/web/src/pages/player/components/PlayerView.vue` 同时持有 video/audio，媒体自带控制未完整纳入状态机。
- `native/host/src/host.rs` 分离启动依赖当前 player，结果写入完成时的当前 player，任务粒度不足以隔离分 P。
- `native/host/src/source.rs` 普通播放走 progressive，分离另行下载 DASH 音频；缺少显式的共同时间基准。
- `native/core/src/infrastructure/media_gateway.rs` 本地 Range 请求整文件读入内存，growing WAV 协议不再作为目标播放协议。
- 当前生产 Host 在最终双 stem 文件完成后发布，不能据历史报告认定渐进播放已实现。

目标是建立可独立验证的资源、任务、产物和播放链路。现有鉴权、收藏、模型校验、桥接和推理能力可复用，但不直接沿用旧播放状态语义。

## 2. 模块及依赖

```text
KTV 用例 / 批量入口 / 自动规则
               |
               v
       SeparationTaskService <--- Scheduler / PlatformExecutionHost
               |                         （运行条件、执行许可）
               v
MediaResourceService --> SeparationWorker --> ArtifactRepository
          |                                      |
          +----------> MediaGateway <------------+
                            |        产物事件/清单
                            v
Vue View <--> PlaybackController --> MSE Adapter --> 单个 video
```

| 模块 | 拥有的状态 | 禁止事项 |
| --- | --- | --- |
| MediaResourceService | 源描述、鉴权刷新、下载、内容身份、时间映射 | 不知道当前页面或播放会话 |
| SeparationTaskService | 任务状态、请求来源、重试、取消、持久化 | 不读写 player，不调用 play/pause/seek |
| Scheduler | 优先级、队列、公平性、资源预算、运行条件 | 不管理 MSE，不自行改歌曲或音轨 |
| SeparationWorker | 模型会话、解码、推理窗口、编码进度 | 不直接发布 UI 状态，不跨桥传 PCM |
| ArtifactRepository | 分片、清单版本、覆盖区间、最终产物、租约 | 不把文件存在等同于可播放 |
| MediaGateway | 本地媒体字节传输、Range、令牌 | 不调度推理，不决定播放模式 |
| PlaybackController | 用户意图、实际媒体状态、会话、换轨事务 | 不承担分离队列或任务持久化 |
| Vue/Pinia | 控制器和任务事件的展示投影 | 不通过快照覆盖实时播放状态 |

KTV 用例可以调用任务服务并把 artifactKey 交给播放器；这种上层编排不形成分离模块对播放器的反向依赖。任务模块必须能通过无 UI 的 Host/CLI 集成入口使用。

## 3. 身份、数据模型与存储

### 3.1 资源身份

- `sourceKey`：provider + videoId + partId + 源版本信息，用于下载前查找；签名 URL 不属于身份。
- `contentHash`：稳定源音频内容哈希，用于完成校验后的复用。初期允许完整源音频下载后再推理；“渐进”首先指无需等完整推理，不承诺首字节下载后立即推理。
- `artifactKey`：contentHash + modelHash + 解码/重采样版本 + 推理参数 + 编码配置 + 时间线算法版本的规范化哈希。
- 下载前用 provisional key 合并相同请求，确认内容后事务性归并为最终 key；源版本变化不得复用旧产物。
- 视频变体记录 codec、分辨率、帧率、时间基、起始 PTS、duration、随机访问点；与音频使用同一内容时间轴，而不是假设二者都从零开始。

> 迁移说明：上面的整文件内容身份不再是开始处理的前提。新方案使用流式临时身份／有效区间，必要校验随读写增量完成，静态配置指纹只在变更时计算。

### 3.2 任务与产物分离

`SeparationTask` 包含 taskId、sourceKey、artifactKey（可暂缺）、modelHash、参数版本、状态、阶段、优先级、requestedBy、attempt、cancelRequested、checkpoint、错误、时间戳及 revision。没有 playerSessionId 字段。

`ArtifactManifest` 包含 artifactKey、generation、revision、duration、轨道 init 描述、codec、timescale、timelineOrigin、priming/padding 映射、已提交分片列表、coverage、finalized 和质量校验结果。

每片包含 trackId、sequence、startPts、durationTicks、有效样本数、byteLength、sha256、对象句柄及依赖的 init generation。覆盖区间由连续、已校验的分片计算，不能用百分比或单个 playable 布尔值代替。

`PlaybackSession` 包含 sessionId、generation、commandSequence、sourceKey、selectedAudio、desiredState、observedState、position、bufferedRanges、订阅 artifactKey 和事务标识。只在播放层出现。

SQLite 保存任务、请求关联、产物清单、分片元数据和调度检查点；文件系统存不可变媒体对象。先写临时文件、校验并原子改名，再事务提交清单，最后发事件。崩溃后扫描孤儿文件并清理/对账，不发布半写分片。

> 迁移说明：这段事务顺序仅适用于插件选择保存的持久产物／检查点，不作为实时播放发布条件。新内核可直接消费已完成的有效内存帧，可选缓存落盘失败不能阻塞播放。

## 4. 任务状态机与后台调度

任务状态：`queued -> running -> completed`；running 可进入 pausing/paused、cancelling/cancelled、retry_wait 或 failed。phase 单独表达 resolving/downloading/decoding/separating/encoding/finalizing。

- 同一 artifactKey 只允许一个有效生产者；worker lease + fencing generation 防止崩溃重启后的旧 worker 继续提交。
- 初始推理并发为 1；优先级按前台请求、手动批量、自动预处理排序，加入等待老化防止后台永久饥饿。

> 迁移说明：上面的并发值是历史基线。新方案依据设备／后端与实际供给压力决定并发和分块，不默认全局串行或为了假设中的争用长期限速。
- 前台请求提升同任务优先级，不创建重复推理。消费解除只删请求关联；显式全局取消与“停止当前等待”是不同操作。
- 在推理窗口边界抢占；正在运行的不可中断后端调用结束后检查取消标记，禁止再发布过期结果。
- 重启从最后已提交且校验通过的分片恢复。重新解码/推理所需上下文由 checkpoint 和模型窗口决定，不能简单跳到文件字节偏移。
- 模型版本在任务创建时固定；模型更新不改变运行任务。重试保留逻辑任务身份，递增 attempt 和 worker generation。
- 磁盘压力可暂停生产，播放与下载/推理共用资源预算。播放器停止消费不自动暂停后台任务；MSE 反压、网关传输反压与后台产物保留策略分别管理。
- 自动规则支持启停、仅充电、网络条件、空闲条件与每日预算。规则调度和状态持久化纳入首版，复杂自动策略 UI 可后置。

### 后台生命周期的具体边界

“无播放页”与“操作系统关闭进程”不能混为一谈：

- Linux：窗口隐藏但应用运行时任务继续；退出应用时检查点保存，重新启动恢复。独立常驻服务和关机后执行不在首版承诺内。
- Android：无播放页且应用在前台可执行；长任务后台执行通过符合目标系统要求的前台服务承载并展示任务通知，自动机会调度由 WorkManager 等平台机制唤醒。具体 service 类型、权限、启动限制、超时及目标 SDK 合规要求必须在实施阶段核查官方文档。
- Android 禁止依赖 WebView JS 定时器保活。进程被系统回收后恢复队列；强制停止后不承诺自动运行，用户再次启动后恢复。
- 平台执行许可仅影响任务运行条件，不引入任务对播放器的依赖。平台限制或用户禁用后台时显示 paused/reason，不能伪装正在处理。

## 5. 分片与时间线

### 5.1 封装决策与首轮验证

目标为 fMP4，视频优先可复制的 H.264，音频先验证 AAC-LC；实际 codecs 字符串必须来自产物并经目标 WebView 探测。桌面使用受控 FFmpeg 工具链，Android 评估随包 native libavformat/libavcodec 的最小构建，通过同一 Rust port 适配。固定源码/构建配置/许可证清单，禁止依赖设备预装 ffmpeg。

这些是待验证实现选择，M0 必须验证真实打包、编码器可用性、许可配置和输出兼容性。目标编码不支持时明确失败或采用经批准的兼容配置，不能静默退化为整首 KTV。

推理窗口与传输分片分开：初始传输目标约 2 秒，最终按完整音频帧和视频随机访问点切分；不声称第 2 秒一定完成推理。优先流复制视频，若源随机访问点稀疏，明确扩大片长或选择其他变体，转码的成本另行测量。

### 5.2 样本级约束

- 全流程以整数样本数/时间基计算，浮点秒只用于 UI。建立源 PTS 到 canonical timeline 的映射，保留非零起点、edit list 和音视频时长差。
- 分离窗口重叠、裁切、补偿、重采样必须保持有效样本计数，明确末尾 padding。
- 编码器保持跨分片连续会话；不把每片当独立音频重新编码而重复引入 priming。重启编码必须在可验证的新 generation 边界处理 delay/init，并以重新构建 MSE 的保守路径衔接。
- 分片完成并通过结构、时长、样本和哈希检查后才加入 coverage；发布后不可变。失败或取消不改变已发布分片字节。
- 初版顺序推理，不承诺跳到未生成的远端位置后马上生成该片。未来需求区间提示可影响调度策略，但不改任务正确性。

### 5.3 MSE 播放

单个 video 连接 MediaSource，采用音频与视频各一个 SourceBuffer（在 M0 验证目标 codec 组合）。原声和伴奏都作为所选音轨送入同一音频 buffer。append/remove 串行化，严格等待 updateend，处理 abort/error/QuotaExceededError。

初始调参基线：音视频共同连续缓冲达到 6 秒才启动/切入；末尾不足 6 秒且 finalized 时允许剩余完整区间；缓冲耗尽后共同区间达到 4 秒再恢复。前向 buffer 上限 30 秒，后向保留 10 秒。所有数值经基准设备标定并版本化。

> 迁移说明：以上秒数不适用于新流水线。新方案分别标定启动、seek 和恢复的低延迟水位，按供给有界调整；保留音视频统一缓冲，不保留预设长等待。

换伴奏事务：捕获当前 position 与播放意图 -> 检查目标时间覆盖 -> 同步暂停 -> 更换音频缓冲 -> 恢复到相同内容位置 -> 等待共同可播区间 -> 根据意图恢复 -> 成功提交模式。首版允许短暂缓冲，不承诺无缝换轨；不回到开头。更换缓冲不可靠时重建整个 MediaSource，保留位置，仍只使用一个 video。

清晰度切换和 seek 使用同类事务。每次命令带 session generation，过期解析、seeked、append 和任务事件必须丢弃。用户在准备中暂停时，后续加载完成不得自动播放。

缺少目标伴奏区间时 UI 提供等待或原声选择，不自动冒充伴奏。任务失败时保留已验证区间并明确状态；已选等待策略可在耗尽后停止。页面卸载按产品路由策略释放播放控制器或转交应用级实例，分离任务不受影响。

## 6. 协议与事件

在 `packages/contracts/proto` 新增版本化类型，重新生成 TS/Rust/Dart；不复用旧字段表达不同含义。新客户端必须协商能力 `segmented-playback-v1`、`independent-separation-v1`，不匹配时提示更新。

| 拟定 API | 核心参数/结果 |
| --- | --- |
| media.resolve | sourceKey -> 轨道描述、变体、时间映射、opaque 资源句柄 |
| separation.ensure | sourceKey、modelHash、参数、requestId、priority -> taskId、artifactKey/provisionalKey、reused |
| separation.get/list | taskId/筛选、cursor -> 持久化任务快照 |
| separation.pause/resume/cancel | taskId、expectedRevision、幂等 requestId -> 接受命令后的 revision；不是完成承诺 |
| separation.releaseRequest | requestId -> 解除该需求关联，不等同全局取消 |
| scheduler.updatePolicy | revision、运行条件/预算 -> 新策略版本 |
| artifact.getManifest | artifactKey、knownRevision -> 清单及完整 coverage |
| artifact.acquire/renew/release | artifactKey、消费者 lease -> 生命周期内可用资源句柄 |
| events.subscribe | topic、cursor -> 有序增量；过期 cursor 返回 resync-required |

任务事件含 taskId/revision，产物事件含 artifactKey/generation/revision；先持久化后发布。允许重复投递，消费者幂等；检测序号间隙后只补拉相关任务/产物快照。新进程有独立 stream epoch，不能把重置序号视为旧事件。

播放命令通过前端 PlaybackController 本地接口执行，不再用 Rust `updatePlaybackState` RPC 伪造实际播放。只按需保存恢复位置，携带会话身份和单调序号；Native 保存的恢复记录不作为实时 UI 权威。

## 7. 网关、缓存及安全

- 媒体数据只走 localhost 字节通道，不走 Hybrid JSON。Cookie、源签名 URL、鉴权头留在 Native；日志脱敏。
- 支持 GET/HEAD、合法的闭区间/开放/suffix Range、206、416、Content-Range 及取消连接；本地文件 seek 后限定长度流式读，禁止每次整文件加载。
- 对确定的 app origin 设置 CORS，限制 token 生命周期和作用域。远程请求校验源域及重定向，不能让客户端任意 URL 成为带 Cookie 的代理目标。
- 以引用/租约保护播放中的分片，设置租约过期恢复机制。任务保留、产物 LRU、孤儿对象回收分开；清理时先撤销可获取性，再等待有效租约释放。
- 源 URL 过期重新解析并核对内容身份；超时、备用源切换、有限退避重试可观测。权限或内容变更不能无限重试。

## 8. 可观测性与性能

每次运行记录 buildHash、modelHash、device、backend、sourceKey（脱敏）、taskId、artifactKey、sessionId（只在消费侧）、generation 和 traceId。

分开测量解析、下载、解码、模型加载、窗口推理、编码、首个覆盖区间、首帧、首次出声、缓冲、seek/换轨、取消与恢复耗时。错误代码至少区分 SOURCE_AUTH、SOURCE_EXPIRED、MEDIA_UNSUPPORTED、MSE_APPEND、PLAY_REJECTED、MODEL_INVALID、INFERENCE_FAILED、DISK_FULL、BACKGROUND_RESTRICTED。

记录 RTF=推理及相关处理耗时/有效音频时长，另测下载和启动开销。RTF<1 是持续供给的重要条件但不是充分条件；还需为抖动和播放竞争留余量。RTF>=1 时给出更多预缓冲或同步等待，不承诺整首无停顿。

## 9. 参考及待核查项

- [MSE](https://developer.mozilla.org/en-US/docs/Web/API/MediaSource)：SourceBuffer 与 MediaSource 生命周期。
- [HTMLMediaElement.play](https://developer.mozilla.org/en-US/docs/Web/API/HTMLMediaElement/play)：拒绝与实际播放确认。
- [FFmpeg](https://ffmpeg.org/ffmpeg.html)、[封装格式](https://ffmpeg.org/ffmpeg-formats.html)：流映射、复制及分片封装。
- Android 后台机制、目标 SDK 限制、编码库选型与许可证、最低 WebView 版本在 M0 按当时官方资料核查，记录决策。上述 API 存在不等于目标发行设备已经验证。
