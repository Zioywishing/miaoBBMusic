# miaoBBMusic Web UI

Vue + Vite 实现的跨端 SPA，由 Electron 与 Flutter Native 宿主加载。

## 已覆盖

- Bilibili 登录、搜索与自动分页、视频详情、播放器、本地多级收藏、模型管理、设置。
- 桌面侧边栏、移动底部导航和常驻 Mini Player。
- 原声/伴奏切换、真实模型下载和分片人声分离进度。
- 页面组件只渲染与转发交互；逻辑位于 hooks，共享状态位于 Pinia stores。
- 生产环境的全部业务 I/O 都经统一 Hybrid DTO 调用 Native；前端不直连公网、不持久化用户数据或音乐缓存。
- Mock transport 只存在于 `test-support`，不会编入生产构建。

移动布局以 `750px = 100rem` 为固定换算基准，所有元素（含字体）使用 `rem`；桌面布局使用 `px`。架构和 UI 规则由构建脚本强制检查。

## 本地运行

```bash
npm install
npm run dev
```

生产构建：

```bash
npm run build
```
