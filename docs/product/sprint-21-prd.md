# MiaoBili Sprint 21 产品需求文档（PRD）

- **分支**：`sprint/21-bili-experience`（基于 `main` `add8591`）
- **版本定位**：跨端 B 站云端播放进度全入口真续播 + 追番追剧「想看 / 在看 / 看过」官方状态管理 + B 站关注分组与「特别关注」完整服务端管理
- **遵循宪章**：《MiaoBili 产品宪法 v2.1（Law 1–6）》《四问产品准入铁律》（`docs/product/feature-rigor-audit.md` 第 4 章）《Design System v3.0 视觉工艺规范》（`docs/design/ui-craft-skill.md`）
- **覆盖平台**：Desktop（`1440×900` AppImage / Electron）· Tablet（小米平板 5 Pro `1138×710` / `710×1138` ARM64 APK）· Phone（`390×844` / `360×800` / `320×640`）× 浅色 / 深色双主题

---

## 0. 最新 `main`（`add8591`）实地源码盘点与候选淘汰记录

立项前已对 `kubuntu` 最新 `main`（`add8591`）全仓接口与前端页面做实地只读核验（含 `bilibili.rs` 全量 86 个已实现接口、`host.rs` 全量 RPC、`apps/web/src/pages/` 全部页面），严格淘汰已建成功能，避免任何重复造轮子或拍脑袋需求：

| 候选方向 | 实地核验事实（`add8591` 精确源码定位） | 结论 |
| :--- | :--- | :--- |
| **视频弹幕发送 / 评论删除 / 评论排序** | `bilibili.rs:3879` 已建成 `/x/v2/dm/post`，`L4316` 已建成 `/x/v2/reply/del`；`CommentSection.vue:57-58` 已支持「按热度 / 按时间」排序与删除本人评论 | **淘汰（已建成）** |
| **直播间全屏画面弹幕浮层** | `apps/web/src/pages/live/components/LiveRoomView.vue:515` 已集成 `DanmakuOverlay` 并支持全屏实时浮层弹幕与开关 | **淘汰（已建成）** |
| **OS 级媒体会话（锁屏/通知栏/桌面媒体键）** | `useWebPlayerPage.ts:415, 2321-2338` + Android `MediaSession` 前台服务 + Electron 全局媒体键均已建成 | **淘汰（已建成）** |
| **UP 主空间投稿排序 & 服务端搜索** | `useSpacePage.ts:65-66, 260-261` + `bilibili.rs` `/x/space/wbi/arc/search`（`pubdate/click/stow` + `keyword`）已完整上线 | **淘汰（已建成）** |
| **云端收藏夹服务端关键词搜索** | `CloudFavoritesView.vue:350-371` + `bilibili.rs` `/x/v3/fav/resource/list?keyword=` 已完整上线 | **淘汰（已建成）** |
| **视频官方分段章节 (`view_points`)** | `bilibili.rs:7901` `PlayerV2Data.view_points` + `video.chapters` 已上线 | **淘汰（已建成）** |
| **云端观看历史点击续播 (`CloudResumeHint`)** | `useCloudHistoryPage.ts:370, 386` 已对云端历史卡片写入 `historyStore.setCloudResumeHint`；**但「稍后再看」与其他所有入口均未接入云端进度！** | **精确界定缺口并纳入 Pillar 1** |
| **跨端云端播放进度全入口真续播（UGC `last_play_time`/`last_play_cid` + PGC `last_time` + 稍后再看）** | 实地核验 `bilibili.rs:7895` `PlayerV2Data` 未解析 `/x/player/wbi/v2` 的 `last_play_time`（毫秒）与 `last_play_cid`；`bilibili.rs:10720` `RawPgcProgress` 仅解析 `last_ep_id` 而丢弃了 `last_time`（秒）；`useWatchLaterPage.ts:136` 有 `progressMs` 却未调用 `setCloudResumeHint`；跨设备打开任何首页/搜索/收藏/动态/追番视频一律从 `00:00` 重播 | **✅ 立项 Pillar 1（P0）** |
| **追番追剧官方「想看 / 在看 / 看过」状态管理与服务端筛选** | 实地核验 `bilibili.rs:994-1044` `pgc_follow_list` 未传 `follow_status` 参数、`RawPgcFollowItem`（`L11297`）与 `RawPgcUserStatus`（`L10712`）均无 `follow_status` 字段，且未实现 `POST /pgc/web/follow/status/update`；`PgcFollowView.vue` 只能取消追番，无法按状态筛选或标记看过 | **✅ 立项 Pillar 2（P0）** |
| **B 站关注分组与「特别关注」完整服务端管理** | 实地核验 `bilibili.rs` 全仓 **0 个** `/x/relation/tag*` 接口；`SpaceRelationsDrawer.vue`（`isSelf === true`）面对数百位关注 UP 主只能平铺翻找，且全站无法设置「特别关注（`-10`）」或调整 UP 主关注分组 | **✅ 立项 Pillar 3（P0）** |

