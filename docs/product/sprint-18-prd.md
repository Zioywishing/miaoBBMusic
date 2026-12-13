# MiaoBili Sprint 18 PRD — 消息精准定位闭环、UP 主公开收藏夹与订阅闭环、搜索分区与每周必看期数

- **分支**：`sprint/18-bili-core-polish`（基于 `main` `0d94117`）
- **日期**：2026-12-14
- **产品合规基线**：
  - 《MiaoBili 产品宪法》Law 1–6（`docs/sprints/product-principles.md` v2.1）
  - 《MiaoBili 产品需求论证铁律（4 问准入门槛）》（`docs/product/feature-rigor-audit.md` 第四章）
  - 《MiaoBili Studio UI/UX Craft Skill》（`docs/design/ui-craft-skill.md` Design System v3.0）
- **核心原则**：先实地查源码、绝不重复立项、绝不造假筛选、零新增顶栏、零新增设置开关，聚焦 **3 个 100% 真实服务端驱动的 B 站核心闭环支柱**。

---

## 0. 最新 `main`（`0d94117`）实地源码盘点与候选淘汰记录

撰写本 PRD 前已对 `kubuntu` 代码库完成逐文件只读核验，明确排除已建成能力与低频装饰项：

| 候选方向 | 实地源码排查证据 | 最终裁决 |
| :--- | :--- | :--- |
| **B 站 UGC 视频合集（`ugc_season`）+ UP 主空间合集/系列** | `native/core/src/infrastructure/bilibili.rs:4371` (`space_collections` `/x/polymer/web-space/seasons_series_list`)、`L4486` (`space_collection_archives`)、`apps/web/src/components/video/WatchQueuePanel.vue`、`apps/web/src/pages/space/components/SpacePageView.vue` **已完整上线** | ❌ **淘汰（已建成，严禁重复立项）** |
| **精确时间戳空降（`?t=<sec>`）、`MM:SS` 点击 seek、复制带进度链接** | `apps/web/src/utils/bilibiliUrl.ts`、`apps/web/src/components/comments/richText.ts`、`VideoDetailView.vue`、`VideoInteractBar.vue` **已完整上线** | ❌ **淘汰（已建成，严禁重复立项）** |
| **热门发现页 14 榜（全站热门 / 每周必看 / 入站必刷 / 11 分区）** | `apps/web/src/pages/ranking/hooks/useRankingPage.ts`、`bilibili.rs:2065` (`ranking_board`) **已完整上线** | ❌ **淘汰（已建成，严禁重复立项）** |
| **视频实时在线人数 / UP 置顶代表作 / 悄悄关注** | 经 `native/core/src` 核查均未实现，但属低频装饰性信息或极小众功能，远不如真实交互死链与功能断点迫切 | ⏸️ **淘汰入 Non-Goals** |
| **消息中心全链路精准定位闭环（`?rpid=&root=` + 动态评论抽屉）** | 实测两处明确断点：`useMessagesPage.ts:260-283` 点击动态通知跳去了陌生人空间，视频通知传 `?rpid=` 但 `CommentSection.vue` 从未消费；`bilibili.rs:8159-8196` `MessageTarget` 未透传 `replyType` 与字符串 `oidStr` | ✅ **入选 Pillar 1（P0）** |
| **UP 主空间「公开收藏夹」+ 云端收藏夹「订阅 / 取消订阅」闭环** | `CloudFavoritesView.vue:194-228` 已展示 `订阅的收藏夹`，但全仓 `x/v3/fav/folder/unfav` 与 `fav` 为 **0 hits**，无法订阅他人收藏夹也无法取消订阅；`SpacePageView.vue` 仅 `投稿 \| 合集 \| 动态`，缺 `收藏` Tab | ✅ **入选 Pillar 2（P0）** |
| **视频搜索「分区筛选 (`tids`)」+ 排行榜「每周必看」往期期数选择** | `bilibili.rs:538` 硬编码 `("tids", "0")` 无法按分区筛视频；`bilibili.rs:1994-2016` 已拉取 `/x/web-interface/popular/series/list` 全部期数却直接丢弃只取最新 1 期 | ✅ **入选 Pillar 3（P0）** |

---

