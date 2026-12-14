# Sprint 24 技术架构规格书 — 云端收藏夹服务端排序与搜索时间筛选、关注直播聚合发现与直播间快捷切房、空间「最近投币 / 最近点赞」

- **文档版本**：v1.0
- **对应 PRD**：`docs/product/sprint-24-prd.md`
- **工作分支**：`sprint/24-bili-craft`（基于 `main` `f9e2f08`）
- **适用纪律**：`docs/sprints/product-principles.md`（Laws 1–6）、`docs/design/ui-craft-skill.md`（Design System v3.0）、`#![forbid(unsafe_code)]`、`check:architecture`、`check:ui-rules`（含 `:global(:root` 禁令）
- **防御反序列化铁律**：所有新增外部 B 站 Raw Struct 全量使用既有宽松反序列化器（`deserialize_string_or_u64` / `deserialize_u64_lenient` / `deserialize_i64_lenient` / `deserialize_i32_lenient` / `deserialize_opt_u64_lenient` / `deserialize_null_default`），零脆性裸字段。

---

## 0. 真实 B 站线上只读 API 探针与源码审计结论（Live API Probe Appendix）

设计前已在 `kubuntu` 完成全部 4 组线上只读探测与底层源码审计（全程零账号写操作），提前消除 5 处高危边界：

