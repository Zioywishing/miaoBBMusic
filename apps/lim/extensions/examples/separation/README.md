# 人声分离

先在 LIM 的插件管理页导入 `separation.mbx`（`dev.miaobili.separation`）。进入「播放器 → 更多 → 管理插件 → 人声分离」，选好模型后启用。下载前会显示大小，直连 Hugging Face 失败时可通过 hf-mirror.com 获取同一版本。也可以选择「导入本地文件」，从系统文件选择器打开对应的原始 ONNX。停用后可切换模型或移除所选模型。

| 模型 | 下载量 | 分离目标 | FFT / 频带 |
| --- | ---: | --- | --- |
| UVR Karaoke Fast（默认） | 29.7 MB | 人声 | 6144 / 2048 |
| UVR Karaoke 2 | 52.8 MB | 伴奏 | 5120 / 2048 |
| UVR Instrumental HQ 3 | 66.8 MB | 伴奏 | 6144 / 3072 |

- APK 和 MBX 不含权重、参考张量或测试音频。打开应用、浏览插件和自动恢复时均不下载。下载和导入时按清单限制字节数、核对收到的文件，写入完整后才发布。首次启用由插件进程把 ONNX 转成 MNN，成功后只保留本机图文件。同一插件 ID、模型 ID 和摘要的离线模型可以复用。
- 模型保存在应用私有的 `no_backup/offline-models` 下，按插件、文件摘要和型号隔离。清除缓存会丢失可重建的 OpenCL 调优缓存。离线模型保留到主动移除、清除应用数据或卸载。首次转换需为原文件和目标图同时留出空间。
- [推理实现](mbx.cpp) 使用 MNN OpenCL FP32。启动时直接载入模型，用户点按测速才生成合成信号。冷启动、跳转或设备跟不上实时处理时，播放器继续播放原音。HQ 3 的负载最高。检查 `windowsReady` 和 `changedFrames` 以确认分离与最终混音。
- 在仓库根目录执行 `apps/lim/extensions/examples/separation/build-mbx.sh /tmp/separation.mbx`。本地需提供现有 MNN、`libMNNConvertDeps.so`、对应的转换头文件和许可。构建读取 [共享模型清单](../../../../../plugins/separation/models.json)，可用 `FAST_CATALOG` 和 `MNN_CONVERTER_INCLUDE` 覆盖路径。构建过程不下载模型。该版本需要支持 `prepare_model` 的宿主，下载清单仅对内置版本生效。

## 历史版本的独立 APK 验证记录

以下记录保留旧模型和数值检查的复现信息。当前客户端不扫描这些包。

独立 Android 插件 `dev.miaobili.separation`，1.1.1（versionCode 4）。沿用 1.0.1 和 1.1.0 的签名，可覆盖升级。更新后请在 LIM 的音效与插件中重新确认启用。插件运行在自己的 `:model` 进程，使用 ARM64 和 MNN OpenCL。插件只接收已解码样本，不接收媒体链接、请求头、文件路径或播放凭据。没有网络、录音、存储权限。

**播放需要宿主支持人声长窗。** 播放器提前解码，插件在后台推理，播放器按原时间戳混合。模型未准备好、窗口未覆盖、切歌或出错时由播放器保留原音。旧宿主仍能运行自检，V1 小块回调只透传原音。面板显示的服务连接和模型预热是两个状态。实际播放时应观察已处理帧、已改变帧和听感。只有窗口就绪计数增加不能证明已应用到播放输出。

## 播放与参数

- 人声是参数 0，伴奏是参数 1，值域均为 0 到 1，初始值为 0 和 1。默认输出伴奏。两条滑杆分别设置手动增益。
- V1 面板每次只能写一个参数。此示例在 READY 中声明可选的 `MIX_PRESETS`，用参数 2 一次切换两个有效增益。取 `round(value * 3)`，0 恢复手动值，1 选伴奏 (0, 1)，2 选原唱 (1, 1)，3 选只人声 (1, 0)。选择“手动”或轻点滑杆恢复上次手动值后可拖动。其他作者未声明此标志时，参数 2 无特殊含义。
- 播放端读 `windowParameters()` 的前两项。每个声道按 `人声 × 增益0 + (原音 − 人声) × 增益1` 混音。增益变化不要求重新推理。重叠窗交叉淡化、进出窗口增益缓变、时间轴匹配、解码和缓存由宿主负责。

