# Web 音视频流水线与插件

本目录是当前方案。2026-10-31 按用户决策，解码、处理图、插件执行、音频输出和视频显示统一迁到 Web；不再实施平台原生插件。旧原生实现保存在 Git 提交 `21ec36f`，不作为当前架构约束。

- [技术设计](technical-design.md)
- [插件公共接口](public-api.md)
- [缓冲和错误](buffering-and-errors.md)
- [实施范围](implementation-plan.md)
- [验收要求](acceptance-plan.md)
- [实际执行状态](execution-status.md)

2026-11-01 本轮四项一起交付：P0 Fast/FP32 性能、插件自动设计图（声明约束优先，未声明按启用顺序，允许简单列表调整）、独立设置/播放二级页、现有 UI 风格统一。全部代码和清理完成后才允许集中测试；当前证据与阶段以执行状态为准。

本轮性能来源、内核/调度修改和冷热分开结果见 [性能记录](performance.md)；当前 2.1.7 的产物与验收以 [执行状态](execution-status.md) 为准。