| # | 实测 / 审计目标 | 实测端点 / 源码定位 | 线上真实实测结论与排坑发现 | 强制工程对策 |
| :-: | :--- | :--- | :--- | :--- |
| **1** | 云端收藏夹服务端排序 (`/x/v3/fav/resource/list`) & 订阅夹类型核验 | 实测 `media_id=4078704583&order={mtime\|view\|pubtime}`；核查 `bilibili.rs:3936, 4114` | • `order=mtime` 按收藏时间返回；`order=view` 严格按播放量倒序（`34.68M → 17.34M → 12.39M → 10.67M`）；`order=pubtime` 严格按投稿时间倒序（`1795570604 → 1794105165 → 1792907539 → 1790938404`），且与 `keyword` 服务端原生叠加。<br>• 核实 `bilibili.rs:3936` 对 `collected` 已严格过滤 `raw.folder_type == 11`（仅保留真实收藏夹，不含 UGC 合集 `type == 21`），故自建夹与订阅夹统一走 `/x/v3/fav/resource/list`，**100% 均支持服务端 `order`！**（仅在空夹且无搜索词时隐藏排序控件减少视觉噪音）。 | `cloud_favorite_resources_with_order` 白名单归一化 `order ∈ {"mtime", "view", "pubtime"}`（非法回落 `"mtime"`）；旧 `cloud_favorite_resources` 委托 `None` 保持 100% 兼容。 |
| **2** | 搜索发布时间服务端筛选 (`pubtime_begin_s` / `pubtime_end_s`) | 实测 WBI `/x/web-interface/wbi/search/type` & 降级 `/x/web-interface/search/type`（`tids=36`, `all`/`day`/`week`） | **重大风控回退发现**：<br>• `week` 下 WBI 与降级接口均返回 `n=20` 且全部严格 `<= 168h`（7 天内）；<br>• **`day`（一天内）在游客态下 WBI 返回 `code=0, n=0`（匿名 `v_voucher`），而降级 `/x/web-interface/search/type` 返回 `n=20` 全部严格 `< 24h`（`age_h = 4.5h`）！** | ① Host/Rust 统一按白名单 `pubtimeRange ∈ {"all", "1d", "7d", "180d"}` 基于服务器当前 Unix 秒计算 `[now - span, now]`（防客户端时钟偏差与非法注入），`all` 严格**不传**这两个参数；<br>② **WBI 签名与非 WBI `v_voucher` 降级路径均透传 `pubtime_begin_s` & `pubtime_end_s`**！ |
| **3** | 动态 `portal` `data.live_users` 零新增请求 & 直播间切房生命周期 | 核查 `bilibili.rs:5001, 9613`、`host.rs:2432`、`useLiveRoomPage.ts:299-316, 547-597`、`room.vue` | • `following_portal` 已调用 `/x/polymer/web-dynamic/v1/portal`，直接扩展 `DynamicPortalData` 解析 `live_users.items` 即可实现 **0 新增上游 HTTP 请求**！<br>• 审计 `useLiveRoomPage.ts:549`：`watch(numericRoomId)` 触发 `loadRoom()` 时**已先调用 `cleanup()`**（销毁 `LiveStreamPlayer` 含 10s 看门狗定时器、断开 `LiveDanmakuClient` WS、释放 `live.releasePlay` 全部 `<= 6` 代理句柄、清空 `messages`/`latestOverlayItem`），无双音轨泄漏！<br>• **必改项**：切房时需同步关闭「在播关注」抽屉、若点中当前房间仅关抽屉不重载、且切房使用 **`router.replace('/live/' + id)`** 防止连续换台污染浏览器返回栈！ | ① `following.portal` 响应向后兼容追加 `liveUsers: FollowingLiveUserDto[]`（头像走 `normalize_image_url` + `proxy_image`；若 `room_id == 0` 自动从 `jump_url` 提取 `live.bilibili.com/(\d+)`）；<br>② `LiveRoomPage` 切房走 `router.replace`，抽屉严守未登录 `0 DOM` & 点击才懒加载 `services.live.followed(1)`。 |
| **4** | 空间「最近投币 / 最近点赞」双形态 & 真实隐私码 | 实测 8 个真实 UP 主（`946974`/`12515683`/`2`/`208259`/`546195`/`777536`/`282994`/`434334701`）普通 GET `/x/space/coin/video` & `/x/space/like/video` | **双 JSON 形态与真实隐私码 100% 实锤（无需 WBI 签名！）**：<br>• `coin/video`（`mid=208259`）：`code=0`，**`data` 为顶层 JSON 数组 `Vec<RawSpaceVideoItem>`**（2 条，含 `bvid`, `aid`, `title`, `pic: "http://..."`, `duration` 秒, `pubdate`, `owner.{mid,name,face}`, `stat.{view,danmaku}`, `coins`）；<br>• `like/video`（`mid=208259` / `434334701`）：`code=0`，**`data` 为 JSON 对象 `{"list": [...]}`**（20 / 18 条，同构视频条目）；<br>• 6 个隐私关闭账号（`946974` 等）两接口均实测返回 **`code: 53013, message: "用户隐私设置未公开", data: null`**！ | ① 两接口均以 `serde_json::Value` 统一兼容顶层 `Array` 与 `{ "list": [...] }` 双形态；<br>② 隐私码 `53013 \| 53014 \| 53015 \| 53001 \| 53002` **结构化返回 `Ok(SpaceVideoCollectionPage { items: vec![], privacy_hidden: true })`**（绝不抛成红错弹窗！）；`-101` 返回 `NotAuthenticated`；<br>③ 封面 `http://` 全经 `normalize_image_url` + `proxy_image`。 |
| **5** | `SourceAdapter` trait 零波及扩展 | `native/host/src/source.rs` | 仓库已有 19 个历史 `sprint*_rpc.rs` 手写 `impl SourceAdapter`。 | 全部 Sprint 24 新增/扩展方法在 `SourceAdapter` 提供默认实现（`following_portal_full` 默认委托 `following_portal`），**0 改动历史 19 个测试文件**。 |

---

## 1. Pillar 1：云端收藏夹服务端排序 + 搜索发布时间服务端筛选

### 1.1 Rust 后端与 Contracts（Wave 1）

