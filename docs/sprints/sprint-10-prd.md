# MiaoMusic Sprint 10 PRD（Draft · Milestone v1.0 旗舰收官）— 原生锁屏与蓝牙耳机播控、简介与评论富文本跳转、单曲练唱记忆与 v1.0 匠心加固

- **文档状态**：Pre-Planning Draft · **v1.0 里程碑收官版**（待 `sprint/10-...` 从 `main` 切出后移入 `docs/sprints/sprint-10-prd.md`）
- **负责角色**：Product Director (`studio-pm`)
- **前置基线**：Sprint 1–9（完整 B 站生态 + 「A · 纯白」美学 + 真极简默认关闭开关 + 全端人因与 60fps 加固 + Hi-Res/4K + 队列精控 + 大收藏库检索 + 双语与本地 `.lrc/.srt` 歌词 + 视频章节 + 长停播自愈 + 5 大通用音频插件 `separation(200) → pitch(250) → equalizer(300) → dynamics(325) → reverb(350)` + 插件无关声效场景快照）
- **最高约束**：100% 遵守 [`docs/sprints/product-principles.md`](./product-principles.md)（v2.0）全部 **五大铁律**。

---

## 0. Milestone v1.0 愿景与 Sprint 10 目标

经过 Sprint 1–9，MiaoMusic 已从零构建出极简美学、全端一致、5 插件模块化音频架构的跨平台 B 站与音乐客户端。**Sprint 10 不再堆砌花哨大功能，而是聚焦「v1.0 每日主力使用零摩擦（Zero-Friction Daily Driver）」的最后 4 项真实高价值打磨**：
1. **Android 原生锁屏 / 通知栏 / 蓝牙耳机完整播控与拔耳机自动暂停（`WebPlaybackService.kt`）**：实查当前 Android `WebPlaybackService` 缺少 `onSkipToNext()` / `onSkipToPrevious()`、缺少封面图 `ALBUM_ART`、倍速写死 `1f` 且无耳机断开防外放保护；补齐后，小米 Pad 5 Pro 与 Android 手机彻底达到原生旗舰音乐 App 的熄屏随身听体验！
2. **视频简介富文本空降 & 评论 BV/AV 站内跳转与一键复制**：实查 `VideoDetailView.vue` 的 `简介` 目前仍是纯文本 `<p>{{ detail.description }}</p>`，且 `richText.ts` 尚未解析 `BV/av` 站内跳转；升级统一富文本后，简介里的歌单时间戳（`03:45 夜曲`）点一下即空降，简介与评论里提到的 `BV1xxxx` 点一下直接站内播放，评论里的和弦谱/歌词可一键复制！
3. **可选「单曲练唱记忆」（Law 5 严格默认关闭 `false`）**：开启后按 `(videoId, partId)` 自动记忆上次练唱倍速、关联声效场景（Sprint 9）与字幕偏移（Sprint 8），隔天回到同一首歌瞬间续接状态；关闭态零读写、零开销。
4. **v1.0 全站卫生收口与静谧「关于与诊断」**：彻底清扫 `HistoryPageView` / `WatchLaterView` 残留的封面旧删除浮标代码实现全站卡片 100% 统一纯净；在设置页末尾增设 Frame-07 只读 `关于与诊断`（含一键脱敏诊断摘要复制，0 遥测、0 凭据泄露），并执行 v1.0 黄金发布总门禁验收！

---

## 1. 宪章五大铁律合规审查表（Charter Laws 1–5 Alignment）

