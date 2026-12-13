# MiaoBili Sprint 17 PRD — 云端历史全类型管理、直播搜索与分区广场、空间关注关系管理

- **分支**：`sprint/17-bili-core-next`（基于 `main` `14fdfb0`）
- **日期**：2026-12-14
- **产品合规基线**：
  - 《MiaoBili 产品宪法》Law 1–6（`docs/sprints/product-principles.md` v2.1）
  - 《MiaoBili 产品需求论证铁律（4 问准入门槛）》（`docs/product/feature-rigor-audit.md` 第四章）
  - 《MiaoBili Studio UI/UX Craft Skill》（`docs/design/ui-craft-skill.md` Design System v3.0）
- **选型纪律**：先盘点源码、严禁重复立项、严禁假本地过滤、宁缺毋滥，精准锁定 **3 个最高频且 100% 由真实 B 站服务端接口驱动的 P0 核心缺口**。

---

## 0. 最新 `main`（`14fdfb0`）源码只读盘点与淘汰记录

在撰写本 PRD 前，已完成对 `bilibili.rs` 及 `apps/web/src/` 的全面只读核验，明确排除已实现项与低优先级项：

| 候选方向 | 源码只读核验结果 | 最终裁决 |
| :--- | :--- | :--- |
| **UP 主空间投稿服务端搜索与排序** | `bilibili.rs:2569`（`/x/space/wbi/arc/search` 支持 `keyword` + `order=pubdate\|click\|stow`）与 `SpacePageView.vue:252-270` **已完整上线** | ❌ **排除（已存在，严禁重复立项）** |
| **直播间发弹幕 / 切画质 / 关注主播 / 自动隐控 / 关注开播分页** | `bilibili.rs:4424, 4687`、`LiveRoomView.vue:23-95` **已完整上线** | ❌ **排除（已存在，严禁重复立项）** |
| **稍后再看单删与清除已看完** | `bilibili.rs:3920-3936`（`/x/v2/history/toview/del` 与 `viewed=true`）与 `WatchLaterView.vue` **已完整上线**；仅缺极低频「全部清空」 | ⏸️ **入 Non-Goals（频次低，不独立占坑）** |
| **消息中心动态抽屉与 `?rpid=` 评论定位** | 核实确存缺口：`useMessagesPage.ts:260-283` 点击动态通知跳去了陌生人空间，且 `CommentSection.vue` 未消费 `?rpid=`；但 `/messages` 默认关闭（`showMessagesNav: false`），受众窄于全员默认可达的「历史/搜索/空间」 | ⏸️ **记入 Sprint 18 优先候选池（已附精确行号）** |
| **云端观看历史全类型 + 真实服务端搜索 + 暂停/清空** | `bilibili.rs:3949, 7522` 硬编码只拉 `archive` 并丢弃全部 `pgc` 与 `live` 记录；`L3989` 删历史硬编码 `archive_{aid}`；缺 `/x/web-interface/history/search`、`/x/v2/history/shadow`、`/x/v2/history/clear` | ✅ **入选 Pillar 1（P0）** |
| **搜索「直播」（`live_room`）+ 直播广场官方分区浏览** | `SearchPageView.vue` 仅有 `视频 \| 番剧 \| 影视 \| UP 主`，搜不到直播间；`bilibili.rs:4643` `live_popular` 硬编码 `parent_area_id=0`，无法按游戏/娱乐/虚拟/知识等分区看直播 | ✅ **入选 Pillar 2（P0）** |
| **空间「关注 / 粉丝」真实关系列表 + 「我的关注」服务端搜索** | 点击顶栏本人头像进入 `/space/:myMid` 时，大多数普通观众无投稿/无动态，且顶部 `粉丝 N · 关注 M` 为死文本；全站缺少查看/搜索/取关完整关注列表（`/x/relation/followings` + `/x/relation/followings/search`）的入口 | ✅ **入选 Pillar 3（P0）** |

---

## 一、Pillar 1：B 站云端观看历史完整升级（全类型 `archive|pgc|live` + 真实服务端搜索 + 暂停/清空）（P0）

### 1.1 四问产品准入论证（Mandatory 4-Question Gate）

