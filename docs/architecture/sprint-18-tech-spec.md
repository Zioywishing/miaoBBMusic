# Sprint 18 技术架构规格书 — 消息精准定位闭环、UP 主公开收藏夹与订阅闭环、搜索分区与每周必看期数

- **文档版本**：v1.0
- **对应 PRD**：`docs/product/sprint-18-prd.md`
- **工作分支**：`sprint/18-bili-core-polish`（基于 `main` `0d94117`）
- **适用纪律**：`docs/sprints/product-principles.md`（Laws 1–6）、`docs/design/ui-craft-skill.md`（Design System v3.0）、`#![forbid(unsafe_code)]`、`check:architecture`、`check:ui-rules`
- **防御反序列化铁律**（吸取 Sprint 17 整数 `kid` 线上教训）：所有新增与修改的外部 B 站 Raw Struct **严禁裸用 `String`/`u64`/`i32`/`bool`**，必须全面使用既有宽松反序列化器：`deserialize_string_or_u64`、`deserialize_u64_lenient`、`deserialize_opt_u64_lenient`、`deserialize_i32_lenient`、`deserialize_bool_lenient`、`deserialize_opt_bool_lenient`、`deserialize_null_default`。

---

## 0. 真实 B 站线上只读接口实测结论（Live API Verification Matrix）

设计前已在 `kubuntu` 完成全部 5 类 B 站生产接口与官方前端包只读核验，提前消除 6 个高危线上坑点：

| # | 实测目标 | 实测端点与请求条件 | 线上实测真实响应 / 关键发现 | 强制工程对策 |
| :-: | :--- | :--- | :--- | :--- |
| **1** | 楼中楼精准定位 (`/x/v2/reply/reply`) | 有效：`GET /x/v2/reply/reply?type=1&oid=117773673960863&root=326875056208&pn=1&ps=5`（带 `buvid3`）<br>无效：`root=999999999999999` | **有效返回** `code: 0`，`data.page: { num: 1, size: 5, count: 4 }`，`data.root` 含 `rpid`, `rpid_str`, `oid`, `oid_str`, `type`, `root`, `parent`, `rcount`, `like`；`data.replies[]` 含精确楼中楼。<br>**高危坑点**：无效或已删除 `root` 实测返回 **`code: 12006, message: "没有该评论", data: null`**（不仅仅是 `-404` / `12022`！）。 | `host.rs` `error_dto` 将 `BilibiliError::Api { code: 12006 \| 12022 \| -404, .. }` 在评论路径映射为结构化错误码 **`COMMENT_NOT_FOUND`**；`CommentSection` 收到 `COMMENT_NOT_FOUND` 或 `root === null` 时优雅展示可关闭轻提示「原评论可能已被删除或折叠」，不阻断下方正常主评论流。 |
| **2** | UP 主公开收藏夹 (`/x/v3/fav/folder/created/list`) 与单夹状态 (`resource/list`) | `GET /x/v3/fav/folder/created/list?up_mid=12515683&pn=1&ps=20`<br>`GET /x/v3/fav/resource/list?media_id=4078704583&pn=1&ps=3` | **公开账号**（`12515683`）返回 `code: 0, data: { count: 13, has_more: false, list: [...] }`，每项实测含：`id: 4078704583`, `fid`, `mid`, `attr: 22`（bit 0 `attr & 1 == 0` 公开、`== 1` 私密；bit 1 默认夹）, `title`, `cover`（实测为 **`http://i2.hdslb.com/...`**！）, `intro`, `fav_state: 0 (int)`, `media_count: 28`, `upper`。<br>`resource/list` 的 `data.info` 实测同样自带 **`fav_state: 0 (int)`** 与 `intro: String`。<br>**隐藏隐私账号**（`208259`/`946974`/`2`）有时返回 `code: 0, count: 0, list: null`，部分账号或带 Cookie 场景返回 `code: 22115`。 | ① 对 `cover` 统一执行 `normalize_image_url` + `proxy_image`；<br>② `code == 22115 \| 11202 \| 11203` 返回结构化 `privacy_hidden: true`；`code == 0` 空列表诚实返回空态；<br>③ `CloudFavInfoRaw` 补齐 `fav_state`（`deserialize_i32_lenient`）与 `intro`（`deserialize_null_default`），对外暴露 `is_subscribed: fav_state == 1`。 |
| **3** | 订阅 / 取消订阅他人收藏夹 (`fav` / `unfav`) | 实测 `POST /x/v3/fav/folder/fav` & `POST /x/v3/fav/folder/unfav` + 直查 `space.bilibili.com` 生产 JS 包 `index-1a3d92b0.js` | **关键纠偏（第一方源码实锤！）**：<br>`index-1a3d92b0.js` 生产源码确认为：<br>`POST /x/v3/fav/folder/fav` 参数 **`media_id`**（+ `csrf`）；<br>`POST /x/v3/fav/folder/unfav` 参数 **`media_id`**（+ `csrf`）！<br>**绝不是 `rid`！**（`rid` 仅用于视频单条点赞/收藏 `/x/v3/fav/thump/up` 与 `/resource/deal`）。游客态两接口均实测返回 HTTP 200 `code: -101`（端点 100% 线上存活）。 | `cloud_favorite_subscribe` 与 `cloud_favorite_unsubscribe` 严格通过 `self.post_form` 发送 `media_id=<folder_id>&csrf=<bili_jct>`（携带 `Referer: https://space.bilibili.com/`）；对重复订阅幂等码（如 `11201`）优雅视为成功，绝不吞掉 `-101`/`-111` 鉴权错误。 |
| **4** | 视频搜索官方分区 (`tids`) | `GET /x/web-interface/search/type?search_type=video&keyword=教程&tids={0\|3\|36}&page=1`（带 `buvid3` + `Referer: https://search.bilibili.com/`） | `tids=0` 返回混合分区（亲子/计算机/手游）；`tids=3`（音乐）100% 返回音乐子分区（`音乐教学`/`原创音乐`/`演奏`）；`tids=36`（知识）100% 返回知识子分区（`校园学习`/`职业职场`/`野生技能协会`）。 | `search_videos_filtered` 新增 `tid: Option<u32>`（14 主分区白名单校验），将 `tids` 同时传入 WBI `/x/web-interface/wbi/search/type` 与匿名/风控降级路径 `/x/web-interface/search/type`。 |
| **5** | 每周必看往期列表 & 单期直取 (`series/list` & `series/one`) | `GET /x/web-interface/popular/series/list`<br>`GET /x/web-interface/popular/series/one?number=250` | `series/list` 返回 **402 期**，**按期号严格倒序**（`[0].number = 403` 最新 → `[-1].number = 1` 最早），字段为 `{ number: int, subject: str, status: int, name: str }`（**无 `label` 字段**）。<br>**高危风控坑点**：无 `buvid3` 调 `series/one?number=250` 返回 **`code: -352`**；带上 `buvid3` 后实测返回 **`code: 0`**（`list_len = 38`，含 `config.{number, subject, name, label}`）。 | ① `weekly_series_list()` 内置 30 分钟内存缓存并补齐 `label = format!("第 {} 期", number)`；<br>② `ranking_board_with_issue` 调 `series/one` 前**必须先 `self.ensure_buvid3().await`**；<br>③ **Q2 诚实防退化**：当用户显式选择 `weekly_number = Some(n)` 失败时，**严禁**静默回退到全站 `fetch_popular_feed(1)` 冒充该期内容！ |
| **6** | 消息中心 `MessageTarget` 全类型映射 (`/x/msgfeed/{reply,at,like}`) | 核查 `bilibili.rs:4761-4945, 8428-8450, 8757-8800` | 现有 `RawMsgFeedTarget` 缺少 `/x/msgfeed/like` 常用的 `item_id`、`type`（`item_type`）、`business`、`target_id` 字段；且 `MessageTarget` 仅把 `subject_id` 映射为 JS `number` 类型的 `aid`，导致 `type=17` 的 **18–19 位动态雪花 ID 超出 `Number.MAX_SAFE_INTEGER (2^53 - 1)` 精度丢失**！ | `RawMsgFeedTarget` 增补宽松反序列化的 `item_id`、`item_type`、`business`、`target_id`；`MessageTarget` 新增 `oid_str: Option<String>`（无损十进制字符串）与 `reply_type: Option<u32>`，明确划分 `video` / `dynamic` / `other` 三类路由。 |

