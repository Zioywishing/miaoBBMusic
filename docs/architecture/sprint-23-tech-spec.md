# Sprint 23 技术架构规格书 — 全站 `:global(:root)` 暗色编译污染根治、B 站官方 AI 视频总结、评论区官方图形表情包面板

- **文档版本**：v1.0
- **对应 PRD**：`docs/product/sprint-23-prd.md`
- **工作分支**：`sprint/23-bili-power`（基于 `main` `f75dff7`）
- **适用纪律**：`docs/sprints/product-principles.md`（Laws 1–6）、`docs/design/ui-craft-skill.md`（Design System v3.0）、`#![forbid(unsafe_code)]`、`check:architecture`、`check:ui-rules`
- **防御反序列化铁律**：所有新增外部 B 站 Raw Struct 均强制使用既有宽松反序列化器（`deserialize_string_or_u64` / `deserialize_u64_lenient` / `deserialize_i64_lenient` / `deserialize_i32_lenient` / `deserialize_null_default`），零脆性裸字段。

---

## 0. 实网只读探针 & 编译产物核验矩阵（Live Probe & Build Artifact Verification）

设计前已在 `kubuntu` 完成生产 CSS 产物比对、B 站官方 WBI AI 总结探测、表情面板与 `hdslb` Referer 实测，提前排除 5 个关键线上坑点：

| # | 实测目标 | 实测端点 / 产物证据 | 线上真实实测结论与排坑发现 | 强制工程对策 |
| :-: | :--- | :--- | :--- | :--- |
| **1** | `:global(:root)` 编译污染 vs 正确暗色写法 | 实查 `apps/web/dist/assets/{settings,downloads,search}-*.css` | **生产产物铁证对照**：<br>• 错误写法 `:global(:root[data-appearance="dark"]) .search-field`（8 组件共 28 处）被 Vite/LightningCSS 编译为裸 **`:root[data-appearance=dark]{background:var(--surface-3);box-shadow:...}`**，后代选择器被彻底丢弃并污染根画布！<br>• 正确写法 **`:root[data-appearance="dark"] .downloads-tab.is-active`**（无 `:global()`）实测完好编译为 **`:root[data-appearance=dark] .downloads-tab.is-active[data-v-9054bcf7]{...}`**！ | ① 8 个组件全部移除 `:global(:root...)`：优先直接复用 Design System v3.0 语义 CSS Token（能靠 `--surface-*`/`--border-*` 自动适配的直接删冗余覆盖），确需暗色差异化的改用实测验证的裸 `:root[data-appearance="dark"] .xxx`（及 `@media (prefers-color-scheme: dark)` 下 `:root[data-appearance="system"] .xxx`）；<br>② `apps/web/scripts/check-ui-rules.mjs` 永久新增正则 `/:global\(\s*(?::root\|html)\b/` 静态阻断，并补脚本单测与 `dist/assets/*.css` 污染核验。 |
| **2** | B 站官方 AI 视频总结 (`/x/web-interface/view/conclusion/get`) | 实测 8 条热门视频 WBI 签名请求（游客态） | 全部 8 条实测返回 **`code: -101`（账号未登录）**，确证该接口强制依赖登录态 Cookie + WBI 签名（`bvid`, `cid`, `up_mid`, `w_rid`, `wts`）；登录态下响应 `data.code`（`0` 有总结、`1` 暂未生成、`-1` 不支持）与 `data.model_result.{result_type, summary, outline[].{title, timestamp, part_outline[].{timestamp, content}}}`。 | ① Rust `video_ai_summary` 在未登录时直接短路返回 `NotAuthenticated`（0 网络请求）；<br>② 前端严格门控：仅在**登录态 + 有效 UGC 视频**（非 PGC）时渲染折叠项，未登录与 PGC 严格 `0 DOM`；<br>③ 严格点击展开后首次懒加载，后端按 `(bvid, cid)` 做 32 条 / 15 分钟内存 LRU 缓存（仅缓成功/无摘要态，绝不缓网络异常）。 |
| **3** | 评论表情包面板 (`/x/emote/user/panel/web` vs `/x/emote/package`) | 实测 `GET /x/emote/user/panel/web?business=reply` & `GET /x/emote/package?business=reply&ids=1,4` | **重大排坑 #1（游客空包）**：未登录调 `/x/emote/user/panel/web?business=reply` 返回 `code: 0, packages: []`（0 个包！）；而调公开接口 **`/x/emote/package?business=reply&ids=1,4`** 返回 `code: 0, packages: 2`（`id=1` 小黄脸 **227** 个 + `id=4` 颜文字 **52** 个）！<br>**重大排坑 #2（颜文字 `url` 陷阱！）**：实测 `id=4, type=4`（颜文字）的 `emote.url` **并非空串**，而是颜文字文本本身 **`"( ゜- ゜)つロ"`**！若直接当图片 URL 渲染或代理将导致全包 52 张破图！ | ① 登录态请求 `/x/emote/user/panel/web?business={business}`（若空自动回退 `/x/emote/package?business={business}&ids=1,4`），游客态直走 `/x/emote/package?business={business}&ids=1,4`，确保全用户都有官方小黄脸与颜文字；<br>② **严格颜文字判定**：当 `emote.type == 4` 或 `url` 非 `http(s)://`/`//` 时，Rust 将 `url` 置为 `None` 并标记 `is_text = true`，前端直接渲染清晰纯文本按钮而非 `<img>`！ |
| **4** | 表情图标加载与 `NativeMediaGateway` LRU 保护 | 实测 `https://i0.hdslb.com/bfs/emote/...png` 无 Referer vs `localhost` Referer + 核查 `media_gateway.rs:24` | **实测结果**：无 Referer 返回 **HTTP `200 OK` (image/png)**，带 `Referer: http://127.0.0.1` 返回 **HTTP `403`**！且 `NativeMediaGateway` 缓存上限为 `DEFAULT_MAX_ENTRIES = 4096`，重度登录用户可能有 600–1000+ 表情图标，全量塞入 `proxy_image` 会挤占 25% 媒体代理槽位、误驱逐视频封面与头像！ | ① Rust 对所有合法图片型表情与包图标执行 `normalize_image_url`（将 `http://` 与 `//` 统一转为 `https://`），**不注入 `NativeMediaGateway`（0 槽位消耗！）**；<br>② 前端 `BiliEmotePicker.vue` 所有表情 `<img>` 严格添加 **`referrerpolicy="no-referrer" loading="lazy" decoding="async"`**，直连 HTTPS CDN 复用原生浏览器/WebView 磁盘缓存，破图优雅降级为 `emote.text`！ |
| **5** | `SourceAdapter` trait 零波及扩展 | `native/host/src/source.rs` | 仓库已有 18 个历史 `sprint*_rpc.rs` 手写 `impl SourceAdapter`。 | `video_ai_summary` 与 `comments_emote_panel` 均在 `SourceAdapter` trait 上提供默认实现，0 改动历史 18 个测试文件。 |

