# MiaoMusic Sprint 7 PRD（Draft）— 空间混响插件、无损高规格流媒体与队列精控

- **文档状态**：Pre-Planning Draft（待 `sprint/7-...` 从 `main` 切出后移入 `docs/sprints/sprint-7-prd.md`）
- **负责角色**：Product Director (`studio-pm`)
- **前置基线**：Sprint 1–6（完整 B 站生态 + 「A · 纯白」编辑极简美学 + 真极简 10+ 默认关闭开关 + 下拉刷新与无限下滑 + 全端人因与 60fps 加固 + 3 大通用插件 `separation(200)` / `pitch(250)` / `equalizer(300)`）
- **最高约束**：100% 遵守 [`docs/sprints/product-principles.md`](./product-principles.md)（v2.0）全部 **五大铁律**——插件优先、A · 纯白极简、三端一等公民、激进做减法与现代手势、用户选择权与默认关闭。

---

## 0. 产品愿景与 Sprint 7 目标

经过 Sprint 1–6，MiaoMusic 已具备令人惊叹的极简美学与完整 B 站体验，并拥有 `separation(200) → pitch(250) → equalizer(300)` 三段通用音频插件链。**Sprint 7 聚焦于「发烧级听感闭环 + 零噪点播放精控」**——不在主屏幕增加哪怕一颗冗余按钮，却把音质天花板、唱练声场与队列掌控力推向真正的旗舰级水准：
1. **Universal Plugin #4：`org.miaobb.reverb`（`stage: 350`）**：零模型下载、零内存分配的立体声空间混响通用插件，补齐发烧/练唱 4 级插件总链：`人声分离(200) → 升降调(250) → 均衡器(300) → 空间混响(350)`！
2. **真·高规格 B 站 DASH 流媒体升级 + 偏好记忆 + 静谧媒体信息**：突破 `native/core` 当前 `fnval=16` 限制，安全解锁 B 站 **Hi-Res 无损立体声 FLAC（`30251`）**、**1080P 高码率（`112`）/ 60 帧（`116`）**与 **4K（`120`）**；在设置页提供首选画质/音质持久化；并在播放器 `[ ··· ]` 内提供安静的只读 `媒体信息` 面板。
3. **队列精控（排序 + 可选跨重启恢复）**：支持桌面悬停拖拽排序、平板/手机进入轻编辑态上下移动（0ms 音频断流），以及严格遵循第五铁律、默认关闭（`false`）的「启动时恢复上次播放队列」。
4. **精细练唱微速 & 歌词快搜**：补齐 `0.6× / 0.8× / 0.9×` 与 `±0.05×` 练唱微速（与 `org.miaobb.pitch` 协同零变调），并在已开启 `showSubtitles` 时于歌词面板提供轻盈底线搜词跳句。

---

## 1. 宪章五大铁律合规审查表（Charter Laws 1–5 Alignment）

| 宪章铁律 | Sprint 7 严格落实方案 |
| :--- | :--- |
| **第一铁律：插件优先** | 空间混响与立体声氛围 **100% 构建为独立 `.mbplugin`（`plugins/reverb` / `org.miaobb.reverb`）**，遵循现有 `WebNode` ABI v1；Core 源码 **0** 行混响 DSP、**0** 枚混响按钮。 |
| **第二铁律：A · 纯白美学** | 所有新增面板（`reverb/panel.html`、`媒体信息`、队列排序态、设置页流媒体偏好）均采用纯白 `#ffffff` / 纯暗 `#141414` 底色 + `1px` 细线 + 细下划线选择，**0 框套框、0 徽章汤、0 滚动 `backdrop-filter`**。 |
| **第三铁律：三端一等公民** | Desktop (`1440×900`)、小米 Pad 5 Pro (`1138×710` / `710×1138`)、Phone (`390×844` / `360×800` / `320×640`) 全覆盖，支持键鼠拖拽与触屏大热区 (`>= 44px`) 操作。 |
| **第四铁律：激进做减法** | 视频画布、首页默认态、搜索默认态、观看页主互动栏 **0 新增可见按钮**；所有新能力静谧收敛于 `[ ··· ]` 抽屉、队列轻排序态与设置页。 |
| **第五铁律：选择权与默认关闭** | `restoreQueueOnLaunch` 严格**默认 `false`**（关闭时 0 队列落盘写入、0 启动恢复）；`preferredVideoQuality` / `preferredAudioQuality` 默认 `auto`（不盲目强拉 4K 消耗流量）；歌词搜索仅在用户主动开启 `showSubtitles: true` 时存在（关闭态 **0 DOM**）。 |

