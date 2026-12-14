# Sprint 21 技术架构规格书 — 跨端云端播放进度真续播、追番追剧官方状态管理、B 站关注分组与特别关注

- **文档版本**：v1.0
- **对应 PRD**：`docs/product/sprint-21-prd.md`
- **工作分支**：`sprint/21-bili-experience`（基于 `main` `add8591`）
- **适用纪律**：`docs/sprints/product-principles.md`（Laws 1–6）、`docs/design/ui-craft-skill.md`（Design System v3.0）、`#![forbid(unsafe_code)]`、`check:architecture`（含零裸异常泄漏检查）、`check:ui-rules`
- **防御反序列化铁律**：所有新增与扩展的外部 B 站 Raw Struct 全量使用既有宽松反序列化器（`deserialize_string_or_u64` / `deserialize_u64_lenient` / `deserialize_i64_lenient` / `deserialize_i32_lenient` / `deserialize_opt_u64_lenient` / `deserialize_null_default`），零脆性裸字段。

---

## 0. 真实 B 站实网探针与第一方生产 JS 核验矩阵（Live Probe & First-Party JS Verification）

设计前已在 `kubuntu` 完成全部 3 大支柱涉及的只读实网探针与 `space.bilibili.com` 生产包（`index-1a3d92b0.js`）核验（全程零账号写操作），锁定 6 个关键线上事实：

