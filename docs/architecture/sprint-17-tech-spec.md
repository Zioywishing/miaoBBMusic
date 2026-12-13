# Sprint 17 技术架构规格书 — 完整 B 站云端历史 + 直播搜索与分区 + UP 空间关系抽屉

- **文档版本**：v1.0
- **对应 PRD**：`docs/product/sprint-17-prd.md`
- **工作分支**：`sprint/17-bili-core-next`（基于 `main` `14fdfb0`）
- **适用纪律**：`docs/product/product-principles.md`（Laws 1–6）、`docs/design/ui-craft-skill.md`（Design System v3.0）、`#![forbid(unsafe_code)]`、`check:architecture`、`check:ui-rules`
- **核心原则**：**100% 真实 B 站服务端数据与分页（绝不做前端假搜索/假筛选）**；零新增顶栏入口、零新增设置开关、零音乐/K 歌概念、零 `v-html` / `box-sizing` / 滚动 `backdrop-filter`。

---

## 0. 真实 B 站只读接口实测结论（Live API Verification Matrix）

架构设计阶段已在 `kubuntu` 上对所有涉及的 B 站线上端点执行只读探测，提前排除 5 个高危接口坑点：

| # | 目标能力 | 实测端点与参数 | 实测响应 / 关键坑点 | 必须遵守的工程对策 |
| :-: | :--- | :--- | :--- | :--- |
| **1** | 云端历史游标 & 服务端搜索 & 暂停/清空 | `GET /x/web-interface/history/cursor`<br>`GET /x/web-interface/history/search?keyword=...&pn=1&business=all`<br>`GET /x/v2/history/shadow`<br>`POST /x/v2/history/shadow/set`<br>`POST /x/v2/history/delete`<br>`POST /x/v2/history/clear` | 全部 6 个端点均返回 HTTP `200` + `code: -101`（游客未登录），**0 个 404**；历史搜索路径确认为 **`/x/web-interface/history/search`**（注意：`/x/web-interface/search/history` 返回 HTTP `404`）。 | 严格使用已实测端点；所有未登录 `-101` 统一映射 `BilibiliError::NotAuthenticated`；过滤掉不支持的 `article`/`cheese` 条目时，**必须原样透传**原始 `cursor.{max, view_at, business}` 且按 `raw_len > 0 && (next_max > 0 || next_view_at > 0)` 计算 `has_more`，确保游标翻页永不断链。 |
| **2** | 直播间搜索 (`live_room`) | `GET /x/web-interface/wbi/search/type?search_type=live_room`<br>fallback: `GET /x/web-interface/search/type?search_type=live_room` | **坑点 A**：匿名调 WBI 版返回 `code: 0, data: { v_voucher: "voucher_..." }`（无 `result`）；带 `buvid3` + `Referer: https://search.bilibili.com/` 调非 WBI 版返回真实 `code: 0, numResults: 847, result: [...]`（40 条数组）。<br>**坑点 B**：`search_type=live_room` 的 `result` 为 JSON **Array**，而 `search_type=live` 的 `result` 为 JSON **Object `{ live_room: [...], live_user: [...] }`**。<br>**坑点 C**：实测 `title` **与 `cate_name`** 均包含 `<em class="keyword">...</em>` HTML 标签；`uface` / `user_cover` / `cover` 均为协议相对 URL `//i0.hdslb.com/...`。 | ① 参考 `search_pgc`：先调 WBI，遇到 `v_voucher` 或空结果自动 fallback 到非 WBI `/x/web-interface/search/type?search_type=live_room`；<br>② 反序列化 `result: serde_json::Value` 同时兼容 Array 与 `{ live_room: [...] }` Object；<br>③ Rust 层对 `title`、`uname`、`cate_name` 全部调用 `clean_search_html()`；<br>④ 对 `uface` / `user_cover` / `cover` 调用 `normalize_image_url()` + `NativeMediaGateway::proxy_image()`。 |
| **3** | 直播广场官方主分区 & 真实分区筛选 | 分区表：`GET https://api.live.bilibili.com/xlive/web-interface/v1/index/getWebAreaList?source_id=2`<br>分区列表：`GET https://api.live.bilibili.com/room/v3/area/getRoomList?platform=web&parent_area_id={pid}&area_id=0&page={page}&page_size=20&sort_type=online` | **高危坑点**：实测 `/xlive/web-interface/v1/second/getListByArea` 与 WBI 版 `/xlive/web-interface/v1/second/getList` 均返回风控 **`code: -352`**；而 **`/room/v3/area/getRoomList`** 返回 **`code: 0`** 且实测 `parent_area_id=2` 100% 返回 `网游`、`parent_area_id=9` 100% 返回 `虚拟主播`；`getWebAreaList?source_id=2` 返回 **`code: 0`**（13 个官方主分区）。另：`getRoomList` 响应中 `has_more` 可能为 `null`。 | ① `live_popular(page, parent_area_id)` 仅当 `parent_area_id == 0` 时允许 fallback 到 `getMoreRecList`；**当 `parent_area_id > 0` 时严禁静默降级为全站 `getMoreRecList` 混排！**<br>② `live_areas()` 走 `getWebAreaList?source_id=2`，在 `BilibiliClient` 中做 30 分钟内存缓存；<br>③ `getRoomList` 的 `has_more` 保持宽松 `Option<i64>` 反序列化，按 `data.has_more.unwrap_or(0) != 0 || items.len() >= 20` 判断。 |
| **4** | UP 空间「关注 / 粉丝」与本人关注搜索 | `GET /x/relation/followings?vmid={mid}&pn={page}&ps={ps}&order=desc&order_type=`<br>`GET /x/relation/followers?vmid={mid}&pn={page}&ps={ps}`<br>`GET /x/relation/followings/search?vmid={mid}&name={keyword}&pn={page}&ps={ps}` | **坑点 A**：关注搜索参数名为 **`name`**（绝不是 `keyword`！）。<br>**坑点 B**：对方隐藏列表时实测返回 **`code: 22115`（`用户已设置隐私`）**。<br>**坑点 C**：访问他人非本人列表超过前 5 页时 B 站返回 **`code: 22007`（`限制只访问前5页`）**；游客调 `followers` 可能返回 `-101` 或 `-352`。<br>**坑点 D**：`attribute` 位掩码：`0` 未关注、`2` 已关注、`6` 互相关注、`128` 已拉黑。 | ① `code == 22115` 结构化返回 `SpaceRelationsPage { privacy_hidden: true, .. }`（前端无红字报错，展示优雅隐私提示），同时在 `host.rs` 对异常路径补充 `22115 -> RELATION_PRIVACY_RESTRICTED` 兜底；<br>② `code == 22007` 结构化返回 `SpaceRelationsPage { limited_by_privacy: true, has_more: false, .. }`；<br>③ 游客态下 `-101` 及未登录时的 `-352` 均映射 `NotAuthenticated`；<br>④ 头像 `face` 全部走 `normalize_image_url()` + `proxy_image()`。 |
| **5** | `MediaSource` trait 零波及扩展 | `native/host/src/source.rs` | 仓库中已有 12 个历史 `native/host/tests/sprint*_rpc.rs` 手写 `impl MediaSource`。 | **所有新增/扩展方法均在 `MediaSource` trait 上提供默认实现**（遵循 Sprint 16 `search_pgc` 模式），仅在 `BilibiliSource`、`FixtureMediaSource` 与新建的 `sprint17_rpc.rs` 中覆写，**零改动 12 个历史测试文件**。 |

