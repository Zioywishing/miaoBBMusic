# MiaoBili Sprint 15 PRD — PGC 剧集无缝播放、移动端影院手势与 B 站云端收藏夹完整管理

- **分支**：`sprint/15-pgc-gestures-cloudfav`（基于 `main` `743985f`）
- **日期**：2026-12-13
- **产品合规基线**：
  - 《MiaoBili 产品宪法》Law 1–6（`docs/sprints/product-principles.md` v2.1）
  - 《MiaoBili 产品需求论证铁律（4 问准入门槛）》（`docs/product/feature-rigor-audit.md` 第四章）
  - 《MiaoBili Studio UI/UX Craft Skill》（`docs/design/ui-craft-skill.md` Design System v3.0）
- **范围原则**：宁缺毋滥。本迭代仅包含 **3 项** 经过完整四问论证与底层代码/B 站 API 核验的高频真实 B 站核心缺口，零凑数功能、零假本地筛选、零多余顶栏入口。

---

## 0. 现状代码与 B 站 API 基线核查

在撰写本 PRD 前，已完成对 `kubuntu` 当前 `main`（`743985f`）的只读源码核验：
1. **PGC 现状（`native/core/src/infrastructure/bilibili.rs:643, 6455-6458`、`apps/web/src/utils/bilibiliUrl.ts:82-150`）**：
   - 当 `/x/web-interface/wbi/view` 返回含 `/bangumi/play/` 的 `redirect_url` 时，`bilibili.rs` 直接标记 `PLAYBACK_PGC_UNSUPPORTED`，播放页死路报错「番剧或影视剧集暂不支持站内直接播放。」；
   - `bilibili.rs` 尚无 `/pgc/view/web/season` 与 `/pgc/player/web/playurl` 调用；
   - `bilibiliUrl.ts` 仅解析 `BV` / `av` / `/video/`，无法解析 `ss12345`、`ep123456` 或 `bilibili.com/bangumi/play/...`。
2. **播放器手势现状（`apps/web/src/pages/player/components/PlayerView.vue:896-1030`）**：
   - 仅支持单击显隐控制栏、双击左右 `±10s`、长按 `350ms` 触发 `2.0×` 快进；
   - 缺少平板/手机横滑精准拖进度、右滑调音量、左滑调亮度，全屏看长视频或夜间平板观看体验明显弱于原生客户端。
3. **云端收藏夹现状（`native/core/src/infrastructure/bilibili.rs:2105-2296`、`CloudFavoritesView.vue`）**：
   - 已有 `cloud_favorite_folders`（`/x/v3/fav/folder/created/list` & `list-all`，已解析 `is_private = (attr & 1) == 1` 与 `is_default = ((attr >> 1) & 1) == 0`）、`cloud_favorite_resources`（含真实服务端 `keyword` 搜索）与 `cloud_favorite_deal`（`/x/v3/fav/resource/deal`）；
   - 缺少 `/x/v3/fav/folder/add`、`/x/v3/fav/folder/edit`、`/x/v3/fav/folder/del` 以及 `/x/v3/fav/folder/collected/list`（订阅的他人收藏夹），且 `CloudFavoritesView` 尚不支持移出云端视频或管理自建收藏夹。

---

## 一、Pillar 1：PGC 番剧 / 纪录片 / 电影 / 影视无缝播放支持（P0）

### 1.1 四问产品准入论证（Mandatory 4-Question Gate）

