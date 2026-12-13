# Sprint 19 技术架构规格书 — 直播间多线路与全屏体验闭环、动态全形态阅读与评论错误人性化、多集批量离线缓存

- **文档版本**：v1.0
- **对应 PRD**：`docs/product/sprint-19-prd.md`
- **工作分支**：`sprint/19-bili-core-depth`（基于 `main` `a5f7ee0`）
- **适用纪律**：`docs/sprints/product-principles.md`（Laws 1–6）、`docs/design/ui-craft-skill.md`（Design System v3.0）、`#![forbid(unsafe_code)]`、`check:architecture`、`check:ui-rules`
- **防御反序列化铁律**：所有新增与扩展的外部 B 站 Raw Struct **严禁裸用 `String`/`u64`/`i64`/`i32`/`bool`**，必须统一使用既有宽松反序列化器：`deserialize_string_or_u64`、`deserialize_u64_lenient`、`deserialize_opt_u64_lenient`、`deserialize_i64_lenient`、`deserialize_i32_lenient`、`deserialize_bool_lenient`、`deserialize_opt_bool_lenient`、`deserialize_null_default`。

---

## 0. 真实 B 站线上只读探针与源码审计结论（Live Probe & Source Audit Matrix）

设计前已在 `kubuntu` 完成全部关键接口只读实测与底层 Rust/Web 源码审计，提前消除 6 个高危坑点：

