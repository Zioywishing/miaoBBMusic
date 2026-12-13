# MiaoBili Sprint 19 PRD — 直播间多线路与全屏体验闭环、动态全形态阅读与评论错误人性化、多集批量离线缓存

- **分支**：`sprint/19-bili-core-depth`（基于 `main` `a5f7ee0`）
- **日期**：2026-12-14
- **产品合规基线**：
  - 《MiaoBili 产品宪法》Law 1–6（`docs/sprints/product-principles.md` v2.1）
  - 《MiaoBili 产品需求论证铁律（4 问准入门槛）》（`docs/product/feature-rigor-audit.md` 第四章）
  - 《MiaoBili Studio UI/UX Craft Skill》（`docs/design/ui-craft-skill.md` Design System v3.0）
- **核心纪律**：实地核查源码、零重复立项、零假本地过滤、零新增顶栏 Tab、零新增设置开关，聚焦 **3 个 100% 真实服务端与高频刚需闭环支柱**。

---

## 0. 最新 `main`（`a5f7ee0`）实地源码盘点与候选淘汰记录

撰写本 PRD 前已完成全仓只读源码核验，明确排除所有已上线项与低频伪需求：

| 候选方向 | 实地源码排查证据 | 最终裁决 |
| :--- | :--- | :--- |
| **动态页 `type=all\|video`、UP 头像条筛选（`host_mid`）、动态点赞** | `apps/web/src/pages/following/components/FollowingPageView.vue`、`bilibili.rs:4644` (`following_dynamic_feed`)、`L4720` (`dynamic_like` `/x/dynamic/feed/operate/thumb`) **均已完整上线** | ❌ **淘汰（已建成，严禁重复立项）** |
| **播放页官方视频章节分段（`view_points`）** | `bilibili.rs:3700` (`video_chapters`)、`WatchQueuePanel.vue`、`PlayerView.vue`（进度条刻度 + `videoshot` 章节标题 + 跳转列表）**已完整上线** | ❌ **淘汰（已建成，严禁重复立项）** |
| **稍后再看「清除已看完（`viewed=true`）」与「播放全部 / 加入队列」** | `WatchLaterView.vue:75-100`、`bilibili.rs:4044` (`watch_later_clear_viewed`) **已完整上线**；仅缺极低频「全部清空（`toview/clear`）」不足以单列支柱 | ⏸️ **入 Non-Goals（频次过低，不凑数）** |
| **直播间多线路 CDN + 全屏手势 + 真实关注态 + SC 与简介** | 核实 4 处真实半成品断层：`useLiveRoomPage.ts:87` `following` 恒初始化 `false` 从未拉真实关注态；`bilibili.rs:5588-5637` 已拉多条 CDN `urls` 却只吐 1 条无换线能力；`LiveRoomView.vue` 缺全屏亮度/音量手势且未展示已解析的 `detail.description`；`LiveDanmakuClient.ts:125-171` 丢弃 `SUPER_CHAT_MESSAGE` | ✅ **入选 Pillar 1（P0）** |
| **动态全形态补齐（直播/番剧动态 + 长图文专栏全文阅读）+ `-404` 评论人性化错误** | `bilibili.rs:8959-8977` 静默丢弃 `DYNAMIC_TYPE_LIVE_RCMD` 与 `DYNAMIC_TYPE_PGC`（全仓 `0 hits`）；`L8856-8877` 专栏/长图文仅截断 ~150 字摘要无全文阅读；Sprint 18 小米平板实测 `CommentSection.vue:385-388` 直接裸露 `Bilibili returned API code -404: 啥都木有` | ✅ **入选 Pillar 2（P0）** |
| **离线缓存多 P / 合集 / 剧集批量选集缓存 + 离线连播** | `PlayerView.vue:2828-2870` 的 `缓存到本地` 仅能缓存当前播放的单 1 集，30P 教程或 12 集纪录片需逐集点播 30 次；`DownloadsPageView.vue` 已完成列表缺离线连续播放队列 | ✅ **入选 Pillar 3（P0）** |

---

## 一、Pillar 1：直播间深度观影与互动闭环（多线路 CDN 切换 + 全屏触控亮度/音量手势 + 真实关注态 + SC 与简介）（P0）