## 一、Pillar 1：消息中心全链路精准定位闭环（视频评论精准高亮 + 动态通知直开评论抽屉）（P0）

### 1.1 四问产品准入论证（Mandatory 4-Question Gate）

| 闸门问题 | 严格书面论证 |
| :--- | :--- |
| **Q1. 真实用户场景与触发频次** | **修复现存两处明显交互断点**：(1) 用户在消息中心看到「某人回复了你的评论 / @了你 / 赞了你的评论」，点击视频类通知目前直接落到几千条评论的顶部，根本找不到目标回复；(2) 点击动态类通知（图文/纯文字/转发）目前直接跳进陌生人 UP 主空间，完全看不到那条动态的评论互动！这两项修复直接把 Sprint 12 消息中心 + Sprint 16 动态评论抽屉真正闭环成可用体验。 |
| **Q2. 数据完整性 100% 诚实** | **100% 真实服务端直取，严禁翻页扫描造假**：视频与动态目标评论均不靠扫描 50 页分页来碰运气，若第 1 页未命中，直接调用既有真实服务端接口 **`/x/v2/reply/reply`**（`comments_replies_typed`，参数 `oidStr + replyType + root`）精准取回该根评论与楼中楼回复列表；若原评论已被删除/折叠（`-404` / `12022` / `root == None`），诚实展示轻提示「原评论可能已被删除或折叠」且不阻塞正常评论浏览；动态 `oid` 全链路采用 **十进制字符串 `oidStr`** 透传（严防 `type=17` 18–19 位雪花 ID 经 JS `Number` 截断）。 |
| **Q3. Core vs. Plugin 与 Law 6 边界** | **100% 纯血 B 站社区通知与评论互动核心能力**：复用既有 `CommentSection`、`UiDrawer` 与 `/x/v2/reply/*`，零插件耦合、零音乐/K 歌漂移。 |
| **Q4. 三端像素成本、触屏可达性与默认关闭门槛** | **静止态 0 新增像素、0 新增顶栏、0 新增设置开关**：仅在由消息通知携带定位上下文进入时，于 `CommentSection` 顶部呈现 1 张可一键关闭的「定位评论」高亮卡（`Surface-1` + 柔和 `--accent` 左侧/细描边提示）；动态类消息在 `/messages` 内原地呼出 `UiDrawer`（桌面/Pad 右抽屉、手机底部 `82dvh` Bottom Sheet，传 `hideHeading` 杜绝重复标题），三端触屏自然直达且不丢消息列表滚动位置。 |

### 1.2 功能与接口规格

1. **Rust `MessageTarget` 补全与高精度字段透传（`native/core/src/infrastructure/bilibili.rs:8159-8196`）**：
   - 扩展 `MessageTarget` Domain Model 与 IPC DTO（保持向后兼容）：
     - `oid_str: Option<String>`：当 `item.subject_id > 0` 时以 `item.subject_id.to_string()` 透传（避免 TS `number` 丢失 18–19 位动态雪花 ID 精度！）；
     - `reply_type: Option<u32>`：依据 `item.business_id` 映射合法正整数（`1` 视频、`11` 图文动态、`17` 文字/转发动态、`12` 专栏等；当 `kind == "video"` 且 `business_id == 0` 时默认 `1`）；
     - 保留已有 `rpid`（`source_id`）、`root_rpid`（`root_id`）、`bvid`、`aid`、`title`、`cover_url`、`uri`。
   - 确认 `RawMsgFeedTarget` 的 `subject_id` / `root_id` / `source_id` 均为 `u64` 宽容反序列化，并在 IPC 侧为 `rpidStr` / `rootRpidStr` 或安全数字保真（若 `rpid` 可能超 `2^53 - 1` 亦一并字符串安全透传）。