| # | 实测 / 审计目标 | 实测端点或源码位置 | 实测结果与发现 | 强制工程对策 |
| :-: | :--- | :--- | :--- | :--- |
| **1** | 直播开播时间 & 真实关注态 | `GET /room/v1/Room/get_info?room_id=24158116`<br>`GET /xlive/web-room/v1/index/getInfoByRoom`<br>`useLiveRoomPage.ts:87` | `/room/v1/Room/get_info` 实测返回 **`live_time: "2026-12-13 18:36:49"`（CST / UTC+8 字符串！）**，未开播时可能为 `"0000-00-00 00:00:00"` 或空串；`getInfoByRoom` 的 `live_start_time` 在匿名态返回 `null`；`useLiveRoomPage.ts:87` 恒将 `following` 置 `false` 未查关注态。 | ① 在 `RawLiveRoomInfoData` 增加 `live_time`（`deserialize_string_or_u64`），复用 `bilibili.rs` 已有零依赖 CST 解析 `parse_system_notify_time` 转为 `live_start_ts: Option<u64>`（`live_status == 1 && ts > 0`）；<br>② 登录态下在 `live_room_detail` 并行/顺带调既有 `fetch_following_status(&info.uid)` 返回真实 `following: Option<bool>`（游客返回 `None`）。 |
| **2** | 直播多 CDN 线路 & 代理句柄零泄漏 | `GET /xlive/web-room/v2/index/getRoomPlayInfo`<br>`host.rs:3390-3436`<br>`media_gateway.rs:552` | 实测单路 `codec.url_info[]` 返回 **2–4 条独立 CDN 节点**（如 `d1--cn-gotcha04.bilivideo.com`、`d1--cn-gotcha04b.bilivideo.com`、`cn-zjhz-cu-01-02.bilivideo.com`、`d1--cn-gotcha208b.bilivideo.com`）；但 `host.rs` 目前仅注册 1 个句柄且 `live_sources` 为 `HashMap<String, String>`（单值），扩展多线路若不批量追踪会导致旧线路代理句柄泄漏！ | ① `live.playInfo` 对去重后的前 `<= 4` 条线路逐一注册独立代理句柄（HLS 调 `register_live_hls(&[url])`，FLV 调 `register_remote_with_fallbacks(&[url], "video/x-flv", None)`，确保切到「线路 2」真正命中第 2 个 CDN 节点！）；<br>② `host.rs` 将 `live_sources` 升级为 `HashMap<String, Vec<String>>`（主 `sourceId` 关联该次 `playInfo` 全部线路句柄），且 `live.releasePlay` 同时兼容 `{ sourceId }` 与 `{ sourceIds?: string[] }`，离开房间或切画质 100% 原子释放全部句柄！ |
| **3** | 动态长图文详情 (`opus/detail` vs `detail`) 与 `live_rcmd` / `pgc` | `GET /x/polymer/web-dynamic/v1/opus/detail?id=...`<br>`GET /x/polymer/web-dynamic/v1/detail?id=...&features=itemOpusStyle` | **高危坑点**：实测匿名态下 `/x/polymer/web-dynamic/v1/detail` 返回 **`code: -352`**，而 **`/x/polymer/web-dynamic/v1/opus/detail`** 返回 **`code: 0`**（但旧版 `cv` 专栏可能返回 `item: null, fallback: { type: 2, id: "..." }`）；登录态下 `detail?features=itemOpusStyle` 可稳定返回普通/专栏动态。另确认 `opus/detail` 的 `modules[].module_content.paragraphs[]` 采用 `para_type` `1`(文本)/`2`(图片)/`3`(分割线)/`4`(引用)/`5`(列表)/`6`(链卡)/`7`(代码)，`text.nodes[]` 含 `TEXT_NODE_TYPE_WORD`/`RICH`/`FORMULA`；`DYNAMIC_TYPE_LIVE_RCMD` 的 **`major.live_rcmd.content` 是嵌套 JSON 字符串**，须二次 `serde_json::from_str` 宽松解析 `live_play_info`！ | `BilibiliClient::dynamic_detail(dynamic_id)` 实施**双端互补策略**：<br>① 优先尝试 WBI `/x/polymer/web-dynamic/v1/opus/detail?id={id}&features=onlyfansVote,onlyfansAssetsV2,decorationCard,htmlTag,header` 解析 `MODULE_TYPE_TITLE` / `AUTHOR` / `CONTENT.paragraphs[]` / `STAT`；<br>② 若返回 `item == None`（含 `fallback`）或失败，回退至 WBI `/x/polymer/web-dynamic/v1/detail?id={id}&features=itemOpusStyle` 解析 `major.opus.content.paragraphs[]` 或 `major.opus.summary` + `pics[]` / `desc`；<br>③ 输出 100% 纯结构化 `DynamicArticleDetail`（0 HTML、0 `v-html`）。 |
| **4** | 评论 `-404`/`12022` 与 `12002`/`12051`/`12052` 终态错误映射 | `host.rs:4640-4665`<br>`CommentSection.vue:383-394` | `host.rs:4644` 已将 `12006 \| 12022` 映射为 `COMMENT_NOT_FOUND`（供 Sprint 18 定位评论 Path C 使用），但 `comments.list` 遇到已删动态返回 `-404: 啥都木有` 时穿透落入 `SOURCE_ERROR`，被 `CommentSection.vue:385` 原样渲染成英文 `Bilibili returned API code -404: 啥都木有`！且评论关闭码 `12002`/`12051`/`12052` 未映射终态。 | ① `host.rs` `error_dto` 新增 `12002 \| 12051 \| 12052 -> ("COMMENTS_DISABLED", "permission", false, None)`；<br>② `comments_list` 捕获 `-404 \| 12022` 或含 `"啥都木有"` 转为 `HostError::CommentAreaNotFound -> ("COMMENT_AREA_NOT_FOUND", "not_found", false, None)`（**绝不破坏** `comments_replies` 的 `COMMENT_NOT_FOUND`！）；<br>③ 前端新建纯函数 `apps/web/src/utils/errorMessage.ts`，统一把终态码映射为中文可读提示并拦截任何 `Bilibili returned API code` 英文裸串，终态错误隐藏无效「重试」按钮。 |
| **5** | 离线下载 PGC `ep<id>` 兼容性 + Referer + HEVC 隐患 | `native/host/src/offline_downloads.rs:682-695, 916-928`<br>`native/host/src/source.rs:1017-1028` | **重大源码隐患发现**：<br>① `source.rs:1017-1028` 的 `playback_sources_for_request` 已支持 `ep<id>` PGC 流并在 `PlayableStream.referer` 写入 `https://www.bilibili.com/bangumi/play/ep{ep}`；<br>② **但 `offline_downloads.rs:920` 硬编码了 `REFERER = "https://www.bilibili.com/"` 忽略了 `stream.referer`！**<br>③ `offline_downloads.rs:687` 传入了 `allow_hevc: true`，会导致小米平板 5 Pro / WebCodecs 离线播放部分 HEVC 流解码失败；<br>④ `offline_downloads.rs:692` 失败时直接写入原始英文 `err.to_string()`。 | ① `offline_downloads.rs:920` 改为优先使用 `stream.referer.as_deref().unwrap_or("https://www.bilibili.com/")`；<br>② `offline_downloads.rs:687` 改为 `allow_hevc: false` 锁定全端通播 AVC/H.264；<br>③ `offline_downloads.rs:692` 新增 `humanize_download_error(&err)` 将 VIP/充电/版权/地区受限/`-404` 转为人类可读中文，确保批量缓存遇到付费 PGC 集时不卡死队列且反馈清晰！ |
| **6** | `MediaSource` trait 零波及扩展 | `native/host/src/source.rs` | 仓库已有 14 个历史 `sprint*_rpc.rs` 手写 `impl SourceAdapter`。 | 新增 `dynamic_detail` 在 `SourceAdapter` trait 上提供默认实现，仅在 `BilibiliSource` / `FixtureMediaSource` / `sprint19_rpc.rs` 覆写，**0 改动历史 14 个测试文件**。 |

---

## 1. Pillar 1：直播间深度观影与互动闭环

### 1.1 Rust 领域模型与客户端（`catalog.rs`, `bilibili.rs`, `host.rs`）

1. **扩展 `LiveRoomDetail`（`catalog.rs`，全部新字段 `#[serde(default)]`）**：
   ```rust
   pub struct LiveRoomDetail {
       // ...既有字段不变...
       #[serde(default)]
       pub live_start_ts: Option<u64>,   // Unix 秒时间戳（live_status == 1 且 live_time 有效时有值）
       #[serde(default)]
       pub following: Option<bool>,      // 登录态下真实关注状态；游客为 None
   }
   ```
2. **`BilibiliClient::live_room_detail`（`bilibili.rs:5475`）**：
   - `RawLiveRoomInfoData` 增补 `#[serde(default, deserialize_with = "deserialize_string_or_u64")] live_time: String`；
   - 解析 `live_start_ts`：当 `info.live_status == 1` 且 `!info.live_time.starts_with("0000-00-00")` 时，复用 `parse_system_notify_time(&info.live_time)`（兼容纯秒时间戳与 CST `"YYYY-MM-DD HH:MM:SS"`），`ts > 0` 则返回 `Some(ts)`；
   - 关注状态：若 `self.session().is_some()` 且 `info.uid` 为有效正数字串，调用既有 `self.fetch_following_status(&info.uid).await`（失败静默降级 `None`，不阻塞进房）。