### 1.1 四问产品准入论证（Mandatory 4-Question Gate）

| 闸门问题 | 严格书面论证 |
| :--- | :--- |
| **Q1. 真实用户场景与触发频次** | **解决直播间 4 个每日真实痛点**：(1) B 站单条直播 CDN 节点卡顿/转圈时，**切换备用线路（主线 / 备线 2 / 备线 3）**是直播观众最高频的救命操作；(2) 当前点进**已关注主播**的直播间，右上角按钮竟然永远显示「关注」（`useLiveRoomPage.ts:87` 真实 Bug）；(3) 平板/手机全屏夜间看直播时，VOD 已有左滑亮度/右滑音量手势，切到直播间手势突然失灵；(4) 热门直播间观众发送的 SC（醒目留言）被静默丢弃，主播置顶公告/简介已拉取却无处可看。 |
| **Q2. 数据完整性 100% 诚实** | **100% 真实 B 站官方接口与实时流数据**：多线路来自 `/xlive/web-room/v2/index/getRoomPlayInfo` 原生 `codec.url_info[]`（经过 Rust SSRF-safe 本地媒体代理注册）；关注状态在登录态下调用既有真实 `fetch_following_status(uid)`（`bilibili.rs:2675`）；SC 醒目留言直接解析官方直播 WebSocket `SUPER_CHAT_MESSAGE` 指令（严格遵守全站黑名单过滤）；直播简介与开播时间直接取 `/room/v1/Room/get_info` 真实字段。零模拟、零伪造。 |
| **Q3. Core vs. Plugin 与 Law 6 边界** | **100% 纯血 B 站直播观影与实时互动核心能力**：零音频 DSP 插件、零音乐/K 歌漂移。 |
| **Q4. 三端像素成本、触屏可达性与默认关闭门槛** | **0 新增顶栏、0 新增设置开关**（手势直接复用既有 `enablePlayerGestures` 开关）：(1) 线路切换按钮仅在 `lines.length > 1` 时呈现于画质按钮旁（单线路 `0 DOM`）；(2) 全屏手势静止态 `0 DOM`，严格隔离桌面鼠标与 `28px` 边缘返回，且非全屏不劫持纵向滚动；(3) 直播简介默认折叠为锚点栏下 1 行轻质可展开摘要（无简介时 `0 DOM`）。三端经「直播 / 搜索 → 直播 / 历史 / 动态」自然进入。 |

### 1.2 功能与接口规格

1. **Rust 真实关注态 + 开播时长 + 多线路 CDN 代理（`native/core/src/infrastructure/bilibili.rs` & `native/host/src/host.rs`）**：
   - `live_room_detail`（`bilibili.rs:5470-5520`）：
     - 补充解析 `/room/v1/Room/get_info` 的 `live_time: String`（如 `"2026-12-14 08:30:00"`，未开播或 `"0000-00-00 00:00:00"` 时为 `None`）→ `live_start_ts: Option<u64>`；
     - 当已登录且 `info.uid` 有效时，并行调用既有 `self.fetch_following_status(&info.uid)` 返回真实 `following: bool`（未登录为 `false`）。
   - `live.playInfo`（`native/host/src/host.rs`）：
     - 将 `bilibili.rs:5636` 已返回的 `urls: Vec<String>`（最多取前 4 条去重有效 CDN 节点）全部注册到 SSRF-safe 媒体代理，返回：
       - 保留向后兼容字段 `sourceId`、`streamUrl`（对应第 0 条主线）；
       - 新增 `lines: Array<{ index: number; label: string; sourceId: string; streamUrl: string }>`（标签克制统一：`主线` / `线路 2` / `线路 3` / `线路 4`，不暴露晦涩域名）；
       - `live.releasePlay` 支持按批次或 `sourceIds` 一次性安全释放该房间关联的所有代理句柄，确保离开直播间零泄漏。

