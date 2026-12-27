# MBX 运行时与作者 SDK

[使用入口](../README.md) · [打包和签名](pack.md) · [TypeScript 类型](../sdk/controller.ts) · [自定义面板](../sdk/panel.ts) · [音频 ABI](mb_plugin.h) · [视频 ABI](../examples/video/mb_video.h)

日常版 `com.miaobili.lim` 用真实 NativeHost 和 Media3。`com.miaobili.lim.fixtures` 与 `com.miaobili.lim.mbxlab.fixtures` 是两套隔离的测试应用。三者用相同的 MBX 加载器。测试包的界面读回、测试数据库和合成媒体不会进入日常版。当前适配 Android 8.1 及以上的 ARM64 设备，Android 8.0 仍可运行主程序。

## 当前输入输出

| 入口 | 插件拿到什么 | 插件可以做什么 |
| --- | --- | --- |
| `main.ts` | 播放状态、媒体与分 P、章节、队列、音量、码率选项、轨道、参数、设备、事件 | 注册操作，播放、暂停、跳转、调速、调音量、选清晰度、前后切换、选择队列项、设置临时字幕和标注 |
| `panel.ts` | 宽度、DPR、主题、播放标记、参数、控制器发布的视图、任务和音频统计 | 用 LIM Signals 绘制和声明命中区，设置参数、发消息、启动或取消任务。省略时由宿主提供控件 |
| `pcm-v1` | 每块交错 PCM16、声道、采样率、连续帧位置、代号和参数 | 原地改写等长音频，短时测量、增益等。多个效果按顺序串接，合用短块预算 |
| `stereo-stem-v1` | 带起始时间戳的双声道交错 FP32 窗、资源目录、缓存目录和取消信号 | 产生等长人声轨。宿主保留原音、求伴奏、对齐、交叠与混音 |
| `ports-v1` | 具名的 FP32 输入输出、播放代号、参数、绝对截止时间 | 短块一进一出，或长窗 `original → vocal + backing`。输出容量、格式和时间必须保持匹配 |
| `task-v1` 或原生 `task` | 任务 ID、参数快照、取消信号 | JSON 对象或错误。原生输出区为 16 KiB，含结尾零字节，超时 60 秒 |
| 控制器任务 | 同步生成器、插件传入的 JSON、播放器快照 | 分步进度、取消、小型产物，按用户操作保存文本文件。面板关闭后控制器仍可运行 |
| `video-v1` | 参数、设备探测结果，首次连接时有一组独立合成测试帧 | 产生 4×5 颜色矩阵，由 Android 在视频硬件层应用。`AHardwareBuffer` 跨进程校准只用合成帧，不接管解码器 |
| 文件、网络、存储 | 包内资源、用户选取的文本文档、已授权的网络响应、按插件 ID 保存的 JSON | 文本读写与 VTT 导出、HTTPS GET、WSS 收发、32 KiB 小型状态。控制器不持有账号、网关凭据或文件系统路径 |

### 编写控制器

[回退 10 秒](../examples/rewind/main.ts) 是最小可运行示例。打包器将默认导出编译到 `main.js`。面板和控制器分别在 QuickJS 上下文运行，控制器随已启用的版本存活。回调中读取当下的 `snapshot()` 和 `epoch`，不能用激活时的进度去处理后来的点击。一个命令在本地入队成功后，仍可能因切片、切歌、目标无效或版本变化被拒绝。监听 `result` 事件获取执行结果。

[练习标注](../examples/rewind/demo/main.ts) 展示按播放代号写临时字幕、切换高度、生成可取消的文本文件及保存。文件选择器只在用户操作中打开。网络调用需用户逐次确认，控制器通道使用 HTTPS 或 WSS、公共目的地址和默认证书校验，禁用重定向和登录态透传。播放和音频线程不阻塞等待文件或网络。

### 原生处理与播放

原生包装载在应用私有工作进程。共享内存传连续音频，Binder 用于控制。`mb_plugin_v1()` 返回带 `abi` 和 `size` 的函数表。按头文件声明实现需要的回调。避免热路径分配、阻塞式 I/O 和无限等待。回调结束后不可保留宿主缓冲指针。原生进程与主程序共用 Android UID，控制器 API 的访问边界不能隔离原生包。启用前务必核对来源和指纹。

- `process` 处理短块。`reset` 后帧计数重新开始，跳播和格式切换不能混入旧状态。48 kHz、1,024 帧时，宿主的等待上限为 16 ms。超时保留可用音频。长时间无响应会断开相应通路。
- [人声分离](../examples/separation/mbx.cpp) 提前解码 44.1 或 48 kHz 点播音轨，单声道可复制成双声道。单窗最长 5.78 秒，相邻窗口重叠 0.20 秒，最多缓存四窗。播放时按时间戳提前推理，暂停时优先处理当前位置。增益切换直接调混音，不重新跑模型。
- [人声分离](../examples/separation/README.md)使用离线模型，设备上的 MNN OpenCL FP32 直接处理实际音频。冷启动、跳播后缺窗、设备不支持、断链或计算失败时继续播原音。看到连接成功不代表声音已变化。检查 `windowsReady`、`processedFrames`、`changedFrames` 与时间轴。
- 主程序当前允许一个长窗分离器、多个顺序短块处理器和一个视频调色器。混音图中可以重复使用带独立参数的宿主效果。任意多个第三方长窗节点、原始解码视频帧回传、重启后续作的大型任务尚未提供。

