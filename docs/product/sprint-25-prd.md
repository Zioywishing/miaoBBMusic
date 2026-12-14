# MiaoBili Sprint 25 产品需求文档（PRD）

- **分支**：`sprint/25-bili-next`（基于 `main` `2ce7cbd`）
- **版本定位**：观看页「联合投稿创作团队 + 番剧/影视多季系列无缝切换」（0 额外请求）· 直播广场「官方二级细分区筛选」（0 额外目录请求）· 搜索页「UP 主服务端排序与身份筛选」
- **遵循宪章**：《MiaoBili 产品宪法 v2.1（Law 1–6）》《四问产品准入铁律》（`docs/product/feature-rigor-audit.md` 第 4 章）《Design System v3.0 视觉工艺规范》（`docs/design/ui-craft-skill.md`）
- **覆盖平台**：Desktop（`1440×900` AppImage / Electron）· Tablet（小米平板 5 Pro `1138×710` / `768×1024` ARM64 APK）· Phone（`390×844` / `320×640`）× 浅色 / 深色双主题

---

## 0. 最新 `main`（`2ce7cbd`）实地源码盘点与候选淘汰记录

立项前已对 `kubuntu` 最新 `main`（`2ce7cbd`）全仓代码完成实地只读核验，坚决淘汰所有已建成与低优项，做到 0 重复造轮子：

| 候选方向 | 实地核验事实（`2ce7cbd` 精确源码定位） | 结论 |
| :--- | :--- | :--- |
| **历史记录服务端分类过滤（视频/番剧/直播）+ 服务端搜索** | `useCloudHistoryPage.ts:57-321` + `bilibili.rs` `/x/web-interface/history/cursor` & `/x/web-interface/history/search` 均已上线 | **淘汰（已建成）** |
| **直播间关注/取关主播 + 主播空间直达 + 公告/分区 + 在播关注切房** | `LiveRoomView.vue:484, 769-796, 922` 均已完整上线 | **淘汰（已建成）** |
| **视频复制带时间戳空降链接 (`?t=`) / 弹幕发送颜色与位置** | `VideoInteractBar.vue:102-107`（`buildBilibiliShareUrl`）与 `DanmakuComposer.vue:166-190` 均已上线 | **淘汰（已建成）** |
| **动态页 `type=pgc\|article` 筛选扩展** | 实查 `bilibili.rs:5870-5925` 已有 `all \| video \| draw`（且关注动态默认已混排呈现番剧与图文/专栏卡片），单独拆出 `pgc/article` Tab 使用频次远低于多季切换、直播细分区与 UP 主排序 | **暂缓（优先级次于三大硬缺口）** |
| **观看页「联合投稿 UP 主 (`data.staff`)」+「番剧/影视多季无缝切换 (`result.seasons`)」** | 实查 `bilibili.rs:7651-7672` `ViewData` 丢弃了 `data.staff[]`；`RawPgcSeason` 完全未解析 `result.seasons[]`；两项均随已有请求免费下发（**0 额外 HTTP 请求！**） | **✅ 立项 Pillar 1（P0）** |
| **直播广场「官方二级细分区 (`area_id` + `getWebAreaList.list`)」** | 实查 `bilibili.rs:12712-12717` `RawLiveParentAreaItem` 丢弃了 `getWebAreaList` 已经下发的 `list[]` 子分区列表；`bilibili.rs:6297` 将 `/room/v3/area/getRoomList` 的 `area_id` 硬编码为 `"0"` | **✅ 立项 Pillar 2（P0）** |
| **搜索页「UP 主服务端排序 (`fans\|level`) + 身份筛选 (`user_type`)」** | 实查 `bilibili.rs:718-735` `search_users` 仅传 `keyword` / `page` / `bili_user`，缺失全部排序与认证筛选参数，搜索 UP 主时无法按粉丝数排大 V 或过滤仿冒小号 | **✅ 立项 Pillar 3（P0）** |

