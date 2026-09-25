# miaoBBMusic v0 发布验收报告

> 状态：Release Candidate 代码、桌面端与静态发行门禁已通过；移动真机媒体时钟待验收，等待独立复审  
> 验收日期：2026-09-06  
> 发布范围：Electron Linux x64、Flutter Android arm64

## 1. 结论

v0 的生产链路已经接通。Vue SPA 不包含运行时 mock 回退，Electron 与 Flutter 均通过统一 Hybrid DTO 调用 Rust Native Host；Bilibili、SQLite、媒体代理、模型下载、ONNX 人声分离、任务进度、存储统计均由 Native 真实实现。

独立 Release 审计将在本报告所列最终产物和证据上重新执行；未取得新的 `RELEASE_READY` 前不将旧审计结论沿用到本次产物。

本报告不把测试 fixture 当作发布能力。确定性 fixture 只存在于测试目录或 Rust `test-fixtures` 编译 feature；生产构建关闭该 feature，Electron packaged 模式固定为 Bilibili Source，Android release 构建使用生产 FFI Native 库。发行物扫描未发现 fixture/mock 标记。

## 2. 已实现范围

- Bilibili 二维码登录、轮询、退出和 Native SQLite 会话恢复。
- 初始搜索空状态、真实搜索结果与封面、错误重试、短列表自动补页和滚动无限加载。
- 视频详情、分 P、真实视频流与音频流解析；播放代理与音频下载复用 Native 登录 Cookie 会话，远端 URL、Cookie 和必要请求头均不进入 SPA。
- 本地任意层级收藏夹的新建、重命名、递归删除，视频收藏/取消收藏及重启持久化。
- 原声视频播放、播放/暂停、进度拖动、音量、倍速、清晰度、原声/伴奏切换。
- 三个固定版本 Hugging Face MDX 模型的真实目录、许可、大小、SHA-256、下载、校验、启用和删除。
- Native 音频下载、流式解码/重采样、磁盘 PCM、GPU 优先的有序分片推理、渐进式人声/伴奏 WAV；每片完成立即提交，首片伴奏可用后处理与播放重叠。
- 真实任务取消、真实模型/媒体/分离存储统计以及缓存清理。
- 同一套 Vue SPA 在 Electron 和 Flutter WebView 中运行；UI 不显示 Native/Bridge 连接状态。

## 3. 自动化门禁结果

