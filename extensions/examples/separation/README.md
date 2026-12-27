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
- 在仓库根目录执行 `extensions/examples/separation/build-mbx.sh /tmp/separation.mbx`。本地需提供现有 MNN、`libMNNConvertDeps.so`、对应的转换头文件和许可。构建读取 [模型清单](models.json)，可用 `FAST_CATALOG` 和 `MNN_CONVERTER_INCLUDE` 覆盖路径。构建过程不下载模型。该版本需要支持 `prepare_model` 的宿主，模型随独立插件的清单按需获取。

## 构建输入

从项目根目录执行以下命令。请设置 `ANDROID_NDK_HOME`。可用 `FAST_ASSETS` 指定包含 `libMNN.so`、`libMNNConvertDeps.so`、`libc++_shared.so` 和 `MNN.txt` 的目录，用 `MNN_INCLUDE`、`MNN_CONVERTER_INCLUDE` 指定匹配的头文件。模型许可随插件源码一起维护。

```sh
extensions/examples/separation/build-mbx.sh /tmp/separation.mbx
python3 -B extensions/mbx/pack.py verify /tmp/separation.mbx
```

数值回归使用独立的 CPU 测试程序和离线输入。在 `FAST_FIXTURES` 指定的目录放置 `dsp.wasm`、`UVR_MDXNET_KARA.onnx`、`kara.mnn`、`mnn-input.f32`、`mnn-reference.f32`，再运行 [verify.sh](tests/verify.sh)。这些输入仅供测试，打包时无需提供。
