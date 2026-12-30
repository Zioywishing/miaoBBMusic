# 平板输入回归

在已授权的 ARM64 横屏平板上运行，保持默认布局与导航。测试默认点击横屏左侧栏的搜索入口，随后按编辑器的实际位置与文字排版确定触点。测试使用 `com.miaobili.lim.fixtures` 的离线数据并短暂切换 Activity 方向。若平板忽略方向请求，探针会通过 UiAutomation 旋转屏幕，退出时恢复原来的旋转设置。它不切换系统输入法、不操作系统剪贴板，也不向真实账号发送搜索请求。

在仓库根目录运行下列命令。构建脚本需要 Android SDK 35、Java 17 和当前用户的 Gradle 调试签名。

```sh
just setup
LIM_OPTIMIZED=1 shells/android/build-android.sh fixtures
tests/ime-probe/build.sh
adb install -r shells/android/app/build/outputs/apk/fixtures/app-fixtures.apk
adb install -r artifacts/lim-migration/ime-probe/ime-probe.apk
adb shell am force-stop com.miaobili.lim.fixtures
adb shell am instrument -w com.miaobili.lim.imeprobe/.ImeProbe
adb uninstall com.miaobili.lim.imeprobe
```

成功时输出 `LIM IME PASS 96 checks`。脚本会在真实 Activity 中通过 Android InputConnection 检查拼音组词、提交、反向选区、表情删除、单行过滤、长文本滚动、旋转、提交搜索和旧连接失效。触屏路径会派发带手指类型的 MotionEvent，检查点按定位、拖动过程中的光标、长按选词和替换范围。

另外建议在设备上直接拖动系统选区手柄，试用已安装的中文输入法候选栏，并在弹窗中收起键盘后重新点击草稿中间。自动回归没有对特定厂商的候选栏或浮动工具条做坐标假设。
