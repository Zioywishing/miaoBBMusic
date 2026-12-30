# MiaoBili LIM Android

日常版和两个测试变体共用 [MBX 加载器](../../extensions/mbx/README.md)。第三个变体 `mbxlab` 包名为 `com.miaobili.lim.mbxlab.fixtures`，可用空目录或多包测试。下文主要描述常规版和标准测试版。

支持 Android 8.0 及以上的 ARM64 设备。常规版与测试版可同时安装，两者的账号、缓存、播放记录和其他变体均相互隔离。两个版本的入口类均为 `com.miaobili.lim.MainActivity`。

## 构建

在 Linux x86-64 上准备 Bun、JDK 17、Gradle 9.1.0、Android SDK 35、Build Tools 35.0.0、NDK 28.2.13676358 和 Rust 1.95.0 的 `aarch64-linux-android` 目标。首次构建在仓库根目录执行以下命令。

```sh
just apk
```

脚本先通过 Cargo 构建 Rust 动态库，检查 JNI 导出，再调用 Gradle 打包。单独执行 Gradle 不会更新 Rust 代码。可用 `ANDROID_HOME`、`ANDROID_NDK_HOME`、`GRADLE` 和 `CARGO_TARGET_DIR` 指定工具及缓存目录。`GRADLE` 指向可执行文件。可将 `SKIA_BINARIES_URL` 指向与锁定的 Skia 版本和特性匹配的本地 `file:///…/skia-binaries-{key}.tar.gz`。

| 参数 | 包名 | 产物（相对 shells/android/app/build/outputs/apk） |
| --- | --- | --- |
| `debug`（默认） | `com.miaobili.lim` | `debug/app-debug.apk`，调试签名 |
| `fixtures` | `com.miaobili.lim.fixtures` | `fixtures/app-fixtures.apk`，调试签名 |
| `beta` | `com.miaobili.lim.beta` | `beta/app-beta-unsigned.apk`，R8 压缩裁剪，独立 Beta 签名，与正式版共存 |
| `release` | `com.miaobili.lim` | `release/app-release-unsigned.apk`，发布前需签名 |

只有 `release` 使用 `bilimili` 和粉蓝渐变图标（25）。`beta` 使用 `bilimili beta` 和蓝底图标（24），与正式版使用独立包名、独立签名与完全隔离的数据目录，可直接并存安装。`debug`、`fixtures`、`mbxlab` 均显示 `bilimili test` 和蓝底图标（24）。`debug` 仍与正式版共用包名并连接真实服务。修改 [SVG 源文件](../../assets/brand) 后运行 `python3 assets/brand/android.py` 更新启动器图层。

在平板上测量时使用 `LIM_OPTIMIZED=1 just apk debug` 或 `LIM_OPTIMIZED=1 just apk fixtures`。这两种构建使用优化后的 Rust 动态库和调试签名。调试包与正式包使用相同包名，但证书不同。保留设备原有的签名渠道以便原地升级。

发布包使用 R8、资源精简和原生库无损压缩。安装时系统会提取原生库，安装后占用的降幅小于下载体积的降幅。直接调用 Gradle 时可以用 `-PlimCompressNative=false` 关闭压缩。设置 `-PlimVerifyRelease=true` 可让隔离的 fixtures 变体使用发布优化和不可调试的配置，仍保留测试签名及独立包名。

## 正式签名

在仓库根目录执行。发布脚本读取刚刚生成的 R8 未签名包与对应的 `mapping.txt`，使用项目的 PKCS12 签名，再核对包名、版本、证书和 16 KiB 对齐。缺少正式签名材料会直接报错。输出保存在仓库的 `artifacts/releases/lim/<版本>/`，含 APK、`SHA256SUMS` 和映射表。

```sh
just apk release
just sign
```

