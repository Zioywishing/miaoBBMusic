# Android 宿主

Flutter WebView 加载与桌面相同的 Web 应用；解码、音视频时钟、输出和插件均在 Web 实现。Rust FFI 只提供通用应用服务。Kotlin 只提供系统媒体通知/按键、文件选择器和全屏适配，不包含媒体工作进程或插件原生推理库。

Android 从启动到退出播放器都保持沉浸全屏，状态栏和导航栏默认隐藏；系统边缘手势可临时唤出，键盘收起或返回应用后恢复隐藏。播放器默认在详情页的封面区域内播放，全屏按钮才扩大播放器；退出后收回原封面区域。播放器展开状态与系统栏的隐藏状态相互独立。

内置 Web 资源在回环端口 39177 提供，保持插件 IndexedDB origin 稳定。本地插件通过系统文件选择器导入通用 `.mbplugin`，不安装额外 APK。

构建前运行 `npm --prefix apps/web run build` 并把 dist 同步到 `assets/web`；Flutter 构建自动编译通用 Rust 宿主。真实回归见 [验收要求](../../docs/plugin-pipeline/acceptance-plan.md)，测试期间保持 Pad 亮屏，不锁屏。
