# MiaoMusic Sprint 9 PRD（Draft）— 通用声效场景快照、本地歌词导入导出、视频章节与长停播自愈

- **文档状态**：Pre-Planning Draft（待 `sprint/9-...` 从 `main` 切出后移入 `docs/sprints/sprint-9-prd.md`）
- **负责角色**：Product Director (`studio-pm`)
- **前置基线**：Sprint 1–8（完整 B 站生态 + 「A · 纯白」美学 + 真极简默认关闭开关 + 全端人因与 60fps 门禁 + Hi-Res/4K 流 + 队列精控 + 大收藏库检索 + 双语字幕 + 5 大通用音频插件 `separation(200) → pitch(250) → equalizer(300) → dynamics(325) → reverb(350)`）
- **最高约束**：100% 遵守 [`docs/sprints/product-principles.md`](./product-principles.md)（v2.0）全部 **五大铁律**——插件优先、A · 纯白极简、三端一等公民、激进做减法与现代手势、用户选择权与默认关闭。

---

## 0. 产品愿景与 Sprint 9 目标

通过对 `kubuntu` 代码库只读排查，Sprint 1–8 已建成完整的 **5 插件音频母带链** 与 **B 站浏览/社区闭环**。在真实重度使用中，剩下 **4 项极具幸福感的「临门一脚」深层体验缺口**：
1. **通用「声效场景快照（Audio Chain Scenes）」— 100% 插件无关（Law 1 纯血！）**：如今拥有 5 个通用 `.mbplugin` 插件，在「深夜听歌」「KTV 练唱」「全部直通」之间切换需要点进多个插件页逐一开关；提供一套完全不认识具体 DSP、仅基于通用插件图快照的一键场景切换（外加 1 键 `全部直通`），让 5 插件生态真正好用如丝！
2. **外部 `.lrc` / `.srt` 歌词导入与 CC 字幕导出**：大量 B 站翻唱/现场视频缺少官方 CC 字幕；复用 Sprint 6 已建好的 `FileTransfer.ts`，让用户导入本地 `.lrc`（含同时间戳双语自动拆分）与 `.srt` 并按视频持久化至 SQLite，同时支持一键导出 B 站 CC 字幕为 `.lrc`。
3. **B 站官方视频章节（`view_points`）+ 一键「循环此章节」**：实查 `bilibili.rs` 已调用 `/x/player/wbi/v2` 却尚未解析 `view_points`；解锁后，1 小时歌单/演唱会/吉他教学视频立获进度条极细章节刻度、悬浮章节预览、章节列表跳播与一键「循环此章节」（严格受控于默认关闭开关 `showVideoChapters`，关闭态 **0 DOM、0 请求**）。
4. **长暂停 CDN 过期与断网切换无缝自愈 + 评论多图画廊**：实查 `WebPipeline.ts` 当前仅允许 `refreshBudget = 1` 且在码率微变时抛 `SOURCE_SELECTION_CHANGED`；全面加固长时间暂停后 `403/410` CDN 签名过期与 Wi-Fi/5G 切换自动续播自愈，并把评论单图预览升级为支持左右滑动/键盘切换的多图画廊（翻看多张吉他和弦谱图不再反复开关弹窗！）。

---

## 1. 宪章五大铁律合规审查表（Charter Laws 1–5 Alignment）

| 宪章铁律 | Sprint 9 严格落实方案 |
| :--- | :--- |
| **第一铁律：插件优先** | 「声效场景快照」严格**插件无关（Plugin-Agnostic）**——仅序列化/恢复通用 `ProcessingNodeSelection[]` 与参数快照（经由 `player.getGraph` / `player.setGraph` / `plugins.list`），Core **0** 处硬编码任何插件 ID 或 DSP 参数，自动兼容所有未来第三方 `.mbplugin`！ |
| **第二铁律：A · 纯白美学** | 场景行、章节列表、歌词导入导出均遵循 Frame-07/08 无框细线与 `#ffffff` / `#141414` 双镜美学；时间轴章节刻度仅为 `1px` 极细刻度点；**0 框套框、0 徽章汤、0 滚动 `backdrop-filter`**。 |
| **第三铁律：三端一等公民** | Desktop (`1440×900` 键鼠 + `Ctrl+K` 切场景 + `←/→` 画廊)、小米 Pad 5 Pro (`1138×710` / `710×1138` 触屏滑图 + 1 键切场景)、Phone (`390×844` / `360×800` / `320×640` 0 溢出与 `>= 44px` 热区)。 |
| **第四铁律：激进做减法** | 视频画布、首页默认态、搜索默认态、顶栏、观看页主互动栏 **0 新增可见按钮**；声效场景静谧收纳于 `[ ··· ] → 插件`；本地歌词导入导出静谧收纳于歌词面板头部；无章节视频 **0 章节 DOM**。 |
| **第五铁律：选择权与默认关闭** | 新增设置项 `showVideoChapters`（**默认 `false`**）——关闭态 **0 章节 DOM、0 额外 `/x/player/wbi/v2` 网络请求**；本地歌词导入导出完全门控于 `showSubtitles`（**默认 `false`**，关闭态 **0 DOM**）。 |

