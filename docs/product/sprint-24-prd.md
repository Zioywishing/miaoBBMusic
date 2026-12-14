# MiaoBili Sprint 24 产品需求文档（PRD）

- **分支**：`sprint/24-bili-craft`（基于 `main` `f9e2f08`）
- **版本定位**：云端收藏夹服务端排序 + 搜索发布时间服务端筛选 · 关注动态直播发现 + 直播间在播关注快捷切房 · 空间「最近投币 / 最近点赞」官方资产闭环
- **遵循宪章**：《MiaoBili 产品宪法 v2.1（Law 1–6）》《四问产品准入铁律》（`docs/product/feature-rigor-audit.md` 第 4 章）《Design System v3.0 视觉工艺规范》（`docs/design/ui-craft-skill.md`）
- **覆盖平台**：Desktop（`1440×900` AppImage / Electron）· Tablet（小米平板 5 Pro `1138×710` / `768×1024` ARM64 APK）· Phone（`390×844` / `320×640`）× 浅色 / 深色双主题

---

## 0. 最新 `main`（`f9e2f08`）实地源码盘点与候选淘汰记录

立项前已对 `kubuntu` 最新 `main`（`f9e2f08`）全仓源码完成只读实查，彻底剔除所有已上线能力与弱需求，确保 0 重复造轮子：

| 候选方向 | 实地核验事实（`f9e2f08` 精确源码定位） | 结论 |
| :--- | :--- | :--- |
| **播放器 `videoshot` 帧预览雪碧图 + `view_points` 分段章节** | `bilibili.rs` 已实现 `/x/player/videoshot` 与 `/x/player/wbi/v2` `view_points`，`PlayerView.vue:2211` 拖拽预览雪碧图与章节刻度均已上线 | **淘汰（已建成）** |
| **UP 主空间 `seasons_series_list` 合集 + 投稿排序 (`pubdate/click/stow`)** | `bilibili.rs` 已实现 `/x/polymer/web-space/seasons_series_list` 与 `/x/space/wbi/arc/search`，`SpacePageView.vue:17-28` 已上线 | **淘汰（已建成）** |
| **动态流真实点赞 (`/x/dynamic/feed/operate/like`)** | `bilibili.rs` 与 `DynamicFeedCard.vue:681` 已完整上线动态点赞与取消赞 | **淘汰（已建成）** |
| **收藏夹订阅合集 (`/x/v3/fav/folder/collected/list`) + 关键词搜索 (`keyword`)** | `bilibili.rs:4131` 与 `CloudFavoritesView.vue` 已上线；**但实查 `bilibili.rs:4127` 发现 `order` 被硬编码为 `"mtime"`，缺失服务端排序！** | **精确界定缺口并纳入 Pillar 1** |
| **视频当前在看人数 (`/x/player/online/total`)** | 属装饰性实时计数，对观看与找片核心任务非不可替代且会增加轮询 | **淘汰（优先级低于高频检索/切房/个人资产闭环）** |
| **云端收藏夹真实服务端排序 (`mtime\|view\|pubtime`) + 搜索页发布时间服务端筛选 (`pubtime_begin_s`/`pubtime_end_s`)** | 实查 `bilibili.rs:4127` `cloud_favorite_resources` 硬编码 `("order", "mtime")`；`bilibili.rs:593-625` `search_videos_with_tid` 缺少 B 站搜索官方时间范围参数 `pubtime_begin_s` / `pubtime_end_s` | **✅ 立项 Pillar 1（P0）** |
| **关注动态「正在直播」零额外请求聚合发现 + 直播间「在播关注」快捷切房闭环** | 实查 `bilibili.rs:5001-5019 & L9613-9616`：`following_portal` 已调用 `/x/polymer/web-dynamic/v1/portal` 却将响应里现成的 `data.live_users` 直接丢弃；`LiveRoomView.vue:469-474` 直播间内无法切换其他已关注开播主播 | **✅ 立项 Pillar 2（P0）** |
| **个人与 UP 主空间「最近投币 / 最近点赞」官方资产闭环 (`/x/space/coin/video` & `/x/space/like/video`)** | 实查 `bilibili.rs` 0 个 `coin/video` 与 `like/video` 接口；`SpacePageView.vue:17-22` 仅含 `投稿\|合集\|收藏\|动态`，用户无法找回最近赞过/投币但未收藏的视频，也无法看公开 UP 主的最近推荐 | **✅ 立项 Pillar 3（P0）** |