| 闸门问题 | 严格书面论证 |
| :--- | :--- |
| **Q1. 真实用户场景与触发频次** | **高频真实硬伤**：B 站搜索、全站排行榜、个人收藏夹、云端观看历史、关注动态和朋友分享链接中大量存在纪录片（如《人生一串》《守护解放西》）、电影、番剧、晚会与 B 站出品影视（BV 号背后重定向至 `/bangumi/play/ep...` 或直接为 `ss/ep` 链接）。当前打开直接撞死胡同报错，逼迫用户切回官方 App。无任何现有替代方案。 |
| **Q2. 数据完整性 100% 诚实** | **100% 真实官方接口**：`GET /pgc/view/web/season`（一次性返回完整正片 `episodes[]` 与预告/花絮 `section[]`，供 `WatchQueuePanel` 选集与 `>=15` 集全量合法筛选）+ `GET /pgc/player/web/playurl`（真实 DASH/durl 流）。**零隐瞒、零假播放**：付费课程 `/cheese/play/` 仍明确提示「课堂内容暂不支持站内播放」；非大会员遇到大会员专享剧集时，若接口返回官方试看流则播放并轻声提示「大会员专享，当前试看前段」，若版权/地区限制（`-10403`）或无可用流则明确告知真实原因。 |
| **Q3. Core vs. Plugin 与 Law 6 边界** | **100% 纯血 B 站视频核心能力**：覆盖番剧/纪录片/电影/综艺通用影视播放、选集、评论、弹幕、画质切换；零音频 DSP、零音乐/K 歌漂移。 |
| **Q4. 三端像素成本、触屏可达性与默认关闭门槛** | **零新增顶栏入口、零新增设置开关、零默认画面新增像素**：完全复用现有 `/video/:videoId`（`VideoDetailView` + `WatchQueuePanel` + `PlayerView`）承接 `BV` 自动重定向与 `ep<id>`/`ss<id>` 直达；三端（`1440px` / Pad `1138×710` & `710×1138` / Phone `320px–390px`）均通过搜索、排行榜、收藏、历史、链接粘贴、评论/简介富文本自然直达，绝不造孤儿页。 |

### 1.2 功能与交互规格

1. **三类无感入口（复用统一播放路由 `/video/:videoId`）**：
   - **入口 A — BV 自动识别无缝承接（P0）**：用户从首页、搜索、排行榜、历史、收藏、动态点开任意 BV/av 视频时，若 `/x/web-interface/wbi/view` 返回 `redirect_url` 指向 `/bangumi/play/ep<id>` 或 `/bangumi/play/ss<id>`，Rust 核心层自动切换调用 `/pgc/view/web/season` 返回完整剧集详情与当前集，前端无感进入播放，**不再弹出 `PLAYBACK_PGC_UNSUPPORTED`**。
   - **入口 B — `ep<id>` / `ss<id>` 与番剧链接直达（P0）**：扩展 `apps/web/src/utils/bilibiliUrl.ts`，支持在**搜索框**与 **`Ctrl+K` 命令面板**识别：
     - 裸 ID：`ep123456`、`ss12345`（大小写不敏感）
     - 完整/无协议链接：`https://www.bilibili.com/bangumi/play/ep123456`、`m.bilibili.com/bangumi/play/ss12345?t=83`
     - 跳转至 `/video/ep123456` 或 `/video/ss12345`（携带 `?t=` 参数时自动空降）。
   - **入口 C — 富文本链接可点击（P1）**：扩展 `components/comments/richText.ts`，评论、简介、动态中的 `bilibili.com/bangumi/play/ep...|ss...` 链接可直接点击站内打开。
   - **诚实边界**：`/cheese/play/`（B 站付费课堂）不在本次支持范围，保持独立错误码与准确文案「B 站课堂内容暂不支持站内播放」，不与番剧混淆。

