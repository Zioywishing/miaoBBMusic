# MiaoBili Sprint 16 PRD — PGC 搜索与追番闭环、`b23.tv` 短链原生解析与动态真实评论区

- **分支**：`sprint/16-bili-core-completeness`（基于 `main` `4043f92`）
- **日期**：2026-12-13
- **产品合规基线**：
  - 《MiaoBili 产品宪法》Law 1–6（`docs/sprints/product-principles.md` v2.1）
  - 《MiaoBili 产品需求论证铁律（4 问准入门槛）》（`docs/product/feature-rigor-audit.md` 第四章）
  - 《MiaoBili Studio UI/UX Craft Skill》（`docs/design/ui-craft-skill.md` Design System v3.0）
- **选型原则**：宁缺毋滥，只做经源码与 B 站接口双核验、100% 真实服务端数据支撑、零冗余像素、零重复立项的 **3 大核心硬缺口**。

---

## 0. 源码现状核查与候选方向严格淘汰记录（杜绝拍脑袋与重复造轮子）

在锁定 Sprint 16 范围前，已对 `kubuntu` 最新 `main`（`4043f92`）完成只读全量核验，并按四问铁律对所有候选方向作出如下明确取舍：

| 候选方向 | 源码/接口核查结果 | 最终裁决 |
| :--- | :--- | :--- |
| **播放器官方章节（`view_points`）** | `bilibili.rs:3229`、`WatchQueuePanel`、`PlayerView` 刻度、`Settings` `showVideoChapters` **已完整实现并上线** | ❌ **排除（已存在，严禁重复立项）** |
| **真实 B 站弹幕发送（`POST /x/v2/dm/post`）** | `bilibili.rs:3077`、`DanmakuComposer`、`DanmakuPanel` **已完整实现并上线** | ❌ **排除（已存在，严禁重复立项）** |
| **关注页 UP 主分组筛选（`/x/relation/tags`）** | B 站 `/x/polymer/web-dynamic/v1/feed/all` **不支持按 `tagid` 服务端筛选**；若拉取分组后对游标分页动态流做前端过滤，将直接触发 **Q2 红线（假本地筛选）** | ❌ **打回淘汰（违背 Q2 数据完整性铁律）** |
| **高能进度条曲线（`bvc.bilivideo.com/pbp/data`）** | 非主站标准接口、中长尾视频普遍无数据，且需在设置页再加 1 个默认关闭开关；优先级低于已存在的“追番死胡同”和“动态假死评论按钮” | ⏸️ **暂缓入 Non-Goals 备选池** |
| **搜索补齐「番剧 / 影视」+ `b23.tv` 短链解析** | `SearchPageView.vue:12-15` 仅有 `视频 \| UP 主`；`bilibili.rs` 尚无 `media_bangumi`/`media_ft` 搜索与 `b23.tv` 短链解析（全仓 `0 hits`） | ✅ **入选 Pillar 1（P0）** |
| **我的「追番 / 追剧」云端清单（并入收藏）** | Sprint 15 已上线 `追番 / 追剧` 按钮（`bilibili.rs:1264` `/pgc/web/follow/add\|del`），但站内**没有任何入口查看已追列表**（`bangumi/follow` `0 hits`），形成明显功能断点 | ✅ **入选 Pillar 2（P0）** |
| **图文 / 纯文字 / 转发动态真实评论区抽屉** | `DynamicFeedCard.vue:457-471` 中所有非视频动态的评论数均为**不可点击死文本**；转发视频动态误跳原视频评论；`RawDynamicItem`（`bilibili.rs:6849`）尚未解析 `basic.comment_id_str` / `basic.comment_type`（`0 hits`） | ✅ **入选 Pillar 3（P0）** |

---

## 一、Pillar 1：搜索补齐「番剧 / 影视」真实服务端搜索与 `b23.tv` 短链原生解析（P0）

### 1.1 四问产品准入论证（Mandatory 4-Question Gate）