---

## 一、Pillar 1：云端收藏夹服务端排序（`mtime|view|pubtime`）+ 搜索页发布时间服务端筛选（P0）

### 1.1 四问产品准入论证（Mandatory 4-Question Gate）

1. **真实 B 站高频痛点（无重叠）**：
   - **收藏夹排序痛点**：真实活跃账号单个收藏夹动辄数百条视频（如实测账号 `今春杪` 默认收藏夹有 **509 条**）。目前 `bilibili.rs:4127` 将排序写死为 `mtime`（最近收藏），用户想在几百条收藏里快速翻出 **「最多播放」的经典高分片** 或 **「最新投稿」的新片**，完全做不到（一周高频使用数次）。
   - **搜索发布时间痛点**：搜索科技新品评测、游戏新版本攻略、热点赛事与时事评论时，老视频往往凭历史播放量霸榜；当前搜索页已有排序/时长/分区，独缺 B 站官方最常用的 **「一天内 / 一周内 / 半年内」** 时间过滤，用户被迫在几年前的过期结果里翻找（每天搜时效内容必用）。
2. **真 B 站官方服务端 API 闭环与边界**：
   - 收藏夹排序：`GET /x/v3/fav/resource/list` 官方参数 `order`（白名单 `mtime` 最近收藏 / `view` 最多播放 / `pubtime` 最新投稿），与 `keyword` 服务端搜索和 `pn`/`ps` 分页完全服务端原生联动，**0 本地假排序**；未登录或无选中收藏夹时严格 `0 DOM` & `0` 请求。
   - 搜索发布时间：`GET /x/web-interface/wbi/search/type`（`search_type=video`，WBI 签名）官方参数 `pubtime_begin_s` & `pubtime_end_s`（10 位 Unix 秒时间戳；选择 `all` 时传 `0` 或省略），**仅在视频 Tab 生效**，切至 UP 主 / 番剧 / 影视 / 直播 Tab 时严格 **`0 DOM` & 不传该参数**；游客态与登录态均 100% 真实可用！
3. **极简克制与 Design System v3.0（三端明细）**：
   - **0 新增常驻主导航、0 卡片贴纸、0 复古按钮、0 `backdrop-filter` / `contain: layout` / `:global(:root)`**；
   - **云端收藏夹排序**：紧贴现有收藏夹搜索框上方/侧边采用与 `SpacePageView` 同源的极简无边框文字排序切换（`最近收藏` · `最多播放` · `最新投稿`，默认 `最近收藏`）；
     - 桌面端（`1440×900`）& 平板端（`1138×710` / `768×1024`）：与搜索框同行或紧邻单行舒展排布；
     - 手机端（`390×844` / `320×640`）：单行自适应横向滑动无折行挤压，每项触控高度 `>= 44px`；
   - **搜索发布时间筛选**：收纳在 `SearchPageView.vue:345-384` 既有筛选区新增一行 `.filter-row`（标签 `时间`，选项 `全部 / 一天内 / 一周内 / 半年内`），未选中非「全部」时折叠/收起态 0 视觉负担；选中后同步计入 `hasActiveFilters` 并在「重置筛选」一键复位；三端沿用既有 `.filter-pill` 自适应流式排布，深色态严守 `:root[data-appearance="dark"] .xxx`（绝不使用 `:global(:root)`）。
4. **真机账号安全可验性（`今春杪` uid `40870994`）**：
   - **100% 纯只读 GET 查询，零数据写入、零账号污染风险**！真机可在 `今春杪` 509 条默认收藏夹切换 `最近收藏 / 最多播放 / 最新投稿` 即时验证真实服务端结果重排，在搜索页搜索任意热点词叠加 `一周内 / 一天内` 验证时间范围真实收敛。