1. **云端收藏夹排序（`bilibili.rs:4114`, `source.rs`, `host.rs`）**：
   - 新增 `cloud_favorite_resources_with_order(&self, folder_id: u64, page: u32, page_size: u32, keyword: Option<&str>, order: Option<&str>) -> Result<CloudFavoriteResourcesPage, BilibiliError>`：
     - 严格白名单归一化：`let normalized_order = match order.map(str::trim) { Some("view") => "view", Some("pubtime") => "pubtime", _ => "mtime" };`
     - 将 `("order", normalized_order.to_owned())` 传入 `/x/v3/fav/resource/list`，与 `keyword` 原生叠加；
     - 保留原 `cloud_favorite_resources(...)` 委托 `order = None`。
   - Host RPC `"fav.cloud.resources"`：接受可选 `order?: 'mtime' | 'view' | 'pubtime'`（默认 `'mtime'`）。

2. **搜索页发布时间筛选（`bilibili.rs:593`, `source.rs`, `host.rs`）**：
   - 定义白名单转换函数（Rust/Host 统一按服务器当前 Unix 秒计算，避免客户端时钟偏差）：
     ```rust
     pub fn resolve_pubtime_bounds(range: Option<&str>, now_sec: u64) -> Option<(u64, u64)> {
         let span = match range.map(str::trim) {
             Some("1d") => 86_400,
             Some("7d") => 7 * 86_400,
             Some("180d") => 180 * 86_400,
             _ => return None, // "all" 或未知值严格不传
         };
         Some((now_sec.saturating_sub(span), now_sec))
     }
     ```
   - 新增 `search_videos_with_filters(&self, keyword: &str, page: u32, order: Option<&str>, duration: Option<u8>, tid: Option<u32>, pubtime_range: Option<&str>, signer: &WbiSigner) -> Result<SearchPage, BilibiliError>`：
     - 若 `resolve_pubtime_bounds(pubtime_range, timestamp)` 为 `Some((begin_s, end_s))`，将 `("pubtime_begin_s", &begin_str)` 与 `("pubtime_end_s", &end_str)` 同时写入 **WBI 签名参数** 及 **匿名 `v_voucher` 非 WBI 降级请求**；为 `None`（`all`）时严格省略这两个参数；
     - 保留原 `search_videos_with_tid(...)` 委托 `pubtime_range = None`。
   - Host RPC `"search.videos"`：接受可选 `pubtimeRange?: 'all' | '1d' | '7d' | '180d'`（缺省 `'all'`）。

### 1.2 前端实现（Wave 2 — Web-1：`stores/{cloudFavorites,catalog}.ts`, `pages/favorites/**`, `pages/search/**`）

1. **云端收藏夹服务端排序**：
   - `apps/web/src/types/cloudFavorites.ts`（Wave 1）：新增 `CloudFavoriteSortOrder = 'mtime' | 'view' | 'pubtime'`；
   - `stores/cloudFavorites.ts` & `useCloudFavoritesPage.ts`：按 `selectedFolderId` 维护 `sortOrder`（切收藏夹复位 `'mtime'`）；切换排序时自增请求版本号丢弃旧响应、重置分页至第 1 页并保留当前 `searchQuery` 叠加请求 `services.cloudFavorites.resources({ folderId, page: 1, keyword, order })`；
   - `CloudFavoritesView.vue`：在搜索框同排（或移动端紧凑次行，`320px` 零溢流、触控高度 `>= 44px`）渲染 3 态极简分段胶囊 `最近收藏 (mtime)` | `最多播放 (view)` | `最新投稿 (pubtime)`（空夹且无搜索词时隐藏 `0 DOM`；零 `:global(:root)`、零 `backdrop-filter`）。
2. **搜索页发布时间服务端筛选**：
   - `apps/web/src/types/app.ts`（Wave 1）：新增 `SearchPubtimeRange = 'all' | '1d' | '7d' | '180d'`；
   - `stores/catalog.ts`：新增 `pubtimeRange: SearchPubtimeRange`（默认 `'all'`）、`setPubtimeRange`，纳入 `videoSignature` 与 `resetFilters()`；
   - `useSearchPage.ts` & `pages/search/index.vue`：同步 URL query `?pubtime=1d|7d|180d`（`'all'` 时省略），纳入 `requestKey` 与 `hasActiveFilters`（`order !== 'totalrank' || duration !== 0 || tid !== 0 || pubtimeRange !== 'all'`）；
   - `SearchPageView.vue`：仅当 `activeTab === 'video'` 时在 `.filter-panel` 增加紧凑单行横向可滚 `时间` 胶囊行：`全部` | `一天内` | `一周内` | `半年内`（`data-no-pull-refresh`，切非视频 Tab 严格 `0 DOM`）。