2. **真实 PGC 详情与播放链路（Rust `native/core`）**：
   - 新增 `GET /pgc/view/web/season`（接受 `ep_id` 或 `season_id`，注意 B 站 PGC 响应体字段为 `result` 而非 `data`）：
     - 映射为通用 `VideoDetail` + `pgc` 元信息（`seasonId`, `epId`, `seasonType`, `seasonTitle`, `badge`, `following`）：
       - 标题展示：`《剧集名》第 N 话 副标题`（单集电影则仅展示片名，不重复拼接）；
       - 简介区：展示 `evaluate` 剧集简介；
       - 选集列表：复用 `VideoDetail.season`（`VideoSeasonModel`）承载正片分集（`正片`）与花絮/预告分区（`section[]`），每集保留真实 `epId`、`aid`、`bvid`、`cid`、`durationMs`、`badge`（仅在列表行尾部以低饱和 muted 文字标示 `会员`/`预告`，遵循 Design System v3.0 克制原则，禁止花哨彩色角标）；
       - 若入参为 `ss<id>`，优先定位用户上次观看集（`user_status.progress.last_ep_id`）或首集正片。
   - 新增 `GET /pgc/player/web/playurl`（参数 `ep_id`, `cid`, `qn`, `fnval=4048`, `fnver=0`, `fourk=1`）：
     - 复用现有 DASH / progressive 流选择、首选画质/音质偏好、本地 HTTP 代理（含 `Referer: https://www.bilibili.com/bangumi/play/ep<id>`）与 `MediaInfoPanel` 规格展示；
     - 完整复用当前集的 `cid` 拉取**官方弹幕**与 **CC 字幕**、复用当前集的 `aid` 拉取**评论区**与**视频互动（点赞/投币/收藏/分享）**；
     - 分享链接 `buildBilibiliShareUrl` 对 PGC 内容输出 `https://www.bilibili.com/bangumi/play/ep<epId>`（含可选 `?t=`），避免拼出无效 `/video/ep...` URL。

3. **选集切换、自动连播与追番/追剧**：
   - 在 `WatchQueuePanel` 与 `PlayerQueuePanel` 中点击任意 PGC 分集，无缝切换至目标 `ep_id`，同步刷新评论区（`aid`）、弹幕（`cid`）、字幕（`cid`）与路由（`router.replace(/video/ep...)`）。
   - 开启「自动连播」时，正片当前集播完自动连播下一集正片（不误跳入预告片花絮）。
   - **追番 / 追剧（P1，零新增像素）**：对于 PGC 剧集，`VideoInteractBar` 原 UP 主栏位展示剧集出品方/番剧信息，原 `关注` 胶囊位置复用为 `追番 / 已追番`（番剧/国创）或 `追剧 / 已追剧`（纪录片/电影/电视剧/综艺），对接真实 B 站 `POST /pgc/web/follow/add` 与 `/pgc/web/follow/del`（`season_id` + `csrf`）；未登录时点击给出登录提示。

### 1.3 边界场景与验收标准
- [ ] 打开已知 BV 重定向 PGC 视频（如免费纪录片/国创单集），可直接起播并展示完整选集列表、弹幕与评论区，0 报错。
- [ ] 在搜索框和 `Ctrl+K` 粘贴 `ep...`、`ss...` 或 `https://www.bilibili.com/bangumi/play/ep...`，均能识别并直达播放页。
- [ ] 非大会员打开大会员专享集：有试看流时正常播放试看并显示克制顶部/行内提示「大会员专享，当前试看前段」；无流或地区版权受限时显示清晰可读错误态，绝不无限转圈或报晦涩代码。
- [ ] 切换 PGC 分集后，评论区、弹幕、字幕、迷你播放条标题与分享链接均同步更新到新分集。
- [ ] 桌面端 `1440×900`、Pad `1138×710` / `710×1138`、手机 `320×640` / `390×844` 深浅双色下无重复标题、无溢流、无花哨角标。

---

## 二、Pillar 2：移动端 / 平板沉浸式影院手势（横滑进度 / 右滑音量 / 左滑亮度）（P0）

### 2.1 四问产品准入论证（Mandatory 4-Question Gate）