---

## 1. Pillar 1：全站 `:global(:root)` 暗色编译污染根治 + 静态护栏（Wave 2 — Web-1）

### 1.1 8 个核心组件（28 处）精准整改清单

全部 8 个文件统一将 `:global(:root[data-appearance="dark"]) .xxx` 替换为：
1. 若语义 Token（`var(--surface-1/2/3)`、`var(--border-subtle/strong)`、`var(--ink)`、`var(--muted)`）已覆盖暗色层次 → 直接清理多余覆盖规则；
2. 若需暗色专属微调（如激活胶囊层次或聚焦环）→ 改为经 `dist/assets/*.css` 实证编译完好的写法：
   ```css
   :root[data-appearance="dark"] .selector { ... }
   @media (prefers-color-scheme: dark) {
     :root[data-appearance="system"] .selector { ... }
   }
   ```
覆盖全部 8 个文件（0 遗漏）：
- `apps/web/src/components/app-shell/AppShell.vue`（4 处）
- `apps/web/src/components/ui/EditorialTabs.vue`（4 处）
- `apps/web/src/components/player/PlayerQueuePanel.vue`（2 处）
- `apps/web/src/components/player/ShortcutHelpDialog.vue`（2 处）
- `apps/web/src/pages/search/components/SearchPageView.vue`（8 处）
- `apps/web/src/pages/ranking/components/RankingPageView.vue`（2 处）
- `apps/web/src/pages/messages/components/MessagesPageView.vue`（4 处）
- `apps/web/src/pages/space/components/SpacePageView.vue`（2 处）