### 1.2 功能与接口规格

1. **云端收藏夹服务端排序（Rust + Host + Web）**：
   - `bilibili.rs:4114` `cloud_favorite_resources` 新增参数 `order: Option<&str>`，白名单归一化：`match order.unwrap_or("mtime") { "view" => "view", "pubtime" => "pubtime", _ => "mtime" }`；
   - Host RPC `fav.cloud.resources` 透传可选 `order?: mtime | view | pubtime`；
   - `useCloudFavoritesPage.ts` / `stores/cloudFavorites.ts`：维护每个收藏夹的 `order` 状态（切收藏夹默认复位为 `mtime`），变更排序时立即取消旧请求令牌并重新拉取第 1 页（保留当前 `keyword` 实现排序+搜索服务端叠加），加载失败经 `humanizeAppError` 提示且支持重试。
2. **搜索页发布时间服务端筛选（Rust + Host + Web）**：
   - `bilibili.rs:593` `search_videos_with_tid` 扩展支持 `pubtime_begin_s: Option<u64>` 与 `pubtime_end_s: Option<u64>`（当均 `> 0` 且 `begin <= end` 时同时写入 WBI 签名参数 `pubtime_begin_s` 与 `pubtime_end_s`）；
   - Host RPC `search.videos` 透传可选 `pubtimeRange?: all | 1d | 7d | 180d`（或由前端/Host 按当前 Unix 秒计算闭区间 `[now - span, now]`，建议 Host/Rust 统一按白名单 `all | 1d | 7d | 180d` 计算 `now - days*86400 ..= now` 以防客户端时钟偏差与非法注入！）；
   - `useSearchPage.ts` / `stores/search.ts`：`requestKey` 纳入 `pubtimeRange`，`hasActiveFilters` 纳入 `pubtimeRange !== all`，`resetFilters()` 一键复位全部 4 维筛选（排序/时长/时间/分区）。

### 1.3 验收标准
- [ ] **Rust 单元测试**：覆盖 `cloud_favorite_resources` `order` 白名单映射与非法值兜底 `"mtime"`；覆盖 `search_videos` `pubtimeRange`（`all` 省略参数、`1d`/`7d`/`180d` 正确写入 WBI 签名 `pubtime_begin_s`/`pubtime_end_s`）。
- [ ] **Web 单元测试**：覆盖收藏夹切换排序触发服务端重载、与 `keyword` 叠加、切夹重置排序；覆盖搜索页 `pubtimeRange` 仅在视频 Tab 显示、`hasActiveFilters` 与 `resetFilters` 联动、切非视频 Tab 严格 `0 DOM`。
- [ ] **3 端视觉与真机验收**：`1440×900` / `1138×710` / `320×640` 浅+深双主题零横向溢出、触控高度 `>= 44px`、真机 509 条收藏夹与热点搜索验证真实生效。

---

## 二、Pillar 2：关注动态「正在直播」零额外请求聚合发现 + 直播间「在播关注」快捷切房闭环（P0）

### 2.1 四问产品准入论证（Mandatory 4-Question Gate）

1. **真实 B 站高频痛点（无重叠）**：
   - **刷动态错过关注主播开播**：用户每天高频刷 `/following`（关注动态），B 站官方动态页最顶部会第一时间显示「谁正在直播」；当前 `bilibili.rs:5001` 明明已经拉回了 `/x/polymer/web-dynamic/v1/portal` 的完整 JSON，却把其中的 `data.live_users` 丢弃未解析，用户完全不知道自己关注的 UP 正在开播。
   - **直播间换台链路冗长**：在 `/live/:roomId` 看直播时，想看看还有哪位关注主播正在开播或切到另一间直播间（晚间逛直播间高频操作），目前 `LiveRoomView.vue:469` 顶栏只有返回键和标题，用户被迫退回广场、中断当前流再重新寻找。
