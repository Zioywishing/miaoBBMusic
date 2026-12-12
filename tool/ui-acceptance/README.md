# 原生 UI 验收

`run.mjs` 运行真实 Electron / Android WebView 与原生宿主。数据源使用测试 fixture，媒体为本地 H.264/AAC 文件，插件导入当前构建的 `.mbplugin` 并执行真实效果；不代表线上 Bilibili 或正式签名安装包已经通过验收。

先构建当前 Web、带 `test-fixtures` 的原生宿主和当前插件包。将测试视频放在 `artifacts/ui-acceptance/2026-11-01/media/fixture-media.mp4`。

```bash
npm --prefix apps/web run build
cargo build -p miaobb-native-host --features test-fixtures
node tool/ui-acceptance/run.mjs --platform=desktop
```

桌面使用报告目录中的独立原生数据和 Electron profile。Android 必须使用带 `.uiacceptance` 后缀的独立包、独立服务端口和对应的 CDP 连接，不能连接日常安装的应用。构建示例（在 `apps/mobile`）：

```bash
bash tool/prepare-web-assets.sh
MIAOBB_MOBILE_TEST_FIXTURES=1 flutter build apk --debug --no-pub \
  --dart-define=MIAOBB_ENABLE_CDP=true \
  --dart-define=MIAOBB_WEB_PORT=39178 \
  --target test_support/main_fixture.dart --target-platform android-arm64 \
  --android-project-arg=miaobbUiAcceptanceSuffix=.uiacceptance
```

安装测试包，将视频和当前插件包分别放入该包的 `files/fixture-media.mp4`、`files/ui-acceptance.mbplugin`，启动后转发其 WebView 调试 socket。向 runner 提供明确的 `--serial`、`--package`、`--cdp`，可用 `--output` 指定报告目录。

验收覆盖命名、表单、真实播放、原生全屏及恢复、时间轴、插件控件与二级页、焦点和逐帧画面稳定性。`box-model.mjs` 在主文档和插件 iframe 检查元素及生成盒子的计算样式，发现任何非 `border-box` 即失败。Android 截图直接使用 CDP，避免截图工具修改分数像素视口而干扰稳定性采样。报告包含逐项结果、截图、侧栏逐帧数据和原生窗口状态。

源代码约束见 [UI 规范](../../docs/ui-guidelines.md)。浏览器四档尺寸回归使用 `node apps/mobile/cdp/check-player-sidebar.mjs`。