可用 `LIM_RELEASE_KEYSTORE` 和 `LIM_RELEASE_PASSWORD_FILE` 指定密钥库与密码文件的路径。密钥与密码文件均保存在仓库之外。`just verify 文件.apk` 可以独立复核成品，无需私钥。0.1.0 起正式证书为 `CN=MiaoBili LIM Release`，SHA-256 为 `33337527e4e68ff5ceba33807a3d0fe542b2d1b1bd5de51da785bb470eb79eef`。

## Beta 渠道签名（与正式版共存）

```sh
just apk beta
just sign-beta
```

Beta 包采用与正式版相同的 R8 混淆、资源精简和原生库无损压缩，使用独立包名 `com.miaobili.lim.beta` 与独立 PKCS12 证书（默认路径 `~/.local/share/miaobili-lim/signing/beta.p12` 与 `~/.config/miaobili-lim/signing/beta.pass`，可用 `LIM_BETA_KEYSTORE` / `LIM_BETA_PASSWORD_FILE` 覆盖）。输出保存在 `artifacts/releases/lim-beta/<版本>/`，复用旧版本目录时可传 `just sign-beta --force`。`just verify-beta 文件.apk` 校验 Beta 证书与 16 KiB 对齐。Beta 证书为 `CN=MiaoBili LIM Beta`，SHA-256 为 `7afa2ce5c6eb0d57ce26e53d29c0f82d0a9b4a40dc72736c01606046a05b3a92`。

## CI/CD 自动构建与发布

仓库包含两套 GitHub Actions 工作流：

- [build.yml](../../.github/workflows/build.yml)（日常 CI 与分支自动构建）：监听 `main` 与 `beta` 的 push、PR 及手动触发，并行执行 `just check` + `just headless` 与对应变体的 Android ARM64 R8 打包（`beta` 构建 `beta`，`main` 构建 `release` + MBX SDK）。当向 `beta` 推送且仓库已配置 Beta 签名 Secrets 时，会自动签名、验签并滚动更新 `beta-latest` GitHub Prerelease（未配置 Secrets 或 PR 事件时仅上传未签名产物）。
- [release.yml](../../.github/workflows/release.yml)（正式版与测试版自动签发）：推送 `vX.Y.Z` 标签自动验证并签发正式版 GitHub Release（附带签名 APK、`SHA256SUMS`、`mapping.txt` 与 MBX SDK）；推送 `vX.Y.Z-beta` / `vX.Y.Z-beta.N` 标签自动验证并签发 Beta Prerelease；也可在 GitHub Actions 页面通过 `workflow_dispatch` 选择 `beta` 或 `release` 手动触发。

在仓库 `Settings → Secrets and variables → Actions` 配置以下 Secrets（或用 `gh secret set` 写入）：

| Secret 名称 | 用途 |
| --- | --- |
| `LIM_BETA_KEYSTORE_B64` | `base64 -w0 ~/.local/share/miaobili-lim/signing/beta.p12` |
| `LIM_BETA_PASSWORD` | `~/.config/miaobili-lim/signing/beta.pass` 内容 |
| `LIM_RELEASE_KEYSTORE_B64` | `base64 -w0 ~/.local/share/miaobili-lim/signing/release.p12` |
| `LIM_RELEASE_PASSWORD` | `~/.config/miaobili-lim/signing/release.pass` 内容 |

## 离线测试

执行 `just apk fixtures` 时，脚本优先读取 `LIM_FIXTURE_MEDIA` 指定的合成测试视频，默认路径为仓库内的 `artifacts/lim-migration/fixture-media.mp4`。若默认文件不存在，脚本通过 FFmpeg 生成 30 秒的测试图和低音量 440 Hz 正弦波，需要启用 libx264 和 AAC 编码器。请只使用自行合成的测试素材。只有测试版打包此文件。

测试版首次启动或更新时将视频复制到应用私有目录 `files/fixtures/fixture-media.mp4`，由 NativeHost 提供给播放器。测试数据库为 `files/fixtures/user-data-fixtures.sqlite3`，常规版数据库为 `files/native/user-data.sqlite3`。启动时会校验 Rust 的 fixtures 特性与当前包名是否一致。

## 运行边界