### 本期明确「不做 / 严禁引入」清单
- **不做** Core 硬编码预设（如在 Core 写死「点击开启 `org.miaobb.reverb` 的 KTV 预设」——所有场景均由用户基于任意已安装插件自由保存或一键全清直通，绝不破坏插件解耦！）。
- **不向** 评论列表主视图增加任何图片轮播控件或缩略图边框（仅升级点开后的全屏 Lightbox 画廊）。
- **不向** 视频画面新增常驻悬浮章节面板或按钮。

---

## 2. 范围划分（P0 vs P1）

| 优先级 | 模块 | 归属层 | 核心交付 |
| :--- | :--- | :---: | :--- |
| **P0** | 1. 通用声效场景快照（Audio Chain Scenes） | **Core（插件宿主层）**<br>`PlayerPluginList` + `SQLite` | 一键「全部直通（清空活跃节点）」；保存当前任意已启插件组合与参数为命名场景（持久化 SQLite `app_state` `audio_scenes_v1`，上限 20 组）；1 键切换/删除；自动兼容缺失/停用插件安全降级；接入 `Ctrl+K` 与 `.miaomusic.json` 备份迁移。 |
| **P0** | 2. 外部 `.lrc` / `.srt` 歌词导入与 `.lrc` 导出 | **Core**<br>`Subtitles` + `FileTransfer` | 门控于 `showSubtitles: true`：解析标准 `.lrc`（含多时间戳展开与同时间戳双语拆行）与 `.srt`（UTF-8/BOM 兼容），按 `(videoId, partId)` 持久化 SQLite `app_state`（LRU 上限 50 条）并完整联动点句跳播、单句循环与 `±5s` 偏移；支持将当前 CC/本地歌词导出为 `.lrc`。 |
| **P0** | 3. B 站官方视频章节（`view_points`）与章节循环 | **Core**<br>`native/core` + `Player` + `Queue` | `bilibili.rs` 解析 `/x/player/wbi/v2` `view_points`；设置开关 `showVideoChapters`（默认 `false`）；开启且视频含章节时，在进度条显示极细 `1px` 刻度与拖动章节名提示，并在 `WatchQueuePanel` / `PlayerQueuePanel` 展示无框 `章节` 标签与一键「循环此章节」。 |
| **P0** | 4. 长暂停 CDN 过期无缝自愈 + 评论多图画廊 | **Core**<br>`WebPipeline` + `CommentSection` | 加固 `WebPipeline.ts`：时间窗重置刷新预算（健康播放 `>= 30s` 恢复预算）、兼容编码流放宽非致命画质变更拦截、断网恢复 `online` 自动在精确 `positionMs` 无缝重连续播；升级 `CommentSection` Lightbox 支持同评论多图 `1 / N` 计数、触屏左右滑动与键盘 `←/→/Esc`。 |
| **P1** | 声效场景在 `.miaomusic.json` 备份中的导入/导出联动 | **Core**<br>`library` | 导出全量 JSON 备份时可选附带 `audioScenes` 字段，导入时非破坏性按名去重合并（兼容旧版 `schemaVersion: 1` 备份文件）。 |

---

## 3. 功能规格与验收标准（P0）

### 3.1 通用声效场景快照（Plugin-Agnostic Audio Chain Scenes）— P0