2. **前端多线路切换与故障快捷换线（`useLiveRoomPage.ts` & `LiveRoomView.vue`）**：
   - `useLiveRoomPage.ts`：
     - `loadRoom` 加载完 `roomDetail` 后立即用真实 `info.following` 初始化 `following.value`（彻底修复已关注却显示「关注」的 Bug）；
     - 维护 `lines` 与 `currentLineIndex`（切画质时重置回 `0` 主线）；新增 `selectLine(index)` 无刷新直接将 `LiveStreamPlayer` 切到目标线路的代理 URL，保留弹幕 WS 连接不断流！
     - 当流报错（`streamError`）且存在其他未尝试备用线路时，在画面错误层提供「切换至线路 N」+「刷新流」双操作，一键摆脱坏节点。
   - `LiveRoomView.vue`：
     - 仅当 `model.lines.length > 1` 时，在控制栏「画质」按钮左侧渲染同风格极简文字按钮（当前线路名如 `主线`），点击弹出 `Surface-3` 向上菜单选择线路（与画质菜单互斥打开，点外部/Esc 关闭）；
     - 主播信息行补充极简开播时长（如 `· 已播 2 小时 15 分`，仅 `isLive && liveStartTs` 时显示，1 分钟刷新，无高频定时器）；
     - 若 `detail.description` 非空，在主播栏下方提供 Design System v3.0 极简可折叠「直播间简介」（默认收起，单行截断 + 展开/收起，无简介 `0 DOM`）。

3. **直播间全屏触控亮度 / 音量手势（`LiveRoomView.vue`）**：
   - 与 `PlayerView.vue` 共用同一套严格防冲突手势准则（遵守 `settingsStore.enablePlayerGestures`）：
     - 仅响应 `pointerType === touch | pen`，**100% 忽略桌面鼠标**；
     - **仅在 `fullscreen === true` 时启用**（非全屏保持原生页面与聊天栏纵向滚动零冲突！直播无进度条故不启用横滑 seek）；
     - `28px` 四边系统手势护城河 + 忽略 `.live-controls` / 弹窗区域 + 多指安全取消 + `>12px` 垂直位移锁轴（`|dy| >= |dx| * 1.25`）；
     - 左半屏上下滑 → 调节直播画布静态遮罩亮度（`15%–100%`，下限锁定 `15%` 严防全黑，零 `WRITE_SETTINGS` 权限）；
     - 右半屏上下滑 → 调节直播音量（`0%–100%`，自动取消静音）；
     - 画面中上方柔和暗色胶囊浮层（`Sun` / `Volume2` 图标 + `4px` 进度条 + `tabular-nums` 百分比），松手 `400ms` 淡出。

4. **SC 醒目留言支持（`LiveDanmakuClient.ts` & `LiveRoomView.vue`）**：
   - `parseLiveCommand` 新增解析 `SUPER_CHAT_MESSAGE`（与 `SUPER_CHAT_MESSAGE_JPN`），提取 `uid`、`uname`、`text`（`data.message`）、`price`（人民币元，整数 `tabular-nums`）、`timestamp`，映射为 `LiveChatMessage { kind: superchat, price, ... }`；
   - `pushChatMessage` 同样对 SC 执行全站黑名单检查（`isUpBlocked` / `isDanmakuBlocked`）；
   - `LiveRoomView.vue` 聊天栏中将 `kind === superchat` 渲染为克制的 Design System v3.0 `Surface-2` 圆角 `10px` 强调卡片（顶部发送者 + `¥{price}` 柔和 `--accent` 数值，正文清晰 1.5 行高，绝不使用刺眼大色块）。

### 1.3 验收标准
- [ ] 打开已关注主播的直播间，关注按钮正确显示「已关注」；打开未关注主播显示「关注」且切换后同步 B 站。
- [ ] 在多线路直播间可点击控制栏 `主线 / 线路 2 / 线路 3` 平滑换线，实时弹幕 WebSocket 保持不断连；离开直播间代理句柄 100% 释放。
- [ ] 平板/手机全屏看直播时，左半屏上下滑丝滑调亮度（最低 15%）、右半屏上下滑丝滑调音量，边缘 28px 返回不冲突、桌面鼠标不触发、非全屏不抢滚、关闭设置开关后完全禁用。
- [ ] 聊天栏正确渲染 `SUPER_CHAT_MESSAGE` 醒目留言卡片（受黑名单约束），有直播简介时可展开/收起，无简介 0 DOM。

---

## 二、Pillar 2：动态流全内容形态闭环（直播/番剧动态 + 长图文专栏全文阅读 + 评论 `-404` 全面人性化）（P0）

