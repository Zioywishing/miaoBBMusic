# Sprint 25 技术架构规格书 — 联合投稿创作团队 + 番剧/影视多季无缝切换、直播广场官方二级细分区、搜索 UP 主排序与身份筛选

- **文档版本**：v1.0
- **对应 PRD**：`docs/product/sprint-25-prd.md`
- **工作分支**：`sprint/25-bili-next`（基于 `main` `2ce7cbd`）
- **适用纪律**：`docs/sprints/product-principles.md`（Laws 1–6）、`docs/design/ui-craft-skill.md`（Design System v3.0）、`#![forbid(unsafe_code)]`、`check:architecture`、`check:ui-rules`（含 `:global(:root` 禁令）
- **防御反序列化铁律**：所有新增外部 B 站 Raw Struct 全量使用既有宽松反序列化器（`deserialize_string_or_u64` / `deserialize_u64_lenient` / `deserialize_i32_lenient` / `deserialize_null_default`），零脆性裸字段。

---

## 0. 真实 B 站线上只读 API 探针实测结论（Live API Probe Matrix）

设计前已在 `kubuntu` 完成全部 4 组 B 站线上只读接口实测（全程零账号写操作），提前排清 4 处高危线上类型与风控陷阱：

| # | 实测目标 | 实测端点与样例 | 线上真实响应与排坑发现 | 强制工程对策 |
| :-: | :--- | :--- | :--- | :--- |
| **1A** | 联合投稿 `data.staff[]` | `GET /x/web-interface/view?bvid=BV1KpCCzbEdB`（合作稿）vs `BV1Y6CUzHEtS`（单人稿） | • 单人稿：`staff` 键**完全不存在**（`None`）；<br>• 合作稿（`BV1KpCCzbEdB`，2 人）：`data.staff[]` 每项含 `mid: int (417583826)`、`title: str ("UP主" / "参演")`、`name: str`、`face: str`、`follower: int`、`label_style: int`、`official: {...}`；**0 额外 HTTP 请求！** | `RawViewStaffMember` 用 `deserialize_string_or_u64` 解析 `mid`、`deserialize_u64_lenient` 解析 `follower`，`face` 经 `normalize_image_url` + Host 层 `proxy_image`；仅保留 `mid != "" && mid != "0" && !name.is_empty()`；前端仅在 `!detail.pgc && staff.length > 1` 时渲染，单人稿与 PGC 严格 `0 DOM`。 |
| **1B** | 番剧/影视多季 `result.seasons[]` | `GET /pgc/view/web/season?season_id=34430`（《咒术回战》） | 实测返回 **`seasons_count = 4`**：`34430`（`第一季`）、`45574`（`第二季`）、`48001`（`剧场版`）、`39190`（`第一季(粤配)`）；每项含 `season_id: int`、`season_title: str`、`badge: str`、**`cover: "http://i0.hdslb.com/..."`**、`new_ep.{id, index_show}`、`season_type: int`；**0 额外 HTTP 请求！** | `RawPgcRelatedSeason` 宽松解析 `season_id`、`season_title`（为空回退 `title` 再回退 `第 {id} 季`）、`badge`、`cover`（`normalize_image_url` + `proxy_image`）；按 `season_id` 去重保序；前端仅当 `isPgc && pgcSeasons.length > 1` 时在 `WatchQueuePanel` 顶部渲染多季切换条，单季与 UGC 严格 `0 DOM`。 |
| **2** | 直播细分区 `getWebAreaList.list[]` & `/room/v3/area/getRoomList?area_id=` | `GET /xlive/web-interface/v1/index/getWebAreaList?source_id=2`<br>`GET /room/v3/area/getRoomList?parent_area_id=2&area_id={0\|86}` | **高危类型坑点实锤**：<br>• 一级父分区 `id` 是 **`int` (`2`)**，而二级子分区 **`list[].id` 与 `list[].parent_id` 均为字符串 `str` (`"86"`, `"2"`)！**（裸用 `u32` 会直接反序列化崩溃！）；<br>• `网游` 下多达 **117** 个子分区（含 `hot_status: int (0\|1)`、`name: str`）；<br>• `getRoomList` `parent=2&area=0` 返回混排 `['英雄联盟', '无畏契约', '三角洲行动', '守望先锋', '流放之路']`；`parent=2&area=86` **100% 精准返回 6 条全是 `['英雄联盟']`**！ | ① `RawLiveSubAreaItem` 必须用 **`deserialize_u64_lenient`** 解析 `id` 与 `parent_id`；<br>② Rust 层对每父分区子分区按 `hot_status == 1` 优先保序并上限截断为 **`<= 24`** 个（防止 117 个 DOM 节点撑爆胶囊条），沿用 30m 缓存（0 额外目录请求！）；<br>③ `live_popular_by_area_and_sub` 将 `area_id` 透传给 `/room/v3/area/getRoomList`，当 `parent_area_id > 0 || area_id > 0` 时**严禁**回退全站 `getMoreRecList`。 |
| **3** | 搜索 UP 主排序与身份筛选 (`search_type=bili_user`) | 实测 WBI & 非 WBI `search/type?search_type=bili_user&order={fans\|level}&order_sort=0&user_type={0\|1\|2\|3}` | **双重大实锤**：<br>① **`user_type` 精确枚举实证**：`0` = 全部用户（total 1000）；**`1` = UP 主**（`is_upuser=1`，有投稿）；**`2` = 普通用户**（`is_upuser=0, videos=0`）；**`3` = 认证用户**（`official_verify.type=0\|1`，total 492）！`order=fans&order_sort=0` 严格按粉丝降序（`8.24M → 1.786M → 1.784M → 1.698M`），`order=level&order_sort=0` 严格按等级降序（全 Lv6）；<br>② **匿名 WBI `v_voucher` 陷阱**：4 组游客态 WBI 均返回 `n=0`，而非 WBI `/x/web-interface/search/type` 全部返回 20 条真实用户！（现行 `bilibili.rs:718` `search_users` 竟尚未做非 WBI 降级！） | ① 固定白名单：`order ∈ {"default", "fans", "level"}`（非 default 时传 `order` + `order_sort=0`），`user_type ∈ {0, 1, 2, 3}`（前端展示高频 3 档：`全部(0)` / `UP 主(1)` / `认证用户(3)`）；<br>② **`search_users_filtered` 补齐 WBI → 非 WBI `v_voucher`/空结果自动降级**（带 `buvid3` + `Referer: https://search.bilibili.com/`），双路径同步透传 `order`、`order_sort`、`user_type`！ |
| **4** | `SourceAdapter` trait 零波及扩展 | `native/host/src/source.rs` | 仓库已有 20 个历史 `sprint*_rpc.rs` 手写 `impl SourceAdapter`。 | `live_popular_by_area_and_sub` 与 `search_users_filtered` 均在 `SourceAdapter` 提供默认实现，**0 改动历史 20 个测试文件**。 |