| 闸门问题 | 严格书面论证 |
| :--- | :--- |
| **Q1. 真实用户场景与触发频次** | **闭环 Sprint 15 PGC 播放的最高频入口缺口**：(1) 用户想在 MiaoBili 看纪录片/电影/番剧（如搜“人生一串”“让子弹飞”“孤独摇滚”），目前搜索页只出 UGC 切片与解说，根本搜不到正片卡片，必须靠外部手动找 `ss/ep` ID；(2) B 站手机 App、微信、QQ 分享的视频/番剧/直播/UP 主链接 **90% 都是 `https://b23.tv/xxxxxx` 短链**，目前粘贴进搜索框或 `Ctrl+K` 完全无法识别跳转。两项均属每日高频刚需，与现有功能零重叠。 |
| **Q2. 数据完整性 100% 诚实** | **100% 真实官方服务端接口与 1:1 诚实分页**：复用现有 WBI 签名 `/x/web-interface/wbi/search/type`，独立对应 `search_type=media_bangumi`（番剧/国创）与 `search_type=media_ft`（纪录片/电影/电视剧/综艺），**不强行拼合两个独立分页接口**，每页游标与 `hasMore`/`total` 100% 真实；`b23.tv` / `bili2233.cn` 短链由 Rust 侧做**严格域名白名单 SSRF 安全重定向解析**（仅允许 `b23.tv`、`bili2233.cn` 起跳，且目标落地必须属于 `*.bilibili.com` 合法路径，绝不跟随任意外站）。 |
| **Q3. Core vs. Plugin 与 Law 6 边界** | **100% 纯血 B 站搜索与分享链接解析核心能力**：与任何音频插件或音乐概念零关联。 |
| **Q4. 三端像素成本、触屏可达性与默认关闭门槛** | **零新增顶栏入口、零新增设置开关**：仅在现有 `SearchPageView.vue` 的 `EditorialTabs` 将 2 个两字 Tab（`视频 \| UP 主`）扩展为 4 个两字 Tab（`视频 \| 番剧 \| 影视 \| UP 主`，总宽约 `208px`，在 `320px` 小屏手机上单行轻松容纳且留白充足，零换行零横向溢流）；`b23.tv` 复用现有搜索直达条与 `Ctrl+K` 快捷跳转行，静止态 **0 新增像素**。三端均经底栏/顶栏「搜索」一键直达。 |

### 1.2 功能与接口规格

1. **Rust 真实 WBI PGC 搜索接口（`native/core/src/infrastructure/bilibili.rs`）**：
   - 新增 `search_pgc(keyword: &str, kind: "bangumi" | "ft", page: u32, signer: &WbiSigner) -> Result<SearchPgcPage, BilibiliError>`：
     - 调用 `GET /x/web-interface/wbi/search/type`，WBI 签名参数：`keyword`、`page`、`search_type`（`"media_bangumi"` 或 `"media_ft"`）。
     - 精确解析 B 站官方字段：
       - `season_id`（`u64`，必填，过滤 `<= 0`）
       - `title`（清洗 `<em>` 高亮标签）
       - `cover`（经 `normalize_image_url` + `NativeMediaGateway` 安全代理）
       - `season_type_name`（如 `番剧` / `国创` / `纪录片` / `电影` / `电视剧` / `综艺`）
       - `areas`（地区，如 `中国大陆` / `日本`）、`pubtime`（年份）、`styles`（风格标签，最多取前 2 项静音展示）
       - `media_score.score`（评分 `> 0` 时展示，如 `9.6`）与 `media_score.user_count`
       - `index_show`（如 `全 12 集` / `更新至第 8 话`）或 `eps.len()`
       - `desc`（剧集简介，最多 2 行截断）
       - `badges`（仅取首条简洁文本如 `会员专享` / `独播`，以低饱和 `Surface-2` 静音文字展示，严禁高饱和彩色角标）
       - 分页诚实字段：`page`、`total`（`numResults`）、`has_more`（`page < numPages && !items.is_empty()`）。

