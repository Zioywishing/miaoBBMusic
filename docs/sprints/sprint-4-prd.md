# MiaoMusic Sprint 4 PRD — 完整 B 站社交动态、稍后再看、云端历史与合集生态

- **文档版本**：v1.0
- **负责角色**：Product Director (`studio-pm`)
- **前置基线**：Sprint 1–3（推荐/热门/评论/弹幕/EQ/循环 + 常驻迷你播放器/云端收藏/发弹幕/搜索筛选与搜人 + CC 字幕练唱/纯听频谱/定时关闭/SQLite 书签/命令面板）
- **核心设计基线**：严格遵守 [`docs/ui-guidelines.md`](../ui-guidelines.md)（黑白灰极简美学、全链路 `border-box`、克制导航密度、320px–1440px 零横向溢出、Desktop + 小米 Pad 5 Pro 双端 60fps 体验）。

---

> **永久产品宪章约束**：本迭代所有页面（`/following` 关注动态、`/favorites` 稍后再看、`/history` 云端历史、`ugc_season` 合集、评论区与 `VideoTile` 快捷菜单）均须 100% 遵守 [`docs/sprints/product-principles.md`](./product-principles.md)——采用「A · 纯白」无框细线编辑极简美学、细下划线标签切换、零卡片边框与零徽章汤；任何音视频增强一律走 `.mbplugin`，严禁写入 Core。

## 0. 产品愿景与 Sprint 4 目标

经过 Sprint 1–3，MiaoMusic 已具备顶级的听歌练唱工作室能力与核心 B 站观影闭环。**Sprint 4 旨在补齐重度 B 站用户日常高频使用的最后 5 块核心拼图，实现真正意义上的「无痛替代官方客户端」**：
1. **追更不漏番（关注动态 `/following`）**：第一时间刷到关注 UP 主的新歌翻唱与新投稿，支持按单个 UP 主一键筛选。
2. **随手暂存队列（稍后再看）**：看到想听的歌一键「稍后再看」，随时整表「播放全部」或「清除已看完」。
3. **跨端无缝续看（B 站云端观看历史）**：在网页/手机 B 站看到一半的 Live 或教程，打开小米 Pad 5 Pro 历史页直接接续进度。
4. **专辑与系列连播（合集 `ugc_season`）**：完整解析 B 站合集与分节剧集，看专辑、追翻唱合集自动连播下一集。
5. **评论自管理与极速操作（删除自有评论 + 卡片 `⋯` 快捷菜单）**：支持删改误发评论，并在任意视频卡片上零跳转一键「下一首播放 / 加入队列 / 稍后再看 / 查看 UP 主」。

---

## 1. 范围划分（P0 vs P1）

| 优先级 | 模块 | 交付范围 |
| :--- | :--- | :--- |
| **P0（必须交付）** | 1. 关注动态 (`/following`) | 对接真实 `/x/polymer/web-dynamic/v1/feed/all?type=video` 与关注 UP 列表；顶部紧凑单行横向 UP 头像筛选条（全部 / 按 UP 过滤）；刷新与无限滚动；未登录友好引导；顶栏 5 项极简导航（`首页 / 动态 / 搜索 / 历史 / 收藏`）320px 零拥挤。 |
| **P0（必须交付）** | 2. 稍后再看 (Watch Later) | 对接真实 `/x/v2/history/toview`（列表、增删、清除已看完、整表播放全部/加入队列）；融入 `FavoritesPage` 顶部分段（`本地收藏 \| B 站收藏夹 \| 稍后再看`）；`VideoDetailPage` 互动栏与 `VideoTile` 快捷菜单支持一键加入/移出。 |
| **P0（必须交付）** | 3. B 站云端观看历史 (`/history`) | `HistoryPage` 顶部 `UiSegmented` 切换（`本地记录 \| B 站云端历史`）；对接 `/x/web-interface/history/cursor` 游标分页、按日期分组、播放进度条展示与云端进度续播、单条删除。 |
| **P0（必须交付）** | 4. 合集与列表 (`ugc_season`) | `video.getDetail` 解析 `ugc_season`（支持多分节 `sections` 与剧集列表）；Watch Page 右侧栏 `WatchQueuePanel` 与播放器侧栏 `PlayerQueuePanel` 新增 `合集` 切换；Auto-Next 及上一首/下一首无缝跨集连播。 |
| **P0（必须交付）** | 5. 评论删除 & 卡片快捷菜单 | 登录用户可在自己发布的根评论/子回复上确认删除（`/x/v2/reply/del` + 乐观移除回滚）；`VideoTile` 配备轻量懒渲染 `⋯` 快捷菜单（`下一首播放 / 加入队列 / 稍后再看 / 查看 UP 主`）。 |
| **P0（硬性守卫）** | 6. 导航密度、零溢出与零泄漏门禁 | 320px–1440px 全视口 0 横向溢出；顶栏 5 项不换行不裁切；卡片菜单全局单例懒挂载 0 内存泄漏；`rAF p99 <= 24ms`；0 Console/Logcat 报错。 |
| **P1（弹性增强）** | 命令面板快速入口扩展 | 在 Sprint 3 `Ctrl/Cmd + K` 命令面板中增补直达 `关注动态` 与 `稍后再看` 的快捷跳转指令。 |

