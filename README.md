<p align="center">
  <img src="assets/brand/miaobbmusic-app-icon.svg" width="96" alt="bilimili · 朝霞" />
</p>

<h1 align="center">MiaoBili</h1>

<p align="center">
  基于 <a href="https://github.com/Zioywishing/lim">LIM</a> <code>template/ts-signals</code> 的 Linux 与 Android 原生客户端<br />
  <a href="https://github.com/Zioywishing/miaoBBMusic/releases">Releases 下载</a> ·
  <a href="https://github.com/Zioywishing/miaoBBMusic/releases/tag/beta-latest">Beta 测试版</a> ·
  <a href="https://github.com/Zioywishing/lim">LIM 框架仓库</a> ·
  <a href="docs/ui-guidelines.md">UI 规范</a>
</p>

仓库根目录就是应用目录。主应用在 QuickJS 上运行 TypeScript 和 Signals，原生侧使用 Taffy 与 Skia 布局绘制。应用内插件使用 [MBX 3](extensions/README.md)。

## 发布渠道与共存

| 渠道 | 分支 | 应用名与图标 | 包名 | 签名与数据 | 下载 |
| --- | --- | --- | --- | --- | --- |
| **正式版（当前）** | [`main`](https://github.com/Zioywishing/miaoBBMusic/tree/main) | <img src="assets/brand/miaobbmusic-app-icon.svg" width="20" valign="middle" alt="bilimili" /> `bilimili` | `com.miaobili.lim` | 正式签名，数据独立 | [Releases](https://github.com/Zioywishing/miaoBBMusic/releases) |
| **Beta 测试版** | [`beta`](https://github.com/Zioywishing/miaoBBMusic/tree/beta) | <img src="assets/brand/miaobbmusic-test-icon.svg" width="20" valign="middle" alt="bilimili beta" /> `bilimili beta` | `com.miaobili.lim.beta` | 独立 Beta 签名，与正式版共存隔离 | [beta-latest](https://github.com/Zioywishing/miaoBBMusic/releases/tag/beta-latest) |

## Android 播放与系统手势

- **透明系统栏** 非全屏时，状态栏和导航栏保持透明，图标随背景切换深浅。内容滚入状态栏或固定顶栏下方时，在 6 dp 范围内渐隐。关注和消息页的顶部导航保持固定。
- **非全屏播放** 手机竖屏时，顶部安全区与视频黑边连成一体。播放时默认隐藏控制栏，点按可切换显隐。控制栏在 2.4 秒后自动淡出，直播时为 2.5 秒。
- **边缘手势** 从屏幕边缘下拉状态栏、上滑导航或侧滑返回时，播放器会避让系统手势，靠边的按钮仍可点按。手势被系统取消或窗口失焦时，音量和亮度恢复到手势开始前的值。
- **锁屏与自动旋转** 横屏全屏时，左侧显示 44 × 44 dp 的锁屏按钮。手机播放横屏视频时可随设备方向自动切换全屏，也可手动切换或在设置中关闭自动旋转。竖屏视频不会自动转为横屏。

## 从源码运行

在 Linux 上准备 Git、just、Bun、Rust 1.95.0、Python 3、JDK 17 和 C/C++ 工具链。桌面播放需要 libmpv。在仓库根目录执行 `just` 查看命令，依赖按锁文件安装。

| 命令 | 用途 |
| --- | --- |
| `just dev` | 打开桌面客户端，使用真实数据源 |
| `just headless` | 使用隔离测试数据生成 `artifacts/home.png` |
| `just check` | 检查应用脚本、Rust 工作区、测试工具与插件加载器 |
| `just check-lim` | 单独检查 LIM 框架的测试、Clippy 和 API 文档 |
| `just check-mbx` | 验证插件包、原生服务、音频图和视频处理 |
| `just apk` | 构建 Android ARM64 调试包 |
| `just apk fixtures` | 构建带合成媒体、独立数据库和独立包名的测试版 |
| `just apk beta` | 构建 R8 裁剪压缩的未签名 Beta 包（`com.miaobili.lim.beta`） |
| `just sign-beta` | 使用本机 Beta 独立密钥签名并归档（覆写同版本可加 `--force`） |
| `just verify-beta 文件.apk` | 检查 Beta 包签名、版本、包名与 16 KiB 对齐 |
| `just apk release` | 构建未签名正式包 |
| `just sign` | 使用本机正式密钥签名并归档，禁止覆盖已有版本 |
| `just verify 文件.apk` | 检查正式包签名、版本、包名与对齐 |
| `just sdk` | 导出 MBX 作者 SDK 到 `artifacts/` |

离屏回归默认使用封面占位图。要检查图片加载和转场，把测试图放到 `artifacts/fixtures/fixture-cover.jpg`，再运行 `just headless artifacts/home.png --data-dir artifacts/fixtures`。也可以在同一数据目录下创建 `fixture-covers/`，按文件名顺序轮用前 16 张 JPEG 或 PNG。

请先阅读 [Android 工具链和签名](shells/android/README.md)、[UI 规范](docs/ui-guidelines.md)及[平板回归](tests/tablet/README.md)。正式包与普通调试包使用相同包名，签名不同的设备请选用 `fixtures` 或 [`beta`](https://github.com/Zioywishing/miaoBBMusic/tree/beta) 渠道。

## CI/CD 自动构建与发布

- [build.yml](.github/workflows/build.yml)：监听 `main` / `beta` 的 push 与 PR，执行 `just check`、`just headless` 与 ARM64 R8 打包（`main` 附带导出 MBX SDK，`beta` 推送自动签发滚动预发布 `beta-latest`）。
- [release.yml](.github/workflows/release.yml)：推送 `vX.Y.Z` 自动签发正式版 GitHub Release，推送 `vX.Y.Z-beta[.N]` 自动签发 Beta Prerelease，也支持 Actions 页面手动触发。

## 代码分工

各路由的组件、写入者、原生控件与回归入口见[页面和状态边界](docs/state-ownership-0.4.0.md)。

| 位置 | 职责 |
| --- | --- |
| [app/App.ts](app/App.ts)、[app/layouts/Shell.ts](app/layouts/Shell.ts) | 在 QuickJS 上挂载 Signals 根节点。根据主题、视口和路由计算页面及导航层，控制新旧页面叠放、封面形变和全屏伸缩。 |
| [app/pages](app/pages)、[app/features](app/features)、[app/stores](app/stores) | 页面结构、跨页能力、会话与偏好、队列及业务动作。 |
| [src/script.rs](src/script.rs)、[src/scene.rs](src/scene.rs)、[src/ui.rs](src/ui.rs) | 把 TS 层与 LIM 视口连接，在页面节点下挂载 Rust 控件。维护可复用的图片槽、滚动区域、命中测试、文本和绘制。 |
| [src/app](src/app)、[src/catalog](src/catalog)、[src/library](src/library) | 执行原生请求、回包校验、命中、编辑、资源和持久化。保留排版、长列表窗口和高频播放控件。 |
| [shells/android](shells/android)、[src/android.rs](src/android.rs) | Activity、标准不透明 `GLSurfaceView`、JNI、原生文本编辑、系统文件选择器、屏幕旋转、硬件视频纹理导入和 Media3。 |
| [lim](lim) | 随库固定的 [LIM 框架](https://github.com/Zioywishing/lim)源码（Rust 核心、绑定与插件）。说明见 [lim/README.md](lim/README.md)。 |
| [src/core](src/core)、[src/host](src/host)、[src/contracts](src/contracts) | 数据源、离线存储、宿主请求与 Rust 协议类型 |
| [extensions](extensions) | MBX 运行时、SDK、打包器、示例和验证工具 |
| [tests](tests) | 离屏截图、帧分析和设备测试 |

### 插件与输入

- `lim-input` 归一化触摸、键盘和输入法事件。`lim-input-router` 根据命中路径分派事件，`lim-gestures` 仲裁点击、长按、水平和垂直拖动。`lim-scroll` 管理惯性和嵌套滚轮余量。
- [LimEditText](lim/plugins/platform/lim-input/android/README.md) 直接覆盖文本内容区。系统绘制文字、光标和选区手柄。LIM 保留边框、图标、按钮和页面逻辑。每个编辑会话有独立 ID。旋转和软键盘改变视口时保留同一 Editable，旧会话的迟到消息会被丢弃。
- [ime.rs](src/app/ime.rs) 把有方向的 UTF-16 选区和组词范围交给 `lim-text-input`。单行过滤等修正按 `sync_to_ime` 回写。仅移动光标不重建整页，组词完成后再请求搜索建议。
- `lim-host` 通过标准 `HostApp` / `HostDriver` 与 `AndroidAppDriver` 驱动单 `UiEngine`，并合并后台任务的唤醒信号。`lim-clipboard` 接 Android 系统剪贴板，输入框粘贴仍由系统菜单处理。`lim-text` 和 `lim-image` 负责正文和图片。
- Media3 负责分离音视频合流、直播、后台播放和播放时钟。当前 LIM Android 编解码适配器仍需宿主运行解码指令，倍速和 PCM 读取未完整实现。客户端保留 Media3，避免影响这些功能。

### 图片缓存

应用共享一份 [lim-image 解码缓存](lim/README.md#缓存和分析)，以 256 MiB 为起始预算，按需增长到 384 和 512 MiB。启动时不预分配这部分内存。Android 在前后台切换和系统内存告警时调整预算。可见封面先于屏外预取，滚动重建时允许同一来源复用上轮的原图。登录二维码独立处理。缓存只统计解码后的图片，不含播放缓冲和 GPU 纹理。

## 应用插件

MiaoBili 的应用插件用于扩展播放器和其他产品功能。上面的 LIM 框架插件负责输入、绘制、滚动等通用能力。应用插件的安装、授权、版本和播放策略由 MiaoBili 管理，框架核心不识别具体音效和业务插件。

### 应用内插件 MBX 3

LIM 0.4.0 使用 [MBX 3](extensions/mbx/README.md)。默认安装包不含算法插件、推理引擎或模型。Android 在「设置 → 音效与插件」导入 `.mbx`，确认来源后启用。旧插件需用当前 SDK 重新构建并启用。详见[使用说明](extensions/README.md)和[新版接口和数据边界](docs/mbx-0.4.0.md)。

移调、均衡器、动态、混响和增益分别作为[独立插件](extensions/examples/effects/README.md)分发。Android 从插件加载 DSP，桌面由插件生成 libmpv 滤镜。控制器、LIM 面板、服务发现和原生服务客户端可跨平台复用。Android 播放器支持短块、长窗、分轨、调色及基于真实解码帧的处理。独立的[插帧插件](extensions/examples/interpolation/README.md)自行选择运动估计、工作分辨率和请求帧率。桌面主程序支持 `--import-mbx 文件` 预览包，桌面视频帧适配仍待接入。

## 支持范围

- 当前实现了原生页面、播放控制、字幕和弹幕、队列、文件导入导出与插件管理。部分表单、选择器和菜单的交互仍与 Vue 有差异。登录、云端写入、后台恢复及不同厂商输入法仍需更多实机覆盖。
- 分轨场景支持同一效果重复使用和独立参数。长窗目前支持 44.1 / 48 kHz 点播单声道或双声道。Fast 模型需要可用的 ARM64 OpenCL FP32 后端，预热或缺窗时保留原音。直播不走分离。
- Android 默认使用独立 GL 线程的标准不透明 `GLSurfaceView` 与硬件纹理导入合成视频及液态玻璃图层。长列表按可见范围挂载，首次遇到的可变高度文本仍需测量。