| 闸门问题 | 严格书面论证 |
| :--- | :--- |
| **Q1. 真实用户场景与触发频次** | **每日每次观影必用高频刚需**：在 Xiaomi Pad 5 Pro（11 寸平板）与手机全屏观看视频时，单手瞄准底部细进度条拖动或点开 `[···]` 调音量/在夜间降亮度极其低效。左滑亮度、右滑音量、横滑快进快退带缩略图预览是所有主流原生视频客户端的肌肉记忆级交互。 |
| **Q2. 数据完整性 100% 诚实** | **100% 真实即时数据**：横滑绑定真实播放位置与 `durationMs`，懒加载真实 B 站 `videoshot` 精灵图预览（无 `videoshot` 时优雅仅显示时间与差值，绝不显示空白占位盒）；右滑绑定真实播放器音量（`0%–100%`）；左滑采用 App 内光学亮度遮罩（`15%–100%`，绝不申请侵入式 Android `WRITE_SETTINGS` 系统权限，也不会把屏幕黑到 0% 导致找不到控件）。 |
| **Q3. Core vs. Plugin 与 Law 6 边界** | **100% 播放器核心交互**：纯通用视频播放器观影手势，无任何音频 DSP 或音乐属性。 |
| **Q4. 三端像素成本、触屏可达性与默认关闭门槛** | **静止态 0 新增像素、0 常驻按钮**：手势浮层仅在手指滑动期间短暂浮现并在松手 `400ms` 后自动淡出；**严格隔离桌面鼠标（`pointerType === mouse` 完全不触发）**；**严格隔离非全屏纵向滚动与 28px 屏幕边缘系统返回手势**；设置页「播放体验」提供 1 个清晰开关 `播放器触控手势`（默认开启 `true`，用户可一键关闭，关闭后零事件监听干扰）。 |

### 2.2 严苛防冲突手势状态机（Engineering Contract）

为彻底杜绝“手势打架”，必须在 `PlayerView.vue` 实现单一互斥状态机：
`idle → pending → seek | volume | brightness | boost`

1. **触发设备与生效区域白名单**：
   - 仅响应 `pointerType === touch`（或 `pen`），**彻底忽略 `mouse`**（桌面鼠标点击暂停、双击全屏、长按 `2.0×` 行为 100% 不变）。
   - **安全边缘防误触（28px 护城河）**：触摸起点位于视口左边缘 `<= 28px`、右边缘 `<= 28px`、顶部 `<= 28px`（系统通知栏）或底部 `<= 28px`（Android 底部手势条）时，**直接放行给系统**，严禁拦截系统返回手势！
   - 触摸起点位于 `.overlay-controls`、`.overlay-top`、`button`、`input`、`a`、`[role="dialog"]` 或当前 `sidebar !== null` / `audioFocusMode === true` / `desktopMini === true` / `covered === true` 时不启动手势。
   - 任意时刻检测到多指触摸（`activePointers.size > 1`）或 `pointercancel` / 窗口失焦：立即安全中止手势并丢弃未提交的 seek，不触发任何误操作。

2. **全屏 vs 停靠态（非全屏）的防滚动冲突策略**：
   - **全屏模式（`fullscreen === true`）**：视频画布启用 `touch-action: none`，**全部 3 种手势生效**：
     - 水平滑动 → **进度快进/快退（`seek`）**
     - 右半屏（起点 `relX >= 0.5`）垂直滑动 → **音量调节（`volume`）**
     - 左半屏（起点 `relX < 0.5`）垂直滑动 → **画面亮度调节（`brightness`）**
   - **非全屏停靠态（`fullscreen === false`）**：视频画布保持 `touch-action: pan-y`，**仅水平滑动（`seek`）生效**；垂直滑动完全交给浏览器原生页面滚动，确保手机/平板竖屏浏览详情页与评论时**零误触亮度/音量、零卡顿抢滚**！

3. **轴向锁定与长按 `2.0×` / 单双击解耦规则**：
   - `pointerdown` 进入 `pending`，同时启动现有 `350ms` 长按计时器。
   - 若在 `350ms` 内手指移动 `hypot(dx, dy) > 12px`：
     - **立即取消 `longPressTimer`、`tapTimer` 与 `lastTouchTapTime`**（杜绝滑动误触 2× 或双击）；
     - 若 `|dx| >= |dy| * 1.25` → 锁定 `seek`；
     - 否则若 `fullscreen && |dy| >= |dx| * 1.25` → 锁定 `brightness`（左半屏）或 `volume`（右半屏）；
     - 若非全屏且为垂直移动 → 立刻退回 `idle`，放行原生页面滚动。
   - 若 `350ms` 先到达并进入 `boost`（长按 `2.0×`），此后移动手指不再进入 `seek / volume / brightness`。

