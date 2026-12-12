# Web 插件 SDK 1.1

插件包为 manifestVersion 2 的同一 Web ZIP，在 Linux 与 Android 共享 ESM、WASM 和 WebGPU 资源。

`WebPlugin.createPlan(context, selection)` 声明局部节点、边、输入、显式出口与 order；`createNode` 创建局部执行节点。局部节点绑定到当前插件，只有 host:true 可引用标准 mix/compose，不能改写其他插件。配置/结构更换重新规划，参数沿 owner 实例更新。`context.media` 提供标准 PCM 规格与当前媒体请求。

order.stage（数值）、before/after（插件 ID）是硬约束；未声明按启用顺序稳定排序。简单列表移动调整无约束时的偏好。冲突拒绝候选图并保留原图。没有规划接口的旧单节点包有兼容适配；多输出必须主动声明预期出口。图编译器和执行器无分离业务。

输入帧只读，分支可能共享。插件自建 Worker 时须复制输入后转移，不得擅自 detach 上游共享帧；输出缓冲归执行器。处理错误明确失败；处理不及时使用统一缓冲，不自动旁路。

`@miaobb/plugin-sdk/panel` 提供 request、panelContext 和事件订阅。panelContext 返回 mode=settings 或 playback。模型/缓存/任务与当前播放效果分开呈现；宿主提供主题和自动高度。插件使用主题变量 `--ink --muted --line --surface --soft --focus`，避免另建视觉风格或输出原始 JSON。

context.storage、decodeAudio、call 和 publish 是标准能力。安装即信任，可请求原始凭据；宿主不持有插件的模型、任务或业务缓存。

插件基础控件使用 [MiaoMusic UI](../ui/README.md)。`m-switch`、`m-slider`、`m-select`、`m-segmented`、`m-accordion` 与主应用共享底层实现；宿主注入主题和动画变量，插件打包工具同时携带相同的控件运行时与样式。播放器仅提供专用外壳，插件无需实现另一套播放器控件。