| 门禁 | 结果 |
| --- | --- |
| Web 单元测试 | 67/67 通过；包含取消前先断开 growing-WAV 消费者、取消后立即重启分离任务，以及伴奏 underrun 时视频同步暂停并恢复的回归测试 |
| Web 覆盖率 | 可执行业务层 Hook、Store、Service、Transport 的 statements、branches、functions、lines 均为 100%；SFC/App/路由由组件和 CDP 用例覆盖，不计入分母 |
| Web 架构规则 | 60 个源码文件通过；页面组件无业务 I/O；源码导入无相对路径 |
| 移动 UI 单位规则 | 17 个 Vue SFC 通过；`750px = 100rem`，移动规则含字体统一使用 rem |
| Web production build | Vue TypeScript 与 Vite 8.2.2 构建通过 |
| Rust 默认门禁 | `cargo fmt`、Clippy `-D warnings`、workspace 全测试通过；39 个非忽略测试通过，新增生成信封字段、媒体 Cookie 和真实 PCM 定长回归 |
| Bilibili 在线门禁 | 真实搜索、详情、progressive 视频流、DASH 音频下载通过 |
| 模型在线门禁 | 真实 Hugging Face 下载、许可下载、大小/SHA 校验、激活、删除通过 |
| ONNX 推理门禁 | 三个内置模型分别在 AMD RX 580 上以 WebGPU/Vulkan 完成 2 秒 44.1 kHz 立体声音频的 release 推理；另用 7 秒输入跨越至少两个窗口，实时 PCM 拼接逐字节等于最终双 stem WAV |
| Flutter | 7/7 测试通过，Analyze 0 issue，Rust FFI 集成通过 |
| Android CDP 确定性回归 | 最新 x86 fixture APK 在真 Flutter WebView + Rust FFI 上通过握手、登录、二维码、搜索空状态与自动分页；本机 Android Emulator 无 KVM，AudioTrack `currentTime` 不推进；`-no-audio` 复试又出现 guest `system_server` 服务失效，因此未把移动端真实音频走时写成通过 |
| Android 生产源 CDP | CDP-enabled release candidate 使用生产 Bilibili Source 通过内置 SPA、Rust FFI、真实搜索/详情/播放与 Native Gateway |
| Android 最终 release | CDP 与测试 feature 关闭；仅 arm64-v8a；包内 ABI/ELF 依赖、zipalign、v2 签名和测试标记扫描通过；当前主机无 arm64 设备，最终包真机冷启动待人工验收 |
| Electron CDP 确定性回归 | 全页面、多级收藏持久化、独立视频/伴奏双轨、运行中播放、取消、最终 WAV Range/Seek、双轨 2x、模型与存储通过 |
| Electron packaged 在线回归 | AppImage 本体通过空状态、二维码、真实搜索/分页/封面/详情/Range 视频、收藏、模型、存储；并在包内完成 Hugging Face 模型下载、SHA/许可校验、WebGPU 会话创建、重启恢复和真实 Bilibili 音频整首 GPU 分离 |
| Electron packaged 边界回归 | 生产 Native 数据目录内的截断模型被判定为 failed、不可激活，UI 显示损坏提示与重新下载入口 |
| 依赖审计 | Web、Desktop、Mobile 三套 npm audit 均为 0 vulnerability |
| 发行物扫描 | APK、ASAR、Web assets、Rust Native 二进制无 `MockNativeTransport`、`NativeMockHost`、`BV1MOCK`、`BV1FIXTURE`、`fixture-user`、`fixture-model`、`test-fixtures` |

说明：默认 Rust 测试中的三个 ignored 在线门禁已在本次验收中显式运行，包括 Bilibili 在线链路、模型下载链路和三个模型的真实推理，不是以“跳过”计为通过。

## 4. 发行物

| 平台 | 文件 | 大小 | SHA-256 |
| --- | --- | ---: | --- |
| Linux x64 | `apps/desktop/release/miaoBBMusic-0.1.0.AppImage` | 154,781,766 bytes | `339fd1dc9032a4a3cc85746d7d9779101d2219b499bcc1ea5adf6c417ec4c2c1` |
| Android arm64 | `apps/mobile/release/miaoBBMusic-0.1.0-android-arm64.apk` | 67,825,576 bytes | `68a368aaf9eb0b78c35b160a5dde82f8a657057a25b776b922c48748269526cb` |

Android APK 已通过 zipalign 和 APK Signature Scheme v2 校验。当前文件使用项目外临时验收密钥，仅用于人工安装验收；正式商店/渠道发布必须由发布负责人提供生产 keystore。`apps/mobile/tool/build-release.sh` 缺少任一生产签名变量时会直接失败，不会悄悄生成 debug 签名包。

两个产物都内嵌 `build-provenance.json`，源码指纹为 `workspace-sha256:937ae7280b5acf2ae54729668b129eea206e807cc80502298ddf9ec436919143`，Hybrid proto SHA-256 为 `9c940db942e8ed274b1fafb16b05f9a3aa3bd1491792cb36600c981431f222d1`。验证脚本会从稳定源码清单重新计算并比较指纹，不纳入 `local.properties`、生成 JNI、构建目录等主机/构建生成文件；同时检查 Native/GPU 动态库、ABI/ELF 依赖和完整 AOT/ASAR/Web 测试标记。