| # | 实测目标 | 实测端点 / 生产 JS 来源 | 实测结果与关键排坑发现 | 强制工程对策 |
| :-: | :--- | :--- | :--- | :--- |
| **1** | UGC 云端续播 (`/x/player/wbi/v2`) & 缓存协同 | `GET /x/player/wbi/v2?bvid=BV1xx411c7mD&cid=62131`<br>`bilibili.rs:3960-4081` (`player_v2_cache`) | 实测 `data` 直接包含 `last_play_time: int`（**单位：毫秒 ms**，`<= 0` 或 `-1000` 表示未看/已看完）与 `last_play_cid: int`（整数/可能字符串）；且 `bilibili.rs` 已有 `player_v2_cache`（32 条、5 分钟 TTL、按 `(cid, is_authenticated)` 索引）缓存 `/x/player/wbi/v2`！ | ① 扩展 `PlayerV2Data` 解析 `last_play_time`（`deserialize_i64_lenient`）与 `last_play_cid`（`deserialize_u64_lenient`），升级 `player_v2_cache` 缓存条目同时保存字幕/章节与 `VideoCloudProgress`，**0 重复 HTTP RTT**；<br>② `report_heartbeat` 成功后立刻从 `player_v2_cache` 驱逐 `(cid, true)`，杜绝回页读到旧进度；<br>③ 游客态短路直接返回 `None`（0 额外网络请求）。 |
| **2** | PGC 云端续播与状态 (`/pgc/view/web/season`) | `bilibili.rs:10712-10723` (`RawPgcUserStatus` / `RawPgcProgress`) | 现行 `RawPgcUserStatus` 仅解析 `follow`、`RawPgcProgress` 仅解析 `last_ep_id`，丢弃了 `progress.last_time`（**单位：秒 s**，`-1` 为已看完哨兵）与 `user_status.follow_status`（`1` 想看 / `2` 在看 / `3` 看过）。<br>**防串集陷阱**：`progress.last_time` 仅属于 `progress.last_ep_id`，若用户显式打开其他集 `ep_id != last_ep_id` 绝不可误用！ | ① `RawPgcProgress` 新增 `last_time`（`deserialize_i64_lenient`），在 `PgcMeta` 暴露 `last_time_ms: Option<u64>`（`> 0` 时 `sec * 1000`）与 `last_finished: bool`（`last_time < 0`）；<br>② `RawPgcUserStatus` 新增 `follow_status`（`deserialize_u64_lenient`），在 `PgcMeta` 暴露 `follow_status: Option<u8>`（仅保留 `1 \| 2 \| 3`）；<br>③ 前端仅在 `detail.pgc.lastEpId === detail.pgc.epId && !detail.pgc.lastFinished` 时采纳 `lastTimeMs`。 |
| **3** | 追番追剧状态筛选 (`/x/space/bangumi/follow/list`) | 实网测 `vmid=12515683&type=1&follow_status={0\|1\|2\|3}` | **100% 实测真服务端筛选**：<br>`follow_status=0` → `total=94`；<br>`follow_status=1`（想看）→ `total=0`；<br>`follow_status=2`（在看）→ `total=93`（全 `follow_status: 2`）；<br>`follow_status=3`（看过）→ `total=1`（`follow_status: 3`）；`93 + 1 + 0 == 94` 严丝合缝！ | `pgc_follow_list_filtered` 校验 `follow_status ∈ 0..=3`（透传查询参数 `follow_status`）；`RawPgcFollowItem` 增补 `follow_status`（`deserialize_u64_lenient`）并透传至前端卡片；`pgcFollowStore` 按 `${followType}:${followStatus}` 分桶缓存与按桶标脏。 |
| **4** | 追番追剧状态更新 (`POST /pgc/web/follow/status/update`) | 第一方 `index-1a3d92b0.js` (`SIe`) + 游客 POST 探针 | **高危鉴权坑点实锤**：游客 POST `/pgc/web/follow/status/update` 返回 HTTP 200 **`{"code":-401,"message":"未授权"}`**（不是 `-101`！）；第一方 JS 参数为 `season_id`、`status`（`1 \| 2 \| 3`）、`csrf`（`Referer: https://www.bilibili.com/bangumi/play/ss{season_id}`）。 | Rust `pgc_follow_status_update` 校验登录态 + `status ∈ 1..=3`，发送表单 `season_id`, `status`, `csrf`，并将响应码 **`-101 \| -401`** 统一映射为 `BilibiliError::NotAuthenticated`！ |
| **5** | 关注分组与特别关注全套 7 接口 (`/x/relation/tag*`) | 第一方 `index-1a3d92b0.js` (`W6e`/`Y6e`/`X6e`/`J6e`/`Q6e`/`rIe`) + 7 路游客探针 | 全部 7 个端点实测 HTTP 200 `{"code":-101,"message":"账号未登录"}`（0 个 404），第一方生产 JS 100% 实锤精确参数：<br>• `GET /x/relation/tags`：返回 `[{ tagid: i64, name, count, tip }]`（`-10` 特别关注、`0` 默认分组）；<br>• `GET /x/relation/tag`：查询 `tagid`, `pn`, `ps`, `mid`；<br>• `GET /x/relation/tag/user?fid={fid}`：返回 `data: { "<tagid>": "<name>" }` Map（空/null 时归属默认分组）；<br>• `POST /x/relation/tags/addUsers`：`fids={csv}&tagids={csv}&csrf={csrf}`（空 `tagids` 归一化为 `0`）；<br>• `POST /x/relation/tag/create`：**`tag={name}&csrf={csrf}`**（返回 `{ tagid }`）；<br>• `POST /x/relation/tag/update`：**`tagid={id}&name={name}&csrf={csrf}`**；<br>• `POST /x/relation/tag/del`：**`tagid={id}&csrf={csrf}`**。 | ① `renameTag` / `deleteTag` 在 Rust 侧硬拒绝 `tag_id <= 0`（严密保护 `-10` 特别关注与 `0` 默认分组）；<br>② `createTag` / `renameTag` 校验 `trim` 后 `1..=16` 个 Unicode 字符；<br>③ `host.rs` `error_dto` 与 `errorMessage.ts` 全量映射 B 站分组业务码 `22101`（分组不存在）、`22102`（分组名重复）、`22103`（分组数量达上限）、`22104`（分组名不合法）、`22106`（分组名重复/无效）！ |
| **6** | `SourceAdapter` trait 零波及扩展 | `native/host/src/source.rs` | 仓库已有 16 个历史 `sprint*_rpc.rs` 手写 `impl SourceAdapter`。 | 全部 Sprint 21 新增/扩展方法在 `SourceAdapter` trait 上提供默认实现，仅在 `BilibiliSource` / `FixtureMediaSource` / `sprint21_rpc.rs` 覆写，**0 改动历史 16 个测试文件**。 |

---

## 1. Pillar 1：跨端 B 站云端播放进度全入口真续播闭环

### 1.1 Rust 领域模型、缓存与客户端（`catalog.rs`, `bilibili.rs`, `host.rs`）

1. **新增 `VideoCloudProgress` & 扩展 `PgcMeta`（`native/core/src/domain/catalog.rs`，全部新字段 `#[serde(default)]`）**：
   ```rust
   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct VideoCloudProgress {
       #[serde(default)]
       pub position_ms: u64,
       #[serde(default)]
       pub cid: Option<u64>,
       #[serde(default)]
       pub finished: bool,
   }
   ```
   在 `PgcMeta` 增补：
   - `#[serde(default)] pub last_time_ms: Option<u64>`（由 `RawPgcProgress.last_time > 0` × `1000` 得到；`<= 0` 为 `None`）
   - `#[serde(default)] pub last_finished: bool`（`RawPgcProgress.last_time < 0`）
   - `#[serde(default)] pub follow_status: Option<u8>`（Pillar 2 复用：`1` 想看 / `2` 在看 / `3` 看过）