## 通用人声提供者接口

第三方 APK 继承 `AudioPluginService`。原有 V1 作者无需修改。人声提供者实现一个无操作的 `createProcessor()` 以兼容旧宿主，并覆盖 `createWindowProcessor()`。工厂在 READY 前执行，只创建轻量对象。无需根据包名、插件名称或模型实现做判断。

1. `WindowProcessor.prepare(CancellationSignal)` 在专用执行线程加载模型、完成一次真实推理和校验后返回。可重复调用。此示例由 `FastSeparator` 构造器完成首次推理并缓存通过校验的会话。
2. `separate(float[] stereo, int sampleRate, long startUs, CancellationSignal cancel)` 接收从非负微秒时间戳开始的有限浮点左右交错样本，返回同采样率、等长、有限的人声数组。每声道至少 1 帧，最多 5.78 秒。44,100 Hz 对应 254,898 帧，48,000 Hz 对应 277,440 帧。短尾窗也会运行完整推理。不要保留传入的样本。
3. `close()` 在同一线程回收模型。预热、分离、自检和回收串行，跨窗口复用同一个会话。旧连接关闭排在新模型创建之前。此示例另用进程级单许可保护服务快速重建。旧模型未释放时最多等 25 秒，期间可取消。没有空闲许可就不创建第二个大模型。

### READY 与 Binder 布局

所有事务均为单向 Binder。服务描述符为 `com.miaobili.lim.AUDIO_PLUGIN_V1`，应答描述符在末尾加 `.Callback`。服务端沿用 V1 的调用方 UID 与回调 Binder 双重绑定检查。每次绑定使用独立的回调 Binder。表中编号相对于 `IBinder.FIRST_CALL_TRANSACTION`。

|方向与消息|偏移|按顺序写入的内容（省略接口令牌）|
|---|---|---|
|回调 READY|0|原有 `long 0`，仅提供者追加三个 int，依次是 `0x564F434C`（VOCL）、版本 `1`、标志位（第 0 位为 MIX_PRESETS）|
|请求 WINDOW_PREPARE|5|公共请求头|
|请求 WINDOW_RUN|6|公共请求头，`int frames`、`int sampleRate`、`long startUs`、输入和输出两个 SharedMemory|
|请求 WINDOW_CANCEL|7|公共请求头，使用被取消的请求号|
|回调 WINDOW_RESULT|4|`long ticket`、`String error`，空串表示成功，失败最多 256 字符|

公共请求头为回调 Binder、`int 0x564F434C`、`int 1`、`long ticket`。请求号在本次连接中从 1 递增，取消定位原号。无扩展尾部、长度异常、类型或版本未知时宿主保持 V1。只有识别出受支持的 READY 后才可发起长窗请求。普通 V1 的 READY 不加字段。新宿主在协商为长窗后直接跳过 `process`，不发送逐块 PCM16 事务。

每个窗口单独创建两个区域，每个区域恰为 `frames × 2 × 4` 字节，按本机字节序传 float32。48 kHz 上限时两个区域共 4,439,040 字节。宿主填入独立的输入副本，解除可写映射并限制为只读。输出由宿主预先只读映射，插件在完成后写入并解除映射，再发回完成通知。SDK 校验长度、采样率、时间戳和数值。宿主仅在匹配响应后复制人声并再次检查数值。不复用过期请求的区域，不向插件传播放器缓冲区或源文件。JSON 只用于状态和自检结果。

### 播放器调用约定