### 1.2 `apps/web/scripts/check-ui-rules.mjs` 永久静态护栏

- 导出可单测的纯函数（或独立校验逻辑）：对 `.vue` / `.css` / `.scss` / `.less` 文件检测 `/:global\(\s*(?::root|html)\b/`；命中直接报错：
  `${name}: 禁止在 scoped 样式中使用 :global(:root / :global(html)，Vite/LightningCSS 压缩会丢弃后代选择器并污染全局根画布；请直接使用 Design System Token 或裸 :root[data-appearance="dark"] .xxx`；
- 新增单元测试 `apps/web/scripts/__tests__/checkUiRules.spec.ts`：覆盖拦截 `:global(:root[data-appearance="dark"]) .foo`、`:global(html.dark) .bar`，放行 `:root[data-appearance="dark"] .foo` 与 `:global(.modal-backdrop)`；
- 构建后验证：`apps/web/dist/assets/*.css` 中除 `App.vue` 全局 Token 定义块外，**0 条**裸 `:root[data-appearance=dark]{background:...}` 或 `box-shadow:...` 泄漏！

---

## 2. Pillar 2：B 站官方「AI 视频总结（课代表提纲 + 时间点直跳）」

### 2.1 Rust 领域模型、WBI 客户端与缓存（Wave 1）

1. **领域模型（`native/core/src/domain/catalog.rs`）**：
   ```rust
   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct AiSummaryPartOutline {
       pub timestamp: u64,   // 秒
       pub content: String,
   }

   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct AiSummaryOutline {
       pub title: String,
       pub timestamp: u64,   // 秒
       #[serde(default)]
       pub part_outline: Vec<AiSummaryPartOutline>,
   }

   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct VideoAiSummary {
       /// "available" | "empty" | "unsupported"
       pub status: String,
       pub summary: String,
       #[serde(default)]
       pub outline: Vec<AiSummaryOutline>,
   }
   ```
2. **`BilibiliClient::video_ai_summary(&self, bvid: &str, cid: u64, up_mid: Option<&str>) -> Result<VideoAiSummary, BilibiliError>`**：
   - 未登录直接返回 `Err(BilibiliError::NotAuthenticated)`；校验 `bvid` 非空（且非 `ep`/`ss` PGC）与 `cid > 0`；
   - **LRU 缓存**：`ai_summary_cache: Mutex<AiSummaryCache>`（按 `(bvid, cid)` 索引，上限 `32` 条，`TTL = 15min`，仅缓存 `Ok(...)`，`clear_session()` 时清空）；
   - 强制调用 `self.get_wbi_signer().await?` 签名参数 `bvid`, `cid`（及有效纯数字 `up_mid`），请求 `GET /x/web-interface/view/conclusion/get`（`Referer: https://www.bilibili.com/video/{bvid}`、`Origin: https://www.bilibili.com`）；
   - **三态诚实映射**：
     - `data.code == -1` → `VideoAiSummary { status: "unsupported", summary: "", outline: vec![] }`；
     - `data.code == 0` 且 `model_result` 满足 `(result_type == 1 || result_type == 2)` 且 (`!summary.is_empty()` 或 `!outline.is_empty()`) → `status: "available"`（`summary` 与各 `title`/`content` 均经 `strip_html` 清洗，0 HTML 透出）；
     - 其他（`data.code == 1` 或 `result_type == 0` 或内容全空）→ `status: "empty"`；
3. **Host RPC & Contracts**：
   - RPC `"video.aiSummary"`：入参 `{ bvid?: string; videoId?: string; cid?: number; partId?: string; upMid?: string }`，返回 `VideoAiSummaryDto`。

### 2.2 前端懒加载手风琴与时间戳直跳（Wave 2 — Web-2：`pages/video-detail/**`）

1. **严格渲染与请求门控**：
   - `showAiSummaryEntry = computed(() => authStore.status === 'authenticated' && Boolean(detail.value) && !detail.value?.pgc && Boolean(detail.value?.bvid) && activeCid.value > 0)`；
   - 未登录游客或 PGC 剧集严格 **`0 DOM` & `0` 请求**；
   - 默认折叠，**仅首次点击展开时**发起 `services.catalog.aiSummary({ bvid, cid, upMid })`（并发版本号 `aiSummaryIntent` 隔离快切分 P / 切视频竞态）；
   - 切换 `videoId` 或多 P `partId` 时自动重置为 `idle` 并收起手风琴，绝不残留上一集总结！