### 本期明确「不做 / 保持默认关闭」清单（Anti-Bloat Guardrail）
- **不做** 悬浮于视频画面的「统计信息 / Nerd Stats」浮窗或 Core 频谱画布。
- **不做** 强制后台自动恢复并自动出声的队列（避免打开 App 突然外放吓人）。
- **不新增** 任何顶栏导航项、首页控件或播放器底栏常驻图标。
- **不引入** 不兼容 `decode.ts` 立体声约束（`![1, 2].includes(channels)`）的多声道 5.1/杜比全景声流，杜绝 `UNSUPPORTED_AUDIO_LAYOUT_CHANGE` 播放崩溃。

---

## 2. 范围划分（P0 vs P1）

| 优先级 | 模块 | 归属层 | 核心交付 |
| :--- | :--- | :---: | :--- |
| **P0** | 1. Universal Plugin #4：`org.miaobb.reverb` | **`.mbplugin`**<br>`plugins/reverb` | 零分配立体声 Freeverb/Schroeder 混响（`stage: 350`）、5 组精选声场预设（直通/录音棚/Livehouse/音乐厅/KTV 练唱）、干湿比/空间/阻尼/预延迟参数、Frame-08 细线 `panel.html`。 |
| **P0** | 2. 高规格 DASH 流升级、画音质偏好与媒体信息 | **Core**<br>`native/core` + `web` | `bilibili.rs` DASH `fnval=4048` + `fourk=1` 安全解析立体声 Hi-Res FLAC（`30251`）与 1080P+/1080P60/4K，编码与双声道白名单校验防崩溃；设置页持久化 `preferredVideoQuality` & `preferredAudioQuality`；播放器 `[ ··· ]` 内只读 `媒体信息`。 |
| **P0** | 3. 队列重排与可选跨重启队列记忆 | **Core**<br>`stores/queue` + `SQLite` | `queueStore.moveItem(from, to)`：桌面端拖拽排序、平板/手机队列轻编辑态上/下移与键盘 `Alt+↑/↓`，切序期间 **0ms 音频断流**；设置项 `restoreQueueOnLaunch`（默认 `false`）落盘 `app_state`。 |
| **P0** | 4. 精细练唱倍速与歌词搜索直跳 | **Core**<br>`LoopPanel` + `Subtitles` | 增补 `0.6× / 0.8× / 0.9×` 与 `±0.05×` 精细倍速（兼容 `org.miaobb.pitch` 保调减速）；`showSubtitles: true` 且字幕 `>= 15` 行时显示极简无框 `搜歌词…` 底线筛选。 |
| **P1** | 插件排序链只读预览 | **Core**<br>`PlayerPluginList` | 在插件管理/播放器插件列表底部以极简静谧中点文字展示当前活跃处理链（如 `人声分离 → 升降调 → 均衡器 → 空间混响`），零额外控件。 |

---

## 3. 功能规格与验收标准（P0）

### 3.1 Universal Plugin #4：`plugins/reverb`（`org.miaobb.reverb` — 空间混响与氛围）— P0

#### 用户故事
> 作为使用「人声分离 + 升降调 + 均衡器」在平板或电脑上听歌/练唱的用户，我希望再叠加一层细腻自然的「录音棚 / Livehouse / 音乐厅 / KTV 练唱」立体声混响，让干涩的伴奏与现场录音立刻充满真实空间感，且无需下载任何大模型。

#### 插件架构与 DSP 规格
1. **插件清单（`plugins/reverb/plugin.json`）**：
   - `manifestVersion: 2`，`id: "org.miaobb.reverb"`，`version: "1.0.0"`，`name: "空间混响与氛围"`，`sdk: "^1.1.0"`。
   - `order: { stage: 350 }`，严格位于 `separation(200) → pitch(250) → equalizer(300)` 之后，成为音频母带/声场末端节点。
   - 单节点 `id: "reverb"`（`interface: "web-audio"`，`abi: 1`，`blockFrames: 4096`，`inputs: [in]`，`outputs: [out]`）。