| 闸门问题 | 严格书面论证 |
| :--- | :--- |
| **Q1. 真实用户场景与触发频次** | **每日跨端续看高频刚需**：(1) MiaoBili 已完整支持 PGC 番剧/纪录片（Sprint 15–16）与直播间（Sprint 13），但当前 `B 站云端历史` 竟然把所有 `pgc` 剧集和 `live` 直播记录全部过滤丢弃，用户在电脑/手机 B 站看了一半的番剧或直播回到平板完全找不到；(2) Sprint 14 砍掉假本地筛选后，用户急需真正能跨月找回旧视频的**服务端历史搜索**；(3) 借设备给他人或看临时内容时，**暂停记录历史**与**清空历史**是 B 站标准隐私刚需。 |
| **Q2. 数据完整性 100% 诚实** | **100% 真实 B 站服务端接口，绝对零假本地过滤**：类型筛选走 `/x/web-interface/history/cursor` 原生 `type`/`business` 游标参数；关键词搜索走真实服务端 **`GET /x/web-interface/history/search`**（`keyword` + `business` + `pn` 独立服务端分页，绝不对内存 20 条做前端 `.filter()`！若服务端返回异常直接诚实报错，绝不降级成假过滤）；删除走真实 `kid`（`archive_<oid> \| pgc_<oid> \| live_<oid>`）；暂停/恢复走 `GET /x/v2/history/shadow` + `POST /x/v2/history/shadow/set`；清空走 `POST /x/v2/history/clear`。 |
| **Q3. Core vs. Plugin 与 Law 6 边界** | **100% 纯血 B 站账号观看记录核心能力**：覆盖视频、剧集、直播三大主站形态，零 DSP / 零音乐漂移。 |
| **Q4. 三端像素成本、触屏可达性与默认关闭门槛** | **零新增顶栏入口、零新增设置开关**：位于既有 `/history?tab=cloud`（顶栏/底栏「历史 → B 站云端历史」直达）。顶部紧凑 2 行布局（第 1 行：4 个短类型切换 `全部 \| 视频 \| 番剧影视 \| 直播` + 右侧单个 `···` `UiPopover` 收纳「暂停记录历史」开关与「清空云端历史」；第 2 行：Design System v3.0 `Surface-2` 圆角 `10px` 服务端搜索框），在 `320px` 手机零横向溢流，与「本地记录」视觉高度一致。 |

### 1.2 Rust 后端接口规格（`native/core/src/infrastructure/bilibili.rs`）

1. **升级 `cloud_history_list`（支持全类型与真实游标续页）**：
   - 新增参数 `history_type: Option<&str>`（枚举白名单：`all` / `archive` / `pgc` / `live`，默认 `all`）与 `cursor_business: Option<&str>`（用于 `type=all` 跨页续传服务端返回的 `cursor.business`）。
   - 调用 `GET /x/web-interface/history/cursor`：
     - 当 `history_type == "all"`：传 `type=all`，翻页时回传 `max`、`view_at`、`business=<prev_cursor_business>`；
     - 当 `history_type == "archive"`：传 `type=archive`（注意 B 站 `type=archive` 同时包含普通稿件与 `pgc`，或仅保留 `business == "archive"`；当选 `pgc` 时传 `business=pgc` 或按官方 `type=archive`+`business=pgc` 实测验证最准参数，**开发前必须在 `kubuntu` 用真 Cookie 实测确认各 `type`/`business` 组合返回体！**）；
     - 当 `history_type == "live"`：传 `type=live`。
   - `RawCloudHistoryMeta` 补齐 `epid: u64`、`part: String`、`page: u32`，`RawCloudHistoryItem` 补齐 `kid: String`、`badge: String`、`live_status: i32`、`show_title: String`、`tag_name: String`。
   - `CloudHistoryItem` 扩展诚实业务字段：
     - `business: "archive" | "pgc" | "live"`（过滤掉站内暂不渲染的 `article` / `cheese`，并在翻页游标上依然保留服务端 `cursor.max/view_at/business` 确保翻页不断链！）
     - `kid: String`（优先取服务端原样 `raw.kid`，缺失时按 `{business}_{oid}` 构造）
     - `ep_id: Option<u64>`、`season_id: Option<u64>`（`pgc` 专用，`oid` 为 `season_id`）
     - `room_id: Option<u64>`、`live_status: Option<i32>`（`live` 专用）
     - `badge: Option<String>`（如 `番剧` / `纪录片` / `直播中` / `未开播`）。
   - 返回 `CloudHistoryPage` 补充 `cursor_business: String`。

