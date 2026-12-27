# 视频插帧 · dev.miaobili.interpolation

`interpolation.mbx` 是独立的 Android ARM64 插件，需 Android 10 以上。导入后启用「视频插帧」，播放可提前取帧、无 DRM、无旋转的 SDR 视频。LIM 0.2.2 起，同一开关也对直播生效。无需选择处理器、线路或帧率。纯音频、后台和 HDR 等情形走原播放路径。

直播切线、时间戳跳变或下一帧来不及时保留原画。帧率已经达到屏幕刷新率时无需补帧。直播支持来自宿主，已装 2.0.0 或 2.0.1 的用户不用重装插件。2.0.2 只更新包内说明。

## 处理过程

1. Media3 维持音视频时钟。未启用逐帧插件时解码器继续直出。启用后原画仍保留，播放器提前释放解码帧到独立的 SurfaceTexture，借助 GLES 转到可跨进程传递的 RGBA8 HardwareBuffer。
2. 帧对带有微秒时间戳、会话代号、倍速、刷新率、使用和错过的计数。播放器根据插件申请的频率和当前屏幕生成目标时间，按目标逐次调用 [video.frames](../../mbx/mb_video_v2.h)。切换会话、拖动、倍速和几何变化会清空旧历史。异常帧间隔不做插值。
3. [插件](interpolate.cpp)探测 `GL_QCOM_motion_estimation` 并尝试双向运动估计，缺少扩展或调用失败时采用通用 GLES 块匹配。用前后向一致性与亮度误差过滤不可信区域。多次合成复用同一对帧的运动场。插件根据处理耗时和交付反馈调整估计分辨率与下一轮请求帧率。
4. 从 2.0.1 起，每对原帧只检查一次切镜。在 16×12 个位置比较原始色差和运动补偿后的残差。大范围突变且运动无法解释时，跳过这对原帧的所有中间时刻，保留原始切换时间。小范围字幕变化通常不影响插帧。
5. 工作进程在 GPU 完成写入后归还结果。播放器仅接收同一代、同一参数、赶上呈现时刻的画面，未命中时仍有原画。播放端使用 GL 完成信号保护缓冲复用。`inserted` 是提交到 EGL 的合成帧数，`presented` 含原帧。物理面板的呈现效果需额外测量。

## 复测

从仓库根目录 执行，先通过 `ANDROID_SERIAL` 选中测试平板。`test.sh` 在 Linux 离屏测通用路径，`--android` 加载真实 MBX 中的动态库。两条路径都会检查平移 4、8、12 像素、相近亮度的彩色画面硬切、同一帧对多次请求、会话变化和字幕出现后的恢复。平板临时目录仅放测试程序与本次编译的插件库。

```sh
export ANDROID_NDK_HOME="$HOME/Android/Sdk/ndk/28.2.13676358"
mkdir -p /tmp/lim-mbx-test
extensions/examples/interpolation/build-mbx.sh /tmp/lim-mbx-test/interpolation.mbx
extensions/examples/interpolation/test.sh
extensions/examples/interpolation/test.sh --android
```

### 日常版全屏播放

在 LIM 中打开 SDR 点播，固定画质和倍速。选定一段至少 3 分 10 秒的内容，关闭弹幕和其他动态浮层，等控件隐藏后运行下面的命令。关闭和启用插件各播一次，使用相同起点。测量期间保持前台播放，不操作屏幕或录屏。

```sh
python3 extensions/examples/interpolation/display.py --seconds 185
```

脚本只读 Android SurfaceFlinger 的 LIM 主窗口呈现时间，按时间戳去重，排除开始前的记录和未完成的帧。缺失连续样本时会报错。输出全程平均值、完整分钟平均值、每秒滑动的最低 10 秒均值、帧间隔中位数、P95、最大间隔和超过 100 毫秒的次数。刷新率采样单独列出。主窗口还会合成 UI，不能据此认定每帧都包含不同的视频画面。画质与切镜另做逐帧对照。

### 隔离测试包

仓库内的播放测试另需 20 秒以上的 1080p 30 fps SDR 视频与音频轨道。使用自有测试文件。测试 APK 与日常版包名和数据隔离。

```sh
export LIM_FIXTURE_MEDIA=/path/to/fixture.mp4
LIM_OPTIMIZED=1 ./shells/android/build-android.sh fixtures
LIM_EXTRA_MBX_DIR=/tmp/lim-mbx-test extensions/mbx/build-lab.sh
adb install -r shells/android/app/build/outputs/apk/mbxlab/app-mbxlab.apk
adb shell am start -n com.miaobili.lim.mbxlab.fixtures/com.miaobili.lim.MbxPlaybackTestActivity
adb logcat -s MbxTest:I MbxFrames:V AndroidRuntime:E
```

测试 Activity 创建独立虚拟显示，使用真实 LimPlayer、Media3、TextureView 和工作进程。第 6 秒暂停，第 7 秒跳转恢复，第 9 秒开始 1.5 倍速，第 11 秒关闭插件，第 12 秒恢复原速并重新启用，第 16 秒退出。`screen` 是虚拟显示输出数，含显示合成和采集阶段。它与 EGL 提交数分别记录。像素测试只证明指定平移图的输出，实际视频的遮挡、字幕与切镜仍需目视评估。

### 复测缓冲区压力和解码恢复

Android 宿主从 LIM 0.2.1 起为原帧预留缓冲区。合成任务暂时没有空位时，在目标时间前重试，过期后沿用原画。已经收到解码回调的帧可以等待 GL 空位。真正等待回调超过 500 毫秒时会重建解码输入，保留插件会话。已有 2.0.0 和 2.0.1 插件都能用。

长测使用带音轨的 104 秒以上测试片。可以通过 `LIM_FIXTURE_MEDIA` 指定 864×480、30000/1001 fps 的主测试片，另用 `LIM_LAB_HD_MEDIA` 指定 1920×1080、24 fps 的文件。把两个环境变量传给 `extensions/mbx/build-lab.sh` 后安装实验包。每条命令独立运行，等上一次结束再启动下一次。

```sh
activity=com.miaobili.lim.mbxlab.fixtures/com.miaobili.lim.MbxPlaybackTestActivity
adb shell am start -n "$activity" --ei seconds 78 --ei hz 120
adb shell am start -n "$activity" --ei seconds 76 --ei hz 60 --ez hd true --ez stress true
adb shell am start -n "$activity" --ei seconds 82 --ei hz 120 --ei stallMs 1050
adb shell am start -n "$activity" --ei seconds 94 --ei hz 120 --ez panel true
```

- `seconds` 选择长测。默认在虚拟显示按指定刷新率调度。`panel` 改用平板内屏，`hz` 只向系统请求刷新率，最终结果需用 SurfaceFlinger 核对。
- `stress` 每 20 秒执行暂停、跳播、恢复、1.5 倍速、0.75 倍速和恢复原速。`stallMs` 在第 3 秒故意阻塞一次测试进程的 GL 回调线程。
- 查看 `MbxTest` 日志中的 `inserted` 是否持续增加、`ready` 是否为真、`errors` 是否为零。故障注入时检查 `decoderResets` 增加一次后输出能否恢复。`inputWaits` 和 `outputWaits` 统计等待空位的次数，同一帧可等待多次。