---

## 一、Pillar 1：跨端 B 站云端播放进度全入口真续播闭环（P0）

### 1.1 四问产品准入论证（Mandatory 4-Question Gate）

1. **真实痛点与出发点（含具体复现路径）**：
   - MiaoBili 已通过 `/x/click-interface/web/heartbeat` 实现了进度**上行**同步到 B 站，却遗漏了关键的**下行**续播闭环。
   - **典型复现路径 A（跨设备看长视频）**：用户在手机 B 站 App 或网页端观看了 1 小时教程/播客/纪录片至 `25:13`（或多 P 合集的第 3P `14:20`），回家拿起小米平板 5 Pro 或 Linux 桌面端在「首页 / 动态 / 收藏夹 / 搜索 / UP 主空间」打开该视频 → 因 `useVideoDetailPage.ts:449` 仅读取本地 SQLite 且 `PlayerV2Data` 未解析 `last_play_time`/`last_play_cid`，视频强制从 `P1 00:00` 重头播放。
   - **典型复现路径 B（追番/追剧续看）**：用户在手机端看某纪录片/番剧第 5 集到 `32:10`，在平板端「收藏 → 追番追剧」点开该剧 → `bilibili.rs:1266` 虽通过 `last_ep_id` 切到了第 5 集，但 `RawPgcProgress`（`L10720`）丢弃了 `last_time`，仍从 `00:00` 重播。
   - **典型复现路径 C（稍后再看续播）**：用户在「稍后再看」看到卡片明明显示 `看到 12:40`，点击进入后因 `useWatchLaterPage.ts:136` 未注入 `setCloudResumeHint`，依然从 `00:00` 开始。
2. **为什么必须原生内置（而非插件）**：
   - 跨端播放进度解析、分 P/剧集映射、深链参数优先级仲裁与本地 SQLite 历史合并属于核心播放启动流水线（`bilibili.rs` / `useVideoDetailPage.ts` / `historyStore`），与播放首帧调度强耦合，必须由 Core 原生实现。
3. **为什么绝非伪需求 / 绝非花哨堆砌**：
   - 100% 复用 B 站官方现有已调用接口返回字段（`/x/player/wbi/v2` 的 `last_play_time` 毫秒 + `last_play_cid`、`/pgc/view/web/season` 的 `user_status.progress.last_time` 秒）及「稍后再看」已有 `progressMs`；
   - **0 新增顶栏、0 新增设置开关、0 常驻按钮**，完全复用现有 `resumePlayback` 与 `showResumePrompt` 开关语义，无额外 UI 噪音。
4. **3 端（Desktop / Pad / 320px Mobile）与零副作用验收边界**：
   - **零额外请求/隐私边界**：未登录、离线播放或用户在设置页关闭 `syncCloudHistory`（`false`）时，严格不拉取云端播放进度，纯粹使用本地 SQLite；
   - **零阻塞首帧 & 容错**：云端进度拉取失败或超时静默降级为本地进度，绝不阻止播放起播，不弹出报错遮罩；
   - **三端像素成本**：复用既有极简续播提示条/轻提示（如 `已从云端进度 25:13 继续播放` / `从头播放`），在 `320px` 窄屏单行省略不折行、不遮挡播放控制条。

### 1.2 功能与接口规格