### 2.1 四问产品准入论证（Mandatory 4-Question Gate）

| 闸门问题 | 严格书面论证 |
| :--- | :--- |
| **Q1. 真实用户场景与触发频次** | **修补动态流内容残缺与真机裸露英文报错**：(1) 关注的主播开播（`DYNAMIC_TYPE_LIVE_RCMD`）或追的番剧/官号更新（`DYNAMIC_TYPE_PGC`）是关注动态流里极其高频的动态形态，目前被 `bilibili.rs:8976` 直接丢弃导致用户漏看更新；(2) UP 主发的长图文动态/专栏（`DYNAMIC_TYPE_ARTICLE` / 长 `opus`）目前只显示 150 字残缺摘要，想看完整文字和攻略配图只能跳外部浏览器；(3) Sprint 18 小米平板真机实测发现，点击已删除动态通知时评论区直接展示 `Bilibili returned API code -404: 啥都木有`，严重损害产品质感。 |
| **Q2. 数据完整性 100% 诚实** | **100% 真实 B 站官方动态数据与详情接口**：直播/番剧动态直接解析官方 `/x/polymer/web-dynamic/v1/feed/all` 与 `feed/space` 原生 `major.live_rcmd` / `major.pgc` 载荷；长图文/专栏全文调用真实 `GET /x/polymer/web-dynamic/v1/detail?id=<id>&features=itemOpusStyle` 按需懒加载（零预拉浪费）；评论错误码严格按 B 站真实错误码语义映射（`-404`/`12022`/`12002`），不掩盖真实异常也不吐英文底层栈。 |
| **Q3. Core vs. Plugin 与 Law 6 边界** | **100% 纯血 B 站动态社区与内容阅读核心能力**：全站复用既有 `/live/:roomId`、`/video/ep...`、`UiDrawer`、Top-Layer Lightbox 与 `CommentSection`，零插件/零音乐漂移。 |
| **Q4. 三端像素成本、触屏可达性与默认关闭门槛** | **0 新增顶栏、0 新增设置开关、普通短动态 0 新增像素**：直播/番剧动态沿用动态流统一附卡布局；仅专栏/被截断的长图文动态在正文底部出现 1 个轻质「阅读全文」文本按钮，点击呼出 `UiDrawer`（桌面/Pad 右抽屉、手机底部 `82dvh` Bottom Sheet，无重复标题），阅读完可一键切至评论抽屉。三端从 `/following` 与 `/space/:mid` 自然直达。 |

### 2.2 功能与接口规格

1. **Rust 动态解析补全 `live_rcmd` & `pgc`（`native/core/src/infrastructure/bilibili.rs:8820-9015`）**：
   - **`DYNAMIC_TYPE_LIVE_RCMD`**：
     - 解析 `major.live_rcmd.content`（JSON 字符串内嵌 `live_play_info`：`room_id`, `title`, `cover`, `area_name`, `parent_area_name`, `live_status`, `online`, `watched_show.text_large`）；
     - 映射为 `DynamicFeedItem` 新形态 `kind = "live"` + `live: Option<DynamicLiveAttachment>`（同样在 `orig` 转发原动态中支持）；保留正常点赞与 `comment_id_str`/`comment_type` 评论能力。
   - **`DYNAMIC_TYPE_PGC` / `DYNAMIC_TYPE_PGC_UNION`**：
     - 解析 `major.pgc`（`epid`, `season_id`, `title`, `cover`, `badge.text`, `stat.play`, `stat.danmaku`）；
     - 映射为 `kind = "pgc"` + `pgc: Option<DynamicPgcAttachment>`（同时支持转发原动态），点击跳转 `/video/ep<epid>`（若 `epid == 0` 则 `/video/ss<season_id>`）。
   - **长图文/专栏标记**：
     - 当 `dyn_type == "DYNAMIC_TYPE_ARTICLE"`，或 `major.opus` 存在标题/摘要截断特征（如 `summary.text` 末尾含省略号或 `opus.jump_url` 指向 `/opus/` 且有标题/多段内容）时，标记 `has_full_article: bool = true`。