2. **`VideoAiSummaryPanel.vue`（NEW）与 `VideoDetailView.vue`**：
   - 紧接 `简介` `<UiAccordion>` 下方嵌入同类编辑风 `<UiAccordion label="AI 视频总结">`（Desktop 与 Mobile `info` Tab 共用，0 新增 Tab、0 画布悬浮按钮）；
   - 内部 5 态清晰呈现：`loading`（轻骨架屏）、`available`（核心摘要段落 + 分段大纲标题 + 子要点时间戳按钮 `MM:SS` `tabular-nums`，触控区 `>= 44px`，点击触发 `emit('seek', ts * 1000)`）、`empty`（「该视频暂无官方 AI 总结」）、`unsupported`（「该视频暂不支持 AI 总结」）、`error`（走 `humanizeAppError` + `重试` 按钮）。

---

## 3. Pillar 3：评论区 B 站官方图形表情包面板

### 3.1 Rust 领域模型、客户端与缓存（Wave 1）

1. **领域模型（`native/core/src/domain/catalog.rs`）**：
   ```rust
   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct EmoteItem {
       pub id: u64,
       pub text: String,             // 插入输入框的精确文本，如 "[doge]" 或 "( ゜- ゜)つロ"
       pub url: Option<String>,      // https:// 图片 URL；颜文字(type==4)为 None
       pub size: u8,                 // 1=小表情, 2=大表情
       pub is_text: bool,            // true=纯文本颜文字
   }

   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct EmotePackage {
       pub id: u64,
       pub name: String,
       pub icon_url: Option<String>, // https:// 包图标
       pub package_type: u8,         // 1=小黄脸, 2=普通, 3=付费/大会员, 4=颜文字
       pub emotes: Vec<EmoteItem>,
   }

   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct EmotePanelResult {
       pub business: String,
       pub packages: Vec<EmotePackage>,
   }
   ```
2. **`BilibiliClient::comments_emote_panel(&self, business: &str) -> Result<EmotePanelResult, BilibiliError>`**：
   - 白名单校验 `business ∈ {"reply", "dynamic"}`（默认 `"reply"`）；
   - 缓存字段：`emote_panel_cache: Mutex<HashMap<(String, bool), (Instant, EmotePanelResult)>>`（按 `(business, is_authenticated)` 隔离，`TTL = 30min`，`clear_session()` 自动清空防串号！）；
   - 请求策略：
     - 若已登录：先请求 `GET /x/emote/user/panel/web?business={business}`；若返回 `packages` 为空则自动回退 `GET /x/emote/package?business={business}&ids=1,4`；
     - 若未登录（游客）：直接请求 `GET /x/emote/package?business={business}&ids=1,4`（实测返回 227 小黄脸 + 52 颜文字）；
   - **安全清洗**：
     - 过滤 `text.trim().is_empty()` 条目；
     - 若 `emote.emote_type == 4` 或 `raw.url` 非 `http://` / `https://` / `//` → `url = None, is_text = true`；
     - 否则 `url = Some(normalize_image_url(raw.url))`（全部转 `https://`，**不消耗 `NativeMediaGateway` 4096 槽位**！）；
     - `size = if meta.size == 2 { 2 } else { 1 }`；
     - 安全上限：单包最多保留 `300` 个表情、最多保留 `40` 个包防极端账号内存膨胀。
3. **Host RPC & Contracts**：
   - RPC `"comments.emotePanel"`：入参 `{ business?: 'reply' | 'dynamic' }`，返回 `EmotePanelResultDto`。

### 3.2 前端 `BiliEmotePicker.vue` 与双输入框接入（Wave 2 — Web-3：`components/comments/**`）