---

## 2. 功能规格与验收标准（P0）

### 2.1 关注动态（`/following`）— P0

#### 用户故事
> 作为关注了一批音乐区/翻唱 UP 主的用户，我希望一打开「动态」就能看到他们最新投稿的视频流，并能点击顶部某个 UP 主头像只看 TA 的近期更新，刷完一键刷新，不错过任何新作。

#### 路由与导航密度设计
- 新增一级路由 `/following`（纳入 `App.vue` `<KeepAlive>` 缓存列表，`motionOrder: 1`；顺延 `搜索: 2`、`历史: 3`、`收藏: 4`、`设置: 5`）。
- **顶栏克制规范（严防窄屏拥挤）**：
  - `AppShell.vue` 主导航严格保持 5 个两字短词：**`首页`** \| **`动态`** \| **`搜索`** \| **`历史`** \| **`收藏`**（右侧仅保留 `设置` 图标，迷你播放器激活时顶栏 `<Play />` 已隐藏）。
  - 响应式间距梯度：Desktop (`> 750px`) `gap: 1.75rem`；中屏 (`<= 750px`) `gap: 1.05rem, font-size: .8rem`；窄手机 (`<= 420px`) `gap: .75rem, font-size: .78rem`；超窄屏 (`<= 350px`) `gap: .55rem, font-size: .75rem`；所有导航项 `white-space: nowrap`，实测在 `320px` 极限视口下仍留有充足呼吸空间，**0 换行、0 截断、0 溢出**。

#### 后端 / RPC 契约要求
1. `feed.following`：调用真实 B 站 `GET /x/polymer/web-dynamic/v1/feed/all?type=video`（支持可选 `offset` 分页游标与 `hostMid` 按指定 UP 主过滤）。返回 `items`（含 `dynamicId`, `videoId`/`bvid`, `aid`, `title`, `authorId`, `authorName`, `authorAvatar`, `coverId`, `durationMs`, `plays`, `danmakuCount`, `pubTs`, `pubTimeLabel`）、`offset`、`hasMore`。
2. `feed.followingUps`（或首屏合并返回）：调用 `/x/polymer/web-dynamic/v1/portal`（必要时回退关注列表）获取近期活跃关注 UP 列表 `{ mid, name, avatar, hasUpdate }[]`。

#### 界面与交互规格
1. **未登录态**：极简黑白灰空态：`未登录 B 站账号` + `登录后查看你关注的 UP 主最新视频动态` + 主按钮 `去登录`（跳转 `/login`）。
2. **顶部关注 UP 横向筛选条**：
   - 紧凑单行横向滚动容器（仅容器内部可横向轻扫，绝不撑宽页面），首项为 **`全部关注`**，其后依次展示关注 UP 的圆形头像（`2.5rem × 2.5rem`，破图回退单色首字）+ 单行截断昵称（`max-width: 4.5rem`）。
   - 有新投稿的 UP 头像右上角附极简 `6px` 单色小圆点（`var(--ink)` + `var(--surface)` 描边环）；选中态使用清晰 `2px solid var(--ink)` 头像外环 + 加粗名称。
   - 点击任意 UP 立即切换筛选并展示视频网格骨架（带请求版本号防快速连点竞态）；再次点击同一 UP 或点击 `全部关注` 恢复全量动态。
