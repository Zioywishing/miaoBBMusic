# 安卓平板操作回归

这组测试用 ADB 向前台测试包发送点按、拖动、按键和文本。在真机上使用实际 LIM 命中区域、Android 编辑器、Media3 和插件服务。每次输入前都检查前台包名。测试包的只读 `dumpsys activity … lim-fixture-tree` 接口返回可点位置、脱敏参数、播放状态、队列和统计量，不能导航、派发业务动作或修改数据。常规包不编译该 JNI 入口。

## 准备与运行

准备一台 2560×1600 横屏 ARM64 平板，启用 ADB，保持解锁。使用 [Android 构建说明](../../shells/android/README.md) 安装 `com.miaobili.lim.fixtures`，并将 [官方示例包](../../extensions/README.md) 构建到单独的目录。运行音频用例时设置 `LIM_TABLET_MBX_DIR` 指向该目录。调试包会按文件摘要导入本轮的 prism.mbx 或 separation.mbx，运行后恢复原有插件目录。测试机需要支持人声分离模型所用的 OpenCL。主机安装 Python 3、FFmpeg、libx264 和 espeak-ng。

在仓库根目录执行下列命令。先记录设备原有方向和旋转策略，测试后恢复原值。脚本要求一个全新的输出目录。

```bash
export ANDROID_SERIAL="已连接的设备序列号"
adb shell wm user-rotation
adb shell wm user-rotation lock 1
export LIM_TEST_OUT="artifacts/lim-migration/tablet-$(date +%s)"
tests/tablet/run.sh accept community links gestures modes lifecycle fallback prism vocals
```

`run.sh` 在本地用测试图、合成语音和粉红噪声生成 72 秒的 H.264 / AAC 样片。它对每组分别暂存并在退出时恢复测试包的数据库、媒体文件和偏好，保留常规包的登录状态。第一次启用插件会通过面板里的确认按钮。一组执行中断时，先检查测试包私有目录 `files/.lim-tablet-original` 和 `files/.lim-tablet-scratch`。前者存放原有数据，后者只用于回收本轮生成的数据。脚本遇到未恢复的目录会停止。若宿主机异常中止，确认上一轮进程已结束，且原有数据仍在 .lim-tablet-original 内、有 ready 标记、没有 .lim-tablet-scratch，可执行 `tests/tablet/run.sh restore` 恢复。该命令将移除本轮测试产生的临时数据。没有 ready 标记或已有 scratch 时保持现场，切勿直接清除应用数据。

| 参数 | 核验范围 |
| --- | --- |
| navigation | 360 dpi 平板横竖屏按住滑选、反向拖动、越界取消、连续点按、收紧后跨页切换，核对节点、透镜位置和五个按钮的实际命中范围 |
| home-refresh | 360 dpi 平板上重复点首页、从列表中间回顶、短拉、拉过阈值后回推取消、松手刷新，逐次核对推荐批次和滚动位置 |
| gallery | 从评论打开看图，检查滑动切图、双击缩放、双指放大后留一指拖动时倍率和页码不变、关闭后恢复滚动位置。该组使用 JDK、Android SDK 35 和 Build Tools 35.0.0 临时编译触摸驱动，测试后自动清理。 |
| search-ime | 横屏使用系统软键盘。打开搜索、输入联想、提交、查看历史和收起键盘时，核对可用高度及首列封面在搜索背景中是否仍可见。请使用停靠在屏幕底部的软键盘。 |
| accept | 主题、设置、导航、滚动、键盘焦点、搜索、榜单、空间、动态、消息、收藏、历史、播放、分 P、字幕、下载和回放、直播样片、游客与模拟扫码恢复 |
| community | 本人空间、关注分组、合集和系列、动态正文、多图浏览、缩放、编辑回复后取消 |
| links | 时长筛选、无结果提示、BV 号预览、同一分 P 链接带时间、无时间与显式从头播放 |
| gestures | 实际长按倍速与松手、横滑进度、竖滑音量、全屏进退 |
| modes | 连点切页、暂停听视频与恢复、换画质、定时、队列编辑和取消 |
| lifecycle | 旋转、应用切后台、指定 MediaSession 暂停和继续、恢复画面 |
| fallback | 无封面时进入详情、恢复列表、关闭迷你播放器 |
| prism | 滑杆、预设、取消和重试、关面板后完成任务、PCM 写入量 |
| vocals | 首窗、伴奏、原唱直通、只人声、跳播废弃旧窗、连续混音与缓存轮换 |