1. **`BiliEmotePicker.vue`（NEW）**：
   - 模块级轻量缓存（按 `authStore.session?.mid ?? 'guest'` 区分，切换登录态自动刷新）+ 最近使用表情（内存维护最多 12 个）；
   - **严格点击后懒加载**：未打开浮层 `0 DOM` & `0` 请求；首次打开调 `services.comments.emotePanel('reply')`；
   - **高效渲染与直连 HTTPS**：
     - 顶部/底部单行横向滚动包切换条（默认选中首套小黄脸，展示包图标或简洁名称）；
     - 中部固定高度网格（`max-height: 13.5rem; overflow-y: auto`），按 `size === 1`（紧凑小黄脸列）、`size === 2`（大表情列）、`isText === true`（颜文字弹性自适应芯片）排布；
     - 所有表情 `<img>` 强制带 **`referrerpolicy="no-referrer" loading="lazy" decoding="async"`** + `@error` 降级渲染 `emote.text`；
   - **无缝回退**：请求失败或返回空包时，无缝渲染既有 `QUICK_EMOJIS` 12 项 + 顶部轻质「重试加载官方表情」按钮，绝不阻断发评论。
2. **`CommentSection.vue` 接入**：
   - 主评论输入框：原位替换 `L1261` 硬编码表情浮层为 `<BiliEmotePicker @select="insertEmoteAtCursor('main', $event)" />`；
   - 楼中楼回复输入框：新增同一枚轻量笑脸图标打开 `<BiliEmotePicker @select="insertEmoteAtCursor('reply', $event)" />`（未点开 `0 DOM`）；
   - **精准光标插入**：利用 `textarea`/`input` 的 `selectionStart` / `selectionEnd` 在当前光标处精确插入 `emote.text`，`nextTick()` 恢复光标位置与焦点，**绝不意外失焦或收起评论输入态**！

---

## 4. 100% 互斥并行文件所有权矩阵（Zero-Collision Ownership Plan）

### Wave 1：Rust Core + Host + Contracts + Types + Services + Mock（串行前置，1 名 `kubuntu-rust-engineer`）

| 所有权文件 | 变更摘要 |
| :--- | :--- |
| `native/core/src/domain/catalog.rs` | 新增 `AiSummaryPartOutline`、`AiSummaryOutline`、`VideoAiSummary`、`EmoteItem`、`EmotePackage`、`EmotePanelResult` |
| `native/core/src/infrastructure/bilibili.rs` | 新增 `video_ai_summary`（WBI + 32 条 15m LRU）与 `comments_emote_panel`（登录态 `user/panel/web` + 游客/空包回退 `package?ids=1,4` + `type==4` 颜文字纯文本处理 + 30m 缓存并在 `clear_session` 清空） |
| `native/core/tests/bilibili_adapter.rs` | 单测覆盖 AI 总结 3 态（`available`/`empty`/`unsupported`）与未登录短路、表情面板登录态/游客回退/颜文字 `url=text` 识别与缓存隔离 |
| `native/host/src/source.rs` | `SourceAdapter::{video_ai_summary, comments_emote_panel}` 默认实现 + `BilibiliSource` 覆写（0 改动历史 18 个测试） |
| `native/host/src/fixture.rs` | 补齐 `test-fixtures`（AI 总结样例、小黄脸+颜文字表情包样例） |
| `native/host/src/host.rs` | 注册 `video.aiSummary` 与 `comments.emotePanel` RPC |
| `native/host/tests/sprint23_rpc.rs` *(NEW)* | 端到端 Host RPC 集成测试覆盖 `video.aiSummary` 与 `comments.emotePanel` |
| `packages/contracts/src/app-methods.ts` | 冻结 `video.aiSummary` 与 `comments.emotePanel` DTO & RPC 签名 |
| `apps/web/src/types/{app,comments}.ts` | `VideoAiSummary` 相关类型、`EmoteItem` / `EmotePackage` / `EmotePanelResult` |
| `apps/web/src/services/NativeServices.ts` | 新增 `catalog.aiSummary(...)` 与 `comments.emotePanel(...)` |
| `apps/web/test-support/MockNativeTransport.ts` | 补齐 `video.aiSummary` 与 `comments.emotePanel` 可交互前端 Mock |

> **Wave 1 退出门禁**：`cargo test --workspace` + `cargo test -p miao-native-host --features test-fixtures` + `npm --prefix apps/web run typecheck` + `npm --prefix apps/web run test` 全部 **100% PASS** 后解锁 Wave 2。

---

### Wave 2：3 名并行 `kubuntu-web-engineer`（严格满足 `Web-1 ∩ Web-2 ∩ Web-3 = ∅`）

