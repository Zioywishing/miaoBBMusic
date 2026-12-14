# Sprint 22 技术架构规格书 — 长按三连 + 评论 `@用户` 直达、消息中心原地快回快赞、新番/国创每日放送时间表

- **文档版本**：v1.0
- **对应 PRD**：`docs/product/sprint-22-prd.md`
- **工作分支**：`sprint/22-bili-complete`（基于 `main` `1c4f862`）
- **适用纪律**：`docs/sprints/product-principles.md`（Laws 1–6）、`docs/design/ui-craft-skill.md`（Design System v3.0）、`#![forbid(unsafe_code)]`、`check:architecture`（含零裸异常泄漏检查）、`check:ui-rules`
- **防御反序列化铁律**：所有新增与扩展的外部 B 站 Raw Struct 全量使用既有宽松反序列化器（`deserialize_string_or_u64` / `deserialize_u64_lenient` / `deserialize_i32_lenient` / `deserialize_opt_u64_lenient` / `deserialize_bool_lenient` / `deserialize_null_default`），零脆性裸字段。

---

## 0. 真实 B 站实网只读探针与源码深度核验矩阵（Live Probe & Source Audit）

设计前已在 `kubuntu` 完成全部 3 大支柱涉及的真实 B 站只读探针与全链路源码核验（全程零账号写操作），提前确认 5 项关键线上事实与边界：

| # | 实测 / 核验目标 | 实测端点或源码位置 | 线上真实实测结果与关键发现 | 强制工程对策 |
| :-: | :--- | :--- | :--- | :--- |
| **1** | 评论 `@用户` 真实 `content.members` | 实网测 `/x/v2/reply/main`（命中 `aid=117772499553214, rpid=326986585040`, message `'@滑稽子-'`） | 实测 `content.members[0]` 字段类型为 **`mid: "1418029998" (str)`**, **`uname: "滑稽子-" (str)`**（老接口可能返回整数 `mid`）。另核实 `richText.ts:28` 的 `MENTION_BODY` 不匹配含空格/英文句点用户名。 | ① `RawReplyMentionMember` 用 `deserialize_string_or_u64` 宽松解析 `mid`、`deserialize_null_default` 解析 `uname`，仅收集有效正整数 `mid` 映射为 `mentions: HashMap<String, String>`（`uname -> mid`），空时不序列化；<br>② `parseCommentRichText` 支持可选 `mentions` 最长前缀优先匹配，精准覆盖含空格/点号昵称，未命中严格保持不可点击 `<span>`（绝不做假跳转）。 |
| **2** | `comments.like` & `comments.post` 动态 19 位 `oidStr` 实查 | 核查 `native/host/src/host.rs:1935-1959, 2869-2906`、`packages/contracts/src/app-methods.ts:1330-1337`、`NativeServices.ts:1883` | **实查确认已打通**：`host.rs` `resolve_comment_target` 已优先无损解析 `oidStr` 为 64 位 `u64` + 校验 `replyType ∈ 1..=64`，`comments_post` 与 `comments_like` 均已调用 `post_comment_typed` / `like_comment_typed`；`NativeServices.ts` 亦已接受 `CommentTargetInput`（含 `{ oidStr, replyType }`）。需同步核实 `MockNativeTransport.ts` 对 `{ oidStr, replyType }` 无 `videoId` 场景的完整兼容！ | ① 无需破坏既有 `comments.like` / `comments.post` 契约，只需在 `MockNativeTransport.ts` 与 `sprint22_rpc.rs` 确保纯 `{ oidStr: "9876543210123456789", replyType: 17 }`（无 `videoId`）下点赞与回复 100% 绿灯；<br>② `RawMsgFeedTarget` **与** `RawMsgFeedEntry` 双位置防御解析 `like_state`（`deserialize_i32_lenient`），输出 `MessageTarget.liked: bool`；<br>③ 区分一级评论 vs 楼中楼：`root = target.rootRpid > 0 ? target.rootRpid : target.rpid`，`parent = target.rpid`，楼中楼（`root !== parent`）自动补 `回复 @{actorName} :` 前缀。 |
| **3** | 新番 / 国创每日放送时间表 (`/pgc/web/timeline`) | 实网测 `GET /pgc/web/timeline?types=1&before=6&after=6` & `types=4&before=6&after=6` | 实测返回顶层 **`{"code": 0, "message": "success", "result": [...]}`**（13 天数组，支持回退读 `data`）：<br>• 每天：`date: "12-14"`, `date_ts: 1797177600`, `day_of_week: 1..7`, `is_today: 0\|1`, `episodes: [...]`；<br>• 每集：`season_id`, `episode_id`, `title`, `pub_index`, `pub_time`, `pub_ts`, `published: 0\|1`, `delay: 0\|1`, `delay_index`, `delay_reason`, `cover`, `square_cover`, **`ep_cover: "http://i0.hdslb.com/..."`**；<br>• **高危线上细节**：无追番数时 B 站直接返回 **`follows: "-"`**（单短横线字符串）！ | ① 封面优先取 `cover`（回退 `square_cover`/`ep_cover`），经 `normalize_image_url` + Host 层 `proxy_image` 代理（避免 `http://` 混内容或 403）；<br>② `follows` 为 `""` 或 `"-"` 时统一归一化为空串（前端不展示 `· -` 噪点）；<br>③ `BilibiliClient` 内置按 `timeline_type` 分键的 **10 分钟 TTL 缓存**，`force_refresh: true` 旁路刷新；<br>④ 游客态与登录态 100% 均可浏览！ |
| **4** | `VideoInteractBar.vue` 长按三连边界 | 核查 `VideoInteractBar.vue:90-128, 782-815` | 已有 `pendingAction: 'triple'` 与 `services.catalog.interact({ action: 'triple', ... })` 完整乐观更新与回滚逻辑；但点赞按钮当前仅绑定单击 `toggleLike`。 | 挂接指针状态机（`180ms` 短按宽限 + `570ms` 进度填满 = `750ms` 触发 `triple`，`> 12px` 移动 / `pointercancel` / `pointerleave` / `blur` 安全取消，满时 `suppressNextClick` 拦截紧随合成 `click` 防反手取消赞），已三连 / 未登录 / `!canAidInteract` 不启长按，尊重 `prefers-reduced-motion`。 |
| **5** | `SourceAdapter` trait 零波及扩展 | `native/host/src/source.rs` | 仓库已有 17 个历史 `sprint*_rpc.rs` 手写 `impl SourceAdapter`。 | 新增 `pgc_timeline` 在 `SourceAdapter` trait 提供默认实现，仅在 `BilibiliSource` / `FixtureMediaSource` / `sprint22_rpc.rs` 覆写，**0 改动历史 17 个测试文件**。 |

