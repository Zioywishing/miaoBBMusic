# 历史记录 · 独立 Android 插件服务

本文仅记录早期独立 APK 实验，不适用于当前客户端。现行接口见 [MBX](mbx/README.md)。

一个插件是一个独立签名的 Android APK。作者在 APK 内提供 LIM Signals 面板、音频算法和后台任务。宿主按协议发现服务，新增插件无需改动或重装 MiaoBili。面板由 LIM 和 Skia 绘制，没有 WebView。宿主没有给面板提供 DOM、文件、网络、剪贴板、账号或通用 RPC 接口。

## 从一个能运行的插件开始

[棱镜声场](examples/prism)提供完整源码。它用 C++ 调节声场宽度和输出音量，后台任务可测量约 5 秒的 PCM 输出，返回 RMS 与峰值，单位为 dBFS。它只保留累计数值。单声道只有音量会改变。

在 Linux x86_64 上准备 Bun、JDK 17、Android SDK 35、Build Tools 35.0.0、NDK 28.2.13676358、zip 与 adb。SDK 默认取 `$ANDROID_HOME` 或 `$HOME/Android/Sdk`。纯 Java 算法可省略 NDK 和 `build-native.sh`。在解压后的 SDK 根目录或仓库的 `apps/lim` 中运行以下命令。

```sh
bun install --frozen-lockfile
./node_modules/.bin/tsc -p extensions/tsconfig.json
./extensions/build-plugin.sh extensions/examples/prism /tmp/prism.apk
adb install -r /tmp/prism.apk
```

示例含 ARM64 原生库。插件需要 Android 8.1 或更高版本，两端通过 Android SharedMemory 交换音频。安装后进入 **设置 → 音效与插件**，或在播放时进入 **更多 → 音效与音频插件**。选择插件，核对包名与来源，确认启用。部分设备第一次连接时会短暂打开插件。要卸载插件，在 Android 应用管理中移除对应 APK。应用本身可单独升级。

调试构建自动创建单独的本机开发密钥。发布时请指定自己的 `PLUGIN_KEYSTORE`、`PLUGIN_ALIAS`、`PLUGIN_STORE_PASS` 和可选 `PLUGIN_KEY_PASS`，并保管好密钥。脚本会执行作者目录中的 `build-native.sh`，只构建你信任的源码。SDK 不含签名私钥或宿主应用。复制示例改名时也要改包名、服务类和 JNI 导出符号。

## 一个插件包含什么

| 入口 | 约定 |
| --- | --- |
| [AndroidManifest.xml](examples/prism/AndroidManifest.xml) | 每个包只导出一个处理服务，声明 `com.miaobili.lim.AUDIO_PLUGIN_V1`。示例在隔离进程运行，未申请网络或存储权限。可选的 `ActivationActivity` 仅在用户确认启用且直接绑定失败时用于前台交接。 |
| [plugin.json](examples/prism/plugin.json) | `api` 为 1。填写名称、作者和描述。参数与任务各最多 16 项，各自有唯一的 `id` 和 `label`。标识使用 1 至 40 个 ASCII 字母、数字、点、下划线或连字符。参数默认值为 0 至 1 的有限数。参数按数组顺序编号，从 0 开始。 |
| [panel.ts](examples/prism/panel.ts) | 使用 [panel.ts SDK](sdk/panel.ts) 和内附的 LIM Signals 组件。构建结果与清单分别放在 `assets/miaobili/panel.js` 和 `assets/miaobili/plugin.json`。两个文件上限分别为 256 KiB 和 16 KiB。 |
| [PrismService.java](examples/prism/PrismService.java) | 继承 [AudioPluginService](sdk/java/com/miaobili/extension/AudioPluginService.java)。在 `createProcessor()` 中创建处理器，在 `runTask` 中处理任务。协议、共享内存和线程由 SDK 管理。 |
| [prism.cpp](examples/prism/prism.cpp) | 可选 JNI 入口。算法也可直接写在 Java 中，或调用作者随包交付的其他原生库。 |

### 面板

调用一次 `definePanel`，返回 `{ height, content }`。`content` 是真实的 `LimChild`，可组合 `LimNode`、`For`、`Show` 和 `LimText`。在 Signals 的访问器内读取 `width()`、`dpr()` 和 `state()`，以适应设置页、窄抽屉、旋转和状态更新。面板高度可用数字或访问器，范围 1 到 768 逻辑像素。宿主提供外层滚动、标题、授权与停用。

