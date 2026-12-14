# MiaoBili Sprint 23 产品需求文档（PRD）

- **分支**：`sprint/23-bili-power`（基于 `main` `f75dff7`）
- **版本定位**：全站暗色主题 CSS 编译污染根治与静态防复发护栏 · B 站官方「AI 视频总结（课代表提纲与时间点直跳）」· 评论区 B 站官方图形表情包面板升级
- **遵循宪章**：《MiaoBili 产品宪法 v2.1（Law 1–6）》《四问产品准入铁律》（`docs/product/feature-rigor-audit.md` 第 4 章）《Design System v3.0 视觉工艺规范》（`docs/design/ui-craft-skill.md`）
- **覆盖平台**：Desktop（`1440×900` AppImage / Electron）· Tablet（小米平板 5 Pro `1138×710` / `710×1138` ARM64 APK）· Phone（`390×844` / `360×800` / `320×640`）× 浅色 / 深色双主题

---

## 0. 最新 `main`（`f75dff7`）实地源码 & 编译产物盘点与候选淘汰记录

立项前已对 `kubuntu` 最新 `main`（`f75dff7`）全仓源码与生产构建产物 `apps/web/dist/assets/*.css` 完成实地核验：

| 候选方向 | 实地核验事实（`f75dff7` 精确源码与 dist 证据） | 结论 |
| :--- | :--- | :--- |
| **首页分区流 / 热门 / 每周必看 / 入站必刷** | `bilibili.rs:2821` 已实现 `/x/web-interface/dynamic/region`；`HomePage` 分类条与 `RankingPage` 14 榜（含全站热门/每周必看/入站必刷）均已上线 | **淘汰（已建成）** |
| **搜索排序与时长/分区筛选 / 评论按热度与按时间排序** | `useSearchPage.ts`（`order`/`duration`/`tid`）与 `CommentSection.vue:57-58`（`hot`/`time`）均已上线 | **淘汰（已建成）** |
| **B 站黑名单拉黑与解拉黑（`/x/relation/blacks`）** | 属低频管理且真机验证存在篡改用户真实社交黑名单风险，优先级次于全站暗色根治、AI 课代表与官方表情包 | **延后（不占 Sprint 23 席位）** |
| **全站 `:global(:root[data-appearance=...])` 暗色主题编译污染** | **生产 CSS 铁证证实！** `apps/web/src/` 共有 **8 个核心组件、28 条规则**使用了 Vue `<style scoped>` 内的 `:global(:root[data-appearance="dark"\|"system"]) .descendant`，经 Vite / LightningCSS 压缩后，**全部后代选择器被直接丢弃**，在 `apps/web/dist/assets/{index,messages,ranking,search,space,ui}-*.css` 中编译成了裸 `:root[data-appearance=dark]{background:var(--surface-3,#272932);box-shadow:0 0 0 3px #ffffff0f}`，同时污染根画布并使 8 个核心组件暗色选中/聚焦态失效！ | **✅ 立项 Pillar 1（P0）** |
| **B 站官方「AI 视频总结（课代表提纲 + 时间点直跳）」** | 实地核验 `bilibili.rs` 0 个 `/x/web-interface/view/conclusion/get` 接口；长教程/播客/评测观看页缺乏官方摘要与分段空降能力 | **✅ 立项 Pillar 2（P0）** |
| **评论区 B 站官方图形表情包面板（`/x/emote/user/panel/web`）** | 实地核验 `bilibili.rs` 0 个 `/x/emote/` 接口；`CommentSection.vue:41-54` 表情浮层目前仅硬编码了 **12 个纯文本字符串**（`[doge]`、`[妙啊]` 等），无一张官方小黄脸或用户已购 B 站表情图片 | **✅ 立项 Pillar 3（P0）** |

---

## 一、Pillar 1：全站 `:global(:root[data-appearance=...])` 暗色编译污染根治 + `check:ui-rules` 静态防复发护栏（P0）

### 1.1 四问产品准入论证（Mandatory 4-Question Gate）