2. **视频通知 → `VideoDetailView` + `CommentSection` 精准定位高亮**：
   - `useMessagesPage.ts` 点击视频类通知（`target.bvid` 存在）时，导航至：
     `/video/:bvid?tab=comments&rpid=<rpid>`（当 `target.rootRpid` 存在且 `!== target.rpid` 时附带 `&root=<rootRpid>`）。
   - `VideoDetailView.vue` / `pages/video-detail/index.vue`：
     - 解析路由 query `rpid` 与 `root`，当检测到 `?tab=comments` 或 `?rpid=` 时自动切到「评论」Tab（桌面右侧栏 + 移动端 Tab 同步生效），并透传 `focusRpid`、`focusRootRpid` 至 `CommentSection.vue`（且传入 `forceShow` 使定位跳转不受默认隐藏设置阻断）。
   - `CommentSection.vue` 精准定位状态机（100% 真实服务端数据）：
     - 设目标根评论 `targetRoot = focusRootRpid || focusRpid`、高亮目标 `targetRpid = focusRpid`。
     - **路径 A（第 1 页已命中）**：在当前已加载主评论中匹配 `item.rpid === targetRoot` → 若 `targetRpid !== targetRoot` 自动调用展开该条楼中楼 → 平滑滚动至目标评论并施加柔和 `is-focused` 高亮态。
     - **路径 B（第 1 页未命中，热门视频常态）**：自动调用真实服务端 `services.comments.replies({ oidStr, replyType, root: targetRoot, page: 1 })` → 在评论列表顶部渲染独立的「定位评论」区块（`Surface-1` 容器，`12px` 圆角，头部含轻质标签「来自消息通知」与右侧「收起定位」按钮）：
       - 完整展示该 `root` 主评论及其楼中楼回复（自动高亮精确命中的 `targetRpid`，支持加载更多楼中楼）；
       - 完整支持点赞、回复、复制、删除自己评论、查看图片 Lightbox、点击时间戳/BV 跳转；
       - 点击「收起定位」关闭置顶定位卡并清理路由 `rpid`/`root` 参数（`router.replace`）。
     - **路径 C（原评论已删除/不可见）**：若服务端返回 `-404` / `12022` / `root == null`，在评论区顶部展示 1 条可关闭的轻柔提示「原评论可能已被删除或折叠」，正常主评论流照常加载。

3. **动态类通知 → `MessagesPageView` 原地打开动态评论抽屉**：
   - `useMessagesPage.ts` 点击 `target.kind === dynamic`（且 `target.oidStr` 与 `target.replyType` 有效）的通知时：
     - **不再错误跳去陌生人空间！** 改为在 `MessagesPageView.vue` 原地打开懒挂载 `<UiDrawer :title="drawerTitle" @close="closeDynamicDrawer">`，内嵌复用 `<CommentSection :video-id="drawerKey" :oid="target.oidStr" :reply-type="target.replyType" :focus-rpid="target.rpid" :focus-root-rpid="target.rootRpid" hide-heading force-show />`；
     - 在抽屉内完整支持精准定位高亮回复、展开楼中楼、点赞、回复、发表评论与删评；点击抽屉内用户头像或视频链接先干净关闭抽屉再跳转。
   - 仅当通知确实既无 `bvid` 也无可用 `oidStr + replyType`（如纯系统/无载体通知）时，才回退到原有 `actorMid` 空间跳转或只读行。

### 1.3 验收标准
- [ ] 在 `/messages` 点击视频评论回复/`@`/点赞通知，自动打开目标视频并切至「评论」Tab，精准高亮目标评论（无论在第 1 页还是第 100 页；楼中楼自动展开并高亮子回复），可一键「收起定位」并清除 URL 参数。
- [ ] 在 `/messages` 点击图文（`type=11`）或纯文字/转发（`type=17`，18–19 位大整数 `oidStr`）动态通知，原地拉起 `UiDrawer` 加载真实动态评论并定位高亮目标回复，不再错误跳往陌生人空间。
- [ ] 若原评论已删除，显示清晰温和提示「原评论可能已被删除或折叠」，不报错崩溃、不阻断下方评论流。
- [ ] 桌面/Pad 右抽屉与手机 `320px` 底部 Bottom Sheet 均无重复标题、无溢流、无滚动 `backdrop-filter`。

---

## 二、Pillar 2：UP 主空间「公开收藏夹」浏览与云端收藏夹「订阅 / 取消订阅」闭环（P0）

### 2.1 四问产品准入论证（Mandatory 4-Question Gate）