3. **多线路代理注册与原子释放（`host.rs:3390-3436`）**：
   - `Host` 字段变更：`live_sources: Mutex<HashMap<String, Vec<String>>>`（`sourceId -> Vec<proxiedUrl>`）；
   - `live_play_info`：
     - 取 `info.urls` 去重后的前 **4 条**（`MAX_LIVE_PLAY_LINES = 4`）；
     - 对每条 `idx => url` 单独调用 `gateway.register_live_hls(&[url.clone()])`（HLS）或 `gateway.register_remote_with_fallbacks(&[url.clone()], "video/x-flv", None)`（FLV），分配各自 `line_source_id = Uuid::new_v4().to_string()` 与中文克制标签：`0 => "主线"`, `i => format!("线路 {}", i + 1)`；
     - 顶层向后兼容返回 `sourceId`（第 0 条或主句柄 ID）、`streamUrl`（第 0 条 `streamUrl`），并新增 `lines: Vec<LivePlayLineDto>`；
     - **零泄漏保证**：在 `self.live_sources` 中将顶层 `sourceId` 映射到本次注册的**全部 `proxied_urls`**，同时为每条 `line.sourceId` 也保留独立映射或在释放顶层 `sourceId` 时一并清理并去重；
   - `live_release_play`：
     - 接受 `{ sourceId?: string, sourceIds?: string[] }`（至少提供其一），汇总去重所有关联 `proxied_url`，逐一调用 `gateway.unregister_live_hls(&url) || gateway.unregister(&url)`，保证切画质与离房 **0 代理句柄残留**。

### 1.2 Host RPC 与 Contracts

| RPC 方法 | 请求 Payload | 响应 DTO 扩展 |
| :--- | :--- | :--- |
| `live.roomDetail` | 不变 | 增补 `liveStartTs?: number \| null`, `following?: boolean \| null` |
| `live.playInfo` | 不变 | 保留 `sourceId`, `streamUrl`；增补 `lines: LivePlayLine[]`（`{ index, label, sourceId, streamUrl }`） |
| `live.releasePlay` | `{ sourceId?: string; sourceIds?: string[] }` | `{ released: boolean; releasedCount?: number }` |

### 1.3 前端架构（Wave 2 — Web-1：`LiveDanmakuClient.ts`, `pages/live/**`）

1. **`LiveDanmakuClient.ts` — SC 醒目留言解析**：
   - `apps/web/src/types/live.ts`（Wave 1）：`LiveChatMessage.kind` 扩展为 `danmaku | system | superchat`，新增 `price?: number`；
   - `parseLiveCommand` 新增 `cmd === SUPER_CHAT_MESSAGE || cmd === SUPER_CHAT_MESSAGE_JPN`：
     - 提取 `uid = String(data.uid ?? data.user_info?.uid ?? )`、`uname = String(data.user_info?.uname ?? 观众)`、`text = String(data.message ?? ).trim()`、`price = Math.max(0, Math.round(Number(data.price ?? 0)))`、`timestamp = Number(data.ts ?? 0) * 1000 || Date.now()`；
     - 空文本安全忽略，合法消息发出 `LiveChatMessage { id: "live-sc-...", kind: superchat, uid, uname, text, color: , timestamp, price }`。
2. **`useLiveRoomPage.ts`**：
   - **修复关注态 Bug**：`loadRoom` 拿到 `roomDetail` 后，若 `typeof info.following === boolean` 立即设 `following.value = info.following`（游客仍为 `false`）；
   - **多线路管理与零泄漏**：维护 `lines: Ref<LivePlayLine[]>`、`currentLineIndex: Ref<number>`、记录 `activeSourceIds: string[]`；
     - `selectLine(index)`：校验越界与同线路去重，仅重挂载 `LiveStreamPlayer` 到 `lines[index].streamUrl`，**不重建、不断开 `LiveDanmakuClient` WebSocket！**
     - 切换画质 / 刷新 / 离开房间（`onDeactivated` / `onBeforeUnmount`）：统一释放旧 `sourceId` + `activeSourceIds`；
     - 流报错 `streamError` 时计算 `nextFallbackLine`（下一个未尝试的备用线路索引），供错误浮层一键「切换至线路 N」；
   - **SC 黑名单过滤**：`pushChatMessage` 对 `kind === superchat` 同样执行 `blocklist.isUpBlocked(msg.uid)` 与 `blocklist.isDanmakuBlocked(msg.text)`；
   - **开播时长**：基于 `detail.liveStartTs` 使用 60 秒低频 `setInterval` 更新 `nowSec`（严格在 `onDeactivated` / `onBeforeUnmount` `clearInterval`），格式化为 `已播 X 分钟` 或 `已播 H 小时 M 分`（仅 `liveStatus === 1 && liveStartTs > 0` 显示）。