#### 1.2.1 Rust 后端数据解析补全
1. **`native/core/src/infrastructure/bilibili.rs` — `PlayerV2Data`（`/x/player/wbi/v2`）**：
   - 在 `PlayerV2Data`（`L7895`）补齐两个官方字段：
     - `last_play_time: i64`（单位：**毫秒**；`<= 0` 或 `-1000` 表示无记录或已播完）；
     - `last_play_cid: u64`（上次播放分 P 对应的 `cid`，`0` 表示无记录）。
   - **缓存防脏策略（关键！）**：现有 `PLAYER_V2_CACHE_TTL = 300s`（`L45`）服务字幕与章节，但云端进度具有强时效性：
     - 新增轻量 Host RPC `video.cloudProgress`（入参 `{ bvid?: string; aid?: number; cid: number }`，返回 `{ lastPlayTimeMs: number | null; lastPlayCid: number | null }`），或在 `player_v2_meta` 上支持按需短时效/跳过缓存参数 `bypass_cache: bool`（且在 `report_heartbeat` 上报进度时主动失效对应 `cid` 的 `player_v2_cache` 缓存项），确保用户在设备间切换时绝不读到 5 分钟前的过期进度！
     - 未登录直接返回 `{ lastPlayTimeMs: null, lastPlayCid: null }`（0 上游网络请求）。
2. **`native/core/src/infrastructure/bilibili.rs` — `RawPgcProgress`（`/pgc/view/web/season`）**：
   - 在 `RawPgcProgress`（`L10720`）补齐字段 `last_time: i64`（单位：**秒**；`-1` 表示该集已看完，`<= 0` 表示从头播）。
   - 在 `VideoDetail` 的 `PgcMeta`（Rust → Host JSON → Web `PgcMeta` 类型）透出：
     - `lastEpId?: number | null`（已有选集逻辑保留）
     - `lastTimeMs?: number | null`（仅当 `last_time > 0` 且对应的 `last_ep_id` 等于当前解析到的目标分集 `ep.id` 时换算为 `last_time * 1000`，否则为 `null`）。

#### 1.2.2 前端续播优先级仲裁与「稍后再看」直通
1. **稍后再看卡片直通续播（`apps/web/src/pages/favorites/hooks/useWatchLaterPage.ts`）**：
   - 在 `openVideo(videoId)`（`L136`）中，若 `!item.watched && item.progressMs > 5_000`，参照 `useCloudHistoryPage.ts:386` 写入 `historyStore.setCloudResumeHint(item.videoId, { partId: item.partId, positionMs: item.progressMs })`，使从「稍后再看」点击卡片时 0 额外等待直接续播。
2. **全入口统一进度仲裁（`apps/web/src/pages/video-detail/hooks/useVideoDetailPage.ts`）**：
   - 当打开视频且满足自动续播条件（无显式深链 `?t=` / `?p=` / 评论时间空降、未命中已挂载的同视频 `MiniPlayerBar`、`settingsStore.settings.resumePlayback` 开启或 `showResumePrompt` 开启）：
     - **优先级严格排序**：
       1. 显式深链（`?t=<sec>` / `?p=<part>` / 指定 `ep...`）→ 绝对最高，禁止被云端进度覆盖；
       2. `historyStore.cloudResumeHints[id]`（刚从「云端历史 / 稍后再看」点击携带的实时进度）；
       3. 本地 SQLite `historyStore.watchHistory` 与 **B 站云端实时进度**（PGC 直接读 `detail.pgc.lastTimeMs`，UGC 在 `authStore.status === authenticated && settingsStore.syncCloudHistory` 时并发/短超时 `<= 1500ms` 查询 `video.cloudProgress`）合并仲裁：
          - 若本地无该视频历史记录：只要云端有效（`> 5_000ms` 且 `< durationMs - 5_000ms`，且非 `-1` 已看完），**直接采用云端进度**；若 UGC 返回了 `lastPlayCid` 且能在 `detail.parts` 中匹配到对应分 P（即使不是 P1！），同时切换至该分 P！
          - 若本地已有历史记录：仅当云端有效且本地记录为 0 / 已清空、或云端分 P/进度明显领先且本地并非刚在 60 秒内更新过时采用云端，避免本地刚拖动进度条后切走再回页被延迟的 B 站心跳反覆盖！
     - 当采用云端进度自动起播时，展示克制轻提示（复用现有提示通道，约 3 秒自动淡出，不打断观看）：例如 `已从云端进度 25:13 继续播放`（多 P 切换时显示 `已切至 P3 并从 14:20 继续播放`）。
     - 若用户关闭了 `resumePlayback` 但开启了 `showResumePrompt`：不自动跳播，但既有「上次看到 xx:xx · 继续播放」横条同样支持展示云端进度（点击一键跳转至目标分 P + 时间点）。

