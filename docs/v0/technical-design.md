# miaoBBMusic v0 技术设计

> 状态：Release Candidate 实现基线  
> 日期：2026-09-06  
> 本文只描述当前 v0 已实现的架构，不把未来计划写成现有能力。

## 1. 目标与边界

miaoBBMusic 使用一套 Vue SPA 提供桌面和移动 UI，由 Electron 或 Flutter 承载。SPA 的全部业务 I/O 都通过 Hybrid 进入 Native；Bilibili 只作为登录、搜索、详情和音视频流来源，本地收藏、模型、缓存和人声分离全部由 Native 管理。

当前验证发布平台：

- Electron 44 / Linux x64 AppImage；
- Flutter / Android 26+，正式 APK 仅包含 arm64-v8a；x86_64 只用于模拟器 fixture 测试包，不进入 release；
- iOS、Windows、macOS 和纯浏览器独立运行不在本次发行范围。

生产链路没有 mock fallback。Native 不可用时 SPA 显示启动失败；不会切换到示例数据。

## 2. 总体架构

```text
Vue Page index.vue
  ├─ Page Hook：用例编排、异步状态、导航
  └─ Page View/Components：props + emits + SFC 样式
          │
          ├─ Pinia Stores：跨页面内存投影
          └─ NativeServices：DTO 到 View Model 映射
                    │
             NativeTransport
          ┌─────────┴──────────┐
          │                    │
 Electron preload IPC   Flutter JS Channel
          │                    │
 Rust sidecar stdin/out   Dart FFI C ABI
          └─────────┬──────────┘
                    │
              Rust Native Host
        ┌───────────┼────────────┐
     Bilibili    SQLite/FS    Media/MDX
```

依赖方向：UI → Hook/Store → Service → Hybrid Contract → Host → Application/Domain Ports → Infrastructure。Native Domain 和 Application 不依赖 Electron、Flutter 或 Vue。

## 3. 仓库结构

```text
apps/
  web/src/
    pages/<pageName>/index.vue
    pages/<pageName>/components/*
    pages/<pageName>/hooks/*
    stores/*
    services/*
    hybrid/*
  desktop/src/
    main.mjs
    preload.cjs
    native-sidecar.mjs
  mobile/lib/
    app/*
    host/*
    native/*
packages/contracts/
  proto/miaobb/v1/hybrid.proto
  src/generated/hybrid.ts
  dart/lib/miaobb_contracts.dart
  rust/*
native/
  core/src/
    domain/*
    application/*
    interface/*
    infrastructure/*
  host/src/
    host.rs
    source.rs
    ffi.rs
    main.rs
```

测试替身只位于测试目录和 `native/host/src/fixture.rs`。后者必须显式启用 Cargo `test-fixtures` feature；Android/Electron release 均不启用。

## 4. Web 分层规则

### 4.1 页面

每页使用 `pages/<pageName>/index.vue` 作为入口，页面私有组件位于同目录 `components/`，页面逻辑位于 `hooks/`。

- `index.vue` 只取得 Router、Services，创建 hook，并绑定 View props/emits。
- View 和子组件不得导入 Store、Service 或 Hybrid，不直接做业务请求。
- Hook 负责请求、错误转换、任务轮询、播放器同步和导航。
- 跨页面状态只能进入 Pinia Stores；Store 是 Native 状态的内存投影，不是持久化源。
- NativeServices 是前端唯一业务 I/O facade，负责 Hybrid DTO 与页面模型映射。
- `apps/web/src` 的源码导入统一使用 `@/`、`@contracts` 或测试别名，禁止相对路径。
- 页面样式内聚在 Vue SFC；不建立分散的页面业务样式目录。

这些规则由 `apps/web/scripts/check-architecture.mjs` 自动检查。

### 4.2 移动单位

移动断点为 `max-width: 750px`：

```css
html { font-size: 1vw; }
```

即设计稿 `750px = 100rem`。移动媒体查询内所有可量化 UI 尺寸，包括字体、宽高、间距、圆角、边框和图标，都必须用 rem；禁止 px。桌面规则使用普通 px。`check-ui-rules.mjs` 是不可跳过的构建门禁。

### 4.3 搜索分页

首次进入搜索页只显示空状态插画和输入提示，不发默认搜索。搜索结果写入 catalog Store；`nextCursor` 非空时挂载加载哨兵。Hook 同时使用 `IntersectionObserver` 和“哨兵已处于可视区”的几何检查：长列表滚动触底加载，短列表自动补页直到填满或 Native 返回无下一页。

