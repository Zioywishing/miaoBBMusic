# MiaoBili Sprint 22 产品需求文档（PRD）

- **分支**：`sprint/22-bili-complete`（基于 `main` `1c4f862`）
- **版本定位**：长按点赞「一键三连」+ 评论 `@用户` 空间直达 · 消息中心原地快捷回复与点赞 · B 站官方「新番 / 国创每日放送时间表」
- **遵循宪章**：《MiaoBili 产品宪法 v2.1（Law 1–6）》《四问产品准入铁律》（`docs/product/feature-rigor-audit.md` 第 4 章）《Design System v3.0 视觉工艺规范》（`docs/design/ui-craft-skill.md`）
- **覆盖平台**：Desktop（`1440×900` AppImage / Electron）· Tablet（小米平板 5 Pro `1138×710` / `710×1138` ARM64 APK）· Phone（`390×844` / `360×800` / `320×640`）× 浅色 / 深色双主题

---

## 0. 最新 `main`（`1c4f862`）实地源码盘点与候选淘汰记录

立项前已对 `kubuntu` 最新 `main`（`1c4f862`）全仓接口、组件与页面完成只读实查，彻底剔除已建成功能与违背四问闸门的候选方案：

| 候选方向 | 实地核验事实（`1c4f862` 精确源码定位） | 结论 |
| :--- | :--- | :--- |
| **动态页常看 UP 头像条 + `host_mid` 服务端筛选** | `bilibili.rs` 已实现 `/x/polymer/web-dynamic/v1/portal` + `feed/all?host_mid=`，`useFollowingPage.ts` 与 `FollowingPageView.vue` 已上线 | **淘汰（已建成）** |
| **动态卡片真实点赞 / 取消赞** | `bilibili.rs` 已实现 `POST /x/dynamic/feed/operate/like`，`DynamicFeedCard.vue:681` 已上线 | **淘汰（已建成）** |
| **删除自己评论 / 评论 BV/av/时间戳/外链解析** | `bilibili.rs:4316` 已实现 `/x/v2/reply/del`；`richText.ts:1-115` 已支持 `BV/av/ep/ss`/时间戳/外链；`CommentSection.vue` 已完整上线 | **淘汰（已建成）** |
| **快捷键面板 `?` / 视频画面比例与镜像 / 桌面紧凑小窗 PiP** | `ShortcutHelpDialog.vue` 与 `PlayerView.vue:161-162, 2078-2328` 均已完整上线 | **淘汰（已建成）** |
| **高能进度条曲线 (`pbp`)** | 视频进度条叠加波形曲线视觉噪点风险高于日常收益，且非核心阻塞断层 | **暂缓（让位更高频日常痛点）** |
| **视频互动条长按点赞「一键三连」+ 评论 `@用户名` 真实 MID 直达** | 实查 `VideoInteractBar.vue:782` 仅有单击 `toggleLike`，`triple` 被藏在 `···` 二级菜单；`RawReplyContent`（`bilibili.rs:7566`）未解析官方 `content.members`，`CommentItem.vue:320` 将所有 `@用户名` 渲染为不可点击死文本 `<span>` | **✅ 立项 Pillar 1（P0）** |
| **消息中心 `/messages` 原地快捷回复 & 快捷点赞评论** | 实查 `MessagesPageView.vue:203-246` 全部通知行均为纯跳转只读，`RawMsgFeedTarget` 未解析 `like_state`，用户收到回复/`@` 哪怕回一句「谢谢」或点个赞都必须被迫跳离页面加载完整视频页并中断当前会话 | **✅ 立项 Pillar 2（P0）** |
| **B 站官方「新番 / 国创每日放送时间表」（`/pgc/web/timeline`）** | 实查 `bilibili.rs` 0 个 `/pgc/web/timeline` 接口；PGC 链路已有搜索、播放、追番与想看/在看/看过，唯独缺失看「今天/本周更新了什么新番与国创」的每周追更时间表（且游客态同样可用） | **✅ 立项 Pillar 3（P0）** |

---

## 一、Pillar 1：视频互动条长按点赞「一键三连」经典动效 + 评论区 `@用户` 空间直达（P0）