### 1.3 验收标准
- [ ] **Rust 单元测试**：覆盖 `PlayerV2Data` 解析 `last_play_time`（正毫秒 / `0` / `-1000`）/ `last_play_cid`、`RawPgcProgress` 解析 `last_time`（正秒 / `-1` 已看完 / `0`）、`report_heartbeat` 失效 `player_v2_cache`、未登录短路返回 `null`。
- [ ] **Web 单元测试**：覆盖全部优先级分支（`?t=` 压制云端、`MiniPlayer` 回归零打断、稍后再看卡片写入 `cloudResumeHint`、多 P `lastPlayCid` 自动匹配分 P、PGC `lastTimeMs` 续播、接近片尾不误跳、`syncCloudHistory === false` 零云端请求、云端超时 `1500ms` 无感降级不阻断首帧）。
- [ ] **真机实测**：小米平板 5 Pro 登录账号打开一部已在 B 站云端留有播放进度的长视频/番剧，能准确自动续播（或按设置展示续播提示），且不因旧缓存导致跳回旧时间点。

---

## 二、Pillar 2：追番追剧官方「想看 / 在看 / 看过」状态管理与服务端筛选闭环（P0）

### 2.1 四问产品准入论证（Mandatory 4-Question Gate）

1. **真实痛点与出发点（含具体复现路径）**：
   - **复现路径**：登录用户进入「收藏 → 追番追剧」，目前列表里只有 `追番 | 追剧` 两个大类，所有已看完的老番、正在追的新番、打算以后看的纪录片全部混杂在一起；点开任意作品卡片的 `···` 菜单，只有唯一一项「取消追番/取消追剧」；进入某番剧播放页，`VideoInteractBar` 也只能「已追番 → 取消追番」。用户根本无法把看完的作品标为「看过」，也无法筛选出自己「在看」的当季新番。
2. **为什么必须原生内置（而非插件）**：
   - 追番/追剧清单与 PGC 观看状态是 B 站官方核心内容库能力，横跨「收藏 → 追番追剧（`PgcFollowView`）」与「PGC 视频详情页（`VideoInteractBar`）」，必须原生打通状态同步。
3. **为什么绝非伪需求 / 绝非花哨堆砌**：
   - **100% 真实服务端筛选**：直接对接 `/x/space/bangumi/follow/list` 官方 `follow_status` 参数（`0` 全部 / `1` 想看 / `2` 在看 / `3` 看过），绝不做本地假过滤；
   - **100% 真实服务端写入**：对接 `POST /pgc/web/follow/status/update`（`season_id` + `status` + `csrf`），修改立即同步至 B 站全平台；
   - **零封面污染 / 零多余顶栏**：作品封面保持 100% 纯摄影无角标贴纸；状态操作收进既有 `···` 浮层与播放页已追番按钮次级菜单，未追番作品保持原有「一键追番」零额外点击。
4. **3 端（Desktop / Pad / 320px Mobile）与零副作用验收边界**：
   - 未登录或登录过期维持现有登录门禁（`0 DOM`、`0` 额外请求）；
   - 状态筛选行在 `320px` 窄屏与 `追番 | 追剧` 保持清晰层次、触控高度 `>= 44px`、零横向溢出；
   - 任何写入失败严格回滚 UI 并走 `humanizeAppError` 统一提示；在「在看」筛选下将某剧改为「看过」时，即时平滑移出当前筛选列表并标记受影响状态桶 `stale`，切 Tab 时自动拉取最新服务端列表，绝不展示过期假数据。

### 2.2 功能与接口规格

#### 2.2.1 Rust 后端 + Host RPC
1. **升级 `GET /x/space/bangumi/follow/list`（`bilibili.rs:994` `pgc_follow_list`）**：
   - 新增可选入参 `follow_status: u8`（合法值 `0` 全部、`1` 想看、`2` 在看、`3` 看过；默认 `0`；其他非法值返回 `InvalidInput`）。
   - 查询参数透传 `("follow_status", follow_status.to_string())` 给 B 站服务端。
   - 在 `RawPgcFollowItem`（`L11297`）新增解析 `follow_status: u8`（默认 `0`），映射到 `PgcFollowItem.follow_status`（前端类型为 `0 | 1 | 2 | 3`）。
2. **升级 `GET /pgc/view/web/season`（`bilibili.rs:10712` `RawPgcUserStatus`）**：
   - 在 `RawPgcUserStatus` 新增解析 `follow_status: u8`（`1` 想看 / `2` 在看 / `3` 看过 / `0` 未知），透出至 `PgcMeta.followStatus?: 0 | 1 | 2 | 3`。