- `boolean supportsWindows()` 在 READY 协商成功后返回 true，关闭后为 false。`float[] windowParameters()` 返回当前归一化增益的只读引用，热路径无锁、无分配。调用者不可改写数组。
- 只在宿主后台线程先调 `void prepareWindows(android.os.CancellationSignal cancel) throws Exception`，成功后再调 `float[] separateWindow(float[] stereo, int sampleRate, long startUs, android.os.CancellationSignal cancel) throws Exception`。同一绑定的请求串行。预热成功后幂等。调用期间保持输入稳定。不得在 UI 线程或音频回调中等待。
- 预热限时 45 秒，每窗 15 秒，含等候前一请求的时间。宿主每隔至多 10 ms 复查取消信号，不覆盖调用者的监听器。切歌、跳转或替换播放会话时取消旧信号并丢弃其缓存，发布结果前再核对播放会话。调用前后均检查插件连接。超时或取消后忽略旧票号并尽力通知插件。断开会唤醒等待者。同步 GPU 调用可能在宿主返回后才结束，已取消的结果不再交付。
- 播放器将带前导逗号的合法 JSON 字段写到 `ExtensionAudio.windowStats`，清除时写空串。`stats()` 在末尾右花括号前拼接。面板读取 `stats.windowState`、`processedFrames`、`changedFrames`、`windowsReady`。宿主需要在面板状态投影中允许这四项。缺失时显示等待或破折号。

## 为什么使用 :model

实机反馈显示 1.0.0 的 isolated_app 访问 Adreno 的 /dev/kgsl-3d0 时返回 errno 13。1.0.1 的服务使用 `android:process=":model"`，进程名为 `dev.miaobili.separation:model`，与插件自己的应用共享 UID，和播放器分属不同应用。没有声明 isolatedProcess、共享 UID 或任何 uses-permission。保留可选的 libOpenCL.so 原生库声明。此变更只影响本插件。访问 GPU 仍取决于厂商驱动和设备策略，必须用设备实际推理确认。后台自检只接收预定义任务和参数，播放窗口使用上面的独立协议。

在 Adreno 650 平板上，1.0.1 通过了应用内点击触发的完整测试窗和三次热推理。48 kHz、277,440 帧的双声部处理用时 2,422 ms，人声抽样相对 L2 小于 1e-5。另一次新建会话的准备用时 10,989 ms，首次推理 2,183 ms，三次热推理中位数 2,179 ms。以上结果使用内置固定测试输入，窗口耗时不含创建会话和首次校验。在同一平板上，1.1.0 播放 44.1 kHz 立体声时冷准备用时 13,170 ms，稳态每窗约 2,300 ms，已确认输出采样发生变化。1.1.1 的跨会话加速幅度需在设备上复测。

## 1.1.1 私有 OpenCL 缓存

目标是缩短重新启用插件或进程重建后的模型准备时间。同一连接继续跨窗复用内存中的单个模型。每次新建模型仍须完整运行固定输入、核对形状、有限值和相对 L2 ≤ 1e-5。播放窗口、数值阈值和 GPU 后端要求保持不变。

- 仅使用插件自身 `getCacheDir()/separation-opencl-v1/`，目录 0700，文件 0600，允许系统回收。禁用备份，不接受调用方路径，不新增权限。缓存只含 MNN 的 OpenCL 程序二进制与调优信息。没有 PCM、频谱、张量、媒体地址或账户信息。
- 缓存键包含打包时校验的 kara.mnn 与 libMNN.so 的 SHA-256、运行时 `MNN::getVersion()`、唯一打包 ABI `arm64-v8a`、`Build.FINGERPRINT`、固定 shape 和 OpenCL 模式。原始指纹不写入文件名、面板或日志。MNN 另检查设备、驱动版本和内核信息。
- 只读入匹配键和内容 SHA-256 的普通文件，拒绝符号链接、截断、非法 FlatBuffer 根偏移和大于 32 MiB 的文件。使用前将文件原子移到临时名。只给 MNN 这个临时路径，在 `createSession` 前调用 `setCacheFile`。MNN 会自行验证 FlatBuffer，可以选择重新编译。首次空文件可能有库的读缓存提示，最终看启动记录。
- 通过完整首次校验后才调用 `updateCacheFile` 并原子发布有效文件。缓存写入在接收第一窗之前完成。关闭时主动 `releaseSession`，避免解释器析构时再次写入。临时文件不会在下次当作有效缓存读取。已取消或进程异常退出后允许下次冷建。
- 损坏文件会被丢弃。若传给 MNN 的候选文件导致建会话、推理或精度检查失败，先释放该模型，再完全禁用缓存重试一次，并执行同样的数值检查。第二次失败即报错，取消不重试。目录不可用或缓存发布失败时仍可使用通过校验的模型。OpenCL 不可用时由宿主保留原音。