3. **`LiveRoomView.vue`**：
   - 控制栏：仅 `model.lines.length > 1` 时在「画质」左侧渲染线路切换按钮（文案 `主线` / `线路 2`...），弹窗与画质弹窗互斥，点外部/`Escape` 关闭；
   - 全屏触控亮度 / 音量手势：
     - 严格遵守 `settingsStore.enablePlayerGestures !== false`；
     - 仅 `e.pointerType === touch || e.pointerType === pen` 且 `isFullscreen === true` 时激活（桌面鼠标 100% 忽略、非全屏 100% 保持原生页面滚动）；
     - 四边 `28px` 边缘护城河 + 忽略 `.live-controls` / 弹窗 + 多指取消 + `> 12px` 轴锁（`|dy| >= |dx| * 1.25`）；
     - 左半屏调画布静态暗色遮罩亮度 `15%–100%`（最低 `15%` 防黑屏），右半屏调音量 `0%–100%`（自动解除静音）；
     - 画面中上方暗色圆角胶囊浮层（`Sun`/`Volume2` + `4px` 轨道 + `tabular-nums` 百分比），松手 `400ms` 淡出，`onBeforeUnmount` 清理计时器与手势状态；
   - 聊天栏 SC 卡片：`kind === superchat` 渲染 `Surface-2` 圆角 `10px` 柔和强调卡片（顶部主播色/中性昵称 + `¥{price}` `--accent` `tabular-nums`，正文 1.5 行高，无刺眼大色块）；
   - 主播栏下方可折叠「直播间简介」：仅 `detail.description` 非空时渲染（默认收起，单行截断 + 展开/收起按钮），无简介 `0 DOM`。

---

## 2. Pillar 2：动态流全内容形态闭环 + 评论终态错误人性化

### 2.1 Rust 领域模型（`native/core/src/domain/catalog.rs`）

1. **新增动态附卡与长文结构化块模型（全部 `#[serde(default)]`）**：
   ```rust
   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct DynamicLiveCard {
       pub room_id: u64,
       pub title: String,
       pub cover_url: String,
       pub area_name: String,
       pub live_status: i32,         // 1=直播中, 0=已下播
       pub online: u64,
       pub watched_text: String,     // 如 "1.2万人看过"（若有）
   }

   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct DynamicPgcCard {
       pub ep_id: Option<u64>,
       pub season_id: Option<u64>,
       pub title: String,
       pub cover_url: String,
       pub badge: String,            // 如 "番剧" / "纪录片" / "国创"
       pub play_text: String,        // 如 "12.4万播放"
       pub duration_text: String,
   }

   #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(tag = "kind", rename_all = "camelCase")]
   pub enum DynamicArticleBlock {
       Heading { text: String },
       Paragraph { text: String },
       Quote { text: String },
       List { ordered: bool, items: Vec<String> },
       Image { url: String, width: u32, height: u32, caption: Option<String> },
       Code { lang: String, content: String },
       Divider,
   }

   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct DynamicArticleDetail {
       pub id: String,
       pub title: String,
       pub author_mid: String,
       pub author_name: String,
       pub author_avatar_url: String,
       pub pub_time_label: String,
       pub blocks: Vec<DynamicArticleBlock>,
       pub comment_id_str: Option<String>,
       pub comment_type: Option<u32>,
       pub comment_count: u64,
       pub like_count: u64,
   }
   ```
2. **扩展 `DynamicFeedItem` 与 `DynamicOriginItem`（`catalog.rs`）**：
   - `kind`: 扩展支持 `"live"` 与 `"pgc"`（原有 `"av" | "draw" | "forward" | "word"` 保持不变）；
   - 新增：`#[serde(default)] pub live: Option<DynamicLiveCard>`、`#[serde(default)] pub pgc: Option<DynamicPgcCard>`、`#[serde(default)] pub has_full_article: bool`。

### 2.2 Rust B 站解析与详情接口（`native/core/src/infrastructure/bilibili.rs`）

1. **`RawDynamicMajor` 扩展（全宽松反序列化）**：
   - 新增 `live_rcmd: Option<RawDynamicLiveRcmd>`（`content: String`）：
     - 使用 `serde_json::from_str::<RawLiveRcmdPayload>(&live_rcmd.content)` 二次安全反序列化（解析失败返回 `None` 绝不 panic！）；
     - 提取 `live_play_info`: `room_id`（`deserialize_u64_lenient`）、`title`（`strip_html`）、`cover`（`normalize_image_url`）、`area_name`、`live_status`（`deserialize_i32_lenient`）、`online`（`deserialize_u64_lenient`）、`watched_show.text_large`；
   - 新增 `pgc: Option<RawDynamicPgc>`：
     - 提取 `epid`（`deserialize_opt_u64_lenient`）、`season_id`（`deserialize_opt_u64_lenient`）、`title`、`cover`、`badge.text`、`stat.play`、`duration_text`、`jump_url`（若 `epid` 为空尝试从 `jump_url` 提取 `ep(\d+)` / `ss(\d+)`）；
   - `has_full_article` 判定：`raw.dyn_type == "DYNAMIC_TYPE_ARTICLE"` 或 `major.major_type == "MAJOR_TYPE_OPUS"` 且（`title.is_some()` 或 `opus.fold_action` 非空或摘要以 `...`/`…` 结尾或 `text.chars().count() >= 120`）。
   - `map_dynamic_item` 分支补全：
     - `DYNAMIC_TYPE_LIVE_RCMD`（且 `live.is_some()`）→ `kind = "live"`；
     - `DYNAMIC_TYPE_PGC | DYNAMIC_TYPE_PGC_UNION`（且 `pgc.is_some()`）→ `kind = "pgc"`；
     - 同样支持被转发动态 `orig` 中的 `live` 与 `pgc`！