3. **新增 `POST /pgc/web/follow/status/update`（`pgc_follow_status_update`）**：
   - 鉴权：需登录态 + `csrf`（`bili_jct`），未登录返回 `NotAuthenticated`。
   - 校验：`season_id > 0`，`status` 仅允许 `1 | 2 | 3`（`1` 想看 / `2` 在看 / `3` 看过）。
   - 表单提交：`season_id`、`status`、`csrf`（`Referer: https://www.bilibili.com/bangumi/play/ss{season_id}`）。
   - Host RPC：`pgc.updateFollowStatus`（入参 `{ seasonId: number; status: 1 | 2 | 3 }`，返回 `{ seasonId: number; followStatus: 1 | 2 | 3 }`）。

#### 2.2.2 前端交互与极简排版（Design System v3.0 严守）
1. **收藏 → 追番追剧（`PgcFollowView.vue` / `usePgcFollowPage.ts` / `stores/pgcFollow.ts`）**：
   - **状态筛选行**：位于既有 `追番 | 追剧` 工具栏同排右侧（宽屏）或紧邻下方（`<= 600px` 窄屏），采用极简无边框下划线/文字态分段（`全部` · `想看` · `在看` · `看过`），无厚重胶囊堆叠，切换即触发真实服务端 `pgc.followList({ followType, followStatus, page: 1 })`；`pgcFollowStore` 按 `${followType}:${followStatus}` 分桶缓存并维护 `stale` 标记，支持下拉刷新与无限滚动。
   - **卡片内态展示（克制无污染）**：封面保持 100% 纯净无贴纸；仅当筛选为「全部」且接口返回有效 `followStatus`（`1/2/3`）时，在卡片既有的次级文字元信息行（`metaLabel` 旁用中点 `·` 连接，如 `番剧 · 全12话 · 在看`）轻柔呈现状态，零徽章噪音！
   - **卡片 `···` 浮层操作菜单**：将现有仅有「取消追番」的 `UiPopover` 扩展为：
     - `标记为想看` / `标记为在看` / `标记为看过`（当前已处状态显示克制勾选图标且点击不发重复请求）
     - 细分隔线
     - 危险语义 `取消追番` / `取消追剧`
   - **一致性与回滚**：修改成功后更新当前项 `followStatus`；若当前处于特定状态筛选（如 `followStatus === 2` 在看）且目标状态不同，立即从当前列表移出并递增/递减对应计数、标记 `全部` 与目标状态桶为 `stale`；展示 2.4 秒轻提示（如 `已标记为「看过」`）；失败则回滚并由 `humanizeAppError` 提示。
2. **PGC 观看页互动条（`VideoInteractBar.vue`）**：
   - 当 `isPgc === true` 且**未追番**时：保持原有「一键追番 / 追剧」按钮零变化（1 次点击即完成追番，绝不增加弹窗阻力）。
   - 当 `isPgc === true` 且**已追番**时：
     - 按钮展示当前状态文案（如 `已追番` / `在看` / `想看` / `看过`，默认未返回状态时仍显示 `已追番/已追剧`）；
     - 点击展开轻量 `UiPopover` 菜单：`想看` / `在看` / `看过`（当前态带勾选） + 分隔线 + `取消追番/取消追剧`；
     - 状态变更同步标记 `pgcFollowStore` 对应桶为 `stale`，返回「收藏 → 追番追剧」即刻看到最新分类！

### 2.3 验收标准
- [ ] **Rust 单元测试**：覆盖 `pgc_follow_list` 透传 `follow_status=0/1/2/3` 与非法值拦截、`RawPgcFollowItem` & `RawPgcUserStatus` 解析 `follow_status`、`pgc_follow_status_update` 表单参数与未登录校验。
- [ ] **Web 单元测试**：覆盖分桶缓存键 `${followType}:${followStatus}`、切换筛选触发真实服务端请求、改状态后在非「全部」筛选下即时移出并标脏目标桶、写入失败回滚、PGC 详情页已追番弹出状态菜单与未追番一键直追。
- [ ] **3 端视觉与真机检查**：`1440×900`、`1138×710`、`390×844`、`320×640` 浅/深双主题零溢出、零封面遮挡、触控目标 `>= 44px`。

---

## 三、Pillar 3：B 站关注分组与「特别关注」完整服务端管理（P0）

### 3.1 四问产品准入论证（Mandatory 4-Question Gate）

