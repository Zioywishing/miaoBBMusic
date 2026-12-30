# MBX 3 作者指南 · MiaoBili LIM 0.4.0

[安装与示例](../README.md) · [打包与签名](pack.md) · [控制器](../sdk/controller.ts) · [面板](../sdk/panel.ts) · [C 入口](mbx.h) · [音频](mb_plugin.h) · [视频](mb_video_v2.h)

普通宿主不带算法包。插件可以只写脚本、只提供原生服务，或同时提供控制器、LIM 面板、服务和一个媒体适配器。安装时读取清单，启用后才运行插件。仅接受 `api: 3`。旧包需用当前 SDK 重建。插件选曲必须把展示列表时的队列版本交回宿主。

## 从服务示例开始

下文命令从仓库根目录 或独立 SDK 解压后的根目录执行。需要 Bun、Python 3、OpenSSL 和本机 C 编译器。已有 Android NDK 时同时生成 Android 组件，提供 MinGW 编译器时可增加 Windows DLL。

```sh
bun install
export ANDROID_NDK_HOME="$HOME/Android/Sdk/ndk/28.2.13676358"
out="$PWD/artifacts/mbx"
CC_WINDOWS=x86_64-w64-mingw32-gcc extensions/examples/services/build-mbx.sh "$out"
python3 -B extensions/mbx/pack.py verify "$out/metrics.mbx"
```

在插件页分别导入并启用 `metrics.mbx` 和 `meter.mbx`。点击「测量测试信号」，[调用方](../examples/services/client/main.ts)先请求[脚本提供的时间格式服务](../examples/services/provider/main.ts)，再用[原生模块](../examples/services/metrics.c)计算固定测试数据的峰值和均方根。前者只需 TypeScript，后者由宿主从当前系统的组件目录加载。同一个服务可被其他插件调用，算法更新只替换服务提供包。

## 脚本与插件间通信

- `main.ts` 默认导出同步激活函数，执行于每个启用版本的 QuickJS 上下文中，生命周期独立于 `panel.ts`。`ctx.player.action` 注册操作，返回注销函数。控制器可订阅播放、位置、媒体、队列、轨道、参数、任务、设备、统计、文件、网络、服务目录及广播。涉及当前媒体的操作需带 `epoch`。
- `ctx.host.api()` 返回宿主协议版本。`ctx.host.supports(name)` 检查宿主能力，`ctx.device.snapshot()` 返回平台、设备与内存信息，`ctx.host.stats()` 提供当前实例的运行计数。系统报告可用的能力仍需插件做设备验证。
- `ctx.services.provide(name, version, handler)` 发布自定义协议。`list()` 列出服务，`call(provider, name, version, method, value, done, timeoutMs)` 在后续调度返回结果。`broadcast(topic, value)` 带发送方 ID 广播。服务卸载或替换会使旧请求失效。可选服务缺失时由调用者选择回退。`requires` 检查宿主提供的接口，服务依赖由插件查询目录和处理响应。
- 文本文件的导入、导出从操作或面板消息中发起，经过系统选择器。启用时一次确认对该版本的信任，脚本可发起 HTTPS GET 和 WSS 文本连接，关闭插件时断开。每个实例同时保留一个连接，使用独立网络客户端。原生代码具备应用自身的权限。
- [练习标注](../examples/rewind/demo/main.ts)示范字幕、可取消任务、用户文件和私有状态。[棱镜](../examples/prism/panel.ts)示范 LIM 面板、参数与测量任务。大块帧数据通过媒体接口传输。

## 原生模块

主库仅需导出 `mbx_query(name, version, platform_env)`。返回表的前两项为 ABI 和结构长度。未知名称或不支持的版本返回空指针。查找、创建、调用与销毁期间须保留库及依赖。`platform_env` 在 Android 媒体工作线程中为本次调用借用的 `JNIEnv*`，跨平台服务可收到空指针。独立头文件见 [mbx.h](mbx.h)。

| 声明 | 如何调用 |
| --- | --- |
| `mbx.service` | 宿主在专属线程上创建实例，传入资源与缓存目录。控制器使用 `mbx.service` 版本 2 传 JSON，原生 `call` 接收字节并通过 `emit` 返回。服务在应用进程运行，需信任作者 |
| `audio.block`、`audio.ports`、`audio.window`、`task` | Android 工作进程查询 `mbx.audio` 表。音频使用共享内存。短块可串联，长窗可提前解码；任务支持取消，结果为 JSON |
| `video.matrix` | 查询同名表，在参数变化时生成颜色矩阵，由 Android 画面层应用 |
| `video.frames` | Android 10 以上 ARM64。查询同名表，借用真实解码帧的共享缓冲和工作线程的 GLES 资源，支持单帧、相邻帧、一个帧对对应多个目标时刻。详见[插帧](../examples/interpolation/README.md) |