1. **真实痛点与复现路径（含生产产物铁证）**：
   - 切换至深色主题（或跟随系统深色）并加载任意命中 `AppShell`、`Search`、`Ranking`、`Messages`、`Space`、`EditorialTabs`、`PlayerQueuePanel`、`ShortcutHelpDialog` 的页面时：
   - 实查 `apps/web/dist/assets/*.css`（`f75dff7`）证实：
     - `index-DrTP29mr.css` 编译出 `:root[data-appearance=dark]{background:var(--surface-1,#16171c);background:var(--surface-2,#1f2128);box-shadow:inset 0 0 0 1px var(--border-subtle)}` 与 `:root[data-appearance=dark]{background:var(--surface-3)}`；
     - `search-ojGwXsTf.css` 编译出 `:root[data-appearance=dark]{background:var(--surface-3,#272932);box-shadow:0 0 0 3px #ffffff0f}`；
     - `messages-Ca4ss_pi.css`、`ranking-iP-El2i1.css`、`space-Bgq8LU3R.css`、`ui-dQX5_fBz.css` 均生成了同样的裸 `:root[data-appearance=dark]` 污染规则！
   - 后果：① 整个暗色页面根元素背景色随异步 CSS chunk 加载顺序被意外改写；② 全部 8 个核心组件内原本为 `.top-nav`、`.editorial-tab.is-active`、`.search-field`、`.submit-btn`、`.filter-pill.active`、`.board-tab.is-active`、`.messages-tab.is-active`、`.space-search:focus-within`、`.sub-tab.active`、`.keycap` 设计的暗色精细层次全部丢失！
2. **为什么必须原生内置（而非插件）**：
   - 暗色主题样式管线与构建期 `check:ui-rules` 质量门禁属于全站最底层的 Design System v3.0 视觉基础设施，必须由 Core 彻底根治并固化防线。
3. **为什么绝非伪需求 / 绝不破坏极简美学**：
   - 对照已验证编译正常的 `DownloadsPageView.vue:529`（`:root[data-appearance="dark"] .downloads-tab.is-active` → 产物保留 `:root[data-appearance=dark] .downloads-tab.is-active[data-v-...]`）与 `SettingsPageView.vue:903`，精准修复语法即可恢复 8 个核心组件原本的暗色微浮雕与焦平面层次，**0 冗余像素、0 功能噪音**，反而是消除隐藏全局样式污染的高 ROI 根治。
4. **3 端（Desktop / Pad / `320×640` Mobile）与真机验收边界**：
   - 浅色模式视觉 0 变更；深色与系统深色模式在 3 端全页面恢复清晰且稳定的 `#141414` 根画布与各组件暗色激活态对比度；构建产物检查确保 `dist/assets/*.css` 零裸 `:root[data-appearance=dark]` 局部组件污染。

### 1.2 根治清单与防复发护栏规格

1. **全量排查并修复全部 8 个核心组件（共 28 条规则）**：
   - `apps/web/src/components/app-shell/AppShell.vue`（`L721, 724, 729, 732`）
   - `apps/web/src/components/ui/EditorialTabs.vue`（`L197, 203, 209, 215`）
   - `apps/web/src/pages/search/components/SearchPageView.vue`（`L583, 586, 591, 594, 655, 659, 936, 941`）
   - `apps/web/src/pages/ranking/components/RankingPageView.vue`（`L338, 343`）
   - `apps/web/src/pages/messages/components/MessagesPageView.vue`（`L587, 590, 595, 598`）
   - `apps/web/src/pages/space/components/SpacePageView.vue`（`L1028, 1032`）
   - `apps/web/src/components/player/PlayerQueuePanel.vue`（`L972, 980`）
   - `apps/web/src/components/player/ShortcutHelpDialog.vue`（`L158, 163`）
   - 将所有 `:global(:root[data-appearance="dark"|"system"]) <descendant>` 重构为经 Vite / LightningCSS 验证输出完整后代选择器的写法（如 `:root[data-appearance="dark"] <descendant>` 或组件语义 CSS custom properties），并全仓复检确认 `grep -rnE ":global\((:root|html)" apps/web/src/` 结果归零！
2. **`apps/web/scripts/check-ui-rules.mjs` 永久静态护栏**：
   - 新增规则：扫描所有 `.vue` 文件的 `<style scoped>` 块，若出现 `:global(:root` 或 `:global(html` 搭配后代选择器，立即报错阻断 `npm run check:ui-rules` 与 `npm run build`，并在报错文案中给出正确写法指引；
   - 新增对应的自动化单测（`apps/web/scripts/__tests__/`），验证正反例均能精确拦截与放行；
   - 在构建验证阶段增加对 `apps/web/dist/assets/*.css` 的断言校验：除全局主题 token 定义文件外，不允许任何页面/组件 CSS chunk 产出裸 `:root[data-appearance=dark]{background:...}`（无后代选择器）！

