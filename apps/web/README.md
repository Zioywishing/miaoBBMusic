# Web 应用

`src/playback` 实现统一 WebCodecs 解码、Worker 处理图、AudioWorklet 时钟和 Canvas 显示。`services` 连接通用宿主与 Web 播放器；页面/Store 不直接执行媒体 I/O。插件只通过 SDK 和原始帧接口工作。

`npm run build` 生成生产 Web 资源；`npm test` 运行单元测试。必须先完成本轮实现再集中验证。完整方案及验收入口见 [插件文档](../../docs/plugin-pipeline/README.md)。