2. **新增真实服务端搜索 `cloud_history_search`（IPC `history.cloud.search`）**：
   - 调用 `GET /x/web-interface/history/search`（查询参数：`keyword`、`business` (`all|archive|pgc|live`)、`pn`、`ps=20`，需登录 Cookie）。
   - 复用同一套 `map_cloud_history_item` 映射为 `CloudHistorySearchPage { items, page, has_more }`（`has_more` 诚实取服务端 `data.has_more` 且 `!items.is_empty()`）。
   - 严禁前端对内存列表做任何兜底过滤！

3. **升级单条删除 + 新增清空与暂停状态接口**：
   - `cloud_history_remove`（IPC `history.cloud.remove`）：接受 `kid: Option<String>`（向后兼容旧 `aid: u64` 拼 `archive_{aid}`），提交 `POST /x/v2/history/delete`（`kid` + `csrf`），全类型均可精准删除。
   - `cloud_history_clear`（IPC `history.cloud.clear`）：`POST /x/v2/history/clear`（`csrf`）。
   - `cloud_history_shadow_get`（IPC `history.cloud.shadowGet`）：`GET /x/v2/history/shadow`，解析 `data: bool`（`true` 表示当前已暂停记录）。
   - `cloud_history_shadow_set`（IPC `history.cloud.shadowSet`）：`POST /x/v2/history/shadow/set`（`switch: "true"|"false"` + `csrf`）。

### 1.3 前端交互与 Design System v3.0 视觉规格（`CloudHistoryView.vue`）

- **顶部工具区**：
  - 类型切换条：`EditorialTabs` 或紧凑 `Surface-2` 分段 `全部 | 视频 | 番剧影视 | 直播` + 右侧单个 `···` `UiPopover`：
    - `暂停记录云端历史`（`UiSwitch`，即时双向同步 `shadowSet`，失败自动回滚并轻提示）
    - `清空云端历史`（危险操作，弹出 `UiDialog` 明确提示「将永久清空你 B 站账号下的全部云端观看历史，不可撤销」）
  - 服务端搜索框（Design System v3.0 `Surface-2` 圆角 `10px`，占位符 `搜索 B 站云端历史…`）：
    - 输入后防抖 `350ms` 或回车触发真实 `history.cloud.search`；搜索态显示独立服务端结果列表与真实分页无限下滑，清空关键词立即无缝切回原时间分组流（`今天 / 昨天 / 本周 / 更早`）。
  - 暂停状态条：当 `shadow === true` 时，在列表上方展示一条克制 `Surface-1` 提示行「已暂停记录 B 站云端观看历史」+ 右侧轻质按钮「恢复记录」。
- **三类内容统一卡片与精准跳转**：
  - `archive`：复用 `VideoTile`（带底部播放进度条、日期时间、`移出历史` 菜单）→ `/video/:bvid`；
  - `pgc`：复用 `VideoTile`（副信息展示剧集分集与进度，如 `第 3 集 · 看到 12:04`，无彩色角标污染封面）→ `/video/ep<epId>`（无 `epId` 时 `/video/ss<seasonId>`）；
  - `live`：展示 `16:9` 纯摄影封面 + 标题 + 主播名 + 极简 `--live` 圆点 `直播中` / 静音 `未开播` + `···` 菜单含 `删除历史记录` → `/live/<roomId>`。

### 1.4 验收标准
- [ ] 在 `B 站云端历史` 切换 `全部 / 视频 / 番剧影视 / 直播`，均正确拉取对应真实 B 站云端记录并可分页无限滚动；点击 `pgc` 记录直达剧集播放，点击 `live` 记录直达直播间。
- [ ] 在搜索框输入 1 个月前看过的视频关键词，由真实服务端返回结果并支持分页，绝无本地子集过滤；清空搜索无缝恢复原列表。
- [ ] 单条删除视频/番剧/直播历史均真实同步 B 站；开启「暂停记录历史」后刷新页面状态保持且出现提示条，可一键恢复；「清空云端历史」有明确二次确认弹窗。
- [ ] `320px` 手机、Pad、Desktop 深浅双色零横向溢流、零重复标题、零复古按钮。

---