1. **真实痛点与出发点（含具体复现路径）**：
   - **复现路径 A（查找特别关注/分类 UP）**：重度用户关注了 100–500 位 UP 主，打开自己空间的「我的关注与粉丝」抽屉（`SpaceRelationsDrawer.vue`），只能看到一条无分类的扁平长列表——自己在 B 站维护多年的「特别关注」「技术」「纪录片」等分组完全不可见。
   - **复现路径 B（将喜欢的 UP 设为特别关注或归类）**：在某位已关注 UP 主的空间页（`/space/:mid`）或自己的关注列表里，想把他设为「特别关注」或加入自定义分组，当前全站完全无入口，只能切回官方 App 操作。
2. **为什么必须原生内置（而非插件）**：
   - 关注分组与特别关注是 B 站账号社交关系图谱的原生一等能力，深度集成于现有 `SpaceRelationsDrawer` 与 `SpacePageView` 关注状态闭环，必须作为 Core 能力原生支持。
3. **为什么绝非伪需求 / 绝非花哨堆砌**：
   - **100% 真实服务端分组与分页**：使用官方 `/x/relation/tags` 与 `/x/relation/tag?tagid=...&pn=...&ps=...&mid=...`，彻底零假本地筛选；
   - **严格 `0 DOM` 门控**：访问他人空间（`!isSelf`）、查看「粉丝」Tab、未登录或未关注该 UP 时，所有分组条与分组操作按钮**完全不渲染、零网络请求**；
   - **0 新增顶栏入口、0 首页元素**：完全寄生于现有「我的关注与粉丝」抽屉与已关注 UP 主空间页的关注按钮旁，保持全站极简克制。
4. **3 端（Desktop / Pad / 320px Mobile）与零副作用验收边界**：
   - 系统内置分组「特别关注（`tagid = -10`）」与「默认分组（`tagid = 0`）」严格禁止重命名或删除；
   - 删除自定义分组前强制 `ModalDialog` 二次确认，并明确告知用户「删除分组不会取消关注 UP 主，原成员将自动归入默认分组」（100% 符合 B 站真实语义，零误伤风险）；
   - 搜索关键词与分组的诚实边界：在自己关注抽屉输入搜索词时（底层走 B 站全量 `/x/relation/followings/search`），自动切换/明示为「在全部关注中搜索」，绝不制造“只在当前分组内搜索”的假象；
   - `320px` 手机抽屉内分组条单行横向平滑滚动无折行挤压，分组选择弹窗每行复选高度 `>= 44px`。

### 3.2 功能与接口规格

#### 3.2.1 Rust 后端 + Host RPC（6 个真实 B 站官方关系分组接口）
1. **`GET /x/relation/tags`**（`relation_tags` → Host RPC `relation.tags`）：
   - 返回当前登录用户全部关注分组列表 `RelationTag[]`：`{ tagId: number; name: string; count: number; tip: string; isSpecial: boolean; isDefault: boolean }`（`tagId === -10` 为特别关注、`tagId === 0` 为默认分组）；未登录返回 `AUTH_REQUIRED`。
2. **`GET /x/relation/tag`**（`relation_tag_members` → Host RPC `relation.tagMembers`）：
   - 入参：`{ tagId: number; page?: number; pageSize?: number }`（Rust 自动注入当前登录 `mid`，请求 `tagid`、`pn`、`ps`、`mid`，`Referer: https://space.bilibili.com/{mid}/fans/follow`）。
   - 返回既有 `SpaceRelationsPage` 结构（与 `space.followings` 100% 同构，复用同一列表项渲染与无限滚动！）。
3. **`GET /x/relation/tag/user`**（`relation_user_tags` → Host RPC `relation.userTags`）：
   - 入参：`{ fid: string }`（纯数字校验）；返回 `{ fid: string; tagIds: number[] }`（解析 B 站返回的 `map<tagid, name>` 对象键为 `number[]`）。
4. **`POST /x/relation/tags/addUsers`**（`relation_set_user_tags` → Host RPC `relation.setUserTags`）：
   - 入参：`{ fid: string; tagIds: number[] }`（校验登录态 + `csrf`；若 `tagIds` 为空自动归一化为 `[0]` 归入默认分组；逗号拼接 `tagids` 提交 `fids={fid}&tagids={csv}&csrf={csrf}`）。
   - 返回 `{ fid: string; tagIds: number[] }`。