---

## 一、Pillar 1：观看页「联合投稿创作团队 (`data.staff`)」+「番剧/影视多季无缝切换 (`result.seasons`)」（0 额外请求）（P0）

### 1.1 四问产品准入论证（Mandatory 4-Question Gate）

1. **真实 B 站高频痛点（无重叠）**：
   - **联合投稿缺协作名单**：B 站大量高质大片（科技评测联动、音乐 MV、动画二创、多人企划）均为 2–8 位 UP 主联合投稿。当前 `bilibili.rs:7651` 仅解析单 `owner`，用户看不到策划/导演/剪辑/参演等合作 UP 主，也无法点击进入合作者空间。
   - **多季番剧/纪录片断链**：B 站热门番剧与纪录片普遍分为第一季/第二季/剧场版/总集篇（如真实测试账号 `今春杪` 已追的 **《咒术回战》`ss34430`** 即含多季系列）。当前 `RawPgcSeason` 丢弃了 `result.seasons[]`，观众看完一季后在观看页完全找不到下一季或剧场版入口，被迫退回搜索重搜！
2. **真 B 站官方服务端数据闭环与 `0 DOM` / `0 RPC` 门控**：
   - **0 新增 HTTP 请求！** `data.staff[]` 由既有 `GET /x/web-interface/wbi/view` 免费同包返回；`result.seasons[]` 由既有 `GET /pgc/view/web/season` 免费同包返回；访客态与登录态 100% 完整可用。
   - **严格 `0 DOM` 门控**：
     - 单人投稿视频（`staff.length <= 1`）或 PGC 剧集 → 创作团队条严格 **`0 DOM`**；
     - 单季番剧/电影（`seasons.length <= 1`）或 UGC 视频 → 多季切换条严格 **`0 DOM`**！
3. **极简克制与 Design System v3.0（三端明细）**：
   - **0 新增主导航、0 卡片贴纸、0 复古按钮、0 `backdrop-filter` / `contain: layout` / `:global(:root)`**；
   - **联合投稿创作团队（`VideoDetailView.vue`）**：仅当 `staff.length > 1` 时，紧邻 `VideoInteractBar` 下方呈现一行克制的横向可滚「创作团队」条（不堆卡片边框，采用轻 `surface-1` 芯片/项：小圆头像 `24px` + 昵称 + 极轻灰字角色 `title` 如 `UP主 / 剪辑 / 配音`），点击任一成员直接跳往 `/space/${member.mid}`；
     - 桌面（`1440×900`）& 平板横屏（`1138×710`）：左栏主信息区单行平滑横向滚动，两侧柔和留白无截断；
     - 平板竖屏（`768×1024`）& 手机（`390×844` / `320×640`）：单行平滑横向滚动（`data-no-pull-refresh` 防手势冲突），每项触控高度 `>= 44px`，零横向溢出；
   - **番剧/影视多季系列切换（`WatchQueuePanel.vue`）**：仅当 `isPgc && seasons.length > 1` 时，在现有 `选集` 面板顶部（紧邻分集列表上方）呈现一行极简无边框横向可滚季切换条（如 `第一季` · `第二季` · `剧场版 0`，当前季 `seasonId === activeSeasonId` 高亮激活且禁用重跳，**不叠花哨红粉会员贴纸**）；
     - 点击其他季时先调用 `mediaStore.remember(...)` 缓存封面标题，再平滑导航 `/video/ss${targetSeasonId}`（自动衔接 Sprint 21 的 PGC `last_ep_id` + `last_time` 云端续播与选集切换！）；
     - 三端（桌面右侧栏 / 平板右侧栏 / 手机「选集」Tab）完全复用同一 `WatchQueuePanel`，`320px` 零挤压、触控高度 `>= 44px`。