2. **真 B 站官方服务端 API 闭环与边界**：
   - 动态页直播发现：**0 新增上游 HTTP 请求！** 复用已有 `GET /x/polymer/web-dynamic/v1/portal` 返回的真实 `data.live_users.items`（`mid`、`uname`、`face`、`room_id`、`title`、`jump_url`）；当无人开播或未登录时严格 **`0 DOM`**。
   - 直播间快捷切房：复用已有真实服务端接口 `services.live.followed(1)`（`GET /xlive/web-ucenter/v1/xfetter/GetWebList`），**严格点击「在播关注」按钮时才懒加载**（正常进入直播间 0 额外请求！）；未登录游客在直播间顶栏严格 **`0 DOM` & `0` 请求**。
3. **极简克制与 Design System v3.0（三端明细）**：
   - **0 新增常驻主导航、0 卡片贴纸、0 `backdrop-filter` / `contain: layout` / `:global(:root)`**；
   - **关注动态页 `/following`**：复用现有横向可滚 `up-strip`（`FollowingPageView.vue:153`），仅当 `liveUsers.length > 0` 时，在「全部」之后以克制的微红描边环 + 极细静态「直播中」圆点语义展示正在直播的关注 UP（不叠大块花哨角标），点击直接进入 `/live/{roomId}`；若某 UP 同时在 `up_list` 中出现，按需求保留其动态筛选能力或清晰分区（推荐在 `up-strip` 前段与普通 UP 间以 `1px` 极细竖线分隔：`[全部] [正在直播的关注 UP…] | [常看动态 UP…]`，避免用户分不清“点头像进直播间”还是“点头像筛动态”！并在 `aria-label` 与底部副文案标明 `直播中`）；
   - **直播间 `/live/:roomId`**：非全屏顶栏（`.room-topbar`）右侧放置 1 枚克制的无边框按钮 `在播关注`（`data-testid="live-followed-switcher"`，仅登录态渲染）；
     - 桌面端（`1440×900`）& 平板横屏（`1138×710`）：点击拉出右侧 `UiDrawer`（宽 `360px`）；
     - 平板竖屏（`768×1024`）& 手机端（`390×844` / `320×640`）：`UiDrawer` 自适应底部/全宽抽屉，列表每行触控高度 `>= 56px`，零横向溢出；
     - 抽屉内标注当前所在房间（「当前播放」并禁用重复点击），点击其他主播关闭抽屉并平滑导航 `/live/{targetRoomId}`（自动销毁旧播放器、释放旧 `sourceIds`、切房重连弹幕），顶部附 1 枚克制刷新图标更新最新开播列表。
4. **真机账号安全可验性（`今春杪` uid `40870994`）**：
   - **100% 纯只读 GET 查询，零写入、零账号污染风险**！真机打开 `/following` 与任意实时在播直播间（如电竞赛房或关注主播房）点开「在播关注」抽屉并真实切房，全链路无损可验。

### 2.2 功能与接口规格

1. **Rust 后端扩展 `following_portal`（`bilibili.rs:5001, L9613` & `host.rs`）**：
   - 在 `DynamicPortalData`（`L9613`）新增：
     ```rust
     #[serde(default)]
     live_users: Option<RawPortalLiveUsers>,
     ```
     解析 `count: u64` 与 `items: Vec<RawPortalLiveUser>`（`mid`, `uname`, `face`, `room_id`, `title`, `jump_url`）；若 `room_id == 0` 则从 `jump_url` 提取纯数字房号兜底，过滤无效房号。
   - Host RPC `following.portal` 返回 `{ ups: [...], liveUsers: [...] }`（100% 向后兼容既有 `ups` 字段！）。