### 保存和连接

「分轨效果 → 管理分轨场景」支持保存、恢复、删除和粘贴 JSON。可直接用[分轨示例](scene.json)测试。一个场景最多 32 个节点、66 条边，保存上限为每个分离插件 20 份。`instanceId` 区分重复实例。宿主先编译并校验整张图，再切换音频图。未知节点、缺失输入、环路、非法参数会保留原有可用配置。

| 节点 | 参数 |
| --- | --- |
| `host.pitch` | `semitones`，−12 到 12 |
| `host.reverb` | `wet`，0 到 1 |
| `host.equalizer` | `bass`，−1 到 2 |
| `host.dynamics` | `threshold`，0.05 到 1 |
| `host.gain` | `gain`，0 到 4 |
| `host.mixer` | `gains` 将两条输入映射到分离器的 `vocals` 和 `instrumental` 增益 |

## 构建

在仓库根目录执行。宿主编译环境见 [Android 说明](../../android/README.md)。控制器只需 Bun、Python 3，签名还需要 OpenSSL。原生包还需要相应 NDK 和 `readelf`。

```sh
out="$PWD/artifacts/lim-migration/mbx-examples"
mkdir -p "$out"
ext=apps/lim/extensions
"$ext/examples/rewind/build-mbx.sh" "$out/rewind.mbx"
python3 -B "$ext/mbx/pack.py" "$ext/examples/rewind/demo" "$out/cuenotes.mbx"
"$ext/examples/prism/build-mbx.sh" "$out/prism.mbx"
"$ext/examples/prism/build-mbx.sh" "$out/dual.mbx" --example dual
"$ext/examples/prism/build-mbx.sh" "$out/task.mbx" --example task
"$ext/examples/video/build-mbx.sh" "$out/silver.mbx"
```

默认构建会调用 [Fast 打包脚本](../examples/separation/build-mbx.sh)，需要本地 MNN、MNNConvertDeps、头文件、模型清单和许可，见 [本地输入](../examples/separation/build-native.sh)。已有成品时设置 `LIM_BUILTIN_MBX=/绝对路径/separation.mbx` 即可跳过插件构建。`LIM_MBX_SIGNING_KEY` 可为自建内置包指定作者私钥，勿将私钥放在发布目录。已签名的包可直接指定 `LIM_BUILTIN_MBX`，无需重复签署。`LIM_EXTRA_MBX_DIR` 仅指向有意随包分发的插件目录。`LIM_MBX_EMPTY=1` 会同时排除内置分离和额外预装包。

```sh
LIM_OPTIMIZED=1 apps/lim/build-android.sh debug
# 使用至少 70 秒的自有测试音视频
LIM_FIXTURE_MEDIA=/path/to/test.mp4 LIM_OPTIMIZED=1 apps/lim/build-android.sh fixtures
LIM_MBX_EMPTY=1 apps/lim/extensions/mbx/build-lab.sh
LIM_BUILTIN_MBX=/path/to/separation.mbx LIM_EXTRA_MBX_DIR="$out" apps/lim/extensions/mbx/build-lab.sh
```

`build-lab.sh` 复用上一次 fixtures 的 ARM64 库。Android 工程把 `src/mbxlab/java` 作为共享源码目录。正式变体不提供测试界面树。系统文件选择器是实际用户导入路径。`stage-lab.sh` 仅面向开发用隔离安装，不能替代导入验收。

## 复测

在 2560×1600 横屏专用测试平板上选定 `ANDROID_SERIAL`。请确认测试包 ID 为 `com.miaobili.lim.mbxlab.fixtures`。以下脚本会改变测试库的插件状态，分别使用新的输出目录。

```sh
test=apps/lim/tools/tablet/mbx.py
LIM_TEST_OUT="$out/voices" python3 -Bu "$test" vocals
LIM_TEST_OUT="$out/numeric" python3 -Bu "$test" diagnostics
LIM_TEST_OUT="$out/reopen" python3 -Bu "$test" reopen
LIM_TEST_OUT="$out/together" python3 -Bu "$test" multi
LIM_TEST_OUT="$out/scenes" python3 -Bu "$test" scenes
```

- `multi` 需要内置分离和上方六个示例。它用实际触摸施加分轨预设、回退进度、调色、运行任务和临时字幕，并检查长窗和短块都处理了音频。
- `scenes` 在无已存分轨场景的实验包里保存人声混响，切回原始分轨并重启应用，验证已存场景可恢复和删除。
- `empty`、`pick` 用于空宿主。`remove` 用于仅装有一个已停用外部人声分离插件的专用测试库。
- `recovery` 仅限已授权 root 的测试平板。它只终止该测试包的插件工作进程，核对主播放器继续走时、重新启用后产生新窗及音频改变。
- 更多检查见 [平板操作测试](../../tools/tablet/README.md)、[性能分析](../../tools/README.md) 和 [构建与签名回归](pack.md)。