| 宪章铁律 | Sprint 10 严格落实方案 |
| :--- | :--- |
| **第一铁律：插件优先** | Core 继续保持 **0** 行 DSP 代码；「单曲练唱记忆」仅记录通用 `audioSceneId`（Sprint 9 插件无关场景 ID），绝不硬编码任何 `.mbplugin` 名称或参数。 |
| **第二铁律：A · 纯白美学** | 简介富文本时间戳/BV 链接采用极简下划线单色排版（与评论区一致）；清扫历史与稍后再看残留封面浮标实现全站 100% 纯净摄影；`关于与诊断` 严格 Frame-07 无框细线折叠行，**0 框套框、0 徽章汤**。 |
| **第三铁律：三端一等公民** | **Android Pad/Phone** 原生锁屏/蓝牙切歌/封面/拔耳机防外放；**Desktop Electron** 同步对齐 `MediaSession` 封面与倍速；**320px–1440px** 全视口双主题零溢出。 |
| **第四铁律：激进做减法** | 视频画布、首页、搜索、顶栏、主互动栏 **0 新增可见按钮**；评论 `复制` 收纳于克制操作行或轻文字按钮；诊断信息折叠收纳于设置页最底行。 |
| **第五铁律：选择权与默认关闭** | `rememberPerVideoPractice`（单曲练唱记忆）严格 **默认 `false`**（关闭态 0 SQLite 读写、0 自动覆写倍速/场景）。 |

### 本期明确「不做」清单（v1.0 纪律守卫）
- **不做** 任何遥测上报、账号分析埋点或非必要引导弹窗。
- **不重复造轮子**：`richText.ts` 已有评论时间戳与 `@` 解析、`HistoryPageView` 已有搜索与分组、`WatchLaterView` 已有「清除已看完」，仅在真实空白处精准增强。
- **不向** 诊断复制文本泄露任何 `SESSDATA`、`bili_jct`、Cookie、UID 或私密路径。

---

## 2. 范围划分（P0 vs P1）

| 优先级 | 模块 | 归属层 | 核心交付 |
| :--- | :--- | :---: | :--- |
| **P0** | 1. Android 原生锁屏/蓝牙完整播控与防外放 | **Mobile Native + Web**<br>`WebPlaybackService.kt` + `NativeTools.kt` + `useWebPlayerPage.ts` | 补齐 `ACTION_SKIP_TO_NEXT` / `ACTION_SKIP_TO_PREVIOUS` 回调链路；异步加载封面设置 `METADATA_KEY_ALBUM_ART` + 通知栏 `setLargeIcon`；同步真实 UP 主名与 `playbackRate`；注册 `ACTION_AUDIO_BECOMING_NOISY` 拔耳机/断蓝牙自动暂停。 |
| **P0** | 2. 简介富文本空降 & 评论 BV/AV 跳转与一键复制 | **Core**<br>`richText.ts` + `VideoDetailView` + `CommentItem` | 升级通用富文本解析器支持 `BV1[0-9A-Za-z]{9}` / `av\d+` 站内跳转与安全外部 `https://` 链接；接入视频 `简介`（点 `03:45` 空降、点 `BV` 站内播）；`CommentItem` 补充轻盈 `复制` 按钮复制评论纯文本（如歌词/和弦谱）。 |
| **P0** | 3. 可选「单曲练唱记忆」（默认关闭 `false`） | **Core**<br>`Settings` + `SQLite app_state` | 新增开关 `rememberPerVideoPractice`（默认 `false`）；开启后按 `(videoId, partId)` 持久化最近倍速、`audioSceneId` 与字幕偏移（LRU 上限 `100` 首），重访同一视频静默还原。 |
| **P0** | 4. v1.0 全站纯净收口 + 静谧「关于与诊断」 | **Core**<br>`History` + `WatchLater` + `Settings` | 清除 `HistoryPageView` 与 `WatchLaterView` 残留封面删除浮标代码，全站统一收口 `···` 菜单；设置页底部新增只读折叠行 `关于与诊断`（版本号/平台/已装插件列表/SQLite 统计 + 一键复制严格脱敏诊断摘要）。 |
| **P1** | `Ctrl+K` 快速打开「诊断信息」与「拔耳机暂停」同步桌面端 | **Core** | 命令面板支持输入「关于 / 诊断」直达设置诊断区；桌面与 Web 同步校验 `navigator.mediaSession.setPositionState` 倍速一致性。 |