2. **Rust SSRF-Safe `b23.tv` 短链解析接口（`native/core/src/infrastructure/bilibili.rs`）**：
   - 新增 `resolve_short_link(raw_url: &str) -> Result<ResolvedBiliLink, BilibiliError>`（IPC 方法 `link.resolveShort`）：
     - 严格入口校验：仅接受 `https://` 或 `http://` 且 host 严格等于 `b23.tv` 或 `bili2233.cn`（拒绝 IP、内网地址、非白名单域名、userinfo、非标准端口）。
     - 使用**禁用自动重定向**的 `reqwest` 客户端手动跟随最多 **3 跳**（`HEAD` 优先、若返回 `405`/`403` 自动回退 `GET` 且仅读响应头不拉大包体，单跳超时 `5s`），每一跳 `Location` 必须再次校验目标 host 属于 `b23.tv` / `bili2233.cn` / `*.bilibili.com` 明确白名单，拦截任何跳往第三方/内网域名的 SSRF 风险。
     - 将最终落地 URL 规范化解析为结构化目标（复用已有正则逻辑）：
       - 视频：`video`（`bvid`/`av` + 可选 `p` + 可选 `t`）→ `/video/:id`
       - 番剧影视：`pgc`（`ep<id>` / `ss<id>` + 可选 `t`）→ `/video/ep...|ss...`
       - 直播间：`live`（`roomId`）→ `/live/:roomId`
       - UP 主空间：`space`（`mid`）→ `/space/:mid`
       - 若落地为不支持页面（如活动页/专栏/付费课堂），诚实返回可识别错误提示「该短链指向暂不支持的 B 站页面」，绝不静默失败或白屏。

3. **前端搜索页与命令面板交互（Design System v3.0 工艺标准）**：
   - `SearchPageView.vue`：
     - `SEARCH_TABS` 升级为：`视频 (video)` | `番剧 (bangumi)` | `影视 (ft)` | `UP 主 (user)`（URL query `?tab=bangumi|ft` 同步支持，切 Tab 懒加载，各自独立维护分页游标与无感无限下滑 `useInfiniteScroll`）。
     - 新增 `SearchPgcCard.vue`（Design System v3.0 `Surface-1` 横排卡片，`12px` 圆角）：左侧 `3:4` 竖版高清封面（`8px` 圆角 + `1px` 内描边，纯摄影无叠字），右侧展示剧名、类型/年份/地区/集数元数据行（`tabular-nums`）、静音评分（如有）、最多 2 行简介，点击卡片直接进入 `/video/ss<seasonId>` 播放；`320px` 小屏紧凑排版零裁切。
   - `b23.tv` 粘贴体验：
     - 在 `bilibiliUrl.ts` 新增 `extractBilibiliShortLink(raw: string)`（支持带分享文案的整段复制，如 `【人生一串】 https://b23.tv/abc1234`）；
     - 用户在搜索框或 `Ctrl+K` 粘贴含 `b23.tv` 的文本时，立即出现柔和直达条「解析并打开 B 站短链 `b23.tv/…`」（按回车或点击触发 `link.resolveShort`，解析期间显示轻质 `loading` 状态，成功后直接跳转目标页，失败显示清晰错误原因）。

### 1.3 验收标准
- [ ] 在搜索页输入「人生一串」切至 `影视`、输入热门国创/番剧切至 `番剧`，均返回真实官方剧集卡片，点击直达 `/video/ss...` 正常起播与选集。
- [ ] 分页滚动无限加载真实翻页，切换 Tab 不互相污染游标，断网/无结果展示优雅错误态/空态。
- [ ] 在搜索框与 `Ctrl+K` 粘贴真实 `https://b23.tv/...` 分享文本（含视频、番剧、直播或空间短链），均能安全解析并直达对应页面；恶意域名（如 `https://b23.tv.evil.com/x` 或重定向到 `http://127.0.0.1`）被 Rust 白名单严格拒绝。
- [ ] `320px` 手机上 `视频 | 番剧 | 影视 | UP 主` 单行不换行、不溢流，`SearchPgcCard` 深浅双色层次清晰。

---

## 二、Pillar 2：「我的追番 / 追剧」真实云端清单（并入「收藏」）（P0）

### 2.1 四问产品准入论证（Mandatory 4-Question Gate）