2. **Rust 长图文/专栏详情接口（IPC `dynamic.detail`）**：
   - 新增 `dynamic_detail(&self, dynamic_id: &str) -> Result<DynamicArticleDetail, BilibiliError>`：
     - 调用 `GET /x/polymer/web-dynamic/v1/detail`（query：`id=<dynamic_id>`, `features=itemOpusStyle`, `timezone_offset=-480`）；
     - 解析 `module_dynamic.major.opus` 或 `opus.content.paragraphs[]`（完整支持 `PARA_TYPE_TEXT` 富文本节点、表情、BV/ep 链接、`PARA_TYPE_PIC` 高清插图列表、`PARA_TYPE_LINE` 分隔线、`PARA_TYPE_QUOTE` 引用块；若上游未返回 `paragraphs` 则优雅回退完整 `desc.text` + 全部 `pics`），返回安全结构化块列表 `blocks: Vec<ArticleBlock>`（前端零 `v-html` 渲染，100% XSS 安全！）；
     - 同步返回 `comment_id_str`、`comment_type`、`comment_count` 供抽屉内一键打开评论。

3. **前端动态附卡与长文阅读抽屉（`DynamicFeedCard.vue` & `DynamicFeedList.vue`）**：
   - `DynamicFeedCard.vue`：
     - 渲染 `item.live` 附卡（Design System v3.0 `Surface-2` 圆角 `10px` 横排/宽卡，`16:9` 纯摄影封面 + 标题 + `--live` 圆点 `直播中` / 静音 `已下播` + 分区 + 观看数），点击直达 `/live/:roomId`；
     - 渲染 `item.pgc` 附卡（`16:9` 封面 + 剧集标题 + 静音徽章如 `番剧`/`纪录片` + 播放量），点击直达 `/video/ep<epid>`；
     - 当 `item.hasFullArticle` 为真时，正文下方展示轻质「阅读全文」按钮，点击触发 `DynamicFeedList` 打开长文阅读 `UiDrawer`（清晰排版 CJK `1.65` 行高、段落间距、可点击图片呼出 Top-Layer Lightbox、富文本 BV/番剧站内跳转、底栏提供「查看评论 (N)」无缝切换到评论抽屉）。

4. **评论与动态错误映射全面人性化（修复 Sprint 18 小米平板真机 `-404` 暴露缺陷）**：
   - Rust（`bilibili.rs`）与前端（`CommentSection.vue:383-394` & `utils/errorMessage.ts`）：
     - 识别 B 站评论/动态删除或关闭错误码（`-404` / `12022` / 含 `"啥都木有"` → `COMMENT_NOT_FOUND`：「原动态或评论区已不存在」；`12002` / `12051` / `12052` → `COMMENT_CLOSED`：「该内容已关闭评论区」）；
     - 对于「原动态或评论区已不存在」与「已关闭评论区」这类确定性终态，展示柔和空/提示态且**不显示无效的「重试」按钮**；
     - 前端全面拦截任何以 `Bilibili returned API code` 开头的原始英文错误串，确保用户界面 100% 呈现可读中文提示。

### 2.3 验收标准
- [ ] 在 `/following` 与 `/space/:mid` 动态流中，真实展示关注 UP 主的直播开播动态（点击直达 `/live/:roomId`）与番剧更新动态（点击直达 `/video/ep...`），不再静默消失。
- [ ] 遇到专栏或长图文动态，点击「阅读全文」弹出 `UiDrawer` 加载完整段落与高清配图（零 `v-html`），图片支持 Top-Layer Lightbox 预览，底部可一键切换查看该动态评论。
- [ ] 在 `/messages` 点击已删除动态的通知打开评论抽屉，清晰显示「原动态或评论区已不存在」（绝不出现 `Bilibili returned API code -404: 啥都木有`）。
- [ ] 桌面/Pad/手机 `320px` 深浅双色下动态附卡与阅读抽屉排版舒适、零溢流、零重复标题。

---

## 三、Pillar 3：离线缓存多 P / 合集 / 剧集批量选集缓存与离线连播（P0）

### 3.1 四问产品准入论证（Mandatory 4-Question Gate）