---

## 2. Pillar 2：关注动态「正在直播」零额外请求发现 + 直播间「在播关注」快捷切房

### 2.1 Rust 后端与 Contracts（Wave 1）

1. **领域模型（`native/core/src/domain/catalog.rs`）**：
   ```rust
   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct FollowingLiveUser {
       pub mid: String,
       pub name: String,
       pub avatar_url: String,
       pub room_id: u64,
       pub title: String,
   }

   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct FollowingPortalResult {
       pub ups: Vec<FollowingUp>,
       pub live_users: Vec<FollowingLiveUser>,
   }
   ```
2. **扩展 `DynamicPortalData` & `following_portal_full`（`bilibili.rs:5001, 9613`）**：
   - `DynamicPortalData` 新增 `#[serde(default)] live_users: Option<RawPortalLiveUsers>`，解析 `items: Vec<RawPortalLiveUser>`（全宽松反序列化：`mid`, `uname`, `face`, `room_id`, `title`, `jump_url`）；
   - 若 `raw.room_id == 0`，从 `raw.jump_url` 正则/字符串提取 `live.bilibili.com/(\d+)` 回退；仍无有效 `room_id > 0` 或 `mid` 为空则安全跳过；
   - **0 新增上游 HTTP 请求**！`host.rs` `following_portal` 对每个 `live_user.avatar_url` 执行 `proxy_image` 后随原响应返回 `{ "items": [...], "liveUsers": [...] }`（100% 向后兼容旧字段 `items`）。

### 2.2 前端实现（Wave 2 — Web-2：`stores/following.ts`, `pages/following/**`, `pages/live/**`）

1. **关注动态页 `/following` 零请求直播发现（`stores/following.ts`, `useFollowingPage.ts`, `FollowingPageView.vue`）**：
   - `stores/following.ts` 新增 `liveUsers: FollowingLiveUser[]` 与 `setLiveUsers`（退出/清态一并清空）；
   - `useFollowingPage.ts` 调用 `services.following.portalWithLive()` 同步写入 `ups` 与 `liveUsers`（`blocklist.isUpBlocked(u.mid)` 自动过滤屏蔽 UP）；
   - `FollowingPageView.vue` 在既有横向 `up-strip` 中：当 `liveUsers.length > 0` 时，于「全部」后呈现正在直播 UP（克制微红描边环 + 极细静态 `--live` 圆点 + 底部副文案 `直播中`，`aria-label="进入 {name} 的直播间"`），并以 `1px` 极细竖线与普通「常看动态 UP」清晰区隔；点击直达 `/live/${u.roomId}`；无人开播或未登录严格 **`0 DOM`**！
2. **直播间「在播关注」快捷切房抽屉（`useLiveRoomPage.ts`, `LiveRoomView.vue`, `LiveFollowedDrawer.vue` NEW, `room.vue`）**：
   - **严格渲染与懒加载门控**：仅 `authStore.status === 'authenticated'` 时在 `LiveRoomView` 顶栏右侧呈现轻质「在播关注」按钮（`aria-label="查看正在直播的关注主播"`，触控区 `>= 44px`）；游客严格 **`0 DOM` & `0` 请求**；
   - 仅当用户点击打开 `LiveFollowedDrawer` 时懒加载 `services.live.followed(1)`（复用 `UiDrawer`，标题唯一由 `:title="在播关注"` 提供，零重复标题，支持分页加载更多与刷新，当前正在观看的房间标注轻质「当前观看」）；
   - **安全切房生命周期**：
     - 点击当前正在观看的房间 → 仅关闭抽屉，不重载流；
     - 点击其他房间 → 同步关闭抽屉并触发 `router.replace('/live/' + targetRoomId)`（防止连续换台把历史返回栈堆满），`watch(numericRoomId)` 触发 `loadRoom()` 首行执行完整 `cleanup()`（100% 释放旧 `LiveStreamPlayer` + 10s 定时器 + 弹幕 WS + 全部 `<= 6` 代理句柄，零双音泄漏！）。