---

## 1. Pillar 1：长按点赞「一键三连」+ 评论 `@用户` 空间直达

### 1.1 Rust 后端与 Contracts（Wave 1）

1. **`native/core/src/domain/catalog.rs`**：
   - `CommentItem` 新增 `#[serde(default)] pub mentions: HashMap<String, String>`（`uname -> mid`；仅当非空时在 `host.rs` `comment_item_dto` 中输出 `"mentions": item.mentions`，保持常规评论 JSON 零膨胀）。
2. **`native/core/src/infrastructure/bilibili.rs`**：
   - 新增内部结构：
     ```rust
     #[derive(Default, Deserialize)]
     struct RawReplyMentionMember {
         #[serde(default, deserialize_with = "deserialize_string_or_u64")]
         mid: String,
         #[serde(default, deserialize_with = "deserialize_null_default")]
         uname: String,
     }
     ```
   - `RawReplyContent`（`L7566`）新增 `#[serde(default, deserialize_with = "deserialize_null_default")] members: Vec<RawReplyMentionMember>`；
   - `map_raw_reply` 遍历 `raw.content.members`：仅当 `uname.trim()` 非空且 `mid.trim()` 为正数字串（`!= "0"` 且全 ASCII 数字）时写入 `mentions.insert(uname, mid)`（自然覆盖主评论列表 `/x/v2/reply/wbi/main`、楼中楼 `/x/v2/reply/reply` 及发表返回评论！）。
3. **Contracts & Web Types**：
   - `packages/contracts/src/app-methods.ts` `CommentItemDto` 与 `apps/web/src/types/comments.ts` `CommentModel` 均新增可选字段 `mentions?: Record<string, string>`；`NativeServices.ts` 透传合法非空 `mentions`。

### 1.2 前端交互与渲染（Wave 2 — Web-1）