| 闸门问题 | 严格书面论证 |
| :--- | :--- |
| **Q1. 真实用户场景与触发频次** | **补齐 Sprint 15 云端收藏夹「订阅」半闭环 + 丰富 UP 主空间探索**：(1) Sprint 15 已在 `CloudFavoritesView` 展示「订阅的收藏夹」，但站内**既不能订阅别人整理的优质收藏夹，也不能取消已订阅的收藏夹**，用户必须切回官方 B 站操作；(2) 逛精选分享类、教程类、影视/科普类 UP 主空间时，浏览其公开收藏夹并一键「播放全部 / 订阅收藏夹」是 B 站极高频的发现与收藏习惯。 |
| **Q2. 数据完整性 100% 诚实** | **100% 真实 B 站官方读写接口与严格隐私边界**：UP 主公开收藏夹调用真实 `GET /x/v3/fav/folder/created/list?up_mid=<mid>&pn=<page>&ps=20`（服务端只返回公开夹；若 UP 主隐藏隐私或返回 `22115`/空列表，诚实提示「该 UP 主未公开收藏夹」）；进入文件夹详情复用既有真实 `cloud_favorite_resources`（`/x/v3/fav/resource/list`，含真实服务端翻页）；订阅调用真实 `POST /x/v3/fav/folder/fav`（`media_id + csrf`），取消订阅调用真实 `POST /x/v3/fav/folder/unfav`（`media_id + csrf`）。他人收藏夹在全站严格只读（绝不显示编辑/删除/移出视频按钮）。 |
| **Q3. Core vs. Plugin 与 Law 6 边界** | **100% 纯血 B 站创作者空间与云端收藏核心能力**：零插件耦合、零“歌单”等音乐残留文案。 |
| **Q4. 三端像素成本、触屏可达性与默认关闭门槛** | **0 新增顶栏入口、0 新增设置开关**：(1) `SpacePageView` 的 `EditorialTabs` 由 3 个两字 Tab 扩展为 4 个两字 Tab（`投稿 \| 合集 \| 收藏 \| 动态`，总宽约 `188px`，`320px` 小屏单行轻松容纳零溢流，严格点击懒加载）；(2) `CloudFavoritesView` 仅在既有 `···` `UiPopover` 中为 `ownership === collected` 增加 1 项「取消订阅」（头部零新增按钮）。三端均从 UP 主主页或「收藏 → B 站收藏」自然直达。 |

### 2.2 功能与接口规格

1. **Rust 后端接口（`native/core/src/infrastructure/bilibili.rs`）**：
   - 新增 `space_favorite_folders(&self, mid: &str, page: u32, page_size: u32) -> Result<SpaceFavoriteFoldersPage, BilibiliError>`（IPC `space.favorites`）：
     - 调用 `GET /x/v3/fav/folder/created/list?up_mid=<mid>&pn=<page>&ps=<ps.clamp(1, 20)>`（支持未登录访客浏览公开夹；登录态下同时准确识别是否已订阅）；
     - 过滤掉 `id == 0` 及非公开项（若他人空间 `is_private == true`），显式处理隐私错误码 `22115` → `privacy_hidden: true`；
     - 返回 `{ items: CloudFavoriteFolder[], page, total, has_more, privacy_hidden }`。
   - 新增 `cloud_favorite_subscribe(&self, folder_id: u64) -> Result<(), BilibiliError>`（IPC `fav.cloud.subscribe`）：
     - `POST /x/v3/fav/folder/fav`（Form：`media_id`, `csrf`；需登录态，服务端已订阅亦优雅视为成功）。
   - 新增 `cloud_favorite_unsubscribe(&self, folder_id: u64) -> Result<(), BilibiliError>`（IPC `fav.cloud.unsubscribe`）：
     - `POST /x/v3/fav/folder/unfav`（Form：`media_id`, `csrf`；需登录态）。
   - **订阅状态识别**：在 `cloud_favorite_resources`（`/x/v3/fav/resource/list`）的 `CloudFavInfoRaw` 补充解析 `fav_state: i32`（`1` 表示当前账号已订阅该收藏夹），随 `CloudFavoriteResourcesPage` 返回 `is_subscribed: bool`，确保点进任意 UP 主公开收藏夹即可准确展示「订阅收藏夹 / 已订阅」真实状态！