2. **`BilibiliClient::dynamic_detail(&self, dynamic_id: &str) -> Result<DynamicArticleDetail, BilibiliError>`**：
   - 校验 `dynamic_id` 为非空纯数字（防 SSRF/注入）；
   - **Step 1（主路径：`opus/detail`）**：调用 `/x/polymer/web-dynamic/v1/opus/detail?id={id}&features=onlyfansVote,onlyfansAssetsV2,decorationCard,htmlTag,header`（带 `buvid3` + WBI 签名 + `Referer: https://www.bilibili.com/opus/{id}`）：
     - 若 `data.item` 存在，遍历 `modules[]`：
       - `MODULE_TYPE_TITLE` → `title`；
       - `MODULE_TYPE_AUTHOR` → `author_{mid, name, avatar_url}`, `pub_time_label`；
       - `MODULE_TYPE_CONTENT` → 遍历 `paragraphs[]`（`para_type`: `1` 文本按 `font_size >= 20` 映射 `Heading` 否则 `Paragraph`；`2` 图片展开为 `Image` 块；`3` → `Divider`；`4` → `Quote`；`5` → `List`；`7` → `Code`；所有 `text.nodes[]` 安全拼接 `word.words` / `rich.text` / `rich.orig_text` / `formula.latex_content` 并 `strip_html`）；
       - `MODULE_TYPE_STAT` → `comment_count`, `like_count`；
       - `basic` → `comment_id_str`, `comment_type`。
   - **Step 2（回退路径：`web-dynamic/v1/detail`）**：若 `opus/detail` 返回 `item == None`（例如旧 `cv` `fallback` 或常规图文动态）或请求报错，回退调用 `/x/polymer/web-dynamic/v1/detail?id={id}&features=itemOpusStyle`：
     - 优先解析 `major.opus.content.paragraphs[]`（同构块解析器）；若无 `content`，则以 `major.opus.summary.text`（或 `desc.text`）按 `\n` 切分 `Paragraph` 块 + `major.opus.pics[]` / `draw.items[]` 映射为 `Image` 块；
   - **Host 层图片代理**：`host.rs` `dynamic_detail` 与 `dynamic_feed_item_dto` 对所有 `live.coverUrl`、`pgc.coverUrl`、`article.authorAvatarUrl` 及每个 `Image { url }` 均经 `self.proxy_image(...)` 代理。

3. **评论终态错误精确映射（`host.rs` — 100% 保护 Sprint 18 `COMMENT_NOT_FOUND`）**：
   - `HostError` 新增 `CommentAreaNotFound`；
   - `error_dto`：
     - `HostError::CommentAreaNotFound` → `("COMMENT_AREA_NOT_FOUND", "not_found", false, None)`，message `"原动态或评论区已不存在"`；
     - `HostError::Source(SourceError::Bilibili(BilibiliError::Api { code: 12002 | 12051 | 12052, .. }))` → `("COMMENTS_DISABLED", "permission", false, None)`，message `"该内容已关闭评论区"`；
     - **保持** `HostError::CommentNotFound | BilibiliError::Api { code: 12006 | 12022, .. }` → `("COMMENT_NOT_FOUND", "not_found", false, None)`（Sprint 18 Path C 零回归！）；
   - `host.rs` `comments_list`：捕获 `BilibiliError::Api { code: -404 | 12022, .. }` 或 `message.contains("啥都木有")` → 转为 `HostError::CommentAreaNotFound`。

### 2.3 共享前端错误人性化工具（Wave 1：`apps/web/src/utils/errorMessage.ts`）

- 导出 `humanizeAppError(caught: unknown, fallback: string): string` 与 `isTerminalCommentError(caught: unknown): boolean`：
  - `COMMENT_AREA_NOT_FOUND` → `原动态或评论区已不存在`（terminal = true）
  - `COMMENT_NOT_FOUND` → `原评论可能已被删除或折叠`（terminal = true）
  - `COMMENTS_DISABLED` → `该内容已关闭评论区`（terminal = true）
  - `AUTH_REQUIRED` → `请先登录 B 站账号`
  - `RATE_LIMITED` → `操作过于频繁，请稍后再试`
  - `PLAYBACK_VIP_OR_CHARGING_REQUIRED` → `需大会员或充电观看，暂无法播放或缓存`
  - `PLAYBACK_REGION_RESTRICTED` → `因版权或地区限制，暂无法访问`
  - **兜底防英文裸露**：检测若 `msg` 匹配 `/^(Bilibili returned API code|source error:|http error:|network error)/i` 或含 `啥都木有`，一律映射为中文 `fallback`（或检测到 `-404`/`啥都木有` 时映射 `内容已不存在或已被删除`）！

### 2.4 前端动态附卡、长文阅读抽屉与评论终态（Wave 2 — Web-2）

- **`DynamicFeedCard.vue`**：
  - 渲染 `item.live` 附卡（`Surface-2` 圆角 `10px` 卡片，`16:9` 纯摄影封面 + 标题 + `--live` 圆点 `直播中` / 静默 `已下播` + 分区 + 观看数），点击 emit `openLive(roomId)` 跳 `/live/${roomId}`；
  - 渲染 `item.pgc` 附卡（`16:9` 封面 + 剧集标题 + 静默徽章 `番剧`/`纪录片` + 播放量），点击 emit `openVideo(epId ? ep + epId : ss + seasonId)` 跳 `/video/ep...`；
  - 转发动态 `item.orig` 同步支持嵌套 `orig.live` 与 `orig.pgc`；
  - `item.hasFullArticle` 为真时在正文下方渲染轻质 `阅读全文` 按钮（emit `openArticle(item)`）。