### 两轮平板测试

1. 覆盖安装后重新确认启用。等首窗完成，点“启动记录”，记下 `readyMs`、`prepareMs`、`first.ms`、`cacheState` 和 `cacheBytes`。日志标签为 `LIM.Separation`。比对播放器的 `processedFrames` 和 `changedFrames`，建议使用默认伴奏。
2. 停用插件，再启用同一版本，保持系统和采样率相同，不清应用缓存。等新会话的首窗完成，再看“启动记录”。仅切歌、反复点记录或跑“热测 ×3”会复用同一个模型，无法测出跨会话收益。
3. 首轮通常为 `created`。第二轮 `supplied` 表示给 MNN 提供了原缓存，`refreshed` 表示提供后内容有更新。能否提速以两轮 `readyMs` 为准。MNN 的文件 API 不提供逐内核命中率。`rebuilt` 表示发现损坏后重建，`fallback` 表示无缓存重试成功，`off` 表示未发布缓存。`readyMs` 包含首次推理、校验和缓存操作，`prepareMs` 量到本次成功打开模型为止。整个任务的 `totalMs` 只反映此次任务，不用于比较跨会话启动。

## 一条命令构建

在仓库根使用已有本机资源运行下列命令。默认写入 `artifacts/lim-migration/final-e2e/separation-cache/`，包括签名的 separation.apk、SHA256SUMS 和 apk.json。

```sh
bash apps/lim/extensions/examples/separation/build.sh
```

脚本调用现有 SDK 的 build-plugin.sh。需要 Linux x86_64、Bash、JDK 17、已配置依赖的 LIM SDK 与 Bun、Android SDK 35、Build Tools 35.0.0、NDK 28.2.13676358、zip/unzip、Python 3、sha256sum。可设置 ANDROID_HOME、ANDROID_NDK_HOME 和 BUILD_TOOLS。在 APK 暂存目录内校验和裁剪库，原件不变。验证签名、进程、权限、16 KiB 对齐、JNI、任务名、API 27 静态导入后才发布 APK。NDK 导入检查不涵盖运行时动态加载的 OpenCL。

- 默认从仓库 target 读取，可用 FAST_TARGET 指向兼容目录。读取 kara.mnn、mnn-input.f32、mnn-reference.f32、plugin-toolchain/separation/android 下的 libMNN.so 与 libc++_shared.so、MNN 及模型许可。库和许可也可从已有 1.0.0 Android .mbplugin 获取。缺件或摘要不符立即退出，构建没有下载操作。
- 独立 SDK 使用时，将此目录放在 extensions/examples/separation 下。FAST_OUT 指定私有输出目录，MNN_INCLUDE 指向包含 MNN/Interpreter.hpp 的 3.6.2 头文件目录，FAST_ASSETS 指向平铺上述五个文件和 UVR_MDXNET_KARA.LICENSE、LICENSE.txt（MNN）的目录。所需摘要见 build-native.sh。不要把模型、密钥和构建目录放进源码。
- 未指定签名时优先复用本仓库 `artifacts/lim-migration/separation-next/.private` 下的 1.0.1 开发密钥。若不存在则使用输出目录下的 .private。新生成的密钥无法覆盖旧签名，勿分发密钥。发布签名沿用 SDK 的 PLUGIN_KEYSTORE、PLUGIN_ALIAS、PLUGIN_STORE_PASS 和可选 PLUGIN_KEY_PASS。打包时间会改变 APK 摘要。
- 仓库内加 `--verify` 可在发布前跑缓存存储回归和 Linux 数值对照，另需本地 C++17、Node、target/gpu-model-tools、Linux MNN 3.6.2 SDK、原 2.2.0 Web 包及其 DSP 源码。只测缓存文件隔离、损坏、超限与异常中断时运行 `bash apps/lim/extensions/examples/separation/tests/cache_test.sh`。只复查已有 APK 的模型数值时运行 `bash apps/lim/extensions/examples/separation/tests/verify.sh`。输入输出走内存管道，不导出声音。数值报告中的 Linux CPU 后端只用于对照，不进入 Android 模型执行路径。