2. **前端动态页直播直达（`FollowingPageView.vue` / `useFollowingPage.ts` / `stores/following.ts`）**：
   - 在 `followingStore` 同步保存 `liveUsers: FollowingLiveUp[]`（登出时清空，下拉刷新时一并刷新）；
   - 在 `FollowingPageView.vue` `up-strip` 中，仅当 `model.liveUsers.length > 0` 时渲染直播组 + `1px` 极细竖向分隔符；每项头像带极简 `var(--live, #e5484d)` 细环、下方展示 UP 昵称，点击跳转 `/live/${up.roomId}`（含完整 `aria-label="进入 ${up.name} 的直播间：${up.title}"`）。
3. **直播间「在播关注」快捷切房抽屉（`LiveRoomView.vue` / `useLiveRoomPage.ts`）**：
   - 顶栏右侧（`!model.fullscreen && model.authenticated`）渲染 `在播关注` 按钮；
   - 点击首次打开抽屉时懒加载 `services.live.followed(1)`，展示加载骨架 → 真实在播关注列表（头像 + 主播名 + 直播标题 + 分区/在线人数）→ 空态「暂无关注的 UP 主正在直播」→ 错误态经 `humanizeAppError` 提示与重试；
   - 点击非当前房间的项时立即关闭抽屉并 `navigate(/live/ + item.roomId)`，切房时遵守既有 `cleanup()` 彻底回收旧流句柄与弹幕连接。

### 2.3 验收标准
- [ ] **Rust 单元测试**：覆盖 `DynamicPortalData` 同时解析 `up_list` 与 `live_users`（含 `live_users: null`、`room_id` 直接提供与从 `jump_url` 提取兜底、无效项过滤）。
- [ ] **Web 单元测试**：覆盖 `liveUsers` 为空时动态页严格 `0 DOM`、有在播 UP 时点击直达 `/live/{roomId}`；覆盖直播间未登录严格 `0 DOM`、未点击抽屉前 `0` `live.followed` 请求、点击后懒加载并标注当前房间禁用重进、点击其他房间关闭抽屉并导航切房、失败走 `humanizeAppError`。
- [ ] **3 端视觉与真机验收**：`1440×900` / `1138×710` / `320×640` 浅+深双主题下，头像条单行横向滑动零裁切、抽屉列表项触控 `>= 44px`、真机实测切房稳定零泄漏。

---

## 三、Pillar 3：个人与 UP 主空间「最近投币 / 最近点赞」官方资产闭环（`/x/space/coin/video` & `/x/space/like/video`）（P0）

### 3.1 四问产品准入论证（Mandatory 4-Question Gate）

1. **真实 B 站高频痛点（无重叠）**：
   - **找回自己赞过/投币的视频**：日常刷 B 站时，大量好视频用户只点了赞或投了 2 个币而没加收藏夹；过几天想复看或分享给朋友时，观看历史早已被刷下去几百条。打开自己空间看 **「投币」** 和 **「点赞」** 是 B 站用户找回高质视频的最高频路径之一。
   - **发现同好 UP 主的优质推荐**：逛自己喜欢的创作者空间时，看 TA 最近公开投币与点赞了哪些视频，是 B 站独有的高信噪比发现入口。目前 `SpacePageView.vue:17-22` 仅有 `投稿 | 合集 | 收藏 | 动态`，完全缺失这一核心资产板块。
2. **真 B 站官方服务端 API 闭环与边界**：
   - 投币列表：`GET /x/space/coin/video?vmid={mid}`（Host RPC `space.coinedVideos`）；
   - 点赞列表：`GET /x/space/like/video?vmid={mid}`（Host RPC `space.likedVideos`）；
   - **严格隐私与访客边界**：
     - 严格**按需懒加载**（进入空间默认停留「投稿」，绝不预拉取 `coin/video` 或 `like/video`）；
     - 兼容 B 站两种真实响应结构（`data: [...]` 数组与 `data: { list: [...] }` 对象）；
     - 若目标 UP 主隐藏了最近投币/点赞（B 站返回 `53013` / `53014` / `53015` 或权限拒收码），映射为明确的结构化状态 `privacyHidden: true`，展示克制安静的空态「该用户已隐藏最近投币的视频 / 最近点赞的视频」（绝不报系统红错！）；若因未登录导致不可查（`-101`），展示轻量「去登录」引导；本人空间（`isSelf`）在登录态下完整展示个人资产。