## 二、Pillar 2：搜索补齐「直播」真实服务端搜索（`live_room`）+ 直播广场官方分区浏览（P0）

### 2.1 四问产品准入论证（Mandatory 4-Question Gate）

| 闸门问题 | 严格书面论证 |
| :--- | :--- |
| **Q1. 真实用户场景与触发频次** | **补齐直播发现双入口短板**：(1) 用户想看某游戏赛事、某主播或特定主题直播（如搜“英雄联盟”“央视新闻”“虚拟主播”），当前搜索页 4 个 Tab（`视频 \| 番剧 \| 影视 \| UP 主`）根本搜不到直播间；(2) 进入 `/live` 直播广场后，`推荐` 只能盲刷全站大杂烩（`parent_area_id=0`），想按「单机游戏 / 网游 / 虚拟主播 / 知识 / 赛事」逛直播完全做不到。两者均属 B 站直播最基础的日常使用路径。 |
| **Q2. 数据完整性 100% 诚实** | **100% 真实 B 站服务端接口**：直播搜索复用现有 WBI `/x/web-interface/wbi/search/type`（`search_type=live_room`），1:1 真实服务端分页；直播广场分区列表调用官方 `/xlive/web-interface/v1/index/getWebAreaList`（含内置官方主分区安全兜底）并向既有 `/room/v3/area/getRoomList` 传真实 `parent_area_id`，每个分区独立服务端分页与下拉刷新，零前端假筛选。 |
| **Q3. Core vs. Plugin 与 Law 6 边界** | **100% 纯血 B 站直播浏览与检索核心能力**：复用既有直播间播放器与 `LiveRoomSummary` 模型，零插件耦合、零音乐漂移。 |
| **Q4. 三端像素成本、触屏可达性与默认关闭门槛** | **零新增顶栏入口、零新增设置开关**：(1) 搜索页 `EditorialTabs` 扩展为 5 个极简短标签 `视频 \| 番剧 \| 影视 \| 直播 \| UP 主`（窄屏 `320px` 单行可放且支持平滑横滑，零页面横向溢流）；(2) `/live` 仅在「推荐」Tab 下方增加 1 行紧凑 `36px` 横向分区胶囊条（`关注` Tab 下 0 DOM），不破坏既有网格呼吸感。触屏从底栏/顶栏「搜索」或设置开启的「直播」入口直达。 |

### 2.2 功能与接口规格

1. **Rust 真实 WBI 直播间搜索（`native/core/src/infrastructure/bilibili.rs`）**：
   - 新增 `search_live(keyword: &str, page: u32, signer: &WbiSigner) -> Result<SearchLivePage, BilibiliError>`（IPC `search.live`）：
     - 调用 WBI 签名 `GET /x/web-interface/wbi/search/type`，参数：`keyword`、`page`、`search_type=live_room`、`page_size=20`。
     - 精确解析 `result[]`（兼容 B 站返回 `result` 为数组或 `{ live_room: [...] }` 两种结构！）：
       - `roomid: u64`（过滤 `<= 0`）、`uid: String`、`title`（清洗 `<em>` 标签）、`uname`、`uface`、`cover`（优先 `user_cover` → `cover`，经媒体代理）、`online: u64`、`cate_name: String`（分区名）、`live_status: i32`（`1` 直播中 / `0` 未开播）。
     - 诚实分页：`page`、`total`（`numResults`）、`has_more`（`page < numPages && !items.is_empty()`）。

2. **Rust 直播广场官方分区浏览（`native/core/src/infrastructure/bilibili.rs`）**：
   - 升级 `live_popular(&self, page: u32, parent_area_id: u32)`（IPC `live.popular` 接受可选 `parentAreaId?: number`，默认 `0` 完全向后兼容）：
     - 将 `parent_area_id` 真实传入 `/room/v3/area/getRoomList`（当 `parent_area_id > 0` 且该接口空/报错时，诚实返回空/错误，**切勿**静默回退到无关的全站 `getMoreRecList` 混淆分区结果！仅 `parent_area_id == 0` 保留 `getMoreRecList` 兜底）。
   - 新增 `live_areas(&self) -> Result<Vec<LiveParentArea>, BilibiliError>`（IPC `live.areas`，24 小时内存缓存）：
     - 调用 `GET https://api.live.bilibili.com/xlive/web-interface/v1/index/getWebAreaList?source_id=2` 提取顶层主分区 `{ id, name }`（在头部固定 `{ id: 0, name: "全部" }`）；若上游瞬时失败则回退到 B 站官方稳定主分区集合（`全部(0) / 网游(2) / 手游(3) / 单机(6) / 娱乐(1) / 虚拟(9) / 电台(5) / 知识(11) / 赛事(13)`），保证零白屏。