---

## 1. Pillar 1：观看页「联合投稿创作团队 + 番剧/影视多季无缝切换」（0 额外请求）

### 1.1 Rust 领域模型与解析（Wave 1）

1. **`native/core/src/domain/catalog.rs`**（所有新增字段加 `#[serde(default)]`）：
   ```rust
   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct VideoStaffMember {
       pub mid: String,
       pub title: String,       // 分工角色，如 "UP主" / "联合创作" / "剪辑" / "参演"
       pub name: String,
       pub avatar_url: String,
       pub follower: u64,
   }

   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct PgcSeasonRef {
       pub season_id: u64,
       pub season_title: String, // 如 "第一季" / "第二季" / "剧场版"
       pub badge: String,
       pub cover_url: String,
   }
   ```
   - `VideoDetail` 新增 `#[serde(default)] pub staff: Vec<VideoStaffMember>`；
   - `PgcMeta` 新增 `#[serde(default)] pub seasons: Vec<PgcSeasonRef>`。

2. **`native/core/src/infrastructure/bilibili.rs`**：
   - `ViewData`（`L7651`）新增 `#[serde(default, deserialize_with = "deserialize_null_default")] staff: Vec<RawViewStaffMember>`：过滤 `mid.is_empty() || mid == "0" || name.is_empty()`，映射为 `VideoStaffMember`（`avatar_url = normalize_image_url(face)`）；
   - `RawPgcSeason` 新增 `#[serde(default, deserialize_with = "deserialize_null_default")] seasons: Vec<RawPgcRelatedSeason>`：过滤 `season_id == 0`，按 `season_id` 去重保序，`season_title` 优先取非空 `season_title` 回退 `title` 再回退 `format!("第 {} 季", season_id)`，`cover_url = normalize_image_url(cover)`。