- **`DynamicArticleDrawer.vue`（NEW）& `DynamicFeedList.vue`**：
  - 复用 `UiDrawer`（标题唯一由 `:title` 提供，零重复标题，桌面/Pad 右抽屉、Phone 底部 `82dvh` Bottom Sheet）；
  - 按 `blocks` 类型零 `v-html` 渲染：`Heading`、`Paragraph`（走 `parseCommentRichText` 支持 BV/av/时间戳/安全链接跳转）、`Quote`（左 2px hairline）、`List`（`ol`/`ul`）、`Image`（高清自适应，点击呼出 `ImageGalleryLightbox`）、`Code`（`<pre><code>` 纯文本）、`Divider`；
  - 底部操作栏提供「查看评论 (N)」，点击关闭阅读抽屉并无缝切入该动态的评论抽屉；点击视频/UP 主链接先关闭抽屉再跳转。
- **`CommentSection.vue`**：
  - 加载主评论报错时调用 `humanizeAppError` 与 `isTerminalCommentError`；
  - 终态错误（`COMMENT_AREA_NOT_FOUND` / `COMMENTS_DISABLED`）展示柔和空态提示且**不渲染「重试」按钮**，同时隐藏评论输入框；瞬时网络错误仍保留「重试」按钮。

---

## 3. Pillar 3：离线缓存多 P / 合集 / 剧集批量选集与离线连播

### 3.1 Rust 离线下载引擎加固（`native/host/src/offline_downloads.rs` & `host.rs`）

1. **PGC `ep<id>` Referer 透传（`offline_downloads.rs:920`）**：
   - 将硬编码 `REFERER = "https://www.bilibili.com/"` 修正为 `stream.referer.as_deref().filter(|r| !r.trim().is_empty()).unwrap_or("https://www.bilibili.com/")`，确保 PGC 免费/有权限剧集 DASH 分片下载不被 CDN 403 拦截。
2. **全端通播 AVC 锁定（`offline_downloads.rs:687`）**：
   - 将 `playback_sources_with_codecs(..., true, true)` 的 `allow_hevc` 修正为 `false`，避免在小米平板 5 Pro / WebCodecs 上缓存下无法解码的 HEVC 文件。
3. **PGC `ep<id>` / `ss<id>` 与多 P `downloads_start` 元数据兜底（`host.rs:3580-3630`）**：
   - 当 `videoId` 以 `ep` / `ss` 开头且 `partId` 为空时，通过 `source.detail(&video_id)` 自动补齐 `cid`（`partId`）、`partTitle`、`durationMs`、`coverUrl`；
   - `offline_downloads.rs:692` 失败时通过 `humanize_download_error(&err)` 将 `PLAYBACK_VIP_OR_CHARGING_REQUIRED`、`PLAYBACK_REGION_RESTRICTED`、`PLAYBACK_CHEESE_UNSUPPORTED`、`-404` 映射为人类可读中文存入 `record.error`，绝不卡死并发 `Semaphore(2)` 队列！

### 3.2 前端批量选集缓存与离线连播（Wave 2 — Web-3）

1. **批量选集面板（`PlayerView.vue` & `useWebPlayerPage.ts` & `MediaPlayer.vue`）**：
   - **单集零膨胀保证**：当 `parts.length <= 1 && seasonEpisodes.length <= 1` 时，保持原 `download-panel` 界面 100% 不变（0 额外像素）；
   - **多集选集来源优先级**：
     1. 若当前视频 `parts.length > 1` → 使用多 P 列表（每项携带 `{ videoId: currentVideoId, partId, title, partTitle, durationMs, coverUrl, aid }`）；
     2. 否则若当前视频所属合集/PGC 剧集 `seasonEpisodes.length > 1` → 使用合集/正片选集列表（每项携带 `{ videoId: ep.videoId, partId: ep.partId || , title: ep.title, partTitle: ep.episodeLabel, durationMs: ep.durationMs, coverUrl: ep.coverUrl, aid: ep.aid }`）；
   - **真实状态比对**：每项通过 `downloadsStore.findByVideoPart(item.videoId, item.partId)` 实时判定状态：
     - `completed` → 标「已缓存」且 checkbox `disabled`；
     - `queued | downloading | paused` → 标「下载中」且 checkbox `disabled`；
     - 未缓存或 `failed` → 可勾选，默认预勾选当前正在播放的未缓存集；
   - **安全上限与防风控串行入队**：
     - 头部提供「全选未缓存 / 取消全选」切换 + 已选计数，单次批量上限安全钳制 **`MAX_BATCH_DOWNLOAD = 30`**；
     - 模式切换为紧凑 `Surface-2` 分段（`完整视频` / `仅音频`），底部单主按钮 `缓存已选 {N} 集`；
     - 点击后在 `useWebPlayerPage.ts` 内**串行逐项**调用 `services.downloads.start(...)`（每项间隔 `120ms` 防 B 站 `-412` 风控风暴），统计 `succeeded` / `quotaExceeded` / `failed`：
       - 若遇到存储配额满（错误含配额/quota），立即中止剩余循环并诚实提示「已加入 X 集，剩余 Y 集因存储空间不足未添加」；
       - 全部入队成功轻提示「已将 N 集加入离线缓存队列」。