### 1.1 四问产品准入论证（Mandatory 4-Question Gate）

1. **真实痛点与复现场景**：
   - **场景 A（长按三连肌肉记忆）**：在 B 站看精彩视频时，「按住点赞按钮触发一键三连」是跨桌面鼠标、平板与手机用户最深植骨髓的日常操作。当前在 `VideoInteractBar.vue:782` 按住点赞毫无反应，用户必须先点 `···` 展开二级菜单再点「一键三连」，极度反直觉。
   - **场景 B（评论 `@用户` 死文本）**：B 站评论区与楼中楼高频出现 `回复 @某UP主` 或 `@某大佬 出来挨打`，当前 `CommentItem.vue:320` 只是高亮死文本，点击无任何反应，想看被 `@` 人的主页只能自己去搜索框手打昵称。
2. **为什么必须原生内置（而非插件）**：
   - 点赞/投币/收藏三连交互与评论区富文本实体导航均属于 B 站观看页最核心的原生社区互动基础能力，与 `VideoInteractBar`、`CommentSection` 及 Rust 评论模型深度耦合，必须由 Core 原生实现。
3. **为什么绝非伪需求 / 绝不破坏极简美学**：
   - **0 新增按钮、0 新增顶栏、0 布局像素增加**：长按三连直接附着在既有「点赞」按钮上，且在 `180ms` 短按宽限期内零任何动画干扰，只有明确长按才触发极克制的单色进度推进；
   - **100% 诚实数据（零假猜测）**：评论 `@用户名` 跳转严格基于 B 站 `/x/v2/reply/wbi/main` 与 `/x/v2/reply/reply` 真实返回的 `content.members`（精确 `uname -> mid` 映射）；无 `mid` 映射的文本维持纯 `<span>`，绝不拿用户名去盲搜凑数！
4. **3 端（Desktop / Pad / `320×640` Mobile）与真机账号安全红线**：
   - 触控端（Pad/Phone）处理好长按与页面滚动/系统长按菜单的防冲突（`touch-action` / 阻止默认上下文菜单 / 位移 `> 12px` 即取消长按），不影响单点点赞与上下滑动评论；
   - 保留 `···` 菜单内「一键三连」作为键盘与无障碍操作等价入口；
   - 未登录或已三连状态做好边界守卫（已三连不再重复发 `POST`），真机验收不强行消耗用户硬币（已三连/取消中途演示或离线/单测覆盖全写入链路）。

### 1.2 功能与接口规格

#### 1.2.1 长按点赞触发「一键三连」（`apps/web/src/components/video/VideoInteractBar.vue`）
1. **手势状态机（跨鼠标与触控统一 Pointer Events）**：
   - 触发条件：`!disabled && canAidInteract && !pendingAction`，且为鼠标主键（`event.button === 0`）或单指触控（忽略多指/右键）。
   - 记录起点 `(startX, startY)` 与 `holdState: idle | arming | holding | triggered`：
     - `0–180ms`（`arming`）：静默等待，**无任何视觉变化**，若松手则按正常 `@click="toggleLike"` 执行点赞/取消赞；
     - `180–750ms`（`holding`）：在「点赞」按钮内显示极克制的单色进度填充/底部进度线（配合 CSS custom property `--hold-progress`，且同步轻柔高亮「投币」「收藏」按钮轮廓提示三连联动；在 `@media (prefers-reduced-motion: reduce)` 下采用静默轮廓加深替代连续扫动动画）；
     - 取消条件：`pointermove` 位移 `> 12px`、`pointercancel`、`pointerleave`（鼠标离开按钮）、`blur` 或组件卸载 → 立刻清理计时器并复位 `idle`，绝不误触发三连也不误触发单击；
     - 到达 `750ms`（`triggered`）：抑制紧随其后的 `click` 事件（防三连后再触发一次取消点赞！），执行三连逻辑：
       - 若未登录 → 触发既有登录提示（不发无效请求）；
       - 若 `isTripled` 已为真 → 展示 2 秒轻提示「已完成一键三连」，不重复发 `POST`；
       - 否则复用既有 `executeTriple()` 调用真实 `POST /x/web-interface/archive/like/triple`，同步乐观更新 `liked`、`coined`、`favorited` 及三项计数，失败回滚并经 `humanizeAppError` 提示。
   - 触控防系统干扰：点赞按钮在长按期间通过 `@contextmenu.prevent` 防止移动端弹出系统上下文菜单，但不阻断正常页面滚动。