3. **动态视频网格与刷新**：
   - 顶部右侧配备紧凑 `刷新` 按钮（`RefreshCw`，请求中旋转防重），支持 `IntersectionObserver` 无限滚动 + `加载更多` 兜底。
   - 复用 `VideoTile` 网格（支持 `MediaCover` 变形直达播放页、点击 UP 名称进 `/space/:mid`、`#meta` 展示相对发布时间如 `2小时前` / `昨天`、并附 `⋯` 快捷菜单）。
   - 空态（无关注 UP 或该 UP 暂无视频动态）与失败态（明确中文提示 + `重试` 按钮）。

#### 验收标准（AC）
- [ ] **AC-FLW-1**：顶栏 5 项（`首页 / 动态 / 搜索 / 历史 / 收藏`）在 `320px`、`390px`、`710px`、`1138px`、`1440px` 全视口清晰舒展，0 换行、0 裁切、0 横向溢出。
- [ ] **AC-FLW-2**：未登录访问 `/following` 显示友好登录引导；登录后加载真实关注 UP 视频动态并支持无限滚动与刷新。
- [ ] **AC-FLW-3**：点击顶部关注 UP 筛选条可准确按单个 UP 过滤视频流，快速切换无乱序回写；点击卡片平滑变形进入播放页。

---

### 2.2 稍后再看（Watch Later）— P0

#### 用户故事
> 作为经常在首页/动态里一次性发现好几首想听歌曲的用户，我希望在任意视频卡片或详情页一键加入「稍后再看」，睡前或练唱时打开「稍后再看」一键「播放全部」串烧播放，播完后一键「清除已看完」。

#### 后端 / RPC 契约要求
1. `toview.list`：调用 `GET /x/v2/history/toview`，返回 `items`（含 `videoId`/`bvid`, `aid`, `cid`, `title`, `authorId`, `authorName`, `coverId`, `durationMs`, `progressMs`, `progressPercent`, `watched`, `addAt`, `invalid`）与 `total`。
2. `toview.add`：调用 `POST /x/v2/history/toview/add`（`bvid`/`aid`, `csrf`）。
3. `toview.remove`：调用 `POST /x/v2/history/toview/del`（`aid`, `csrf`）。
4. `toview.clearWatched`：调用 `POST /x/v2/history/toview/del`（`viewed=true`, `csrf`），仅清除已看完条目。

#### 界面与交互规格
1. **无导航膨胀的一级承接（`FavoritesPage` 三分段）**：
   - 将 `FavoritesPage` 顶部分段切换扩展为三项：**`本地收藏`** \| **`B 站收藏夹`** \| **`稍后再看`**（与收藏/暂存心智完全契合，无需在顶栏增加第六个 Tab）。
   - 未登录切入 `稍后再看` 展示友好登录提示与 `去登录` 按钮。
   - 已登录工具栏展示：`共 N 个视频`、主按钮 **`播放全部`**（过滤失效视频写入 `queueStore` 并立即播第一首）、**`加入队列`**、**`清除已看完`**（无已看完项时禁用，操作中加载态防重，成功后轻提示 `已清除 X 个已看完视频`）以及 `刷新` 图标。
   - 视频网格复用 `VideoTile`，展示封面底部播放进度条（`progressPercent`）、`#meta` 显示 `已看完` 或 `看到 MM:SS`、支持单条 `移出`（乐观移除 + 失败回滚）。
2. **随手一键「稍后再看」入口**：
   - **`VideoDetailPage`（`VideoInteractBar`）**：在互动操作行新增紧凑 **`稍后再看`** 切换按钮（`Clock` / `ListVideo` 图标，状态切换 `稍后再看` ↔ `已在稍后再看`，乐观切换 + 失败回滚；未登录点击给予清晰登录引导）。
   - **`VideoTile` `⋯` 快捷菜单**：提供 `加入稍后再看`（已在列表中或在稍后再看页时显示 `移出稍后再看`），点击立即乐观提示反馈。

#### 验收标准（AC）
- [ ] **AC-WL-1**：在 `FavoritesPage` 切换至 `稍后再看` 可查看真实 B 站稍后再看列表（未登录展示登录引导），`播放全部` 与 `加入队列` 正常生效。
- [ ] **AC-WL-2**：在 `VideoDetailPage` 互动栏与任意 `VideoTile` 快捷菜单点击「稍后再看」可真实增删，切至稍后再看列表即时同步。
- [ ] **AC-WL-3**：点击 `清除已看完` 仅移除已看完条目并保留未看完条目；单条移出具备乐观更新与失败回滚。