3. **前端搜索「直播」Tab 与直播广场分区条（Design System v3.0）**：
   - `SearchPageView.vue`：
     - `SEARCH_TABS` 扩展为 `视频 (video)` | `番剧 (bangumi)` | `影视 (ft)` | `直播 (live)` | `UP 主 (user)`（支持 `?tab=live` 与 `Ctrl+K` 快捷搜索「搜索直播：「…」」）；
     - 复用 `LivePageView` 同款极简 `16:9` 直播卡片（纯摄影封面 + `LIVE` 极简胶囊或 `--live` 圆点 `直播中` / 静音 `未开播` + `tabular-nums` 观看人数 + 分区名），点击直达 `/live/:roomId`、点击主播名直达 `/space/:uid`；支持现有黑名单过滤（`isUpBlocked` / `isTextBlocked`）与无感无限滚动。
   - `LivePageView.vue`：
     - 仅在 `activeTab === popular` 时，于顶部 Tab 下方渲染单行横向可滚分区胶囊条（`Surface-2` 胶囊，激活态软反色胶囊，`data-no-pull-refresh` 防止横滑误触下拉刷新）；
     - 切换分区独立缓存/翻页，支持下拉刷新当前分区与无感无限滚动。

### 2.3 验收标准
- [ ] 搜索页输入关键词切至 `直播` Tab，返回真实 B 站直播间列表并支持无限滚动翻页，点击进入 `/live/:roomId` 正常播放直播流与弹幕。
- [ ] 在 `/live` 「推荐」Tab 切换不同官方主分区（如 `网游 / 单机 / 虚拟 / 知识`），卡片分区名与所选分区真实一致，支持独立下拉刷新与无限滚动；切至「关注」Tab 时分区条完全隐藏（0 DOM）。
- [ ] `320px` 手机上搜索 5 Tab 与直播分区条均无页面横向溢流，卡片信息单行整洁不裁切。

---

## 三、Pillar 3：UP 主空间「关注 / 粉丝」真实关系列表与「我的关注」服务端搜索（P0）

### 3.1 四问产品准入论证（Mandatory 4-Question Gate）

| 闸门问题 | 严格书面论证 |
| :--- | :--- |
| **Q1. 真实用户场景与触发频次** | **盘活个人中心与高频关注管理**：(1) 绝大多数 B 站用户是观众而非 UP 主，点击顶栏自己的头像进入 `/space/:myMid` 后，现有 `投稿 / 合集 / 动态` 往往全是空的，而顶部 `关注 186` 却是点不动的死文字；(2) `/following` 顶部横向头像栏仅展示最近有更新的约 20 位 UP 主，用户想从自己关注的 200 位 UP 主里找回某位久未更新的创作者、或者批量整理取消关注，目前站内完全无处可去；(3) 逛喜欢的 UP 主空间时，查看其公开关注列表发现同好创作者也是高频 B 站社区习惯。 |
| **Q2. 数据完整性 100% 诚实** | **100% 真实 B 站服务端接口与诚实权限边界**：关注列表走 `GET /x/relation/followings`（真分页 `pn/ps`）；粉丝列表走 `GET /x/relation/followers`（真分页 `pn/ps`，诚实呈现 B 站服务端对他人粉丝最多返回前 5 页的客观边界）；**「搜我关注的 UP」严格走真实服务端 `GET /x/relation/followings/search`（`vmid` + `name` + `pn/ps`），且仅在查看本人空间（`mid === currentUserMid`）的「关注」列表中显示**——绝不对他人关注或粉丝列表做假本地过滤！他人设置隐私隐藏（`code == 22115`）时诚实展示「该用户已设置隐私，无法查看」。 |
| **Q3. Core vs. Plugin 与 Law 6 边界** | **100% 纯血 B 站社区社交关系核心能力**：直接复用既有 `UiDrawer` + `SearchUserCard` + `/x/relation/modify` 关注/取关能力，零插件耦合、零音乐漂移。 |
| **Q4. 三端像素成本、触屏可达性与默认关闭门槛** | **空间页 0 新增视觉占用、零新增顶栏、零新增设置开关**：将 `SpacePageView.vue:217-222` 既有的 `粉丝 N` 与 `关注 M` 两个静态 `<span>` 升级为可点击极简文本按钮（hover 柔和下划线，`>= 44px` 触控热区无视觉膨胀）；点击呼出统一 `UiDrawer`（桌面/Pad 右侧抽屉、手机底部 `82dvh` Bottom Sheet，内置 `关注 / 粉丝` 二态切换，绝无重复标题）。全员登录用户点顶栏头像或任一 UP 主名即可触达。 |