3. **极简克制与 Design System v3.0（三端明细）**：
   - **0 新增主导航入口、0 卡片贴纸、0 复古按钮、0 `backdrop-filter` / `contain: layout` / `:global(:root)`**；
   - 复用 `SpacePageView.vue:17-22` 既有横向可滚 `EditorialTabs`，扩展为 6 个 2 字极简等重标签：`投稿 | 合集 | 收藏 | 动态 | 投币 | 点赞`；
     - 桌面端（`1440×900`）& 平板端（`1138×710` / `768×1024`）：6 个短标签单行舒展展示，空间充裕无折行；
     - 手机端（`390×844` / `320×640`）：`EditorialTabs` 原生平滑横向滚动、触控高度 `>= 44px`、零横向裁切；
   - 视频网格 100% 复用既有 `VideoTile`（纯摄影封面 `0` 贴纸，完整继承 `···` 快捷菜单下一首/加入队列/稍后再看/查看原作者空间，以及 `blocklistStore` 屏蔽过滤）。
4. **真机账号安全可验性（`今春杪` uid `40870994`）**：
   - **100% 纯只读 GET 查询，零写入、零账号污染风险**！真机进入本人空间 `40870994` 切至 `投币` / `点赞` 可直接看到真实历史投币/点赞视频并点击播放；访问隐私关闭的他人 UP 空间可真实验证安静的隐私提示空态。

### 3.2 功能与接口规格

1. **Rust 后端 + Host RPC（`bilibili.rs` + `host.rs`）**：
   - 新增 `space_coined_videos(&self, mid: &str)`（`GET /x/space/coin/video?vmid={mid}`，`Referer: https://space.bilibili.com/{mid}`）与 `space_liked_videos(&self, mid: &str)`（`GET /x/space/like/video?vmid={mid}`，`Referer: https://space.bilibili.com/{mid}`）；
   - 校验 `mid` 为纯数字；宽松反序列化 `data`（同时支持直接 JSON 数组与 `{ list: [...] }` 包裹对象），每项映射为标准视频卡片模型（`bvid` / `aid`、`title`、`coverUrl`、`durationMs`、`authorName`、`authorId`、`plays`、`pubdate`、`danmakuCount`）；
   - 精准区分 B 站隐私返回码（`53013` / `53014` / `53015` 等）与鉴权码（`-101`），返回结构 `{ items: VideoCard[], privacyHidden: boolean }`；
   - Host RPC 注册 `space.coinedVideos` 与 `space.likedVideos`；同步在 `apps/web/src/utils/errorMessage.ts` 补齐空间隐私错误码 `53013 / 53014 / 53015` 映射。
2. **前端空间页接入（`SpacePageView.vue` / `useSpacePage.ts` / `pages/space/types.ts`）**：
   - `SpaceTab` 扩展为 `videos | collections | favorites | dynamics | coins | likes`；
   - 新增独立懒加载桶 `coinsBucket` 与 `likesBucket`（含 `status: idle | loading | ready | empty | privacy | error`、`items`、`errorMessage`、`requiresLogin`、`refreshing`），切 `mid` 时全部复位清空防跨 UP 串台；
   - 仅当 `setTab(coins)` 或 `setTab(likes)` 首次切换时触发对应单次请求；支持下拉刷新/重试与空态提示（「暂无公开的最近投币视频」/「该用户已隐藏最近投币视频」）。

### 3.3 验收标准
- [ ] **Rust 单元测试**：覆盖 `space_coined_videos` 与 `space_liked_videos` 的两种 JSON 形态（直接数组 vs `data.list`）、隐私码 `53013/53014/53015` 映射 `privacyHidden: true`、未登录 `-101` 透出 `NotAuthenticated`、非法 `mid` 拦截。
- [ ] **Web 单元测试**：覆盖进入空间默认 0 请求 `coinedVideos`/`likedVideos`、切到 `投币`/`点赞` 独立懒加载、隐私隐藏态不报红框而显示安静提示、切 `mid` 重置旧数据、`VideoTile` 点击播放与屏蔽过滤生效。
- [ ] **3 端视觉与真机验收**：`1440×900` / `1138×710` / `768×1024` / `390×844` / `320×640` 浅+深双主题下，6 标签在桌面/平板舒展、在 `320px` 横向顺滑滚动零溢出，真机 `今春杪` 本人空间与隐私他人空间均实测绿灯。