| 闸门问题 | 严格书面论证 |
| :--- | :--- |
| **Q1. 真实用户场景与触发频次** | **修补 Sprint 15 留下的真实产品断点**：Sprint 15 在视频详情页上线了真实的 `追番 / 追剧` 按钮（`POST /pgc/web/follow/add\|del`），但用户点完「已追番」后，**站内没有任何地方可以查看自己的追番/追剧列表与续看进度**！追更一部 12 集纪录片或 24 集番剧的用户每天/每周打开应用都需要一眼找到“我追到哪一集了”，当前只能反复靠搜索找剧，体验严重割裂。 |
| **Q2. 数据完整性 100% 诚实** | **100% 真实 B 站服务端分页接口**：对接官方 `GET /x/space/bangumi/follow/list`（`vmid` + `type=1` 追番 / `type=2` 追剧 + `pn` + `ps=20`），直接展示官方返回的更新状态（`new_ep.index_show`）与真实云端观看进度（`progress`）；取消追番/追剧直接调用 Sprint 15 已有真实 `pgc_follow(season_id, false)` 接口并支持失败回滚。**绝不加任何假本地搜索框或前端筛选**！ |
| **Q3. Core vs. Plugin 与 Law 6 边界** | **100% 纯血 B 站账号内容库核心能力**：与本地收藏、B 站收藏夹、稍后再看自然构成完整的个人片单体系，零音乐/DSP 漂移。 |
| **Q4. 三端像素成本、触屏可达性与默认关闭门槛** | **零新增顶栏入口、零新增设置开关**：收纳于现有 `/favorites`（底栏/顶栏「收藏」）的第 4 个 Tab `追番追剧`（完整 4 Tab：`本地收藏 \| B 站收藏 \| 稍后再看 \| 追番追剧`，`EditorialTabs` 支持窄屏横向平滑滑动，在 `320px` 手机零横向页面溢流）；列表内采用 `追番 \| 追剧` 二态胶囊切换（直接对应服务端 `type=1 \| 2`）；零复古 `加载更多` 按钮，统一使用下拉刷新 + 真无限滚动。 |

### 2.2 功能与接口规格

1. **Rust 真实服务端接口（`native/core/src/infrastructure/bilibili.rs`）**：
   - 新增 `pgc_follow_list(mid: &str, follow_type: u8, page: u32, page_size: u32) -> Result<PgcFollowListPage, BilibiliError>`（IPC 方法 `pgc.followList`）：
     - 调用 `GET /x/space/bangumi/follow/list`，查询参数：`vmid=<当前登录用户 mid>`、`type=1`（追番）或 `2`（追剧）、`pn=<page>`、`ps=<page_size.clamp(1, 20)>`；未登录直接返回 `NotAuthenticated`。
     - 精确映射字段：
       - `season_id: u64`、`title: String`、`cover_url: String`（经媒体代理）
       - `season_type_name: String`（`番剧` / `国创` / `纪录片` / `电影` 等）
       - `areas: Vec<String>`、`badge: Option<String>`
       - `index_show: String`（如 `全 12 集` / `更新至第 8 话`）
       - `progress_text: String`（B 站原生 `progress` 字段，如 `看到第 3 话 04:12` 或 `尚未观看`）
       - `last_ep_id: Option<u64>`（来自 `progress` / `first_ep_info` 若有，用于精准直达续看）
       - `is_finish: bool`
       - 分页诚实字段：`page`、`total`、`has_more`（`page * page_size < total && !items.is_empty()`）。
   - 取消追番/追剧直接复用既有 `pgc.follow`（`POST /pgc/web/follow/del`）。