4. **真机账号安全可验性（`今春杪` uid `40870994`）**：
   - **100% 纯只读零写入**！真机打开《咒术回战》（`ss34430`）即可立即可见并点击切换同系列其他季；打开任意热门联合投稿视频（含多位合作者）即可实证创作团队展示与空间跳转，零账号数据风险。

### 1.2 功能与接口规格

1. **Rust 后端 + Host DTO（`bilibili.rs` + `host.rs`）**：
   - `ViewData`（`L7651`）新增：
     ```rust
     #[serde(default, deserialize_with = "deserialize_null_default")]
     staff: Vec<RawViewStaffMember>,
     ```
     解析 `mid: u64`、`title: String`（分工角色，如 `UP主`/`剪辑`）、`name: String`、`face: String`（`normalize_image_url`）、`follower: u64`；过滤无效项（`mid == 0 || name.is_empty()`），映射至 `VideoDetail.staff: Vec<VideoStaffMember>`（Host JSON 仅当 `staff.len() > 1` 或非空数组时透出）。
   - `RawPgcSeason` 新增：
     ```rust
     #[serde(default, deserialize_with = "deserialize_null_default")]
     seasons: Vec<RawPgcRelatedSeason>,
     ```
     解析 `season_id: u64`、`season_title: String`、`title: String`（若 `season_title` 为空回退 `title`）、`cover: String`（`normalize_image_url`）、`badge: String`；过滤 `season_id == 0` 并按 `season_id` 去重保序，映射至 `PgcMeta.seasons: Vec<PgcSeasonRef>`。
2. **前端类型与组件（`types/app.ts` / `VideoDetailView.vue` / `WatchQueuePanel.vue`）**：
   - `VideoDetailModel` 新增 `staff?: VideoStaffMember[]`；`PgcMeta` 新增 `seasons?: PgcSeasonRef[]`；
   - `VideoDetailView.vue`：当 `!detail.pgc && (detail.staff?.length ?? 0) > 1` 时渲染 `data-testid="video-staff-strip"`，点击成员触发既有 `emit(openSpace, member.mid)`；破损头像安全降级首字占位；
   - `WatchQueuePanel.vue`：新增可选 prop `pgcSeasons?: PgcSeasonRef[]` 与 `activePgcSeasonId?: number | null`，新增事件 `selectPgcSeason: [season: PgcSeasonRef]`；当 `isPgc && pgcSeasons.length > 1` 时在 `选集` 列表顶部渲染 `data-testid="pgc-season-switcher"`（自动把当前高亮季滚入可视区），点击目标季导航 `/video/ss${season.seasonId}`。

### 1.3 验收标准
- [ ] **Rust 单元测试**：覆盖 `ViewData` 解析多成员 `staff` 与空/缺省 `staff`；覆盖 `RawPgcSeason` 解析多季 `seasons`（含 `season_title` 回退 `title`、`season_id` 去重保序与无效项过滤）。
- [ ] **Web 单元测试**：覆盖单 UP 视频严格 `0 DOM`、联合投稿显示全部成员角色且点击触发 `openSpace(mid)`；覆盖单季 PGC 严格 `0 DOM`、多季 PGC 展示季切换条、当前季禁用重跳、点击另一季触发导航 `/video/ss...`。
- [ ] **3 端视觉与真机验收**：`1440×900` / `1138×710` / `768×1024` / `390×844` / `320×640` 浅+深双主题零溢出、触控 `>= 44px`；真机《咒术回战》`ss34430` 多季实测切季播放 + 真实联合投稿视频验证合作者跳转。

---

## 二、Pillar 2：直播广场「官方二级细分区筛选」（`getWebAreaList.list` + `area_id`）（0 额外目录请求）（P0）

### 2.1 四问产品准入论证（Mandatory 4-Question Gate）