2. **升级 `PlayerV2Data` 与 `player_v2_cache`（`bilibili.rs`）**：
   - `PlayerV2Data` 增补：
     - `#[serde(default, deserialize_with = "deserialize_i64_lenient")] last_play_time: i64`
     - `#[serde(default, deserialize_with = "deserialize_u64_lenient")] last_play_cid: u64`
   - `PlayerV2CacheEntry` 同时缓存 `subtitles: SubtitleTracksPage` 与 `cloud_progress: Option<VideoCloudProgress>`（解析规则：`last_play_time < 0 => Some(VideoCloudProgress { position_ms: 0, cid: (last_play_cid > 0).then_some(last_play_cid), finished: true })`；`last_play_time > 0 => Some(VideoCloudProgress { position_ms: last_play_time as u64, cid: (last_play_cid > 0).then_some(last_play_cid), finished: false })`；`== 0 => None`）。
   - 新增 **`video_cloud_progress(&self, bvid: Option<&str>, aid: Option<u64>, cid: u64) -> Result<Option<VideoCloudProgress>, BilibiliError>`**：
     - 未登录直接 `return Ok(None)`（零额外请求）；
     - 复用内部 `fetch_player_v2_cached(bvid, aid, cid)`，与 `subtitle_tracks` / `video_chapters` 共享同一缓存，避免重复 RTT！
   - **`report_heartbeat`（`bilibili.rs:6076`）缓存失效**：
     - 上报 `response.check_ok()?` 成功后，立刻从 `self.player_v2_cache` 移除 `(cid, true)`（及关联旧条目），确保用户稍后回访拿到最新云端进度而非旧缓存！

3. **Host RPC 与 Contracts**：

| RPC 方法 | 请求 Payload | 响应 DTO |
| :--- | :--- | :--- |
| `video.cloudProgress` *(NEW)* | `{ videoId?: string; bvid?: string; aid?: number; cid?: number; partId?: string }` | `{ progress: { positionMs: number; cid: number \| null; finished: boolean } \| null }` |
| `video.getDetail` *(兼容扩展)* | 不变 | `pgc` 增补 `lastTimeMs?: number \| null`, `lastFinished?: boolean`, `followStatus?: 1 \| 2 \| 3 \| null` |

### 1.2 前端全入口续播仲裁与无感降级（Wave 2 — Web-1）

1. **「稍后再看」接入 `CloudResumeHint`（`apps/web/src/pages/favorites/hooks/useWatchLaterPage.ts`）**：
   - 在 `openVideo(item)` 中，若 `!item.finished && item.progressMs > 5_000 && (item.durationMs === 0 || item.progressMs < item.durationMs - 5_000)`，立即调用 `historyStore.setCloudResumeHint(item.videoId, { partId: item.partId ?? null, positionMs: item.progressMs })` 后跳转，与 `useCloudHistoryPage.ts` 体验完全统一。
2. **统一续播仲裁引擎（`apps/web/src/pages/video-detail/hooks/useVideoDetailPage.ts`）**：
   - **绝对不打断守卫**：若当前 `playerStore.session?.videoId === videoId`（从 MiniPlayerBar / 后台播放返回同视频），直接跳过续播仲裁！
   - **严格优先级链**：
     1. **显式深链**：`?t=<sec>` / `?p=<part>` / 路由显式 `?part=` → 最高优先，绝不被云端进度覆盖；
     2. **`historyStore.cloudResumeHints[videoId]`**（刚从「云端历史」或「稍后再看」带入的实时进度）；
     3. **本地 SQLite 历史 vs B 站云端实时进度仲裁**：
        - **PGC 剧集**：零额外请求，直接读 `detail.pgc`；**仅当 `detail.pgc.lastEpId === detail.pgc.epId && !detail.pgc.lastFinished`** 时取 `detail.pgc.lastTimeMs`；
        - **UGC 视频**：仅当 `authStore.status === 'authenticated' && settingsStore.syncCloudHistory && (settingsStore.settings.resumePlayback || settingsStore.showResumePrompt)` 时，并发发起 `services.catalog.cloudProgress(...)` 并使用 **`Promise.race` 1500ms 短超时**（超期或失败静默降级为 `null`，**0 阻塞视频首帧起播！**）；
        - **有效窗口校验**：`posMs > 5_000 && (targetDurationMs === 0 || posMs < targetDurationMs - 5_000) && !finished`；
        - **合并仲裁规则**：
          - 本地无该视频记录 → 直接采用云端进度；若 UGC 云端 `cid` 匹配到 `detail.parts` 中某分 P（含非 P1），同时将起播目标切至该 `partId`；
          - 本地已有记录 → 仅当本地 `positionMs <= 5_000`，或云端分 P 不同 / 云端进度显著领先（`> localPosMs + 10_000`）且本地记录 `watchedAt` 非近 60 秒内刚写入（防本地刚拖进度条后被延迟心跳反覆盖！）时采用云端，否则采用本地。
   - **克制 UI 反馈（`VideoDetailView.vue` & `index.vue`）**：
     - `resumePlayback === true` 且采用云端进度起播时：通过既有轻提示展示 3 秒自动淡出文案（单 P：`已从云端进度 mm:ss 继续播放`；切分 P：`已切至 P{n} 并从 mm:ss 继续播放`），`onBeforeUnmount` / `onDeactivated` 清理定时器；
     - `resumePlayback === false && showResumePrompt === true` 时：不自动跳播，既有 `.resume-banner`（「上次看到 mm:ss · 继续播放」）同样支持云端进度并可一键跳转至目标分 P + 时间点。