1. **评论 `@用户` 精准直达（`richText.ts` & `CommentItem.vue`）**：
   - `ParseRichTextOptions` 新增可选 `mentions?: Record<string, string>`；
   - `matchMention(content, pos, mentions?)`：若传入非空 `mentions`，先按 `uname` 长度降序匹配精确前缀（命中即返回 `{ text: '@' + uname, name: uname }`，支持含空格/点号昵称），否则回落原 `MENTION_BODY`；
   - `CommentItem.vue`：将 `comment.mentions` 传入 `parseCommentRichText`；渲染 `segment.type === 'mention'` 时查找 `mid = comment.mentions?.[segment.name]`：
     - 命中有效 `mid` → 渲染极简 `<button type="button" class="mention-jump" :aria-label="`前往 ${segment.name} 空间`" data-testid="comment-mention-jump" @click.stop="emit('openAuthor', mid)">{{ segment.text }}</button>`；
     - 未命中 → 保持 `<span class="seg-mention">{{ segment.text }}</span>`（绝不做假搜索/假跳转！）。
2. **长按点赞「一键三连」（`VideoInteractBar.vue`）**：
   - 保持既有按钮外框尺寸、文案与布局 0 变化，内部叠放轻量纯 CSS 进度指示条/微弱背景推进层（`@media (prefers-reduced-motion: reduce)` 降级为静态柔和脉冲，0 `box-sizing`，0 `backdrop-filter`）；
   - 状态机常量：`HOLD_GRACE_MS = 180`、`HOLD_TRIGGER_MS = 750`、`MOVE_CANCEL_PX = 12`；
   - **护栏条件**：`!canAidInteract || !isAuthenticated || alreadyTripled || pendingAction !== ''` 时 `pointerdown` 直接返回（交由原生 `click` 走正常 `toggleLike` / 登录引导）；
   - **指针与防反手取赞**：
     - `pointerdown`（鼠标仅限 `e.button === 0`）：记录起点 `(x, y)`，启 `180ms` 宽限计时器 → 满 `180ms` 进入 `tripleHolding = true` 并启剩余 `570ms` 触发计时器；
     - `pointermove` 超 `12px`、`pointerup`、`pointercancel`、`pointerleave`（mouse）、`window.blur`、`onBeforeUnmount` 一律取消全部计时器并重置状态；
     - 满 `750ms` 瞬间置 `suppressNextClick = true`（附 `400ms` 自动复位保险定时）并调用既有 `performTriple()`；在 `onLikeClick` 入口若 `suppressNextClick` 为真则清标记并 `return`，杜绝三连刚成功就被合成 `click` 反手取消点赞！

---

## 2. Pillar 2：消息中心 `/messages` 原地快捷回复 & 快捷点赞

### 2.1 Rust 后端与 Contracts（Wave 1）

1. **`MessageTarget`（`catalog.rs`）**新增 `#[serde(default)] pub liked: bool`；
2. **`bilibili.rs`**：
   - 在 `RawMsgFeedTarget` **与** `RawMsgFeedEntry` 均增补 `#[serde(default, deserialize_with = "deserialize_i32_lenient")] like_state: i32`；
   - `extract_message_target(item, entry_like_state)` 计算 `liked = item.like_state == 1 || entry_like_state == 1`；
   - `host.rs` `message_item_dto` 在 `target` 中输出 `"liked": target.liked`；
   - `MockNativeTransport.ts` 确保 `comments.like` 与 `comments.post` 在**仅传 `{ oidStr, replyType }`（无 `videoId`）**时同样正常工作（覆盖 `type=17` 19 位动态雪花 ID！）。
3. **Contracts & Web Types**：
   - `MessageTargetDto` 与 `apps/web/src/types/messages.ts` `MessageTarget` 新增可选/布尔 `liked?: boolean`（`NativeServices.ts` 归一为 `liked: Boolean(dto.liked)`）。

### 2.2 前端原地互动状态机（Wave 2 — Web-2：`pages/messages/**`）

1. **精准交互资格门控（`canInlineInteract(item)`）**：
   - 仅当 `(item.kind === 'reply' || item.kind === 'at')` 且 `item.target?.rpid && item.target.rpid > 0` 且 `Boolean((item.target?.oidStr && item.target?.replyType) || item.target?.bvid)` 时为 `true`；
   - `like`、`system` 及不可评/已删条目严格 `false`（**0 DOM**）。
2. **原地快捷点赞（`toggleInlineLike(item)`）**：
   - 并发锁 `likingMessageIds: Set<number>` 防双击；
   - 乐观翻转该条 `target.liked` 并调用 `services.comments.like({ ...buildCommentTarget(item.target), rpid: item.target.rpid, liked: nextLiked })`；
   - 失败精准回滚 `target.liked` 并经 `humanizeAppError` 展示行内克制错误提示；`@click.stop` 严防误触发整行跳转。