#### 1.2.2 评论区 `@用户名` 真实 MID 解析与空间直达
1. **Rust 后端（`native/core/src/infrastructure/bilibili.rs` + `native/host/src/host.rs`）**：
   - 在 `RawReplyContent`（`L7566`）新增字段：
     ```rust
     #[serde(default, deserialize_with = "deserialize_null_default")]
     members: Vec<RawReplyMentionMember>,
     ```
     其中 `RawReplyMentionMember` 宽松解析 `mid`（`deserialize_u64_lenient` 或字符串数字）与 `uname: String`。
   - 在 `CommentItem` 模型与 Host DTO 新增可选字段 `mentions?: Record<string, string>`（映射 `uname -> mid`，仅当 `members` 非空且含有效 `mid > 0` 与非空 `uname` 时填充，空则省略以保持 JSON 轻量）。
   - 同时覆盖主评论列表（`/x/v2/reply/wbi/main`）、楼中楼列表（`/x/v2/reply/reply`）与刚发表返回的评论对象。
2. **前端渲染与导航（`CommentItem.vue` / `CommentSection.vue`）**：
   - `CommentItem.vue`（`L320`）渲染 `segment.type === mention` 时：查找 `comment.mentions?.[segment.name]`：
     - 命中真实 `mid` → 渲染为极简 `<button type="button" class="mention-jump" :aria-label="前往  + segment.name +  空间" @click.stop="emit(openAuthor, mid)">{{ segment.text }}</button>`，复用既有 `openAuthor` 跳转 `/space/${mid}`；
     - 未命中 → 保持原样 `<span class="seg-mention">{{ segment.text }}</span>`（绝不做假跳转！）。

### 1.3 验收标准
- [ ] **长按三连单测**：验证短按（`< 180ms` / `< 750ms`）只触发普通 `toggleLike` 且不触发 `triple`；按住满 `750ms` 触发 `action: triple` 且紧随 `click` 被抑制（不会把刚点的赞取消）；移动 `> 12px` / `pointercancel` 安全取消；已三连不重复发 `POST`；未登录提示登录。
- [ ] **评论 `@用户` 单测**：Rust 单测验证 `content.members` 精确映射 `uname -> mid` 并忽略无效 `mid`；Web 单测验证命中 `mentions` 的 `@用户` 渲染为可点击按钮并触发 `openAuthor(mid)`，未命中的 `@普通文本` 仍为不可点击 `<span>`。
- [ ] **3 端视觉与无障碍检查**：`1440×900`、`1138×710`、`320×640` 浅/深双主题下点赞按钮尺寸与布局零变化，进度态与 `prefers-reduced-motion` 降级表现克制清晰。

---

## 二、Pillar 2：消息中心 `/messages` 原地快捷回复 & 快捷点赞评论闭环（P0）

### 2.1 四问产品准入论证（Mandatory 4-Question Gate）

1. **真实痛点与复现场景**：
   - **复现路径**：用户在平板/桌面后台通过 `MiniPlayerBar` 听视频，切到「消息中心 `/messages`」看到 5 条「回复我的」或「@我的」提醒。当前每条消息都是纯只读跳转行（`MessagesPageView.vue:203-246`），用户想随手回一句「谢谢」或点个赞，必须逐一点进原视频页（重新加载播放页与评论区，甚至打断正在播放的视频！）才能操作，交互链路冗长割裂。
2. **为什么必须原生内置（而非插件）**：
   - 消息收件箱与评论快速回复/点赞是 B 站社区互动核心闭环，直接复用已有 `comments.post` 与 `comments.like` 核心服务，属于 B 站客户端必备一等能力。