3. **`native/host/src/host.rs`**：
   - `video_detail_dto`：当 `detail.staff.len() > 1` 时输出 `"staff"` 数组（每项 `avatarUrl` 经 `self.proxy_image(...)` 代理）；
   - `pgc` DTO 中当 `meta.seasons.len() > 1` 时输出 `"seasons"` 数组（每项 `coverUrl` 经 `self.proxy_image(...)` 代理）。

### 1.2 前端呈现与交互（Wave 2 — Web-1）

1. **联合投稿创作团队（`VideoDetailView.vue` & `useVideoDetailPage.ts`）**：
   - 渲染门控：`!detail.pgc && (detail.staff?.length ?? 0) > 1`（单 UP 视频与 PGC 严格 **`0 DOM`**）；
   - 在 `VideoInteractBar` 下方紧凑呈现单行横向可滚 `data-testid="video-staff-strip"`（`data-no-pull-refresh`）：每项为可点击极简按钮（`>= 44px` 触控高，`28px` 圆头像带破图首字降级 + 昵称 + 柔和角色标签如 `剪辑`），点击调用既有 `emit('openSpace', member.mid)` 直达合作者空间（严禁堆叠关注按钮）。
2. **多季系列无缝切换（`WatchQueuePanel.vue` & `VideoDetailView.vue` & `video-detail/index.vue`）**：
   - `WatchQueuePanel.vue` 新增可选 props `pgcSeasons?: PgcSeasonRef[]`、`activePgcSeasonId?: number | null`，新增 emit `selectPgcSeason: [season: PgcSeasonRef]`；
   - 渲染门控：`isPgc && (pgcSeasons?.length ?? 0) > 1`（单季番剧与 UGC 严格 **`0 DOM`**）；
   - 在 `选集` 顶部呈现单行横向可滚胶囊条 `data-testid="pgc-season-switcher"`（当前季高亮且禁用重复点击，挂载/变更时平滑滚入可视区）；点击其他季调用 `mediaStore.remember(...)` 并导航 `/video/ss${season.seasonId}`（保持共享转场安全、不破坏既有 `mediaTransition`！）。

---

## 2. Pillar 2：直播广场「官方二级细分区筛选」（0 额外目录请求）

### 2.1 Rust 领域模型与客户端（Wave 1）

1. **`native/core/src/domain/catalog.rs`**：
   ```rust
   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct LiveSubArea {
       pub id: u32,
       pub parent_id: u32,
       pub name: String,
       pub hot: bool,
   }
   ```
   - `LiveParentArea` 增补 `#[serde(default)] pub sub_areas: Vec<LiveSubArea>`。
2. **`native/core/src/infrastructure/bilibili.rs`**：
   - `RawLiveParentAreaItem` 增补 `#[serde(default, deserialize_with = "deserialize_null_default")] list: Vec<RawLiveSubAreaItem>`（其中 `id` 与 `parent_id` **强制使用 `deserialize_u64_lenient`** 以兼容 B 站返回的字符串 `"86"`！）；
   - 在 `live_areas()` 中（沿用 30m 内存缓存）：过滤 `id == 0 || name.is_empty()`，按 `hot_status == 1` 置前保序并截断最多 **`24`** 个高频子分区，杜绝单父分区 117 项撑爆前端 DOM；
   - 新增 **`live_popular_by_area_and_sub(&self, page: u32, parent_area_id: u32, area_id: u32) -> Result<LiveRoomsPage, BilibiliError>`**：
     - 当 `parent_area_id == 0` 时强制 `area_id = 0`；
     - 将 `("parent_area_id", parent_area_id.to_string())` 与 `("area_id", area_id.to_string())` 传入 `/room/v3/area/getRoomList`；
     - 严守 Q2 诚实红线：`parent_area_id > 0 || area_id > 0` 时**绝不**静默回退 `getMoreRecList`！
     - 保留旧 `live_popular_by_area(page, parent_area_id)` 委托 `area_id = 0`。