---

## 1. Pillar 1：云端观看历史全类型 + 真实服务端搜索 + 暂停/清空

### 1.1 Rust 领域模型（`native/core/src/domain/catalog.rs`）

扩展现有 `CloudHistoryItem` 与 `CloudHistoryPage`（所有新增字段加 `#[serde(default)]` 确保向后兼容），并新增 `CloudHistorySearchPage`：

```rust
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CloudHistoryItem {
    pub video_id: String,            // archive: bvid/av...; pgc: "ep{ep_id}" 或 "ss{season_id}"; live: "live:{room_id}"
    pub aid: u64,                    // archive/pgc 的 oid（live 时为 0）
    #[serde(default)]
    pub business: String,            // "archive" | "pgc" | "live"
    #[serde(default)]
    pub kid: String,                 // B 站删除主键，如 "archive_170001" / "pgc_28543" / "live_22637261"
    pub part_id: Option<String>,     // cid 字符串（archive/pgc 有值，live 为 None）
    pub title: String,
    pub author_name: String,
    pub author_id: Option<String>,
    pub cover_id: String,
    pub duration_ms: u64,
    pub position_ms: u64,
    pub progress_percent: u8,
    pub finished: bool,
    pub watched_at: u64,             // Unix 秒时间戳（view_at）
    #[serde(default)]
    pub ep_id: Option<u64>,          // PGC 分集 ID
    #[serde(default)]
    pub season_id: Option<u64>,      // PGC 剧集 ID（来自 history.oid 或 season_id）
    #[serde(default)]
    pub room_id: Option<u64>,        // 直播间 ID（来自 history.oid）
    #[serde(default)]
    pub live_status: Option<i32>,    // 直播状态（1=直播中，0=未开播）
    #[serde(default)]
    pub badge: Option<String>,       // 如 "番剧" / "纪录片" / "直播中" / "未开播"
    #[serde(default)]
    pub show_title: Option<String>,  // PGC 集数副标题，如 "第3话 标题"
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CloudHistoryPage {
    pub items: Vec<CloudHistoryItem>,
    pub max: u64,
    pub view_at: u64,
    #[serde(default)]
    pub cursor_business: String,     // 原始 cursor.business，用于下一页游标续传
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CloudHistorySearchPage {
    pub keyword: String,
    pub business: String,            // "all" | "archive" | "pgc" | "live"
    pub items: Vec<CloudHistoryItem>,
    pub page: u32,
    pub has_more: bool,
}
```

### 1.2 Rust B 站客户端实现（`native/core/src/infrastructure/bilibili.rs`）

1. **`cloud_history_list_filtered(&self, history_type: &str, max: Option<u64>, view_at: Option<u64>, cursor_business: Option<&str>, page_size: u32) -> Result<CloudHistoryPage, BilibiliError>`**
   - 合法 `history_type` 归一为 `"all" | "archive" | "pgc" | "live"`（非法值默认 `"all"`）；`ps = page_size.clamp(1, 30)`。
   - **Query 映射规则**：
     - `"all"`：`type=all`；翻页时传 `max`、`view_at`、`business={cursor_business}`（非空时）。
     - `"archive"`：`type=archive`；翻页时传 `max`、`view_at`、`business={cursor_business}`；本地结果只保留 `business == "archive"`（因为 B 站 `type=archive` 会混返回 `pgc`）。
     - `"pgc"`：请求 `type=archive`（首页同时附带 `business=pgc`，翻页时传 `max`、`view_at`、`business={cursor_business.unwrap_or("pgc")}`）；本地结果只保留 `business == "pgc"`。
     - `"live"`：`type=live`；翻页时传 `max`、`view_at`、`business={cursor_business.unwrap_or("live")}`；本地结果只保留 `business == "live"`。
   - **游标不断链保证（Critical）**：
     - 无论单页有多少 `article` / `cheese` 或非目标 `business` 被过滤，返回的 `max`、`view_at`、`cursor_business` **必须原样取自 B 站响应的 `data.cursor`**；
     - `has_more = raw_len > 0 && (next_max > 0 || next_view_at > 0)`；
     - 针对 `archive` / `pgc` 过滤后若某页恰好 `items.is_empty() && has_more`（例如整页全是另一种类型或专栏），可在 `bilibili.rs` 内自动向后多拉最多 **2 页**（总计 ≤ 3 次请求）以防前端渲染出"空白页但还有下一页"，同时严格遵守上限防止循环刷接口。
   - **全类型字段映射 `map_cloud_history_item(raw)`**：
     - `raw.history.business` 归一：
       - `"archive"`：要求 `bvid` 非空或 `oid > 0`；`video_id = bvid.or("av{oid}")`；`kid = raw.kid.or("archive_{oid}")`；`part_id = (cid > 0).then(|| cid.to_string())`；`duration_ms = duration * 1000`；`finished = progress < 0 || (duration > 0 && progress >= duration)`；`position_ms = if finished { duration_ms } else { progress.max(0) * 1000 }`。
       - `"pgc"`：`ep_id = (raw.history.epid > 0).then_some(raw.history.epid)`；`season_id = (raw.history.oid > 0).then_some(raw.history.oid)`；要求至少有 `ep_id` 或 `season_id`；`video_id = ep_id.map(|id| format!("ep{id}")).or_else(|| season_id.map(|id| format!("ss{id}"))).unwrap()`；`kid = raw.kid.or("pgc_{oid}")`；`show_title = non_empty(raw.show_title)`；`badge = non_empty(raw.badge).or(Some("番剧".into()))`；`cover_id = non_empty(raw.cover).or(first(raw.covers))`。
       - `"live"`：`room_id = (raw.history.oid > 0).then_some(raw.history.oid)`；要求 `room_id.is_some()`；`video_id = format!("live:{room_id}")`；`kid = raw.kid.or("live_{room_id}")`；`live_status = Some(raw.live_status)`；`badge = non_empty(raw.badge).or(Some(if raw.live_status == 1 { "直播中" } else { "未开播" }.into()))`；`duration_ms = 0; position_ms = 0; progress_percent = 0; finished = false`。
       - 其他（`"article"` / `"article-list"` / `"cheese"` 等不支持站内消费的类型）：返回 `None` 跳过。
     - 所有封面 URL 经过 `normalize_image_url()`（Host 层通过 `proxy_image` 或 `media.resolveImage` 代理，保持与现有 `cloud_history_list` 一致：在 `host.rs` 对每条 `cover_id` 调用 `proxy_image` 或保持现有 `coverId` 传给前端 `media.resolveImage`——注意核查现有 `host.rs:2003` 实现，保持完全一致！）。
   - 保留原 `cloud_history_list(max, view_at, page_size)` 直接委托给 `cloud_history_list_filtered("all", max, view_at, None, page_size)`，100% 兼容既有单测。