2. **离线缓存页「离线连播」（`useDownloadsPage.ts` & `DownloadsPageView.vue`）**：
   - 仅当 `activeTab === completed && completedCount >= 2` 时，于 Tab 行右侧渲染 1 枚轻质「全部连播」按钮（`data-testid="downloads-play-all-btn"`，`320px` 安全对齐不挤压）；
   - **连播队列构建（`playAllCompleted()`）**：
     - 将当前「已完成」列表按序映射为 `QueueItem[]`（包含 `videoId`, `partId`, `title`, `creator`, `coverUrl`, `durationMs`），写入 `mediaStore.remember(...)` + `queueStore.replaceQueue(items, 0)`，导航至第 1 项 `/video/${encodeURIComponent(first.videoId)}?part=${encodeURIComponent(first.partId)}`；
     - 借助既有 Sprint 4/13 离线 `prepare_source` 命中本地 `video.m4s`/`audio.m4s` + `queueStore` 4 级 Auto-Next，即使**完全断网 / 飞行模式**也能自动连续播完整套离线缓存！
   - **单点同系列连播增强（`openCompletedItem(row)`）**：
     - 若同 `videoId` 在「已完成」列表中存在 `>= 2` 个已缓存分 P，按分 P 顺序把该视频的全部已缓存分 P 写入 `queueStore` 并从被点击的分 P 起播；单集则保持直接跳转起播。

---

## 4. 100% 互斥并行文件所有权矩阵（Zero-Collision Ownership Plan）

### Wave 1：Rust Core + Host + Contracts + 共享 Web 类型/错误工具/服务/Mock（串行前置，1 名 `kubuntu-rust-engineer`）

| 所有权文件 | 变更摘要 |
| :--- | :--- |
| `native/core/src/domain/catalog.rs` | 扩展 `LiveRoomDetail`（`live_start_ts`, `following`）、`DynamicFeedItem` / `DynamicOriginItem`（`live`, `pgc`, `has_full_article`）；新增 `DynamicLiveCard`、`DynamicPgcCard`、`DynamicArticleBlock`、`DynamicArticleDetail` |
| `native/core/src/infrastructure/bilibili.rs` | `live_room_detail` 解析 `live_time` + 查真实 `following`；`RawDynamicMajor` & `map_dynamic_item` 支持 `live_rcmd`（JSON 字符串二次解析）、`pgc`、`has_full_article`；新增 `dynamic_detail`（`opus/detail` + `web-dynamic/v1/detail` 双端互补解析） |
| `native/core/tests/bilibili_adapter.rs` | 新增单测覆盖 `live_time` CST 解析与 `following`、`live_rcmd` 二次 JSON 解析、`pgc` 动态、`opus/detail` 全部 `para_type` 与回退 `detail` 解析、评论 `-404`/`12002` |
| `native/host/src/source.rs` | `SourceAdapter` trait 新增默认实现 `dynamic_detail` 并在 `BilibiliSource` 覆写（零改动 14 个历史测试） |
| `native/host/src/fixture.rs` | 补齐 `test-fixtures`：多线路 `live_play_info`、`live_start_ts`+`following`、`live`/`pgc`/长图文动态与 `dynamic_detail`、`ep<id>` 免费 PGC 下载夹具 |
| `native/host/src/offline_downloads.rs` | 修正 `stream.referer` 透传 PGC、锁定 `allow_hevc: false`、`humanize_download_error` 中文错误清洗 |
| `native/host/src/host.rs` | `live_sources` 升级 `HashMap<String, Vec<String>>` 支持 4 线路注册与原子释放；新增 `dynamic.detail` RPC；扩展 `comments_list` `-404/12022 -> COMMENT_AREA_NOT_FOUND` 与 `12002/12051/12052 -> COMMENTS_DISABLED`（保留 `COMMENT_NOT_FOUND`！） |
| `native/host/tests/sprint19_rpc.rs` *(NEW)* | 端到端 Host RPC 集成测试：4 线路注册与全量释放、`dynamic.detail`、`COMMENT_AREA_NOT_FOUND` vs `COMMENT_NOT_FOUND` vs `COMMENTS_DISABLED`、`ep<id>` PGC 下载入队 |
| `packages/contracts/src/app-methods.ts` | 冻结全部 Sprint 19 DTO 与 RPC 签名（向后兼容） |
| `apps/web/src/types/live.ts` | 新增 `LivePlayLine`；扩展 `LiveRoomDetail`（`liveStartTs`, `following`）、`LivePlayInfo`（`lines`）、`LiveChatMessage`（`superchat`, `price`） |
| `apps/web/src/types/dynamic.ts` | 扩展 `DynamicItemKind`（`live \| pgc`）、`DynamicFeedItem` / `DynamicOriginItem`；新增 `DynamicLiveCard`、`DynamicPgcCard`、`DynamicArticleBlock`、`DynamicArticleDetail` |
| `apps/web/src/utils/errorMessage.ts` *(NEW)* | 共享 `humanizeAppError` 与 `isTerminalCommentError` |
| `apps/web/src/utils/__tests__/errorMessage.spec.ts` *(NEW)* | 全错误码与英文裸串拦截单测 |
| `apps/web/src/services/NativeServices.ts` | 封装 `dynamic.detail`、更新 `live.{roomDetail, playInfo, releasePlay}` 与动态映射 |
| `apps/web/test-support/MockNativeTransport.ts` | 为全部 Sprint 19 新/扩展 RPC 提供完整前端 Mock |

