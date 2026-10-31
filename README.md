# miaoBBMusic

Bilibili 音视频客户端，共享 Vue 界面由 Electron／Flutter 加载。Rust 宿主提供账号、收藏、源读取、设置和插件管理；独立媒体工作进程负责原生音视频流水线及输出。

最新方案、统一缓冲规则和验收范围见 [插件与流水线文档](docs/plugin-pipeline/README.md)。当前仍在实施，源码进展与未验证项见 [实施状态](docs/plugin-pipeline/execution-status.md)，历史 V2 性能报告不能作为新内核的验收结果。

人声分离通过独立 `.mbplugin` 安装，拥有自己的模型、推理依赖、任务、规则和缓存。播放器提供插件列表、二级面板及处理图；本体不打包分离引擎。Android 插件直接导入主应用，不安装额外 APK。

## 开发

首期目标为 Linux x64 与 Android arm64。需要 Node.js、Rust、Linux EGL/GLES/GBM/libva 开发依赖；Android 另需 Flutter、Android SDK 和 NDK。依赖版本以锁文件和构建脚本为准。

```bash
npm --prefix apps/web ci
npm --prefix apps/desktop ci
npm run build:media
npm run dev
```

媒体内核链接仓库锁定的 libav 库。播放不通过 FFmpeg 子进程、MSE 或重新编码传递原始媒体。`MIAOBB_NATIVE_PROFILE=debug` 可切换原生调试构建。

独立示例与分离插件的构建入口：

```bash
python3 tool/plugin-pipeline/build-examples.py linux-x64
python3 plugins/separation/tool/build.py linux-x64
# Android 将平台参数改为 android-arm64
```

输出包通过应用的插件管理页导入。GitHub 订阅使用已构建的 Releases 产物，不在用户设备编译源码。

## 集中验证

按当前执行要求，代码接入和清理完成后统一生成协议、构建、检查与回归：

```bash
python3 tool/generate-core-contracts.py
npm run test:web
npm run build:web
cargo test --workspace --exclude miaobb-separation-gpu --exclude miaobb-separation-plugin
node --test apps/desktop/test/native-sidecar.test.mjs
```

原生构建需先生成两端媒体工具链。Android 构建和文件导入／后台说明见 [移动端文档](apps/mobile/README.md)。真实应用验收须明确选择 ADB serial，覆盖无插件、多插件、分离、缓冲、操作竞态和后台，并记录源码、应用及插件产物标识。
