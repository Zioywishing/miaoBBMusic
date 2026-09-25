# miaoBBMusic v0 产品需求与发布架构

> 状态：Release Candidate  
> 基线日期：2026-09-06  
> 一期交付：Electron Linux x64、Flutter Android arm64。x86_64 仅用于模拟器测试；纯浏览器、iOS、Windows、macOS 不在本次已验证发布范围内。

## 1. 产品定义

miaoBBMusic 是一个以 Bilibili 音视频流为内容源、以本机收藏与本机人声分离为核心的跨端 KTV 播放器。Bilibili 只负责登录、搜索、详情和播放流；应用不复制动态、评论、弹幕、点赞、投币、关注、投稿、直播或站内消息。

一期必须满足：

- 扫码登录 Bilibili、退出及会话恢复；应用不采集账号密码。
- 搜索普通视频，初始页为空状态，结果无限滚动加载，不预置任何搜索词或结果。
- 查看视频详情与分 P，播放 Bilibili 提供的音视频流。
- 创建、重命名、删除任意层级的本地收藏夹；收藏或取消收藏视频。
- 下载并校验多个内置 UVR/MDX 模型，在 Native 侧分片做人声分离，并在首片伴奏完成后立即边推理边播放。
- 桌面端和移动端使用同一套 Vue SPA、Hybrid DTO 和 Native Core。
- 用户数据、登录会话、模型、媒体缓存和分离产物全部通过 Native 能力保存。
- 生产运行和发布产物中不得包含 mock、fixture、示例列表、伪进度、伪存储统计或假占位数据。UI 文案、空状态插画和输入提示不属于业务数据。

## 2. 页面与功能

| 页面 | 一期功能 |
| --- | --- |
| 搜索 `/search` | 空状态、关键词搜索、真实封面、UP 主/时长/播放量、网络错误与重试、触底自动加载下一页、进入详情 |
| 视频详情 `/video/:id` | 标题与描述、真实封面、分 P、收藏、进入播放 |
| 播放器 `/player` | 原声播放、播放/暂停、进度、拖动、音量、倍速、分辨率切换、原声/伴奏切换、分离真实进度、取消分离 |
| 收藏 `/favorites` | 多级树、新建子文件夹、重命名、删除、查看文件夹视频、取消收藏、进入详情 |
| 登录 `/login` | 真实二维码、登录轮询、到期/失败提示、退出 |
| 模型 `/models` | 三个固定版本模型、来源与许可、真实大小、下载/校验进度、启用、删除 |
| 设置 `/settings` | 当前账号状态、登录/退出、真实本机存储占用、清理媒体与伴奏缓存 |

Native 是否已连接属于架构细节，任何页面都不得展示连接状态、Bridge 名称或调试入口。

## 3. 明确不做

- Bilibili 社交与创作功能、写入 Bilibili 收藏夹。
- 绕过会员、地区、版权、登录、风控或 DRM 限制。
- 永久离线下载、伴奏导出或分享。
- 麦克风录音、返听、混音、打分和作品录制。
- 跨设备收藏同步、纯 H5/PWA 独立运行。
- 一期发布范围之外的平台安装包承诺。

## 4. Hybrid 架构

```text
Vue 页面组件（只渲染和 emits）
        ↓
页面 Hooks（业务编排） ←→ Pinia Stores（共享状态）
        ↓
Services / NativeClient（统一请求入口）
        ↓ 版本化 JSON DTO；不传媒体字节
Electron Host / Flutter Host
        ↓
Rust Native Host → 应用服务 → Source / Storage / Media / Model 适配器
        ├─ Bilibili HTTPS 与 WBI
        ├─ SQLite、设备私有目录、缓存
        ├─ 本地 HTTP Media Gateway
        └─ 解码、MDX ONNX 推理、渐进 WAV
```

硬性边界：

1. SPA 不得直接使用 `fetch`、XHR、WebSocket、IndexedDB、localStorage、Cookie、文件系统或远程媒体 URL。
2. 前端所有业务请求必须经 Hybrid 调用 Native；播放器和图片只接收 Native Media Gateway 的不透明本地 URL。
3. Bridge 只传小型控制 DTO。音视频、图片、二维码、模型和分离音频都走 Native 本地资源服务。
4. Electron preload 只暴露白名单请求；Flutter 只暴露单一 JS Channel；Native 不提供任意 URL、任意文件或 shell 能力。
5. 生产包固定使用 Bilibili Source。测试 fixture 只能由 Rust `test-fixtures` feature 编译进入测试宿主，不得进入 release 二进制。