1. **真实 B 站高频痛点（无重叠）**：
   - B 站直播按「一级大类 → 二级细分区」组织（例如：`网游 → 英雄联盟 / 无畏契约 / CS2 / DOTA2`、`手游 → 王者荣耀 / 原神 / 崩坏：星穹铁道`、`单机游戏 → 主机游戏 / 我的世界`、`虚拟主播 → 虚拟日常 / 虚拟唱见`）。
   - 实查 `bilibili.rs:12712-12717` 与 `L6297`：目前客户端丢弃了 `getWebAreaList` 已经返回的全部二级子分区 `list[]`，并把 `/room/v3/area/getRoomList` 的 `area_id` 写死为 `"0"`！用户逛直播广场想看某个具体游戏/才艺分区时，只能在几千个大类混排房间里大海捞针。
2. **真 B 站官方服务端数据闭环与 `0 DOM` / `0 RPC` 门控**：
   - **0 额外目录 HTTP 请求！** 复用已有 `GET /xlive/web-interface/v1/index/getWebAreaList?source_id=2` 中已包含的 `data[].list[]`（含子分区 `id`、`name`、`hot_status`），沿用 30 分钟内存缓存；
   - 房间列表严格调用真实服务端 `GET /room/v3/area/getRoomList?parent_area_id={pid}&area_id={aid}&page={pn}&page_size=20&sort_type=online`，严守诚实规则（选定具体子分区时绝不静默回退全站推荐！），**访客与登录态 100% 均可正常使用**；
   - **严格 `0 DOM` 门控**：在「关注主播」Tab 或「热门直播 → 推荐（`parentAreaId === 0`）」或某一级大类无子分区时，二级细分区条严格 **`0 DOM`**！
3. **极简克制与 Design System v3.0（三端明细）**：
   - **0 新增主导航、0 卡片贴纸、0 `backdrop-filter` / `contain: layout` / `:global(:root)`**；
   - 仅当用户在「热门直播」下选中具体一级大类（`parentAreaId > 0`）且该大类存在子分区时，紧接既有 `.live-area-rail` 下方自然滑出极简无边框次级文字条（`.live-subarea-rail`：`全部` + 该大类真实子分区，热门子分区优先保序、不加杂乱图标/红角标）；
   - 桌面（`1440×900`）、平板（`1138×710` / `768×1024`）、手机（`390×844` / `320×640`）：单行平滑横向滚动（`data-no-pull-refresh` 防误触发下拉刷新），选中态高对比简洁文字+底色微阶（严守 `:root[data-appearance="dark"] .xxx` 绝不用 `:global(:root)`），触控高度 `>= 44px`，零横向溢出。
4. **真机账号安全可验性（`今春杪` uid `40870994`）**：
   - **100% 纯只读公开 GET，零账号写入风险**！真机进入 `/live` → 选「网游」即刻出现真实子分区（`英雄联盟` / `CS2` / `无畏契约` 等）→ 点击子分区真实切换对应细分区直播间列表并点击开播验证。

### 2.2 功能与接口规格

1. **Rust 后端 + Host RPC（`bilibili.rs:6227-6323, L12712` + `host.rs`）**：
   - `RawLiveParentAreaItem` 新增：
     ```rust
     #[serde(default, deserialize_with = "deserialize_null_default")]
     list: Vec<RawLiveSubAreaItem>,
     ```
     解析子分区 `id: u64`、`name: String`、`hot_status: i32`（`> 0` 标记 `hot: true`）；过滤 `id == 0 || name.is_empty()` 并按 `id` 去重，子分区优先按官方顺序保留（单大类上限保留合理条数如最多 32 个防止异常长条）；
   - `LiveParentArea` 扩展字段 `sub_areas: Vec<LiveSubArea>`（Host JSON 透出 `subAreas: Array<{ id: number; name: string; hot?: boolean }>`，100% 向后兼容既有 `id`/`name`）；
   - `live_popular_by_area(page, parent_area_id, area_id)` 与 Host RPC `live.popular` 接受可选 `areaId?: number`（仅当 `parentAreaId > 0 && areaId > 0` 时透传真实 `area_id`，否则传 `0`）。
