> 历史方案：当前 Web 流水线以 [plugin-pipeline](../plugin-pipeline/README.md) 为准，本文不再作为实现或验收约束。

# 分阶段实施计划

> 本文是旧 MSE／内置分离架构的历史实施计划。当前执行依据为 [性能优先的插件流水线实施计划](../plugin-pipeline/implementation-plan.md)。下文的阶段、持久产物链路和旧迁移步骤不作为新内核要求；新方案默认组内执行、增量变更、分类型数据迁移，不强制完整副本或双版本预热。

> 状态：实施中，M0 验证及 M1 底座已部分落地；最新证据与未通过项见 [执行状态](execution-status.md)。按 [技术方案](technical-design.md) 落地，按 [验收方案](acceptance-plan.md) 验证。

## M0：验证最难的链路，冻结选型与预算

交付：

- 独立于业务页的单 video MSE 验证入口：视频/音频 fMP4 追加、延迟供片、耗尽恢复、换音轨、同位置重建 MediaSource。
- 真实 arm64 WebView 和 Linux Electron 的音画捕获证据；验证 release 中可用的编码/封装库、codec/init/时间基组合。
- 无播放器的真实模型执行入口，测推理窗口、RTF、原声到伴奏延迟与固定语料效果基线。
- Android 后台执行机制及当前目标 SDK 约束的官方资料核查，至少完成一条后台任务验证。
- `decisions.md`（实施时新增）：锁定依赖版本/构建配置、许可证、最低设备组合、采集方式、模型质量、内存/GPU/线程/磁盘预算、取消最长窗口及首段性能上限。

通过条件：PLAY-02/03、MODEL-01 的技术样例真实成立，声音/帧采集有效；故障注入静音与 500ms 偏移会被检测；不得只有桌面通过就进入全量 UI 迁移。

退出条件：若任一目标平台 MSE/codec 或媒体输出无法满足要求，记录具体阻塞并回到路线三内部调整封装/兼容实现。改变渐进需求或路线必须经用户确认，不能静默交付整首方案。

## M1：建立独立资源、任务与产物底座

交付：

- 新 domain/application ports，SQLite 迁移，source/artifact 身份、任务状态机、请求幂等、worker lease/fencing。
- 无 player 的任务创建/暂停/取消/恢复和并发去重，分 P/模型隔离，平台调度接口。
- 产物原子提交、coverage、校验、租约、缓存回收与崩溃对账。
- 新版协议与三语言生成物，能力握手和事件补拉。

通过条件：ARCH-01/02/04、TASK-01/02/03、CACHE-01 的集成测试通过；`separation.ensure` 不能读取 Host 当前 player。

## M2：标准媒体管线与原声播放器

交付：

- 媒体探测、PTS 归一、DASH/可用 progressive 处理、兼容 codec、随机访问点与缓存策略。
- 本地文件/分片网关及正确 Range、取消、错误分类、源刷新。
- 页面外 PlaybackController、单媒体状态机、MSE 队列、清晰度/seek 事务与会话隔离。

通过条件：MEDIA-01/02/03、PLAY-01/04/07 通过；本地首帧、声音、seek 性能达标；原声不依赖模型或分离服务在线。

## M3：接入真正的渐进 KTV

交付：

- 推理窗口到连续编码分片的桥接，时间映射、priming、末片、重启 generation 处理。
- KTV 用例 ensure 任务并订阅 artifact；同位置切换、coverage UI、同步耗尽/恢复与未生成区间操作。
- 任务事件不覆盖 player；重复/迟到事件、暂停时加载、跨歌跨分 P 的隔离。

通过条件：PLAY-02/03/05/06/08、MODEL-01/02、ARCH-03 通过；真实模型完整歌曲在任务未完成时已经输出伴奏，不接受仅模拟分片通过。

## M4：后台调度和资源治理

交付：

- 持久化优先级队列、前台提升、公平性、分片边界暂停恢复和自动规则执行。
- Android 平台执行宿主与通知/限制原因，Linux 隐藏窗口与重启恢复。
- 模型/下载/磁盘/MSE 独立预算，播放和推理竞争压测及可观测诊断。

通过条件：TASK-04/05、BG-01/02、SOAK-01 通过。关闭所有播放器实例也能按规则运行真实任务，WebView 重载不能丢任务。

## M5：迁移、删除旧路径、发行验收

交付：

- 替换旧 player hook 双元素同步和 Host 分离回写逻辑；bootstrap 只用于启动恢复，不覆盖实时播放。
- 清除旧 growing WAV 播放入口、obsolete playable 语义和相应假设测试；保留有价值的协议/模型/安全测试并迁移。
- 全量故障注入与发行证据包，新增本次验收报告与操作/恢复说明。

通过条件：全部适用 P0 与冻结性能门槛通过；AppImage/APK 精确哈希与测试记录对应。`docs/v0/acceptance-report.md` 不作为放行依据。

## 建议代码落点

以下路径为规划，实施时可按现有风格微调，但边界不得合并回页面或 Host 大函数：

| 落点 | 内容 |
| --- | --- |
| `native/core/src/domain/{media,separation,artifacts}.rs` | 身份、任务状态、清单和业务不变量 |
| `native/core/src/application/{media,separation,scheduler,artifacts}.rs` | 用例与 ports 调用；不依赖 UI |
| `native/core/src/infrastructure/` | SQLite repository、分片封装、推理 worker、网关 |
| `native/host/src/` | 协议分发/生命周期注入，拆出专用 dispatcher |
| `apps/web/src/playback/` | PlaybackController、MSE adapter、状态机及媒体事件 |
| `apps/web/src/services/` | 新任务/产物协议适配，保留 DTO 映射边界 |
| `apps/mobile/` 与 `apps/desktop/` | 平台任务执行许可、生命周期及资源诊断 |
| `packages/contracts/proto/` | 版本化 schema 与生成输入 |

## 数据与兼容迁移

- 新数据 schema 用单调版本；迁移前备份元数据，采用扩展再切换，避免旧程序误读新任务。
- 旧 WAV 只有通过内容/模型/时间映射校验后才可转换导入；身份不全标为 legacy，不因文件名相似直接复用。
- 旧运行中任务没有可靠检查点时标为 interrupted，说明原因并允许用户重启；不得伪造成 running。
- 开发阶段可以显式选择旧/新实现进行比较，但一条会话只用一种内核。发布门禁禁止静默回退旧双元素或 fixture。
- 回退是重新安装经验证版本及恢复兼容元数据，不保证新 schema 可被旧程序直接使用。用户收藏、登录与独立媒体文件不得随播放迁移删除。

## 执行纪律

每阶段提交可审查代码、契约变更、对应测试结果与剩余风险后再进入下一阶段。先运行与变更相关的测试，再在阶段出口跑约定门禁；不以单测数量或覆盖率替代实际媒体证据。

本计划不预设“写完代码即完成”。缺少设备、捕获、效果基线或目标平台通过证据时明确阻塞点，继续可独立推进的工作，但不标记该阶段/平台已验收。