---

## 3. 功能规格与验收标准（P0）

### 3.1 Android 原生锁屏 / 通知栏 / 蓝牙耳机完整播控与防外放 — P0

#### 用户故事
> 我把小米 Pad 5 Pro 或手机熄屏放桌上、戴着蓝牙耳机听歌或练唱时，希望双击耳机就能切下一首/上一首，锁屏通知栏能看到歌曲封面、UP 主名和准确的倍速进度；摘掉或断开蓝牙耳机时音乐自动暂停，绝不突然外放社死。

#### 技术与交互规格
1. **完整 `MediaSession` 回调与命令桥（`WebPlaybackService.kt` + `NativeTools.kt` + Web）**：
   - 在 `PlaybackState` 补齐 `ACTION_SKIP_TO_NEXT` 与 `ACTION_SKIP_TO_PREVIOUS`（依据前端传入的 `canNext` / `canPrev` 动态启用，避免无下一曲时误亮）。
   - `MediaSession.Callback` 补齐 `onSkipToNext()` → `NativeTools.command("next")` 与 `onSkipToPrevious()` → `NativeTools.command("prev")`，与现有 `play` / `pause` / `stop` / `seek` 共用同一桥接并接入 Web 端 250ms 防双触发去重窗口。
2. **真实封面图、UP 主名与实时倍速**：
   - 同步 `artist`（UP 主名）至通知栏 `setContentText` 及 `MediaMetadata.METADATA_KEY_ARTIST`；同步真实 `playbackRate`（默认 `1.0f`，练唱 `0.75×` 时传 `0.75f`）至 `PlaybackState.setState(..., rate)`，确保锁屏进度条与实际声音严丝合缝！
   - 当 `coverUrl` 变更时，在后台 IO 线程（非主线程！）下载并缩放（最大 `256×256` RGB_565/ARGB_8888，LRU 仅缓存当前 1 张防内存溢出）为 `Bitmap`，写入 `METADATA_KEY_ALBUM_ART` 与通知栏 `setLargeIcon`；拉取失败安全降级无封面，绝不崩溃或阻塞播放。
3. **拔耳机 / 断蓝牙防外放（`ACTION_AUDIO_BECOMING_NOISY`）**：
   - 在 `WebPlaybackService` 运行播放态时动态注册 `BroadcastReceiver` 监听 `AudioManager.ACTION_AUDIO_BECOMING_NOISY`，收到广播立即派发 `NativeTools.command("pause")`，并在 `onDestroy` 100% 注销防止 `Receiver` 泄漏！

#### 验收标准（AC）
- [ ] **AC-AND-1**：真机小米 Pad 5 Pro 播放队列/合集时，系统通知栏与锁屏卡片准确展示 **封面图 + 歌名 + UP 主名 + 上一首 / 播放暂停 / 下一首 + 实时进度**；点击通知栏/锁屏「下一首 / 上一首」及蓝牙耳机切歌准确切曲（`0` 双触发）。
- [ ] **AC-AND-2**：在 `0.75×` 慢速练唱时，锁屏进度条以 `0.75×` 同步推进不漂移；模拟/实测 `ACTION_AUDIO_BECOMING_NOISY` 触发自动暂停；服务销毁后 `0` 广播接收器泄漏、`0` WakeLock 泄漏、`0` Logcat 异常。

---

### 3.2 视频简介富文本空降 & 评论 BV/AV 站内跳转与一键复制 — P0

#### 用户故事
> 看演唱会全程、专辑合集或木吉他指弹教学时，UP 主常在「简介」里贴出 `03:45 夜曲`、`伴奏见 BV1xx411c7mD`，评论区热评里也常贴整段歌词和和弦谱；我希望点一下简介时间戳直接空降、点一下 `BV` 号直接站内打开、点一下「复制」就把热评里的和弦谱收进剪贴板！