---

## 四、明确不做的事（Non-Goals / 纪律防线）

1. **不做任何 K 歌 / 练唱 / 音频 DSP 插件或音乐化漂移**（严守 Law 6）。
2. **不新增任何主导航栏 Tab、不在首页新增任何常驻控件、不在任何视频/海报封面叠放状态贴纸**（严守 Law 4 & Design System v3.0）。
3. **严禁引入任何 `backdrop-filter`、`contain: layout`、或 Vue `<style scoped>` 内的 `:global(:root...)`**（严格遵守 `check:ui-rules` 与 60fps 性能守则）。
4. **不做任何前端假排序 / 假时间筛选**：收藏夹排序 100% 走 `/x/v3/fav/resource/list?order=...`，搜索时间筛选 100% 走 `/x/web-interface/wbi/search/type` `pubtime_begin_s`/`pubtime_end_s`。
5. **不在空间页新增「最近投币/点赞」的写操作或取消点赞批处理**：两项保持纯粹只读浏览，视频页已自带完整互动闭环。

---

## 五、质量、设计工艺与性能硬门槛（Release Ship Gate）

1. **全量自动化测试绿灯**：
   - `apps/web`: `npm run check:architecture` + `npm run check:ui-rules` + `vue-tsc --noEmit` + 全量 `vitest run` + `vite build` + dist CSS 零裸 `:root[data-appearance=dark]` 污染验证 100% PASS。
   - `native/`: `cargo test` 全量 PASS（含收藏夹排序、搜索 `pubtime_begin_s`/`pubtime_end_s`、`portal` `live_users`、`space_coined_videos` & `space_liked_videos` 及隐私码解析）。
   - Desktop Electron / Flutter / 插件测试全绿，构建并校验最新 AppImage 与 ARM64 APK（含 provenance 校验）。
2. **Design System v3.0 视觉终审**：全端（`1440×900` / `1138×710` / `320×640` 浅+深）评分 **`>= 90/100`**，零 P0/P1 视觉与对比度缺陷。
3. **性能与流畅度硬红线 (`tool/perf-audit.mjs`)**：`EXIT_CODE: 0`，三端 12/12 组合稳定 60fps（`rAF p99 <= 20ms`），`0` LongTasks，50 路由导航堆增长 `<= 15%`。
4. **小米平板 5 Pro 真机硬件实测必检矩阵（`今春杪` uid `40870994`，100% 只读零数据污染！）**：
   - **必测 #1（Pillar 1）**：进入 `今春杪` 509 条「默认收藏夹」，切换 `最近收藏 / 最多播放 / 最新投稿` 验证真实重排；进入搜索页搜热点词叠加 `一周内 / 一天内` 验证时间过滤真实收敛，切至 UP 主/番剧 Tab 确认发布时间筛选自动隐藏（`0 DOM`）。
   - **必测 #2（Pillar 2）**：打开 `/following` 验证零额外请求呈现当前在播关注主播并可直达直播间；进入实时直播间点击顶栏「在播关注」拉出抽屉并无缝切换至另一位在播主播，确认弹幕重连且旧流无双音泄漏。
   - **必测 #3（Pillar 3）**：打开本人空间 `40870994` 切至 `投币` 与 `点赞` Tab 验证真实展示最近投币/点赞视频并点击播放；访问一个隐藏赞币的他人 UP 空间验证诚实展示隐私提示空态而非红错。
   - **必测 #4（回归守卫）**：冷启 `<= 1000ms`，`0` 崩溃/ANR，保留真实登录态与本地数据，点播与直播回归全绿。