5. **`POST /x/relation/tag/create` / `update` / `del`**（Host RPC `relation.createTag` / `relation.renameTag` / `relation.deleteTag`）：
   - `createTag({ name })`：校验非空且 `<= 16` 字符，提交 `tag={name}&csrf={csrf}`，返回 `{ tagId, name }`。
   - `renameTag({ tagId, name })`：Rust 侧严格禁止 `tagId <= 0`（保护系统分组 `-10` / `0`），校验非空且 `<= 16` 字符，提交 `tagid={tagId}&name={name}&csrf={csrf}`。
   - `deleteTag({ tagId })`：Rust 侧严格禁止 `tagId <= 0`，提交 `tagid={tagId}&csrf={csrf}`。
   - 补齐 `errorMessage.ts` 对 B 站分组业务码的人性化映射（如 `22101` 分组不存在、`22102` 重名、`22103` 分组数达上限、`22104` 分组名不合法等）。

#### 3.2.2 前端交互与极简布局（`SpaceRelationsDrawer.vue` + `SpacePageView.vue` + 复用 `FollowGroupDialog.vue`）
1. **自己空间「关注」抽屉内分组浏览与管理（`SpaceRelationsDrawer.vue` / `useSpaceRelations.ts`）**：
   - **渲染门控**：仅当 `isSelf === true && activeTab === followings` 时渲染分组条并懒加载 `relation.tags()`（打开他人空间或切换至「粉丝」Tab 时严格 `0 DOM`、`0` 请求）。
   - **分组条排布**：位于搜索框下方、列表上方，单行横向可滚极简分段（`全部` + 各分组名称与轻数字计数，如 `特别关注 12`、`默认分组 86`、`技术 24`…），末尾附极简 `+` 按钮（`aria-label="新建关注分组"`）。
   - **自定义分组管理**：仅当当前选中的是**自定义分组**（`tagId > 0`）时，在分组条右侧/次级行提供克制的「重命名 / 删除分组」轻入口（均走 `ModalDialog`，删除带二次确认且说明不会取关成员；删除成功后自动切回「全部」并刷新分组列表）。
   - **搜索诚实提示**：当用户输入搜索关键词时，自动临时停用分组筛选高亮（回落 `全部` 全量服务端搜索 `/x/relation/followings/search`），清空搜索词后平滑恢复原选中分组。
   - **列表行内分组操作**：在 `isSelf && activeTab === followings` 下，每个已关注 UP 主行右侧在 `已关注` 旁提供极简 `···` 图标按钮（`aria-label="设置关注分组"`），点击拉起 `FollowGroupDialog`。
2. **UP 主空间页快捷分组 / 特别关注（`SpacePageView.vue` / `useSpacePage.ts`）**：
   - 仅当 `!isSelf && model.profile.following === true`（已关注该 UP 主）时，在既有 `已关注` 按钮旁呈现极简紧凑的分组图标按钮（如 `FolderCog` 或 `···`，`aria-label="设置关注分组"`，触控区 `>= 44px`；未关注/未登录/自己空间严格 `0 DOM`！）。
   - 点击拉起同一个复用组件 `FollowGroupDialog`：
     - 打开时并行确保分组列表已加载 + 拉取 `relation.userTags(mid)` 回显当前所属分组；
     - 顶行清晰展示 `特别关注`（带克制星标语义）与所有自定义分组复选框（行高 `>= 44px`，支持多选；取消全部勾选即保存为默认分组 `0`）；
     - 底部支持行内「+ 新建分组」并自动勾选新建项；
     - 点击「保存」调用 `relation.setUserTags` 并展示轻提示（如 `已更新关注分组` / `已设为特别关注`）；若在自己抽屉内把某 UP 移出了当前正在浏览的分组，立即从当前分组列表平滑移除并同步各分组 `count`！

### 3.3 验收标准
- [ ] **Rust 单元测试**：覆盖 `relation_tags`、`relation_tag_members`、`relation_user_tags`（含空数组与对象映射两种 B 站响应形态兼容）、`relation_set_user_tags`（含空数组归一化 `[0]`）、`create/rename/delete` 系统分组保护（`tagId <= 0` 必拒绝）与未登录校验。
- [ ] **Web 单元测试**：覆盖 `!isSelf` / `followers` / 未关注态严格 `0 DOM` & `0` 请求、分组切换真实请求 `relation.tagMembers`、搜索关键词与分组的诚实联动、`FollowGroupDialog` 多选/特别关注/快捷新建保存、删除自定义分组二次确认与回落「全部」、错误走 `humanizeAppError`。
- [ ] **3 端视觉与真机检查**：`1440×900`、`1138×710`、`390×844`、`320×640` 浅/深双主题下，抽屉内分组条单行横向滚动顺滑无裁切、弹窗复选行高 `>= 44px`、零横向溢出。