3. **手风琴单行快捷回复（`MessagesPageView.vue` & `useMessagesPage.ts`）**：
   - 同一时间仅允许 1 行展开（`replyingMessageId: number | null`），点击另一行「回复」平滑切换并自动聚焦输入框；按 `Escape` 或点「取消」收起；
   - 输入框单行紧凑（`Surface-2` 圆角 `10px`，`placeholder="回复 {actorName}…"`，`maxlength="1000"`，`Ctrl/Cmd+Enter` 或点击「发送」提交），按钮与触控区 `>= 44px`，`320px` 零横向溢出；
   - **精准 `root` / `parent` 构造**：
     - `const root = target.rootRpid && target.rootRpid > 0 ? target.rootRpid : target.rpid`
     - `const parent = target.rpid`
     - 若 `root !== parent` 且 `item.actorName` 非空，自动前置 `回复 @${item.actorName} :`（避免重复前置）；
   - 调用 `services.comments.post({ ...buildCommentTarget(target), message, root, parent })`；
   - 成功：清空草稿、收起输入框、行内或轻提示「已回复」，不打断后台 `MiniPlayerBar`；
   - 失败：**保留草稿内容不丢失**，经 `humanizeAppError` 展示清晰中文提示（`-404`/`12006`、`12002`、风控等）。

---

## 3. Pillar 3：B 站官方「新番 / 国创每日放送时间表」（`/pgc/web/timeline`）

### 3.1 Rust 后端、缓存与 Host RPC（Wave 1）

1. **领域模型（`native/core/src/domain/catalog.rs`）**：
   ```rust
   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct PgcTimelineEpisode {
       pub season_id: u64,
       pub ep_id: u64,
       pub title: String,
       pub cover_url: String,
       pub pub_time: String,
       pub pub_ts: u64,
       pub pub_index: String,
       pub published: bool,
       pub delayed: bool,
       pub delay_index: String,
       pub delay_reason: String,
       pub follows: String,          // "-" 与空白统一归一化为 ""
   }

   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct PgcTimelineDay {
       pub date: String,
       pub date_ts: u64,
       pub day_of_week: u8,          // 1..=7
       pub is_today: bool,
       pub episodes: Vec<PgcTimelineEpisode>,
   }

   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct PgcTimelineResult {
       pub timeline_type: u8,        // 1=番剧, 4=国创
       pub days: Vec<PgcTimelineDay>,
   }
   ```
2. **`BilibiliClient::pgc_timeline`（`bilibili.rs`）**：
   - 签名：`pub async fn pgc_timeline(&self, timeline_type: u8, before: u8, after: u8, force_refresh: bool) -> Result<PgcTimelineResult, BilibiliError>`；
   - 校验 `matches!(timeline_type, 1 | 4)`（非法返回 `InvalidInput`）；`before = before.min(6)`，`after = after.min(6)`；
   - 缓存字段：`pgc_timeline_cache: Mutex<HashMap<(u8, u8, u8), (Instant, PgcTimelineResult)>>`（TTL = **10 分钟**，最多 8 键，仅 `!force_refresh` 时读缓存）；
   - 请求 `GET https://api.bilibili.com/pgc/web/timeline?types={timeline_type}&before={before}&after={after}`（`Referer: https://www.bilibili.com/anime/timeline/`）；
   - 宽松包络解析：同时兼容 `result: Option<Vec<RawTimelineDay>>` 与 `data: Option<Vec<RawTimelineDay>>`；
   - 宽松字段解析：`episode_id`（兼容别名 `ep_id`）、`published`（`0/1/bool`）、`delay`（`0/1/bool`）、`is_today`（`0/1/bool`）、封面优先 `cover` 回退 `square_cover` / `ep_cover` 经 `normalize_image_url`、`follows` 为 `"-"` 或空串时归 `""`。
3. **Host RPC & 图片代理（`host.rs`）**：
   - 注册 `"pgc.timeline"`：入参 `{ timelineType: 1 | 4; before?: number; after?: number; forceRefresh?: boolean }`，对每集 `cover_url` 经 `self.proxy_image(...)` 代理后返回 `PgcTimelineResultDto`。

### 3.2 前端时间表与零顶栏整合（Wave 2 — Web-3）

