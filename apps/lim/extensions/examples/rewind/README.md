# 纯 TypeScript 播放器插件

这里有两个独立的 MBX 包。根目录的「回退 10 秒」展示最小的按钮插件，[demo](demo/) 的「练习标注」展示带进度的任务、文件选择、参数和临时字幕。两者都使用宿主提供的菜单，不依赖自定义面板或原生库。

## 打包和试用

安装 Python 3 和 Bun 后，在仓库根目录执行以下命令。

```sh
apps/lim/extensions/examples/rewind/build-mbx.sh /tmp/rewind.mbx
python3 -B apps/lim/extensions/mbx/pack.py apps/lim/extensions/examples/rewind/demo /tmp/cuenotes.mbx
python3 -B apps/lim/extensions/mbx/pack.py verify /tmp/rewind.mbx
python3 -B apps/lim/extensions/mbx/pack.py verify /tmp/cuenotes.mbx
```

以上命令生成本地试用的未签名包。发布时可在打包命令末尾加 `--key /path/to/author.pem`。只分享生成的 MBX，请自己保管私钥。

在支持 MBX 的 Android 构建中，从「音效与插件」导入包，检查来源后启用。播放点播视频，在播放器「更多 → 插件」中打开已启用的插件。

1. 视频播到 25 秒时点「回退 10 秒」，应回到约 15 秒。前 10 秒内会回到开头。直播不执行回退。
2. 打开「练习标注」，点「显示练习标注」。播放器会在接下来 6 秒显示当前字幕或一条带编号的标注。可先用「切换字幕高度」再显示另一条。
3. 点「生成 VTT 练习文件」。进度更新时可点「取消任务」，取消后没有可导出的文件。再次生成，在完成后点「导出结果」，用系统选择器保存。文件包含从本次任务起点开始的 12 条练习标注。
4. 点「导入一句字幕」，选取 UTF-8 的 TXT、VTT、SRT 或 LRC 文件。示例提取第一行正文，在当前播放位置显示 6 秒。完整时间轴可由插件解析后传给 `ctx.overlay.set`。

## 编写控制器

复制 [main.ts](main.ts) 和 [plugin.json](plugin.json)，为新插件设置独立的 `id`。清单的 `main` 指向 `main.js`，打包器会编译同名 TypeScript 源码并注册默认导出。接口和事件定义见 [controller.ts](../../sdk/controller.ts)。

- 在 `ctx.player.action` 回调中重新取 `ctx.player.snapshot()`，把当次的 `epoch` 传入播放命令。播放器会复核播放代号和可选的音质、画质、队列项。
- `ctx.tracks.snapshot()` 提供当前显示的字幕、歌词和弹幕。`ctx.overlay.set` 只替换本插件的本地标注。每条使用毫秒时间区间，开始时刻显示，结束时刻隐藏。每个插件最多提交 128 条，播放器同时绘制最多 12 条。
- `ctx.device.snapshot()` 提供最近一次宿主上报的设备能力。`providers` 表示宿主接口。是否能用特定 GPU 后端，仍需插件启动时实测。
- 控制器回调同步执行。后台工作用 `ctx.task.define` 注册生成器。每步通过 `yield` 交还控制权，任务限时 60 秒，返回的文本产物由用户主动导出。关闭面板保留任务，停用或卸载会释放该插件的运行时。
- `ctx.publish` 向本插件面板发送最多 8 KiB 的 JSON 状态。`ctx.store` 按插件 ID 保存最多 32 KiB 的设置，停用保留，卸载清除。
- 文件读写须从用户操作发起，系统选择器支持 JSON、TXT、LRC、SRT、VTT，文件上限为 32 KiB。控制器只接收文本和操作状态。
- 需要联网时，在按钮或面板消息回调里调用 `ctx.network.get` 或 `ctx.network.connect`。每次都由用户确认公网域名。只支持默认端口的 HTTPS GET 和 WSS 文字连接。HTTP 禁止跳转，响应或收到的消息上限为 8 KiB，发出的消息上限为 4 KiB。WSS 连接最长 5 分钟，用 `ctx.network.close()` 可提前断开。网络服务不附带主账号凭据。