3. **Host RPC & Contracts**：
   - `live.areas`：每项 `LiveParentAreaDto` 增补 `subAreas?: LiveSubAreaDto[]`；
   - `live.popular`：请求增补可选 `areaId?: number`（默认 `0`）。

### 2.2 前端二级细分区筛选与复合 LRU 分桶（Wave 2 — Web-2：`pages/live/**`）

- **`useLivePage.ts`**：
  - 新增状态 `activeSubAreaId: Ref<number>`（默认 `0` = 该父分区「全部」）；
  - **复合 LRU 缓存分桶**：将原 `Map<number, LiveBucket>` 升级为 `Map<string, LiveBucket>`（键格式 `` `${parentAreaId}:${subAreaId}` ``，`MAX_AREA_CACHE = 24`），防止不同细分区数据串台；
  - 切换一级分区 `selectArea(parentId)` 时同步复位 `activeSubAreaId = 0`；切换二级细分区 `selectSubArea(subId)` 时加载对应分桶并支持独立下拉刷新与无限滚动；
- **`LivePageView.vue`**：
  - **严格 `0 DOM` 门控**：仅当 `model.activeTab === 'popular' && model.activeAreaId > 0 && model.activeSubAreas.length > 0` 时，在一级分区条下方渲染第二行更克制的横向可滚细分区胶囊条 `data-testid="live-sub-area-strip"`（首项 `全部 (0)` + 子分区列表，`data-no-pull-refresh`，`320px` 零溢流，触控高 `>= 36px`/`44px`）；在「关注主播」或「全部推荐」下严格 **`0 DOM`**。

---

## 3. Pillar 3：搜索页「UP 主服务端排序与身份筛选」

### 3.1 Rust 后端与 Contracts（Wave 1）

1. **`BilibiliClient::search_users_filtered`（`bilibili.rs:718`）**：
   - 签名：`pub async fn search_users_filtered(&self, keyword: &str, page: u32, order: Option<&str>, user_type: Option<u8>, signer: &WbiSigner) -> Result<SearchUsersPage, BilibiliError>`；
   - 参数白名单与实测映射：
     - `order`：`"fans"` / `"level"` 时同时传 `("order", order)` + `("order_sort", "0")`（高到低降序）；`"default"` / `None` / 非法值不传 `order`；
     - `user_type`：允许 `0 | 1 | 2 | 3`（`0` 全部、`1` UP 主、`2` 普通用户、`3` 认证用户；非法回落 `0`），仅 `> 0` 时传 `("user_type", v.to_string())`；
   - **双路径防 `v_voucher`（关键加固）**：
     - 先调 WBI `/x/web-interface/wbi/search/type?search_type=bili_user`（带 `buvid3` + `Referer: https://search.bilibili.com/`）；
     - 若返回 `v_voucher` 非空或结果为空，自动降级请求非 WBI `/x/web-interface/search/type?search_type=bili_user`，**同步透传完整 `order` / `order_sort` / `user_type`**！
   - 保留旧 `search_users(keyword, page, signer)` 委托 `order = None, user_type = None`。
2. **Host RPC & Contracts**：
   - `search.users`：请求增补可选 `order?: 'default' | 'fans' | 'level'` 与 `userType?: 0 | 1 | 2 | 3`。

### 3.2 前端 UP 主筛选条与防孤儿 URL 守卫（Wave 2 — Web-3：`stores/catalog.ts`, `pages/search/**`）