---

## 2. Pillar 2：追番追剧官方「想看 / 在看 / 看过」状态管理与服务端筛选

### 2.1 Rust 后端与 Host RPC（`catalog.rs`, `bilibili.rs`, `source.rs`, `fixture.rs`, `host.rs`）

1. **`PgcFollowItem` 与 `PgcFollowPage` 扩展（`catalog.rs`，均 `#[serde(default)]`）**：
   - `PgcFollowItem` 新增 `pub follow_status: u8`（`0` 未知 / `1` 想看 / `2` 在看 / `3` 看过）；
   - `PgcFollowPage` 新增 `pub follow_status: u8`（请求的筛选状态 `0 | 1 | 2 | 3`）。
2. **`BilibiliClient` 升级与新增（`bilibili.rs`）**：
   - **`pgc_follow_list_filtered(&self, vmid: &str, follow_type: u8, follow_status: u8, page: u32, page_size: u32) -> Result<PgcFollowPage, BilibiliError>`**：
     - 校验 `follow_type ∈ 1..=2`、`follow_status ∈ 0..=3`（非法值返回 `InvalidInput`）；
     - 透传查询参数 `("follow_status", follow_status.to_string())` 至 `/x/space/bangumi/follow/list`；
     - `RawPgcFollowItem` 新增 `#[serde(default, deserialize_with = "deserialize_u64_lenient")] follow_status: u64`，映射为 `(raw.follow_status as u8)`；
     - 保留旧 `pgc_follow_list` 委托 `follow_status = 0` 确保 100% 兼容。
   - **`pgc_follow_status_update(&self, season_id: u64, status: u8) -> Result<u8, BilibiliError>`**：
     - 校验 `season_id > 0`、`status ∈ 1..=3`；需要登录 + `bili_jct` CSRF；
     - `POST /pgc/web/follow/status/update`（`Referer: https://www.bilibili.com/bangumi/play/ss{season_id}`），Form：`season_id={season_id}&status={status}&csrf={csrf}`；
     - **鉴权映射**：响应 `code == -101 || code == -401` 统一映射为 `BilibiliError::NotAuthenticated`！成功返回 `Ok(status)`。
3. **Host RPC 与 Contracts**：

| RPC 方法 | 请求 Payload | 响应 DTO |
| :--- | :--- | :--- |
| `pgc.followList` *(兼容扩展)* | 增补可选 `followStatus?: 0 \| 1 \| 2 \| 3`（缺省 `0`） | `PgcFollowPageDto`（增补 `followStatus` 及项级 `followStatus`） |
| `pgc.followStatusUpdate` *(NEW)* | `{ seasonId: number; status: 1 \| 2 \| 3 }` | `{ seasonId: number; status: 1 \| 2 \| 3 }` |

### 2.2 前端状态分桶与交互闭环（Wave 2 — Web-2）

1. **`apps/web/src/stores/pgcFollow.ts`（分桶缓存升级）**：
   - 缓存桶由 `Record<PgcFollowType, PgcFollowBucket>` 升级为 `Record<PgcFollowBucketKey, PgcFollowBucket>`（键格式 `` `${followType}:${followStatus}` ``，例如 `'1:0'`, `'1:2'`, `'2:3'`），维护 `activeStatus: PgcFollowStatusFilter`（默认 `0`）；
   - 新增 actions：`markBucketStale(followType, followStatus?)`（用于改状态或详情页操作后将受影响状态桶置 `loaded = false`）、`updateItemStatus(followType, seasonId, nextStatus)`（若当前筛选为 `0` 全部则原地更新该项 `followStatus`；若当前处于特定状态筛选且 `nextStatus !== activeStatus` 则平滑移出当前列表并更新 `total`，同时返回撤销快照供失败回滚！）。