---

## 3. Pillar 3：个人与 UP 主空间「最近投币 / 最近点赞」官方资产闭环

### 3.1 Rust 领域模型、客户端与隐私隔离（Wave 1）

1. **领域模型（`native/core/src/domain/catalog.rs`）**：
   ```rust
   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct SpaceVideoCollectionPage {
       pub mid: String,
       pub items: Vec<VideoSummary>,
       pub privacy_hidden: bool,
   }
   ```
2. **`BilibiliClient::space_coined_videos` & `space_liked_videos`（`bilibili.rs`）**：
   - 校验 `mid` 为非空纯数字；普通 GET 请求（实测无需 WBI）：
     - `space_coined_videos`: `GET /x/space/coin/video?vmid={mid}`（`Referer: https://space.bilibili.com/{mid}/`）
     - `space_liked_videos`: `GET /x/space/like/video?vmid={mid}`（`Referer: https://space.bilibili.com/{mid}/`）
   - **精准隐私与鉴权分流**：
     - `code == 53013 | 53014 | 53015 | 53001 | 53002` → 返回 **`Ok(SpaceVideoCollectionPage { mid, items: vec![], privacy_hidden: true })`**（绝不抛成错误弹窗！）；
     - `code == -101` → 返回 `Err(BilibiliError::NotAuthenticated)`；
     - `code == 0` → 以 `serde_json::Value` 统一兼容顶层 `Array`（`coin/video` 实测形态）与 `{ "list": [...] }`（`like/video` 实测形态），宽松映射每条为通用 `VideoSummary`（含 `bvid`, `aid`, `title`, `creator`, `author_id`, `cover_url` 经 `normalize_image_url`, `duration_ms = duration * 1000`, `plays`, `danmaku_count`, `pubdate`）。
3. **Host RPC、`proxy_image` & `errorMessage.ts`**：
   - 注册 `"space.coinedVideos"` 与 `"space.likedVideos"`（入参 `{ mid: string }`），对每条 `cover_url` 经 `proxy_image` 代理后返回 `SpaceVideoCollectionPageDto`；
   - `host.rs` `error_dto` 增补 `53013 | 53014 | 53015 | 53001 | 53002 -> ("SPACE_PRIVACY_RESTRICTED", "permission", false, None)` 兜底；`apps/web/src/utils/errorMessage.ts` 同步映射为「该用户已隐藏此内容」。

### 3.2 前端空间页懒加载双 Tab（Wave 2 — Web-3：`pages/space/**`）

- `SpaceTab` 扩展为 `'videos' | 'collections' | 'favorites' | 'dynamics' | 'coins' | 'likes'`，顶部分段为 `投稿 | 合集 | 收藏 | 动态 | 投币 | 点赞`（桌面/平板舒展，手机 `320px` 横向顺滑滚动零溢流）；
- `useSpacePage.ts` 新增独立懒加载桶 `coinsBucket` 与 `likesBucket`（`status: 'idle' | 'loading' | 'ready' | 'empty' | 'privacy' | 'error'`），**进空间默认 0 请求**，仅首次切换到对应 Tab 时触发单次请求；切换 `mid` 时全部清空复位防跨 UP 串台；
- `SpacePageView.vue`：复用 `<VideoTile>` 网格（100% 纯摄影封面、支持黑名单过滤与点击播放）+ 下拉刷新/重试；
  - `status === 'privacy'`：安静空态「该用户已隐藏最近投币视频」/「该用户已隐藏最近点赞视频」（绝无红错框与无效重试键！）；
  - `status === 'empty'`：「暂无公开的最近投币视频」/「暂无公开的最近点赞视频」；
  - `requiresLogin === true`：轻质「去登录」引导。