| 工程师 | 负责 Pillar | 独占文件列表（禁止越界修改任何其他文件） |
| :--- | :--- | :--- |
| **Web-1** | **Pillar 1**：根治 8 组件 28 处 `:global(:root)` 暗色编译污染 + `check-ui-rules.mjs` 永久护栏 | `apps/web/scripts/check-ui-rules.mjs`<br>`apps/web/scripts/__tests__/checkUiRules.spec.ts` *(NEW)*<br>`apps/web/src/components/app-shell/AppShell.vue`<br>`apps/web/src/components/ui/EditorialTabs.vue`<br>`apps/web/src/components/player/PlayerQueuePanel.vue`<br>`apps/web/src/components/player/ShortcutHelpDialog.vue`<br>`apps/web/src/pages/search/components/SearchPageView.vue`<br>`apps/web/src/pages/ranking/components/RankingPageView.vue`<br>`apps/web/src/pages/messages/components/MessagesPageView.vue`<br>`apps/web/src/pages/space/components/SpacePageView.vue` |
| **Web-2** | **Pillar 2**：B 站官方 AI 视频总结懒加载手风琴与时间戳直跳 | `apps/web/src/pages/video-detail/components/VideoAiSummaryPanel.vue` *(NEW)*<br>`apps/web/src/pages/video-detail/components/VideoDetailView.vue`<br>`apps/web/src/pages/video-detail/hooks/useVideoDetailPage.ts`<br>`apps/web/src/pages/video-detail/index.vue`<br>`apps/web/src/pages/video-detail/types.ts`<br>`apps/web/src/pages/video-detail/__tests__/videoAiSummary.spec.ts` *(NEW)* |
| **Web-3** | **Pillar 3**：评论区官方图形表情包面板（主评论 + 楼中楼光标插入） | `apps/web/src/components/comments/BiliEmotePicker.vue` *(NEW)*<br>`apps/web/src/components/comments/CommentSection.vue`<br>`apps/web/src/components/comments/__tests__/biliEmotePicker.spec.ts` *(NEW)* |

**互斥性数学校验**：
- `Web-1 ∩ Web-2 = ∅`
- `Web-1 ∩ Web-3 = ∅`
- `Web-2 ∩ Web-3 = ∅`
- Wave 1 冻结全部共享契约与类型，Wave 2 三路开发零合并冲突。

---

## 5. 架构合规与合入检查清单（Merge Gate）

1. **暗色编译污染归零验证（Pillar 1 硬门槛）**：
   - `grep -rnE ":global\((:root|html)" apps/web/src/` 为 **0 命中**；
   - `npm --prefix apps/web run check:ui-rules` 100% PASS 且单测覆盖正反用例；
   - `vite build` 产出的 `apps/web/dist/assets/*.css` 中 8 组件全部生成精确 `:root[data-appearance=dark] .xxx[data-v-...]`，0 处污染裸 `:root[data-appearance=dark]{background:...}`。
2. **Rust 安全与缓存隔离**：
   - `native/core` 严格保持 `#![forbid(unsafe_code)]`，所有新增 Raw Struct 全宽松反序列化；
   - `clear_session()` 同步清空 `ai_summary_cache` 与 `emote_panel_cache`；
   - `cargo test --workspace` 与 `cargo test -p miao-native-host --features test-fixtures` 全绿、0 警告。
3. **静态架构、懒加载与性能红线**：
   - `npm --prefix apps/web run check:architecture`、`check:ui-rules`、`typecheck`、`test`、`build` 全绿；
   - AI 总结与表情面板均严格遵守**交互点击后懒加载**（默认 0 请求），表情图标直连 HTTPS + `referrerpolicy="no-referrer"`（0 占用 `NativeMediaGateway` 4096 槽位）；
   - `tool/perf-audit.mjs` 全 12 组合 `EXIT_CODE: 0`（`rAF p99 <= 20ms`，`0` LongTasks `> 50ms`，50 次路由切换堆增长 `<= 15%`）。
4. **真机全链路与账号安全红线**：
   - 小米平板 5 Pro 真机深色主题复验 8 组件层次纯正、实测 AI 总结展开与时间戳直跳、实测官方表情包草稿插入（严禁向公开视频发送测试评论！）。