2. **`cloud_history_search(&self, keyword: &str, business: &str, page: u32, page_size: u32) -> Result<CloudHistorySearchPage, BilibiliError>`**
   - 要求已登录（无 cookie 直接返回 `BilibiliError::NotAuthenticated`）；`keyword.trim()` 为空直接返回 `InvalidInput`。
   - 调用 `GET https://api.bilibili.com/x/web-interface/history/search`：
     - Query：`keyword={trimmed}&pn={page.max(1)}&business={biz}`（`biz ∈ {"all", "archive", "pgc", "live"}`，默认 `"all"`；注：仅当 `business != "all"` 或传 `"all"` 均被 B 站接受，按实测固定传 `business={biz}`）。
     - 若 `business != "all"`，对响应 `list` 按目标 `business` 再次安全过滤，防止个别混合条目串台。
   - **响应兼容**：B 站 `history/search` 返回 `data.list`（数组，与 `history/cursor` 同构 `RawCloudHistoryItem`）以及 `data.has_more: bool`（或 `data.page.{pn, ps, total}`），两者宽松兼容：`has_more = data.has_more.unwrap_or_else(|| page_has_more || raw_len >= ps)`。
   - 复用同一个 `map_cloud_history_item()`，并对 `title` 调用 `clean_search_html()`（防止搜索接口返回 `<em>` 高亮标签！）。

3. **`cloud_history_remove_kid(&self, kid: &str) -> Result<(), BilibiliError>`**
   - 严格校验 `kid` 格式：必须匹配 `^(archive|pgc|live)_[0-9]+$`（或纯数字兼容旧调用，自动补为 `archive_{aid}`），否则返回 `BilibiliError::InvalidInput`。
   - 要求已登录 + `bili_jct` CSRF；`POST https://api.bilibili.com/x/v2/history/delete` 表单 `kid={kid}&csrf={csrf}`。
   - 保留原 `cloud_history_remove(aid: u64)` 委托 `cloud_history_remove_kid(&format!("archive_{aid}"))`。

4. **`cloud_history_clear(&self) -> Result<(), BilibiliError>`**
   - 要求已登录 + `bili_jct` CSRF；`POST https://api.bilibili.com/x/v2/history/clear` 表单 `csrf={csrf}`。

5. **`cloud_history_shadow_get(&self) -> Result<bool, BilibiliError>`**
   - 要求已登录；`GET https://api.bilibili.com/x/v2/history/shadow`；解析 `data: bool`（`true` = 已暂停记录，`false` = 正常记录）。

6. **`cloud_history_shadow_set(&self, paused: bool) -> Result<bool, BilibiliError>`**
   - 要求已登录 + `bili_jct` CSRF；`POST https://api.bilibili.com/x/v2/history/shadow/set` 表单 `switch={true|false}&csrf={csrf}`；成功后返回 `paused`。

### 1.3 Host RPC 与 Contracts（`native/host/src/host.rs` & `packages/contracts/src/app-methods.ts`）

| RPC 方法（含兼容别名） | 请求 Payload | 响应 DTO |
| :--- | :--- | :--- |
| `history.cloudList` / `history.cloud.list` | `{ type?: all \| archive \| pgc \| live; max?: number; viewAt?: number; cursorBusiness?: string; pageSize?: number }` | `{ items: CloudHistoryItemDto[]; max: number; viewAt: number; cursorBusiness: string; hasMore: boolean }` |
| `history.cloudSearch` / `history.cloud.search` | `{ keyword: string; business?: all \| archive \| pgc \| live; page?: number; pageSize?: number }` | `{ keyword: string; business: string; items: CloudHistoryItemDto[]; page: number; hasMore: boolean }` |
| `history.cloudRemove` / `history.cloud.remove` | `{ kid?: string; aid?: number }`（优先 `kid`，兼容旧 `aid`） | `{ removed: true }` |
| `history.cloudClear` / `history.cloud.clear` | `{}` | `{ cleared: true }` |
| `history.cloudShadowGet` / `history.cloud.shadowGet` | `{}` | `{ paused: boolean }` |
| `history.cloudShadowSet` / `history.cloud.shadowSet` | `{ paused: boolean }` | `{ paused: boolean }` |

> 注：在 `packages/contracts/src/app-methods.ts` 中使用 camelCase 主名（`history.cloudList`, `history.cloudSearch`, `history.cloudRemove`, `history.cloudClear`, `history.cloudShadowGet`, `history.cloudShadowSet`），`host.rs` 路由匹配同时接受 dot 别名（`history.cloud.*`）以实现 100% 兼容。

### 1.4 前端架构（Wave 2 — Web-1：`stores/history.ts`, `pages/history/**`）