2. **零分配纯 CPU 立体声混响算法**：
   - 预分配固定长度 `Float32Array` 延迟线（0 热路径 GC 分配）：每声道 8 路并联低通阻尼梳状滤波器（Comb）+ 4 路串联全通滤波器（Allpass），左右声道带微小黄金比例立体声错峰（Stereo Spread），前置 `0–60ms` 预延迟（Pre-Delay）环缓，末端等功率 Dry/Wet 混合与软限幅防削波。
   - 当 `wet === 0` 或处于 `关闭 / 直通` 预设时，零拷贝直接透传输入帧（zero-copy bypass）。
   - 时间戳跳变（Seek）或重新开始时自动清空延迟线尾音（flush），杜绝旧片段残响串入新片段。
3. **5 组声学预设 + 精细参数（Frame-08 `A · 纯白` 面板）**：
   - 预设下拉/细线选择：`直通`、`录音棚`、`Livehouse`、`音乐厅`、`KTV 练唱`。
   - 细线参数行：`干湿比`（`0%–80%`）、`空间大小`（`0.2–0.92`）、`高频阻尼`（`0.1–0.85`）、`预延迟`（`0–60ms`）+ 右对齐轻按钮 `恢复默认`。
   - 面板自适应高度，兼容设置页与播放器侧栏（浅/深双主题自动同步宿主变量）。

#### 验收标准（AC）
- [ ] **AC-RVB-1（第一铁律零侵入）**：Core 中 0 处硬编码混响 UI/DSP；`org.miaobb.reverb` 在插件管理页与播放器 `[ ··· ] → 插件` 完整可用，且与 `separation + pitch + equalizer` 四插件同时串联播放稳定无崩溃。
- [ ] **AC-RVB-2（声学与边界质量）**：5 组预设听感区分清晰、无金属振铃与削波；Seek 跳转无残响串音；`直通` 态位精确透传。
- [ ] **AC-RVB-3（性能预算）**：单 4096 帧块处理耗时 **`<= 8ms`**（实时预算 `85.3ms`），热路径 0 `Float32Array` 分配；4 插件同时开启在小米 Pad 5 Pro 与桌面端 0 音频欠载。

---

### 3.2 高规格 DASH 流升级、首选画音质与静谧媒体信息 — P0

#### 用户故事
> 作为拥有 B 站大会员或追求高保真音频的音乐用户，我希望在观看音乐 Live 与官方 MV 时能听到真正的 Hi-Res 无损 FLAC 音轨与 1080P60/4K 画面，一次设置好我的画音质偏好后每个视频自动生效，并在需要时能点进 `···` 安静核对当前流规格。

#### 后端与管线安全规格
1. **高规格 DASH 拉取与严格解码兼容过滤（`native/core` + `native/host`）**：
   - `bilibili.rs` DASH 请求升级为 `fnval=4048` + `fourk=1`（解析 `dash.video` 含 `120` 4K / `116` 1080P60 / `112` 1080P 高码率 / `80` 1080P 等，并解析 `dash.flac.audio` 映射为音频轨 `id: 30251`）。
   - **解码安全护栏（关键！）**：
     - 仅纳入 WebCodecs 兼容的视频编码（优先 H.264/AVC `avc1`，支持时纳入 HEVC/AV1）；
     - 音频轨仅纳入立体声兼容流（AAC `30216/30232/30280` 与立体声 Hi-Res FLAC `30251`），**明确排除多声道杜比全景声（>2ch）或无解码器支持的编码**，避免触发 `decode.ts` `UNSUPPORTED_AUDIO_LAYOUT_CHANGE`；若某端 WebCodecs 探测不支持 `flac`，自动优雅回落至最高码率 AAC `30280` 并提示一次，绝不黑屏或静音！
   - `media.resolve` 响应携带轻量 `streamInfo` 元数据（`videoCodec`, `videoWidth`, `videoHeight`, `fps`, `videoBitrateKbps`, `audioCodec`, `audioBitrateKbps`, `audioQualityId`）。