3. **为什么绝非伪需求 / 绝不破坏极简美学**：
   - **100% 真实服务端数据与双向状态**：Rust 端补齐解析 `/x/msgfeed/reply` 与 `/x/msgfeed/at` 返回的 `like_state` 呈现真实初始点赞态，点赞与回复直接调用真实 `POST /x/v2/reply/action` 与 `POST /x/v2/reply/add`；
   - **克制信息密度**：仅对确实支持评论互动的「回复我的 / `@我的`」行展示两枚极轻无边框行内文字动作（`赞`、`回复`），「收到的赞」「系统通知」与已删/不可评对象严格 **`0 DOM`**；行内回复框采用单行手风琴展开（同屏最多展开 1 行），默认折叠零视觉拥挤。
4. **3 端（Desktop / Pad / `320×640` Mobile）与真机账号安全红线**：
   - `320px` 手机端行内操作区与紧凑回复输入框单行清晰排布，操作触控高度 `>= 44px`、发送按钮防连点、零横向溢出；
   - 全程不打断后台 `MiniPlayerBar` 播放，点击 `赞`/`回复` 严格 `@click.stop` 不误触发整行跳转；
   - 所有异常（原评论已删 `-404`/`12006`、关闭评论 `12002`、风控、登录失效）统一经 `humanizeAppError` 行内提示并回滚点赞态；真机实测不向陌生人乱发垃圾回复（只验证行内展开/输入/取消及单测全链路覆盖，或仅对本人评论测试并清理）。

### 2.2 功能与接口规格

#### 2.2.1 Rust 后端数据补齐（`native/core/src/infrastructure/bilibili.rs`）
1. **`RawMsgFeedTarget` 补充 `like_state` 解析**：
   - 解析 `#[serde(default, deserialize_with = "deserialize_i32_lenient")] like_state: i32`（B 站官方字段：`1` 已赞，`0` 未赞）。
   - 在 `MessageItem`（Rust → Host JSON → Web `apps/web/src/types/messages.ts`）新增可选字段 `liked?: boolean`（`like_state == 1`，仅对 `reply` / `at` 透出）。
2. **确认 `extract_message_target` 回复坐标完备性**：
   - 确保 `reply` 与 `at` 通知在视频（`business_id == 1`）及动态（`business_id == 11 | 17`）场景下准确输出：
     - `oidStr`（字符串化 `subject_id`，避开 JS 53-bit 大整数精度丢失！）
     - `replyType`（`1 | 11 | 17`）
     - `rpid`（对方该条评论 ID，即 `source_id`，用作 `comments.like` 的 `rpid` 与 `comments.post` 的 `parent`）
     - `rootRpid`（根评论 ID，若 `root_id > 0` 则用 `root_id`，否则以 `rpid` 作为根评论，保证回复顶层评论与楼中楼均精准挂载到原对话树！）

#### 2.2.2 前端消息行内互动闭环（`MessagesPageView.vue` / `useMessagesPage.ts`）
1. **可互动判定守卫 (`canInlineInteract(item)`)**：
   - 仅当 `(item.kind === reply || item.kind === at)` 且 `item.target` 满足：
     - `replyType` 为 `1 | 11 | 17`；
     - `rpid > 0`；
     - 且存在有效 `oidStr`（或 `aid > 0` / `bvid`）；
   - 不满足（如 `like`、`system`、专栏/其他不可评类型、缺失 `rpid`）时，行内操作栏严格 **`0 DOM`**。
2. **原地快捷点赞**：
   - 点击 `赞`（`@click.stop`）：乐观翻转 `item.liked`，调用 `services.comments.like({ ...(oidStr ? { oidStr } : { videoId: bvid }), replyType, rpid, liked: nextLiked })`；并发按 `item.id` 加锁防连点；失败立即回滚并通过 `humanizeAppError` 展示行内/顶部轻提示。