---

## 1. Pillar 1：消息中心全链路精准定位闭环

### 1.1 Rust 领域模型与消息解析（`native/core/src/domain/catalog.rs` & `bilibili.rs`）

1. **扩展 `MessageTarget`（`catalog.rs:642`）**：
   ```rust
   #[derive(Clone, Debug, Default, PartialEq, Eq)]
   pub struct MessageTarget {
       pub kind: String,               // "video" | "dynamic" | "other"
       pub bvid: Option<String>,       // 视频 BV / av / PGC ep|ss 标识
       pub aid: Option<u64>,           // 仅 video 有效（dynamic 时可置 None 或仅保留 oid_str）
       pub oid_str: Option<String>,    // 64 位无损十进制字符串（保真 18–19 位 type=17 动态雪花 ID）
       pub reply_type: Option<u32>,    // 1=视频, 11=图文动态, 17=纯文字/转发动态, 12=专栏等
       pub rpid: Option<u64>,          // 精确目标评论 ID（回复/@/赞的评论）
       pub root_rpid: Option<u64>,     // 根评论 ID（楼中楼时 > 0 且 != rpid）
       pub title: String,
       pub cover_url: Option<String>,
       pub uri: Option<String>,
   }
   ```
2. **扩展 `RawMsgFeedTarget`（`bilibili.rs:8428`，全宽松反序列化）**：
   新增字段：
   - `#[serde(default, deserialize_with = "deserialize_u64_lenient")] item_id: u64`（`/x/msgfeed/like` 被点赞评论的 `rpid` 或动态 ID）
   - `#[serde(default, deserialize_with = "deserialize_u64_lenient")] target_id: u64`（被回复的父评论 ID）
   - `#[serde(default, rename = "type", deserialize_with = "deserialize_null_default")] item_type: String`（如 `"reply"` / `"dynamic"` / `"video"`）
   - `#[serde(default, deserialize_with = "deserialize_null_default")] business: String`（如 `"archive"` / `"dynamic"` / `"reply"`）