4. **手感曲线与视觉浮层（Design System v3.0 工艺标准）**：
   - **水平快进/快退（`seek`）**：
     - 自适应灵敏度：划过整个画布宽度对应 `clamp(durationMs * 0.25, 45_000, 180_000)` ms（3 分钟短视频与 2 小时电影均细腻可控），实时钳位到 `[0, durationMs]`；
     - 拖动手势启动时懒触发 `ensureVideoshotRequested()`；
     - 画面中上方浮现柔和暗色胶囊（`rgba(22, 23, 28, 0.88)`、`12px` 圆角、`1px solid rgba(255,255,255,0.12)`，无滚动模糊）：有 `videoshot` 时上方展示 `160×90` 裁剪预览帧（`8px` 圆角），下方展示 `tabular-nums` 目标时间 `03:42 / 12:15` 与有符号增量 `+00:18` / `-00:12`；
     - **仅在 `pointerup` 时真正提交 `emit(seek, targetMs)`**（拖动期间不频繁 seek 解码器，60fps 零卡顿）。
   - **右侧音量（`volume`）**：
     - 垂直划过画布 `60%` 高度对应完整 `0% → 100%` 行程（上滑增、下滑减），实时驱动 `emit(volume, next)`；
     - 画面中上方显示紧凑暗色胶囊：`Volume2`/`VolumeX` 图标 + `4px` 圆角进度条（`--ink` 柔和亮灰填充）+ `tabular-nums` 百分比。
   - **左侧亮度（`brightness`）**：
     - 垂直划过画布 `60%` 高度对应 `15% → 100%` 亮度范围（默认 `100%`，下限锁定 `15%` 严防全黑失控）；
     - 通过视频画布上方、`overlay-controls` 下方的纯静态遮罩层 `.stage-brightness-dimmer` 实现（`background: #000; opacity: (1 - brightness) * 0.78; pointer-events: none`），零系统权限申请、零崩溃、零性能损耗，且控制栏与胶囊浮层始终清晰可读；
     - 画面中上方显示紧凑暗色胶囊：`Sun` 图标 + `4px` 圆角进度条 + `tabular-nums` 百分比；
     - 应用重启后自然复位至 `100%`（单次会话内切分集/进出全屏保持当前亮度）。

5. **用户可控开关（Law 5）**：
   - 在 `SettingsPageView.vue`「播放体验」新增 1 项开关：`播放器触控手势`（`enablePlayerGestures`，默认 `true`，副标题：`触屏观影时支持横滑调进度，全屏支持左滑亮度与右滑音量，不影响桌面鼠标与边缘返回`），持久化至 SQLite `AppSettings.extra`。

### 2.3 边界场景与验收标准
- [ ] Xiaomi Pad 5 Pro 全屏下：左半屏上下滑平滑调节亮度（最低 `15%` 控件依然清晰）、右半屏上下滑平滑调节音量、水平滑动流畅显示 `videoshot` 预览与目标时间并在松手后精准跳转。
- [ ] 手机/平板从屏幕最左边缘 `<= 28px` 向右滑触发 Android 系统返回，不被播放器横滑手势劫持。
- [ ] 非全屏竖屏观看时，在视频区域上下滑流畅滚动页面，不误触亮度或音量；水平滑仍可快进/快退。
- [ ] 长按 `350ms` 触发 `2.0×` 快进、双击左右 `±10s`、单击显隐控制栏、双指取消均互不冲突；桌面鼠标拖拽零误触。
- [ ] 在设置中关闭「播放器触控手势」后，滑动手势彻底禁用，点击/双击/长按 2× 保持正常。

---

## 三、Pillar 3：B 站云端收藏夹完整 CRUD 管理（100% 真实服务端 API）（P0）