3. **原地快捷回复（手风琴单行展开）**：
   - 点击 `回复`（`@click.stop`）：展开该行底部紧凑回复区（若其他行已展开则自动收起旧行，保持视觉整洁；自动聚焦输入框）；
   - 输入框文案：`placeholder="回复 @${actorName}…"`，支持 `Enter` / `Ctrl+Enter`（桌面 `Ctrl/Cmd+Enter` 发送，或单行 `Enter` 提交、移动端点击「发送」按钮）、`Esc` 收起；字数校验沿用评论区上限（1–1000 字），空输入禁用发送；
   - 提交调用 `services.comments.post({ ...(oidStr ? { oidStr } : { videoId: bvid }), replyType, message: trimmed, root: rootRpid > 0 ? rootRpid : rpid, parent: rpid })`；
   - 成功后自动收起输入框、清空草稿，并在该行操作区旁显示克制的 `已回复` 轻状态标识（及 2.4 秒轻提示「回复已发送」），同时不触发路由跳转、不中断当前播放！
   - 失败保留用户输入草稿不丢失，通过 `humanizeAppError` 在回复框下方内联展示中文报错原因。

### 2.3 验收标准
- [ ] **Rust 单元测试**：覆盖 `/x/msgfeed/reply` 与 `/x/msgfeed/at` 解析 `like_state`（`0/1`）及 `oidStr`（含 19 位动态 ID 零精度丢失）、`replyType`、`rpid`、`rootRpid`。
- [ ] **Web 单元测试**：覆盖 `canInlineInteract` 门控（`like`/`system`/无 `rpid` 严格 `0 DOM`）、快捷点赞乐观更新与失败回滚、手风琴展开/切换/Esc 收起、快捷回复精准传递 `oidStr + replyType + root + parent`（区分顶层评论 vs 楼中楼）、发送失败保留草稿且走 `humanizeAppError`、`@click.stop` 不触发整行跳转。
- [ ] **3 端视觉检查**：`1440×900`、`1138×710`、`390×844`、`320×640` 浅/深双主题下，展开回复框无横向溢出、触控高度 `>= 44px`、键盘操作顺畅。

---

## 三、Pillar 3：B 站官方「新番 / 国创每日放送时间表」（`/pgc/web/timeline`）全端闭环（P0）

### 3.1 四问产品准入论证（Mandatory 4-Question Gate）

1. **真实痛点与复现场景**：
   - **复现路径**：MiaoBili 已经补齐了番剧/影视搜索、PGC 播放、追番清单、「想看/在看/看过」状态与云端 `last_time` 续播，但用户每周打开 MiaoBili 想看看「今天更新了哪几部新番或国创」「明天几点更新」时，全站完全找不到官方新番放送时间表，被迫切回 B 站官方 App 查排期后再回来搜片名。此外，未登录游客点进「收藏 → 追番追剧」目前只能看到一堵空白登录墙。
2. **为什么必须原生内置（而非插件）**：
   - 番剧/国创每周放送时间表是 B 站 PGC 内容发现与追更的一级原生入口，直接对接官方公开排期接口并无缝衔接站内 `/video/ep{epId}` 与 `/video/ss{seasonId}` 播放/追番链路，属于纯 B 站核心能力。
3. **为什么绝非伪需求 / 绝不破坏极简美学**：
   - **100% 真实 B 站官方公开接口**：`GET /pgc/web/timeline?types={1|4}&before=6&after=6`（`types=1` 番剧、`types=4` 国创），真实按星期/日期返回当周每日放送排期，**游客态与登录态 100% 均可正常浏览**；
   - **0 新增顶栏入口、0 首页元素、0 封面贴纸**：收纳在「收藏 → 追番追剧（`PgcFollowView`）」既有顶部分段中（`追番 | 追剧 | 时间表`），并在 `Ctrl+K` 命令面板增加快捷直达「新番放送时间表」；封面保持 100% 纯摄影无角标贴纸。
4. **3 端（Desktop / Pad / `320×640` Mobile）与真机账号安全红线**：
   - 纯只读公开接口，对用户账号数据 0 风险；
   - 顶部 7 天日期选择条单行横向平滑滚动、默认自动高亮选中「今天（`is_today === 1`）」，`320px` 窄屏零挤压断行、触控高度 `>= 44px`；
   - 接口失败走 `humanizeAppError` 展示克制错误态与重试按钮，支持下拉刷新。

### 3.2 功能与接口规格