1. **`stores/history.ts`（纯状态仓库，零 Service 导入）**：
   - 新增状态：`cloudType: CloudHistoryFilterType` (`all | archive | pgc | live`)、`cloudCursorBusiness: string`、`cloudShadowPaused: boolean`、`cloudShadowLoaded: boolean`、`cloudSearchQuery: string`、`cloudSearchItems: CloudHistoryItem[]`、`cloudSearchPage: number`、`cloudSearchHasMore: boolean`、`cloudSearchStatus: CloudHistoryStatus`、`cloudSearchLoadingMore: boolean`、`cloudSearchError: string | null`。
   - **去重主键升级**：`completeCloudHistory` 与 `completeCloudSearch` 均使用 `item.kid || item.videoId` 去重，避免 `archive`/`pgc`/`live` 混排或无 `bvid` 时冲突。
   - **删除同步**：`removeCloudHistoryItem(kidOrVideoId)` 同时从 `cloudItems` 与 `cloudSearchItems` 移除匹配项，并按需清理 `cloudResumeHints`。
   - **清空**：`clearCloudHistory()` 清空 `cloudItems`、`cloudSearchItems`、游标与 `cloudResumeHints`，置 `cloudStatus = empty`。
   - **账号退出 / 失效清理**：在 `resetCloudHistory()`（切账号/401 时调用）一并重置 `cloudShadowPaused = false`、`cloudShadowLoaded = false` 及搜索态。

2. **`useCloudHistoryPage.ts`（编排层）**：
   - **并发竞态防护**：为普通列表维护 `listVersion`、为搜索维护 `searchVersion`，切换类型 / 输入新关键词 / 下拉刷新时自增版本号，丢弃所有过期响应。
   - **暂停状态加载**：首次激活且已登录时与首屏列表并行请求 `services.history.cloudShadowGet()`（静默降级，失败不阻塞主列表）。
   - **真实服务端搜索**：`350ms` debounce + 回车立即触发 `services.history.cloudSearch({ keyword, business: cloudType, page: 1 })`；`onBeforeUnmount` / `onDeactivated` 必须 `clearTimeout` 防止泄漏；清空关键词时立即退出搜索态恢复游标分组列表，**0 额外网络请求**。
   - **切换类型**：若当前处于搜索态（`searchQuery.trim() !== `），带新 `business` 重新调用服务端 `history.cloudSearch`；否则切换 `cloudType` 并重新拉取 `history.cloudList({ type })`。
   - **全类型卡片导航**：
     - `item.business === live` 且 `item.roomId` → `router.push({ path: /live/ + item.roomId })`（**严禁**走 `/video/`！）；
     - `item.business === pgc` → 优先 `item.epId ? /video/ep + item.epId : /video/ss + item.seasonId`；若未看完且 `positionMs > 5000`，写入 `cloudResumeHints[videoId]` 实现断点续播；
     - `item.business === archive` → `/video/${item.videoId}` + `cloudResumeHints`（保持 Sprint 4/15 逻辑）。
   - **操作保护**：
     - 单条删除：优先传 `{ kid: item.kid, aid: item.aid || undefined }` 调 `services.history.cloudRemove(...)`，乐观移除 + 失败精准回滚原位置。
     - 暂停/恢复开关：乐观切换 `cloudShadowPaused` 调 `services.history.cloudShadowSet({ paused })`，失败回滚 + Toast 提示。
     - 清空云端历史：必须经 `UiDialog` 二次确认，提交中禁用按钮防重入，成功后清空列表并 Toast「已清空云端观看历史」。

3. **`CloudHistoryView.vue`（Design System v3.0 极简工具栏）**：
   - **顶部紧凑单行工具栏**（移动端自动折为两行无溢流，`320px` 安全）：
     - 左侧：4 态无边框分段胶囊 `全部 | 视频 | 番剧影视 | 直播`（`data-no-pull-refresh` 防止横滑误触下拉刷新）；
     - 中/右：`Surface-2` 极简圆角 `10px` 搜索输入（`搜索云端历史…`，带清除按钮） + `···` 图标按钮（`UiPopover` 下拉面板，内置：`暂停记录观看历史` `UiSwitch` + 分隔线 + `清空云端历史` 危险动作触发 `UiDialog`）。
   - **暂停横幅**：仅在 `model.shadowPaused === true` 时显示克制 1 行 `Surface-2` 提示条「已暂停记录 B 站云端观看历史」+ 行内 `恢复记录` 文本按钮；未暂停时 **0 DOM**。
   - **全类型卡片展示**：
     - `archive`：复用现有 `VideoTile`（含底部 2px 进度条、`看到 mm:ss` / `已看完`）；
     - `pgc`：复用 `VideoTile`，副行显示 `showTitle || badge` + 进度状态，右菜单支持「删除云端历史」；
     - `live`：复用 `VideoTile`（不渲染视频进度条），副行使用 `--live` 小圆点展示 `直播中` 或静默 `未开播` + 主播名 + 观看时间，右菜单支持「删除云端历史」（隐藏视频专属菜单如"加入播放队列"/"稍后再看"——对 `live` 项仅渲染轻量化卡片或传递只含删除的菜单回调，严禁误把直播间塞进视频播放队列！）。
   - **严守 CSS 规则**：0 `box-sizing`、0 `v-html`、0 滚动 `backdrop-filter`、数字全加 `font-variant-numeric: tabular-nums`。

---

## 2. Pillar 2：搜索「直播」（`live_room`）+ 直播广场官方主分区浏览

### 2.1 Rust 领域模型（`native/core/src/domain/catalog.rs`）

```rust
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SearchLiveRoomItem {
    pub room_id: u64,
    pub uid: String,
    pub title: String,
    pub uname: String,
    pub avatar_url: String,
    pub cover_url: String,
    pub online: u64,
    pub cate_name: String,
    pub live_status: i32,            // 1=直播中，0=未开播
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SearchLiveRoomsPage {
    pub items: Vec<SearchLiveRoomItem>,
    pub page: u32,
    pub total: u64,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LiveParentArea {
    pub id: u32,
    pub name: String,
}
```

### 2.2 Rust B 站客户端实现（`native/core/src/infrastructure/bilibili.rs`）