---

### 2.3 B 站云端观看历史合并（`/history`）— P0

#### 用户故事
> 作为同时在电脑网页、手机 B 站和小米 Pad 5 Pro 上看视频的用户，我希望在「历史」页切换查看 B 站云端观看历史，直接接着手机上看到一半的进度在平板上续看。

#### 后端 / RPC 契约要求
1. `history.cloud.list`：调用真实 `GET /x/web-interface/history/cursor`（`business=archive`, `max`, `view_at`, `ps=20`），返回按观看时间倒序的云端视频记录（含 `videoId`/`bvid`, `aid`, `cid`, `title`, `authorId`, `authorName`, `coverId`, `durationMs`, `positionMs`, `progressPercent`, `watchedAt`, `finished`）及下一页游标 `{ max, viewAt, hasMore }`。
2. `history.cloud.remove`：调用 `POST /x/v2/history/delete`（`kid=archive_{aid}`, `csrf`），删除单条云端历史。

#### 界面与交互规格
1. **`HistoryPage` 顶部双分段切换**：
   - 新增 `UiSegmented`：**`本地记录`** \| **`B 站云端历史`**。
   - `本地记录` 保持现有离线 SQLite 能力 100% 不变（本地搜索筛选、日期分组、清空本地历史）。
2. **`B 站云端历史` 交互细节**：
   - 未登录展示极简引导 `登录后同步你在 B 站其他设备看过的视频` + `去登录`。
   - 已登录按 `今天` / `昨天` / `更早` 日期分组渲染 `VideoTile` 网格，支持游标无限滚动加载（`IntersectionObserver` + `加载更多`）、刷新按钮与当前已加载记录的关键词筛选。
   - 每张卡片展示封面底部进度条与 `#meta` 进度徽标（`看到 MM:SS` / `已看完` + 观看时间）。
   - **跨端进度无缝续播**：点击云端历史卡片进入 `/video/:videoId` 时，若存在有效未看完进度（`positionMs > 5000` 且 `!finished`），将进度同步传递给详情页续播条（或支持直接定位续播），让平板无缝接力手机/网页进度！
   - 支持单条云端记录删除（`×` 按钮，乐观移除 + 失败回滚）；不提供危险的一键清空 B 站全网云端历史按钮以防误操作（`清空历史` 按钮仅作用于 `本地记录`）。

#### 验收标准（AC）
- [ ] **AC-HIS-1**：`HistoryPage` 可瞬时切换 `本地记录` 与 `B 站云端历史`，状态独立互不干扰；未登录在云端标签页友好引导登录。
- [ ] **AC-HIS-2**：`B 站云端历史` 真实展示跨端历史、日期分组、封面进度条与游标无限加载；点击未看完视频进入详情页可精准呈现对应云端续播时间点。
- [ ] **AC-HIS-3**：单条云端历史删除真实调用 `/x/v2/history/delete` 且具备失败回滚。

---

### 2.4 合集与列表（`ugc_season`）— P0

#### 用户故事
> 作为在 B 站听整张专辑合集、追系列翻唱或吉他系列课的用户，我希望在播放页右侧栏和全屏播放器侧栏里直接看到完整的「合集」目录，随时点播任意一集，并且播完当前集后自动连播合集下一集。

#### 后端 / 契约要求
- 零额外请求：在 Rust `native/core` 解析 `/x/web-interface/view` 响应时，一并提取 `data.ugc_season` 写入 `VideoDetailDto.season`：
  ```ts
  interface VideoSeasonEpisodeDto {
    epId: number
    aid: number
    videoId: string // bvid
    partId: string  // cid
    title: string
    durationMs: number
    coverUrl: string
  }
  interface VideoSeasonSectionDto {
    sectionId: number
    title: string
    episodes: VideoSeasonEpisodeDto[]
  }
  interface VideoSeasonDto {
    seasonId: number
    title: string
    epCount: number
    sections: VideoSeasonSectionDto[]
  }
  ```