#### 3.2.1 Rust 后端 + Host RPC
1. **`GET /pgc/web/timeline`（`pgc_timeline` → Host RPC `pgc.timeline`）**：
   - 入参：`{ timelineType: 1 | 4; before?: number; after?: number }`（`1` 番剧、`4` 国创；非法值返回 `InvalidInput`；默认 `before = 6`, `after = 6`，服务端 clamp 在 `0..=6`）。
   - 请求：`GET https://api.bilibili.com/pgc/web/timeline?types={types}&before={before}&after={after}`（`Referer: https://www.bilibili.com/anime/timeline/`，兼容 B 站返回在 `result` 或 `data` 字段的数组结构）。
   - 轻量内存缓存（如 `TTL = 10min`，按 `timelineType` 分键，支持 `forceRefresh` 跳过缓存供下拉刷新获取刚开播状态）。
   - 返回模型 `PgcTimelineResult`：
     - `timelineType: 1 | 4`
     - `days: PgcTimelineDay[]`：每项含 `date: string`（如 `04-14`）、`dateTs: number`、`dayOfWeek: number`（`1..=7`）、`isToday: boolean`、`episodes: PgcTimelineEpisode[]`。
     - `PgcTimelineEpisode`：`seasonId: number`、`epId: number`、`title: string`、`coverUrl: string`（优先竖版/清晰 `cover` 并走 `normalize_image_url`）、`pubTime: string`（如 `20:00`）、`pubTs: number`、`pubIndex: string`（如 `第12话`）、`published: boolean`、`delayed: boolean`、`delayIndex: string`、`delayReason: string`、`follows: string`。

#### 3.2.2 前端排版与交互（`PgcFollowView.vue` / `PgcTimelineView.vue` / `usePgcTimeline.ts` / `commandRegistry.ts`）
1. **零顶栏新增入口整合（`PgcFollowView.vue`）**：
   - 将既有 `追番 | 追剧` 顶部分段自然扩展为 `追番 | 追剧 | 时间表`（同一条极简无边框分段控件，支持路由 query `?tab=pgc-follow&view=timeline` 直达！）。
   - **游客态友好**：未登录时，顶部仍保持 `追番 | 追剧 | 时间表` 分段可见（不再用登录墙把「时间表」也一并挡死！）；切到 `追番` / `追剧` 显示既有登录引导，切到 `时间表` 直接拉取并流畅浏览本周番剧/国创放送排期！
   - `Ctrl+K` 命令面板注册动作「打开新番放送时间表」（跳转 `/favorites?tab=pgc-follow&view=timeline`）。
2. **时间表内容排版（Design System v3.0 极简编辑风）**：
   - **子分类切换**：与列表对齐的克制文字切换 `番剧 | 国创`（懒加载，默认加载 `番剧`，切到 `国创` 时才拉取 `types=4`）。
   - **7 天日期条**：单行横向可滚极简日期选择器（展示周几与月/日，今日标 `今天` 并自动设为默认选中项与滚入可视区），点击切换某一天零网络延迟（一次接口已返回前后排期）。
   - **当日放送条目**：按 `pubTime` 时间顺序呈示极简列表/自适应双列网格（宽屏 2 列、Pad 2 列、手机单列），每张卡片结构克制统一：
     - 左侧等比时间标记（`20:00` 等宽字体 `tabular-nums`）+ 干净竖版海报 `MediaCover`（**0 封面角标/贴纸**）；
     - 右侧标题（最多 2 行省略）+ 次级元信息行：已播显示 `更新至 {pubIndex}`（如 `更新至 第12话`）、未播显示 `{pubIndex} · 待开播`、延期显示 `{delayReason || 本周停更}`；若有 `follows` 轻柔以中点附注（如 `123.4万追番`）。
   - **点击直达播放/追番**：
     - 已开播且 `epId > 0` → `mediaStore.remember(...)` 后直达 `/video/ep${epId}` 直接播放最新一话！
     - 尚未开播或 `epId === 0`（或延期）→ 直达 `/video/ss${seasonId}` 查看往期剧集并可一键追番/标记「想看」！
   - 支持下拉刷新（`usePullToRefresh`，带 `forceRefresh: true`）与空日友好提示（「当天暂无排期更新」）。

