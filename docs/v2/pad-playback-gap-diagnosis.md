> 历史方案：当前 Web 流水线以 [plugin-pipeline](../plugin-pipeline/README.md) 为准，本文不再作为实现或验收约束。

# Pad 当前播放卡住的诊断

2026-10-31，目标 Pad 为 M2105K81AC，ADB transport 3。本次直接检查用户当时正在打开的吴青峰 / 孙燕姿《醉鬼阿Q》MV（BV1ZY4y1T7mc），没有用以前通过的歌曲替代当前故障。

## 结论

GPU 推理正常。当前卡在 0 秒是播放器的启动缓冲判断错误；另有分离状态文案把“音轨已接入”表述成“正在播放伴奏”，导致状态看起来互相矛盾。

现场状态：

- 已安装并运行 OpenCL 版；Native 返回 `MNN OpenCL GPU / accelerated:true`。当前视频的 GPU 分离任务后来正常完成，无任务错误。
- 原声 video 为 `readyState=4`、`paused=true`、`currentTime=0`；浏览器已有连续缓冲 `[0.043,30.073]` 秒，播放器却一直显示加载。
- 视频和音频资源均已 finalized，排除了“当前视频仍未下载完成”的解释。设备 Thermal Status 为 0；检查到的 crash 日志没有本应用崩溃。
- Native 视频覆盖范围之间有七处 1 ms 时间戳缝隙，首段是 `[3870,454230] / 90000`，即 `[0.043,5.047]` 秒，下一段从 `454320/90000 = 5.048` 秒开始。

## 原因与修复

原 `coverageEnd()` 只取包含当前位置的单个区间，认为连续缓冲只有 `5.004` 秒；`readyToStart()` 要求至少 `6` 秒。即使文件全部下载完，首次区间也不会变长，因此一直不定位、不调用播放，启动阶段还未进入时钟停滞检查。

`coverageEnd()` 现在仅在播放准备判断中跨越最多 2 ms 的微小时间戳缝隙；不改媒体字节、不改时间戳、不改 GPU 模型，不合并 Native 原始覆盖数据。较大的缺口继续等待。分离侧栏在视频缓冲或暂停时显示“伴奏已接入”，不声称当前正在播放。

## 验证

- 用现场原始时间戳建立回归测试：修改前无法调用 seek / play，修改后能从 0.043 秒开始播放。
- 额外验证 10 ms 较大缺口不会放行；验证缓冲时不显示“正在播放伴奏”。前端共 114 项测试通过，类型 / 架构 / UI 规则及生产构建通过。
- 修复 APK 已实际安装到同一 Pad；重新打开同一视频，约 5.14 秒内观测到视频已前进到 2 秒以上。开启分离后，伴奏输出 RMS 非零；从 7.56 秒连续前进至 20.33 秒，期间 pause / waiting / emptied / error 均为零。
- 后续现场检查视频已前进到 75.23 秒，`paused=false`、无加载提示；Native 数据仍保留同样的 1 ms 缝隙和 5.004 秒首段，证实不是通过更换视频或改变媒体资源绕过故障。

证据：`artifacts/pad-status-audit/current-state.json`、`playback-state.json`、`actual-media-snapshot.json`、`root-cause.json`、`after-fix.json`、`after-fix-current.json`。最终实机报告包含安装包源码标识，和本次构建一致。