在有几何尺寸的节点上展开 `...hit(slider(0))`、`...hit(set(0, 0.5))` 或 `...hit(() => state().running ? cancel() : task('profile'))`。最多 64 个交互区域，可返回 `null` 暂时关闭交互。水平拖动按节点宽度映射至 0 到 1。宿主复查版本、当前可见面板和清单声明。面板不能自行发送操作。

`state()` 提供 `dark`、`playing`、`values`、`running`、`task` 与 `stats`。统计包含是否就绪、处理的音频帧数、改变的采样点数和错误数。`task` 是本次会话的结果对象。面板只能同步更新，不能依赖浏览器 API、异步 Promise、动态加载或宿主定时器。保持树浅且小，最多 384 个节点（含根）、深度 24。每个面板使用独立 QuickJS 运行时和 LIM 引擎，带内存、时间、绘制与交互限制。它仍运行在应用进程中，只应启用可信插件。

### 音频与任务

- 处理器按序收到原生字节序、交错、有符号 PCM16 的直接缓冲区。每声道每帧 2 字节。只在回调期间原地处理，不保留缓冲区或指针。首次处理、跳转、格式切换或旁路后会调用 `reset`，`positionFrames` 从零累计。
- 每次调用都给出本块参数快照。避免在音频线程分配大对象、读取文件、等待锁或发起网络请求。参数应平滑切换，支持不同采样率和声道数。超时会直通原音，持续异常会断开连接。实时小块处理位于内置音效之后。
- `runTask` 在插件单独的工作线程运行，可与音频处理并发。定期调用 `cancellation.throwIfCanceled()`。结果为小型 JSON 对象，建议 UTF-8 小于 16 KiB。一次只运行一个任务，限时 60 秒。退出面板可继续，停用、换插件、服务断开或宿主销毁会结束任务。后台任务没有跨进程死亡的持久化保证。
- 同时只允许一个外部插件接收音频。移调、均衡器、动态处理和混响是内置功能，可与外部插件叠加。音效场景只保存内置节点。APK 更新、重新安装或签名变化需要重新确认。授权以本机安装版本为界，旧面板和回执不能控制新版本。
- 这版着重实时音频和短时后台计算。尚未提供多轨路由、原始视频帧、任意文件导出或长时离线推理协议。旧 `.mbplugin` 和 HTML 面板不参与 Android 插件发现。

### 可选的人声分离接口

需要模型上下文的算法可参阅[人声分离示例](examples/separation/README.md)。实现 `createWindowProcessor()`，在 `prepare` 中加载并校验模型，在 `separate` 中为等长的交错立体声浮点输入返回人声估计。接入此接口的宿主在点播时提前解码，在变速和音效处理前按原时间戳混合。实时小块处理器不进行模型推理。没有声明长窗能力的插件继续走实时 PCM16 处理。

- 支持 44.1 / 48 kHz 的单声道或立体声。每次约 5.78 秒，末尾可更短，相邻窗口重叠 0.2 秒。播放器保留最近四窗，并对边缘做增益渐变。插件只收到采样、采样率和媒体时间。
- 参数 0 和 1 调整人声和伴奏增益。实现 `mixPresets()` 后，参数 2 允许在伴奏、手动、原唱和只人声之间切换。调整混音无需重跑模型。界面的 `stats.windowState`、`windowsReady`、`processedFrames` 和 `changedFrames` 分别报告准备状态、完成窗口、经过混音的帧数和实际改写的帧数。
- 宿主在预热、跳转后等待新窗口、超时及不支持的音频格式下保留原音。窗口处理和后台任务共用串行工作线程。模型、MNN 库和签名材料不随 SDK 源码发布，构建说明列出了本地依赖与校验步骤。

## 快速验证

```sh
c++ -std=c++17 -O2 extensions/tests/prism.cpp -o /tmp/prism-test
/tmp/prism-test
```

先打开宿主的插件列表，再安装新 APK，确认应用未重启、服务在同意前没有启动。播放自有测试音频，调整音量，开始测量，关闭面板并在 5 秒后重开。再检查任务取消、停用、重装后的重新授权。调试签名的宿主可在应用私有目录创建 `files/trace-extensions` 并重启，通过 `MiaoBiliExt` 日志查看累计帧数、改变的采样数、超时和旁路。删除标记并重启即关闭。