1. **`search_live_rooms(&self, keyword: &str, page: u32) -> Result<SearchLiveRoomsPage, BilibiliError>`**
   - 确保 `buvid3` 已初始化（`ensure_search_cookies` / `ensure_wbi_keys`），请求头携带 `Referer: https://search.bilibili.com/`。
   - **两级 Anti-Bot 策略（复刻 Sprint 16 `search_pgc` 实测成功方案）**：
     - Step 1：先请求 WBI `/x/web-interface/wbi/search/type?search_type=live_room&keyword=...&page={page}&page_size=20`。
     - Step 2：若返回 `v_voucher` 非空、`-412`/`-352` 或 `result` 为空，自动 fallback 到非 WBI `/x/web-interface/search/type?search_type=live_room&keyword=...&page={page}&page_size=20`。
   - **双结构响应解析**：
     - `data.result` 反序列化为 `Option<serde_json::Value>`：
       - 若为 `Value::Array(arr)` → 直接解析数组元素；
       - 若为 `Value::Object(map)` → 取 `map.get("live_room").and_then(Value::as_array)`；
       - 其他 / `null` → 视为空数组。
   - **安全清洗与 URL 规范化（Critical）**：
     - `title = clean_search_html(&raw.title)`；
     - `uname = clean_search_html(&raw.uname)`；
     - `cate_name = clean_search_html(&raw.cate_name)`（实测 B 站会在 `cate_name` 中插入 `<em class="keyword">`！）；
     - `cover_url = normalize_image_url(non_empty(&raw.user_cover).or(non_empty(&raw.cover)))`；
     - `avatar_url = normalize_image_url(&raw.uface)`；
     - `host.rs` 层统一通过 `self.proxy_image(...)` 代理 `cover_url` 与 `avatar_url`，避免浏览器端 `hdslb` Referer 403！
   - `has_more = (page < num_pages) || (page * 20 < num_results && !items.is_empty())`。

2. **`live_areas(&self) -> Result<Vec<LiveParentArea>, BilibiliError>`**
   - 在 `BilibiliClient` 中新增 `live_areas_cache: Mutex<Option<(Instant, Vec<LiveParentArea>)>>`（TTL = **30 分钟**）。
   - 缓存未命中时请求 `GET https://api.live.bilibili.com/xlive/web-interface/v1/index/getWebAreaList?source_id=2`（`Referer: https://live.bilibili.com/`）。
   - 解析 `data.data[]` 中每个对象的 `id: u32` 与 `name: String`（跳过 `id == 0` 或 `name.is_empty()`），保留官方返回顺序，写入缓存并返回。

3. **`live_popular_by_area(&self, page: u32, parent_area_id: u32) -> Result<LiveRoomsPage, BilibiliError>`**
   - 请求 `GET https://api.live.bilibili.com/room/v3/area/getRoomList?platform=web&parent_area_id={parent_area_id}&area_id=0&page={page.max(1)}&page_size=20&sort_type=online`（`Referer: https://live.bilibili.com/`）。
   - **严格诚实防退化约束（Q2 铁律）**：
     - 当 `parent_area_id == 0`（全部推荐）时：保留原有对 `getMoreRecList` 的 fallback；
     - **当 `parent_area_id > 0`（指定主分区）时：严禁 fallback 到 `getMoreRecList`（全站混排）！** 若 `getRoomList` 报错直接返回 `Err(...)`，空列表则诚实返回空。
   - 保留原 `live_popular(page)` 委托 `live_popular_by_area(page, 0)`。

### 2.3 Host RPC 与 Contracts

| RPC 方法 | 请求 Payload | 响应 DTO |
| :--- | :--- | :--- |
| `search.live` | `{ keyword: string; page?: number }` | `{ items: SearchLiveRoomDto[]; page: number; total: number; hasMore: boolean }` |
| `live.areas` | `{}` | `{ items: LiveParentAreaDto[] }` |
| `live.popular` | `{ page?: number; parentAreaId?: number }`（`parentAreaId` 默认 `0`） | `LiveRoomsPageDto`（既有结构不变） |

### 2.4 前端架构（Wave 2 — Web-2：`stores/catalog.ts`, `commandRegistry.ts`, `pages/search/**`, `pages/live/**`）

1. **搜索「直播」第 5 个 Tab**：
   - `stores/catalog.ts`：新增独立 `liveSearch` 状态桶（`keyword`, `items: SearchLiveRoomItem[]`, `page`, `total`, `hasMore`, `status`, `errorCode`, `canRetry`）及 `beginLiveSearch` / `completeLiveSearch` / `failLiveSearch` / `clearLiveSearch` actions。
   - `pages/search/index.vue` & `useSearchPage.ts`：
     - `parseSearchTabQuery` 支持 `live`；
     - `setActiveTab(live)` 触发 `runLiveSearch(query, 1)`，带独立 `liveSearchToken` 防止切换 Tab/关键词竞态；
     - 黑名单过滤：同时接入 `blocklist.isUpBlocked(item.uid)` 与 `blocklist.isTextBlocked(item.title)`，过滤空页时保留无限滚动哨兵逻辑；
     - 点击直播间卡片 → `/live/${roomId}`；点击主播名 → `/space/${uid}`。
   - **`SearchLiveCard.vue`（NEW）**：
     - `16:9` 纯净摄影封面（零文字角标压图），下方标题（最多 2 行，无 `v-html`）、主播按钮 + 分区名 + 单行状态与人数（`--live` 实心圆点 `直播中` / muted `未开播` + `tabular-nums` 在线人数），整卡样式与 `LivePageView.vue` 视觉完全统一。
   - **`SearchPageView.vue`**：
     - `SEARCH_TABS` 扩展为 5 项：`视频 (video)` | `番剧 (bangumi)` | `影视 (ft)` | `直播 (live)` | `UP 主 (user)`；
     - **`320px` 防溢流专项设计**：`.search-tabs` 容器设置 `max-width: 100%; overflow-x: auto; scrollbar-width: none;` + `flex-shrink: 0` + `@media (max-width: 420px)` 紧凑水平 padding（`0.55rem`）与字号（`0.8125rem`），确保 5 个 Tab 在 `320px` 屏幕下单行完整呈现或丝滑横滑且页面零横向滚动条！
   - **`commandRegistry.ts`**：在非空查询快捷搜索列表中紧随 `search:video` / `search:user` 新增 `search:live`（「搜索直播：「`${trimmed}`」」，路由 `{ path: /search, query: { q: trimmed, tab: live } }`）。