#### 交互与解析规格
1. **升级共享富文本解析器（`richText.ts`）**：
   - 在现有 `timestamp` / `emote` / `mention` 基础上新增两类安全只读片段：
     - **`videoRef`**：精准识别独立 `BV1[0-9A-Za-z]{9}`（12 位标准 BV 号）与 `av\d{4,12}`（忽略大小写，避开普通英文单词误匹配），渲染为极简单色下划线内联按钮，点击直达 `/video/:id`！
     - **`link`**：仅识别 `https://` / `http://` 安全文本链接（用于 `简介`；展示简洁域名或原链接，经受控外部打开，**严禁 `javascript:` / `data:` 协议或 `v-html` XSS！**）。
2. **接入视频 `简介`（`VideoDetailView.vue`）**：
   - 将桌面端与移动端展开的 `简介` 纯文本升级为共享富文本渲染（保留原始换行 `white-space: pre-wrap`），点击其中任意 `01:23` / `1:02:30` 时间戳立即 `seek` 定位播放并平滑滚动至播放器可见，点击 `BV` / `av` 直接站内打开目标视频。
3. **评论轻盈 `复制` 动作（`CommentItem.vue`）**：
   - 在每条评论（根评论与子回复）底部操作行 `赞 · 回复` 右侧增加极简低存在感文字按钮 **`复制`**（点击将评论原始纯文本写入剪贴板并短暂切换为 `已复制` 1.5 秒，遵循最小触控热区、零额外图标堆砌）。

#### 验收标准（AC）
- [ ] **AC-TXT-1**：视频 `简介` 中的 `MM:SS` / `HH:MM:SS` 时间戳点击精准空降播放；简介与评论中的 `BV1xxxxxxxxx` / `av12345` 点击直接站内跳转播放；畸形/恶意脚本链接 100% 纯文本转义无 XSS。
- [ ] **AC-TXT-2**：评论区点击 `复制` 准确复制原评论文本并展示 `已复制` 即时反馈，不影响点赞/回复/删除布局与 `320px` 零溢出。

---

### 3.3 可选「单曲练唱记忆」（Law 5 严格默认关闭 `false`）— P0

#### 用户故事
> 我在反复练习一首吉他翻唱，每次打开它都要调成 `0.8×` 慢速、套上我的「KTV 练唱」声效场景、字幕偏移 `+0.5s`；我希望在设置里打开「单曲练唱记忆」后，每次回到这首歌自动还原我的专属练习状态，听别的普通视频则互不干扰。

#### 规格与门控
- SQLite `AppSettings.extra` 新增开关：**`rememberPerVideoPractice`**（设置页 `播放体验`：`单曲练唱记忆`，副标题：`按视频记住上次使用的倍速、声效场景与字幕偏移`，**默认 `false`**）。
- **OFF 态（默认）**：完全不读取、不写入任何单曲记忆记录（0 额外 I/O、0 意外改写倍速/插件）。
- **ON 态**：
  - 按 `(videoId, partId)` 在 SQLite `app_state`（key `per_video_practice_v1`，LRU 严格上限 `100` 条）轻量记录 `{ rate, audioSceneId, subtitleOffsetMs, updatedAt }`（仅当任一值偏离默认 `1.0× / null / 0` 时记录，恢复默认自动清理条目）。
  - 再次打开该视频分 P 时，静默应用对应 `rate`、`subtitleOffsetMs` 及已保存且仍存在的通用 `audioSceneId`（若场景已删则安全忽略），并在 `···` 顶部/轻提示一次 `已恢复单曲练习设置`。
  - 在设置页关闭该开关时保持安静，不破坏其他视频正常播放。

#### 验收标准（AC）
- [ ] **AC-MEM-1**：`rememberPerVideoPractice` 默认 `false`（关闭态 0 读取 0 写入）；开启后为视频 A 设定 `0.85×` + 声效场景 + `+0.5s` 偏移，切去视频 B 再切回视频 A（及完整重启后）精准还原；LRU 超过 100 条自动淘汰最老记录。