## 设备自检

播放开始或已有长窗状态时，面板仅开放“启动记录”与取消。记录任务 `startup` 仅读取本次连接的准备数据，不加载模型，也不运行推理。插件在首次收到播放预热后保留播放优先权到连接关闭。即使宿主直接请求热测或测试窗，插件也拒绝额外推理。暂停时宿主仍可能提前解码。

自检请在未加载播放源时进行。已进入播放的连接需要先停止播放并重新启用插件。SDK 将任务和窗口串行调度。若自检先进入执行线程，后到的预热仍需等待当前任务结束，可点取消。已提交的同步 GPU 调用不可抢占。自检验证过的模型留给随后排队的播放使用，直到关闭，不重复冷启动。

1. 先点“启动自检”。尚无模型时，工作线程从只读资源创建 MNN 会话。已有模型则返回这次启动的记录并标记 `reused=true`。配置 OpenCL buffer、Precision_High、主备均 OpenCL，配套库拒绝逐算子 CPU 回退。用固定随机输入跑完整模型。要求 [1,4,2048,256] FP32、全部有限，参考张量相对 L2 不超过 1e-5。报告中 prepareMs 包括加载与会话创建，first.ms 包括输入上传、模型运行与输出读回。冷启动指新会话，不清除系统驱动缓存。
2. “热测 ×3”在通过首次校验的会话上做三次完整对照。medianMs 为三次推理中位数，poolMiB 为 MNN 报告的内存池占用。
3. “测试窗”使用同一随机张量前 554,880 个浮点数作为 48 kHz 交错双声道输入。首次张量验证通过后才运行整窗。要求两轨非零、有限，回混最大绝对差小于 1e-5，人声在 32 个时刻的 64 个样本相对原 WASM + ONNX 参考的 L2 不超过 1e-3。windowMs 含 JNI、重采样、频谱处理、推理和两轨输出，不含首次验证。面板显示耗时，JSON 另有人声抽样误差、两轨 RMS、回混误差、总耗时等，不含样本。
4. 运行中可关闭面板或取消。任务可由用户主动取消。DSP 循环和各阶段检查取消，已经提交的同步 GPU 工作可能需等到返回，过期结果不交付。失败时会显示失败原因，可检查驱动后重试。请区分加载失败、后端不可用、张量误差和窗口误差。

## 插件内部 Fast 接口

插件服务用 `new FastSeparator(this, cancellation)` 传入自身 Context 以启用私有缓存。下方兼容的 AssetManager 构造器不访问缓存。在插件工作线程调用，整个会话由同一线程串行使用。输入必须为有限的左右交错 float[]，每声道 1 到 254,898 帧（44.1 kHz）或 277,440 帧（48 kHz）。调用期间输入保持稳定。返回的两条独立数组与输入等长，保留浮点动态范围。每个窗口独立边缘延拓，短尾窗也运行一次完整推理。

```java
try (FastSeparator engine = new FastSeparator(getAssets(), cancellation)) {
    FastSeparator.Stems stems = engine.separate(interleavedLR, sampleRate, cancellation);
    consume(stems.vocals, stems.instrumental, stems.sampleRate);
}
```

原 Fast 模型为 UVR_MDXNET_KARA.onnx，SHA-256 为 e3167c87333a48548413e972a286bf40bf5694001d2853861eb1435953f02d63。APK 使用原本地 batch=1 转换件和旧 GPU 专用 MNN 库，直接从内存创建模型。C++ 移植原算法的 40 抽头重采样、6144 点 Hann FFT、1024 步幅、256 列、2048 频点、中心化逆变换、双边裁剪和 1.035 人声补偿。伴奏取同帧原声减人声。