---

## 4. 100% 互斥并行文件所有权矩阵（Zero-Collision Ownership Plan）

### Wave 1：Rust Core + Host + Contracts + Types + `errorMessage.ts` + Services + Mock（串行前置，1 名 `kubuntu-rust-engineer`）

| 所有权文件 | 变更摘要 |
| :--- | :--- |
| `native/core/src/domain/catalog.rs` | 新增 `FollowingLiveUser`、`FollowingPortalResult`、`SpaceVideoCollectionPage` |
| `native/core/src/infrastructure/bilibili.rs` | `cloud_favorite_resources_with_order`、`search_videos_with_filters`（`pubtime_begin_s`/`pubtime_end_s` 覆盖 WBI + 降级）、`following_portal_full`（解析 `live_users`）、`space_coined_videos` & `space_liked_videos`（双形态 + 隐私码） |
| `native/core/tests/bilibili_adapter.rs` | 覆盖全部 3 支柱 Rust 单元测试 |
| `native/host/src/source.rs` | `SourceAdapter` 新增默认实现方法并在 `BilibiliSource` 覆写（0 改动历史 19 个测试） |
| `native/host/src/fixture.rs` | 补齐 `test-fixtures`（排序收藏夹、时间范围搜索、`live_users`、空间投币/点赞与隐私态） |
| `native/host/src/host.rs` | 扩展 `fav.cloud.resources`、`search.videos`、`following.portal`；注册 `space.coinedVideos` & `space.likedVideos`；`error_dto` 增补 `53013..=53015` 映射 |
| `native/host/tests/sprint24_rpc.rs` *(NEW)* | 端到端 Host RPC 集成测试 |
| `packages/contracts/src/app-methods.ts` | 冻结全部 Sprint 24 DTO 与 RPC 签名 |
| `apps/web/src/types/{app,cloudFavorites,following,space}.ts` | `SearchPubtimeRange`、`CloudFavoriteSortOrder`、`FollowingLiveUser`、`FollowingPortalModel`、`SpaceVideoCollectionPage` |
| `apps/web/src/utils/errorMessage.ts` & `__tests__/errorMessage.spec.ts` | 新增 `SPACE_PRIVACY_RESTRICTED` / `53013-53015` 映射与单测 |
| `apps/web/src/services/NativeServices.ts` | 扩展 `cloudFavorites.resources({ order })`、`search.videos({ pubtimeRange })`；新增 `following.portalWithLive()`、`space.coinedVideos()`、`space.likedVideos()` |
| `apps/web/test-support/MockNativeTransport.ts` | 全量 Sprint 24 前端可交互 Mock |

> **Wave 1 退出门禁**：`cargo test --workspace` + `cargo test -p miao-native-host --features test-fixtures` + `npm --prefix apps/web run typecheck` + `npm --prefix apps/web run test` 全部 **100% PASS** 后解锁 Wave 2。

---

### Wave 2：3 名并行 `kubuntu-web-engineer`（严格满足 `Web-1 ∩ Web-2 ∩ Web-3 = ∅`）