当前 AppImage 是未签名的人工验收候选包。项目尚未取得发布方 AppImage/GPG 私钥；若最终分发渠道要求 AppImage 签名，必须由发布负责人提供密钥后签名并重新确定 SHA-256，不能把本候选包描述为已签名正式发行物。

## 5. 关键实现事实

### 5.1 无运行时假数据

- 普通浏览器缺少 Native Bridge 时明确报启动错误，不回退到示例列表。
- 搜索首次进入没有预填关键词、视频或伪封面。
- 下载进度来自响应字节，分离进度来自 Native 各阶段与已完成窗口，存储数据来自实际文件扫描。
- 模型清单是固定来源元数据，不是已安装状态假数据；安装状态必须同时通过模型与许可文件的精确大小和流式 SHA-256 校验，损坏文件显示失败且绝不激活。
- 生产 CLI 与 Electron sidecar 都忽略外部 UVR 模型/执行器环境注入；一字节伪模型和 `/bin/false` 伪执行器既不能成为已安装模型，也不能替换内置分离链路。
- 测试 fixture 不会编译进 release Native 库，发行物有二次内容扫描。

### 5.2 实时伴奏语义

“实时”表示下载完成后按窗口分离，并在首片伴奏写入可增长 WAV 后立即开始播放；后续窗口继续推理和追加，视频画面不被替换。Native 在解码完成后按真实 44.1 kHz 双声道采样帧数确定 PCM 总字节数，再于首片前声明准确 RIFF/Data 长度，不依赖 Bilibili 标称时长。Growing WAV 同时支持普通流与阻塞式 HTTP Range：已经生成的区间立即返回，未来区间等待对应分片。播放追上推理进度时双轨同步 loading/暂停，下一片到达后从同一时间轴恢复。UI 显示真实下载、准备、分片推理、可播放、完成或取消状态。

Linux AppImage 随包携带 `libwebgpu_dawn.so`，Native sidecar 使用 `$ORIGIN` RUNPATH 加载它；arm64 APK 静态包含 ONNX Runtime NNAPI provider。Native 在模型激活时建立真实会话，GPU 无法完整承载模型才回落 tract CPU，并将实际 provider 与回落原因通过 Hybrid DTO 显示在“设备推理”。

桌面 CDP 不是仅检查状态文案：Native fixture 在首个五秒 PCM 分片提交后将下一片真实延迟七秒；门禁读取 Native task 与真实媒体元素时钟，要求 task 尚为 running/playable、audio 未暂停且已走时，并验证与 video 的时差小于 0.5 秒。播放器消费完首片后由浏览器自然触发 waiting，视频同步暂停、loading 可见，下一片到达后双轨继续。任务完成后必须从 growing WAV URL 切换到支持 HTTP Range 的最终文件 URL。Android 对应媒体时钟用例仍需在具有可用音频后端的设备执行。

### 5.3 Android TLS

Rust 网络客户端使用内置 Mozilla WebPKI 根证书集合，不依赖 Android 私有 ICU 动态库。该修复已在 API 30 x86_64 模拟器的生产 Bilibili HTTPS 链路中验证。

## 6. 人工验收建议

1. 新装后确认搜索页为空状态，且没有“Native 已连接”或示例业务数据。
2. 扫码登录，搜索真实关键词，连续滚动加载，进入详情并播放不同分 P/清晰度。
3. 创建至少两级收藏夹，收藏视频，重启应用确认持久化，再测试重命名、取消收藏和递归删除。
4. 下载并启用至少一个模型，观察真实下载/校验进度和磁盘变化；启动伴奏，确认视频画面保持、伴奏先准备后边处理边播放，并可取消或切回原声。
5. 断网、杀进程、删除模型和清缓存，确认状态与磁盘结果一致且没有虚假成功提示。

产品范围见 [prd.md](./prd.md)，架构与门禁细节见 [technical-design.md](./technical-design.md)，Bilibili 实现参考基线见 [bilibili-reference-baseline.md](./bilibili-reference-baseline.md)。