### 1.3 验收标准
- [ ] 全仓源码 `grep -rnE ":global\((:root|html)" apps/web/src/` 为 **0 命中**。
- [ ] `npm run build` 产出的 `apps/web/dist/assets/*.css` 中，8 个组件全部准确输出 `:root[data-appearance=dark] .xxx[data-v-...]`，且零组件样式泄漏至裸 `:root[data-appearance=dark]`。
- [ ] `npm run check:ui-rules` 永久纳入 `:global(:root` / `:global(html` 拦截规则且对应脚本测试全绿。
- [ ] 深色模式实测截图验证 `AppShell` 顶栏激活态、`Search` 搜索框/筛选芯片、`Ranking` 榜单激活态、`Messages` 标签页、`Space` 搜索聚焦态、`EditorialTabs` 胶囊激活态均 100% 生效且全局底色纯正统一。

---

## 二、Pillar 2：B 站官方「AI 视频总结（课代表提纲 + 时间点直跳）」按需懒加载闭环（P0）

### 2.1 四问产品准入论证（Mandatory 4-Question Gate）

1. **真实痛点与复现路径**：
   - B 站大量 15 分钟–2 小时的科技评测、深度播客、公开课教程与纪录片均已由 B 站官方生成「AI 视频总结（课代表）」。用户在 B 站日常高频先扫一眼「核心摘要 + 分段要点」，再直接点击感兴趣小节的时间戳空降观看。当前在 MiaoBili 观看此类长视频时，页面无官方 AI 摘要入口，用户只能盲目拖动进度条试探内容结构。
2. **为什么必须原生内置（而非插件）**：
   - 接口为 B 站官方 WBI 签名核心内容接口（`GET /x/web-interface/view/conclusion/get`），与观看页详情（`bvid`、`cid`、`up_mid`）、多 P 切换重置及播放器精准 `seekTo(timestampMs)` 深度耦合，属于纯 B 站核心观影能力（严守 Law 6，零 K 歌/音频插件漂移）。
3. **为什么绝非伪需求 / 绝不破坏极简美学**：
   - **0 画布悬浮按钮、0 新增顶栏入口、0 默认额外请求**：绝不在视频画面上悬浮“AI 课代表”图标！完全沿用 `VideoDetailView.vue:757` 已验证优雅的 `<UiAccordion>` 编辑风手风琴，紧接「简介」折叠栏下方提供一行克制的 `AI 视频总结` 折叠项——**未点击展开前 0 网络请求、0 高度膨胀**；
   - **100% 诚实数据呈现**：真实区分「有摘要+大纲 (`result_type=2`)」「仅有摘要 (`result_type=1`)」「暂无官方总结 (`data.code=1` / `result_type=0`)」「暂不支持 (`data.code=-1`)」，绝不捏造或以报错红框吓唬用户。
4. **3 端（Desktop / Pad / `320×640` Mobile）与真机账号安全红线**：
   - 仅在 **登录态且为有效 UGC 视频**（含有效 `bvid` & `cid`，非 PGC 剧集）时渲染该折叠入口；**未登录游客或 PGC 剧集严格 `0 DOM` & `0` 请求**；
   - 纯只读 GET 接口，对用户账号数据 0 风险；
   - 桌面/平板端置于简介折叠栏下方，手机端置于「简介」Tab 同区域（保持既有 Tab 结构 0 新增 Tab）；点击任意要点时间戳平滑 `seekTo(timestamp * 1000)`，320px 窄屏单列清晰换行、时间戳触控区 `>= 44px`。

### 2.2 功能与接口规格