---

### 3.4 v1.0 全站纯净收口 & 静谧「关于与诊断」— P0

#### 规格
1. **最后两处残留封面浮标代码清扫**：
   - 彻底移除 `HistoryPageView.vue` 与 `WatchLaterView.vue` 中传给 `VideoTile` 的残留 `<template #actions>` 删除浮标按钮及对应死 CSS，统一使用全站单例 `···` 快捷菜单（`删除历史记录` / `移出稍后再看`），确保首页、动态、搜索、本地收藏、云端收藏、稍后再看、本地历史、云端历史、UP 空间 **9 大网格 100% 纯净无遮挡**！
2. **设置页静谧「关于与诊断」（Frame-07 折叠行）**：
   - 在 `SettingsPageView.vue` 最底部增加一条克制的细线折叠行 **`关于与诊断`**（默认收起，零首屏干扰），展开呈现只读细线表：
     - `版本`：`MiaoMusic v1.0.0`（桌面 Electron / Android）
     - `已安装插件`：动态列出所有已装 `.mbplugin` 名称与版本号（如 `5 个插件`）
     - `本地数据`：本地收藏夹数 · 练唱书签数 · 声效场景数 · 缓存大小
     - 底部轻量动作 **`复制诊断摘要`**（输出严格脱敏的纯文本环境摘要——**严格单元测试断言不包含 `SESSDATA`、`bili_jct`、`Cookie`、用户 token 或敏感路径**）。

#### 验收标准（AC）
- [ ] **AC-V10-1**：全站 9 大视频网格卡片封面 0 残留角落删除按钮，全部经 `···` 菜单稳定移除。
- [ ] **AC-V10-2**：设置页 `关于与诊断` 默认收起，展开信息准确；`复制诊断摘要` 经脱敏单元测试断言 0 凭据/隐私泄露。

---

## 4. Milestone v1.0 终极发布门禁（Desktop + Pad + Phone）

所有门禁须通过 `tool/perf-audit.mjs` + 全量自动化测试 + Linux AppImage 实测 + 真机小米 Pad 5 Pro 实机验收（6 视口 `320 / 360 / 390 / 710 / 1138 / 1440` × Light `#ffffff` & Dark `#141414` 双主题）：

| 门禁类别 | 检查项 | v1.0 硬性通过阈值（Hard Gate） |
| :--- | :--- | :--- |
| **五大宪章铁律总审** | 插件优先 / A · 纯白 / 三端一等 / 激进减法 / 默认关闭 | **0** Core DSP、**0** 复古按钮、**0** 封面遮挡浮标、所有新增可选开关默认 **`false`** |
| **Android 原生锁屏与防外放** | 小米 Pad 5 Pro 真机通知栏/锁屏/蓝牙切歌 + `BECOMING_NOISY` | 封面/歌名/UP/上中下切歌/倍速进度全部生效；**0** Receiver/WakeLock 泄漏 |
| **富文本安全与隐私脱敏** | 简介/评论 XSS 注入单测 + 诊断摘要脱敏单测 | **0** XSS 风险、**0** `SESSDATA`/`Cookie`/Token 泄露 |
| **60fps 与内存卫生** | `node tool/perf-audit.mjs` 全 12 组合 | **`rAF p99 <= 20ms`**；**`0`** 个 `> 50ms` 长任务；50 跳堆净增 **`<= 15%`** |
| **溢出、热区与盒模型** | `320px–1440px` 全视口双主题 + `check:ui-rules` | **`0px`** 横向溢出；手机热区 **`>= 44px`**；**`0`** 非 `border-box` |
| **运行时与冷启标杆** | Console / Unhandled Rejection / Android `logcat` / 冷启 | **0** 报错、**0** 崩溃、真机冷启 **`<= 850ms`** |