#### 界面与交互规格
1. **Watch Page（`WatchQueuePanel.vue`）与播放器侧栏（`PlayerQueuePanel.vue`）统一集成**：
   - 当视频包含 `season` 时，面板内自动出现 **`合集`** 分页（与 `分 P`、`播放队列` 并列，通过清晰 `UiSegmented` 切换；若当前未处于手动播放队列播放状态，默认激活 `合集` 分页）。
   - 合集头部展示：合集标题（单行省略 + Tooltip）+ 当前进度计数（如 `3 / 18`）+ 紧凑操作 **`加入队列`**（将当前合集全部剧集加入播放队列）。
   - 若合集包含多个分节（`sections.length > 1`），顶部提供轻量 `UiSelect` 分节切换器。
   - 列表高亮当前正在播放的剧集（`ep.videoId === currentVideoId`）并自动滚动至可视区域；点击任意剧集平滑切换播放（记住封面预览）。
2. **无缝跨集自动连播（Auto-Next & 上/下一首）**：
   - 确立清晰无歧义的下一首优先级链：
     1. 当前多 P 视频的下一分 P；
     2. 活跃手动播放队列（`queueStore`）的下一首；
     3. **当前合集（`ugc_season`）的下一集**（跨 `section` 顺延）；
     4. 相关推荐首条（`nextRelated`）。
   - 播放器与 `MiniPlayerBar` 的「上一首 / 下一首」按钮及后台 Auto-Next 均遵循该优先级，实现合集整表无缝连播（含后台迷你播放器静默切下一集不劫持路由）。

#### 验收标准（AC）
- [ ] **AC-SEA-1**：打开属于 B 站合集的视频时，Watch Page 右栏与全屏播放器侧栏均完整展示合集标题、分节（如有）、剧集列表与当前高亮集。
- [ ] **AC-SEA-2**：点击合集内任意剧集准确切播对应视频；点击「加入队列」将整部合集导入播放队列。
- [ ] **AC-SEA-3**：开启 Auto-Next 且未启用手动队列时，播完当前合集剧集（含后台 `MiniPlayerBar` 态）自动连播合集下一集；「下一首 / 上一首」按钮可在合集剧集间自由切换。

---

### 2.5 评论删除 & 卡片快捷菜单 — P0

#### 2.5A 删除自己的评论（`CommentItem.vue` / `CommentSection.vue`）
- **后端 RPC**：新增 `comments.delete` → 调用真实 `POST /x/v2/reply/del`（`type=1`, `oid=aid`, `rpid`, `csrf`）。
- **权限与展示**：仅当 `authStore.status === authenticated` 且 `String(comment.memberMid) === String(authStore.user?.mid)` 时，在评论底部操作行（`赞` / `回复` 右侧）展示克制的单色 `删除` 按钮（默认 `var(--muted)`，悬停 `#b44137`），根评论与楼中楼子回复均支持。
- **二次确认与乐观更新**：
  - 点击弹出极简 `UiDialog`（标题 `删除评论`，文案 `确定删除这条评论吗？删除后无法恢复。`，操作 `取消` / `确认删除`）。
  - 确认后乐观移出该评论并同步扣减 `total` / 父评论 `replyCount`；若接口失败（网络异常/权限变更），精准恢复原评论与计数并显示行内错误提示。

#### 2.5B `VideoTile` 卡片快捷菜单（`⋯` Quick Action Menu）
- **视觉克制与触控可达性**：
  - 在 `VideoTile` 标题/信息区右下（或卡片动作区不与页面专属删除按钮冲突的位置）提供极简 `⋯`（`MoreHorizontal`）图标按钮。
  - 键鼠端（`@media (hover: hover)`）默认隐藏（`opacity: 0`），卡片悬停或键盘聚焦时平滑显现；触屏端（`@media (hover: none)`，如小米 Pad 5 Pro 与手机）以柔和低存在感常显（`opacity: .72`），触控热区 `>= 2.25rem × 2.25rem`。
  - 严格 `@click.stop`，绝不误触发视频跳转或干扰 `MediaCover` 连续变形动画。
- **全局单例懒挂载（零内存与 DOM 膨胀）**：
  - 菜单弹层仅在点击 `⋯` 时懒挂载（卡片闭合态 0 额外弹出层 DOM）；全局同一时刻最多打开 1 个卡片菜单，点击外部、按 `Esc`、触发页面滚动或打开另一张卡片菜单时自动关闭并清理监听。