2. **设置页持久化画音质偏好（SQLite `AppSettings.extra`）**：
   - `SettingsPage` → `播放体验` 新增两行极简细下划线选择器（对齐现有 `外观` 风格）：
     - **`默认画质`**（`preferredVideoQuality`）：`自动`（默认）\| `4K` \| `1080P 60帧` \| `1080P` \| `720P` \| `480P`
     - **`默认音质`**（`preferredAudioQuality`）：`自动最高`（默认）\| `Hi-Res 无损` \| `高品质` \| `标准`
   - 视频起播时自动选取「不高于用户偏好且当前视频/账号可用」的最高流；在播放器 `[ ··· ]` 手动切换当前视频画音质仍即时生效，不强制污染全局默认设置。
3. **只读 `媒体信息` 面板（仅收纳于 `[ ··· ]` 内）**：
   - 在播放器 `[ ··· ]` 底部「播放信息」区放置单行入口 **`媒体信息 >`**，点开呈现极简 Frame-07/08 只读行表：
     - `视频规格`（如 `1920 × 1080 · 60fps · H.264 · 4.2 Mbps`）
     - `音频规格`（如 `Hi-Res FLAC · 48 kHz` 或 `AAC · 192 kbps`）
     - `画面解码`（`运行中` / `纯听模式已暂停`）
     - `音频处理链`（如 `人声分离 → 升降调 → 均衡器 → 空间混响` 或 `直通（未启用插件）`）
   - 严禁在视频画面上悬浮任何常驻统计浮层！

#### 验收标准（AC）
- [ ] **AC-STR-1**：支持高规格的 B 站视频可真实列出 `1080P 60帧 / 4K` 与 `Hi-Res 无损`（账号权限满足时），无法解码的流自动安全过滤回落，**0** `UNSUPPORTED_AUDIO_LAYOUT_CHANGE` 报错、**0** 黑屏静音。
- [ ] **AC-STR-2**：在设置页修改 `默认画质` / `默认音质` 后重启应用持久保留，打开新视频自动命中对应偏好档位（超限时优雅降档）。
- [ ] **AC-STR-3**：播放器 `[ ··· ] → 媒体信息` 准确反映实时视频分辨率/编码、音轨规格、纯听解码暂停状态与活跃 `.mbplugin` 链路，画布 0 新增控件。

---

### 3.3 队列重排与可选跨重启恢复 — P0

#### 用户故事
> 作为喜欢在听歌前手动排好 10 首曲目顺序的用户，我希望在电脑上直接拖着队列条目调顺序，在小米 Pad 或手机上点一下「排序」就能轻松把想听的歌上移置顶；如果我愿意，还能在设置里打开「启动时恢复上次队列」，明天打开应用歌单还在。

#### 交互与状态规格
1. **队列重排（`queueStore.moveItem(fromIndex, toIndex)`）**：
   - 移动任意条目时，精准维护 `currentIndex` 始终指向当前正在播放的同一条目，**全程 0ms 音频断流、0 重载**。
   - **桌面端（`@media (hover: hover)`）**：悬停队列行左侧浮现克制单色双竖点抓手（`GripVertical`），支持原生拖拽或指针拖拽排序，目标插入位以单条 `2px solid var(--ink)` 细线指示。
   - **平板与手机（默认零噪点！）**：队列面板头部右侧提供极简无框文字按钮 **`排序`**（正常浏览态不显示杂乱的上下箭头）；点击切换为 **`完成`** 后，每行呈现清晰触控热区（`>= 40px` / 手机 `>= 44px`）的 `↑` / `↓` 重排图标按钮；支持聚焦行键盘 **`Alt + ↑` / `Alt + ↓`** 无障碍移动。
2. **跨重启队列恢复（严格遵守第五铁律：默认关闭 `false`！）**：
   - SQLite `AppSettings.extra` 新增开关：**`restoreQueueOnLaunch`**（设置页标签：`启动时恢复上次播放队列`，副标题：`重新打开应用时保留上次的播放列表`，**默认 `false`**）。
   - **OFF 态（默认）**：不向 `app_state` 写入队列快照，冷启动不恢复队列（保持零额外 I/O 与极简空白态）。
   - **ON 态**：队列变更后 500ms 防抖保存精简快照（最多 `100` 首：`items` + `currentIndex` + `playMode`）至 SQLite `app_state`（key `saved_queue_v1`）；冷启动加载至 `queueStore`，**绝不自动出声播放**，用户点开队列或播放按钮即可无缝继续。

