# Web 插件 SDK 1.1

包格式为 [manifest schema](../../packages/plugin-contracts/manifest.schema.json)。公共 TypeScript 契约在 [SDK](../../packages/plugin-sdk/src/index.ts)，播放控制协议在 [player.ts](../../packages/contracts/src/player.ts)。入口必须是打包后的 ESM；不依赖宿主的 npm 路径或平台原生库。

```ts
export function createPlan(context, selection) {
  return {
    nodes: [{ id: 'effect', nodeId: selection.nodeId }], edges: [],
    inputs: [{ kind: 'audio', to: { node: 'effect', port: 0 } }],
    outputs: [{ kind: 'audio', from: { node: 'effect', port: 0 } }],
    order: { stage: 300 },
  }
}
export function createNode(nodeId, context, configuration) {
  return {
    process(inputs, parameters, signal) {
      const input = inputs[0]
      return [{ ...input, data: Float32Array.from(input.data, value => value * (parameters[0] ?? 1)) }]
    },
    dispose() {},
  }
}
export async function call(method, payload, context) { /* 插件自有控制和任务 */ }
export async function dispose() { /* 取消任务并释放共享会话 */ }
```

`context.assets` 给出版本资源的 CORS URL；`context.storage` 提供插件独立的结构化持久存储；`context.call` 访问通用宿主能力；`context.decodeAudio` 为离线任务提供同样的流式解码；`context.publish` 发布插件事件。模块共享资源，createNode 的实例状态分别持有。

当前规范化输入为 48 kHz 双声道；模型的特定采样率转换属于插件，可使用 SDK 的 `@miaobb/plugin-sdk/resample`。`process` 可读取 AbortSignal，在协作让出执行权后检查取消；已提交的 GPU 推理等待完成后释放。

音频输入：`kind=audio`、秒制 timestamp、sampleRate、channels、frames、交错 Float32Array。输出保持样本时间、帧数和格式。视频输入：`kind=video`、timestamp、VideoFrame；修改时返回新帧，颜色和时间描述由浏览器帧保留。所有输入只读。返回数组按当前媒体类型的输出端口顺序排列，不能把已返回的帧关闭或缓冲转移给另一个所有者。

标准调用：

| 调用 | 用途 |
| --- | --- |
| `player.snapshot/getGraph/open/play/pause/seek/volume/rate/setNodes/setGraph` | Web 播放状态和处理图；更改图使用 expectedRevision |
| `media.resolve/release` | 媒体源解析和释放 |
| `accounts.getCredentials` | 原始账号 Cookie/Token |
| `app.getRawSnapshot/getStoredState/getCoreSnapshot` | 原始应用状态、收藏、设置 |
| `system.getEnvironment` / `storage.getUsage` / `auth.*` | 宿主环境、存储用量与账号流程 |
| `plugin.storage.*` / `plugin.download.*` / `plugin.network.request` | 通用宿主文件、下载和网络能力 |
| `plugin.exportBlob` / `plugin.exportStream` | 小二进制或插件分块结果通过桌面保存/Android SAF 导出 |
| 插件自有 `plugin.settings.*` / `plugin.cache.*` / `plugin.tasks.*` | 转交插件模块，宿主不定义业务格式 |

`plugin.exportStream` 接受 `{filename, bytes, stream: {method, request, chunks}}`；宿主顺序调用插件的 method 并附加 index，插件每次返回 `{buffer: ArrayBuffer}`。块内再按 192 KiB 写入临时文件，完成后打开系统保存对话框并清理临时文件。`plugin.exportBlob` 接受小文件的 `{filename, buffer}`。两者只在用户导出时使用；原始媒体热路径不经 JSON/base64。面板通过 MessageChannel 调用 API，面板与播放器界面没有业务耦合。

默认处理方案由插件 createPlan 指定局部结构和显式出口；旧 SDK 单节点包有同类第一输出兼容适配。开发 API 的显式图可以连接任一已声明输出。分支共享原始输入；`$host` mix/compose 按输入索引读取权重。每个 Web 媒体类型独立执行；输出依赖同类输入，不支持跨媒体出口互相阻塞。

除保留的通用宿主命名空间外，`plugins.call` 将方法原样交给插件 `call`，不要求使用特定业务方法名。manifest 的 backgroundTasks.triggers 声明需要的应用事件，运行时调用插件 `plugin.activate`；事件只提供激活机会，任务策略和缓存解释由插件实现。媒体回调内的 player 调用只允许读状态，避免等待自身所在的控制事务；面板和后台任务可通过同一接口控制播放。

## 自动处理方案

WebPlugin.createPlan(context, selection) 返回 PluginPlan：局部 nodes、edges、inputs（外部媒体类型到局部输入端口）、outputs（媒体类型到显式局部输出端口）、order（可选 stage、before、after）。局部节点 id 在宿主中以插件实例命名空间展开。createNode 只负责节点执行，不负责替换整张图。没有 createPlan 的简单插件使用显式 manifest 节点端口兼容适配；多输出插件应明确声明输出。

顺序约束优先于启用顺序；无约束稳定保序。用户简单上下移动作为稳定排序的偏好，不能覆盖硬约束。player.getGraph 返回最近一次编译的结构快照 resolvedGraph，以及插件选择 nodes；当前实时参数以 nodes 为准，参数更新作用于原局部节点。显式 player.setGraph 保留为开发 API，普通 UI 不提供图编辑器。

面板接收 miaobb:connect 消息与 MessagePort，并带 context.mode（settings/playback）和 theme。插件页面仅展示当前上下文职责。宿主负责主题同步/高度适配，插件负责业务与交互。公共接口不得加入 separation、vocal、instrumental、模型名等专用控制方法。

计算窗与交付粒度分离：blockFrames 声明长窗的节点及其祖先预计算，下游轻量节点在 40ms 交付块上执行。插件参数按其依赖节点的下一次处理生效，宿主不假装已预计算的重节点结果可以即时重写。局部 host 节点默认使用其 parameters 固定权重；inheritParameters=true 时才继承所属效果的参数。

宿主源码指纹与独立插件包摘要分开验证。system.getEnvironment.pluginSdk 来自与安装器共用的 SDK_VERSION，当前为 1.1.0；插件必须在 manifest.sdk 声明其最低能力版本。