Android 当前每个包选择一个播放器适配器，优先顺序依次为逐帧、矩阵、音频端口、长窗、短块和独立任务。原生服务可与媒体适配器共存。自定义表可由了解协议的原生调用方通过入口查询。控制器的通用通道只调用 `mbx.service`，跨进程不会传递函数指针或 GL 名称。

`audio.ports` 输入的 `source` 可选 `stereo`、`left`、`right`、`mid` 或 `side`，源自当前立体声信号。每路输出写满请求帧数，宿主将同一 `bus` 上的输出相加。短块使用总线 0，长窗使用 0 和 1。没有及时可用结果时该段播原声，后续窗口仍能恢复。长窗分轨、矩阵和逐帧处理各可同时启用一个。人声分离的 MNN、转换器、模型来源和离线资源声明均由独立包提供。源数据与缓存按插件隔离。

## 独立音效

[五个独立示例](../examples/effects/README.md)使用 `audio.effect`。Android 通过 [AudioEffect](../sdk/java/com/miaobili/extension/AudioEffect.java) 加载各包自己的 DEX，桌面读取包内 `assets/filter.js` 生成 libmpv 滤镜。一个包可以只提供一个平台。主链、旁路和场景快照均读取当前已安装插件的参数定义。

### 保存和连接

「分轨效果 → 管理分轨场景」支持保存、恢复、删除和粘贴 JSON。可直接用[分轨示例](scene.json)测试。一个场景最多 32 个节点、66 条边，保存上限为每个分离插件 20 份。`instanceId` 区分重复实例。宿主先编译并校验整张图，再切换音频图。未知节点、缺失输入、环路、非法参数会保留原有可用配置。

分轨节点的 `pluginId` 使用已安装音效包的实际 ID，`parameters` 键名与插件清单一致，值使用 0 到 1 的归一化数值。示例需要 `dev.miaobili.separation`、`org.miaobb.pitch`、`org.miaobb.reverb` 和 `org.miaobb.equalizer`。唯一的宿主节点 `host.mixer` 用 `gains` 把两路输入映射到分离器的 `vocals` 与 `instrumental`。各分离器可声明自己的 `graphPresets`。重启时只自动重连原来选中的音效版本。依赖缺失或已更换时回到原始分轨，用户重新选择场景后才会绑定新版本。

## 构建和回归

构建独立音效需要 JDK 17、Android SDK Platform 35 与 Build Tools 35.0.0。仅生成控制器包可用 `python3 -B extensions/mbx/pack.py extensions/examples/rewind /tmp/rewind.mbx`。构建全部示例还需要[人声分离的本地工具链](../examples/separation/README.md)。下面的完整回归在仓库根目录运行。

```sh
export ANDROID_NDK_HOME="$HOME/Android/Sdk/ndk/28.2.13676358"
out="$PWD/artifacts/mbx"
extensions/mbx/build-examples.sh "$out"
extensions/build-sdk.sh "$out/sdk.tar.gz"
bun run typecheck
bun run lint
bash extensions/tests/mbx/run.sh
bash extensions/tests/mbx/graph.sh
LIM_EXTRA_MBX_DIR="$out" extensions/mbx/stage-host.sh mbxlab
MBX_TEST_ASSETS="$PWD/shells/android/app/build/generated/mbxlabAssets" python3 -B extensions/mbx/pack_tests/run.py
python3 -B extensions/examples/video/test.py
cargo +1.95.0 test --locked --workspace --features fixtures
MBX_TEST_PACKAGES="$out" cargo +1.95.0 test --locked --features fixtures --lib app::desktop_store::tests -- --ignored
cargo +1.95.0 test --locked --features fixtures --lib checks_real_pcm_after_equalization_and_pitch_shift -- --ignored
./shells/android/build-android.sh release
```

`LIM_EXTRA_MBX_DIR` 只应包含测试包及其关联文件。桌面支持预览、安装、按版本启用、恢复上一版、移除、脚本、面板、原生服务和 libmpv 音效。桌面解码帧与长窗接口还需平台适配。旧版 Android 专用回归与当时的性能记录见 归档标签 `archive/pre-lim-template`。