#### 2.2.1 Rust 后端 + Host RPC
1. **`GET /x/web-interface/view/conclusion/get`（`video_ai_summary` → Host RPC `video.aiSummary`）**：
   - 鉴权：需登录态（未登录返回 `NotAuthenticated`），强制走 `self.get_wbi_signer().await?` 计算 WBI 签名（`w_rid` & `wts`）。
   - 查询参数：`bvid`（非空校验）、`cid`（`> 0`）、可选 `up_mid`（`> 0` 时透传）。
   - 请求头：`Referer: https://www.bilibili.com/video/{bvid}`、`Origin: https://www.bilibili.com`。
   - 轻量内存 LRU 缓存（按 `(bvid, cid)`，上限 32 条，`TTL = 15min`，仅缓存成功/无摘要态，不缓存网络异常）。
   - 返回模型 `VideoAiSummary`：
     - `status: available | empty | unsupported`
       - `data.code == 0 && (result_type == 1 || result_type == 2)` 且摘要或提纲非空 → `available`；
       - `data.code == 1 || result_type == 0` → `empty`；
       - `data.code == -1` 或其他不支持码 → `unsupported`；
     - `summary: string`（整体核心摘要文本）
     - `outline: VideoAiSummarySection[]`：每节含 `title: string`、`timestampSec: number`、`points: Array<{ timestampSec: number; content: string }>`。

#### 2.2.2 前端按需折叠面板与时间戳直跳（`VideoDetailView.vue` / `useVideoDetailPage.ts`）
1. **严格懒加载与 `0 DOM` 门控**：
   - 展示条件：`authStore.status === authenticated && !detail?.pgc && Boolean(detail?.bvid) && activePartCid > 0`；不满足条件时严格 **`0 DOM` & `0` 请求**。
   - 用户首次点击展开 `AI 视频总结` 手风琴时，才触发 `services.catalog.aiSummary({ bvid, cid, upMid })`（支持取消旧请求防切 P / 切视频竞态）；切视频或切换多 P 分 P 时自动折叠并重置当前状态，避免用 P1 摘要错配 P2！
2. **极简编辑风内容排版**：
   - 加载中：复用轻量 `<UiSkeleton :lines="3" />`；
   - 可用态（`status === available`）：
     - 顶部克制段落展示 `summary`（正文 14px，行高 1.65，`var(--ink-secondary)`）；
     - 若 `outline.length > 0`：下方以 `1px` 极细分隔线呈示小节列表：小节标题 + 右侧/前缀等宽可点时间戳按钮（如 `01:24`，`tabular-nums`，触控高度 `>= 44px` on coarse pointer），其下缩进展示 `part_outline` 要点文本及对应可点时间戳；点击任意时间戳立即调用既有 `seekTo(timestampSec * 1000)`！
   - 无摘要 / 不支持态：克制静默单行灰字提示「该视频暂无官方 AI 总结」/「该视频暂不支持 AI 总结」；
   - 网络/风控异常：经 `humanizeAppError` 提示 + 轻量「重试」文字按钮。

### 2.3 验收标准
- [ ] **Rust 单元测试**：覆盖 WBI 签名参数组装（`bvid`、`cid`、`up_mid`）、`data.code` 全部三态映射（`available` / `empty` / `unsupported`）、`outline` + `part_outline` 解析、未登录拦阻与 LRU 缓存命中。
- [ ] **Web 单元测试**：覆盖未登录 & PGC 严格 `0 DOM` & `0` 请求、未展开前 `0` 请求、展开后懒加载并点击时间戳触发 `seekTo(ts * 1000)`、切换视频/切换分 P 自动收起重置防串台、无摘要诚实提示与异常重试走 `humanizeAppError`。
- [ ] **3 端视觉检查**：Desktop / Pad / `320px` Mobile 浅+深双主题下，手风琴与简介栏浑然一体，展开后摘要与时间戳列表零横向溢出。

---

## 三、Pillar 3：评论区 B 站官方图形表情包面板升级（`/x/emote/user/panel/web?business=reply`）（P0）

### 3.1 四问产品准入论证（Mandatory 4-Question Gate）

1. **真实痛点与复现路径**：
   - 实查 `apps/web/src/components/comments/CommentSection.vue:41-54`：当前评论输入框点开笑脸图标，弹出的浮层仅仅硬编码了 **12 个纯文本字符串**（`[doge]`、`[妙啊]`、`[支持]`、`♪` 等），连一张官方小黄脸图片都没有，用户已拥有/购买的 B 站装扮表情包与热词系列完全无法使用；同时楼中楼回复输入框甚至没有任何表情入口。
2. **为什么必须原生内置（而非插件）**：
   - B 站官方表情包体系（小黄脸、热词系列、装扮/UP 专属表情）是评论区互动的核心基础设施，直接对接官方 `/x/emote/user/panel/web?business=reply` 并复用既有 `CommentSection` 评论提交与富文本渲染体系。