Native Source 返回明确的 `has_more`，Host 再生成下一页 cursor。分页不在 Host 中假定所有来源都有相同页大小。

## 5. Hybrid Contract

`packages/contracts/proto/miaobb/v1/hybrid.proto` 是 DTO 单一事实来源。TypeScript 和 Dart 生成文件提交在独立 contracts package；Rust 通过 contracts crate 的 build script 生成，不在 Web 内复制定义。

请求信封包含：

- `protocolVersion`：当前为 1；
- `requestId`：调用相关 ID；
- `method`：白名单方法；
- `payloadJson`：该方法对应的小型 JSON DTO。

响应只返回 `resultJson` 或统一错误；Service 层把 Host 事件与已确认的本地变更统一编为单调 sequence。媒体字节、模型文件和 Cookie 不进入信封。

v0 方法域：

- `system.handshake`、`app.getBootstrapSnapshot`；
- `auth.startQrLogin`、`auth.pollQrLogin`、`auth.logout`；
- `search.videos`、`video.getDetail`；
- `player.createSession`、`player.updatePlaybackState`、`player.changeQuality`、`player.setAudioMode`；
- `favorite.createFolder`、`favorite.renameNode`、`favorite.deleteNode`、`favorite.addVideo`、`favorite.removeVideo`；
- `model.install`、`model.remove`（对已安装模型再次执行 `install` 即切换为当前模型）；
- `separation.start`、`separation.cancel`；
- `settings.update`、`cache.clear`。

未知方法、非法 payload、协议不匹配和上游错误都返回类型化错误，不返回伪成功。

## 6. 平台 Host

### 6.1 Electron

- Renderer 启用 `contextIsolation` 和 sandbox，禁用 Node integration。
- preload 只暴露单一白名单请求函数，Renderer 不获得 Node、文件系统或任意 IPC。
- main process 启动并监管 Rust sidecar，通过逐行 JSON 请求/响应通信。
- packaged 模式固定 `sourceMode=bilibili`，忽略外部 fixture source 配置。
- packaged 模式固定加载打包 SPA 和打包 sidecar；拒绝不可信 Renderer 发起的 IPC、外部导航和新窗口，不接受环境变量替换生产 Web URL 或 Native 可执行文件。
- Web assets 和 release Native Host 作为 `extraResources` 打入 AppImage。
- CDP 仅当显式设置测试环境变量时打开；默认发行启动不打开调试端口。

### 6.2 Flutter Android

- Flutter 启动受限的 loopback 静态服务器，向 WebView 提供 APK 内置 SPA。
- WebView 只暴露 `MiaoNative` JavaScript Channel，Dart 校验信封后经 FFI 调 Rust Host。
- Rust FFI 导出 Host create/request/free/destroy C ABI；Dart 不重写业务逻辑。
- Web 侧使用同一 requestId 重发未收到回包的请求；Dart FFI bridge 在 30 秒窗口内合并并缓存相同 requestId，保证重试不会重复执行收藏等写操作。
- WebView 的媒体和图片访问 Native loopback Gateway；Android 全局禁用 cleartext，仅在 Network Security Config 中放行 `127.0.0.1`/`localhost`，源站请求仍为 Native HTTPS。
- CDP 必须通过 `MIAOBB_ENABLE_CDP=true` 的测试构建显式开启；最终 release 为关闭状态。
- Native 初始化失败会显示可重试错误页，不会无限转圈或切换到假数据。

## 7. Rust Native 分层

### 7.1 Core

- `domain/catalog.rs`：来源无关的视频、分 P、搜索页模型。
- `domain/favorites.rs`：多级收藏树及不变量。
- `application/favorites.rs`：收藏用例和事务边界。
- `application/ports.rs`：Separator、Store 等抽象端口。
- `interface/dto.rs`：Domain 到 Hybrid DTO 的唯一映射边界。
- `infrastructure/bilibili.rs`：二维码、WBI、搜索、详情和播放流。
- `infrastructure/cache.rs`：受控本地缓存。
- `infrastructure/media_gateway.rs`：loopback 资源注册、CORS 和 Range。
- `infrastructure/uvr.rs`：音频处理与 MDX ONNX 推理。
- `infrastructure/http.rs`：统一 HTTPS client builder。

### 7.2 Host

Host 组合 Source、SQLite/文件存储、Media Gateway 和 Separator，维护启动快照、播放器会话和异步任务。Sidecar 与 FFI 调用同一个 dispatcher，且请求/响应信封直接使用 `packages/contracts` 生成的 Rust DTO，因此两端业务语义和 JSON 字段一致。

