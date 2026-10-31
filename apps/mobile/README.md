# Android 宿主

Flutter 加载共享 Vue 页面，应用请求经 Dart FFI 进入 Rust NativeHost。音视频在独立 `:media` 进程运行，AAudio 输出音频，MediaCodec／ImageReader／AHardwareBuffer 进入通用处理图，最终通过 GPU 呈现在原生 SurfaceView。

主应用构建只包含通用宿主和媒体内核。插件包通过系统文件选择器导入，原生依赖保存在插件版本目录；不安装额外 APK。分离模型、MNN／ORT 和转换器由独立插件构建、发布与管理。

`AppHostService` 保留通用 NativeHost，媒体 Service 管理系统媒体会话、音频焦点、后台执行和实际活动所需的唤醒。任务检查点归插件所有；UI 释放不隐式取消独立任务。暂停、缓冲与焦点恢复服从最新播放意图。

## 构建

需要 Flutter、Android SDK、NDK 和 Rust Android target。脚本默认 NDK 27.0.12077973，可用 `ANDROID_NDK_HOME` 指定。首期应用 ABI 为 arm64-v8a，Native 库按 16 KiB 页面链接。

先构建共享 Web 产物，再准备 Flutter 资源：

```bash
npm --prefix ../web run build
./tool/prepare-web-assets.sh
flutter build apk --profile --target-platform android-arm64
```

Gradle 调用 `tool/build-rust-android.sh`，生成锁定版本 libav 及两个 Rust 动态库，打包目录为 `build/app/generated/native-libs/`。不复用旧 `src/main/jniLibs/` 中遗留的专用推理或 FFmpeg 可执行文件。

发行签名通过 `MIAOBB_ANDROID_STORE_FILE`、`MIAOBB_ANDROID_STORE_PASSWORD`、`MIAOBB_ANDROID_KEY_ALIAS` 和 `MIAOBB_ANDROID_KEY_PASSWORD` 提供，然后执行 `tool/build-release.sh`。正式构建禁止 fixture feature，release 默认关闭 WebView 调试。

## 回归

```bash
flutter analyze
./tool/test.sh
./tool/build-fixture-apk.sh
```

Fixture APK 也使用真实 arm64 媒体内核，但数据源独立于正式账号。可将确定性 A/V 样本置于 fixture 数据目录的 `fixture-media.mp4`，供真实 Surface／AAudio 回归。真实网络与推理性能使用生产数据源及独立平台插件。

设备操作必须显式传入目标 serial，不自动选择第一台 ADB 设备。当前指定设备为 `adb-e9073cd6-n7orx0._adb-tls-connect._tcp`。最终必须验证应用 UID 下的播放、GPU、控制、前后台与系统媒体操作；ADB shell 原生探针不能替代应用验收。当前未完成项见 [实施状态](../../docs/plugin-pipeline/execution-status.md)。