- **`apps/web/src/types/app.ts`（Wave 1）**：新增 `SearchUserOrder = 'default' | 'fans' | 'level'` 与 `SearchUserType = 0 | 1 | 2 | 3`；
- **`stores/catalog.ts`**：新增 `userOrder: SearchUserOrder`（默认 `'default'`）、`userType: SearchUserType`（默认 `0`）、`setUserOrder`、`setUserType`、`resetUserFilters`，将两者纳入 `userSignature`；
- **`useSearchPage.ts` & `search/index.vue`**：
  - `userRequestKey = `${keyword}|${userOrder}|${userType}|${page}``，切换排序或身份立即取消旧请求并从第 1 页重拉；
  - `hasActiveUserFilters = computed(() => store.userOrder !== 'default' || store.userType !== 0)`；
  - **沿用 Sprint 24 防孤儿 URL 守卫**：清空关键词或空白 `/search` 路由时同步复位 `userOrder = 'default'` & `userType = 0`（不留孤儿 URL 筛选参数）；
- **`SearchPageView.vue`**：
  - 仅在 `activeTab === 'user' && model.userStatus !== 'idle'` 时渲染紧凑筛选区 `data-testid="search-user-filters"`：排序（`默认` | `粉丝数` | `等级`）+ 身份（`全部` | `UP 主` | `认证用户`）+ `hasActiveUserFilters` 时显示「重置筛选」；其余 4 个 Tab 与空态严格 **`0 DOM`**！

---

## 4. 100% 互斥并行文件所有权矩阵（Zero-Collision Ownership Plan）

### Wave 1：Rust Core + Host + Contracts + Types + Services + Mock（串行前置，1 名 `kubuntu-rust-engineer`）

| 所有权文件 | 变更摘要 |
| :--- | :--- |
| `native/core/src/domain/catalog.rs` | 新增 `VideoStaffMember`、`PgcSeasonRef`、`LiveSubArea`；扩展 `VideoDetail.staff`、`PgcMeta.seasons`、`LiveParentArea.sub_areas` |
| `native/core/src/infrastructure/bilibili.rs` | `ViewData.staff`、`RawPgcSeason.seasons`、`RawLiveParentAreaItem.list`（`deserialize_u64_lenient` + `<= 24` 截断）、`live_popular_by_area_and_sub`、`search_users_filtered`（WBI + 非 WBI `v_voucher` 降级） |
| `native/core/tests/bilibili_adapter.rs` | 覆盖全部 3 支柱 Rust 单元测试（含字符串 `sub.id`、`user_type=0/1/2/3`、WBI `v_voucher` 降级） |
| `native/host/src/source.rs` | `SourceAdapter` 新增默认实现方法并在 `BilibiliSource` 覆写（0 改动历史 20 个测试） |
| `native/host/src/fixture.rs` | 补齐 `test-fixtures`（联合投稿 `staff`、多季 `seasons`、直播子分区与 `area_id` 筛选、UP 主排序/身份筛选） |
| `native/host/src/host.rs` | `video.getDetail` 透出 `staff`（头像 `proxy_image`）与 `pgc.seasons`（封面 `proxy_image`）；`live.areas` 透出 `subAreas`；`live.popular` 接受 `areaId`；`search.users` 接受 `order`/`userType` |
| `native/host/tests/sprint25_rpc.rs` *(NEW)* | 端到端 Host RPC 集成测试 |
| `packages/contracts/src/app-methods.ts` | 冻结全部 Sprint 25 DTO 与 RPC 签名 |
| `apps/web/src/types/{app,live}.ts` | `VideoStaffMember`、`PgcSeasonRef`、`SearchUserOrder`、`SearchUserType`、`LiveSubArea` |
| `apps/web/src/services/NativeServices.ts` | 透传 `staff` / `pgc.seasons` / `subAreas`，扩展 `live.popular({ areaId })` 与 `search.users({ order, userType })` |
| `apps/web/test-support/MockNativeTransport.ts` | 全量 Sprint 25 前端可交互 Mock |

