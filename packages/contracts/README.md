# 应用与插件协议

`miaobb/v1/hybrid.proto` 是应用 DTO／信封的唯一字段来源。Rust 在构建时生成；`tool/generate-core-contracts.py` 使用 protoc descriptor 生成供界面导入的 `src/generated/hybrid.ts`，同时生成 Dart 类型。`src/core-methods.ts` 维护方法名映射，原生会话／处理图和插件管理分别由 `src/native-player.ts`、`src/plugin-methods.ts` 补充，`src/app-methods.ts` 汇总。

```bash
python3 -m pip install -r tool/requirements-core-contracts.txt
python3 tool/generate-core-contracts.py
```

以上命令从仓库根目录执行。工具固定 libprotoc 31.1、Dart protoc_plugin 25.0.0 和 Python protobuf 版本；`--check` 比较产物，不修改文件。JSON DTO 的字符串平台／状态与可选消息 null 语义保持不变，不混用 protobuf 二进制枚举。

原生插件 ABI、Schema 与应用信息 SDK 位于 `packages/plugin-contracts`、`packages/plugin-sdk`。公开 TS 插件接口见 `packages/plugin-contracts/src/host.ts`。插件不导入应用内部 Vue、Pinia 或 Rust 模块。

旧 MSE／分离 V2 协议已退出运行时；历史源位于 `docs/v2/retired-contracts`，不编入当前协议。集中生成／构建与设备验证的状态见 `docs/plugin-pipeline/execution-status.md`。