2. **前端「收藏 → 追番追剧」视图（`apps/web/src/pages/favorites/`）**：
   - `favorites/index.vue`：`FAVORITES_TABS` 扩展为：
     - `local`: `本地收藏`
     - `cloud`: `B 站收藏`（从 5 字精简为 4 字，使 4 个 Tab 在 `320px–390px` 手机上更舒展均衡）
     - `watch-later`: `稍后再看`
     - `bangumi`: `追番追剧`（支持 URL query `/favorites?tab=bangumi` 及 `Ctrl+K` 快捷命令「前往追番追剧」）。
   - 新增 `PgcFollowView.vue` & `usePgcFollowPage.ts`：
     - 未登录态：统一极简登录引导卡（与 `CloudFavoritesView` / `WatchLaterView` 保持一致）。
     - 顶栏工具条：左侧简洁二态切换 `追番`（`type=1`）| `追剧`（`type=2`）（`Surface-2` 胶囊分段），右侧 `tabular-nums` 总数（如 `共 14 部`）；**严禁添加假本地搜索框**。
     - 列表与手势：支持**下拉刷新**（`usePullToRefresh`）+ **无感无限下滑**（`useInfiniteScroll` + `UiSpinner`，仅出错显示行内“点击重试”）。
     - 剧集卡片（Design System v3.0 `Surface-1` 卡片）：
       - 左侧 `3:4` 纯摄影竖版封面（无叠字、`1px` 内描边）；
       - 右侧：剧名（2 行截断）、更新状态行（如 `纪录片 · 全 6 集`）、高亮静音进度行（如 `看到第 3 集 12:40`）；
       - 卡片右上角轻量 `···` `UiPopover`（与全站卡片菜单对齐）：唯一清晰操作 `取消追番` / `取消追剧`（乐观移除 + 调用真实 `pgc.follow(seasonId, false)` + 失败自动回滚并提示）。
     - 点击卡片直达 `/video/ss<seasonId>`（若 `last_ep_id` 存在且有效可直达 `/video/ep<lastEpId>`，无缝续看上次一集！）。
   - **跨页状态同步**：在视频播放页点击 `追番 / 取消追番` 成功后，标记 `PgcFollow` store 过期，切回「收藏 → 追番追剧」时自动刷新保持一致。

### 2.3 验收标准
- [ ] 已登录用户切到 `收藏 → 追番追剧`，可真实拉取并切换查看 `追番` 与 `追剧` 两类列表，正确展示更新状态与观看进度。
- [ ] 点击任一剧集卡片，无缝进入播放页并自动定位上次观看分集。
- [ ] 在视频页点「追番/追剧」后回到清单可见该剧；在清单卡片 `···` 点「取消追番/取消追剧」后真实同步 B 站服务端（断网时完整回滚并报错）。
- [ ] 未登录态展示友好去登录提示；无追番时展示克制空态（引导去搜索查找番剧影视）；`320px` 手机、Pad、Desktop 深浅双色 0px 溢流。

---

## 三、Pillar 3：图文 / 纯文字 / 转发动态真实评论区抽屉（`comment_id_str` + `comment_type`）（P0）

### 3.1 四问产品准入论证（Mandatory 4-Question Gate）

| 闸门问题 | 严格书面论证 |
| :--- | :--- |
| **Q1. 真实用户场景与触发频次** | **修复现存明显的交互死区与逻辑 Bug**：在 `/following`（关注动态）与 `/space/:mid`（UP 主动态 Tab）中，UP 主发布的图文动态、抽奖/公告/日常纯文字动态与转发动态占日常动态流的很大比例。当前 `DynamicFeedCard.vue:457-471` 上**每条非视频动态都画着一个评论图标和数字，却完全点不动**；更糟的是，转发某视频的动态点击评论按钮会错误跳进原视频评论区而不是这条转发动态自己的评论区！打通动态评论抽屉后，用户刷动态时可以顺手看热评、点赞、回复、发表评论，零跳转不丢浏览位置。 |
| **Q2. 数据完整性 100% 诚实** | **100% 真实 B 站官方动态评论标识与完整评论引擎**：从 B 站动态响应原生的 `basic.comment_id_str`（`oid`）与 `basic.comment_type`（`11` 图文 / `17` 文字与转发 / `12` 专栏 / `1` 视频等）直接获取真实评论区 ID；复用全站已验证的 `/x/v2/reply/wbi/main`、`/x/v2/reply/reply`、`/x/v2/reply/add`、`/x/v2/reply/action`、`/x/v2/reply/del`（仅将原硬编码的 `type=1` 参数化为 `reply_type`，默认仍为 `1` 完全向后兼容）。零假筛选、零假评论。 |
| **Q3. Core vs. Plugin 与 Law 6 边界** | **100% 纯血 B 站社区互动核心能力**：复用 `CommentSection` + `UiDrawer`，无任何插件依赖或音乐漂移。 |
| **Q4. 三端像素成本、触屏可达性与默认关闭门槛** | **卡片 0 新增像素、零新增页面、零新增顶栏、零新增设置开关**：仅仅让动态卡片底部**已经存在的评论图标按钮真正可点击**！点击后复用 Design System v3.0 既有 `UiDrawer`（桌面/Pad 右侧 `min(26rem, 90vw)` 抽屉、手机底部 `82dvh` 可下拉关闭 Bottom Sheet），关闭即回到原动态滚动位置，三端触屏手感极佳。 |