2. **前端 UP 主空间「收藏」Tab（`SpacePageView.vue` & `useSpacePage.ts`）**：
   - `SPACE_TABS` 更新为：`投稿 (videos)` | `合集 (collections)` | `收藏 (favorites)` | `动态 (dynamics)`（严格懒加载，仅切换到 `收藏` Tab 时才发起 `space.favorites`）。
   - **一级列表（公开收藏夹网格）**：复用与「合集」一致的 Design System v3.0 `Surface-1` 卡片网格（`16:9` 封面 + 收藏夹名 + `共 N 个视频`），支持无限滚动；若 `privacyHidden` 显示「该 UP 主未公开收藏夹」，若空显示「该 UP 主暂无公开收藏夹」。
   - **二级钻取（收藏夹视频列表）**：
     - 顶部返回条「返回收藏夹列表」+ 标题 + 简介 + 副信息（`共 N 个视频`）；
     - 操作按钮：柔和胶囊「播放全部」+ 轻质「加入队列」+ **仅在查看他人空间（`!isSelf`）时展示**「订阅收藏夹 / 已订阅」按钮（点击未登录提示去登录；已登录实时调用 `fav.cloud.subscribe` / `unsubscribe`，成功后同步标记 `cloudFavoritesStore` 刷新）；
     - 视频网格复用 `VideoTile`（无移出菜单，严格只读）+ 真无限滚动（`useInfiniteScroll` + `UiSpinner`）。

3. **前端云端收藏夹「取消订阅」（`CloudFavoritesView.vue` & `useCloudFavoritesPage.ts`）**：
   - 在 `CloudFavoritesView.vue` 详情头部的现有 `···` `UiPopover` 中：
     - 当 `selectedFolder.ownership === collected` 时，在「导入到本地」「刷新收藏夹」下方增加 1 项危险语义操作：**「取消订阅」**；
     - 点击弹出 `UiDialog` 确认框（「确定取消订阅「{title}」吗？取消后将从你的订阅收藏夹列表中移除。」）；
     - 确认后调用真实 `services.cloudFavorites.unsubscribe(folder.id)`，成功后立即从 `订阅的收藏夹` 移除并平滑切换选中首个可用收藏夹，失败诚实报错且保留原状态。

### 2.3 验收标准
- [ ] 在任意公开收藏夹的 UP 主空间切至「收藏」Tab，正常懒加载公开收藏夹网格；点入收藏夹可浏览分页视频、一键「播放全部 / 加入队列」。
- [ ] 在他人 UP 空间收藏夹点击「订阅收藏夹」真实同步 B 站，切回 `收藏 → B 站收藏` 的「订阅的收藏夹」分组立刻可见该夹；点击 `··· → 取消订阅` 二次确认后真实同步移除。
- [ ] 访问隐藏收藏夹隐私的 UP 主空间时，显示温和准确的「该 UP 主未公开收藏夹」；未登录点击「订阅」给出登录引导。
- [ ] `320px` 手机上空间 4 Tab 单行不换行、零横向溢流，钻取视图与 `CloudFavoritesView` 深浅双色工艺一致。

---

## 三、Pillar 3：视频搜索「分区筛选 (`tids`)」与排行榜「每周必看」真实往期期数选择（P0）

### 3.1 四问产品准入论证（Mandatory 4-Question Gate）