3. **三类路由精确映射规则（`extract_message_target`）**：
   - **提取 `bvid` / PGC 路由标识**：
     - 优先从 `uri` / `native_uri` 提取 `BV1[A-Za-z0-9]{9}`；
     - 其次提取 `/bangumi/play/(ep\d+|ss\d+)`（复用 Sprint 15 PGC 路由 `/video/ep...`）；
     - 其次若 `business_id == 1 && subject_id > 0` → `Some(format!("av{}", item.subject_id))`。
   - **三类归属划分**：
     1. **`"video"`（视频 / PGC 通知）**：存在有效 `bvid`（含 `av`/`ep`/`ss`）或 `business_id == 1 && subject_id > 0`。
        - `oid_str = (subject_id > 0).then(|| subject_id.to_string())`
        - `reply_type = Some(if business_id > 0 && business_id <= u32::MAX as u64 { business_id as u32 } else { 1 })`
     2. **`"dynamic"`（动态类评论通知）**：未命中 `"video"`，且满足 `matches!(business_id, 11 | 17)` 或 `uri.contains("t.bilibili.com")` 或 `uri.contains("/opus/")` 或 `item.business == "dynamic"`。
        - `oid_str` 优先级：`subject_id > 0` → `subject_id.to_string()`；否则若 `item_type == "dynamic" && item_id > 0` → `item_id.to_string()`；否则从 `t.bilibili.com/(\d+)` 或 `/opus/(\d+)` 正则/数字扫描提取。
        - `reply_type` 优先级：`matches!(business_id, 11 | 17)` → `Some(business_id as u32)`；否则若 `oid_str` 长度 ≥ 17（雪花 ID）→ `Some(17)`；否则 `None`（不瞎猜，缺有效 `reply_type` 时前端不误调接口）。
     3. **`"other"`（不可站内评论定位的外链/专栏等通知，如 `business_id == 12` 专栏）**：
        - 保留 `oid_str`、`reply_type`（若 `business_id > 0`）、`title`、`cover_url`、`uri`，前端不误开视频页或动态抽屉，仅安全回退到 `actorMid` 空间或只读展示。
   - **精确 `rpid` 与 `root_rpid` 提取**：
     - `rpid` 优先级：`source_id > 0` → `Some(source_id)`；否则若 `item_type == "reply" && item_id > 0`（`/x/msgfeed/like` 点赞评论场景！）→ `Some(item_id)`；否则从 `uri`/`native_uri` 末尾 `#reply(\d+)` 提取。
     - `root_rpid`：`root_id > 0` → `Some(root_id)`（若 `root_rpid == rpid` 前端视作顶层主评论）。

4. **Host 错误码与 DTO（`native/host/src/host.rs`）**：
   - `message_item_dto` 在 `target` 对象增补 `"oidStr": target.oid_str` 与 `"replyType": target.reply_type`（保持既有 `bvid`, `aid`, `rpid`, `rootRpid` 全向后兼容）。
   - `error_dto` 新增：
     `HostError::Source(SourceError::Bilibili(BilibiliError::Api { code: 12006 | 12022, .. })) => ("COMMENT_NOT_FOUND", "not_found", false, None)`（同时在 `comments_replies` 中若上游返回 `-404` 亦归类为 `COMMENT_NOT_FOUND`）。

### 1.2 前端精准定位状态机（Wave 2 — Web-1）

1. **`useMessagesPage.ts` & `MessagesPageView.vue`**：
   - **点击分流（彻底修复跳陌生人空间 Bug）**：
     - 分支 1（视频/PGC）：`item.target?.kind === video && item.target.bvid` → 写入 `mediaStore.remember(...)` 并导航至 `/video/${encodeURIComponent(bvid)}?tab=comments`（若 `rpid > 0` 附 `&rpid=${rpid}`；若 `rootRpid > 0 && rootRpid !== rpid` 附 `&root=${rootRpid}`）。
     - 分支 2（动态评论抽屉）：`item.target?.kind === dynamic && item.target.oidStr && (item.target.replyType === 11 || item.target.replyType === 17)` → **原地打开状态 `activeDynamicDrawer`**，懒挂载 `<UiDrawer :open="Boolean(activeDynamicDrawer)" :title="drawerTitle" @close="closeDynamicDrawer">`，内嵌：
       ```html
       <CommentSection
         v-if="activeDynamicDrawer"
         :video-id="`dynamic:${activeDynamicDrawer.oidStr}`"
         :oid="activeDynamicDrawer.oidStr"
         :reply-type="activeDynamicDrawer.replyType"
         :focus-rpid="activeDynamicDrawer.rpid"
         :focus-root-rpid="activeDynamicDrawer.rootRpid"
         hide-heading
         force-show
         @open-video="handleDrawerOpenVideo"
         @navigate-away="closeDynamicDrawer"
       />
       ```
       - 抽屉标题由 `UiDrawer` 的 `:title` 唯一提供（如「动态评论」），`<CommentSection hide-heading>` **严禁重复标题**；
       - 抽屉内点击用户头像或视频链接：`@navigate-away` / `@open-video` 先同步关闭抽屉，再执行路由跳转，杜绝残留遮罩与焦锁；
       - `clickable` 判定升级为 `Boolean((item.target?.kind === video && item.target.bvid) || isDynamicDrawerTarget(item.target) || item.actorMid)`。
     - 分支 3（兜底）：其他无站内定位载体的通知，若有 `actorMid` 则跳转 `/space/:actorMid`，否则只读。