### 3.1 四问产品准入论证（Mandatory 4-Question Gate）

| 闸门问题 | 严格书面论证 |
| :--- | :--- |
| **Q1. 真实用户场景与触发频次** | **高频刚需闭环**：已登录用户每周都会整理自己的 B 站云端收藏夹——按主题新建收藏夹、修改名称/简介或设为私密、删除废弃收藏夹、将看完或已失效的视频从收藏夹移除。目前 `B 站收藏夹` 只能只读浏览与导入本地，用户整理收藏夹不得不切回官方客户端。 |
| **Q2. 数据完整性 100% 诚实** | **100% 真实服务端写操作，严禁假本地修改**：新建/编辑/删除全部调用 B 站官方 CSRF 签名写接口（`/x/v3/fav/folder/add`、`/x/v3/fav/folder/edit`、`/x/v3/fav/folder/del`），视频移出调用真实 `/x/v3/fav/resource/deal`；**严格区分自建收藏夹（`ownership: created`）、默认收藏夹（`isDefault: true`，服务端禁止删除）与订阅他人的收藏夹（`ownership: collected`，只读浏览，绝不显示编辑/删除/移出按钮）**。任何接口失败均诚实回滚并报错。 |
| **Q3. Core vs. Plugin 与 Law 6 边界** | **100% 纯血 B 站账号与内容库核心能力**：无任何插件耦合、无“歌单”等音乐残留文案。 |
| **Q4. 三端像素成本、触屏可达性与默认关闭门槛** | **净减少工具栏拥挤度**：将 `CloudFavoritesView` 详情头部的 `导入到本地` / `刷新` 以及新增的 `编辑收藏夹` / `删除收藏夹` 统一收纳进 1 个 `···` `UiPopover`（与 `FavoritesPageView` 视觉完全一致），在 `320px` 手机上反而更宽松；左栏顶部的 `+` 新建按钮复用既有结构；单视频移出复用 `VideoTile` 既有单例 `···` 菜单（卡片零新增像素，保持 100% 纯摄影封面）。直达路径：`收藏 → B 站收藏夹`（三端全覆盖）。 |

### 3.2 Rust 后端接口规格（`native/core/src/infrastructure/bilibili.rs`）

1. **文件夹列表所有权区分（P0）**：
   - `CloudFavoriteFolder` 扩展字段：`ownership: "created" | "collected"`（兼容默认 `"created"`）与已有 `is_default: bool`、`is_private: bool`、`intro: Option<String>`。
   - **P0 自建列表**：保留现有 `/x/v3/fav/folder/created/list`（`ownership = "created"`）。
   - **P1 订阅他人列表**：在 `cloud_favorite_folders`（当 `rid == None`，即浏览收藏夹页时）并行拉取 `GET /x/v3/fav/folder/collected/list?pn=1&ps=50&up_mid=<mid>`（过滤 `attr` 有效且非已删除项，标记 `ownership = "collected"`）；若该次要接口失败或为空，**静默降级不阻塞自建收藏夹加载**。
   - **重要校验**：在 `FavoritePickerDialog`（传入 `rid = Some(aid)` 时）**仅返回 `ownership == "created"` 的自建收藏夹**，禁止向他人订阅收藏夹投递视频。