1. **`PgcFollowView.vue` & `usePgcFollowPage.ts` & `favorites/index.vue`**：
   - 顶部分段自然扩展为：`追番` (`1`) | `追剧` (`2`) | `时间表` (`'timeline'`)；
   - **游客态全开放时间表**：未登录时顶部分段依然可见（切至 `时间表` 正常浏览公开排期，仅在 `追番` / `追剧` 展示登录引导；登录态与游客态均支持 `/favorites?tab=pgc-follow&view=timeline` 直达！）；
   - `commandRegistry.ts` 新增导航命令 `nav:pgc-timeline`（「新番放送时间表」，关键词 `timeline / 新番 / 国创 / 放送 / 时间表 / 排期`，跳 `{ path: '/favorites', query: { tab: 'pgc-follow', view: 'timeline' } }`）。
2. **`usePgcTimeline.ts`（NEW）& `PgcTimelineView.vue`（NEW）**：
   - 内置两态切换：`番剧 (1)` | `国创 (4)`，按 `timelineType` 懒加载并内存缓存（切回不重拉、切换日期 **0 网络请求**！），带 `requestVersion` 防快切竞态；
   - 日期条：单行横向可滚胶囊条（`data-no-pull-refresh`），展示周几 + 日期（当天高亮「今天」并默认选中）；`320px` 零溢流，触控高度 `>= 44px`；
   - 放送卡片：宽屏/Pad 2 列、手机单列；左侧 `pubTime`（`tabular-nums`）+ 纯净 `MediaCover`（**0 封面角标/贴纸**）；右侧标题（2 行省略）+ 状态副行（已播：`更新至 {pubIndex}`；未播：`{pubIndex} · 待开播`；延期：`{delayReason || '本周停更'}`；非空 `follows` 以 `· {follows}` 轻柔附注）；
   - 点击导航：`ep.published && !ep.delayed && ep.epId > 0` → `mediaStore.remember(...)` + `/video/ep${ep.epId}`；否则 → `/video/ss${ep.seasonId}`；
   - 支持 `usePullToRefresh`（传 `forceRefresh: true`）与空日提示（「当天暂无排期更新」），报错全走 `humanizeAppError`。

---

## 4. 100% 互斥并行文件所有权矩阵（Zero-Collision Ownership Plan）

### Wave 1：Rust Core + Host + Contracts + Types + Services + Mock（串行前置，1 名 `kubuntu-rust-engineer`）

| 所有权文件 | 变更摘要 |
| :--- | :--- |
| `native/core/src/domain/catalog.rs` | `CommentItem.mentions`、`MessageTarget.liked`、新增 `PgcTimelineEpisode` / `PgcTimelineDay` / `PgcTimelineResult` |
| `native/core/src/infrastructure/bilibili.rs` | `RawReplyContent.members` 解析、`RawMsgFeedTarget`+`RawMsgFeedEntry` 双位置 `like_state` 解析、新增 `pgc_timeline`（10m 缓存 + `force_refresh` + `follows == "-"` 清洗） |
| `native/core/tests/bilibili_adapter.rs` | 单测覆盖 `content.members` 精确映射与无效 MID 过滤、`like_state` 双位置解析、`/pgc/web/timeline` `result`/`data` 包络与缓存/强刷 |
| `native/host/src/source.rs` | `SourceAdapter::pgc_timeline` 默认实现 + `BilibiliSource` 覆写（0 改动历史 17 个测试） |
| `native/host/src/fixture.rs` | 补齐 `test-fixtures`（评论 `mentions`、消息 `liked`、番剧/国创时间表数据） |
| `native/host/src/host.rs` | `comment_item_dto.mentions`、`message_item_dto.target.liked`、注册 `pgc.timeline` RPC（封面经 `proxy_image`） |
| `native/host/tests/sprint22_rpc.rs` *(NEW)* | 端到端 Host RPC 测试覆盖 `mentions`、`liked`、`comments.{like,post}` 纯 19 位 `oidStr`+`replyType=17`、`pgc.timeline` |
| `packages/contracts/src/app-methods.ts` | 冻结 `CommentItemDto.mentions`、`MessageTargetDto.liked`、`pgc.timeline` DTO & RPC |
| `apps/web/src/types/{comments,messages,pgcFollow}.ts` | `CommentModel.mentions`、`MessageTarget.liked`、`PgcTimelineType/Episode/Day/Result` |
| `apps/web/src/services/NativeServices.ts` | 透传 `mentions` & `liked`、新增 `pgc.timeline(...)` |
| `apps/web/test-support/MockNativeTransport.ts` | 完善 `comments.{like,post}` 纯 `{ oidStr, replyType }` 支持 + 补齐 `mentions` / `liked` / `pgc.timeline` Mock |