Native 启动时校验 source mode。非测试构建只允许 Bilibili；即使传入 `fixture` 也返回配置错误，不创建测试数据。

## 8. Bilibili Adapter

当前能力：

- 官方二维码生成与状态轮询；
- 导航接口恢复当前登录用户和 WBI key；
- WBI 视频搜索、HTML 标题清理、时长和播放量映射；
- 视频详情与分 P；
- progressive 视频或 DASH 音视频解析；
- 封面、二维码和媒体统一注册到 Native Gateway；
- 播放和下载请求由 Native 附加 Referer/User-Agent；Cookie 仅发送到 `bilibili.com` 原域及子域，动态/第三方 CDN 明确剥离 Cookie。SPA 看不到源站 URL。

搜索页由 Source 返回 items、total、page 和 `has_more`。Bilibili 当前按 20 条页尺寸判断是否继续；该判断封装在 Bilibili Adapter，不泄漏到 Host 或 Web。

实现参考近期维护项目与在线契约，固定基线见 [bilibili-reference-baseline.md](./bilibili-reference-baseline.md)。不绕过会员、地区、版权、登录、验证码、DRM 或风控。

## 9. HTTPS 与 Android 兼容

所有 Rust 网络访问通过 `infrastructure/http.rs` 创建 reqwest client，使用 rustls 和随应用编译的 Mozilla WebPKI 根证书集合。这样不依赖桌面证书目录，也不调用旧 Android 上不可用的私有 ICU 动态库。

Bilibili、模型下载、媒体代理和源音频下载均使用该 builder。API 30 x86_64 模拟器上的生产 HTTPS 搜索、详情和媒体链路已通过；该 ABI 只用于兼容性测试，正式 arm64 APK 使用 NNAPI 优先推理链路。

## 10. 本地存储

Native 数据根目录按平台分配，SPA 不知道真实路径。当前内容包括：

```text
data-root/
  user-data.sqlite3
  cache/
  models/
  separation/
```

SQLite 保存登录会话、收藏树、收藏视频元数据和设置。收藏节点和视频关系在事务内更新；启动快照从 SQLite 和真实文件系统重建。当前播放器会话只由 Native Host 在本次进程内维护，v0 不承诺重启续播。

Cookie 只在 Native 私有 SQLite 中保存，Renderer/WebView 无法读取；退出登录删除会话。v0 没有宣称 Keychain/Keystore 加密，这属于后续安全加固。

存储统计扫描实际模型、媒体和分离文件字节。清缓存只删除 Native 管理的媒体/分离缓存，不删除会话、收藏、设置或模型。

## 11. Media Gateway

Gateway 只服务已注册资源 ID，不接受任意路径或任意 URL。能力包括：

- 内存资源：二维码、测试小资源；
- 远端资源代理：封面和 Bilibili 媒体；
- 本地受控文件：缓存和分离产物；
- `HEAD`、CORS preflight、HTTP Range 和 206；
- 最终 WAV：按解码后的真实采样数、声道数和样本位宽生成准确 RIFF/Data 长度；仅在全部分片完成并终结文件后注册给播放器，支持 Range 与拖动。

播放器获得的始终是短期 loopback URL。视频画面和伴奏音轨使用两个媒体元素，由 player hook 维持 currentTime、播放/暂停、seek、音量和倍速同步。

## 12. 模型管理

内置清单固定到 Hugging Face `notabilia/uvr5-models` revision `94440723d4f98c98e1b767f7a20786a99e651ca3`：

- `UVR_MDXNET_KARA.onnx`；
- `UVR_MDXNET_KARA_2.onnx`；
- `UVR-MDX-NET-Inst_HQ_3.onnx`。

每项包含不可变下载 URL、预期字节数、SHA-256、对应 MIT `.LICENSE` URL/大小/SHA。下载写入临时文件并上报真实字节；模型和许可全部校验后原子安装。启动、展示、切换和分离前均以文件指纹缓存配合尺寸/SHA 校验确认完整性；截断、同尺寸损坏或许可损坏统一标记失败并禁止启用。删除同时移除模型与许可；切换只允许已校验模型。

## 13. 人声分离、分片推理与完成后播放

生产流水线：