## 5. 前端分层与 UI 规范

目录必须保持：

```text
apps/web/src/
  pages/<pageName>/index.vue
  pages/<pageName>/components/*     # 页面私有纯 UI
  pages/<pageName>/hooks/*          # 页面逻辑和副作用编排
  stores/*                          # 跨页面共享数据
  services/*                        # Native 用例接口
  hybrid/*                          # Transport / NativeClient
packages/contracts/src/generated/* # 生成的 TypeScript DTO
```

- UI 组件不得直接调用 service、store 或 Hybrid，只通过 props 接收数据、通过 emits 上报意图。
- 页面 `index.vue` 只组合 hook 与页面私有组件；共享数据只能进入 stores。
- 样式与 Vue 文件内聚，不设全局业务样式目录。
- `apps/web/src` 内禁止相对路径导入；统一使用 `@/`、`@contracts` 和测试专用别名。
- 生成 DTO 独立放在 `packages/contracts`，不得在 web 内维护手写副本。
- 移动布局以设计宽度 `750px = 100rem` 计算，根字号为 `1vw`（750px 视口下 1rem = 7.5px）；移动端所有尺寸，包括字体、间距、圆角、边框和图标，统一使用 `rem`，不可使用 `px`。
- 桌面布局使用普通 `px`。媒体查询以桌面/移动边界切换，不能把桌面 px 值泄漏进移动规则。
- 初始搜索页面只能展示空状态插画、输入框和操作提示，不得预填“周杰伦”或任何真实/虚构列表。

## 6. Native 分层

```text
Platform Host
  ├─ Electron sidecar supervisor / Flutter Dart FFI
  ├─ Contract Boundary（版本协商、DTO 校验、错误映射）
  └─ Rust Native Host
       ├─ Application：auth/search/video/favorite/player/model/separation/cache
       ├─ Domain：收藏树、播放器会话、任务状态、模型清单
       ├─ Ports：Source、UserDataStore、Cache、Separator、ResourceGateway
       └─ Adapters：Bilibili、SQLite、filesystem、HTTP gateway、MDX ONNX
```

- `packages/contracts/proto/miaobb/v1/hybrid.proto` 是 Hybrid 定义的单一事实来源，生成 TypeScript、Dart、Rust DTO。
- Web 启动时先与 Host 完成协议版本协商。请求包含唯一 ID；Service 层把 Host 事件与已确认的本地变更统一编为单调 sequence；错误统一映射为可重试性和用户动作。
- SQLite 写入收藏树与收藏视频元数据时使用同一事务；设置和登录会话也只能由 Native 保存。当前播放会话由 Native Host 在进程内维护，一期不承诺重启续播。
- 媒体代理校验资源 ID 和 Range，仅允许 HTTPS 上游；Native 只向 `bilibili.com` 原域及子域附带登录 Cookie，第三方/动态 CDN 只携带必要的非凭据请求头。SPA 不接触 Cookie 或签名 URL。

## 7. Bilibili 来源实现

一期实现以仍在维护的社区接口资料交叉验证，生产验收还必须运行在线 smoke test：

- 搜索：WBI 签名搜索，支持页码 cursor，过滤无效条目。
- 详情：真实视频元数据与分 P。
- 播放：优先 DASH 视频+音频；必要时使用 progressive；资源全部经 Native Gateway。
- 登录：官方扫码生成与轮询；会话只保存在 Native SQLite。
- 上游错误、风控、登录过期和不可播放必须如实返回，不得替换成本地样例。

实现基线见 [bilibili-reference-baseline.md](./bilibili-reference-baseline.md)。

## 8. UVR 模型与分片推理伴奏

内置清单固定到 Hugging Face `notabilia/uvr5-models` revision `94440723d4f98c98e1b767f7a20786a99e651ca3`：

| 模型 | 文件 | 适用 |
| --- | --- | --- |
| Karaoke Fast | `UVR_MDXNET_KARA.onnx` | 较低资源设备、优先速度 |
| Karaoke 2 | `UVR_MDXNET_KARA_2.onnx` | KTV 人声抑制均衡档 |
| Instrumental HQ 3 | `UVR-MDX-NET-Inst_HQ_3.onnx` | 桌面高质量档 |