| 工程师 | 负责 Pillar | 独占文件列表（禁止越界修改任何其他文件） |
| :--- | :--- | :--- |
| **Web-1** | **Pillar 1**：云端收藏夹服务端排序 + 搜索页发布时间服务端筛选 | `apps/web/src/stores/cloudFavorites.ts`<br>`apps/web/src/pages/favorites/hooks/useCloudFavoritesPage.ts`<br>`apps/web/src/pages/favorites/components/CloudFavoritesView.vue`<br>`apps/web/src/pages/favorites/index.vue`<br>`apps/web/src/pages/favorites/__tests__/cloudFavoritesSort.spec.ts` *(NEW，及同步旧收藏测试)*<br>`apps/web/src/stores/catalog.ts`<br>`apps/web/src/pages/search/types.ts`<br>`apps/web/src/pages/search/hooks/useSearchPage.ts`<br>`apps/web/src/pages/search/components/SearchPageView.vue`<br>`apps/web/src/pages/search/index.vue`<br>`apps/web/src/pages/search/__tests__/searchPubtimeRange.spec.ts` *(NEW)* |
| **Web-2** | **Pillar 2**：关注动态「正在直播」零请求发现 + 直播间「在播关注」快捷切房抽屉 | `apps/web/src/stores/following.ts`<br>`apps/web/src/pages/following/types.ts`<br>`apps/web/src/pages/following/hooks/useFollowingPage.ts`<br>`apps/web/src/pages/following/components/FollowingPageView.vue`<br>`apps/web/src/pages/following/index.vue`<br>`apps/web/src/pages/following/__tests__/followingLiveUsers.spec.ts` *(NEW)*<br>`apps/web/src/pages/live/hooks/useLiveRoomPage.ts`<br>`apps/web/src/pages/live/components/LiveRoomView.vue`<br>`apps/web/src/pages/live/components/LiveFollowedDrawer.vue` *(NEW)*<br>`apps/web/src/pages/live/room.vue`<br>`apps/web/src/pages/live/__tests__/liveFollowedSwitcher.spec.ts` *(NEW)* |
| **Web-3** | **Pillar 3**：空间页「最近投币 / 最近点赞」双懒加载 Tab | `apps/web/src/pages/space/types.ts`<br>`apps/web/src/pages/space/hooks/useSpacePage.ts`<br>`apps/web/src/pages/space/components/SpacePageView.vue`<br>`apps/web/src/pages/space/index.vue`<br>`apps/web/src/pages/space/__tests__/spaceCoinsAndLikes.spec.ts` *(NEW，及同步 `spacePage.spec.ts`)* |

**互斥性数学校验**：
- `Web-1 ∩ Web-2 = ∅`
- `Web-1 ∩ Web-3 = ∅`
- `Web-2 ∩ Web-3 = ∅`
- Wave 1 冻结全部共享契约与类型，Wave 2 三路开发零合并冲突。

---

## 5. 架构合规与合入检查清单（Merge Gate）

1. **Rust 安全与测试**：
   - `native/core` 严格保持 `#![forbid(unsafe_code)]`，所有新增 Raw Struct 全宽松反序列化；
   - 搜索 `all` 不传 `pubtime_begin_s/end_s`，非 `all` 在 WBI 与降级路径均透传；`space/coin` 与 `space/like` 隐私码不抛报错而返回 `privacyHidden: true`；
   - `cargo test --workspace` 与 `cargo test -p miao-native-host --features test-fixtures` 全绿、0 警告。
2. **静态架构与 UI 规则门禁**：
   - `npm --prefix apps/web run check:architecture` + `check:ui-rules`（0 `:global(:root`、0 `box-sizing`、0 `v-html`、0 滚动 `backdrop-filter`）+ `typecheck` + `test` + `build` 全绿。
3. **生命周期与性能红线**：
   - `/live/111 -> /live/222` 切房走 `router.replace`、先关抽屉再触发 `cleanup()`，确保旧 MSE/HLS、10s 看门狗、弹幕 WS、代理句柄 100% 销毁无双音泄漏；
   - 直播间「在播关注」点击才懒加载，游客严格 `0 DOM`；空间 `投币`/`点赞` 切换 Tab 才懒加载，切 `mid` 清空防串台；
   - `tool/perf-audit.mjs` 全 12 组合 `EXIT_CODE: 0`（`rAF p99 <= 20ms`，`0` LongTasks `> 50ms`，50 次路由切换堆增长 `<= 15%`）。
4. **真机全链路（100% 只读零账号数据污染）**：
   - 小米平板 5 Pro 真机实测 509 条收藏夹 3 态排序、热点搜索时间筛选、`/following` 正在直播发现与直播间快捷切房、本人空间 `投币`/`点赞` 与隐私他人空间。
