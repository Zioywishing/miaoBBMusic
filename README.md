<img src="assets/lim.svg" width="84" alt="LIM 三向" />

# LIM · TypeScript + Signals

一个可直接修改的跨端起点。点击首页的计数按钮，观察 TypeScript + Signals 如何驱动原生文本更新。VERRE 是另一个展示 LIM 可用性的示例，模板没有引用它的业务代码和资源目录。

## 启动

准备 Rust 2024 工具链、Git 和 just。macOS 需要 Xcode 命令行工具。安装 Bun。首次运行会按 `bun.lock` 安装依赖。

```sh
git clone --single-branch --branch template/ts-signals --recurse-submodules <LIM 仓库地址> my-app
cd my-app
just dev
```

从可信本地仓库克隆时，Git 默认限制本地子模块传输。可在上面的 `git clone` 命令中将 `git` 替换为 `git -c protocol.file.allow=always`，只对本次克隆生效。

| 命令 | 作用 |
| --- | --- |
| `just dev` | 启动 macOS Metal 窗口 |
| `just headless` | 离屏绘制一帧 |
| `just check` | 类型、格式、Lint、默认与裁剪配置的点击测试、Clippy 和 rustdoc |
| `just fmt` | 格式化应用脚本和 Rust |
| `just web` / `just serve` | 构建 WebGL 2 产物到 `shells/web/dist/`，后者用 Python 3 在本机 8080 端口预览 |
| `just apk` | 构建 ARM64 调试包到 `shells/android/app/build/outputs/apk/debug/` |

不用 just 时，先执行 `git submodule update --init` 和 `bun install --frozen-lockfile`，再运行 `cargo run --features macos-metal` 或 `cargo test`。`build.rs` 会在 Cargo 输出目录生成 QuickJS 脚本包。

## 改成你的项目

- 从 [app/main.ts](app/main.ts) 的 `Home` 开始。交互测试在 [tests/tap.rs](tests/tap.rs)，换掉首页后同步修改。
- [src/lib.rs](src/lib.rs) 负责静态装配、挂载、事件分发和帧推进。每个应用仅链接 QuickJS。核心、宿主和适配器来自固定版本的 `lim/` 子模块。
- [assets/lim.svg](assets/lim.svg) 是 LIM 三向标志和 Web 图标。首页路径在 `app/logo.ts`，Android 图标在 `shells/android/app/src/main/res/drawable/lim.xml`。Inter 字体的授权文件随字体放在 `assets/`。
- 更换应用名时，修改 `src/main.rs`、Web 标题和 Android Manifest。Android 包标识在 `shells/android/app/build.gradle.kts` 的 `applicationId`，改它可以保留 JNI 命名空间。
- 子模块地址 `./` 指向克隆来源。独立托管新项目之前，运行 `git submodule set-url lim <LIM 仓库地址>`，将 `.gitmodules` 一起提交，再切换业务仓库的 origin。升级时在 `lim/` 检出所需提交并在父项目提交新的子模块指针。

## 首页光学与实时演算

[app/waves.ts](app/waves.ts) 的 SkSL 实时求解非周期准晶势场与梯度归一化等势线，并叠加 20 路物理波包干涉场（令牌桶节流与自然衰减复用，不强清在途波）。[app/optics.ts](app/optics.ts) 将时间、触点位置、实时波包池与双轴弹性弹簧矩阵直接绑定到原生槽位，所有运动学积分由 Rust 实时演算。

液态玻璃胶囊使用 `lim-liquid-glass` 的 `ultra` 档 5 波段柯西分光折射与有限支撑阴影，数字与右侧折射透镜独立布局。按压时按体积守恒自然压扁并随指尖位移微倾，轻点或连点通过物理速度冲量延续当前动量并激发多波干涉，不做位置跳变或罐头回放。关闭 `motion` 或启用系统减少动态效果时首页静止，计数仍可用；关闭 `liquid-glass` 时自动退回实色按钮。

## 裁剪插件

编辑 [Cargo.toml](Cargo.toml) 的 `[features].default`，删除不需要的名称。插件在入口按编译条件注册。临时试用精简版可运行 `cargo run --no-default-features --features macos-metal`，用 `cargo tree --no-default-features` 核对依赖。

| 选择 | 能力 |
| --- | --- |
| 基础装配 | UI 内核、宿主（唤醒/GPU 作用域/窗口与 Insets/返回键）、QuickJS 绑定、文本、滚动、手势、输入路由和无障碍树 |
| 默认启用的脚本适配器 | `motion`、`codecs`、`text-input`、`liquid-glass`、`clipboard`、`haptics`、`image`、`router`、`fetch`、`timer`、`storage`、`fs` |
| 单语言物理隔离 | `lim/` 子模块固定指向 `dist/ts-signals`，物理上不包含任何 Luau/`mlua` 文件或依赖 |

平台能力取决于后端。Android 与 Web 启动壳接入渲染、尺寸变化、动态效果偏好和指针输入。接入原生输入法、系统剪贴板、读屏或视频解码时，还要在目标平台配置相应桥接和资源生命周期。

## 跨端工具链

- Web 需要 `rustup target add wasm32-unknown-emscripten`、Emscripten 和 libclang。默认采用 macOS Homebrew 路径，可用 `EMSDK` 指向含 `em++` 的目录，用 `LIBCLANG_PATH` 指向动态库目录。
- Android 需要 `rustup target add aarch64-linux-android`、JDK 17+、Android SDK 35、NDK 28.2 或 27.2、Gradle 8.10.2。按需设置 `ANDROID_HOME` 和 `GRADLE_BIN`。脚本会验证动态库的 16 KB 对齐。