### 3.2 功能与接口规格

1. **Rust 真实社交关系接口（`native/core/src/infrastructure/bilibili.rs`）**：
   - 新增 `space_followings(&self, mid: &str, page: u32, page_size: u32, keyword: Option<&str>) -> Result<SpaceRelationsPage, BilibiliError>`（IPC `space.followings`）：
     - 当 `keyword` 非空时：调用 `GET /x/relation/followings/search`（参数：`vmid`, `name`, `pn`, `ps`；需登录态，仅本人可用，服务端若拒返明确权限错误）；
     - 当 `keyword` 为空时：调用 `GET /x/relation/followings`（参数：`vmid`, `pn`, `ps`, `order_type=""`）；
     - 显式处理 B 站隐私错误码 `22115` → 映射为明确结构化状态 `privacy_hidden: true`（前端友好展示「该用户已设置隐私，暂不公开关注列表」而非泛化“网络失败”）。
   - 新增 `space_followers(&self, mid: &str, page: u32, page_size: u32) -> Result<SpaceRelationsPage, BilibiliError>`（IPC `space.followers`）：
     - 调用 `GET /x/relation/followers`（参数：`vmid`, `pn`, `ps`），同样显式处理隐私码 `22115` 与未登录 `-101`；
     - 诚实计算 `has_more`：当 `items.is_empty()` 或达到接口返回上限（他人列表通常 `page >= 5` 或 `page * ps >= total`）时置 `has_more = false`（若是他人粉丝且 `total > loaded && !has_more`，底部轻柔提示「B 站接口仅支持查看前 100 位粉丝」，100% 透明诚实）。
   - 返回模型 `SpaceRelationUser`：复用与 `SearchUserItem` 对齐的精简字段：`mid`, `name`, `avatar_url`, `sign`, `is_following`（由 `attribute` 位推导：`attribute == 2 || attribute == 6` 为已关注/互关，`attribute == 6` 可额外标注静音文案 `互相关注`）。
   - 关注/取消关注直接复用既有 `video.interact`（`action: "follow" | "unfollow"` → `POST /x/relation/modify`）。

2. **前端空间关系抽屉（`SpacePageView.vue` + `SpaceRelationsDrawer.vue`）**：
   - `SpacePageView.vue:216-222`：
     - 将 `粉丝 {{ model.profile.fansLabel }}` 与 `关注 {{ model.profile.followingCountLabel }}` 改为语义 `<button>`（保留原位置与字号，仅增加微妙 hover 反馈与无障碍 `aria-label`），`获赞` 保持纯文本；
     - 点击「关注」打开抽屉默认定位 `following` Tab，点击「粉丝」打开抽屉默认定位 `followers` Tab。
   - `SpaceRelationsDrawer.vue`（复用 `UiDrawer`，Design System v3.0）：
     - 抽屉标题显示 `{UP主名}的社交关系`（或本人空间显示 `我的关注与粉丝`），内部顶部 2 个无边框 Tab：`关注` | `粉丝`（严禁重复标题！）；
     - **仅当查看本人空间（`isSelf`）且处于「关注」Tab 时**，展示 1 个 `Surface-2` 圆角 `10px` 服务端搜索框（`搜索已关注的 UP 主…`，防抖 `350ms` / 回车触发 `space.followings({ keyword })`；切至「粉丝」Tab 或查看他人空间时 `0 DOM` 彻底不渲染搜索框！）；
     - 列表项展示圆头像、昵称、单行 muted 简介、`关注 / 已关注 / 互相关注` 柔和胶囊按钮（支持即时切换 + 失败回滚；本人空间取关后同步更新空间头部的关注计数，但保留该行在当前抽屉中变为「关注」以便手滑误点一键撤回！）；
     - 点击任一用户头像/昵称：先干净关闭抽屉，再导航至 `/space/:targetMid`；
     - 抽屉底部支持无感无限滚动（`useInfiniteScroll` + `UiSpinner`），隐私隐藏、未登录、空列表、网络错误均有清晰克制状态展示。

