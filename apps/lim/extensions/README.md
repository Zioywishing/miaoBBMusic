# MiaoBili LIM 插件 · MBX 2

日常版和两个 Android 测试变体共用一套加载器。LIM 0.2.0 的默认安装包不含插件。导入和启用是两次独立操作。旧 MBX 1、独立插件 APK 和旧网页插件不会加载。

[开发接口与复测步骤](mbx/README.md) · [架构与验证范围](../../../docs/architecture/lim-mbx-2.md) · [历史实测](mbx/VERIFICATION.md)

## 在平板上使用

1. 在「设置 → 音效与插件」导入本地 `.mbx`，核对名称和来源，确认安装。开发包允许无签名。启用的脚本可以联网和控制播放，原生代码还可以读写应用私有数据。只启用自己信任的插件。
2. 打开「视频插帧」并启用，然后播放 SDR 视频。LIM 0.2.2 起，点播和直播共用同一开关。详情显示插件上报的路径、目标帧率和已插入帧数。拖动、倍速变化和切换线路会重建历史。不适用的视频继续原画播放。
3. 人声分离需另行导入 `separation.mbx`。首次启用时下载或导入对应 ONNX 模型。本机转换完毕后可离线使用。可切换伴奏、原唱、只人声和手动混音。
4. 移调、均衡器、动态、混响和增益各自独立。导入需要的[音效包](examples/effects/README.md)，在详情里启用、选择预设和调整顺序。分轨需要的音效可以只安装，避免在主链重复处理。
5. 更新可立即切换，也可在本次播放结束后执行。新版需重新确认。支持恢复上版、停用、删除。卸载主程序会清除其私有副本与缓存。

## 在桌面上试用

以 `--import-mbx /路径/metrics.mbx` 启动 LIM 或使用插件管理页。启用「信号分析服务」后导入并启用 `meter.mbx`，点击「测量测试信号」。返回值应显示峰值 0.75 和播放位置。桌面端支持脚本、面板、原生服务和 libmpv 音效，Android 专用媒体组件需要对应的播放器适配。

## 给插件作者

独立 SDK 解压后在含 `package.json` 的目录执行 `bun install`，命令去掉 `apps/lim/` 前缀。先读 [MBX 接口与实机测试](mbx/README.md) 和 [打包、更新与签名](mbx/pack.md)。仓库根目录执行下面两行即可得到第一个插件。

```sh
python3 -B apps/lim/extensions/mbx/pack.py apps/lim/extensions/examples/rewind /tmp/rewind.mbx
python3 -B apps/lim/extensions/mbx/pack.py verify /tmp/rewind.mbx
```

| 示例 | 可复用的入口 |
| --- | --- |
| [音效](examples/effects/README.md) | Android DEX、libmpv 滤镜、自定义参数与预设、可保存的处理链 |
| [视频插帧](examples/interpolation/README.md) | 真实解码帧、高通运动估计、通用块匹配及插件自主调节 |
| [跨端服务](examples/services/provider/main.ts) 与[调用者](examples/services/client/main.ts) | 版本化调用、事件广播、跨平台原生模块 |
| [回退 10 秒](examples/rewind/main.ts) | 纯 TypeScript 按钮，读取点按瞬间的播放进度和播放代号 |
| [练习标注](examples/rewind/demo/main.ts) | 生成可取消的 VTT、用系统选择器导入导出、临时字幕、插件私有计数 |
| [棱镜](examples/prism/mbx.cpp) | 原生短块音效、并发测量任务、[LIM 面板](examples/prism/panel.ts) |
| [人声分离](examples/separation/mbx.cpp) | MNN、OpenCL FP32、离线模型、长窗推理、缓存和播放混音 |
| [中置与侧声道](examples/prism/fixtures/dual.cpp) | 具名端口、一个输入和两个独立输出 |
| [独立任务](examples/prism/fixtures/task.cpp) | 仅使用原生任务和宿主默认控件 |
| [银幕色调](examples/video/README.md) | 播放器视频层的硬件调色和独立硬件缓冲校验 |

[控制器类型](sdk/controller.ts) · [面板 SDK](sdk/panel.ts) · [音频 C ABI](mbx/mb_plugin.h) · [视频 C ABI](examples/video/mb_video.h) · [架构和验收计划](../../../docs/architecture/lim-player-plugins.md) · [历史独立 APK 方案](legacy-apk.md)