### 3.3 验收标准
- [ ] **Rust 单元测试**：覆盖 `/pgc/web/timeline` 解析 `result`/`data` 两种响应包络、`types=1|4` 校验与非法拦截、`published`/`delay`/`episode_id`/`ep_id` 兼容解析与缓存强制刷新。
- [ ] **Web 单元测试**：覆盖未登录游客可正常浏览时间表（不误触发登录墙）、默认选中 `isToday`、切换 `番剧 / 国创` 懒加载、切换日期零冗余请求、点击已播跳转 `/video/ep{epId}` 与未播跳转 `/video/ss{seasonId}`、`Ctrl+K` 命令直达、错误走 `humanizeAppError`。
- [ ] **3 端视觉与真机检查**：`1440×900`、`1138×710`、`390×844`、`320×640` 浅/深双主题下，日期条单行横向滑动零裁切、封面零贴纸、触控目标 `>= 44px`、零横向滚动条。

---

## 四、明确不做的事（Non-Goals / 纪律防线）

1. **不做任何 K 歌 / 练唱 / 音频 DSP 插件或音乐化功能**（严守 Law 6）。
2. **不新增任何主导航栏 Tab、不新增首页常驻按钮、不在任何视频或海报封面叠放状态角标/贴纸**（严守 Law 4 & Design System v3.0）。
3. **不做评论 `@用户名` 的模糊搜索猜测跳转**：无真实 `content.members` MID 映射的 `@文本` 一律保持纯文本，严守数据诚实。
4. **不在消息中心做 B 站私信聊天系统（Whisper/IM）**：私信属于独立长连接通讯协议，体量过大，本 Sprint 聚焦把现有「回复我的 / `@我的`」通知闭环打磨到极致。
5. **不在时间表卡片内塞满「立即追番/三连/分享」多按钮矩阵**：保持编辑风极简纯浏览，点击直达 `/video/ep...` 或 `/video/ss...` 即可完成播放与追番操作。

---

## 五、质量、设计工艺与性能硬门槛（Release Ship Gate）

1. **全量自动化测试绿灯**：
   - `apps/web`: `npm run check:architecture`（含零原始异常泄漏检查）+ `npm run check:ui-rules` + `vue-tsc --noEmit` + 全量 `vitest run` + `vite build` 100% PASS。
   - `native/`: `cargo test` 全量 PASS（含 `RawReplyContent.members`、`RawMsgFeedTarget.like_state`、`/pgc/web/timeline` 解析与缓存）。
   - Desktop Electron / Flutter / 插件测试全绿，构建并校验最新 AppImage 与 ARM64 APK（含 provenance 校验）。
2. **Design System v3.0 视觉终审**：全端（`1440×900` / `1138×710` / `320×640` 浅+深）评分 **`>= 90/100`**，零 P0/P1 视觉与对比度缺陷。
3. **性能与流畅度硬红线 (`tool/perf-audit.mjs`)**：`EXIT_CODE: 0`，三端 12/12 组合稳定 60fps（`rAF p99 <= 20ms`），`0` LongTasks，50 路由导航堆增长 `<= 15%`。
4. **小米平板 5 Pro 真机硬件实测必检矩阵（严守用户账号数据安全红线！）**：
   - **必测 #1（Pillar 1）**：打开真实热门视频，验证点赞按钮短按正常响应、长按期间呈现清晰进度推进并支持中途松手/划开安全取消（不误扣用户硬币）；在真实含 `@用户` 评论的视频评论区验证带 MID 的 `@用户` 点击直达对方空间。
   - **必测 #2（Pillar 2）**：打开真实登录态 `/messages`（「回复我的」与「@我的」），验证真实回显 `like_state`、行内呈现 `赞` / `回复` 且手风琴式展开单行输入框无裁切、后台 `MiniPlayerBar` 播放零中断（收到的赞 / 系统通知确认 `0 DOM`；**严禁向陌生用户发送测试评论！**）。
   - **必测 #3（Pillar 3）**：进入「收藏 → 追番追剧 → 时间表」，验证真实拉取本周 B 站「番剧」与「国创」排期、默认高亮「今天」、切换日期流畅、点击已播新番直达 `/video/ep...` 正常播放！
   - **必测 #4（回归守卫）**：冷启 `<= 1000ms`，`0` 崩溃/ANR，保留真实登录态与本地数据，点播与直播回归全绿。