#### 用户故事
> 我在 MiaoMusic 上装了人声分离、升降调、均衡器、深夜动态与混响 5 个插件。白天练唱需要「分轨 + 降 2 半音 + 混响」，晚上躺平板听歌需要「深夜动态 + 柔和均衡」，有时又想一键「全部直通」听原声。我希望把调好的组合存成「声效场景」，以后点一下瞬间切换！

#### 架构与交互规格（严格 100% 插件无关）
1. **通用数据结构（SQLite `app_state` key `audio_scenes_v1`）**：
   ```ts
   interface AudioSceneSnapshot {
     id: string
     name: string // <= 32 chars
     createdAt: number
     nodes: Array<{
       pluginId: string
       nodeId: string
       parameters?: Record<string, number>
       configuration?: Record<string, unknown>
     }>
   }
   ```
   - 严禁在 Core 写入任何 `org.miaobb.*` 预设硬编码；完全读写 `services.player.graph()` 返回的通用节点拓扑与参数！
2. **极简入口（零新增主屏控件）**：
   - 在现有播放器 `[ ··· ] → 唱练与工具 → 插件`（`PlayerPluginList.vue`）底部（活跃处理链说明下方）新增安静的细线折叠/分区 **`声效场景`**：
     - 当 `nodes.length > 0` 时：提供一行极简动作 **`全部直通`**（1 键清空当前所有活跃插件节点恢复原声）与 **`保存当前为场景`**（行内无框底线输入场景名 + 保存，上限 20 个）。
     - 已保存场景以 Frame-08 细线行呈现（场景名 + 插件数量轻提示如 `3 个插件`，点击 1 键通过 `applyNodes` 应用；右侧微弱 `×` 删除）。
   - **安全降级**：若场景中某个 `.mbplugin` 已被用户卸载或停用，自动跳过该缺失节点应用其余可用节点，并给出清晰轻提示 `已应用「深夜听歌」（1 个已停用插件已跳过）`，绝不报错崩溃！
   - **`Ctrl+K` 联动**：存在活跃播放会话时，在命令面板中支持搜索并一键切换 `声效场景：{name}` 与 `全部直通`。

#### 验收标准（AC）
- [ ] **AC-SCN-1（第一铁律纯洁性）**：静态检索 Core 源码中场景相关模块对 `org.miaobb.*` 字符串引用数为 **`0`**；完全通过通用 `ProcessingNodeSelection[]` 读写。
- [ ] **AC-SCN-2（保存、切换与跨重启）**：任意启用 2–5 个插件调参后保存为场景，切「全部直通」后再 1 键恢复场景，全部节点顺序与参数精准还原；重启桌面与真机小米 Pad 5 Pro 场景列表 100% 持久化。
- [ ] **AC-SCN-3（降级韧性）**：停用/卸载场景内某插件后点击应用该场景，剩余插件正常生效、提示清晰、0 报错。

---

### 3.2 外部 `.lrc` / `.srt` 本地歌词导入与 `.lrc` 导出 — P0

#### 用户故事
> 很多小众独立音乐与日语吉他翻唱视频没有 B 站官方 CC 字幕，但我手头有 `.lrc` 或 `.srt` 歌词文件；我希望直接导入到这个视频里跟着练唱，并能把带官方 CC 字幕的歌导出成 `.lrc` 留档。

#### 规格与门控（严格受控于 `showSubtitles: true`）
1. **解析器（纯前端零依赖、全单元测试覆盖）**：
   - **`.lrc` 解析**：支持 UTF-8（含 BOM）、`[mm:ss.xx]` / `[mm:ss.xxx]`、单行多时间戳（如 `[00:12.00][01:45.00]副歌` 自动展开排序）、过滤元数据头（`[ti:]` `[ar:]` `[al:]` `[offset:]` 并应用全局 `[offset:ms]`）；当相邻两行拥有相同时间戳（误差 `<= 50ms`）时自动识别为**双语主副句**！自动补齐每行结束时间 `toMs = nextCue.fromMs`（末行取 `Math.min(durationMs, fromMs + 5000)`）。
   - **`.srt` 解析**：支持标准序号 + `HH:MM:SS,mmm --> HH:MM:SS,mmm` + 多行正文（去除危险 HTML 标签仅保留纯文本）。
   - **防畸形与大小护栏**：单文件限制 `<= 1 MB`、`<= 5000` 行；解析无有效时间戳时返回清晰中文错误提示，绝不卡死主线程。