2. **`usePgcFollowPage.ts` & `PgcFollowView.vue` & `favorites/index.vue`**：
   - 在 `追番 | 追剧` 下方渲染 1 行极简无边框状态胶囊：`全部 (0)` | `想看 (1)` | `在看 (2)` | `看过 (3)`（`320px` 单行零溢出，触控高 `>= 44px`）；未登录时沿用登录门禁 `0 DOM`；
   - 卡片保持 100% 纯摄影封面无贴纸；元数据副行在「全部」视图下自然附带状态文字（如 `· 在看` / `· 想看` / `· 看过`）；
   - 单卡既有 `···` `UiPopover` 扩展为：`标记为想看` / `标记为在看` / `标记为看过`（当前态带勾且置灰禁重复点）+ 分隔线 + `取消追番 / 取消追剧`；操作中加并发锁，失败精准回滚并经 `humanizeAppError` 提示。
3. **`apps/web/src/components/video/VideoInteractBar.vue`（PGC 播放页同步闭环）**：
   - 未追番态：保持原「追番 / 追剧」一键点击直追（0 额外点击）；
   - 已追番态：按钮文案按 `localFollowStatus` 呈现 `已追番` / `在看` / `想看` / `看过`，点击展开轻量 `UiPopover`（`想看` / `在看` / `看过` 当前态带勾选 + 分隔线 + `取消追番 / 取消追剧`）；
   - 变更状态调用 `services.pgc.updateFollowStatus(seasonId, status)`，成功后调用 `pgcFollowStore.markAllStale()`（或按类型标脏），使返回「收藏 → 追番追剧」立刻看到最新分类，且**无需修改 `VideoDetailView.vue`**（`:pgc="detail.pgc ?? null"` 已透传！）。

---

## 3. Pillar 3：B 站关注分组与「特别关注」完整服务端管理

### 3.1 Rust 领域模型与客户端（`catalog.rs`, `bilibili.rs`, `source.rs`, `fixture.rs`, `host.rs`）

1. **领域模型（`native/core/src/domain/catalog.rs`）**：
   ```rust
   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct RelationTag {
       pub tag_id: i64,         // -10=特别关注, 0=默认分组, >0=自定义分组
       pub name: String,
       pub count: u64,
       pub tip: String,
       pub is_special: bool,
       pub is_default: bool,
   }
   ```
2. **`BilibiliClient` 新增 6 个服务端方法（全宽松反序列化 + 系统分组保护）**：
   - **`relation_tags(&self) -> Result<Vec<RelationTag>, BilibiliError>`**：`GET /x/relation/tags`（需登录）；按原序返回全部标签，标记 `is_special = tag_id == -10`, `is_default = tag_id == 0`。
   - **`relation_tag_members(&self, tag_id: i64, page: u32, page_size: u32) -> Result<SpaceRelationsPage, BilibiliError>`**：
     - 需登录，自动获取当前账号 `mid`（`DedeUserID` 或 `fetch_self_mid()`）；
     - `GET /x/relation/tag?mid={mid}&tagid={tag_id}&pn={pn}&ps={ps}`（`Referer: https://space.bilibili.com/{mid}/fans/follow`）；
     - 响应 `data` 为用户数组 `Vec<RawSpaceRelationUser>`（注意 `/x/relation/tag` 返回 `data: [...]` 数组而非 `{ list, total }` 对象！），直接复用 `map_space_relation_user` 返回与 `space_followings` 100% 同构的 `SpaceRelationsPage`（`has_more = items.len() >= ps`），并对头像执行 `proxy_image`。
   - **`relation_user_tags(&self, fid: &str) -> Result<Vec<i64>, BilibiliError>`**：
     - 校验 `fid` 非空纯数字；`GET /x/relation/tag/user?fid={fid}`（需登录）；
     - 响应 `data` 为 `Option<HashMap<String, String>>`（空对象或 `null` 时返回 `vec![]`），将所有合法 `i64` key 解析排序返回。
   - **`relation_set_user_tags(&self, fid: &str, tag_ids: &[i64]) -> Result<Vec<i64>, BilibiliError>`**：
     - 校验 `fid` 纯数字 + 登录 + `csrf`；去重后若为空则归一化为 `vec![0]`（默认分组）；
     - `POST /x/relation/tags/addUsers` Form：`fids={fid}&tagids={csv}&csrf={csrf}`。
   - **`relation_create_tag(&self, name: &str) -> Result<RelationTag, BilibiliError>`**：
     - 校验 `trimmed` 长度 `1..=16` 个字符 + 登录 + `csrf`；
     - `POST /x/relation/tag/create` Form：`tag={trimmed}&csrf={csrf}`；解析 `data.tagid` 返回新 `RelationTag`。
   - **`relation_rename_tag(&self, tag_id: i64, name: &str) -> Result<(), BilibiliError>`**：
     - **硬保护**：`if tag_id <= 0 { return Err(BilibiliError::InvalidInput("系统分组不可重命名".into())); }`；
     - 校验 `1..=16` 字符；`POST /x/relation/tag/update` Form：`tagid={tag_id}&name={trimmed}&csrf={csrf}`。
   - **`relation_delete_tag(&self, tag_id: i64) -> Result<(), BilibiliError>`**：
     - **硬保护**：`if tag_id <= 0 { return Err(BilibiliError::InvalidInput("系统分组不可删除".into())); }`；
     - `POST /x/relation/tag/del` Form：`tagid={tag_id}&csrf={csrf}`。

