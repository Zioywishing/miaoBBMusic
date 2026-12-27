# 银幕色调

一个自带 ARM64 原生库的 `video.matrix` 示例。宿主根据清单显示滤镜强度和冷暖色调。强度为零时保留原色。强度为 1、冷暖为 0.5 时输出灰度画面。

## 构建与试用

在仓库根目录运行。可在目标文件名后追加 `--key 私钥路径` 签署发布包，详见 [MBX 打包说明](../../mbx/pack.md)。

```sh
export ANDROID_NDK_HOME="$HOME/Android/Sdk/ndk/28.2.13676358"
apps/lim/extensions/examples/video/build-mbx.sh /tmp/silver.mbx
python3 -B apps/lim/extensions/mbx/pack.py verify /tmp/silver.mbx
python3 -B apps/lim/extensions/examples/video/test.py
```

在已接入 MBX 的 Android 宿主中通过系统文件选择器导入。请仅启用可信作者的原生包。用自制彩条视频验证灰度、冷暖和原画切换。调色作用于视频层，独立绘制的字幕和播放器控件不受影响。

## 两条验证路径

播放时，工作进程在参数变化时调用 [mbx_query("video.matrix", 2, env)](mb_video.h) 计算 4×5 的 RGBA 矩阵。宿主验证矩阵并以 `ColorMatrixColorFilter` 应用于 `TextureView` 的硬件合成层。没有逐帧取回解码像素，也不替换 Media3 的 Surface。解绑、超时、错误和停用都会移除调色。服务退出后需要手动重新启用或调整参数才能重试。

首次准备时，宿主还会尝试分配两个 16×16 的 RGBA8888 硬件缓冲，填充合成校准图并通过 Binder 传递句柄。工作进程调用插件的 `frame` 回调处理到独立输出缓冲。宿主逐像素验证输入未被更改以及输出符合矩阵，成功后显示“硬件缓冲校验通过”。分配条件不满足时仍可使用硬件层调色。该探针只涵盖合成数据的跨进程传递，真实播放帧仍由播放器和 Android 合成器处理。

离线测试用 C++ 对照独立公式检查 12,288 个颜色分量、行跨度、透明度、原色和过期帧，使用 NDK 交叉编译 JNI 桥与插件，再用 JVM 平台替身检查延迟回调、超时恢复、画面切换与断连。硬件缓冲分配和设备合成效果仍需在目标平板上验证。