2. **`pages/video-detail/index.vue` & `VideoDetailView.vue`**：
   - 解析 `route.query.rpid` 与 `route.query.root`（严格正整数校验 `> 0`，非当前 `props.videoId` 时返回 `null`）。
   - 当 `route.query.tab === comments` 或 `focusRpid !== null` 时：
     - `VideoDetailView.vue` 自动切到桌面右侧 `desktopSideTab = comments` 与移动端 `mobileTab = comments`；
     - `showCommentsForDetail = computed(() => settingsStore.showComments || Boolean(props.focusRpid || props.focusRootRpid))`（不受默认隐藏评论开关阻断，仅临时展开发起本次定位）；
     - 向桌面与移动两处 `<CommentSection>` 透传 `:focus-rpid="focusRpid"`、`:focus-root-rpid="focusRootRpid"`、`:force-show="Boolean(focusRpid || focusRootRpid)"` 与 `@clear-focus="emit(clearFocusComment)"`；
     - `clearFocusComment` 通过 `router.replace` 仅删除 `rpid` / `root`（保留其余有效参数）。

3. **`CommentSection.vue` 精准定位状态机（100% 真实服务端数据，0 假翻页）**：
   - 新增 Props：`focusRpid?: number | null`、`focusRootRpid?: number | null`；新增 Emit：`clearFocus: []`。
   - 设 `targetRoot = computed(() => props.focusRootRpid || props.focusRpid || null)`，`targetRpid = computed(() => props.focusRpid || props.focusRootRpid || null)`。
   - **独立版本号 `focusRequestVersion`** 防止快切视频/抽屉时过期定位响应串台；`onBeforeUnmount` / `onDeactivated` 清理高亮滚动计时器。
   - 当首屏主评论加载完成（或 `focusRpid`/`focusRootRpid` 变更且已有 `oid`/`aid`）时触发 `resolveFocusedComment()`：
     - **路径 A（首屏已命中）**：在 `pinned` 或 `items` 中找到 `rpid === targetRoot`：
       - 不渲染额外顶部重复卡片；若 `targetRpid !== targetRoot`，自动调用既有 `loadReplies(matchedRoot)` 展开该条楼中楼；
       - `nextTick()` 查找 `[data-comment-rpid="${targetRpid}"]`，平滑滚动居中并施加 `.is-focused` 柔和指示态（`Surface-2` 底色 + 左侧 `2px solid var(--accent)`）。
     - **路径 B（首屏未命中，热门视频常态）**：
       - 直调真实 `services.comments.replies({ videoId, aid, oidStr, replyType, root: targetRoot, page: 1, pageSize: 20 })`；
       - 若返回 `root !== null`：在主评论流上方渲染独立的「定位评论」区块（`Surface-1` 容器、`12px` 圆角、1px hairline 边框，头部轻质文案「来自消息通知」+ 右侧「收起定位」按钮）：
         - 完整复用 `<CommentItem>` 渲染 `focusedRoot` 与其 `focusedReplies`（支持继续加载更多楼中楼、点赞、回复、复制、删除自己评论、图片 Lightbox、富文本跳转），精确高亮 `targetRpid`；
         - 点「收起定位」清空定位状态并 `emit(clearFocus)`。
     - **路径 C（原评论已删除/折叠）**：
       - 若 `services.comments.replies` 返回 `root === null` 或抛出 `AppError` 且 `code === COMMENT_NOT_FOUND`（含 B 站 `12006` / `12022` / `-404`）：
       - 顶部展示 1 条可关闭的温和提示（`Surface-2`）：「原评论可能已被删除或折叠」+ 关闭按钮，下方正常评论流完全不受影响。

---

## 2. Pillar 2：UP 主空间「公开收藏夹」浏览 + 云端收藏夹「订阅 / 取消订阅」闭环

### 2.1 Rust 领域模型与客户端实现（`catalog.rs` & `bilibili.rs`）

1. **领域模型（`catalog.rs`）**：
   ```rust
   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct SpaceFavoriteFoldersPage {
       #[serde(default)]
       pub items: Vec<CloudFavoriteFolder>,
       #[serde(default)]
       pub page: u32,
       #[serde(default)]
       pub total: u64,
       #[serde(default)]
       pub has_more: bool,
       #[serde(default)]
       pub privacy_hidden: bool,
   }
   ```
   扩展 `CloudFavoriteResourcesPage`（所有新增字段 `#[serde(default)]`）：
   - `#[serde(default)] pub intro: Option<String>`
   - `#[serde(default)] pub is_subscribed: bool`

