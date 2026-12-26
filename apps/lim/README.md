# MiaoBili LIM

这个客户端从 LIM 的 `template/ts-signals` 分支起步，和原有 Vue 客户端共享 NativeHost。普通构建使用真实数据源。只有显式选择 `fixtures` 的测试包才使用隔离数据库和合成视频。测试包与常规包可并存，均不继承原客户端登录状态。

## 在平板上运行

[Android 构建说明](android/README.md)列出了工具版本、签名、各变体包名和输出目录。在仓库根目录执行以下命令可安装使用优化后 Rust 动态库的调试签名包。

```sh
cd apps/lim
bun install --frozen-lockfile
LIM_OPTIMIZED=1 ./build-android.sh debug
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
adb shell am start -n com.miaobili.lim/com.miaobili.lim.MainActivity
```

## 代码分工

| 位置 | 职责 |
| --- | --- |
| [app/main.ts](app/main.ts)、[app/shell.ts](app/shell.ts) | 在 QuickJS 上挂载 Signals 根节点。根据主题、视口和路由计算页面及导航层，控制新旧页面叠放、封面形变和全屏伸缩。 |
| [src/script.rs](src/script.rs)、[src/scene.rs](src/scene.rs)、[src/ui.rs](src/ui.rs) | 把 TS 层与 LIM 视口连接，在页面节点下挂载 Rust 控件。维护可复用的图片槽、滚动区域、命中测试、文本和绘制。 |
| [src/app](src/app)、[src/catalog](src/catalog)、[src/library](src/library) | 路由、编辑和手势、播放与队列状态、异步结果校验、数据查询与写入。首页、搜索、详情、设置等具体页面主要由 Rust 绘制。 |
| [android](android)、[src/android.rs](src/android.rs) | Activity、JNI、原生文本编辑、系统文件选择器、屏幕旋转、EGL 和 Media3。 |
| [lim](lim)、[vendor/lim](../../vendor/lim) | 随库固定的 Signals 发行版与对应的 Rust 核心、绑定、插件源码。来源与本地改动见[版本说明](../../vendor/lim/README.md)。 |

### 插件与输入

- `lim-input` 归一化触摸、键盘和输入法事件。`lim-input-router` 根据命中路径分派事件，`lim-gestures` 仲裁点击、长按、水平和垂直拖动。`lim-scroll` 管理惯性和嵌套滚轮余量。
- [LimEditText](../../vendor/lim/plugins/platform/lim-input/android/README.md) 直接覆盖文本内容区。系统绘制文字、光标和选区手柄。LIM 保留边框、图标、按钮和页面逻辑。每个编辑会话有独立 ID。旋转和软键盘改变视口时保留同一 Editable，旧会话的迟到消息会被丢弃。
- [ime.rs](src/app/ime.rs) 把有方向的 UTF-16 选区和组词范围交给 `lim-text-input`。单行过滤等修正按 `sync_to_ime` 回写。仅移动光标不重建整页，组词完成后再请求搜索建议。
- `lim-host` 合并后台任务的唤醒信号。`lim-clipboard` 接 Android 系统剪贴板，输入框粘贴仍由系统菜单处理。`lim-text` 和 `lim-image` 负责正文和图片。
- Media3 负责分离音视频合流、直播、后台播放和播放时钟。当前 LIM Android 编解码适配器仍需宿主运行解码指令，倍速和 PCM 读取未完整实现。客户端保留 Media3，避免影响这些功能。

## 应用插件

MiaoBili 的应用插件用于扩展播放器和其他产品功能。上面的 LIM 框架插件负责输入、绘制、滚动等通用能力。应用插件的安装、授权、版本和播放策略由 MiaoBili 管理，框架核心不识别具体音效和业务插件。

新版应用插件使用 LIM 原生界面和独立的执行接口。迁移验收关注用户能否完成相应操作。旧版 HTML 面板、浏览器运行环境、Web SDK 和 `manifestVersion 2` 包的兼容性不在目标内。人声分离、多路混音、预设和后台任务等功能仍在目标内。

当前测试版沿用旧安装记录校验，按插件 ID 选择均衡、动态、混响与移调四个内置实现。这里记录的是过渡实现。新版需要验证一个主程序从未见过的音效能否提供自己的界面和处理逻辑，以及在面板关闭、切换分 P 或停用时能否正确管理处理状态。

## 验证

```sh
bun run typecheck
bun test app/shell.test.ts
cargo +1.95.0 test --locked --features fixtures
npm --prefix ../web run check:ui-rules
```

[平板输入回归](tools/ime-probe/README.md)使用单独的测试 APK。转场测试见[性能工具](tools/README.md)。对比时分开记录手指抬起、首个应用提交、系统实际呈现和播放器首帧。应分别看首次打开和再次打开，网络和解码时间会影响后者的首帧指标。

## 迁移边界

- 当前实现了原生页面、播放控制、字幕和弹幕、队列、文件导入导出与插件管理。部分表单、选择器和菜单的交互仍与 Vue 有差异。登录、云端写入、后台恢复及不同厂商输入法仍需更多实机覆盖。
- 场景按可执行节点恢复。自定义处理图和人声分离尚未完成。当前测试版安装成功的插件包可能缺少对应的原生执行能力。
- 默认使用透明 GPU 图层叠加视频。位图回退路径在高分辨率平板上仍有整帧回放成本。长列表按可见范围挂载，首次遇到的可变高度文本仍需测量。