| 闸门问题 | 严格书面论证 |
| :--- | :--- |
| **Q1. 真实用户场景与触发频次** | **补齐发现与搜索两处“服务端已就绪却被前端写死”的高频遗憾**：(1) 搜索宽泛关键词（如“攻略”“教程”“混剪”“评测”“现场”“纪录片”）时，B 站用户习惯按分区（动画/游戏/知识/科技/音乐/生活/美食/影视/纪录片/鬼畜）精准收窄结果，目前 `bilibili.rs:538` 直接把 `tids` 写死为 `"0"`；(2) `/ranking` 的「每周必看」是 B 站最受欢迎的精选策划榜单之一（已连载 300+ 期且附带官方推荐语），但目前 `bilibili.rs:1994-2016` 每次拉完完整往期列表后直接丢弃、把用户锁死在最新 1 期，想回看上周或往期精选完全无能为力！ |
| **Q2. 数据完整性 100% 诚实** | **100% 真实 B 站官方服务端参数与数据**：搜索分区筛选直传官方 WBI `/x/web-interface/wbi/search/type` 原生 `tids` 参数（零前端过滤）；「每周必看」往期列表直读官方 `/x/web-interface/popular/series/list`（完整期号、标题与日期）并按选定期号调用 `/x/web-interface/popular/series/one?number=<N>`，100% 诚实分页与真实编辑推荐语。 |
| **Q3. Core vs. Plugin 与 Law 6 边界** | **100% 纯血 B 站全分区检索与全站热门策划能力**：覆盖动画/游戏/知识/科技/音乐/生活/美食/影视/纪录片/鬼畜全站核心分区，无任何单一音乐倾向或插件依赖。 |
| **Q4. 三端像素成本、触屏可达性与默认关闭门槛** | **0 新增顶栏入口、0 新增设置开关**：(1) 搜索「分区」仅在「视频」搜索结果态的既有筛选区增加 1 行紧凑单行横向可滚胶囊（`36px` 高，空态与番剧/影视/直播/UP 主 Tab 下 `0 DOM`），纳入既有 `重置筛选`；(2)「每周必看」期数选择器直接替换 `.ranking-toolbar` 左侧既有纯文本期数标签位置为 1 个紧凑 `UiSelect`（**0 新增垂直行，其余 13 个榜单 0 DOM！**）。三端均可直接触控操作，零溢流。 |

### 3.2 功能与接口规格

1. **视频搜索真实分区筛选（`tids`）**：
   - **Rust（`bilibili.rs:512-563`）**：
     - `search_videos_filtered` 新增可选参数 `tid: Option<u32>`（缺省 `0`，白名单校验防非法值），替换原硬编码 `("tids", "0")` 为真实 `tid.to_string()`，IPC `search.videos` 同步接受可选 `tid?: number`。
   - **官方核心分区清单（与 B 站全站分区 ID 严格一致）**：
     - `0`: 全部、`1`: 动画、`4`: 游戏、`36`: 知识、`188`: 科技、`3`: 音乐、`160`: 生活、`211`: 美食、`181`: 影视、`177`: 纪录片、`119`: 鬼畜、`129`: 舞蹈、`234`: 运动、`223`: 汽车（共 14 项精炼高频主分区，与 `/ranking` 分区体系一致）。
   - **前端（`SearchPageView.vue` / `useSearchPage.ts` / `stores/search.ts`）**：
     - 仅在 `activeTab === video` 的 `.filter-panel` 增加第 3 行 `分区` 单行横向平滑滚动胶囊条（`overflow-x: auto; scrollbar-width: none; data-no-pull-refresh`，桌面与触屏均流畅）；
     - 同步 URL query `?tid=<id>`（`0` 时省略），纳入 `hasActiveFilters`（`order !== totalrank || duration !== 0 || tid !== 0`）并由现有「重置筛选」一键归零；
     - 切换分区立刻重置页码并向服务端重新请求第 1 页。

2. **排行榜「每周必看」真实往期期数选择器**：
   - **Rust（`bilibili.rs:1978-2084`）**：
     - 新增 `weekly_series_list(&self) -> Result<Vec<WeeklySeriesIssue>, BilibiliError>`（IPC `feed.weeklyIssues`，带 30 分钟内存缓存）：调用 `GET /x/web-interface/popular/series/list` 返回全部期数 `{ number: u32, subject: String, name: String, label: String }`（按期号倒序，最新期在前）。
     - 升级 `ranking_board(&self, board: &str, page: u32, weekly_number: Option<u32>)`（IPC `feed.ranking` 接受可选 `weeklyNumber?: number`，默认 `None` 完全向后兼容）：当 `board == "weekly"` 且 `weekly_number` 有效时，直接请求 `/x/web-interface/popular/series/one?number=<N>`，省去重复查 list；仅在 `weekly_number == None` 时取最新一期。
   - **前端（`RankingPageView.vue` & `useRankingPage.ts`）**：
     - 仅当 `activeBoard === weekly` 时，懒加载一次 `feed.weeklyIssues`（其余 13 个榜单 0 请求、0 DOM）；
     - 在 `.ranking-toolbar` 左侧将原本的纯文本期数标题渲染为紧凑 `UiSelect`（Design System v3.0 `Surface-2`，展示格式如 `第 295 期 · 04.04 - 04.10` 或 B 站原生 `name`，并在副文案展示该期 `subject` 主题名，零额外行膨胀）；
     - 选择任意往期立即加载该期完整榜单与官方 `editorialNote` 推荐语，同步 URL query `?board=weekly&issue=<number>`，支持下拉刷新与「播放榜单」。