### 3.2 功能与接口规格

1. **Rust 动态评论字段解析与通用 `reply_type` 参数化（`native/core/src/infrastructure/bilibili.rs`）**：
   - `RawDynamicItem`（`bilibili.rs:6849`）补充解析：
     ```rust
     #[serde(default)]
     basic: Option<RawDynamicBasic>,
     ```
     提取 `comment_id_str: Option<String>`（转有效正整数 `oid`）与 `comment_type: Option<u32>`（有效非零正整数），并透传到 `DynamicFeedItem` Domain Model 与 IPC DTO。
   - **评论服务通用化（100% 向后兼容）**：
     - `comments_main`、`comments_replies`、`post_comment`、`like_comment`、`delete_comment` 均增加可选参数 `reply_type: Option<u32>`（缺省为 `1`，即原有视频评论，所有视频调用方零破坏）。
     - Rust 校验 `oid > 0` 且 `reply_type` 落在合法正整数白名单（如 `1, 11, 12, 14, 17, 19` 等已知 B 站评论业务类型，拒绝 `0` 或非法值）；注意 `oid` 可能超过 JS 32 位但安全落在 `u64` / 字符串范围（对于 `comment_type == 17`，`comment_id_str` 是 18–19 位动态雪花 ID，**超出 JS `Number.MAX_SAFE_INTEGER` (`2^53 - 1`)！**）。
     - **⚠️ 架构级关键防坑声明（必须写死在 PRD！）**：
       - **B 站 `type=17`（纯文字/转发动态）的 `comment_id_str` 是 18–19 位大整数（例如 `"987654321012345678"` > `9007199254740991`）！绝不可在 TypeScript 中用 `Number(commentIdStr)` 强转，否则会精度丢失导致 B 站返回 `-404` / 空评论区！**
       - 因此前后端 IPC 的 `oid` 必须支持**字符串传递 `oidStr: string`（纯十进制数字校验）**，Rust 侧解析为 `u64` 直接拼入 query/form！视频场景继续无缝兼容原有 `aid: number`。

2. **前端动态卡片与 `CommentSection` 复用（`apps/web/src/`）**：
   - `DynamicFeedCard.vue`：
     - 纯视频动态（`item.kind === av` 且有 `item.video`）：点击评论按钮继续跳转 `/video/:bvid?tab=comments`（方便边看视频边看评论）；
     - 图文（`draw`）、纯文字（`word`）、转发（`forward`）动态：只要 `item.commentOid && item.commentType` 有效，评论按钮变为**可点击交互按钮**（触发 `openDynamicComments(item)` 打开评论抽屉）；仅当后端确实未返回 `commentOid/commentType` 时回退只读计数。
     - 修复历史 Bug：转发视频的动态（`kind === forward`）现在点击评论打开的是**这条转发动态自身的评论区（`type=17`）**，而点击转发卡片内的视频本体仍进入原视频页！
   - `CommentSection.vue` & `commentsStore`：
     - 新增可选 props：`oid?: string | null`、`replyType?: number`（默认 `1`）、`forceShow?: boolean`（默认 `false`；抽屉内传入 `true`，即使用户在设置中隐藏了播放页默认评论区，主动点击动态评论按钮仍可正常查看）；
     - `commentsStore` 缓存 key 在 `replyType !== 1` 时使用隔离命名空间 `dyn:${replyType}:${oid}`（复用既有 20-key LRU 淘汰，绝不与视频 `bvid` 冲突）；
     - 完整支持：按热度 / 按时间排序、无限滚动加载更多、展开楼中楼、官方表情渲染、图片 Lightbox、点赞、发表主评论、回复楼中楼、删除自己评论、复制评论、点击评论内 BV/番剧链接站内跳转；
     - 评论发布/删除成功后，同步乐观更新当前动态卡片上的 `commentCount`（`+1` / `-1`），关闭抽屉后卡片数字即时反映！
   - `DynamicFeedList.vue`：
     - 在列表层内置单一懒挂载 `<UiDrawer v-if="activeCommentItem" :title="drawerTitle" @close="closeCommentDrawer">`，供 `/following` 与 `/space/:mid`（UP 主动态 Tab）**零重复代码共享**！
     - 抽屉标题显示 `评论 · {count}`（传入 `CommentSection` `hideHeading` 杜绝重复标题！遵循 Design System v3.0 Part A 第 3 条硬规则！）；
     - 抽屉内点击某条评论中的 BV/番剧链接或用户头像跳转时，自动关闭抽屉防止路由切换后残留遮罩。