2. **三大真实写接口（P0，均需登录 `csrf` + 严格错误映射）**：
   - **新建云端收藏夹**：`POST /x/v3/fav/folder/add`
     - Form 参数：`title`（trim 后 `1–20` 字符，超限前端+Rust 双重校验）、`intro`（`0–200` 字符）、`privacy`（`0` 公开 / `1` 私密）、`csrf`。
     - 返回新创建的 `CloudFavoriteFolder`（`ownership: "created"`, `is_default: false`）。
   - **编辑云端收藏夹**：`POST /x/v3/fav/folder/edit`
     - Form 参数：`media_id`（即 `folder.id`）、`title`、`intro`、`privacy`（`0 | 1`）、`csrf`。
     - 权限拦截：Rust 与前端双端拒绝 `ownership != "created"` 的编辑请求；对 `is_default == true` 仅开放简介与公开/私密修改（保留默认名称不可随意改乱，或依 B 站实际返回同步最新 title）。
   - **删除自建云端收藏夹**：`POST /x/v3/fav/folder/del`
     - Form 参数：`media_ids`（`folder.id.to_string()`）、`csrf`。
     - 权限拦截：Rust 与前端双端拒绝 `is_default == true` 或 `ownership != "created"` 的删除请求。
   - **从云端收藏夹移出单个视频**：直接复用现有 `cloud_favorite_deal(aid, &[], &[folder_id])`（`POST /x/v3/fav/resource/deal`，`del_media_ids = folder_id`）！无需重复造接口。

### 3.3 前端交互与 Design System v3.0 视觉规格

1. **左栏（文件夹列表）**：
   - 顶部栏：`我的收藏夹 (N)` + `+` 图标按钮（`aria-label="新建 B 站收藏夹"`，仅登录后可见）+ 刷新图标按钮。
   - 若存在订阅的他人收藏夹，左栏列表下方以极简分组小标题 `订阅的收藏夹 (M)` 分隔展示（零订阅时 0 DOM）。
   - 每个收藏夹条目清晰展示封面、名称、视频数（`tabular-nums`）与私密锁图标（仅 `isPrivate` 时）。

2. **右栏（收藏夹详情与 CRUD 入口）**：
   - 标题区：收藏夹名 + 私密锁图标（可选）+ 副信息行（`共 N 个视频`；若有 `intro` 展示单行/两行 muted 简介；若为订阅收藏夹附克制文字 `· 订阅`）。
   - 操作区（Design System v3.0 精简对齐 `FavoritesPageView`）：
     - 保留高频操作：柔和胶囊 `播放全部` + 轻质 `加入队列`；
     - 折叠次级操作进单个 `···` `UiPopover`（`Surface-3`，`12px` 圆角）：
       - `导入到本地`（自建/订阅均可用）
       - `刷新收藏夹`（自建/订阅均可用）
       - `编辑收藏夹`（**仅 `ownership === created` 可见**）
       - `删除收藏夹`（**仅 `ownership === created && !isDefault` 可见**，危险色语义文案）
   - **单视频移出（0 新增卡片像素）**：
     - 仅当 `selectedFolder.ownership === created` 时，给正常 `VideoTile` 传入 `menu-remove-label="移出此收藏夹"`，并给已失效视频行 `.invalid-tile` 的标题右侧提供移出按钮（与 `WatchLaterView` 对齐）；
     - 点击后乐观从当前列表移除并递减计数，调用真实 `services.cloudFavorites.deal({ aid, addFolderIds: [], delFolderIds: [folder.id] })`；若服务端失败则完整回滚列表与计数并提示原因；
     - 当 `selectedFolder.ownership === collected` 时，**绝不传入 `menu-remove-label`**，已失效项亦不显示移出按钮。

3. **新建 / 编辑 / 删除弹窗（`UiDialog` `Surface-3`）**：
   - **新建 / 编辑弹窗**：
     - 名称输入框（`Surface-2` 圆角 `10px`，`maxlength="20"`，实时字数 `tabular-nums`，`isDefault` 编辑时名称只读并轻提示「默认收藏夹名称不可修改」）；
     - 简介多行框（`Surface-2` 圆角 `10px`，`maxlength="200"`，选填）；
     - 隐私切换行：`私密收藏夹` `UiSwitch`（副文案：`仅自己可见，他人无法访问`）；
     - 提交期间按钮 `loading` 防重放，失败在弹窗内显示 `UiInlineMessage error`（不关闭弹窗丢失输入）；成功刷新列表并选中新建/更新的收藏夹，轻提示反馈。
   - **删除确认弹窗**：
     - 明确提示：「确定删除 B 站云端收藏夹「{title}」吗？该操作会同步从你的 B 站账号中永久删除此收藏夹，不可恢复。」
     - 确认后调用真实 `/x/v3/fav/folder/del`，成功后从列表移除并自动选中默认/首个收藏夹。

