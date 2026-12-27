# MiaoBili 播放器插件

Android 日常版、标准测试版和 MBX 实验版共用同一套插件运行时。用户只安装 MiaoBili。随包提供的「人声分离」和作者发布的 `.mbx` 都由应用管理，第三方升级无需重装主程序。

[平板验收记录与性能数据](mbx/VERIFICATION.md) · [开发接口与复测步骤](mbx/README.md)

## 在平板上使用

1. 打开点播视频，从播放器「更多 → 音效与音频插件 → 人声分离」进入。点「启用」并核对来源。
2. 第一次启用时下载所选模型，也可先导入本地 ONNX。完成转换后支持离线使用。准备模型时会提前解码音轨。这段时间继续播原音。「已分离」表示有可用窗口，「已改变」表示播放队列内确实有采样被替换。
3. 选「伴奏」「原唱」「只人声」或「手动」。原唱用于对照，手动模式下可以分别拖动两轨音量。展开「分轨效果」可选人声空间、升调或伴奏增强，管理菜单可粘贴场景、保存、恢复和删除。
4. 安装作者的独立功能时，到「设置 → 音效与插件」导入本地 `.mbx`。预览来源、版本和签名，确认后再启用。外部插件可删除，内置插件可停用，内置插件的外部更新可以移除。
5. 更新可立即切换。播放中也可选「本次播放结束后更新」，结束、关闭或切歌时执行，切换到后台仍可播放。彻底退出当前应用会取消预约。新版需重新确认，启动检查失败时可恢复旧版。

**信任提示**　原生代码有自己的工作进程，和主应用共享 Android UID，能访问应用私有数据。请只启用可信来源。卸载主应用会移除它管理的插件、私有安装副本和缓存。原始下载文件、用户主动导出的内容和过去独立安装的 APK 由系统另行管理。新版不发现、不绑定旧 APK，也不执行旧网页插件。

## 给插件作者

先读 [MBX 接口与实机测试](mbx/README.md) 和 [打包、更新与签名](mbx/pack.md)。仓库根目录执行下面两行即可得到第一个插件。

```sh
python3 -B apps/lim/extensions/mbx/pack.py apps/lim/extensions/examples/rewind /tmp/rewind.mbx
python3 -B apps/lim/extensions/mbx/pack.py verify /tmp/rewind.mbx
```

| 示例 | 可复用的入口 |
| --- | --- |
| [回退 10 秒](examples/rewind/main.ts) | 纯 TypeScript 按钮，读取点按瞬间的播放进度和播放代号 |
| [练习标注](examples/rewind/demo/main.ts) | 生成可取消的 VTT、用系统选择器导入导出、临时字幕、插件私有计数 |
| [棱镜](examples/prism/mbx.cpp) | 原生短块音效、并发测量任务、[LIM 面板](examples/prism/panel.ts) |
| [人声分离](examples/separation/mbx.cpp) | MNN、OpenCL FP32、离线模型、长窗推理、缓存和播放混音 |
| [中置与侧声道](examples/prism/fixtures/dual.cpp) | 具名端口、一个输入和两个独立输出 |
| [独立任务](examples/prism/fixtures/task.cpp) | 仅使用原生任务和宿主默认控件 |
| [银幕色调](examples/video/README.md) | 播放器视频层的硬件调色和独立硬件缓冲校验 |

[控制器类型](sdk/controller.ts) · [面板 SDK](sdk/panel.ts) · [音频 C ABI](mbx/mb_plugin.h) · [视频 C ABI](examples/video/mb_video.h) · [架构和验收计划](../../../docs/architecture/lim-player-plugins.md) · [历史独立 APK 方案](legacy-apk.md)
