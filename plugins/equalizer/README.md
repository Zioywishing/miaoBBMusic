# 均衡器与声场 (`org.miaobb.equalizer`)

MiaoMusic 通用音频处理插件（`.mbplugin`, Manifest v2, SDK `^1.1.0`）。

## 核心能力

- **10 段参量均衡器**：`31 / 62 / 125 / 250 / 500 / 1k / 2k / 4k / 8k / 16k Hz`（`-12 .. +12 dB`，`Q = 1.4`，Audio EQ Cookbook Direct Form II Transposed 浮点立体声双二阶滤波器，平坦频段零开销跳过）。
- **低音增强**：`85 Hz` 低架滤波器（`S = 1.0`，`0 .. +9 dB`）。
- **M/S 立体声场扩展**：`0%`（单声道）到 `100%`（位精确原声）再到 `200%`（2× 侧信号宽声场）。
- **防削波软限幅器**：`-1 dBFS`（`0.89125`）`C1` 连续平滑拐点限幅，叠加大幅增益依然严格位于 `[-1, 1]` 内。
- **零爆音与位精确直通**：禁用或全平坦时零分配原样直通；切歌与 Seek 自动清零滤波器延迟寄存器；参数实时拖拽采用 `64` 采样平滑交叉淡化。
- **多插件自动串联**：声明 `order: { stage: 300 }` 与 `blockFrames: 4096`，由播放管线 `planner.ts` 自动排在 `org.miaobb.separation`（`stage: 200`）之后，在 `1920` 帧实时尾段执行，调参无需重新运行人声分离。

## 构建与校验

```bash
node tool/plugin-pipeline/build-web-plugins.mjs --only=equalizer
node tool/plugin-pipeline/check-equalizer.mjs
```

构建产物：`target/plugins/web/org.miaobb.equalizer-1.0.0-web.mbplugin`。