2. **前端直播广场接入（`useLivePage.ts` / `LivePageView.vue` / `types/live.ts`）**：
   - 维护 `activeSubAreaId = ref<number>(0)`，切换一级大类 `selectArea(parentId)` 时立即重置 `activeSubAreaId = 0`；
   - 缓存桶键由 `parentAreaId` 升级为组合键 `${parentAreaId}:${subAreaId}`（保留 LRU 上限 `MAX_AREA_CACHE = 8`，避免频繁切换子分区导致内存膨胀）；
   - 支持无限滚动加载更多、下拉刷新当前细分区及空态诚实提示（「该分区当前暂无开播直播间」）。

### 2.3 验收标准
- [ ] **Rust 单元测试**：覆盖 `getWebAreaList` 解析一级分区 + 嵌套 `list[]` 子分区与去重；覆盖 `live_popular_by_area` 正确透传 `parent_area_id` 与 `area_id`（含 `parent_area_id == 0` 强制 `area_id = 0` 守卫）。
- [ ] **Web 单元测试**：覆盖「推荐」与「关注主播」Tab 严格 `0 DOM`；选中具体一级大类展示二级子分区条并点击真实触发 `services.live.popular(1, parentId, subId)`；切回其他一级大类自动复位 `subAreaId = 0`；LRU 桶上限控制生效。
- [ ] **3 端视觉与真机验收**：`1440×900` / `1138×710` / `768×1024` / `390×844` / `320×640` 浅+深双主题下二级细分区条横向滚动流畅零截断、触控 `>= 44px`；真机实测进入「网游 → 英雄联盟」等子分区直出精准直播间。

---

## 三、Pillar 3：搜索页「UP 主服务端排序（粉丝数 / 等级）与身份筛选（UP 主 / 认证用户）」（P0）

### 3.1 四问产品准入论证（Mandatory 4-Question Gate）

1. **真实 B 站高频痛点（无重叠）**：
   - 经过 Sprint 24，搜索页「视频」Tab 已完整具备排序/时长/发布时间/分区 4 维官方服务端筛选；但切换到 **「UP 主」Tab** 时，实查 `bilibili.rs:718-735` 没有任何排序或身份参数！
   - 真实卡壳场景：用户搜一个创作者昵称关键字或领域词（如 `"摄影"`、`"科普"`、`"英语"`、`"老番茄"`），结果列表常混入大量 0 粉丝普通用户或同名小号，用户无法按 **「粉丝数由高到低 (`fans`)」** 或 **「等级由高到低 (`level`)」** 快速锁定头部大 V，也无法一键筛出 **「仅 UP 主 (`user_type=1`)」** 或 **「认证用户 (`user_type=3`)」**。
2. **真 B 站官方服务端数据闭环与 `0 DOM` 门控**：
   - 100% 走 B 站官方 WBI 签名搜索接口 `GET /x/web-interface/wbi/search/type`（`search_type=bili_user`），透传官方参数：
     - `order`：白名单 `""`（默认排序） / `"fans"`（粉丝数） / `"level"`（用户等级）；
     - `order_sort`：当 `order` 非空时传 `"0"`（由高到低降序）；
     - `user_type`：白名单 `0`（全部用户） / `1`（UP 主） / `2`（普通用户） / `3`（认证用户）；
   - **访客态与登录态 100% 均可用**，绝无前端假排序/假过滤；
   - **严格 `0 DOM` 门控**：仅当 `activeTab === user` 且已发起搜索（`!isIdle`）时呈现；在空态、视频/番剧/影视/直播 Tab 下严格 **`0 DOM`** 且绝不传递相关参数！