2. **`BilibiliClient` 新增/升级方法（`bilibili.rs`）**：
   - **`space_favorite_folders(&self, mid: &str, page: u32, page_size: u32) -> Result<SpaceFavoriteFoldersPage, BilibiliError>`**：
     - 校验 `mid` 为非空纯数字；`pn = page.max(1)`，`ps = page_size.clamp(1, 20)`；
     - 请求 `GET https://api.bilibili.com/x/v3/fav/folder/created/list`（Query: `up_mid={mid}`, `pn={pn}`, `ps={ps}`, `platform=web`；Header: `Referer: https://space.bilibili.com/{mid}/favlist`）；
     - 响应码 `22115 | 11202 | 11203` → `Ok(SpaceFavoriteFoldersPage { items: vec![], page: pn, total: 0, has_more: false, privacy_hidden: true })`；
     - 响应码 `0`：全宽松解析 `RawSpaceFavListData { count, has_more, list }`，仅保留公开项（`attr & 1 == 0`），映射为 `CloudFavoriteFolder`（`ownership = "created"`, `is_private = (attr & 1) == 1`, `is_default = (attr & 2) == 2`, `fav_state = raw.fav_state == 1`, `cover_url = non_empty_image(raw.cover)`）；`has_more = data.has_more && !items.is_empty()`。
   - **`cloud_favorite_resources` 升级**：
     - `CloudFavInfoRaw` 补齐 `#[serde(default, deserialize_with = "deserialize_i32_lenient")] fav_state: i32` 与 `#[serde(default, deserialize_with = "deserialize_null_default")] intro: String`；
     - 透传 `is_subscribed: info.as_ref().is_some_and(|i| i.fav_state == 1)` 与 `intro: info.and_then(|i| non_empty(i.intro))`。
   - **`cloud_favorite_subscribe(&self, folder_id: u64) -> Result<(), BilibiliError>`**：
     - 校验 `folder_id > 0`；需要登录 + `bili_jct` CSRF；
     - `POST https://api.bilibili.com/x/v3/fav/folder/fav` Form：**`media_id={folder_id}&csrf={csrf}`**（`Referer: https://space.bilibili.com/`）；
     - 响应 `code == 0 || code == 11201`（已订阅）视为成功；`-101` 返回 `NotAuthenticated`。
   - **`cloud_favorite_unsubscribe(&self, folder_id: u64) -> Result<(), BilibiliError>`**：
     - 校验 `folder_id > 0`；需要登录 + `bili_jct` CSRF；
     - `POST https://api.bilibili.com/x/v3/fav/folder/unfav` Form：**`media_id={folder_id}&csrf={csrf}`**（`Referer: https://space.bilibili.com/`）；
     - 响应 `code == 0 || code == 11202`（未订阅）视为成功；`-101` 返回 `NotAuthenticated`。

3. **Host RPC 与 Contracts**：

| RPC 方法 | 请求 Payload | 响应 DTO |
| :--- | :--- | :--- |
| `space.favorites` | `{ mid: string; page?: number; pageSize?: number }` | `SpaceFavoriteFoldersPageDto`（`items[]` 内封面经 `proxy_image`） |
| `fav.cloud.subscribe` | `{ folderId: number }` | `{ subscribed: true }` |
| `fav.cloud.unsubscribe` | `{ folderId: number }` | `{ unsubscribed: true }` |
| `fav.cloud.resources` *(兼容扩展)* | 不变 | 增补 `intro?: string \| null`, `isSubscribed: boolean` |

### 2.2 前端架构（Wave 2 — Web-2：`stores/cloudFavorites.ts`, `pages/space/**`, `pages/favorites/**`）

1. **`stores/cloudFavorites.ts`**：
   - 新增 `markFoldersStale()`（将 `foldersLoaded = false`，供他人空间订阅/取消订阅成功后触发「收藏 → B 站收藏」下次激活自动刷新）；
   - 新增 `removeCollectedFolder(folderId: number)`（取消订阅成功后同步从 `folders` 移除该项并自动切到首个可用文件夹，零闪烁）。
2. **UP 空间「收藏」Tab（`pages/space/**`）**：
   - `SpaceTab` 扩展为 `videos | collections | favorites | dynamics`；
   - `SPACE_TABS` 4 项：`投稿` | `合集` | `收藏` | `动态`；在 `320px` 屏幕下控制紧凑 padding/gap 确保单行零换行、零页面横向溢流；
   - **严格懒加载**：仅首次切至 `favorites` Tab 时调 `services.space.favorites({ mid, page: 1 })`；切换 `mid` 时清空收藏夹列表与钻取态；
   - **一级网格**：复用合集同款 Design System v3.0 `Surface-1` 卡片（`16:9` 纯净封面 + 标题 + `共 N 个视频`）+ `useInfiniteScroll`；区分 `privacyHidden`（「该 UP 主未公开收藏夹」）与普通空态（「该 UP 主暂无公开收藏夹」）；
   - **二级钻取视图**：
     - 复用 `services.cloudFavorites.resources({ folderId, page })`（自动获取真实 `isSubscribed` 与 `intro`）；
     - 顶部返回条「返回收藏夹列表」+ 标题 + 简介 + `共 N 个视频` + 动作条：「播放全部」「加入队列」+ **`v-if="!model.isSelf"`** 才渲染「订阅收藏夹 / 已订阅」胶囊按钮（未登录点击引导去登录；已登录实时调 `subscribe`/`unsubscribe`，乐观更新 + 失败回滚，成功后调 `cloudFavoritesStore.markFoldersStale()`）；
     - 视频列表复用只读 `<VideoTile>`（不传 `menuRemoveLabel`）+ `useInfiniteScroll`。