> **Wave 1 退出门禁**：`cargo test --workspace` + `cargo test -p miao-native-host --features test-fixtures` + `npm --prefix apps/web run typecheck` + `npm --prefix apps/web run test` 全部 **100% PASS** 后再解锁 Wave 2。

---

### Wave 2：3 名并行 `kubuntu-web-engineer`（严格满足 `Web-1 ∩ Web-2 ∩ Web-3 = ∅`）

| 工程师 | 负责 Pillar | 独占文件列表（禁止越界修改任何其他文件） |
| :--- | :--- | :--- |
| **Web-1** | **Pillar 1**：直播多线路切换、真实关注态、开播时长、全屏触控亮度/音量手势、SC 醒目留言与简介 | `apps/web/src/playback/LiveDanmakuClient.ts`<br>`apps/web/src/playback/__tests__/liveDanmakuClient.spec.ts` *(如有/NEW)*<br>`apps/web/src/pages/live/hooks/useLiveRoomPage.ts`<br>`apps/web/src/pages/live/components/LiveRoomView.vue`<br>`apps/web/src/pages/live/room.vue`<br>`apps/web/src/pages/live/__tests__/**` |
| **Web-2** | **Pillar 2**：动态直播/番剧附卡 + 长图文阅读抽屉 + 评论终态错误全面人性化 | `apps/web/src/components/dynamic/DynamicFeedCard.vue`<br>`apps/web/src/components/dynamic/DynamicFeedList.vue`<br>`apps/web/src/components/dynamic/DynamicArticleDrawer.vue` *(NEW)*<br>`apps/web/src/components/dynamic/__tests__/**`<br>`apps/web/src/components/comments/CommentSection.vue`<br>`apps/web/src/components/comments/__tests__/**` |
| **Web-3** | **Pillar 3**：多 P / 合集 / PGC 剧集批量选集缓存 + `/downloads` 离线连播队列 | `apps/web/src/pages/player/hooks/useWebPlayerPage.ts`<br>`apps/web/src/pages/player/components/PlayerView.vue`<br>`apps/web/src/components/media/MediaPlayer.vue`<br>`apps/web/src/pages/player/__tests__/batchDownload.spec.ts` *(NEW)*<br>`apps/web/src/pages/downloads/hooks/useDownloadsPage.ts`<br>`apps/web/src/pages/downloads/components/DownloadsPageView.vue`<br>`apps/web/src/pages/downloads/index.vue`<br>`apps/web/src/pages/downloads/__tests__/**` |

**互斥性数学校验**：
- `Web-1 ∩ Web-2 = ∅`
- `Web-1 ∩ Web-3 = ∅`
- `Web-2 ∩ Web-3 = ∅`
- 全部共享类型、契约与 `errorMessage.ts` 均已在 Wave 1 冻结落盘，Wave 2 三路并行零冲突。

---

## 5. 架构合规与合入检查清单（Merge Gate）

1. **Rust 安全、零泄漏与防御反序列化**：
   - `native/core` 严格维持 `#![forbid(unsafe_code)]`，所有外部 JSON Raw Struct 全量使用 lenient 反序列化器，零 `unwrap()`、零 Cookie/CSRF 日志泄漏；
   - `live.playInfo` 注册的最多 4 条代理句柄在切画质、离开房间、错误退出时 **100% 释放**（`sprint19_rpc.rs` 单测强制断言）；
   - `cargo test --workspace` 与 `cargo test -p miao-native-host --features test-fixtures` 全绿、0 警告。
2. **静态架构与 UI 规则门禁**：
   - `npm --prefix apps/web run check:architecture`（0 相对路径导入、0 Store 导入 Service/Contract、0 非法直接 Web I/O）；
   - `npm --prefix apps/web run check:ui-rules`（0 `box-sizing`、0 `v-html`、0 滚动区 `backdrop-filter`）；
   - `npm --prefix apps/web run typecheck`、`npm --prefix apps/web run test`、`npm --prefix apps/web run build` 全绿。
3. **资源生命周期与性能零退化**：
   - `useLiveRoomPage.ts` 开播时长 `60s` 定时器与 `LiveRoomView.vue` 手势浮层 `400ms` 定时器必须在 `onDeactivated`/`onBeforeUnmount` 彻底清理；
   - 切线路绝不重连弹幕 WebSocket；全屏手势仅触控、仅全屏、带 `28px` 护城河且遵守 `enablePlayerGestures`；
   - `DynamicArticleDrawer` 零 `v-html`，离页跳转前先关闭抽屉；
   - `tool/perf-audit.mjs` 全 12 组合 `EXIT_CODE: 0`（`rAF p99 <= 20ms`，`0` LongTasks `> 50ms`，50 次路由切换堆增长 `<= 15%`）。
4. **三端视觉与真机全链路实测**：
   - Desktop / Pad / `320px` Phone 深浅双色验收 0 Part A 违例、0 重复标题、0 横向溢流；
   - Xiaomi Pad 5 Pro 真机全链路验证直播多线路/关注态/全屏手势/SC、动态直播/番剧卡/长文阅读与已删动态 `-404` 人性化提示、多 P/合集批量选集缓存与离线连播。