| 闸门问题 | 严格书面论证 |
| :--- | :--- |
| **Q1. 真实用户场景与触发频次** | **解决平板/手机离线看长教程与追剧的核心痛点**：小米平板 5 Pro 和手机用户坐高铁/飞机或通勤前，最常缓存的恰恰是**多 P 网课/教程（10–50P）**、**UGC 连载合集**或**纪录片/番剧剧集（6–24 集）**。目前 `PlayerView.vue:2828-2870` 每次只能缓存当前播放的那 1 集，想缓 10 集必须手动切集点播 10 次、开 10 次菜单！且在 `/downloads` 点开已缓存分集播放完后，不会自动续播下一集已缓存内容。 |
| **Q2. 数据完整性 100% 诚实** | **100% 完整选集数据与真实队列状态**：选集列表直接来自当前视频已加载的完整 `parts[]` / `season.episodes[]`（一次性全量数据，零分页截断），每一项实时比对 `downloadsStore` 标注真实状态（`已缓存` / `下载中` / `未缓存`，已缓存与下载中的条目自动禁用防重复占用配额）；批量入队逐项调用真实 `downloads.start` 并受既有配额与断点续传引擎约束；若触达存储上限诚实停止并提示已成功入队数与空间不足原因。 |
| **Q3. Core vs. Plugin 与 Law 6 边界** | **100% 纯血 B 站离线视频/音频观看核心能力**：零 DSP、零音乐/K 歌漂移。 |
| **Q4. 三端像素成本、触屏可达性与默认关闭门槛** | **0 新增顶栏、0 新增设置开关、单 P 视频 0 新增像素**：单 P 视频打开 `[···] → 缓存到本地` 保持原样零变化；仅当视频含多 P（`parts.length > 1`）或同合集/剧集（`seasonEpisodes.length > 1`）时，在既有 `download-panel` 抽屉内自然呈现紧凑选集勾选清单；`/downloads`「已完成」Tab 仅在 `completedCount >= 2` 时于列表顶部右侧提供 1 枚轻质「全部连播」按钮。三端均从播放器 `[···] → 缓存到本地` 与「设置/导航 → 离线缓存」直达。 |

### 3.2 功能与接口规格

1. **多 P / 合集 / PGC 剧集批量入队能力（`PlayerView.vue` & `useWebPlayerPage.ts` & `native/host/src/host.rs`）**：
   - **PGC 分集缓存兼容性核实（`native/host/src/host.rs`）**：确保 `downloads_start` 遇到 `ep<id>` 类 PGC 视频 ID 时同样能正确走 `get_pgc_play_url` 拉取免费/有权限的 DASH 音视频流进行离线缓存（若遇大会员/版权受限无法下载，诚实标记该任务失败并显示人类可读中文原因，绝不卡死队列！）。
   - **播放器「缓存到本地」面板升级（`PlayerView.vue:2828-2870`）**：
     - **单集视频（`parts.length <= 1 && seasonEpisodes.length <= 1`）**：保持现有极简界面不变（选择清晰度 + 缓存完整视频 / 仅缓存音频）。
     - **多集视频（多 P 优先；单 P 但归属 UGC 合集或 PGC 剧集时使用合集/正片选集）**：
       - 上方保持「选择清晰度」与模式切换（`视频` / `仅音频` 紧凑 `Surface-2` 分段，减少底部双按钮拥挤）；
       - 中间呈现可滚动选集勾选列表（每行显示集号/分 P 标题 + 时长 `tabular-nums` + 真实缓存态标签 `已缓存` / `下载中`；默认预勾选当前正在播放的未缓存集，已缓存/下载中行不可重复勾选）；
       - 列表头部提供「全选未缓存 / 取消全选」快捷切换与已选计数（单次批量上限安全钳制如 `<= 30` 集，防误点把 200P 课程瞬间塞爆存储）；
       - 底部柔和胶囊主按钮：`缓存已选 {N} 集`（`N === 0` 时禁用），点击后按顺序逐项调用 `services.downloads.start(...)`（串行/限流入队防瞬间打爆 B 站风控 `-412`），完成后弹轻提示「已将 N 集加入离线缓存队列」（若因配额满部分入队，诚实提示「已加入 X 集，剩余 Y 集因存储空间不足未添加」）。