3. **为什么绝非伪需求 / 绝不破坏极简美学**：
   - **0 新增页面入口、0 新增主栏按钮**：完全原位升级 `CommentSection.vue:1261` 既有的笑脸按钮 `UiPopover`（外加楼中楼回复框同款轻量笑脸图标），**未点击前 `0` 网络请求、`0` 表情 DOM**；
   - **游客与登录态全兼容**：未登录游客同样可拉取官方免费「小黄脸」等默认图文表情包，登录态自动呈现用户 B 站账号已拥有的全部可用表情包；离线/异常无缝回退至既有 12 个快捷文本，永不白屏失效！
4. **3 端（Desktop / Pad / `320×640` Mobile）与真机账号安全红线**：
   - 纯只读 GET 接口，对用户账号数据 0 风险；
   - 浮层尺寸严格适配 `320px` 窄屏（`max-width: min(21rem, calc(100vw - 1.5rem))`），内含单行横向可滚表情包标签条（图标 + 名称 tooltip）+ 响应网格（小图表情 6–7 列、大图表情 4 列，全部 `loading="lazy"` + `decoding="async"`，零滚动卡顿），每格触控区 `>= 40px–44px`；图片破损自动降级显示 `emote.text`（如 `[doge]`）。

### 3.2 功能与接口规格

#### 3.2.1 Rust 后端 + Host RPC
1. **`GET /x/emote/user/panel/web`（`comments_emote_panel` → Host RPC `comments.emotePanel`）**：
   - 入参：`{ business?: reply | dynamic }`（默认 `reply`，严格白名单校验仅允许 `reply | dynamic`）。
   - 请求：`GET https://api.bilibili.com/x/emote/user/panel/web?business={business}`（携带当前登录 Cookie（若有），`Referer: https://www.bilibili.com/`）。
   - 缓存：按 `(business, is_authenticated)` 在 Rust 内存短缓存（`TTL = 30min`），登录/登出时自动因 `is_authenticated` 区分或清缓存，避免切换账号串包！
   - 过滤与映射：仅保留 `type` 为可文本插入的评论表情包（过滤纯客户端专属无法在纯文本评论发送的空 `text` 项），每包返回：
     - `id: number`、`text: string`（包名，如 `小黄脸`、`热词系列`）、`iconUrl: string`（`normalize_image_url`）、`size: 1 | 2`（小表情/大表情）、`emotes: Array<{ id: number; text: string; url: string; alias: string; size: 1 | 2 }>`（每项过滤非空 `text`）。

#### 3.2.2 前端复用组件 `BiliEmotePicker.vue` + `stores/emotes.ts` + 评论双输入接入
1. **全局轻量缓存 Store（`apps/web/src/stores/emotes.ts`）**：
   - 仅在用户**首次点击表情按钮**时懒加载 `services.comments.emotePanel(reply)`；
   - 记录 `loadedAuthKey`（当前 `authStore.status + userId`），登录态变更时自动失效重建，避免登出后残留已购表情；
   - 记录「最近使用」表情（最多 12 个，内存级轻量维护，置顶于默认常用区方便高频点选，不侵入 SQLite schema）。
2. **`BiliEmotePicker.vue`（极简克制图文面板）**：
   - 顶部/底部极简水平滚动表情包切换栏（默认选中第一套官方「小黄脸」包，展示干净图标/包名）；
   - 中部固定高度可滚网格（`max-height: 13.5rem`，`overflow-y: auto`），按 `size === 1`（紧凑小黄脸格）或 `size === 2`（稍宽大表情格）自适应列数，图片统一 `loading="lazy"` + `decoding="async"` + `alt` + 破图降级为文本；
   - 点击任意表情回调 `select(emote.text)`，精确插入输入框光标位置并保持焦点（不意外收起评论输入态！）；
   - 若请求失败或返回空包列表，无缝回退渲染既有 `QUICK_EMOJIS` 12 项快捷文本 + 顶部极轻「重试加载官方表情」链接，绝不阻断发评论。
3. **接入范围**：
   - 原位替换 `CommentSection.vue:1261` 主评论输入框的表情浮层；
   - 为 `CommentSection.vue` 楼中楼回复输入框（展开回复时）挂载同一枚轻量笑脸图标复用 `BiliEmotePicker.vue`（未点开 `0 DOM` & `0` 请求）。

