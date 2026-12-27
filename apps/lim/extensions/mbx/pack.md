# MBX 打包和签名

从仓库根目录运行。打包器需要 Python 3 和 OpenSSL。编译 TypeScript 入口需要 Bun。检查原生库需要 `readelf`，也可以用环境变量 `READELF` 指定 NDK 的 `llvm-readelf`。仅编译原生代码的示例还需设置 `ANDROID_NDK_HOME`。

## 发布一个插件

以下命令在用户私有目录创建签名密钥。请将密钥保存在源码、插件目录和发布物之外，离线备份并限制访问。工具生成未加密的 RSA-3072 私钥，文件权限为 0600。创建时拒绝覆盖已有文件。后续版本继续使用同一私钥。

```sh
mkdir -p -m 700 "$HOME/.mbx-keys"
key="$HOME/.mbx-keys/author.pem"
pack=apps/lim/extensions/mbx/pack.py
python3 -B "$pack" keygen "$key"
python3 -B "$pack" apps/lim/extensions/examples/rewind /tmp/rewind.mbx --key "$key"
python3 -B "$pack" verify /tmp/rewind.mbx
```

`keygen` 输出公钥指纹。发布时通过可信渠道提供指纹。读者可用 `verify 文件.mbx --expect-key 指纹` 验证内容和作者身份。未提供指纹时，`verify` 只检查包结构和签名的内部一致性。带签名不代表作者可信。原生插件与宿主共用 Android UID，可能访问用户的应用私有数据。

已有构建脚本生成的包可用 `python3 -B "$pack" sign 原包.mbx 发布包.mbx --key "$key"` 签署。开发时可省略构建命令的 `--key`，安装预览会标明未签名。APK 已内置的 ID 只接受与内置包同一公钥的签名更新。若内置包未签名，可在 APK 的 `assets/mbx/<插件 ID>.key.sha256` 写入授权公钥的 64 位小写十六进制指纹。没有授权指纹的未签名内置版只能随 APK 更新。

## 源目录

- `plugin.json` 必须包含 `api: 2`、`id`、`name` 和 `version`。可提供 `author`、`description`、`parameters` 和 `tasks`。参数默认值使用 0 到 1。
- 控制器声明 `"main":"main.js"`。若已有 `main.js`，直接收录。否则从 `main.ts` 编译，将默认导出注册为 `globalThis.__mbxActivate`。示例见 [rewind](../examples/rewind/main.ts)。
- 自定义面板使用 `panel.js` 或 `panel.ts`。两者同时存在时使用已有的 JS。省略面板时，宿主可以根据参数和任务生成默认控件。
- [音效包](../examples/effects/README.md)声明 `effect.node`。Android 需要 `effect.android` 和 `assets/classes.dex`，桌面需要 `assets/filter.js`。至少提供一种实现。独立音效可省略 `main.js` 和 `native`。
- 原生插件声明 `native.abi = 2` 和 `native.interfaces` 数组。从同一个主库导出 `mbx_query`。见 [mbx.h](mbx.h) 和 [服务提供方](../examples/services/provider/plugin.json)。控制器包可省略 `native`。
- Android 路径为 `native/android-arm64/libplugin.so`，依赖库放在同目录，按加载顺序列入 `native.preload`。可选厂商接口宜在插件内延迟查询。桌面按 `linux-x86_64`、`linux-arm64`、`windows-x86_64`、`windows-arm64` 选择目录，主库分别为 `libplugin.so` 和 `plugin.dll`。桌面依赖可列入 `native.preloads[平台名]`。
- `requires` 声明必需宿主能力，`optional` 声明可选能力。控制器用 `ctx.host.supports(name)` 探测。服务名称和协议版本由插件协商。`video.frames` 还需 `frames.mode`，插帧模式额外声明整数 `targetFps`。
- 许可、离线资源和预设放入 `assets/`。不要把私钥放在该目录。MBX 1 的签名载荷、目录和原生符号均已停用，旧包需要从源码重新构建。

## 格式与版本切换

包采用 ZIP。单包压缩和展开后均不超过 256 MiB，最多 1024 个条目。清单上限 16 KiB，每个脚本上限 256 KiB。签名包在清单 `signing` 对象中写入 `algorithm = SHA256withRSA` 和 `keySha256`，指纹取 DER 编码 SubjectPublicKeyInfo 的 SHA-256。

签名输入以 ASCII `MBX-PAYLOAD-V2\n` 开头。除 `META-INF/MBX.SIG` 外的全部运行文件按 ASCII 路径排序，逐行拼入 `<文件 SHA-256 小写十六进制> <十进制字节数> <相对路径>\n`。使用 RSA PKCS#1 v1.5 与 SHA-256 签名。`META-INF/MBX.SIG` 依次是 `MBX-RSA-SHA256-V2`、Base64 公钥和 Base64 签名，每行以 LF 结束。ZIP 的压缩级别和时间戳不影响作者签名。安装版本摘要是完整 MBX 文件的 SHA-256，用于把用户确认绑定到已验证的暂存包。

导入时先在应用私有目录校验，确认后按插件 ID 原子切换当前版本指针。保留上一版本和 APK 内置版本。撤销更新会恢复上一完整版本。移除内置插件的更新会直接恢复当前随包版本。外置包更换公钥或签名状态时，需重新确认。删除外部包保留用户选取的原始文件。

## 离线回归

```sh
python3 -B apps/lim/extensions/mbx/pack_tests/run.py
python3 -B apps/lim/extensions/examples/video/test.py
```

运行环境需要 JDK 17、Android API 35 SDK，以及本地的 `org.json` 与 Gson JAR。可用 `ANDROID_HOME`、`JSON_JAR`、`GSON_JAR` 覆盖默认位置。可设 `MBX_TEST_ASSETS` 为已构建的 APK 资产目录，以检查实际发行包的首次加载、指定版本读取和重启。测试使用临时目录、测试密钥和 JVM 平台替身，不访问设备、线上服务或真实用户库。