标准不透明 `GLSurfaceView` 的独立 GL 线程通过 `AndroidAppDriver` / `AndroidGlHost` 负责 LIM 帧调度与 Skia Ganesh（EGL / OpenGL ES）绘制，所有 Rust/QuickJS JNI 均在 GL 线程执行且不反向同步阻塞主线程。LIM 按逻辑尺寸布局。Media3 与 MBX 3 解码视频帧经 `VideoGlImporter` 导入 3 槽 `GL_TEXTURE_2D` 环后由 Skia 直接参与合成与液态玻璃取样。

界面使用沉浸模式，LIM 按屏幕开孔和系统手势区域避让控件。键盘独立调整可视高度。播放器全屏时遵循系统旋转偏好，旋转时复用播放器。LIM 绘制输入框外观与按钮，lim-input 的原生 LimEditText 覆盖实际文本区域，处理组词、光标、选区手柄和编辑菜单。lim-text-input 校验文字和选择范围。可使用[真机输入回归](../../tests/ime-probe/README.md)核对。

切到后台或锁屏时停止绘制，播放期间继续轮询 Rust 队列。前台服务通过 MediaSession 提供播放、暂停、切歌、进度和停止控制，直播禁用跳转。关闭播放器、移除任务或销毁 Activity 时结束服务。进程退出后不会自动重启播放。

## 文件与性能

导入备份和本地歌词时通过系统文件选择器获取单个文件的临时授权，随后由后台任务复制到应用私有缓存。导出 JSON、M3U8、LRC 和截图时可指定保存位置。用户取消会清理应用创建的临时文件。外部文件提供方在写入失败时可能留下不完整的目标文件。

只在可调试包中，启动前创建应用私有的 `files/trace-frames` 可记录触摸抬起、帧回调、首个 EGL 交换返回和 Media3 的首帧事件。测试后删除标记并重新启动应用。详细步骤见[性能工具](../../tests/README.md)。

`eglSwapBuffers` 返回表示已提交给缓冲队列。系统合成时间、实际可见帧数和解码器首帧时间需要分别记录。底层视频已经就绪时，应用仍会按 320 毫秒的原始时间线完成封面过渡。

## 应用内插件

LIM 0.4.0（versionCode 11）使用 [MBX 3](../../extensions/mbx/README.md)。主程序默认仅带通用加载器、媒体适配和控制器。进入「设置 → 音效与插件」导入独立发行的 `interpolation.mbx`、`separation.mbx` 等，确认来源后启用。逐帧视频处理需 Android 10 或以上、ARM64 和可用的 GLES 3 与共享缓冲。

0.3.0 升级至标准 LIM `HostApp` / `AndroidAppDriver` 宿主架构与独立 GL 线程 `GLSurfaceView`，视频帧通过 `VideoGlImporter` 直接导入 Skia Ganesh 合成，并统一应用版本源（`versionCode 8`）；维持 MBX 2 插件协议兼容。

0.2.2（versionCode 7）允许直播和点播使用相同的逐帧插件，修复插帧时暂停玻璃取错画面的问题。已启用插帧的设备升级后即可使用。[测试方法和实测数据](../../docs/architecture/lim-mbx-2.md#022-直播与暂停玻璃)。

0.2.1 修复了高帧率播放时插帧结果占满缓冲区的问题。解码帧交付超时后会重建输入并自动重试。使用视频插帧 2.0.0 或 2.0.1 的设备均可直接升级宿主，保留插件和配置。

[五个音效](../../extensions/examples/effects/README.md)分别安装。主链和分轨图按清单加载独立实例。导入后默认停用。

仅构建宿主无需 MNN。开发测试可用 `LIM_BUILTIN_MBX` 指定要预装的包，或显式使用 `LIM_BUNDLE_SEPARATION=1` 构建含人声分离的版本。隔离实验包还可使用 `LIM_EXTRA_MBX_DIR`。插帧回归见[测试步骤](../../extensions/examples/interpolation/README.md)。测试 Activity 仅在 mbxlab 中注册。