3. **极简克制与 Design System v3.0（三端明细）**：
   - **0 新增主导航、0 卡片贴纸、0 `backdrop-filter` / `contain: layout` / `:global(:root)`**；
   - 完全复用 `SearchPageView.vue` 视频筛选条同一套极简 `.filter-row` + `.filter-pill` 视觉规范（两行紧凑无边框筛选：`排序：默认排序 / 粉丝数 / 等级` + `身份：全部用户 / UP 主 / 认证用户`，仅在非默认状态显示轻文字 `重置筛选`）；
   - 桌面（`1440×900`）& 平板（`1138×710` / `768×1024`）：紧凑两行自然对齐搜索结果列；
   - 手机（`390×844` / `320×640`）：单行横向可滚或整齐换行、每枚筛选芯片触控高度 `>= 44px`、零横向溢出、深色态严守 `:root[data-appearance="dark"] .xxx`。
4. **真机账号安全可验性（`今春杪` uid `40870994`）**：
   - **100% 纯只读 GET，访客与登录态均可无损实测**！真机搜索 `"科技"` 或 `"动漫"` 切至「UP 主」Tab → 切换 `粉丝数` / `等级` / `认证用户` 即时验证结果按真实粉丝数由高到低重排、且零影响用户账号任何数据。

### 3.2 功能与接口规格

1. **Rust 后端 + Host RPC（`bilibili.rs:718` + `host.rs`）**：
   - 新增 `search_users_filtered(&self, keyword: &str, page: u32, order: Option<&str>, user_type: Option<u8>, signer: &WbiSigner)`（保留原有 `search_users` 作为默认包装以兼容既有调用）；
   - 白名单校验：
     - `order` 仅接受 `"fans"` / `"level"`（其他值归一化为空不传，避免非法参数触发风控）；当 `order` 命中 `"fans"` 或 `"level"` 时同步写入 `("order", order)` 与 `("order_sort", "0")`；
     - `user_type` 仅接受 `1 | 2 | 3`（其他/0 时写入 `("user_type", "0")` 或省略）；
   - 全部纳入 WBI 签名计算（保持既有失败回退非 WBI 兜底逻辑同样携带完整筛选参数！）；
   - Host RPC `search.users` 透传可选 `order?: default | fans | level` 与 `userType?: 0 | 1 | 2 | 3`。
2. **前端搜索页接入（`stores/search.ts` / `useSearchPage.ts` / `SearchPageView.vue` / `types/search.ts`）**：
   - `searchStore` 新增 `userOrder: SearchUserOrder`（默认 `default`）与 `userType: SearchUserType`（默认 `0`）；
   - `userRequestKey` 纳入 `${keyword}|${userOrder}|${userType}|${page}`，切换排序或身份立即取消过期请求并重新从第 1 页拉取，切回视频 Tab 或重置筛选均互不干扰；
   - 新增 `hasActiveUserFilters = computed(() => store.userOrder !== default || store.userType !== 0)` 与 `resetUserFilters()`，空结果时提供一键「重置筛选条件」文字链；
   - 保持 `blocklistStore.isUpBlocked(user.mid)` 既有屏蔽规则与 `humanizeAppError` 统一错误提示。

### 3.3 验收标准
- [ ] **Rust 单元测试**：覆盖 `search_users_filtered` 白名单校验（`fans`/`level` + `order_sort=0`、`user_type=0/1/2/3`、非法值安全兜底）及 WBI/降级路径参数透传。
- [ ] **Web 单元测试**：覆盖筛选区仅在 `activeTab === user && !isIdle` 渲染（其余 Tab 严格 `0 DOM`）；切换 `粉丝数`/`等级`/`UP 主`/`认证用户` 真实调用 `services.search.users` 并重置分页；`resetUserFilters` 恢复默认并重拉。
- [ ] **3 端视觉与真机验收**：`1440×900` / `1138×710` / `768×1024` / `390×844` / `320×640` 浅+深双主题零溢出、触控 `>= 44px`；真机搜索热点词切「UP 主」Tab 实测排序与认证筛选生效。