> **Wave 1 退出门禁**：`cargo test --workspace` + `cargo test -p miao-native-host --features test-fixtures` + `npm --prefix apps/web run typecheck` + `npm --prefix apps/web run test` 全部 **100% PASS** 后解锁 Wave 2。

---

### Wave 2：3 名并行 `kubuntu-web-engineer`（严格满足 `Web-1 ∩ Web-2 ∩ Web-3 = ∅`）

| 工程师 | 负责 Pillar | 独占文件列表（禁止越界修改任何其他文件） |
| :--- | :--- | :--- |
| **Web-1** | **Pillar 1**：联合投稿创作团队 + 番剧/影视多季无缝切换 | `apps/web/src/components/video/WatchQueuePanel.vue`<br>`apps/web/src/pages/video-detail/components/VideoDetailView.vue`<br>`apps/web/src/pages/video-detail/hooks/useVideoDetailPage.ts`<br>`apps/web/src/pages/video-detail/index.vue`<br>`apps/web/src/pages/video-detail/__tests__/staffAndPgcSeasons.spec.ts` *(NEW)* |
| **Web-2** | **Pillar 2**：直播广场官方二级细分区筛选与复合 LRU 分桶 | `apps/web/src/pages/live/hooks/useLivePage.ts`<br>`apps/web/src/pages/live/components/LivePageView.vue`<br>`apps/web/src/pages/live/index.vue`<br>`apps/web/src/pages/live/__tests__/liveSubAreas.spec.ts` *(NEW，及同步 `livePages.spec.ts`)* |
| **Web-3** | **Pillar 3**：搜索页 UP 主排序与身份筛选 + 防孤儿 URL 守卫 | `apps/web/src/stores/catalog.ts`<br>`apps/web/src/pages/search/types.ts`<br>`apps/web/src/pages/search/hooks/useSearchPage.ts`<br>`apps/web/src/pages/search/components/SearchPageView.vue`<br>`apps/web/src/pages/search/index.vue`<br>`apps/web/src/pages/search/__tests__/searchUsersFilter.spec.ts` *(NEW)* |

**互斥性数学校验**：
- `Web-1 ∩ Web-2 = ∅`
- `Web-1 ∩ Web-3 = ∅`
- `Web-2 ∩ Web-3 = ∅`
- Wave 1 冻结全部共享契约与类型，Wave 2 三路开发零合并冲突。

---

## 5. 架构合规与合入检查清单（Merge Gate）

1. **Rust 安全与测试**：
   - `native/core` 严格保持 `#![forbid(unsafe_code)]`，所有新增 Raw Struct 全宽松反序列化（特别核查 `RawLiveSubAreaItem.{id, parent_id}` 兼容字符串数字）；
   - `live_popular_by_area_and_sub` 在指定 `parent_area_id > 0 || area_id > 0` 时绝不回退全站混排；`search_users_filtered` WBI 与降级路径同步透传 `order` / `order_sort` / `user_type`；
   - `cargo test --workspace` 与 `cargo test -p miao-native-host --features test-fixtures` 全绿、0 警告。
2. **静态架构与 UI 规则门禁**：
   - `npm --prefix apps/web run check:architecture` + `check:ui-rules`（0 `:global(:root`、0 `box-sizing`、0 `v-html`、0 滚动 `backdrop-filter`）+ `typecheck` + `test` + `build` 全绿。
3. **性能与严格 `0 DOM` 门控**：
   - 单人投稿、单季 PGC、直播推荐/关注主播、非 UP 主搜索 Tab 下所有新增区域严格 `0 DOM`；
   - `tool/perf-audit.mjs` 全 12 组合 `EXIT_CODE: 0`（`rAF p99 <= 20ms`，`0` LongTasks `> 50ms`，50 次路由切换堆增长 `<= 15%`）。
4. **真机全链路（100% 纯只读零账号污染）**：
   - 小米平板 5 Pro 真机实测《咒术回战》`ss34430` 4 季切换、真实联合投稿合作团队、直播二级细分区（如 `网游 → 英雄联盟`）与搜索 UP 主粉丝排序/认证筛选。