### 3.4 边界场景与验收标准
- [ ] 已登录状态下，可在 `B 站收藏夹` 新建公开/私密收藏夹，刷新页面或切到官方 B 站网页端可立即看到同步结果。
- [ ] 可编辑自建收藏夹的名称、简介与公开/私密状态，重启后保持一致；默认收藏夹不可删除（不显示删除入口，后端亦拒绝）。
- [ ] 可删除自建收藏夹（二次确认后同步从 B 站删除，自动切换焦点到剩余收藏夹，无白屏或报错）。
- [ ] 在自建收藏夹中通过视频卡片 `···` 菜单点击「移出此收藏夹」（以及移出「已失效视频」），真实同步 B 站服务端；断网/报错时完整回滚并显示可读错误提示。
- [ ] 订阅的他人收藏夹严格只读：无编辑、无删除、无移出视频菜单项，且不会出现在视频详情页的「收藏到」弹窗勾选列表中。
- [ ] 未登录或 Cookie 过期（`-101`）时给出友好去登录引导，零未捕获异常；`320px` 手机、Pad、Desktop 深浅双色零溢流、零复古 `加载更多` 按钮。

---

## 四、明确不做的事（Non-Goals / 纪律防线）

以下事项**明确排除在 Sprint 15 之外**，严禁范围蔓延：
1. ❌ 不做 B 站付费课堂（`/cheese/play/`）或需要付费解锁/DRM 绕过的机制（严守平台边界与真实状态提示）。
2. ❌ 不新增任何顶栏导航项（不新造“番剧”独立频道页；PGC 复用搜索/排行/链接/播放页自然承接）。
3. ❌ 不申请 Android `WRITE_SETTINGS` 系统亮度权限（避免侵入式系统设置授权弹窗与 OEM 兼容性坑）。
4. ❌ 不做跨收藏夹批量多选勾选模式（等待真实需求论证后再议，避免引入复杂多选态条）。
5. ❌ 不新增任何音频 DSP 插件或音乐/K 歌功能（严守 Law 1 & Law 6）。

---

## 五、质量、设计工艺与性能硬门槛（Release Ship Gate）

Sprint 15 合入 `main` 前必须全部满足：
1. **Design System v3.0 视觉工艺验收（`docs/design/ui-craft-skill.md`）**：
   - `npm --prefix apps/web run check:ui-rules` **100% PASS**；
   - 三端（Desktop `1440×900`、Pad `1138×710` & `710×1138`、Phone `320×640` & `390×844`）深浅双色视觉评分 **`>= 90 / 100`**，0 项 Part A 一票否决违例（无重复标题、无裸下划线输入框、无刺眼 `#FFFFFF` 4px 砖块、无滚动 `backdrop-filter`、0px 横向溢流）。
2. **性能零卡顿硬门禁**：
   - `tool/perf-audit.mjs` **`EXIT_CODE: 0`**（12/12 组合锁定 `60fps / rAF p99 <= 20ms`、`0` LongTasks `> 50ms`、50 次路由切换堆增长 `<= 15%`）。
   - 手势拖动期间使用 `transform` / `opacity` 合成层更新，零布局抖动，零泄漏全局 `window` 监听器。
3. **真机与全链路实测（Xiaomi Pad 5 Pro + Desktop）**：
   - 实测真实 B 站免费 PGC 剧集（BV 重定向 + `ep`/`ss` 直达 + 选集切换 + 弹幕/评论/字幕）；
   - 实测真机 Pad 全屏亮度/音量/横滑进度（含 `videoshot`）与边缘返回防冲突；
   - 实测真实 B 站账号新建 → 编辑（含私密切换）→ 移出视频 → 删除云端收藏夹完整闭环（测试完成后清理测试收藏夹，保持用户账号整洁）。
