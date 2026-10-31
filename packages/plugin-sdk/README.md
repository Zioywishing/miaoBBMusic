# 插件作者 SDK

插件只依赖公开 SDK／ABI，不导入宿主的 Vue、Pinia 或 Rust 业务模块。首期产物为 Linux x64、Android arm64 原生包，以及不携带原生库的通用 JS 控制面板；WASM 媒体节点不作为当前已提供的运行能力。

## 原始媒体接口

[`miaobb_plugin.h`](../plugin-contracts/include/miaobb_plugin.h) 和 [`Rust ABI`](../plugin-contracts/rust/src/lib.rs) 定义相同的版本化 C 布局：

- `miaobb_streaming_audio_v1`：同步原位 f32 PCM，独占借用到调用返回。保留输入采样率／声道，兼容串联链共用缓冲，不逐节点创建队列或复制。
- `miaobb_audio_node_v1`：窗口／异步音频，各端口独立提交数据及 EOS。当前窗口适配格式为 48 kHz 双声道，转换限制在该支路。`AGAIN` 保留调用者输入；`receive` 非阻塞，输出消费后恰好释放一次。
- `miaobb_media_node_v1`：多端口音频、视频、元数据；CPU、DRM DMA-BUF、AHardwareBuffer 使用宿主持有的句柄。独占写入使用 `make_writable`，分支共享后写入才复制；异步输入显式 retain。使用完 GPU 输入后提交消费 fence，不能在每个节点用 CPU 等待。
- `MediaHostApi`：分配、转换、COW、描述、生产／消费 fence、组内 GPU 上下文与 GPU 合成。`gpu_compose` 使用设备侧依赖，输出为独占分配的 GPU 缓冲，不能与输入别名。CPU readback 是显式转换边界。
- 可选 `miaobb_parameter_event_v1`：复制带 epoch、内容生效时间及平滑时长的参数事件。reset 后用当前配置恢复参数；旧 epoch 事件不得继续生效。不实现扩展的节点采用下一次处理调用边界的普通参数接口。
- 可选 `miaobb_work_status_v1`：非阻塞返回空闲、计算、反压或输入等待，以及真实进展和计算预算。只对实际计算核对截止时间，不能把暂停、缺输入或慢消费者当作无响应。

输入／输出遵循同一内容时间轴，每个端口有序返回，不能把离散未来区间标为连续覆盖。节点自行处理算法窗口、有效样本、延迟和业务缓存。宿主按最终必需输出统一缓冲，处理慢不会自动旁路或换回原始音轨。

节点清单声明各端口类型。多媒体节点宜为每个输出填写 `dependencies`（输入端口索引）及 `latencyUs`；省略依赖表示依赖全部输入。独立音视频输出不应误报为互相依赖。保留有限解码池输入的节点声明 `retained_frames`；长保留／汇合边界按需脱离解码池，不能占满解码器所需的图像额度。

`reset/destroy` 必须结束旧工作，释放引用并停止旧回调。原生库固定到媒体进程寿命，更新／卸载通过通用停组、工作进程重启和输出重绑完成，不热卸载驱动或推理运行库。

## 控制与后台任务

[`panel.js`](src/panel.js) 提供 `request(method, payload)` 和 `subscribe(topics, callback)`；面板通过 MessagePort 调用公开应用接口。[Rust SDK](rust/src/lib.rs) 根据节点／任务配置中的 `hostBridge` 创建客户端。控制 RPC 不传 PCM／视频，不在实时处理回调中发起阻塞请求。

- 应用信息：`app.getCoreSnapshot/getRawSnapshot/getStoredState`、`accounts.getCredentials`、`system.getEnvironment`、搜索／详情／收藏／设置接口。原始 Cookie／Token 不做接口级脱敏，安装即信任，不逐项询问权限。
- 事件：`plugin.events.wait` 返回合并后的失效通知与 cursor，内容通过权威读取接口重取；`resnapshot` 表示需重新取快照。账号、设置、收藏、插件、系统条件和播放控制有独立主题。没有持久事件日志或逐媒体块通知。
- 网络：`plugin.network.request` 传方法、URL、headers、文本 body；返回状态、headers 和文本 body。有大小上限的大文件使用 `plugin.download`，不要经控制 RPC 搬运媒体。
- 私有目录：`plugin.storage.paths/read/write/list/remove/import/resolve`；area 为 data、cache、models、temp。import 默认同盘移动，显式 copy 才复制。`plugin.exportFile` 由两端交互桥提供系统保存窗口。
- 下载：`plugin.download.start/get/cancel/forget`，流式大小／SHA-256 校验，目标位于插件私有目录。
- 源：`media.prepareNative/releaseNative` 获取独立源租约；`media.registerFile/registerRemote` 支持自选来源及显式 headers。`media.getSourceIdentity` 复用实际源响应的强 ETag，未取得可信版本时明确为未验证，不先整文件下载／哈希。
- 播放图：`nativePlayer.getGraph/setNodes/setGraph`；修改带预期 revision，实例 ID 相互独立。源端点为 `$source`（0 音频、1 视频），最终端点为 `$output`／`$videoOutput`。通用 `$host` 的 mix／compose 按输入编号声明权重。
- 背景任务：`miaobb_task_v1` 在通用工作线程执行；公开 `TaskContext` 提供取消、合并进度、结果及独立原始媒体游标。`plugin.tasks.start/list/cancel/forget` 管理运行请求，持久业务记录和检查点由插件保存。`backgroundTasks` 声明启动／条件变更等激活触发，插件自行决定规则、预算和任务准入。

## 分发与示例

[清单 Schema](../plugin-contracts/manifest.schema.json) 声明身份、版本、SDK、平台、最低系统、入口、依赖、能力、端口、后台入口和数据可读范围。能力用于兼容性说明，不逐项授权。Android 本地库须满足 arm64 和 16 KiB load 对齐；原生组件仅随插件包分发。

[`pack.py`](../../tool/plugin-pipeline/pack.py) 使用显式文件映射和流式摘要生成 `.mbplugin`。GitHub 订阅读取预构建 Releases；更新暂存、用户选择应用，版本文件不原地覆盖。数据升级／降级必须满足清单可读范围，插件记录实际数据版本。

示例包括 [gain](../../examples/plugins/gain/plugin.c)、[clip](../../examples/plugins/clip/plugin.c)、[A/V GPU 节点](../../examples/plugins/media-gain/plugin.c)、[通用 JS 面板](../../examples/plugins/session-tools/panel.html) 和[独立分离插件](../../plugins/separation/README.md)。delay 仅用于回归，不随应用发行。日志写 stderr，避免泄露原始凭据；不占媒体工作进程 stdout。

以上描述当前源码接口；集中构建、设备支持及验收结果以[实施状态](../../docs/plugin-pipeline/execution-status.md)为准。
