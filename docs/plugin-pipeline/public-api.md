# 公开信息与接口覆盖

安装即信任，应用实际持有的信息通过版本化接口开放。以下是当前字段归属与变更入口；新持久字段要同步原始快照及相应主题，不新增逐项授权。

| 信息 | 读取入口 | 变化主题／条件 |
| --- | --- | --- |
| 平台、数据根目录、SDK 版本 | `system.getEnvironment` | 启动后稳定 |
| 网络连接／是否不限流量、电源、空闲、屏幕及后台条件 | `system.getEnvironment.conditions` | `system.conditions`；字段未知时保留未知，不伪造为满足插件规则 |
| 当前用户和登录状态 | `app.getCoreSnapshot.auth` | `accounts` |
| 原始 Cookie／会话 Token | `accounts.getCredentials.session`、`app.getRawSnapshot.stored` | 登录、退出、凭据刷新后重读 |
| QR 登录键及已加载详情 | `app.getRawSnapshot.volatile` | 账号／相关查询变更；详情还可使用 `video.getDetail` |
| 收藏树、收藏视频信息 | `app.getCoreSnapshot`、原始持久快照 | `favorites` |
| 当前设置及未知旧持久字段 | `app.getCoreSnapshot.settings`、`app.getStoredState`、`app.getRawSnapshot.stored` | `settings`；旧字段不重新加入当前业务 DTO |
| 应用播放缓存使用量 | `storage.getUsage` | 显式读取；本体清缓存不修改插件目录 |
| 插件清单、版本、订阅、锁定、启停、待更新版本 | `plugins.list` | `plugins` |
| 播放意图、设备内容时间、epoch、图版本、错误和基础计数 | `nativePlayer.snapshot` | 控制／状态以原生会话为准，UI 不覆盖内容时钟 |
| 图、实例、参数、端口连接、当前源请求 | `nativePlayer.getGraph` | `player`；写入带预期 revision |
| 解析后的媒体源、质量、上游路径身份 | `media.prepareNative` | 独立源租约，显式 `releaseNative` |
| 源响应强 ETag／验证状态 | `media.getSourceIdentity` | 从实际媒体请求响应复用，不额外要求完整下载或预哈希 |
| 插件私有文件、下载、运行任务 | `plugin.storage`、`plugin.download`、`plugin.tasks` | 身份绑定调用插件；持久业务结构由插件解释 |
| 自选 HTTP 与媒体源 | `plugin.network.request`、`media.registerRemote/registerFile` | 自选 headers 可携带插件取得的原始凭据 |

`plugin.events.wait` 是合并后的失效通知，不是历史日志。原生会话／任务还有平台通知和权威快照；不能把事件是否被某个面板收到作为播放恢复条件。原始媒体经同组句柄／平台资源传递，不放进这些 JSON 控制接口。

首期实际实现以 Linux x64、Android arm64、一个兼容原生媒体组及独立控制进程为基线。通用 JS 控制面板已接入源码；WASM 媒体执行器、后续平台和冲突后端的额外媒体组不宣称已经运行。清单不兼容时明确报错，不静默替换效果或进程模型。相关后端需要额外组时仍按完整技术方案处理，不能将当前限制当成已通过相应验收。