---

## 四、明确不做的事（Non-Goals / 纪律防线）

1. **不做任何 K 歌 / 练唱 / 音频 DSP 插件或音乐化漂移**（严守 Law 6）。
2. **不新增任何常驻主导航栏 Tab、不新增首页任何控件、不在任何视频或海报封面叠加角标贴纸**（严守 Law 4 & Design System v3.0）。
3. **严禁使用 `backdrop-filter`、`contain: layout`、或 Vue `<style scoped>` 内的 `:global(:root...)`**（严格通过 `check:ui-rules` 与 `dist` CSS 扫描）。
4. **不在联合投稿团队条上给每个合作 UP 堆「关注」按钮**：保持单行头像+昵称+分工极简纯浏览，点击直达对应 UP 主空间即可完成关注与分组管理，遵守 1-Primary-Action 原则。
5. **不在 UP 主搜索里堆叠「升序/降序切换」与「按 1–6 具体等级下拉」等低频复杂控件**：固定高频降序（粉丝数最多 / 等级最高）+ 3 档高频身份（全部 / UP 主 / 认证用户），做到零心智负担。

---

## 五、质量、设计工艺与性能硬门槛（Release Ship Gate）

1. **全量自动化测试绿灯**：
   - `apps/web`: `npm run check:architecture` + `npm run check:ui-rules` + `vue-tsc --noEmit` + 全量 `vitest run` + `vite build` + dist CSS 零裸 `:root[data-appearance=dark]` 污染验证 100% PASS。
   - `native/`: `cargo test` 全量 PASS（含 `ViewData.staff`、`RawPgcSeason.seasons`、`LiveParentArea.sub_areas` + `area_id`、`search_users_filtered`）。
   - Desktop Electron / Flutter / 插件测试全绿，构建并校验最新 AppImage 与 ARM64 APK（含 provenance 校验）。
2. **Design System v3.0 视觉终审**：全端（`1440×900` / `1138×710` / `320×640` 浅+深）评分 **`>= 90/100`**，零 P0/P1 视觉与对比度缺陷。
3. **性能与流畅度硬红线 (`tool/perf-audit.mjs`)**：`EXIT_CODE: 0`，三端 12/12 组合稳定 60fps（`rAF p99 <= 20ms`），`0` LongTasks，50 路由导航堆增长 `<= 15%`。
4. **小米平板 5 Pro 真机硬件实测必检矩阵（`今春杪` uid `40870994`，100% 纯只读零账号污染！）**：
   - **必测 #1（Pillar 1 — 多季 PGC + 联合投稿）**：打开《咒术回战》（`ss34430`）验证 `选集` 顶部真实呈现多季切换条并点击无损切换另一季正常起播；打开一部真实联合投稿热门视频验证 `创作团队` 条呈现全部合作者角色并点击直达合作 UP 空间；对照单 UP 视频与单季剧集确认严格 `0 DOM`。
   - **必测 #2（Pillar 2 — 直播二级细分区）**：打开 `/live` 广场确认「推荐」与「关注主播」下 `0 DOM`；选中「网游 / 手游 / 单机」验证弹出真实二级子分区（如 `英雄联盟` / `原神`），点击子分区加载对应实时直播间列表并点击进入正常起播。
   - **必测 #3（Pillar 3 — 搜索 UP 主排序与身份筛选）**：在 `/search` 搜索热点词切至「UP 主」Tab，切换 `粉丝数` / `等级` / `认证用户` 验证真实服务端按粉丝数重排与认证筛选生效，切回视频 Tab 确认 UP 筛选条 `0 DOM`。
   - **必测 #4（回归守卫）**：冷启 `<= 1000ms`，`0` 崩溃/ANR，保留真实登录态与本地数据，点播与直播（含 `hls-fmp4`）回归全绿。