> **Wave 1 退出门禁**：`cargo test --workspace` + `cargo test -p miao-native-host --features test-fixtures` + `npm --prefix apps/web run typecheck` + `npm --prefix apps/web run test` 全部 **100% PASS** 后解锁 Wave 2。

---

### Wave 2：3 名并行 `kubuntu-web-engineer`（严格满足 `Web-1 ∩ Web-2 ∩ Web-3 = ∅`）

| 工程师 | 负责 Pillar | 独占文件列表（禁止越界修改任何其他文件） |
| :--- | :--- | :--- |
| **Web-1** | **Pillar 1**：长按点赞「一键三连」动效 + 评论 `@用户` 空间直达 | `apps/web/src/components/video/VideoInteractBar.vue`<br>`apps/web/src/components/video/__tests__/videoInteractLongPress.spec.ts` *(NEW)*<br>`apps/web/src/components/comments/richText.ts`<br>`apps/web/src/components/comments/CommentItem.vue`<br>`apps/web/src/components/comments/__tests__/commentMentions.spec.ts` *(NEW)* |
| **Web-2** | **Pillar 2**：消息中心 `/messages` 原地快捷回复 & 快捷点赞 | `apps/web/src/pages/messages/types.ts`<br>`apps/web/src/pages/messages/hooks/useMessagesPage.ts`<br>`apps/web/src/pages/messages/components/MessagesPageView.vue`<br>`apps/web/src/pages/messages/index.vue`<br>`apps/web/src/pages/messages/__tests__/**` |
| **Web-3** | **Pillar 3**：新番 / 国创每日放送时间表 + `Ctrl+K` 快捷入口 | `apps/web/src/components/command/commandRegistry.ts`<br>`apps/web/src/components/command/__tests__/**`<br>`apps/web/src/pages/favorites/hooks/usePgcTimeline.ts` *(NEW)*<br>`apps/web/src/pages/favorites/components/PgcTimelineView.vue` *(NEW)*<br>`apps/web/src/pages/favorites/components/PgcFollowView.vue`<br>`apps/web/src/pages/favorites/hooks/usePgcFollowPage.ts`<br>`apps/web/src/pages/favorites/index.vue`<br>`apps/web/src/pages/favorites/__tests__/**` |

**互斥性数学校验**：
- `Web-1 ∩ Web-2 = ∅`
- `Web-1 ∩ Web-3 = ∅`
- `Web-2 ∩ Web-3 = ∅`
- Wave 1 冻结全部共享契约与类型，Wave 2 三路开发零合并冲突。

---

## 5. 架构合规与合入检查清单（Merge Gate）

1. **Rust 安全与防御反序列化**：
   - `native/core` 严格保持 `#![forbid(unsafe_code)]`，全部新增 Raw Struct 使用宽松反序列化器；
   - `pgc_timeline` 强制校验 `types ∈ {1, 4}`、`before/after <= 6`，封面走 `proxy_image`，`follows == "-"` 归一为空串；
   - `cargo test --workspace` 与 `cargo test -p miao-native-host --features test-fixtures` 全绿、0 警告。
2. **静态架构与 UI 规则门禁**：
   - `npm --prefix apps/web run check:architecture`（含零裸异常泄漏检查）0 违例；
   - `npm --prefix apps/web run check:ui-rules`（0 `box-sizing`、0 `v-html`、0 滚动 `backdrop-filter`）；
   - `npm --prefix apps/web run typecheck`、`npm --prefix apps/web run test`、`npm --prefix apps/web run build` 全绿。
3. **生命周期与性能红线**：
   - `VideoInteractBar` 长按三连全部定时器（宽限、触发、click 抑制复位）在 `onBeforeUnmount` 100% 清理，尊重 `prefers-reduced-motion`；
   - `/messages` 行内交互不中断 `MiniPlayerBar`，`like`/`system` 行严格 `0 DOM`；
   - 时间表游客可浏览，切日期 0 网络请求，0 封面贴纸；
   - `tool/perf-audit.mjs` 全 12 组合 `EXIT_CODE: 0`（`rAF p99 <= 20ms`，`0` LongTasks `> 50ms`，50 次路由切换堆增长 `<= 15%`）。
4. **真机实测与账号安全红线**：
   - 小米平板 5 Pro 真机全链路实测 3 大支柱，严守账号数据安全红线（长按三连演练中途松手/划开验证取消不误扣币；`/messages` 严禁向陌生用户发测试回复；时间表纯只读可全量点播实测）。
