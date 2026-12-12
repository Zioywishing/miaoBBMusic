# 升降调与音量均衡 (`org.miaobb.pitch`)

MiaoMusic 官方通用音频插件 #3，基于零依赖纯 CPU 立体声 WSOLA 重叠相加（Overlap-Add）引擎与滑动窗口响度均衡器，无需下载任何外部模型。

## 核心能力
- **实时保速升降调**：支持 `-12` 至 `+12` 半音与 `-50¢` 至 `+50¢` 精细调音，立体声同步相位搜索保持声像一致，播放时长与字幕完全同步。
- **智能音量均衡**：80 Hz 高通侧链能量检测、`-48 dBFS` 静音门限防底噪抬升、快攻慢放平滑追踪目标响度（`-14 / -16 / -18 LUFS`）。
- **防削波软限幅**：`-1 dBFS` C1 连续 `tanh` 软限幅保护，确保输出严格在 `[-1.0, +1.0]` 内。
- **多插件自由串联**：声明 `order: { stage: 250 }`，自动与 `org.miaobb.separation (200)` 和 `org.miaobb.equalizer (300)` 无缝串联。

## 构建与自检
```bash
node tool/plugin-pipeline/build-web-plugins.mjs --only=pitch
node tool/plugin-pipeline/check-pitch-plugin.mjs
```