3. **云端收藏夹「取消订阅」（`pages/favorites/**`）**：
   - `CloudFavoritesView.vue` 详情头部的现有 `···` `UiPopover` 中，当 `model.selectedFolder.ownership === collected` 时新增 1 项分隔线 + 危险操作 `取消订阅`（`data-testid="cloud-fav-unsubscribe-btn"`）；
   - 点击呼出复用 `UiDialog` 二次确认（「确定取消订阅「{title}」吗？取消后将从你的订阅收藏夹列表中移除。」），确认中禁用按钮防重入；
   - `useCloudFavoritesPage.ts` 调用 `services.cloudFavorites.unsubscribe(folderId)`，成功后调用 `store.removeCollectedFolder(folderId)` 并平滑加载新的选中夹，失败诚实展示错误保留原状态。

---

## 3. Pillar 3：视频搜索「分区筛选 (`tids`)」+ 排行榜「每周必看」真实往期期数

### 3.1 Rust 领域模型与客户端实现（`catalog.rs` & `bilibili.rs`）

1. **视频搜索分区白名单与 `tids` 透传（`bilibili.rs:512-563`）**：
   - 定义官方核心 14 分区白名单常量：
     `const ALLOWED_SEARCH_TIDS: &[u32] = &[0, 1, 4, 36, 188, 3, 160, 211, 181, 177, 119, 129, 234, 223];`
   - 新增 `search_videos_with_tid(&self, keyword: &str, page: u32, order: Option<&str>, duration: Option<u8>, tid: Option<u32>, signer: &WbiSigner) -> Result<SearchPage, BilibiliError>`：
     - `let tid_value = tid.filter(|v| ALLOWED_SEARCH_TIDS.contains(v)).unwrap_or(0).to_string();`
     - 将 `("tids", &tid_value)` 传入 WBI `/x/web-interface/wbi/search/type`；若遇到匿名 `v_voucher` 同样透传 `("tids", &tid_value)` 降级到 `/x/web-interface/search/type`；
     - 保留 `search_videos_filtered` 委托 `search_videos_with_tid(..., None, signer)` 保证 100% 向后兼容既有单测。

2. **每周必看往期期数列表 & 单期直取（`catalog.rs` & `bilibili.rs:1978-2084`）**：
   - 新增领域结构体：
     ```rust
     #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
     #[serde(rename_all = "camelCase")]
     pub struct WeeklySeriesIssue {
         pub number: u32,
         pub subject: String,
         pub name: String,
         pub label: String,
     }
     ```
   - `BilibiliClient` 新增 `weekly_series_cache: Mutex<Option<(Instant, Vec<WeeklySeriesIssue>)>>`（TTL = **30 分钟**）。
   - 新增 **`weekly_series_list(&self) -> Result<Vec<WeeklySeriesIssue>, BilibiliError>`**：
     - 命中 30 分钟缓存直接返回；否则调用 `GET /x/web-interface/popular/series/list`（所有字段宽松反序列化），保留官方倒序（最新期在前），生成 `label = if !name.is_empty() { name.clone() } else { format!("第 {} 期", number) }`，写入缓存并返回。
   - 新增 **`ranking_board_with_issue(&self, board: &str, page: u32, weekly_number: Option<u32>) -> Result<FeedPage, BilibiliError>`**：
     - 调 `/x/web-interface/popular/series/one` 前**必须调用 `self.ensure_buvid3().await`**（防止 `-352` 风控）；
     - 当 `board == "weekly"` 且 `weekly_number` 为 `Some(num)`（`num > 0`）时：
       - **直接请求 `/x/web-interface/popular/series/one?number={num}`**（跳过 `/series/list` 省一次 RTT）；
       - **Q2 诚实守则**：显式指定往期失败或返回空时直接返回错误/空列表，**严禁**回退到全站 `fetch_popular_feed(1)`；
     - 当 `weekly_number == None` 时复用 `weekly_series_list()`（命中缓存即 0 额外请求）取最新一期，保留原有失败降级逻辑；
     - 保留原 `ranking_board(board, page)` 委托 `ranking_board_with_issue(board, page, None)`。

3. **Host RPC 与 Contracts**：

| RPC 方法 | 请求 Payload | 响应 DTO |
| :--- | :--- | :--- |
| `search.videos` *(兼容扩展)* | 增补可选 `tid?: number` | 不变 |
| `feed.weeklyIssues` *(NEW)* | `{}` | `{ items: WeeklySeriesIssueDto[] }` |
| `feed.ranking` *(兼容扩展)* | 增补可选 `weeklyNumber?: number` | 不变（`chartLabel` 返回该期 `name`/`subject`） |

### 3.2 前端架构（Wave 2 — Web-3：`stores/catalog.ts`, `pages/search/**`, `pages/ranking/**`）