- 每个 ONNX 和对应 `.LICENSE` 都固定 URL、字节数和 SHA-256；校验成功并原子改名后才算已安装。
- 模型页必须显示 Hugging Face、MIT 许可和真实下载状态；删除会同时删除模型与许可文件。
- 分离不是预生成假进度。Native 下载当前媒体音频，流式解码/重采样为磁盘临时 PCM，以固定窗口送入真实 MDX ONNX。
- Native 按固定窗口分片推理，模型在进程内缓存；每片完成立即按序写入临时 stem，但任务在全部分片完成、WAV 终结并校验前始终 `playable=false`。
- 用户切入伴奏后，推理未完成时视频保持 loading/暂停且不创建未完成音轨；完成后才注册最终本地 WAV、从开头同步播放。禁止依据 CPU/GPU 吞吐动态提前开放流播。
- 推理优先使用平台 GPU 执行提供器，无法完整使用 GPU 时才回落 CPU；“设备推理”必须展示 Native 实际选中的执行设备、提供器和回落原因，不使用抽象处理文案替代。
- 画面继续使用原视频时间轴，伴奏作为独立音轨，以同一 currentTime 控制播放、暂停、拖动、音量和倍速。
- 分片是推理实现方式，不等于边推理边播放。UI 必须显示真实下载、解码、分片推理与完成状态，不能伪装已就绪。
- 分离失败或取消后删除未完成的临时目录；不支持导出。

## 9. 本地数据与缓存

Native 应用目录包含 SQLite、模型、媒体缓存、分离任务目录和受控资源。存储页通过扫描真实文件大小展示：

- `mediaCacheBytes`：Bilibili 媒体及图片缓存。
- `separationBytes`：分离中间与结果文件。
- `modelBytes`：已校验模型与许可文件。
- `totalBytes`：上述分类之和。

清理缓存只删除媒体与分离缓存，不删除登录会话、收藏、设置和模型。模型删除只能由模型页显式触发。

## 10. 测试与发布门禁

开发采用红—绿—重构。发布前全部门禁必须同时通过：

1. Contract：生成物无漂移，TypeScript/Dart/Rust JSON 互通。
2. Web：可执行业务层（Hook、Store、Service、Transport）单元测试四项覆盖率 100%，SFC/App/路由由组件与 CDP 用例覆盖；Vue TypeScript、Vite production build、架构规则、移动 rem 规则、依赖审计。
3. Rust：格式、Clippy `-D warnings`、全 workspace 测试、真实 Bilibili 在线测试、真实模型下载/许可/哈希测试、真实 ONNX 音频分离测试。
4. Desktop：fixture Native 的全页面 CDP 回归；release 包的真实 Bilibili 登录/搜索/详情/封面/无限滚动/播放/收藏/持久化 smoke。
5. Mobile：Dart analyze/test、Rust FFI 集成、Android emulator WebView CDP 全页面回归；release APK 真实 Bilibili smoke；正式产物仅构建 arm64，x86_64 fixture 包只能用于模拟器门禁。
6. 产物扫描：release 二进制、ASAR、Web assets、APK 不得含测试入口、fixture 数据、mock transport 或调试 CDP 默认开关；依赖漏洞为零；AppImage/APK 必须内嵌可校验的源码与契约构建溯源。
7. 独立审计：由未参与实现的子 agent 按本文件逐项核验。只有审计返回 `RELEASE_READY` 才可邀请人工验收。

任何门禁失败都必须修复并重新跑受影响门禁；“测试代码里有 mock”不能成为生产运行回退路径。

## 11. 人工验收重点

- 新装启动无预填搜索词、无样例视频、无“Native 已连接”。
- 扫码登录、搜索一个真实关键词、连续触底加载、打开详情和播放。
- 新建至少两层收藏夹，收藏、重启、确认数据仍在，再取消收藏和删除文件夹。
- 下载一个模型，观察真实字节进度与磁盘占用；启用伴奏，确认先等待首片分离，再边推理边播放，并可切回原声。
- 杀进程、断网、取消分离、删除模型和清缓存后，状态与磁盘结果一致且无虚假成功提示。