3. **错误码统一映射（`host.rs` `error_dto` & `apps/web/src/utils/errorMessage.ts`）**：
   - `22101` → `RELATION_TAG_NOT_FOUND`：「该关注分组不存在」
   - `22102 | 22106` → `RELATION_TAG_DUPLICATE`：「分组名称已存在」
   - `22103` → `RELATION_TAG_LIMIT_EXCEEDED`：「关注分组数量已达上限」
   - `22104` → `RELATION_TAG_INVALID_NAME`：「分组名称不合法，请修改后重试」

4. **Host RPC 与 Contracts**：

| RPC 方法 | 请求 Payload | 响应 DTO |
| :--- | :--- | :--- |
| `relation.tags` | `{}` | `{ items: RelationTagDto[] }` |
| `relation.tagMembers` | `{ tagId: number; page?: number; pageSize?: number }` | `SpaceRelationsPageDto` |
| `relation.userTags` | `{ fid: string }` | `{ fid: string; tagIds: number[] }` |
| `relation.setUserTags` | `{ fid: string; tagIds: number[] }` | `{ fid: string; tagIds: number[] }` |
| `relation.createTag` | `{ name: string }` | `RelationTagDto` |
| `relation.renameTag` | `{ tagId: number; name: string }` | `{ updated: true }` |
| `relation.deleteTag` | `{ tagId: number }` | `{ deleted: true }` |

### 3.2 前端交互与严格 `0 DOM` 门控（Wave 2 — Web-3：`pages/space/**`）

1. **复用组件 `apps/web/src/pages/space/components/FollowGroupDialog.vue`（NEW）**：
   - 复用 `ModalDialog`，支持为指定 `fid` + `userName` 设置关注分组：
     - 打开时并行确保 `relation.tags()` 与 `relation.userTags(fid)` 完成加载；
     - 列表顶行清晰展示「特别关注（`tagId === -10`）」（星标图标语义）及全部自定义分组复选框（行高 `>= 44px`，默认分组 `0` 作为全取消后的隐式归属并附底部温和说明「取消全部勾选将归入默认分组」）；
     - 底部内置轻量「+ 新建分组」输入行（<= 16 字），创建成功自动勾选新分组并同步刷新分组列表；
     - 点「保存」提交 `services.relation.setUserTags({ fid, tagIds })`，成功后通知调用方刷新并提示「已设为特别关注」或「已更新关注分组」，失败经 `humanizeAppError` 提示且不丢失原选态。
2. **自己空间「关注」抽屉（`useSpaceRelations.ts` & `SpaceRelationsDrawer.vue`）**：
   - **严格 `0 DOM` 门控**：仅当 `isSelf === true && activeTab === 'followings'` 时渲染单行横向可滚分组条（`全部` + 各分组名称与轻数字计数 + 末尾 `+` 新建按钮）并懒加载 `relation.tags()`；他人空间 / 粉丝 Tab 严格 `0 DOM`、`0` 请求；
   - **切换分组**：选中某 `tagId` 时调用真实 `services.relation.tagMembers({ tagId, page })` 复用同一列表与 `useInfiniteScroll`（带独立 `requestVersion` 隔离快切竞态）；
   - **自定义分组管理**：仅当前选中 `tagId > 0` 时展示克制「重命名」「删除分组」入口（均走 `ModalDialog`；删除确认正文明确说明「删除分组不会取消关注 UP 主，原成员将自动归入默认分组」，成功后切回 `全部` 并刷新分组列表）；
   - **搜索诚实提示**：在搜索框输入关键词时，自动临时停用分组筛选高亮并在输入框下/旁以极简静音文案标示「正在全部关注中搜索」，清空搜索词立即恢复原选中分组；
   - **行内分组按钮**：`isSelf && activeTab === 'followings'` 下每行在「已关注」旁提供极简 `···` 按钮打开 `FollowGroupDialog`，保存后自动刷新分组计数与当前分组列表。