2. **直播广场官方主分区浏览（`pages/live/**`）**：
   - **`useLivePage.ts`**：
     - 维护 `areas: Ref<LiveParentArea[]>`、`areasLoaded: Ref<boolean>`、`activeAreaId: Ref<number>`（默认 `0` = 全部），以及按 `areaId` 索引的独立缓存表 `areaCache: Record<number, { rooms, page, hasMore, status, error }>`（上限保留 16 个分区）；
     - 首次进入 `popular` Tab 时并发拉取 `services.live.areas()`（静默降级：若拉取失败仅隐藏分区条，不影响 `全部` 推荐正常加载）与 `services.live.popular({ page: 1, parentAreaId: activeAreaId })`；
     - 切换分区 `selectArea(areaId)`：若命中该分区缓存则立即切换显示（0 闪烁），否则发起真实请求；自增 `popularRequestVersion` 严格隔离快切竞态；下拉刷新仅刷新当前 `activeAreaId`；无限滚动仅加载当前 `activeAreaId` 的 `page + 1`。
   - **`LivePageView.vue`**：
     - 仅当 `model.activeTab === popular && model.areas.length > 0` 时，在 `EditorialTabs` 下方渲染单行横向可滚胶囊条（首项固定 `{ id: 0, name: 全部 }` + 官方分区列表），容器标注 **`data-no-pull-refresh`** 防止移动端横滑误触下拉刷新；
     - 切至 `followed` Tab 时分区条 **`v-if` 彻底不渲染（0 DOM）**；
     - 胶囊样式：`Surface-2` 底色、`border-radius: 999px`、激活态软反色 `background: var(--text); color: var(--bg)`，触控高度 `>= 36px`（移动端 `>= 40px`）。

---

## 3. Pillar 3：UP 空间「关注 / 粉丝」真实关系抽屉与「我的关注」服务端搜索

### 3.1 Rust 领域模型（`native/core/src/domain/catalog.rs`）

```rust
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpaceRelationUser {
    pub mid: String,
    pub name: String,
    pub avatar_url: String,
    pub sign: String,
    pub following: bool,             // attribute == 2 || attribute == 6
    pub mutual: bool,                // attribute == 6
    pub mtime: u64,                  // 关注时间戳（秒）
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpaceRelationsPage {
    pub items: Vec<SpaceRelationUser>,
    pub page: u32,
    pub total: u64,
    pub has_more: bool,
    #[serde(default)]
    pub privacy_hidden: bool,        // code == 22115（用户隐藏关注/粉丝列表）
    #[serde(default)]
    pub limited_by_privacy: bool,    // code == 22007（他人列表仅展示前 5 页）
}
```

### 3.2 Rust B 站客户端实现（`native/core/src/infrastructure/bilibili.rs`）

1. **`space_followings(&self, mid: &str, page: u32, page_size: u32, keyword: Option<&str>) -> Result<SpaceRelationsPage, BilibiliError>`**
   - 校验 `mid` 为非空纯数字；`pn = page.max(1)`，`ps = page_size.clamp(1, 50)`（默认 20）。
   - 请求头携带 `Referer: https://space.bilibili.com/{mid}/fans/follow`。
   - **路由分支**：
     - 当 `keyword.map(str::trim).filter(|s| !s.is_empty())` 有值时：
       - 要求已登录（否则 `NotAuthenticated`）；
       - 请求 `GET https://api.bilibili.com/x/relation/followings/search?vmid={mid}&name={kw}&pn={pn}&ps={ps}`（注意参数名为 **`name`**！）。
     - 当 `keyword` 为空时：
       - 请求 `GET https://api.bilibili.com/x/relation/followings?vmid={mid}&pn={pn}&ps={ps}&order=desc&order_type=`。
   - **错误码精准映射**：
     - `code == 22115` → 返回 `Ok(SpaceRelationsPage { items: vec![], page: pn, total: 0, has_more: false, privacy_hidden: true, limited_by_privacy: false })`；
     - `code == 22007` → 返回 `Ok(SpaceRelationsPage { items: vec![], page: pn, total: 0, has_more: false, privacy_hidden: false, limited_by_privacy: true })`；
     - `code == -101`（或未登录态下 `code == -352`）→ 返回 `Err(BilibiliError::NotAuthenticated)`；
     - 其他非 0 → `Err(BilibiliError::Api { code, message })`。
   - **数据映射**：
     - 读取 `data.list[]`（每项 `mid`, `uname`, `face`, `sign`, `attribute`, `mtime`）与 `data.total`；
     - `following = matches!(attribute, 2 | 6)`，`mutual = attribute == 6`；
     - `avatar_url = normalize_image_url(&raw.face)`（`host.rs` 层走 `proxy_image`）；
     - `has_more = !items.is_empty() && ((pn as u64) * (ps as u64) < total || (total == 0 && items.len() >= ps as usize))`（当 `items.is_empty()` 时强制 `has_more = false` 防死循环）。

2. **`space_followers(&self, mid: &str, page: u32, page_size: u32) -> Result<SpaceRelationsPage, BilibiliError>`**
   - 校验 `mid` 为非空纯数字；`pn = page.max(1)`，`ps = page_size.clamp(1, 50)`。
   - 请求 `GET https://api.bilibili.com/x/relation/followers?vmid={mid}&pn={pn}&ps={ps}`（`Referer: https://space.bilibili.com/{mid}/fans/fans`）。
   - 复用与 `space_followings` 完全一致的 `22115` / `22007` / `-101` / 游客 `-352` 映射与列表解析逻辑。

3. **`host.rs` 兜底错误映射**：
   - `BilibiliError::Api { code: 22115, .. }` → `("RELATION_PRIVACY_RESTRICTED", "permission", false, None)`。

### 3.3 Host RPC 与 Contracts

| RPC 方法 | 请求 Payload | 响应 DTO |
| :--- | :--- | :--- |
| `space.followings` | `{ mid: string; page?: number; pageSize?: number; keyword?: string }` | `SpaceRelationsPageDto` |
| `space.followers` | `{ mid: string; page?: number; pageSize?: number }` | `SpaceRelationsPageDto` |

### 3.4 前端架构（Wave 2 — Web-3：`pages/space/**`）

1. **`SpacePageView.vue`（零视觉膨胀入口）**：
   - 将现有 `stats-inline`（L200-206）升级为：
     - `<button type="button" class="stat-trigger" data-testid="space-followers-trigger" @click="emit(openRelations, followers)">粉丝 {{ model.profile.fansLabel }}</button>`
     - `<span aria-hidden="true">·</span>`
     - `<button type="button" class="stat-trigger" data-testid="space-followings-trigger" @click="emit(openRelations, followings)">关注 {{ model.profile.followingCountLabel }}</button>`
     - `<span aria-hidden="true">·</span>`
     - `<span>获赞 {{ model.profile.likeNumLabel }}</span>`（保持纯文本，不做成伪按钮）。
   - `.stat-trigger` 采用无背景无边框极简样式，hover 显示克制下划线，通过负 margin + padding 在触屏上提供充足点击热区而不撑高行距。