### 3.3 验收标准
- [ ] **Rust 单元测试**：覆盖 `business` 白名单校验、官方 JSON `data.packages[].emote[]` 解析与图片 URL 归一化、空 `text` 过滤、按登录态隔离缓存。
- [ ] **Web 单元测试**：覆盖未点击表情按钮前 `0` 请求、首次点击懒加载并缓存、切换表情包更新网格、点击表情按光标位置精确插入 `emote.text`（含主评论与楼中楼回复框）、接口失败无缝回退 `QUICK_EMOJIS`、登录态变化缓存自动刷新、图片加载失败降级为文本。
- [ ] **3 端视觉与性能检查**：`1440×900`、`1138×710`、`390×844`、`320×640` 浅/深双主题下，表情浮层不超出视口、图片懒加载零长任务、滚动 60fps。

---

## 四、明确不做的事（Non-Goals / 纪律防线）

1. **不做任何 K 歌 / 练唱 / 音频 DSP 插件或音乐化漂移**（严守 Law 6）。
2. **不新增任何主导航栏 Tab、不新增首页任何控件、不在视频画布上悬浮“AI 总结”浮标**（严守 Law 4 & Design System v3.0）。
3. **不对打开的每个视频自动预请求 AI 总结或自动预拉取表情包**：两项均严格遵守**点击交互后才懒加载**原则，确保打开播放页零额外网络负担与首帧 0 延迟。
4. **不在表情面板内引入 B 站表情商城购买/装扮引流入口**：只呈现用户当前可用的官方免费及已拥有表情，保持纯粹无商业噪音。

---

## 五、质量、设计工艺与性能硬门槛（Release Ship Gate）

1. **全量自动化测试绿灯**：
   - `apps/web`: `npm run check:architecture` + `npm run check:ui-rules`（含新增 `:global(:root` / `:global(html` 静态拦截与单测）+ `vue-tsc --noEmit` + 全量 `vitest run` + `vite build` + **dist CSS 零裸 `:root[data-appearance=dark]` 污染验证** 100% PASS。
   - `native/`: `cargo test` 全量 PASS（含 `video_ai_summary` WBI 解析三态、`comments_emote_panel` 解析与登录态隔离缓存）。
   - Desktop Electron / Flutter / 插件测试全绿，构建并校验最新 AppImage 与 ARM64 APK（含 provenance 校验）。
2. **Design System v3.0 视觉终审**：全端（`1440×900` / `1138×710` / `320×640` 浅+深，特别核查修复后的暗色 8 组件实效！）评分 **`>= 90/100`**，零 P0/P1 视觉与对比度缺陷。
3. **性能与流畅度硬红线 (`tool/perf-audit.mjs`)**：`EXIT_CODE: 0`，三端 12/12 组合稳定 60fps（`rAF p99 <= 20ms`），`0` LongTasks，50 路由导航堆增长 `<= 15%`。
4. **小米平板 5 Pro 真机硬件实测必检矩阵（严守账号安全红线！）**：
   - **必测 #1（Pillar 1 暗色根治）**：在真机切换至深色主题，核查顶栏激活项、搜索页输入框与筛选芯片、排行榜激活 Tab、消息页 Tab、UP 主空间聚焦态均清晰呈现正确暗色层次且底色纯正无偏移。
   - **必测 #2（Pillar 2 官方 AI 总结）**：登录态打开一部真实 B 站热门长视频（科技评测/教程/纪录片），点击展开 `AI 视频总结` 验证真实拉取官方摘要与分段要点、点击某时间戳平滑跳转播放对应位置；再打开一部无 AI 总结视频或 PGC 剧集验证诚实无总结提示 / `0 DOM`。
   - **必测 #3（Pillar 3 官方表情面板）**：点击评论区笑脸图标，验证首次点击懒加载真实 B 站「小黄脸」及账号已拥有图形表情包、切换包流畅、点击表情插入 `[doge]` 等文本到输入框光标处（**真机实测仅输入到草稿框验证，不向公开视频发送测试垃圾评论！**）。
   - **必测 #4（回归守卫）**：冷启 `<= 1000ms`，`0` 崩溃/ANR，保留真实登录态与本地数据，点播与直播回归全绿。