### 3.3 验收标准
- [ ] 在 `/following` 与 `/space/:mid` 的「动态」Tab 中，点击图文动态（`type=11`）、纯文字动态（`type=17`，18–19 位大整数 `oid`）、转发动态（`type=17`）的评论按钮，均正确打开 `UiDrawer` 并加载真实 B 站评论与楼中楼（绝不发生 JS 大整数精度截断！）。
- [ ] 在动态评论抽屉内完成排序切换、点赞、发表评论/回复、删除自己的评论，动态卡片评论数实时更新；未登录态给出清晰「去登录」引导。
- [ ] 纯视频动态点击评论仍平滑跳至 `/video/:bvid?tab=comments`；抽屉内点击评论头像/视频引用会先干净关闭抽屉再跳转。
- [ ] 即使用户在设置中关闭了「播放页显示评论区」，主动点击动态评论按钮仍正常加载展示。
- [ ] 桌面端/Pad 右侧抽屉与手机 `320px/390px` 底部 Bottom Sheet（含 `safe-area-inset-bottom` 与下拉关闭）无重复标题、无溢流、无滚动 `backdrop-filter`。

---

## 四、明确不做的事（Non-Goals / 纪律防线）

1. ❌ **不做**关注页按 UP 分组前端过滤（B 站动态流接口不支持 `tagid`，绝不碰 Q2 假本地过滤红线）。
2. ❌ **不做**重复立项的 `view_points` 章节或弹幕发送（源码已核实均已上线）。
3. ❌ **暂不做**高能进度条曲线 `pbp`（非主站核心接口且新增设置开关，排入后续按需备选池）。
4. ❌ **不做**动态转发/发动态编辑功能（写操作复杂且触发频次远低于看动态与评论）。
5. ❌ **不做**任何新增顶栏导航项、音频 DSP 插件或音乐/K 歌概念（严守 Law 1 & Law 6）。

---

## 五、质量、设计工艺与性能硬门槛（Release Ship Gate）

Sprint 16 合入 `main` 前必须全部通过：
1. **Design System v3.0 视觉验收（`docs/design/ui-craft-skill.md`）**：
   - `npm --prefix apps/web run check:ui-rules` **100% PASS**；
   - 三端（Desktop `1440×900`、Pad `1138×710` & `710×1138`、Phone `320×640` & `390×844`）深浅双色视觉评分 **`>= 90 / 100`**，0 项 Part A 一票否决违例（特别核验动态评论抽屉无重复标题、`320px` 搜索 4 Tab 与收藏 4 Tab 零溢流）。
2. **性能零卡顿与安全门禁**：
   - `tool/perf-audit.mjs` **`EXIT_CODE: 0`**（12/12 组合锁定 `60fps / rAF p99 <= 20ms`、`0` LongTasks `> 50ms`、50 次路由切换堆增长 `<= 15%`）；
   - `b23.tv` 短链解析通过 Rust 单元测试覆盖 SSRF 防护矩阵（非白名单域名、内网 IP、超 3 跳重定向、非 HTTP 协议全部拒绝）；
   - `oidStr` 19 位雪花大整数（> `2^53 - 1`）在 Rust 与 Web 单元测试中零精度丢失。
3. **Xiaomi Pad 5 Pro 真机全链路实测**：
   - 真机搜索「人生一串」切至 `影视` → 点击进入播放 → 点「追剧」→ 切至 `收藏 → 追番追剧` 看到该剧并点击续看 → 取消追剧闭环；
   - 真机搜索框粘贴真实 `b23.tv` 短链直达目标页；
   - 真机 `/following` 点击真实图文动态（`type=11`）与纯文字/转发动态（`type=17`）打开评论抽屉并加载真实热评与楼中楼，`0` 崩溃、`0` 控制台错误。