2. **`useSpaceRelations.ts`（NEW — 独立状态与请求编排 Hook）**：
   - 接收参数：`{ services, mid, isSelf, onSelfFollowingDelta }`（当在本人空间抽屉中关注/取关成功时，通过 `onSelfFollowingDelta(+1 | -1)` 同步更新 `useSpacePage` 中 `profile.followingCount`，无需重新整页拉取 `space.profile`！）。
   - **独立分桶 + 竞态隔离**：`followings` 与 `followers` 各自维护分页状态与 `requestVersion`；切 `mid`（导航到另一个 UP 主空间）或关闭重开且换人时彻底清空状态。
   - **本人关注服务端搜索**：
     - 仅当 `isSelf.value && activeTab.value === followings` 时允许发起带 `keyword` 的 `space.followings`；
     - `350ms` debounce + 回车立即查询，清理定时器于 `onBeforeUnmount` / `close()` / 切 Tab；
     - **严禁前端内存过滤**。
   - **行内关注 / 取关 + 手滑一键撤回**：
     - `toggleUserFollow(userMid)` 复用 `services.user.follow` / `services.user.unfollow`；
     - 乐观翻转 `item.following`（取关时同时清除 `item.mutual = false`，重新关注时暂设 `following = true`），**绝不把该行从当前列表删除**，方便用户误点时 1 键点回；
     - 失败时精准回滚 `following` 与 `mutual` 原值并展示行内/顶部克制错误提示（未登录时显示 `去登录`）；
     - 成功时若 `isSelf.value === true`，触发 `onSelfFollowingDelta(nextFollowing ? +1 : -1)` 实时更新空间头部「关注 N」计数。
   - **隐藏自己按钮**：当前登录用户的 `authStore.session?.mid === item.mid` 时，不渲染该行的关注按钮。

3. **`SpaceRelationsDrawer.vue`（NEW — 复用 `UiDrawer`，严守零重复标题）**：
   - 直接复用 `@/components/ui` 中的 `UiDrawer`（桌面/Pad 右侧抽屉，Phone `< 600px` 自动呈现底部 `82dvh` Bottom Sheet 并遵循 `safe-area-inset-bottom`）。
   - 抽屉标题通过 `UiDrawer` 的 `:title` prop 传入：`isSelf ? 我的关注与粉丝 : `${profileName}的社交关系`` — **内部绝不再渲染第二个 `<h2>`/`<h3>` 标题！**
   - 内部顶部：
     - 无边框 `EditorialTabs` 二态切换：`关注` (`followings`) | `粉丝` (`followers`)；
     - **条件搜索栏（严格 `v-if="isSelf && activeTab === followings"`）**：`Surface-2` 圆角 `10px` 搜索框 `搜索已关注的 UP 主…`，切至「粉丝」或查看他人空间时 **0 DOM**。
   - 列表项设计：
     - 圆形头像（`36px`，带首字占位防裂图）+ 单行昵称 + 单行省略 muted 签名（最多 1 行）+ 右侧紧凑胶囊按钮（`互相关注` / `已关注` / `关注`，`>= 36px` 触控高度）；
     - 点击头像或昵称区域：先调用 `emit(close)` 干净关闭抽屉，再调用 `router.push(/space/ + item.mid)` 导航，防止抽屉残留遮罩或焦锁泄漏。
   - 底部状态与无限滚动：
     - 挂载 `useInfiniteScroll`（基于抽屉内部滚动容器 `scrollContainerRef` 或哨兵元素）+ `UiSpinner`；
     - 清晰克制状态覆盖：`privacyHidden`（「该用户已设置隐私，无法查看」）、`requiresLogin`（「登录后查看关注与粉丝列表」+ `去登录`）、`limitedByPrivacy` 底部静音脚注（「受 B 站隐私策略限制，仅展示前 5 页」）、空结果、搜索无结果、网络错误 + `重试`。
   - **零 `backdrop-filter`、零 `box-sizing`、零 `v-html`**。

---

## 4. 100% 互斥并行文件所有权矩阵（Zero-Collision Ownership Plan）

### Wave 1：Rust Core + Host + Contracts + Web 类型/服务/Mock（串行前置，1 名 `kubuntu-rust-engineer`）

| 所有权文件 | 变更摘要 |
| :--- | :--- |
| `native/core/src/domain/catalog.rs` | 扩展 `CloudHistoryItem` / `CloudHistoryPage`；新增 `CloudHistorySearchPage`、`SearchLiveRoomItem`、`SearchLiveRoomsPage`、`LiveParentArea`、`SpaceRelationUser`、`SpaceRelationsPage` |
| `native/core/src/infrastructure/bilibili.rs` | 新增 `cloud_history_list_filtered`, `cloud_history_search`, `cloud_history_remove_kid`, `cloud_history_clear`, `cloud_history_shadow_get`, `cloud_history_shadow_set`, `search_live_rooms`, `live_areas`（30m 缓存）, `live_popular_by_area`, `space_followings`, `space_followers` |
| `native/core/tests/bilibili_adapter.rs` | 覆盖全部 3 个 Pillar 的 HTTP Mock 单元测试（含 `pgc`/`live` 历史与游标续链、`live_room` 数组+对象双格式+`v_voucher`+`<em>` 清洗、`parent_area_id > 0` 禁止 fallback、`22115`/`22007`/`name` 参数验证） |
| `native/host/src/source.rs` | 在 `MediaSource` trait 上以**默认实现**新增扩展方法，并在 `BilibiliSource` 完整覆写（零改动 12 个历史 `sprint*_rpc.rs`） |
| `native/host/src/fixture.rs` | 为全部新接口提供真实感 `test-fixtures` 模拟数据（含 `archive`/`pgc`/`live` 云端历史、shadow 开关状态、直播搜索、官方主分区、空间关注/粉丝与隐私用户样例） |
| `native/host/src/host.rs` | 注册全部新 RPC 路由（含 `history.cloud.*` 别名）、封面/头像 `proxy_image`、`22115 -> RELATION_PRIVACY_RESTRICTED` 映射 |
| `native/host/tests/sprint17_rpc.rs` *(NEW)* | 端到端 Host RPC 集成测试（覆盖全部新 RPC、鉴权 `-101`、隐私码 `22115`、`kid` 格式校验） |
| `packages/contracts/src/app-methods.ts` | 新增所有 Sprint 17 DTO 与 RPC 方法签名（向后兼容旧字段） |
| `apps/web/src/types/app.ts` | 扩展 `SearchTab = video \| bangumi \| ft \| live \| user`；新增 `SearchLiveRoomItem`, `SearchLiveRoomsPage` |
| `apps/web/src/types/history.ts` | 新增 `CloudHistoryBusiness`, `CloudHistoryFilterType`, `CloudHistorySearchPageModel`, `CloudHistoryShadowResult`；扩展 `CloudHistoryItem` / `CloudHistoryPageModel` |
| `apps/web/src/types/live.ts` | 新增 `LiveParentArea` |
| `apps/web/src/types/space.ts` | 新增 `SpaceRelationTab`, `SpaceRelationUser`, `SpaceRelationsPage` |
| `apps/web/src/services/NativeServices.ts` | 封装 `history.{cloudList, cloudSearch, cloudRemove, cloudClear, cloudShadowGet, cloudShadowSet}`、`search.live`、`live.{areas, popular}`、`space.{followings, followers}` |
| `apps/web/test-support/MockNativeTransport.ts` | 为所有新 RPC 提供完整可交互前端 Mock 实现 |