1. **视频搜索分区筛选（`stores/catalog.ts`, `pages/search/**`）**：
   - `apps/web/src/types/app.ts`（Wave 1）导出 `SearchTid` 类型与 `SEARCH_VIDEO_TIDS` 常量（14 项官方主分区：`全部 0`、`动画 1`、`游戏 4`、`知识 36`、`科技 188`、`音乐 3`、`生活 160`、`美食 211`、`影视 181`、`纪录片 177`、`鬼畜 119`、`舞蹈 129`、`运动 234`、`汽车 223`）；
   - `stores/catalog.ts` 新增 `tid: SearchTid`（默认 `0`）、`setTid(tid)`，将 `tid` 纳入 `videoSignature` 与 `resetFilters()`；
   - `useSearchPage.ts` & `pages/search/index.vue`：
     - 将 `tid` 同步至 URL query `?tid=<id>`（`0` 时省略），纳入 `hasActiveFilters`（`order !== totalrank || duration !== 0 || tid !== 0`）与 `requestKey`；
     - 切换分区重置页码为 `1` 并触发服务端 `services.search.videos({ keyword, page: 1, order, duration, tid })`。
   - `SearchPageView.vue`：
     - 仅在 `activeTab === video` 的 `.filter-panel` 增加第 3 行 `分区` 单行横向平滑滚动胶囊条（`overflow-x: auto; scrollbar-width: none; data-no-pull-refresh`，`36px` 高，`320px` 零页面溢流）；空态及其他 4 个 Tab 下 `0 DOM`。

2. **排行榜「每周必看」往期期数选择器（`pages/ranking/**`）**：
   - `useRankingPage.ts` & `pages/ranking/index.vue`：
     - 维护 `weeklyIssues: Ref<WeeklySeriesIssue[]>`、`weeklyIssuesLoaded: Ref<boolean>`、`selectedWeeklyNumber: Ref<number | null>`；
     - 仅当 `activeBoard === weekly` 时懒加载一次 `services.feed.weeklyIssues()`（其余 13 榜 **0 请求、0 DOM**）；
     - 解析路由 query `?board=weekly&issue=<number>`；切换期数同步 `router.replace({ query: { board: weekly, issue: String(num) } })` 并立即拉取 `services.feed.ranking({ board: weekly, page: 1, weeklyNumber: num })`（独立缓存按 `weekly:${num}` 或刷新 `weekly` 桶，带 `requestVersion` 防快切竞态）。
   - `RankingPageView.vue`：
     - 在 `.ranking-toolbar` 左侧：仅 `model.activeBoard === weekly && model.weeklyIssues.length > 0` 时渲染紧凑 `UiSelect`（Design System v3.0 `Surface-2`，展示期数名，副文案展示当期 `subject` 主题，**0 新增垂直行**）；
     - 切回其余 13 个榜单时 `v-if` 彻底销毁（`0 DOM`），恢复既有工具栏样式。

---

## 4. 100% 互斥并行文件所有权矩阵（Zero-Collision Ownership Plan）

### Wave 1：Rust Core + Host + Contracts + Web 类型/服务/Mock（串行前置，1 名 `kubuntu-rust-engineer`）

| 所有权文件 | 变更摘要 |
| :--- | :--- |
| `native/core/src/domain/catalog.rs` | 扩展 `MessageTarget`（`oid_str`, `reply_type`）、`CloudFavoriteResourcesPage`（`intro`, `is_subscribed`）；新增 `SpaceFavoriteFoldersPage`、`WeeklySeriesIssue` |
| `native/core/src/infrastructure/bilibili.rs` | 升级 `RawMsgFeedTarget` + `extract_message_target`；新增 `space_favorite_folders`, `cloud_favorite_subscribe`, `cloud_favorite_unsubscribe`, `weekly_series_list`, `search_videos_with_tid`, `ranking_board_with_issue`；升级 `CloudFavInfoRaw` 解析 `fav_state`/`intro`（全部宽松反序列化） |
| `native/core/tests/bilibili_adapter.rs` | 覆盖 3 大支柱单测：19 位雪花 `oid_str` + `like` 评论 `item_id`、`12006` 删评、空间公开收藏夹 + `22115` 隐私 + `fav/unfav` `media_id` 校验、`search` `tids` 透传、`series/list` 缓存 + `series/one` `buvid3` 与指定期数不降级 |
| `native/host/src/source.rs` | 在 `MediaSource` trait 上以**默认实现**新增扩展方法（零改动 13 个历史 `sprint*_rpc.rs`），并在 `BilibiliSource` 完整覆写 |
| `native/host/src/fixture.rs` | 补齐 `test-fixtures` 模拟数据（视频/动态消息带 `oid_str`+`reply_type`、空间公开/隐私收藏夹、订阅状态切换、分区视频搜索、多期每周必看） |
| `native/host/src/host.rs` | 注册 `space.favorites`、`fav.cloud.subscribe`、`fav.cloud.unsubscribe`、`feed.weeklyIssues`；扩展 `search.videos`（`tid`）、`feed.ranking`（`weeklyNumber`）、`message_item_dto`（`oidStr`/`replyType`）、`fav.cloud.resources`（`intro`/`isSubscribed`）；`error_dto` 映射 `12006/12022 -> COMMENT_NOT_FOUND` |
| `native/host/tests/sprint18_rpc.rs` *(NEW)* | 端到端 Host RPC 测试覆盖全部新老扩展接口与错误码 |
| `packages/contracts/src/app-methods.ts` | 冻结全部 Sprint 18 DTO 与 RPC 签名（100% 向后兼容） |
| `apps/web/src/types/app.ts` | 新增 `SearchTid` 与 `SEARCH_VIDEO_TIDS` 常量（14 官方主分区） |
| `apps/web/src/types/messages.ts` | `MessageTarget` 新增 `oidStr: string \| null`, `replyType: number \| null` |
| `apps/web/src/types/cloudFavorites.ts` | `CloudFavoriteResourcesPageModel` 新增 `intro?: string \| null`, `isSubscribed?: boolean` |
| `apps/web/src/types/space.ts` | 新增 `SpaceFavoriteFoldersPage` |
| `apps/web/src/types/ranking.ts` | 新增 `WeeklySeriesIssue` |
| `apps/web/src/services/NativeServices.ts` | 封装 `space.favorites`、`cloudFavorites.{subscribe, unsubscribe}`、`search.videos({ tid })`、`feed.{weeklyIssues, ranking({ weeklyNumber })}` 及 DTO 映射 |
| `apps/web/test-support/MockNativeTransport.ts` | 为全部 Sprint 18 RPC 提供真实可交互前端 Mock |