各组生成操作记录 `events.jsonl`、检查点截图和日志。多次进入同一个检查点会记录多次状态，截图保留最后一次。未通过时检查该组日志最后一个条件及当时的可点击项。直播各房间和清晰度都使用同一份样片，测试覆盖切换逻辑，不能衡量 CDN、网络波动或真实直播延时。音频断言检查播放通道中的处理结果，不能衡量分离听感。

如已按[文字编辑测试说明](../ime-probe/README.md)安装独立的输入测试 APK，可以把 `ime` 加到命令末尾。这个可选组也会暂存并恢复测试包的数据。完成后可移除输入测试 APK。出现同名媒体会话时，lifecycle 使用同一探针里的 FixtureTransport，只控制唯一匹配 fixtures 包名的会话。另见[帧时序采集](../README.md)。帧率采集宜单独执行，截图和查询界面树会扰动时序。

## 暂停玻璃和直播插帧

[frame_probe.py](frame_probe.py) 只启动 [MBX Lab 仪器测试](../../shells/android/app/src/frameTest/java/com/miaobili/lim/MbxFrameProbe.java)。它在独立虚拟显示上播放静音测试图，使用真正的 Media3、逐帧服务、插帧包和 EGL 输出。无需触碰前台页面或账户。测试包名为 `com.miaobili.lim.mbxlab.fixtures`，安装前通过 `ANDROID_SERIAL` 选定设备。

在仓库根目录 运行，要求本机有 FFmpeg、libx264、Android 工具链和可用的 ADB 反向端口转发。使用已有插帧包时可把它复制到下方的 `plugins/` 目录，跳过打包命令。

```bash
work=$(mktemp -d)
extensions/examples/interpolation/build-mbx.sh "$work/plugins/interpolation.mbx"
for spec in '864x480:rate=30000/1001' '1920x1080:rate=24'; do
    ffmpeg -nostdin -loglevel error -f lavfi -i "testsrc2=size=$spec" \
        -f lavfi -i anullsrc=r=48000:cl=stereo -t 10 -c:v libx264 -preset ultrafast \
        -threads 3 -c:a aac -movflags +faststart "$work/${spec%:*}.mp4"
done
./shells/android/build-android.sh fixtures
LIM_EXTRA_MBX_DIR="$work/plugins" LIM_FIXTURE_MEDIA="$work/864x480.mp4" \
    LIM_LAB_HD_MEDIA="$work/1920x1080.mp4" ORG_GRADLE_PROJECT_limVerifyRelease=true \
    extensions/mbx/build-lab.sh
adb install -r shells/android/app/build/outputs/apk/mbxlab/app-mbxlab.apk
python3 -B tests/tablet/frame_probe.py
python3 -B tests/tablet/frame_probe.py --live 90
python3 -B tests/tablet/frame_probe.py --live 80 --stream flv
```

无参数时比较玻璃取样和独立读取的视频中心，含缩放镜像、暂停关闭插件和恢复直出。直播模式通过临时回环地址分别提供滚动 HLS 或无固定长度的 HTTP-FLV。每五秒检查插帧计数，结束时移除该次反向转发。输出 `PASS` 后再核对 `late`、`errors` 和 `decoderResets`。测试范围及局限见[实测结果](../../docs/architecture/lim-mbx-2.md#022-直播与暂停玻璃)。

## 连续操作的火焰图

启用 [LIM 帧追踪](../README.md) 后，按 PID 和 `MiaoBiliLIM` 标签采集单次前台会话。将下例的文件名替换为本地采集文件。每次抬指开启一组数据，图中可选某次操作的首帧或耗时最长的一帧。若只需要最后两个操作，可以给转换命令加 `--last 2 --labels search home`。

```bash
python3 -B tests/tablet/touch_trace.py session.log -o session.json
python3 -B lim/tools/flame.py session.json -o session.html --folded session.folded
```

耗时是回调内的墙钟时间。父节点包含子节点，不能将两者相加。GPU 提交可能包含驱动等待，实际呈现时间另看 SurfaceFlinger。丢失输入标记的日志不能推算手指到显示的延迟。