> **Wave 1 退出门禁**：`cargo test --workspace` + `cargo test -p miao-native-host --features test-fixtures` + `vue-tsc --noEmit` + `npm --prefix apps/web run test` 必须全部 **100% PASS** 后再解锁 Wave 2。

---

### Wave 2：3 名并行 `kubuntu-web-engineer`（严格满足 `Web-1 ∩ Web-2 ∩ Web-3 = ∅`）

| 工程师 | 负责 Pillar | 独占文件列表（禁止越界修改任何其他文件） |
| :--- | :--- | :--- |
| **Web-1** | **Pillar 1**：云端历史全类型 + 真实搜索 + 暂停/清空 | `apps/web/src/stores/history.ts`<br>`apps/web/src/pages/history/types.ts`<br>`apps/web/src/pages/history/hooks/useCloudHistoryPage.ts`<br>`apps/web/src/pages/history/components/CloudHistoryView.vue`<br>`apps/web/src/pages/history/index.vue`<br>`apps/web/src/pages/history/__tests__/cloudHistoryUpgrade.spec.ts` *(NEW)*<br>`apps/web/src/pages/history/__tests__/historyPage.spec.ts` |
| **Web-2** | **Pillar 2**：搜索「直播」Tab + `Ctrl+K` + 直播广场官方分区 | `apps/web/src/stores/catalog.ts`<br>`apps/web/src/components/command/commandRegistry.ts`<br>`apps/web/src/pages/search/types.ts`<br>`apps/web/src/pages/search/hooks/useSearchPage.ts`<br>`apps/web/src/pages/search/components/SearchPageView.vue`<br>`apps/web/src/pages/search/components/SearchLiveCard.vue` *(NEW)*<br>`apps/web/src/pages/search/index.vue`<br>`apps/web/src/pages/search/__tests__/searchLiveAndAreas.spec.ts` *(NEW)*<br>`apps/web/src/pages/search/__tests__/searchEnhanced.spec.ts`<br>`apps/web/src/pages/search/__tests__/searchPgcAndShortLink.spec.ts`<br>`apps/web/src/pages/live/hooks/useLivePage.ts`<br>`apps/web/src/pages/live/components/LivePageView.vue`<br>`apps/web/src/pages/live/index.vue`<br>`apps/web/src/pages/live/__tests__/livePages.spec.ts` |
| **Web-3** | **Pillar 3**：UP 空间「关注/粉丝」抽屉 + 本人关注服务端搜索 | `apps/web/src/pages/space/types.ts`<br>`apps/web/src/pages/space/hooks/useSpacePage.ts`<br>`apps/web/src/pages/space/hooks/useSpaceRelations.ts` *(NEW)*<br>`apps/web/src/pages/space/components/SpacePageView.vue`<br>`apps/web/src/pages/space/components/SpaceRelationsDrawer.vue` *(NEW)*<br>`apps/web/src/pages/space/index.vue`<br>`apps/web/src/pages/space/__tests__/spaceRelations.spec.ts` *(NEW)*<br>`apps/web/src/pages/space/__tests__/spacePage.spec.ts` |

**互斥性校验**：
- `Web-1 ∩ Web-2 = ∅`
- `Web-1 ∩ Web-3 = ∅`
- `Web-2 ∩ Web-3 = ∅`
- 所有共享契约与类型均已在 Wave 1 冻结落盘，Wave 2 三路开发零合并冲突。

---

## 5. 架构合规与合入检查清单（Merge Gate）

1. **Rust 安全与规范**：
   - `native/core` 保持 `#![forbid(unsafe_code)]`，0 `unwrap()` 在外部 JSON 解析路径，0 日志打印 Cookie / CSRF；
   - `cargo test --workspace` 与 `cargo test -p miao-native-host --features test-fixtures` 全部绿灯、0 警告。
2. **静态架构与 UI 规则门禁**：
   - `npm --prefix apps/web run check:architecture`（0 相对路径导入、0 Store 导入 Service/Contract、0 非法直接 Web I/O）；
   - `npm --prefix apps/web run check:ui-rules`（0 `box-sizing`、0 `v-html`、0 滚动区 `backdrop-filter`）；
   - `npm --prefix apps/web run typecheck`（`vue-tsc --noEmit` 0 错误）；
   - `npm --prefix apps/web run test` & `npm --prefix apps/web run build` 全绿。
3. **资源生命周期与性能零退化**：
   - `useCloudHistoryPage` 与 `useSpaceRelations` 的 debounce 定时器在 `onDeactivated` / `onBeforeUnmount` / 关闭抽屉时必须彻底 `clearTimeout`；
   - `SpaceRelationsDrawer` 关闭并导航至 `/space/:targetMid` 时先关抽屉再跳转，确保无残留 `IntersectionObserver` / 焦点陷阱 / 滚动锁定；
   - `tool/perf-audit.mjs` 全 12 组合 `EXIT_CODE: 0`（`rAF p99 <= 20ms`，`0` LongTasks `> 50ms`，50 次路由切换堆增长 `<= 15%`）。
4. **真机与三端视觉**：
   - `320px` 手机验证搜索 5 Tab、云端历史 4 类型 + 搜索栏、空间关系 Bottom Sheet 零溢流且无重复标题；
   - Xiaomi Pad 5 Pro 真机完成全链路实测（注意：严禁清空真机用户云端历史，暂停开关测试后恢复用户原状态）。