2. **持久化与交互（仅 `showSubtitles === true` 渲染）**：
   - 在 `SubtitleLyricsPanel` 轨道选择栏右侧（或空字幕态下）提供极简无框文字动作 **`导入歌词`**（打开 `.lrc,.srt` 文件选择器，兼容 Electron 与 Android）与 **`导出 .lrc`**（有当前字幕/歌词时显示，复用 `FileTransfer.ts`）。
   - 导入后立即作为轨道 **`本地歌词（文件名）`** 激活，支持点击跳播、单句「循环此句」、关键词搜索、双语呈现与 `±5.0s` 时间轴偏移；按 `(videoId, partId)` 存盘于 SQLite `app_state`（`local_lyrics_v1`，LRU 保留最近 `50` 个视频分 P），并支持 `移除本地歌词`。
   - 当 `showSubtitles === false` 时，严格 **0 DOM 渲染**。

#### 验收标准（AC）
- [ ] **AC-LRC-1**：`showSubtitles: false` 时 0 DOM；开启后导入标准 `.lrc`（含多时间戳、双语同时间戳）与 `.srt` 均精准同步呈现，点击跳播与「循环此句」生效。
- [ ] **AC-LRC-2**：导入后的本地歌词在切换视频或重启应用后自动恢复；点击 `导出 .lrc` 生成标准合法 `.lrc` 文件；导入畸形/超大文件安全拦截报错、0 崩溃。

---

### 3.3 B 站官方视频章节（`view_points`）与一键「循环此章节」— P0

#### 用户故事
> 看 1 小时循环歌单、演唱会全程或 20 分钟吉他分段教学时，我想一眼看到进度条上的章节划分，拖动时看到对应歌名/段落名，在侧栏点一首歌名直接跳播，还能一键「循环此章节」反复练这一整首歌。

#### 后端与门控规格
1. **后端解析（`native/core/src/infrastructure/bilibili.rs`）**：
   - 在 `PlayerV2Data` 中补充解析 `view_points: Vec<RawViewPoint>`（提取 `type == 2` 或有效章节条目：`{ title: content, fromMs: from * 1000, toMs: to * 1000 }`，按 `fromMs` 升序排列并过滤空标题/非法区间），通过轻量方法 `video.chapters`（或合并至 `player.meta` 共享 `/x/player/wbi/v2` 缓存，**当同时开启字幕与章节时仅发 1 次上游 WBI 请求！**）暴露给前端。
2. **默认关闭门控（Law 5 严守）**：
   - SQLite `AppSettings.extra` 新增开关：**`showVideoChapters`**（设置页 `界面精简`：`视频章节与进度分段`，副标题：`在带章节的长视频上显示分段刻度与章节目录`，**默认 `false`**）。
   - **OFF 态（默认）**：**0** 章节 DOM、**0** 时间轴刻度、**0** `/x/player/wbi/v2` 上游请求（若 `showSubtitles` 同为 `false`）。
   - **ON 态且当前视频 `chapters.length > 0`**（无章节视频仍为 **0 DOM**！）：
     - **进度条极细刻度**：在 `.timeline-track` 上绘制 `1px` 极细半透明章节分隔点；拖动或悬停进度条时在时间提示旁静谧呈现当前章节标题（如 `04:50 · 夜曲`）。
     - **章节目录与一键循环**：在 `WatchQueuePanel` 与 `PlayerQueuePanel` 自动增加无框 **`章节`** 标签，列举 `01 00:00 前奏`、`02 01:12 晴天`……点击直接跳播，每行右侧静谧 `Repeat` 图标一键设定 `[chapter.fromMs, chapter.toMs]` 区间循环！

#### 验收标准（AC）
- [ ] **AC-CHP-1**：`showVideoChapters` 默认 `false`（关闭态 0 DOM、0 `/x/player/wbi/v2` 请求）；开启后在无章节视频仍 0 DOM。
- [ ] **AC-CHP-2**：开启后在带 `view_points` 的视频上准确呈现 `1px` 时间轴刻度、拖动章节标题预览、`章节` 目录跳播与一键「循环此章节」。

---

### 3.4 长暂停 CDN 过期自愈 + 评论多图画廊 — P0