3. **UP 主空间页快捷分组入口（`useSpacePage.ts` & `SpacePageView.vue` & `space/index.vue`）**：
   - **严格 `0 DOM` 门控**：仅当 `!model.isSelf && model.profile.following === true` 时，在「已关注」按钮旁渲染紧凑分组按钮（`aria-label="设置关注分组"`，触控区 `>= 44px`），点击拉起同一个 `FollowGroupDialog`；未关注/游客/自己空间严格 `0 DOM`。

---

## 4. 100% 互斥并行文件所有权矩阵（Zero-Collision Ownership Plan）

### Wave 1：Rust Core + Host + Contracts + 共享类型/错误文案/服务/Mock（串行前置，1 名 `kubuntu-rust-engineer`）

| 所有权文件 | 变更摘要 |
| :--- | :--- |
| `native/core/src/domain/catalog.rs` | 新增 `VideoCloudProgress`、`RelationTag`；扩展 `PgcMeta`（`last_time_ms`, `last_finished`, `follow_status`）、`PgcFollowItem` / `PgcFollowPage`（`follow_status`） |
| `native/core/src/infrastructure/bilibili.rs` | `PlayerV2Data` + `player_v2_cache` 协同解析 `last_play_time`/`last_play_cid` + `video_cloud_progress` + `report_heartbeat` 驱逐缓存；`RawPgcProgress.last_time` & `RawPgcUserStatus.follow_status`；`pgc_follow_list_filtered` & `pgc_follow_status_update`（映射 `-401`）；6 个 `relation_*` 分组接口与系统分组保护 |
| `native/core/tests/bilibili_adapter.rs` | 覆盖 3 支柱全量 Rust 单元测试（含 `last_play_time` 毫秒/`-1`、`last_time` 秒/`-1`、心跳驱逐缓存、`follow_status=0..3`、`-401` 鉴权、6 个关系分组与 `tagId <= 0` 拦截） |
| `native/host/src/source.rs` | `SourceAdapter` trait 默认方法扩展（零改动 16 个历史测试）并在 `BilibiliSource` 覆写 |
| `native/host/src/fixture.rs` | 补齐 `test-fixtures`（云端进度、PGC `follow_status` 过滤与更新、特别关注/默认/自定义关注分组读写） |
| `native/host/src/host.rs` | 注册 `video.cloudProgress`、`pgc.followStatusUpdate`、`relation.{tags,tagMembers,userTags,setUserTags,createTag,renameTag,deleteTag}`；扩展 `pgc.followList`；`error_dto` 新增 `22101/22102/22103/22104/22106` 映射 |
| `native/host/tests/sprint21_rpc.rs` *(NEW)* | 端到端 Host RPC 集成测试覆盖全部新老扩展接口、系统分组保护与错误码 |
| `packages/contracts/src/app-methods.ts` | 冻结全部 Sprint 21 DTO 与 RPC 签名 |
| `apps/web/src/types/{app,history,pgcFollow,space}.ts` | `VideoCloudProgress`、`PgcMeta` 新字段、`PgcFollowStatusFilter`、`RelationTag` |
| `apps/web/src/utils/errorMessage.ts` & `__tests__/errorMessage.spec.ts` | 新增 `RELATION_TAG_*`（`22101–22106`）映射与单元测试 |
| `apps/web/src/services/NativeServices.ts` | 封装 `catalog.cloudProgress`、`pgc.{followList({ followStatus }), updateFollowStatus}`、`relation.{tags,tagMembers,userTags,setUserTags,createTag,renameTag,deleteTag}` |
| `apps/web/test-support/MockNativeTransport.ts` | 全部 Sprint 21 RPC 可交互前端 Mock |

> **Wave 1 退出门禁**：`cargo test --workspace` + `cargo test -p miao-native-host --features test-fixtures` + `npm --prefix apps/web run typecheck` + `npm --prefix apps/web run test` 全部 **100% PASS** 后再解锁 Wave 2。

---

### Wave 2：3 名并行 `kubuntu-web-engineer`（严格满足 `Web-1 ∩ Web-2 ∩ Web-3 = ∅`）