### 3.3 验收标准
- [ ] 在搜索页搜索「教程」并点击分区胶囊「知识」或「科技」，结果真实按服务端 `tids` 更新，刷新 URL（`?q=教程&tid=36`）保持状态；点击「重置筛选」同步重置排序、时长与分区；在 `320px` 手机横滑分区条无页面横向溢流。
- [ ] 在 `/ranking` 切至「每周必看」，工具栏出现期数下拉选择框，切换到任意往期（如前 5 期或更早），立即加载该期真实视频与官方推荐语；切回「全站热门 / 入站必刷 / 动画」等其他 13 个榜单时，期数选择器完全消失（0 DOM）。
- [ ] 深浅双色、Desktop / Pad / `320px` Phone 下筛选区与榜单工具栏对齐紧凑、无截断、无溢流。

---

## 四、明确不做的事（Non-Goals / 纪律防线）

1. ❌ **不做**重复立项的 UGC 合集、UP 空间合集、时间戳空降、14 榜排行榜（源码均已核实上线）。
2. ❌ **不做**任何前端假搜索/假筛选（消息评论定位直走 `/x/v2/reply/reply`，搜索分区直传 `tids`，每周必看直走 `series/one`）。
3. ❌ **不做**云端收藏夹跨夹批量多选移动/复制（低频复杂交互，避免引入重型多选态栏）。
4. ❌ **不做**视频实时在线人数、UP 主置顶/代表作、悄悄关注、私信聊天室。
5. ❌ **不做**任何新增顶栏导航项、新增设置开关、音频 DSP 插件或音乐/K 歌概念（严守 Law 1 & Law 6）。

---

## 五、质量、设计工艺与性能硬门槛（Release Ship Gate）

Sprint 18 合入 `main` 前必须全部满足：
1. **Design System v3.0 视觉工艺验收（`docs/design/ui-craft-skill.md`）**：
   - `npm --prefix apps/web run check:ui-rules` **100% PASS**；
   - 三端（Desktop `1440×900`、Pad `1138×710` & `710×1138`、Phone `320×640` & `390×844`）深浅双色视觉评分 **`>= 90 / 100`**，0 项 Part A 一票否决违例（重点核验消息动态抽屉无重复标题、空间 4 Tab `320px` 单行零溢流、搜索分区条与每周必看 `UiSelect` 对齐整洁）。
2. **性能与精度安全门禁**：
   - `tool/perf-audit.mjs` **`EXIT_CODE: 0`**（12/12 组合锁定 `60fps / rAF p99 <= 20ms`、`0` LongTasks `> 50ms`、50 次路由切换堆增长 `<= 15%`）；
   - Rust & Web 单元测试覆盖：消息 `oidStr` 19 位雪花 ID 零精度丢失、`CommentSection` 第 1 页命中 vs 服务端 `/x/v2/reply/reply` 精准定位 vs 已删除优雅降级、收藏夹 `fav/unfav` 与 `22115` 隐私态、`search_videos_filtered` `tids` 透传、每周必看 `weekly_number` 路由同步。
3. **Xiaomi Pad 5 Pro 真机全链路实测**：
   - 真机 `/messages` 点击真实视频回复通知 → 精准定位高亮目标评论（含楼中楼）并可收起；点击真实动态通知 → 原地打开 `UiDrawer` 加载真实动态评论；
   - 真机访问公开收藏夹 UP 主空间 → 切「收藏」Tab → 钻入收藏夹 → 点「订阅收藏夹」→ 回 `收藏 → B 站收藏` 验证出现 → 点「取消订阅」清理复原；
   - 真机搜索页按分区筛选验证不同 `tids` 返回不同真实结果 + `/ranking`「每周必看」切换 2 个不同往期期数验证真实期数与推荐语，`0` 崩溃、`0` 控制台错误。