### 3.3 验收标准
- [ ] 点击顶栏本人头像进入本人空间，点击「关注 N」打开抽屉，可真实分页浏览全部已关注 UP 主，并可通过真实服务端搜索按昵称查找到久未更新的 UP 主。
- [ ] 在抽屉中点击「已关注」取消关注同步至 B 站，行内状态切换为「关注」支持手滑一键点回，且头部关注数同步刷新；点击任一 UP 主平滑关闭抽屉并进入其空间。
- [ ] 查看他人公开空间时，点击「关注 / 粉丝」正常分页浏览（不显示本人专用搜索框）；查看已隐藏关注列表的用户（`22115`）展示清晰隐私提示而非通用报错。
- [ ] `320px` 手机底部 Bottom Sheet 与 Pad/Desktop 右侧抽屉均无重复标题、无溢流、无滚动 `backdrop-filter`。

---

## 四、明确不做的事（Non-Goals / 纪律防线）

1. ❌ **不做**任何前端假搜索/假筛选（尤其严禁对云端历史、直播列表、他人关注/粉丝列表做内存过滤）。
2. ❌ **不做**重复立项的 UP 空间投稿搜索/排序、直播发弹幕、稍后再看清已看（源码均已核实上线）。
3. ❌ **暂缓至 Sprint 18 候选池**：消息中心动态通知直达抽屉 + 视频 `?rpid=` 评论精准定位（`useMessagesPage.ts:260-283`、`CommentSection.vue`）、稍后再看「全部清空」（`/x/v2/history/toview/clear`）、高能进度条（`pbp`）。
4. ❌ **不做**私信聊天室（IM 协议复杂、低频且非视频消费主路径）。
5. ❌ **不做**任何新增顶栏导航项、新增设置开关、音频 DSP 插件或音乐/K 歌概念（严守 Law 1 & Law 6）。

---

## 五、质量、设计工艺与性能硬门槛（Release Ship Gate）

Sprint 17 合入 `main` 前必须全部满足：
1. **Design System v3.0 视觉验收（`docs/design/ui-craft-skill.md`）**：
   - `npm --prefix apps/web run check:ui-rules` **100% PASS**；
   - 三端（Desktop `1440×900`、Pad `1138×710` & `710×1138`、Phone `320×640` & `390×844`）深浅双色视觉评分 **`>= 90 / 100`**，0 项 Part A 一票否决违例（重点核验 `320px` 搜索 5 Tab、云端历史 4 类型 + 搜索栏、空间关系抽屉无重复标题与 `safe-area-inset-bottom`）。
2. **性能与真实服务端完整性门禁**：
   - `tool/perf-audit.mjs` **`EXIT_CODE: 0`**（12/12 组合锁定 `60fps / rAF p99 <= 20ms`、`0` LongTasks `> 50ms`、50 次路由切换堆增长 `<= 15%`）；
   - `bilibili.rs` 新增接口均具备完整 Rust 单测覆盖（含 `pgc`/`live` 历史映射、游标 `cursor_business` 续页、`live_room` 两种响应格式兼容、关系接口 `22115` 隐私码处理）。
3. **Xiaomi Pad 5 Pro 真机全链路实测**：
   - 真机 `B 站云端历史` 切换 `全部 / 番剧影视 / 直播` 看到真实剧集/直播记录并点击直达播放 + 真机服务端关键词搜索跨月历史 + 真机暂停/恢复历史记录闭环（测试完毕恢复用户原开关状态！切勿清空用户真实云端历史！清空接口用 mock/单测与二次确认拦截验证）；
   - 真机搜索页切至 `直播` 搜真实关键词直达直播间 + `/live` 切换至少 3 个不同官方分区实测；
   - 真机点击顶栏本人头像 → 点击「关注」打开关系抽屉 → 真机翻页 + 真机服务端搜已关注 UP 主 → 点击跳转其空间，`0` 崩溃、`0` 控制台错误。