| 工程师 | 负责 Pillar | 独占文件列表（禁止越界修改任何其他文件） |
| :--- | :--- | :--- |
| **Web-1** | **Pillar 1**：跨端云端续播仲裁 + 稍后再看 `CloudResumeHint` + 克制续播提示 | `apps/web/src/pages/video-detail/hooks/useVideoDetailPage.ts`<br>`apps/web/src/pages/video-detail/components/VideoDetailView.vue`<br>`apps/web/src/pages/video-detail/index.vue`<br>`apps/web/src/pages/video-detail/types.ts`<br>`apps/web/src/pages/video-detail/__tests__/cloudResume.spec.ts` *(NEW)*<br>`apps/web/src/pages/favorites/hooks/useWatchLaterPage.ts`<br>`apps/web/src/pages/favorites/__tests__/watchLaterCloudResume.spec.ts` *(NEW)* |
| **Web-2** | **Pillar 2**：追番追剧 `想看/在看/看过` 分桶筛选 + 单卡与 PGC 详情页状态切换闭环 | `apps/web/src/stores/pgcFollow.ts`<br>`apps/web/src/pages/favorites/hooks/usePgcFollowPage.ts`<br>`apps/web/src/pages/favorites/components/PgcFollowView.vue`<br>`apps/web/src/pages/favorites/index.vue`<br>`apps/web/src/pages/favorites/__tests__/pgcFollowPage.spec.ts` *(NEW/更新)*<br>`apps/web/src/components/video/VideoInteractBar.vue`<br>`apps/web/src/components/video/__tests__/videoInteractBarPgcStatus.spec.ts` *(NEW)* |
| **Web-3** | **Pillar 3**：自己空间分组筛选与增删改 + UP 主空间快捷特别关注/分组弹窗 | `apps/web/src/pages/space/types.ts`<br>`apps/web/src/pages/space/hooks/useSpacePage.ts`<br>`apps/web/src/pages/space/hooks/useSpaceRelations.ts`<br>`apps/web/src/pages/space/components/SpacePageView.vue`<br>`apps/web/src/pages/space/components/SpaceRelationsDrawer.vue`<br>`apps/web/src/pages/space/components/FollowGroupDialog.vue` *(NEW)*<br>`apps/web/src/pages/space/index.vue`<br>`apps/web/src/pages/space/__tests__/spaceRelationTags.spec.ts` *(NEW，及同步既有 space 单测)* |

**互斥性数学校验**：
- `Web-1 ∩ Web-2 = ∅`（`pages/favorites/` 严格二分：Web-1 仅触碰 `hooks/useWatchLaterPage.ts` 与新建 `__tests__/watchLaterCloudResume.spec.ts`；Web-2 负责 `hooks/usePgcFollowPage.ts`、`components/PgcFollowView.vue`、`index.vue` 与 `__tests__/pgcFollowPage.spec.ts`；`VideoDetailView.vue` 已透传 `:pgc`，Web-2 零触碰 `video-detail/`！）
- `Web-1 ∩ Web-3 = ∅`
- `Web-2 ∩ Web-3 = ∅`

---

## 5. 架构合规与合入检查清单（Merge Gate）

1. **Rust 安全、缓存一致性与防御反序列化**：
   - `native/core` 严格维持 `#![forbid(unsafe_code)]`，全部外部 JSON Raw Struct 使用宽松反序列化器；
   - `report_heartbeat` 成功后驱逐 `player_v2_cache` 对应 `(cid, true)`；`renameTag`/`deleteTag` 硬拒绝 `tagId <= 0`；`pgc_follow_status_update` 映射 `-401` 为 `NotAuthenticated`；
   - `cargo test --workspace` 与 `cargo test -p miao-native-host --features test-fixtures` 全绿、0 警告。
2. **静态架构与 UI 规则门禁**：
   - `npm --prefix apps/web run check:architecture`（含零裸异常泄漏检查）0 违例；
   - `npm --prefix apps/web run check:ui-rules`（0 `box-sizing`、0 `v-html`、0 滚动 `backdrop-filter`）；
   - `npm --prefix apps/web run typecheck`、`npm --prefix apps/web run test`、`npm --prefix apps/web run build` 全绿。
3. **生命周期与性能红线**：
   - 云端进度查询严格执行 `<= 1500ms` 超时降级，绝不阻塞视频首帧起播；续播提示定时器在 `onDeactivated`/`onBeforeUnmount` 彻底清理；
   - 他人空间 / 粉丝 Tab / 未关注 UP 主下，关注分组严格 `0 DOM`、`0` 网络请求；
   - `tool/perf-audit.mjs` 全 12 组合 `EXIT_CODE: 0`（`rAF p99 <= 20ms`，`0` LongTasks `> 50ms`，50 次路由切换堆增长 `<= 15%`）。
4. **真机实测与账号数据保护红线**：
   - 小米平板 5 Pro 真机全链路实测 3 大支柱，严格遵守用户数据零污染红线（演练状态修改须复原，严禁在真机删除/改名用户真实关注分组或篡改关注关系）。