> **Wave 1 退出门禁**：`cargo test --workspace` + `cargo test -p miao-native-host --features test-fixtures` + `npm --prefix apps/web run typecheck` + `npm --prefix apps/web run test` 全部 **100% PASS** 后再解锁 Wave 2。

---

### Wave 2：3 名并行 `kubuntu-web-engineer`（严格满足 `Web-1 ∩ Web-2 ∩ Web-3 = ∅`）

| 工程师 | 负责 Pillar | 独占文件列表（禁止越界修改任何其他文件） |
| :--- | :--- | :--- |
| **Web-1** | **Pillar 1**：消息全链路精准定位 + 动态评论抽屉 + `CommentSection` 定位状态机 | `apps/web/src/components/comments/CommentSection.vue`<br>`apps/web/src/components/comments/CommentItem.vue`<br>`apps/web/src/components/comments/__tests__/**`<br>`apps/web/src/pages/messages/**`<br>`apps/web/src/pages/video-detail/index.vue`<br>`apps/web/src/pages/video-detail/components/VideoDetailView.vue`<br>`apps/web/src/pages/video-detail/__tests__/**` |
| **Web-2** | **Pillar 2**：UP 空间公开收藏夹 4 Tab 钻取 + 订阅/取消订阅闭环 | `apps/web/src/stores/cloudFavorites.ts`<br>`apps/web/src/pages/space/**`<br>`apps/web/src/pages/favorites/hooks/useCloudFavoritesPage.ts`<br>`apps/web/src/pages/favorites/components/CloudFavoritesView.vue`<br>`apps/web/src/pages/favorites/index.vue`<br>`apps/web/src/pages/favorites/__tests__/**` |
| **Web-3** | **Pillar 3**：视频搜索分区筛选 (`tids`) + 排行榜「每周必看」往期选择 | `apps/web/src/stores/catalog.ts`<br>`apps/web/src/pages/search/**`<br>`apps/web/src/pages/ranking/**` |

**互斥性数学校验**：
- `Web-1 ∩ Web-2 = ∅`
- `Web-1 ∩ Web-3 = ∅`
- `Web-2 ∩ Web-3 = ∅`
- Wave 1 冻结全部共享契约与类型，Wave 2 三路开发零合并冲突。

---

## 5. 架构合规与合入检查清单（Merge Gate）

1. **Rust 安全与防御反序列化**：
   - `native/core` 严格保持 `#![forbid(unsafe_code)]`，所有外部 B 站 JSON Raw Struct 全量使用 lenient 反序列化器，零 `unwrap()`、零 Cookie/CSRF 日志泄漏；
   - `cargo test --workspace` 与 `cargo test -p miao-native-host --features test-fixtures` 全部绿灯、0 警告。
2. **静态架构与 UI 规则门禁**：
   - `npm --prefix apps/web run check:architecture`（0 相对路径导入、0 Store 导入 Service/Contract、0 非法直接 Web I/O）；
   - `npm --prefix apps/web run check:ui-rules`（0 `box-sizing`、0 `v-html`、0 滚动区 `backdrop-filter`）；
   - `npm --prefix apps/web run typecheck`、`npm --prefix apps/web run test`、`npm --prefix apps/web run build` 全绿。
3. **生命周期、精度与性能零退化**：
   - 19 位 `type=17` 动态 `oidStr` 全链路以字符串传递，单元测试断言大整数（如 `"9876543210123456789"`）零精度丢失；
   - `MessagesPageView` 动态抽屉导航离页前先同步关闭抽屉，无残留 `IntersectionObserver` / 焦点锁；`CommentSection` 定位高亮计时器在 `onDeactivated`/`onBeforeUnmount` 彻底清理；
   - `tool/perf-audit.mjs` 全 12 组合 `EXIT_CODE: 0`（`rAF p99 <= 20ms`，`0` LongTasks `> 50ms`，50 次路由切换堆增长 `<= 15%`）。
4. **三端视觉与真机全链路实测**：
   - `320px` 手机实测消息动态 Bottom Sheet 无重复标题、空间 4 Tab 单行不换行、搜索分区条横滑无页面溢流、每周必看 `UiSelect` 不截断；
   - Xiaomi Pad 5 Pro 真机跑通 3 大支柱真实账号闭环，`0` 崩溃、`0` 控制台错误。