#### 验收标准（AC）
- [ ] **AC-QUE-1**：桌面端拖拽排序、Pad/Phone `排序` 模式上/下移、键盘 `Alt+↑/↓` 均精准更新队列顺序，当前播放曲目 `currentIndex` 保持正确且 **0ms 音频中断**。
- [ ] **AC-QUE-2**：`restoreQueueOnLaunch` 默认 `false`（关闭时不恢复且零多余快照写入）；开启后重启桌面与真机小米 Pad 5 Pro 完整还原队列与排序且不自动出声。

---

### 3.4 精细练唱倍速与歌词搜索直跳 — P0

#### 交互规格
1. **精细练唱倍速（`LoopPanel` & `[ ··· ] → 播放速度`）**：
   - 在练唱循环面板内除既有 `0.5× / 0.75× / 1.0×` 外，补齐实用缓速档 **`0.6× / 0.8× / 0.9×`** 及紧凑 **`-0.05×` / `+0.05×`** 步进微调（范围 `0.5×–2.0×`），与 `org.miaobb.pitch` 串联时实时生效，音高与速度完全解耦独立调节！
2. **歌词快速定位（仅 `showSubtitles: true` 时存在）**：
   - 当用户已开启 `showSubtitles` 且当前轨道字幕条目 **`>= 15`** 行时，在 `SubtitleLyricsPanel` 顶部轨道选择栏下方呈现一根极简无框底线搜索框（`搜歌词…`，带一键清除 `×`）。
   - 输入关键词实时筛选匹配句（保持原时间戳展示），点击匹配句直接 `seek` 跳转至该句并清除/保留筛选由用户掌控，同时依然支持一键「循环此句」。
   - 当 `showSubtitles: false` 时，严格 **0 DOM 渲染**。

#### 验收标准（AC）
- [ ] **AC-PRC-1**：可在 `LoopPanel` 与 `[ ··· ] → 播放速度` 精确设置 `0.6× / 0.8× / 0.9×` 及 `0.05×` 步进微速，配合 `org.miaobb.pitch`（如 `-2` 半音 + `0.85×` 倍速）播放顺滑无爆音。
- [ ] **AC-PRC-2**：`showSubtitles: false` 时 0 DOM；开启后在长歌词视频输入关键字可实时筛句并点击直跳播放与单句循环。

---

## 4. 三端美学与硬性性能门禁（Desktop + Pad + Phone）

所有门禁须通过 `tool/perf-audit.mjs` + 单元测试 + 真机小米 Pad 5 Pro 实测验证（Desktop `1440×900`、Pad `1138×710` / `710×1138`、Phone `390×844` / `360×800` / `320×640`，Light `#ffffff` & Dark `#141414` 双主题）：

| 门禁类别 | 检查项 | 硬性通过阈值（Hard Gate） |
| :--- | :--- | :--- |
| **插件第一铁律** | `org.miaobb.reverb` 边界与 4 插件串联压测 | **0** Core 硬编码混响代码；单块处理 **`<= 8ms`**；`separation + pitch + equalizer + reverb` 串联 **0** 音频欠载与崩溃 |
| **真极简与默认关闭** | 开箱默认态截屏核查（Desktop / Pad / Phone） | 视频画布/首页/搜索/主互动栏 **0 新增按钮**；`restoreQueueOnLaunch` 默认 **`false`**；`showSubtitles: false` 态歌词搜索 **0 DOM** |
| **无损流兼容安全** | 含 FLAC / 4K / 杜比多声道响应的回归单测 | **0** `UNSUPPORTED_AUDIO_LAYOUT_CHANGE` 异常；不兼容流 100% 平滑回落 AAC/AVC |
| **60fps 与内存卫生** | `node tool/perf-audit.mjs` 全 12 组合 | **`rAF p99 <= 20ms`**；**`0`** 个 `> 50ms` 长任务；50 跳堆净增 **`<= 15%`** |
| **溢出、热区与盒模型** | `320px–1440px` 全视口双主题 + `check:ui-rules` | **`0px`** 横向溢出；手机排序/控件热区 **`>= 44px`**；**`0`** 非 `border-box`（含 `plugins/reverb/panel.html` iframe） |
| **运行时纯净度** | Console / Unhandled Rejection / Android `logcat` | **0** 报错、**0** 崩溃、真机冷启 **`<= 1200ms`** |