2. **离线缓存页「离线连播」（`DownloadsPageView.vue` & `useDownloadsPage.ts`）**：
   - 在 `/downloads`「已完成」Tab，当 `completedCount >= 2` 时，于 Tab 行右侧提供 1 枚轻质「全部连播」按钮（`320px` 紧凑对齐不挤压）；
   - 点击「全部连播」或点击已完成列表中的某一集时：
     - 「全部连播」将所有已完成离线项按列表顺序写入 `queueStore`（标记离线源）并立即从第 1 项起播，播完自动续播下一项已缓存内容（即使完全断网/飞行模式也能整套连看！）；
     - 单击某一项继续保持单集直播（或在同 `videoId`/同系列有多集已缓存时自然将其余已缓存分集顺位入队，断网无缝连播！）。

### 3.3 验收标准
- [ ] 在多 P 教程视频、UGC 合集或免费 PGC 纪录片播放页打开 `[···] → 缓存到本地`，可见全部选集与真实「已缓存 / 下载中」状态，支持勾选多集一键批量入队，单 P 视频保持原极简样式（0 额外 UI）。
- [ ] 已缓存或正在下载的分集无法重复勾选；触达配额上限时诚实反馈已成功数与空间不足提示，无半残孤儿文件。
- [ ] 在 `/downloads` 「已完成」列表拥有 `>= 2` 项缓存时，点击「全部连播」将已缓存项构建播放队列并连续播放，断网环境下自动续播下一集。
- [ ] 桌面/Pad/手机 `320px` 深浅双色下缓存抽屉选集列表与 `/downloads` 按钮零裁切、零溢流。

---

## 四、明确不做的事（Non-Goals / 纪律防线）

1. ❌ **不做**重复立项的 `/following` 基础动态流/点赞、`view_points` 章节、稍后再看「清除已看完」与「播放全部」（源码均已核实上线）。
2. ❌ **不做**直播间打赏/送礼/充值/大航海购买或任何涉及金钱支付的写操作（SC 仅做只读克制展示）。
3. ❌ **不做**发动态/转发动态/发专栏编辑功能。
4. ❌ **不做**稍后再看「全部清空（`toview/clear`）」独立功能（极低频，避免分散聚焦）。
5. ❌ **不做**任何新增顶栏导航项、新增设置开关、假本地筛选、音频 DSP 插件或音乐/K 歌概念（严守 Law 1 & Law 6）。

---

## 五、质量、设计工艺与性能硬门槛（Release Ship Gate）

Sprint 19 合入 `main` 前必须全部满足：
1. **Design System v3.0 视觉工艺验收（`docs/design/ui-craft-skill.md`）**：
   - `npm --prefix apps/web run check:ui-rules` **100% PASS**；
   - 三端（Desktop `1440×900`、Pad `1138×710` & `710×1138`、Phone `320×640` & `390×844`）深浅双色视觉评分 **`>= 90 / 100`**，0 项 Part A 一票否决违例（重点核验直播间 SC 卡片克制不花哨、长文阅读抽屉 CJK 排版与无重复标题、批量缓存抽屉 `320px` 零拥挤）。
2. **性能与资源零泄漏门禁**：
   - `tool/perf-audit.mjs` **`EXIT_CODE: 0`**（12/12 组合锁定 `60fps / rAF p99 <= 20ms`、`0` LongTasks `> 50ms`、50 次路由切换堆增长 `<= 15%`）；
   - 离开直播间时全部多线路代理 `sourceIds` 100% 释放，直播开播时长定时器 100% 清理；
   - 长图文阅读抽屉零 `v-html`，全结构化渲染防 XSS。
3. **Xiaomi Pad 5 Pro 真机全链路实测**：
   - 真机进入已关注主播与未关注主播直播间验证真实关注态 → 切换 CDN 线路（弹幕不断流）→ 全屏左滑亮度/右滑音量 + 28px 边缘返回防误触；
   - 真机 `/following` 验证直播开播动态/番剧更新动态跳转 + 长图文/专栏「阅读全文」抽屉与 Top-Layer Lightbox + 点击已删除动态通知验证人性化中文提示（0 裸露 `Bilibili returned API code`）；
   - 真机多 P 视频打开 `[···] → 缓存到本地` 勾选 2 个分集批量加入缓存 → 验证 `/downloads` 状态与「全部连播」无缝连播，`0` 崩溃、`0` 控制台错误。
