# 共享 Web 界面

Vue + Vite 界面由 Electron／Flutter 宿主加载。根目录 `npm run dev` 启动完整桌面应用；本目录开发命令只启动界面服务，业务需要 Native 桥接。

搜索、收藏、详情、登录、设置与插件管理采用共用页面结构。播放器展示原生会话快照并发送控制命令，插件列表进入各自独立面板。处理图支持多实例、串联和显式端口连接。分离模型、任务和业务 UI 随独立插件发布。

桌面最终原始视频通过共享纹理进入 compositor sink；Android 使用原生 SurfaceView，WebView 仅覆盖控制界面。Vue 不解码、不重新编码原始帧，也不维护第二套播放时钟。

页面局部状态由组件管理，共享状态使用 Pinia，应用请求通过 `NativeServices` 和 transport。插件面板通过公开 MessagePort SDK 请求宿主，不导入应用私有 Vue／Pinia 模块。Mock transport 仅用于测试。

```bash
npm test
npm run build
```

构建包含依赖边界、UI 规则、TypeScript 和生产打包。当前集中构建／回归状态以 [实施状态](../../docs/plugin-pipeline/execution-status.md) 为准。