---

## 四、明确不做的事（Non-Goals / 纪律防线）

1. **不做任何 K 歌 / 练唱 / 音频 DSP 插件或音乐 App 漂移功能**（严守 Law 6）。
2. **不新增任何顶栏导航 Tab、不新增首页任何常驻控件、不在任何卡片封面叠加角标/贴纸**（严守 Law 4 & Design System v3.0）。
3. **不做本地假过滤 / 假搜索**：追番状态筛选必须走服务端 `follow_status`，关注分组必须走服务端 `/x/relation/tag`，关注搜索必须诚实走全量服务端 `/x/relation/followings/search`。
4. **不做批量勾选多位 UP 主转移分组模式**：单 UP `···` 快捷分组管理已覆盖 95% 日常场景，避免在抽屉列表里引入笨重的多选模式与全选工具栏。
5. **不改造「关注动态流 (`/following`)」的 UP 分组过滤**：B 站 `/x/polymer/web-dynamic/v1/feed/all` 服务端接口本身不支持按 `tagid` 筛选动态（强行用前端筛单页会退化成被严禁的“假本地过滤”！），因此本 Sprint 坚决不在动态流上伪造分组筛选，保持 100% 数据诚实！

---

## 五、质量、设计工艺与性能硬门槛（Release Ship Gate）

1. **全量自动化测试绿灯**：
   - `apps/web`: `npm run check:architecture`（含零原始异常泄漏检查）+ `npm run check:ui-rules` + `vue-tsc --noEmit` + 全量 `vitest run` + `vite build` 100% PASS。
   - `native/`: `cargo test` 全量 PASS（含 `PlayerV2Data` `last_play_time`/`last_play_cid`、`RawPgcProgress` `last_time`、PGC `follow_status` 列表与更新、6 个关系分组接口及系统分组保护）。
   - Desktop Electron / Flutter / 插件测试全绿，构建并校验最新 AppImage 与 ARM64 APK（含 provenance 校验）。
2. **Design System v3.0 视觉终审**：全端（`1440×900` / `1138×710` / `320×640` 浅+深）评分 **`>= 90/100`**，零 P0/P1 视觉与对比度缺陷。
3. **性能与流畅度硬红线 (`tool/perf-audit.mjs`)**：`EXIT_CODE: 0`，三端 12/12 组合稳定 60fps（`rAF p99 <= 20ms`），`0` LongTasks，50 路由导航堆增长 `<= 15%`。
4. **小米平板 5 Pro 真机硬件实测必检矩阵（严守用户账号数据安全红线！）**：
   - **必测 #1（Pillar 1 跨端云端续播）**：使用真实登录态（`今春杪`），从非历史入口打开一部 B 站云端已有观看进度的视频或番剧，验证自动从云端时间点/分 P 续播（并核实「稍后再看」带进度卡片直达续播），且 `?t=` 显式深链不被覆盖。
   - **必测 #2（Pillar 2 追番追剧状态）**：打开「收藏 → 追番追剧」，切换 `全部 / 想看 / 在看 / 看过` 验证真实服务端返回与计数一致；打开单卡 `···` 菜单与 PGC 播放页已追番菜单验证状态项呈现清晰（若做写操作演练须在测试后**还原原状态**，严禁污染用户真实追番清单！）。
   - **必测 #3（Pillar 3 关注分组与特别关注）**：进入自己空间打开「我的关注与粉丝」抽屉，验证真实拉取到 B 站「特别关注 / 默认分组 / 自定义分组」且切换分组真实分页加载；打开已关注 UP 主空间确认分组按钮呈现且弹出 `FollowGroupDialog` 正确回显当前分组（**严禁在真机实测中删除/改名用户真实分组或篡改用户关注关系！**）；打开未关注/他人空间确认严格 `0 DOM`。
   - **必测 #4（回归守卫）**：冷启 `<= 1000ms`，`0` 崩溃/ANR，保留登录态与本地数据，点播与直播（含 `hls-fmp4`）回归全绿。