- **菜单动作项（黑白灰 `UiPopover` 列表）**：
  1. **`下一首播放`**（插入当前播放队列下一位并提示 `已设为下一首播放`）
  2. **`加入队列`**（追加至播放队列末尾并提示 `已加入播放队列`）
  3. **`稍后再看`** / **`移出稍后再看`**（调用 `toview.add` / `toview.remove`，未登录提示先登录）
  4. **`查看 UP 主`**（当 `authorId` 存在时显示，直达 `/space/:mid`）
- **覆盖页面**：`HomePage`、`FollowingPage`、`SearchPage`（视频）、`FavoritesPage`（本地/云端/稍后再看）、`SpacePage`、`HistoryPage`（与页面自带的移除操作合理整合、绝不重叠）。

#### 验收标准（AC）
- [ ] **AC-CMT-1**：登录后仅在本人发表的根评论与子回复上显示 `删除` 按钮（他人评论不显示）；确认删除真实调用 `/x/v2/reply/del`，乐观移除并更新评论计数，失败精准回滚。
- [ ] **AC-TILE-1**：在桌面悬停与小米 Pad 5 Pro 触屏下均可流畅唤起 `VideoTile` `⋯` 菜单，不误跳播放页、不破坏封面变形。
- [ ] **AC-TILE-2**：菜单内 `下一首播放`、`加入队列`、`稍后再看`、`查看 UP 主` 全部即时生效并有清晰状态反馈；页面滚动或切换卡片时前一个菜单自动关闭，无重叠与泄漏。

---

## 3. 密度、性能与零泄漏硬性验收门禁

所有门禁须在 **320px 极窄视口**、**Phone (`390×844`)**、**小米 Pad 5 Pro 竖屏 (`710×1138`) & 横屏 (`1138×710`)**、**Desktop (`1440×900`)** 及 **浅/深双主题** 下实测通过：

| 门禁类别 | 指标 / 检查项 | 通过阈值（Hard Gate） |
| :--- | :--- | :--- |
| **导航与全端溢出** | `document.documentElement.scrollWidth <= window.innerWidth` | `320px–1440px` 全视口 **0px** 横向溢出（含 5 项顶栏、UP 头像条、稍后再看工具栏、历史双分段、合集列表、迷你播放器） |
| **滚动流畅度** | `/following`、`/history` 云端、`/favorites` 稍后再看、含 `ugc_season` + 评论的播放页连续滚动 | **`rAF p99 <= 24ms`**（稳定贴近 60fps） |
| **零内存与 DOM 泄漏** | 连续切换 UP 筛选/分段标签 20 次 + 开关卡片 `⋯` 菜单 20 次 | **0** 残留隐藏菜单 DOM、**0** 泄漏 `IntersectionObserver` / `document` 监听器 |
| **统一盒模型** | `npm --prefix apps/web run check:ui-rules` + 运行时计算样式 | **0** 非 `border-box` 元素（含伪元素与 Shadow DOM） |
| **即时交互反馈** | UP 筛选点击、稍后再看切换、评论删除、卡片菜单操作首帧响应 | **`<= 50ms`** 呈现加载/乐观态，失败 100% 可回滚与重试 |
| **未登录与离线韧性** | 未登录遍历 `/following`、`/favorites`（3 标签）、`/history`（2 标签）、评论区、卡片菜单 | **0** 崩溃、**0** 死态；本地收藏与本地历史 100% 离线可用，云端入口全部友好引导登录 |
| **运行时纯净度** | Console / Unhandled Rejection / Android `logcat` | **0** 未捕获异常、**0** 崩溃、**0** WebView 错误 |

---

## 4. 后续展望（Sprint 5+ 方向）

当 Sprint 4 补完整个 B 站日常社交与集合生态后，MiaoMusic 已达成「极简黑白灰高颜值 + 完整 B 站功能 + 顶级音乐练唱工具」三位一体。下一阶段可聚焦原生系统级体验升级：
1. **Android 原生 MediaSession / 锁屏与通知栏媒体控件 / 蓝牙耳机线控与前台服务保活**（小米 Pad 5 Pro 熄屏听歌终极形态）。
2. **单曲专属音频配置记忆（Per-Video EQ / 人声分离记忆）与离线音频缓存**（通勤无网练唱）。
3. **动态图文/专栏轻浏览与消息中心（点赞/回复通知提醒）**。