#### 规格
1. **播放流长暂停自愈与断网恢复（`WebPipeline.ts`）**：
   - **时间窗刷新预算**：取代写死的单次 `refreshBudget = 1`——每次成功稳定播放 `>= 30s` 自动恢复刷新配额（窗口上限防死循环，如 60 秒内最多 2 次），彻底解决平板暂停几小时/隔夜恢复播放遭遇 B 站 CDN 签名 `403/410` 报错的问题。
   - **容错流切换**：刷新获取新签名 URL 时，若新流清晰度/码率微调但编解码与声道兼容，平滑无缝接续（不再因 `SOURCE_SELECTION_CHANGED` 粗暴失败），并在精确 `positionMs` 恢复播放，提示轻 HUD `已重新连接媒体流`。
   - **网络切换自愈**：监听 `window 'online'` 事件——若播放器因断网/切换 Wi-Fi 暂停报错，网络恢复后允许自动尝试 1 次静默续连或一键重试直接从断点继续。
2. **评论多图画廊 Lightbox（`CommentSection.vue`）**：
   - 保持评论列表主视图零改动；点击评论中任意一张配图时，将 `lightboxImages: string[]` + `lightboxIndex: number` 传入现有全屏极简黑色 Lightbox：
     - 多图（`length > 1`）时：顶部轻展示等宽计数 `1 / 3`、左右轻切换按钮（桌面）与跟手水平轻扫（`>= 45px`，Pad/Phone）、键盘 **`←` / `→`** 切图 + **`Esc`** 关闭 + 单击空白处关闭；支持图片双击/点击 `1× ↔ 2×` 清晰缩放查看曲谱文字。
     - 单图（`length === 1`）时保持极致干净无多余箭头与计数。

#### 验收标准（AC）
- [ ] **AC-RES-1**：单测与模拟 `403` / 隔夜多轮过期及码率微变刷新场景，播放器自动重解析并在精确 `positionMs` 无缝恢复（`0` 假死、`0` `SOURCE_SELECTION_CHANGED` 崩溃）；连续失败达到窗口上限时安全进入可重试错误态不死循环。
- [ ] **AC-GAL-1**：含多张配图的评论点开后支持 `1 / N` 计数、手势左右滑图、`←/→/Esc` 键盘导航与 `2×` 缩放看谱；单图无多余箭头；关闭归还焦点无溢出。

---

## 4. 三端美学与硬性性能门禁（Desktop + Pad + Phone）

所有门禁须通过 `tool/perf-audit.mjs` + 全量自动化测试 + 真机小米 Pad 5 Pro 实测验证（Desktop `1440×900`、Pad `1138×710` / `710×1138`、Phone `390×844` / `360×800` / `320×640`，Light `#ffffff` & Dark `#141414` 双主题）：

| 门禁类别 | 检查项 | 硬性通过阈值（Hard Gate） |
| :--- | :--- | :--- |
| **插件第一铁律** | 声效场景模块插件无关性静态检查 | Core 场景代码中 `org.miaobb.*` 硬编码引用数为 **`0`** |
| **真极简与默认关闭** | 默认开箱态截屏与网络拦截核查 | `showVideoChapters` 默认 **`false`**；默认态首页/搜索/视频画布/主互动栏 **0 新增可见按钮**；关闭 `showSubtitles` & `showVideoChapters` 时 `/x/player/wbi/v2` 请求数为 **`0`** |
| **解析与自愈韧性** | 畸形 `.lrc`/`.srt` + 连续 `403` CDN 过期回归测试 | **0** 未捕获异常、**0** 死循环刷新、**0** 崩溃 |
| **60fps 与内存卫生** | `node tool/perf-audit.mjs` 全 12 组合 | **`rAF p99 <= 20ms`**；**`0`** 个 `> 50ms` 长任务；50 跳堆净增 **`<= 15%`** |
| **溢出、热区与盒模型** | `320px–1440px` 全视口双主题 + `check:ui-rules` | **`0px`** 横向溢出；手机热区 **`>= 44px`**；**`0`** 非 `border-box` |
| **运行时纯净度** | Console / Unhandled Rejection / Android `logcat` | **0** 报错、**0** 崩溃、真机冷启 **`<= 1000ms`** |
