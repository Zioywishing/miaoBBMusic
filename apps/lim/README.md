# MiaoBili LIM

这个客户端从 LIM 的 `template/ts-signals` 分支起步，和原有 Vue 客户端共享 NativeHost。普通构建使用真实数据源。`fixtures` 和 `mbxlab` 测试包使用隔离数据库和合成视频。测试包与常规包可并存，均不继承原客户端登录状态。

## 正式版与测试版

正式版在 `apps/lim` 下依次执行 `./build-android.sh release`、`./sign-release.sh`。交付前用 `./sign-release.sh --verify 文件.apk` 检查正式证书。下面的平板命令仅适用于使用本机调试证书的设备。

## 在平板上运行

[Android 构建说明](android/README.md)列出了工具版本、签名、各变体包名和输出目录。在仓库根目录执行以下命令可安装使用优化后 Rust 动态库的调试签名包。

```sh
cd apps/lim
bun install --frozen-lockfile
LIM_OPTIMIZED=1 ./build-android.sh debug
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
adb shell am start -n com.miaobili.lim/com.miaobili.lim.MainActivity
```

## 代码分工

| 位置 | 职责 |
| --- | --- |
| [app/main.ts](app/main.ts)、[app/shell.ts](app/shell.ts) | 在 QuickJS 上挂载 Signals 根节点。根据主题、视口和路由计算页面及导航层，控制新旧页面叠放、封面形变和全屏伸缩。 |
| [src/script.rs](src/script.rs)、[src/scene.rs](src/scene.rs)、[src/ui.rs](src/ui.rs) | 把 TS 层与 LIM 视口连接，在页面节点下挂载 Rust 控件。维护可复用的图片槽、滚动区域、命中测试、文本和绘制。 |
| [src/app](src/app)、[src/catalog](src/catalog)、[src/library](src/library) | 路由、编辑和手势、播放与队列状态、异步结果校验、数据查询与写入。首页、搜索、详情、设置等具体页面主要由 Rust 绘制。 |
| [android](android)、[src/android.rs](src/android.rs) | Activity、JNI、原生文本编辑、系统文件选择器、屏幕旋转、EGL 和 Media3。 |
| [lim](lim)、[vendor/lim](../../vendor/lim) | 随库固定的 Signals 发行版与对应的 Rust 核心、绑定、插件源码。来源与本地改动见[版本说明](../../vendor/lim/README.md)。 |

### 插件与输入

- `lim-input` 归一化触摸、键盘和输入法事件。`lim-input-router` 根据命中路径分派事件，`lim-gestures` 仲裁点击、长按、水平和垂直拖动。`lim-scroll` 管理惯性和嵌套滚轮余量。
- [LimEditText](../../vendor/lim/plugins/platform/lim-input/android/README.md) 直接覆盖文本内容区。系统绘制文字、光标和选区手柄。LIM 保留边框、图标、按钮和页面逻辑。每个编辑会话有独立 ID。旋转和软键盘改变视口时保留同一 Editable，旧会话的迟到消息会被丢弃。
- [ime.rs](src/app/ime.rs) 把有方向的 UTF-16 选区和组词范围交给 `lim-text-input`。单行过滤等修正按 `sync_to_ime` 回写。仅移动光标不重建整页，组词完成后再请求搜索建议。
- `lim-host` 合并后台任务的唤醒信号。`lim-clipboard` 接 Android 系统剪贴板，输入框粘贴仍由系统菜单处理。`lim-text` 和 `lim-image` 负责正文和图片。
- Media3 负责分离音视频合流、直播、后台播放和播放时钟。当前 LIM Android 编解码适配器仍需宿主运行解码指令，倍速和 PCM 读取未完整实现。客户端保留 Media3，避免影响这些功能。

### 图片缓存

应用共享一份 [lim-image 解码缓存](../../vendor/lim/README.md#解码图片缓存)，以 256 MiB 为起始预算，按需增长到 384 和 512 MiB。启动时不预分配这部分内存。Android 在前后台切换和系统内存告警时调整预算。可见封面先于屏外预取，滚动重建时允许同一来源复用上轮的原图。登录二维码独立处理。缓存只统计解码后的图片，不含播放缓冲和 GPU 纹理。

## 应用插件

MiaoBili 的应用插件用于扩展播放器和其他产品功能。上面的 LIM 框架插件负责输入、绘制、滚动等通用能力。应用插件的安装、授权、版本和播放策略由 MiaoBili 管理，框架核心不识别具体音效和业务插件。

### 应用内插件 MBX 2

LIM 0.2.2 使用 [MBX 2](extensions/mbx/README.md)。默认安装包不含算法插件、推理引擎或模型。Android 在「设置 → 音效与插件」导入 `.mbx`，确认来源后启用。旧 MBX 1 需重打包。详见[使用说明](extensions/README.md)和[跨平台方案与验证范围](../../docs/architecture/lim-mbx-2.md)。

移调、均衡器、动态、混响和增益分别作为[独立插件](extensions/examples/effects/README.md)分发。Android 从插件加载 DSP，桌面由插件生成 libmpv 滤镜。控制器、LIM 面板、服务发现和原生服务客户端可跨平台复用。Android 播放器支持短块、长窗、分轨、调色及基于真实解码帧的处理。独立的[插帧插件](extensions/examples/interpolation/README.md)自行选择运动估计、工作分辨率和请求帧率。桌面主程序支持 `--import-mbx 文件` 预览包，桌面视频帧适配仍待接入。

## 验证

```sh
bun run typecheck
bun test app/shell.test.ts
cargo +1.95.0 test --locked --features fixtures
npm --prefix ../web run check:ui-rules
```

[平板操作回归](tools/tablet/README.md)通过实际点击、按键和滑动验证页面、下载和播放器。读回接口仅在测试包编译。[平板输入回归](tools/ime-probe/README.md)使用单独的测试 APK。转场测试见[性能工具](tools/README.md)。对比时分开记录手指抬起、首个应用提交、系统实际呈现和播放器首帧。应分别看首次打开和再次打开，网络和解码时间会影响后者的首帧指标。

## 迁移边界

- 当前实现了原生页面、播放控制、字幕和弹幕、队列、文件导入导出与插件管理。部分表单、选择器和菜单的交互仍与 Vue 有差异。登录、云端写入、后台恢复及不同厂商输入法仍需更多实机覆盖。
- 分轨场景支持同一效果重复使用和独立参数。长窗目前支持 44.1 / 48 kHz 点播单声道或双声道。Fast 模型需要可用的 ARM64 OpenCL FP32 后端，预热或缺窗时保留原音。直播不走分离。
- 默认使用透明 GPU 图层叠加视频。位图回退路径在高分辨率平板上仍有整帧回放成本。长列表按可见范围挂载，首次遇到的可变高度文本仍需测量。