1. Native 解析并下载当前分 P 的真实音频，进度来自网络读取字节。
2. Symphonia 解码输入，统一为 44.1 kHz 双声道，暂存磁盘 PCM，避免整首歌常驻内存。
3. 按模型 profile 划分重叠窗口，RustFFT 做 STFT。
4. Native 优先用平台 GPU 执行提供器加载并缓存 MDX ONNX（Linux WebGPU/Vulkan、Windows DirectML、Apple CoreML、Android NNAPI）；仅在 GPU 会话无法完整承载模型时回落 tract CPU，并把实际执行设备和回落原因回传 UI。
5. 解码完成后以真实采样帧数计算最终 PCM 字节数；长度不使用 Bilibili 元数据估算。
6. 音频按固定窗口顺序推理，iSTFT 与 overlap-add 生成 instrumental/vocal；每一片完成后立即按序写入临时 stem，不等待后续分片，也不把未完成文件暴露给播放器。
7. 全部分片推理期间任务保持 `playable=false`，播放器视频保持 loading/暂停且不存在伴奏媒体元素；不会依据推理吞吐动态提前流播。
8. 全部窗口完成、双 stem WAV 终结并确认文件存在后，Native 注册最终 WAV，任务原子进入 completed/playable；播放器从视频开头切入独立伴奏音轨。
9. 最终文件支持 Range/seek；取消或失败时停止 worker，并删除未完成临时数据。

任务状态和 `progressPermille` 由下载、准备、推理窗口、可播放、完成/失败/取消等真实阶段产生。不存在计时器伪进度或预制 stem。

“分片推理”只描述 Native 的计算与落盘方式，不代表处理与播放重叠。无论 GPU 或 CPU，完成前都显示真实 loading，完成后才播放。

## 14. 安全与隐私

- SPA 禁止直接 `fetch`/XHR/WebSocket 业务源站、IndexedDB、localStorage、Cookie 和文件系统。
- Hybrid 不提供任意网络、任意文件、任意 shell 方法。
- Source 签名 URL、Cookie、文件路径不写入 DTO 或常规日志。
- Gateway 绑定 loopback 并要求注册资源 ID。
- Electron Renderer sandbox + context isolation；Flutter WebView 只加载内置 loopback SPA。
- 模型按固定 HTTPS revision、字节数和 SHA 校验。
- 生产 release 禁用测试 fixture 和默认 CDP。

## 15. 测试策略与门禁

开发使用红—绿—重构。测试替身允许存在于测试代码，但不得成为生产回退路径。

### 15.1 确定性门禁

- Contract：跨语言 JSON shape 和 FFI/sidecar envelope。
- Web：可执行的 Hook、Store、Service、Transport 业务层单测保持 statements、branches、functions、lines 四项 100%；SFC、App 与路由通过组件测试和桌面/移动 CDP 用例覆盖，不计入该覆盖率分母；TypeScript/Vite production build。
- Architecture：UI 无逻辑 I/O、源码无相对导入、contracts 不复制进 Web。
- UI：所有移动媒体查询尺寸为 rem。
- Rust：Domain、Application、Bilibili parser、SQLite、cache、Range/growing WAV、UVR 错误与 FFI；fmt、Clippy 零警告。
- Flutter：Host 配置、内置 Web server、JS Channel/FFI；Analyze。
- Desktop CDP：真实 Electron Renderer + sidecar test fixture 覆盖全部页面和双轨分离。
- Mobile CDP：真实 Flutter Android WebView + Rust FFI test fixture 覆盖全部页面和持久化。

### 15.2 在线与发行门禁

- 真实 Bilibili 搜索、详情、视频流和 DASH 音频。
- 三个模型的固定下载/许可/哈希，以及每个模型的真实 release ONNX 推理。
- Electron packaged 与 AppImage 启动后的真实源 CDP。
- Android CDP-enabled release candidate 的真实 Bilibili/Native Gateway smoke；最终 CDP-off APK 冷启动。
- npm audit、APK zipalign/signature/ABI、ASAR/Web/Native/APK 测试标记扫描和 SHA-256。
- AppImage 与 APK 内嵌构建溯源清单，记录源码树 SHA-256、Hybrid proto SHA-256、构建时间与工具链；验证脚本拒绝缺失或格式无效的清单。
- 溯源只哈希明确列出的稳定源码与锁文件，排除 Flutter `local.properties`、生成 JNI、构建输出和主机私有文件；发行验证必须重新计算并与包内值逐字比较，不能只检查格式。

详细结果与产物见 [acceptance-report.md](./acceptance-report.md)。只有独立审计返回 `RELEASE_READY` 后才进入人工验收。
