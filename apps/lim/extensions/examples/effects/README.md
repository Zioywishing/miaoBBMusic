# 独立音效插件

五个插件各自拥有算法、参数、单位、步长、默认值和预设。可以单独安装、排序、停用、更新或移除。普通 APK 不携带这些实现。Android 的主播放链和分轨场景都能使用同一份插件代码。桌面通过 libmpv 使用主播放链。

| 安装包 | 包 ID | 功能 |
| --- | --- | --- |
| `pitch.mbx` | `org.miaobb.pitch` | 半音、音分、响度补偿、目标响度 |
| `equalizer.mbx` | `org.miaobb.equalizer` | 十段均衡、低音增强、立体声宽度 |
| `dynamics.mbx` | `org.miaobb.dynamics` | 压缩、耳机串音、人声清晰度 |
| `reverb.mbx` | `org.miaobb.reverb` | 干湿比、房间大小、阻尼、预延时、宽度 |
| `gain.mbx` | `org.miaobb.gain` | 增益 |

在插件详情中启用，选择预设或微调。主链按显示顺序处理。保存的场景引用插件 ID、节点名和参数名。恢复时缺包会提示，全部缺失时保留当前链。已安装的新版本可按参数名接续旧设置。升级前的 LIM 编辑器配置只读，保存在用户目录的 `lim-audio.json`。首次使用时会尝试导入同 ID 的参数。

## 从源码构建

从仓库的 `apps/lim` 或解压后的 SDK 根目录执行。需要 JDK 17、Python 3、Android SDK Platform 35 与 Build Tools 35.0.0。可用 `ANDROID_HOME` 和 `D8` 指定本地工具位置。

```sh
out="$PWD/dist-mbx"
extensions/examples/effects/build-mbx.sh "$out"
python3 -B extensions/mbx/pack.py verify "$out/gain.mbx"
```

从 [gain/plugin.json](gain/plugin.json) 开始创建新插件。`effect.node` 是节点名。`requires` 中声明 `audio.effect`。`parameters` 中的 `id` 在版本间保持稳定。`default` 和预设 `values` 是 0 到 1 的归一化值。`min`、`max`、`step` 和 `unit` 用于生成界面并把数值还原为物理量。兼容旧用户场景时，可以用 `slot` 读取编号参数，用 `source` 读取配置中的 JSON Pointer，用 `effect.presetSlot` 读取预设序号。新增插件无需这些字段。

### Android

`effect.android` 指向 `assets/classes.dex` 内带有公开无参构造器的实现类。编译时引用 [AudioEffect](../../sdk/java/com/miaobili/extension/AudioEffect.java)，DEX 仅包含插件自己的代码。每个图节点有独立实例，参数按清单声明顺序传入。`configure` 接收采样率和归一化值，首次播放、跳播、采样率变化时重建状态。`update` 接收播放中的参数变化，默认重新配置，示例包选择在 10 毫秒内过渡。`process` 原地修改左右声道浮点样本，满幅为 ±1，单声道会复制到两侧。不要保留样本数组、在逐样本回调分配内存或做 I/O。限幅、声场和过渡策略均由插件决定。

要处理长窗、批量 PCM 或使用厂商计算库，可以按 [MBX 原生接口](../../mbx/README.md) 接入。分轨图中的同一插件可用不同 `instanceId` 多次连接。使用[分轨示例](../../mbx/scene.json)前先安装分离器、移调、混响和均衡器。节点参数按归一化值填写。分轨场景引用的音效无需在主链重复启用。

### 桌面

`assets/filter.js` 是一个接收物理量对象、返回 libavfilter 表达式字符串数组的函数。例子见 [gain/filter.js](gain/filter.js)。空数组代表直通。脚本只在激活、恢复和修改设置时运行。媒体线程由 libmpv 执行滤镜。可用滤镜取决于本机 FFmpeg 构建，移调使用 `rubberband`。两端音效的算法与音色可有差异。

只发单一平台时，可以仅提供 Android 的入口与 DEX，或仅提供桌面脚本。包不需要 `main.js`。发布前可按[签名说明](../../mbx/pack.md)签署。
