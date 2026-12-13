# MiaoBili Sprint 16 Technical Architecture Specification

- **分支**：`sprint/16-bili-core-completeness`（基于 `main` `4043f92`）
- **作者**：Chief Architect (`studio-architect`)
- **上游依据**：`docs/product/sprint-16-prd.md`、`docs/sprints/product-principles.md` (v2.1 Laws 1–6)、`docs/design/ui-craft-skill.md` (Design System v3.0)
- **约束红线**：
  - `native/core` 严格 `#![forbid(unsafe_code)]`，所有扩展结构体 `#[serde(default)]` 向后兼容，`test-fixtures` 100% 同步；
  - `check:architecture`（零相对路径导入、零 `hybrid/` & `playback/` 以外直接 Web I/O、零 Store → Service/Contract 导入）；
  - `check:ui-rules`（`packages/ui/src/styles.css` 以外零 `box-sizing`、零 `v-html`、零 H5 Fullscreen API、零滚动 `backdrop-filter`）；
  - **64-bit 雪花大整数零截断**（`oidStr` 全程字符串透传至 Rust `u64`）+ **`<dialog>` Top-Layer 零遮挡**。

---

## 0. 实时 B 站接口实测与 Top-Layer 代码排坑结论（消除全部隐藏地雷）

以下结论均已在 `kubuntu` 针对真实 `api.bilibili.com` / `b23.tv` 与现存前端源码核验完毕：

| 排坑项 | 实测现象 | 强制落地的架构根治方案 |
| :--- | :--- | :--- |
| **1. `wbi/search/type` `v_voucher` 风控降级** | 实测无登录/匿名请求 `/x/web-interface/wbi/search/type?search_type=media_bangumi` 返回 `code: 0, data: { v_voucher: "voucher_..." }` 且 **`result` 为空**；而 **`/x/web-interface/search/type`（携带 `buvid3` + `Referer: https://search.bilibili.com/`）直接返回完整 `result[]` + `numResults` + `numPages`**！ | `search_pgc` 先 `ensure_buvid3()` 请求 WBI 版；若响应含 `v_voucher` 或（`result` 为空且 `num_results == 0`），**自动回退请求 `/x/web-interface/search/type`**，确保游客与登录态均 100% 稳定搜出番剧与影视！ |
| **2. 搜索标题带 `<em class="keyword">` HTML 标签** | 实测 `media_bangumi` 返回 `title: "<em class=\"keyword\">凡人修仙传</em>"`, `org_title` 同带标签，`styles` 为 `"小说改/玄幻/热血/励志"`，`areas` 为字符串 `"中国大陆"`，`badges` 为对象数组 `[{ text: "出品" }]`。 | Rust 层必须对 `title`、`org_title`、`desc` 统一执行 **`strip_html` + HTML 实体解码**（`&amp;`/`&lt;`/`&gt;`/`&quot;`/`&#39;`），严禁前端使用 `v-html`！ |
| **3. `b23.tv` 实时 302 跳转行为** | 实测 `https://b23.tv/BV16s411j727`、`ep216794`、`ss24439` 均返回 `302` + `Location: https://www.bilibili.com/...`。 | Rust 构造独立 `reqwest::redirect::Policy::none()` 客户端（单跳超时 5s），最多手跟 3 跳，初始与每跳严格校验域名白名单，防一切 SSRF！ |
| **4. `/x/space/bangumi/follow/list` 精确字段差异** | 实测 `mid=2` `type=1`(追番 126 条) 与 `type=2`(追剧 36 条) 均 `code: 0`；**注意 `areas` 在此接口是对象数组 `[{ id, name }]`**（与搜索接口的字符串不同！）；`progress` 为人类可读文案（如 `"看到第3话 12:34"` 或 `""`），`new_ep.index_show` 如 `"更新至第284话"`。 | 点击追番/追剧卡片统一导航 **`/video/ss<season_id>`**——复用 Sprint 15 `GET /pgc/view/web/season` 内置的 `user_status.progress.last_ep_id` 自动精确定位续看集（零脆弱正则猜测！）。 |
| **5. CRITICAL：`UiDrawer` (`<dialog showModal()>`) 遮挡/裁切 `ImageGalleryLightbox`！** | 代码核查证实：`UiDrawer.vue` → `ModalDialog.vue` 调用原生 `dialog.showModal()` 进入浏览器 **Top-Layer** 且带 `overflow: hidden`；而 `ImageGalleryLightbox.vue` 当前是普通 `<div style="position: fixed; z-index: 80">`。当 `CommentSection` 在 `UiDrawer` 内点击评论图打开 Lightbox 时，普通 `<div>` 会被 `dialog.modal` 的 `overflow: hidden` 或 `24rem` 宽度 / `82dvh` 高度限制，若 Teleport 到 `body` 又会被 top-layer `<dialog>` 完全盖住！ | **根治方案**：将 `ImageGalleryLightbox.vue` 根节点升级为原生 **`<dialog ref="dialogRef" class="gallery-lightbox">`** 并调用 **`showModal()`**（兼容 JSDOM fallback）。按 HTML 规范，后调用 `showModal()` 的 `<dialog>` 严格位于浏览器 Top-Layer **最顶层**（必然在 `UiDrawer` 之上、全屏 `100vw × 100dvh` 零裁切），且按 `Esc`/Android 返回键时先关 Lightbox、保留评论抽屉打开！`UiPopover`（表情面板）未 Teleport 到 body，留在 `UiDrawer` 内部 `position: fixed; z-index: 60`（静止态无 `transform` 祖先，不受裁切）且自带 `@keydown.esc.stop.prevent="close(true)"`。 |

---

## 一、Pillar 1：搜索「番剧 / 影视」与 SSRF-Safe `b23.tv` 短链解析

### 1.1 Rust 领域模型（`native/core/src/domain/catalog.rs`）

```rust
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPgcItem {
    pub season_id: u64,
    #[serde(default)]
    pub media_id: u64,
    pub title: String,
    #[serde(default)]
    pub org_title: String,
    pub cover_url: String,
    #[serde(default)]
    pub season_type: u32,
    #[serde(default)]
    pub season_type_name: String,
    #[serde(default)]
    pub areas: String,
    #[serde(default)]
    pub styles: Vec<String>,       // 按 "/" 拆分取前 2 项
    #[serde(default)]
    pub pubtime: u64,              // Unix 秒，用于展示年份
    #[serde(default)]
    pub index_show: String,        // 如 "更新至第204话" / "全6集"
    #[serde(default)]
    pub ep_count: u32,
    #[serde(default)]
    pub score: Option<String>,     // 仅 score > 0 时格式化 1 位小数，如 "9.7"
    #[serde(default)]
    pub score_users: u64,
    #[serde(default)]
    pub desc: String,
    #[serde(default)]
    pub badge: Option<String>,     // badges[0].text，如 "会员专享" / "出品"
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchPgcPage {
    pub search_type: String,       // "media_bangumi" | "media_ft"
    pub items: Vec<SearchPgcItem>,
    pub page: u32,
    pub total: u64,
    pub has_more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedShortLink {
    pub resolved_url: String,
    /// "video" | "pgc" | "live" | "space" | "unsupported"
    pub target_kind: String,
    #[serde(default)]
    pub video_id: Option<String>,  // BV... / av...
    #[serde(default)]
    pub ep_id: Option<u64>,
    #[serde(default)]
    pub season_id: Option<u64>,
    #[serde(default)]
    pub room_id: Option<u64>,
    #[serde(default)]
    pub mid: Option<String>,
    #[serde(default)]
    pub page: Option<u32>,          // 保留 ?p=
    #[serde(default)]
    pub start_seconds: Option<u64>, // 保留 ?t=
}
```

### 1.2 Rust 搜索与 SSRF-Safe 短链实现（`native/core/src/infrastructure/bilibili.rs`）

1. **`search_pgc(keyword: &str, search_type: &str, page: u32, signer: &WbiSigner)`**：
   - `search_type` 严格归一化：仅允许 `"media_bangumi"` 与 `"media_ft"`（非法值返回 `InvalidInput`）。
   - `self.ensure_buvid3().await;`
   - 先请求 WBI 签名 `GET /x/web-interface/wbi/search/type`（`Referer: https://search.bilibili.com/`）；
   - 若反序列化出 `v_voucher.is_some()` 或（`result.is_empty()` 且 `num_results == 0`），自动回退请求 `GET /x/web-interface/search/type?search_type=...&keyword=...&page=...`（`Referer: https://search.bilibili.com/`）；
   - 文本清洗：`clean_search_html(raw)` 剥离全部 `<...>` 标签（含 `<em class="keyword">`）并解码常见 HTML 实体；
   - `styles` 按 `/` 拆分去空取前 2 项；`score` 仅 `> 0.0` 时 `format!("{score:.1}")`；`ep_count` 取 `ep_size.max(eps.len() as u32)`；`index_show` 若为空但 `ep_count > 0` 则兜底 `format!("共{ep_count}集")`；
   - 过滤 `season_id == 0`；`has_more = (page as u64) < num_pages && !items.is_empty()`。
2. **`resolve_short_link(raw_url: &str)`（零 SSRF 红线）**：
   - **入口校验函数 `validate_short_link_entry(url: &Url)`**：
     - 协议仅允许 `http` / `https`；
     - 禁止 `username` / `password`（拒绝 `https://b23.tv@evil.com`）；
     - 端口仅允许默认端口（`None` / `80` / `443`）；
     - 禁止 IP 字面量（`Host::Ipv4` / `Host::Ipv6`）；
     - 初始 host（转小写去末尾 `.`）**严格匹配** `matches!(host, "b23.tv" | "www.b23.tv" | "bili2233.cn")`（拒绝 `b23.tv.evil.com`、`evilb23.tv`、`127.0.0.1`、`localhost`）。
   - **每跳目标校验 `validate_hop_url(url: &Url)`**：
     - 同上禁止 userinfo、IP 字面量、非标准端口、非 `http`/`https`；
     - 允许 host：`b23.tv`、`www.b23.tv`、`bili2233.cn`、`bilibili.com` 或严格 `host.ends_with(".bilibili.com")`（覆盖 `www`/`m`/`live`/`space.bilibili.com`）。
   - **手动重定向循环（最多 3 跳）**：
     - 在 `BilibiliClient` 中持有独立 `redirect_client`（`reqwest::redirect::Policy::none()`、单跳 `timeout(Duration::from_secs(5))`、无 Cookie 泄漏风险）；
     - 每跳先 `HEAD`，若状态为 `405` / `403` / `501` 回退发 `GET`（仅读取状态码与 `Location` header，**绝不读取大响应体**！）；
     - 收到 `301 | 302 | 303 | 307 | 308` 与 `Location` 时，用 `current.join(location)` 解析绝对 URL，立即执行 `validate_hop_url(&next)`（失败即报错拒绝），进入下一跳；超过 3 跳仍为重定向则报 `InvalidRequest("短链重定向次数过多")`。
   - **目标解析与追踪参数清洗（`classify_bilibili_url(&final_url)`）**：
     - 仅保留白名单 query 参数 `p`（正整数）与 `t`（支持秒数 / `1m23s`），剥离 `vd_source`/`spm_id_from`/`share_source` 等追踪参数，构造干净 `resolved_url`；
     - 路径匹配：
       - `/video/(BV1[0-9A-Za-z]{9,11}|av[1-9]\d*)` → `targetKind: "video"`, `videoId`, `page`, `startSeconds`；
       - `/bangumi/play/ep([1-9]\d*)` → `targetKind: "pgc"`, `epId`, `startSeconds`；
       - `/bangumi/play/ss([1-9]\d*)` → `targetKind: "pgc"`, `seasonId`, `startSeconds`；
       - `live.bilibili.com/(?:h5/)?([1-9]\d*)` → `targetKind: "live"`, `roomId`；
       - `space.bilibili.com/([1-9]\d*)` → `targetKind: "space"`, `mid`；
       - 其余（如 `/cheese/play/`、活动页、专栏）→ `targetKind: "unsupported"`。
3. **Host RPC（`native/host/src/host.rs`）**：
   - `"search.pgc"`：`{ keyword, searchType: "media_bangumi" | "media_ft", page?: number }` → 所有 `cover_url` 经 `self.proxy_image` 代理返回 `coverResourceId`；
   - `"link.resolveShort"`：`{ url: string }` → 返回 `ResolvedShortLink`（SSRF 校验失败映射 `INVALID_REQUEST`）。

### 1.3 前端搜索 4 Tab 与 `b23.tv` 接入
- `SEARCH_TABS`：`视频 (video)` | `番剧 (bangumi)` | `影视 (ft)` | `UP 主 (user)`（`320px` 下紧凑单行零溢出）；
- `stores/catalog.ts` 为 `bangumi` 和 `ft` 各自维护独立 bucket（`items`, `page`, `total`, `hasMore`, `status`, `keyword`, `errorCode`），切换 Tab 零游标污染；
- `SearchPageView.vue` 的 `showSuggestions` 增加 `&& !props.model.shortLink`，**确保 `b23.tv` 快捷直达条绝不被 `.suggest-panel` 遮挡**；
- `CommandPalette.vue` & `commandRegistry.ts`：
  - 输入含 `b23.tv/...` / `bili2233.cn/...` 时在顶部生成 `jump:bilibili-short-link` 项；执行后在面板内显示轻 loading（不先闪关弹窗），成功后关闭并跳转，失败/`unsupported` 在面板内展示清晰错误提示。

---

## 二、Pillar 2：「追番 / 追剧」真实云端清单

### 2.1 Rust 模型与接口（`native/core`, `native/host`）

```rust
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PgcFollowItem {
    pub season_id: u64,
    #[serde(default)]
    pub media_id: u64,
    pub title: String,
    pub cover_url: String,
    #[serde(default)]
    pub season_type: u32,
    #[serde(default)]
    pub season_type_name: String,  // "番剧" / "国创" / "纪录片" / "电影" 等
    #[serde(default)]
    pub areas: Vec<String>,        // 从 areas[].name 提取
    #[serde(default)]
    pub badge: Option<String>,
    #[serde(default)]
    pub is_finish: bool,           // is_finish == 1
    #[serde(default)]
    pub total_count: i64,
    #[serde(default)]
    pub index_show: String,        // new_ep.index_show（如 "更新至第284话"）
    #[serde(default)]
    pub progress: String,          // 如 "看到第3话 05:12"（未看为空）
    #[serde(default)]
    pub first_ep_id: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PgcFollowPage {
    pub follow_type: u8,           // 1 = 追番, 2 = 追剧
    pub items: Vec<PgcFollowItem>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
    pub has_more: bool,
}
```

- `BilibiliClient::pgc_follow_list(vmid: &str, follow_type: u8, page: u32, page_size: u32)`：
  - `follow_type` 仅允许 `1`（追番）或 `2`（追剧）；`page = page.max(1)`，`page_size = page_size.clamp(1, 30)`；
  - 请求 `GET /x/space/bangumi/follow/list?vmid={mid}&type={follow_type}&pn={page}&ps={page_size}`（`Referer: https://space.bilibili.com/{mid}/bangumi`）；
  - `has_more = (page as u64) * (page_size as u64) < total && !items.is_empty()`。
- Host RPC `"pgc.followList"`：`{ followType?: 1 | 2, page?: number, pageSize?: number }`：
  - 通过现有 `self.resolve_cloud_mid(payload).await?` 获取当前登录用户 `mid`（未登录返回 `AUTH_REQUIRED`）；
  - 所有 `cover_url` 经 `self.proxy_image` 代理为 `coverResourceId`。

### 2.2 前端跨页同步与 Tab 架构
- `apps/web/src/stores/pgcFollow.ts`（100% 纯 Pinia Store）：
  - 独立 `buckets: { 1: PgcFollowBucket, 2: PgcFollowBucket }` + `stale: boolean`；
  - `markStale()`：供观看页 `VideoInteractBar.vue` 在 `services.pgc.follow(...)` 成功后调用！
  - `removeSeasonOptimistic(followType, seasonId)` & `restoreSeason(followType, snapshot)`：支持在清单页卡片上直接取消追番/追剧，失败原子回滚。
- `apps/web/src/pages/favorites/index.vue`：
  - `FAVORITES_TABS` 升级为 4 项（紧凑文案守住 `320px` 单行零溢流）：
    1. `local` → `本地收藏`
    2. `cloud` → **`B 站收藏`**（由原「B 站收藏夹」精简 1 字）
    3. `watch-later` → `稍后再看`
    4. `pgc-follow` → **`追番追剧`**（支持 `/favorites?tab=pgc-follow`）
  - 激活时若 `pgcFollowStore.stale === true` 自动刷新当前子分类；
- 点击剧集卡片跳转 **`/video/ss${item.seasonId}`**（自动复用 Sprint 15 `last_ep_id` 续播）。

---

## 三、Pillar 3：动态真实评论区抽屉与 64-bit `oidStr` + Top-Layer 根治

### 3.1 Rust 动态评论标识与 5 个评论接口参数化（`native/core`, `native/host`）

1. **`RawDynamicItem` & `DynamicFeedItem` 扩展**：
   - `RawDynamicItem` 新增：
     ```rust
     #[serde(default)]
     basic: Option<RawDynamicBasic>,
     ```
     ```rust
     #[derive(Default, Deserialize)]
     struct RawDynamicBasic {
         #[serde(default, deserialize_with = "deserialize_string_or_u64")]
         comment_id_str: String,
         #[serde(default, deserialize_with = "deserialize_u64_lenient")]
         comment_type: u64,
     }
     ```
   - `DynamicFeedItem` 新增：
     ```rust
     #[serde(default)]
     pub comment_id_str: Option<String>, // 18-19 位雪花 ID 字符串，绝不丢精度！
     #[serde(default)]
     pub comment_type: Option<u32>,      // 1=视频, 11=图文/相簿, 17=动态/转发/纯文字
     ```
   - `map_rich_dynamic_item` 提取规则：
     - 若 `basic.comment_id_str` 非空且 `basic.comment_type > 0` → 直接采用；
     - 兜底：若 `kind == "forward" || kind == "word"` 且 `basic` 缺失但 `id_str` 为纯数字 → `comment_id_str = Some(id_str)`, `comment_type = Some(17)`；若 `kind == "av"` 且 `video.aid` 存在 → `comment_id_str = Some(aid.to_string())`, `comment_type = Some(1)`。
2. **全部 5 个评论接口支持 `reply_type: u32`（默认 `1` 100% 向后兼容）**：
   - `bilibili.rs`：`comments_main_typed(oid: u64, reply_type: u32, ...)`, `comments_replies_typed(oid: u64, reply_type: u32, ...)`, `post_comment_typed(oid: u64, reply_type: u32, ...)`, `like_comment_typed(oid: u64, reply_type: u32, ...)`, `delete_comment_typed(oid: u64, reply_type: u32, ...)`（原 5 个无 `_typed` 方法直接委托传 `1`，零破坏性！）。
   - `host.rs` 新增 `resolve_comment_target(&self, payload: &Value) -> Result<(u64, u32), HostError>`：
     - `reply_type`: 读取 `payload["replyType"]`（默认 `1`，合法范围 `1..=64`）；
     - `oid`: **优先读取 `payload["oidStr"]`（严格十进制字符串 `str::parse::<u64>()`，支持完整 64-bit 19 位雪花 ID！）** → 其次 `payload["oid"]`（字符串或 `u64`）→ 若 `reply_type == 1` 回退至既有 `self.resolve_aid(payload).await?`；
     - 响应 JSON 在保留 `"aid"` 字段兼容旧调用的同时，新增 **`"oidStr": oid.to_string()`** 与 **`"replyType": reply_type`**！

### 3.2 前端 64-bit 隔离、`ImageGalleryLightbox` Top-Layer 根治与抽屉交互

1. **`ImageGalleryLightbox.vue` 升级 `<dialog showModal()>`（Top-Layer 根治）**：
   - 将根元素从 `<div v-if="isVisible" class="gallery-lightbox">` 改为 `<dialog v-if="isVisible" ref="dialogRef" class="gallery-lightbox" ...>`；
   - 在 `watch(isVisible)` + `nextTick` 中安全打开：
     ```ts
     const el = dialogRef.value
     if (el && !el.open) {
       if (typeof el.showModal === 'function') el.showModal()
       else el.setAttribute('open', '')
     }
     ```
   - 监听 `@cancel.prevent="requestClose(true)"`（原生 `Esc` 先关 Lightbox，**不关闭底层 `UiDrawer`**！）；
   - CSS：`dialog.gallery-lightbox[open] { position: fixed; inset: 0; width: 100vw; height: 100dvh; max-width: none; max-height: none; margin: 0; padding: 0; border: 0; display: grid; grid-template-rows: auto minmax(0, 1fr); background: rgba(8, 9, 12, 0.92); color: #F2F3F5; overscroll-behavior: contain; }` 与 `dialog.gallery-lightbox::backdrop { background: transparent; }`。
   - **效果**：在 `UiDrawer`（`<dialog showModal()>`）内点开评论多图 Lightbox 时，Lightbox 位于浏览器 Top-Layer **更上层**，100% 全视口无裁切、点击/滑动/缩放/Esc 均完美工作！
2. **动态卡片评论点击分流（`DynamicFeedCard.vue`）**：
   - **`kind === 'av'` 且 `commentType === 1` 且 `item.video?.videoId`**：保持直达 `/video/${bvid}?tab=comments`；
   - **其他一切含有效 `commentIdStr` 与 `commentType` 的动态**（含 `draw` (`type=11`)、`word` (`type=17`)、以及 **`forward` (`type=17` 即使转发的是视频！)**）：点击底栏评论按钮触发 `emit('openDynamicComments', item)` 打开该动态自身的真实评论抽屉！转发块内部的视频附件点击仍正常进入原视频页。
3. **`CommentSection.vue` & `stores/comments.ts`**：
   - 新增 props：`oid?: string | null`、`replyType?: number`（默认 `1`）、`forceShow?: boolean`（默认 `false`）、`hideHeading?: boolean`（默认 `false`）；
   - 缓存键规则：`const cacheKey = computed(() => (props.replyType && props.replyType !== 1 && props.oid ? `dyn:${props.replyType}:${props.oid}` : props.videoId))`（复用既有 20-key LRU！）；
   - 所有 5 个 `services.comments.*` 请求在 `props.oid` 存在时直传 `oidStr: props.oid, replyType: props.replyType ?? 1`（绝不做 `Number(props.oid)` 转换！）；
   - 发评成功触发 `emit('commentCountDelta', 1)`，删评成功触发 `emit('commentCountDelta', -1)`；点击用户头像/视频链接/去登录前触发 `emit('navigateAway')`；
   - `DynamicFeedList.vue` 内置唯一懒挂载 `<UiDrawer v-if="activeCommentItem" :title="drawerTitle" @close="closeCommentDrawer">`，传入 `hide-heading` + `force-show`，收到 `navigateAway` 先关抽屉再跳转，收到 `commentCountDelta` 向上同步刷新对应动态的 `commentCount`！

---

## 四、并行施工文件所有权切分表（ZERO File Overlap：`Web-1 ∩ Web-2 ∩ Web-3 = ∅`）

### Wave 1：Rust 全栈 + 契约 + 共享类型 & Transport（1 名 `kubuntu-rust-engineer`）

| 独占文件范围 | 核心交付物 |
| :--- | :--- |
| `native/core/src/domain/catalog.rs` | `SearchPgcItem`, `SearchPgcPage`, `ResolvedShortLink`, `PgcFollowItem`, `PgcFollowPage`, `DynamicFeedItem.{comment_id_str,comment_type}`, `CommentsPage.{oid_str,reply_type}` |
| `native/core/src/infrastructure/bilibili.rs` | `search_pgc`（含 `v_voucher` 回退 + HTML 清洗解码）、`resolve_short_link`（SSRF 严格白名单 + `Policy::none()` ≤3 跳）、`pgc_follow_list`、`RawDynamicBasic`、`comments_*_typed(oid, reply_type)` |
| `native/core/tests/bilibili_adapter.rs` | PGC 搜索 HTML 清洗 & `v_voucher` 回退测试、`b23.tv` SSRF 全矩阵拒绝测试、追番清单解析测试、19 位雪花 `u64` + `type=17` 评论测试 |
| `native/host/src/source.rs` | `SourceAdapter` 扩展 `search_pgc`, `resolve_short_link`, `pgc_follow_list`, `comments_*_typed` |
| `native/host/src/fixture.rs` | 全套 `test-fixtures` 桩（番剧/影视搜索、`b23.tv` 解析、追番/追剧清单、19 位 `comment_id_str` 动态评论） |
| `native/host/src/host.rs` | RPC `search.pgc`, `link.resolveShort`, `pgc.followList`, `resolve_comment_target(oidStr, replyType)`, `dynamic_item_dto` 新增字段，全部封面 `proxy_image` |
| `native/host/tests/sprint16_rpc.rs`（新建） | 全套 Sprint 16 RPC 集成测试（含 19 位 `oidStr` 零精度损失与 SSRF 拒绝） |
| `packages/contracts/src/app-methods.ts` | 新增 `search.pgc`, `link.resolveShort`, `pgc.followList` 契约及 `comments.*` `oidStr`/`replyType` 扩展 |
| `apps/web/src/types/app.ts` | `SearchTab` 扩至 4 值、`SearchPgcItem`, `SearchPgcPage`, `ResolvedShortLink` |
| `apps/web/src/types/pgcFollow.ts`（新建） | `PgcFollowType`, `PgcFollowItem`, `PgcFollowPage` |
| `apps/web/src/types/dynamic.ts` | `DynamicFeedItem.{commentIdStr?, commentType?}` |
| `apps/web/src/types/comments.ts` | `oidStr?: string`, `replyType?: number` |
| `apps/web/src/services/NativeServices.ts` | `catalog.searchPgc`, `link.resolveShort`, `pgc.followList`, `comments.*` 透传 `oidStr`/`replyType`, `mapDynamicItem` 透传新字段 |
| `apps/web/test-support/MockNativeTransport.ts` | 新增 `search.pgc`, `link.resolveShort`, `pgc.followList` 及动态 `type=11`/`17` 19 位大整数评论桩 |

> **Wave 1 完成后即解锁 Wave 2 三人完全并行！Wave 2 三人均严禁修改 Wave 1 独占文件。**

---

### Wave 2：3 名 `kubuntu-web-engineer` 100% 零重叠并行

#### Web-1（Pillar 1：搜索「番剧 / 影视」+ `b23.tv` + `CommandPalette` 统一收口）
- **独占文件**：
  - `apps/web/src/utils/bilibiliUrl.ts`（`extractBilibiliShortLink`, `buildResolvedLinkRoute`）
  - `apps/web/src/utils/__tests__/bilibiliUrl.spec.ts`
  - `apps/web/src/stores/catalog.ts`（独立 `bangumi` / `ft` 分页状态）
  - `apps/web/src/pages/search/types.ts`
  - `apps/web/src/pages/search/hooks/useSearchPage.ts`（4 Tab 懒加载 + `b23.tv` 解析状态机）
  - `apps/web/src/pages/search/components/SearchPgcCard.vue`（新建：3:4 竖版卡片，Design System v3.0 `Surface-1`，零 `v-html`）
  - `apps/web/src/pages/search/components/SearchPageView.vue`（4 Tab + `b23.tv` 直达条 + `!model.shortLink` 隐藏 `.suggest-panel`）
  - `apps/web/src/pages/search/index.vue`
  - `apps/web/src/components/command/commandRegistry.ts`（同时接入 `b23.tv` 短链直达 + 「前往追番追剧」`/favorites?tab=pgc-follow`，集中独占避免与 Web-2 冲突！）
  - `apps/web/src/components/command/CommandPalette.vue`（异步短链解析 loading & 内联错误提示）
  - `apps/web/src/pages/search/__tests__/searchPgcAndShortLink.spec.ts`（新建）
- **严禁触碰**：`pages/favorites/**`、`stores/pgcFollow.ts`、`VideoInteractBar.vue`、`components/dynamic/**`、`components/comments/**`、`ImageGalleryLightbox.vue`、`stores/comments.ts`、`pages/following/**`、`pages/space/**`。

#### Web-2（Pillar 2：「追番 / 追剧」云端清单 + 跨页同步）
- **独占文件**：
  - `apps/web/src/stores/pgcFollow.ts`（新建：纯 Pinia Store，`1`/`2` 双桶 + `markStale()` + 取消追番乐观回滚）
  - `apps/web/src/pages/favorites/types.ts`（`FavoritesTab` 新增 `'pgc-follow'`）
  - `apps/web/src/pages/favorites/hooks/usePgcFollowPage.ts`（新建：懒加载、下拉刷新、无限滚动、取消追番/追剧、`stale` 激活刷新）
  - `apps/web/src/pages/favorites/components/PgcFollowView.vue`（新建：`追番 | 追剧` 切换、3:4 海报卡片点击跳 `/video/ss<id>`、登录引导、320px 零溢流）
  - `apps/web/src/pages/favorites/index.vue`（新增第 4 Tab `追番追剧`，第 2 Tab 精简为 `B 站收藏`）
  - `apps/web/src/components/video/VideoInteractBar.vue`（追番/取消追番成功后调用 `pgcFollowStore.markStale()`）
  - `apps/web/src/pages/favorites/__tests__/pgcFollowPage.spec.ts`（新建）
- **严禁触碰**：`pages/search/**`、`components/command/**`、`utils/bilibiliUrl.ts`、`stores/catalog.ts`、`components/dynamic/**`、`components/comments/**`、`ImageGalleryLightbox.vue`、`stores/comments.ts`。

#### Web-3（Pillar 3：动态评论抽屉 + Top-Layer Lightbox 根治 + 64-bit `oidStr`）
- **独占文件**：
  - `apps/web/src/components/media/ImageGalleryLightbox.vue`（升级 `<dialog showModal()>` Top-Layer 根治，确保在 `UiDrawer` 之上 100% 全屏且 `Esc`/Back 优先关闭 Lightbox）
  - `apps/web/src/stores/comments.ts`（支持 `dyn:${replyType}:${oidStr}` 命名空间复用 20-key LRU）
  - `apps/web/src/components/comments/CommentSection.vue`（新增 `oid`/`replyType`/`forceShow`/`hideHeading`、`oidStr` 零截断透传、`commentCountDelta` & `navigateAway` 事件）
  - `apps/web/src/components/dynamic/DynamicFeedCard.vue`（所有非纯视频动态评论按钮可点、修复 `forward` 打开转发动态自身 `type=17` 评论抽屉）
  - `apps/web/src/components/dynamic/DynamicFeedList.vue`（唯一懒挂载 `<UiDrawer>` + `hide-heading` + `force-show` + 跳转前先关抽屉 + `commentCount` 实时联动）
  - `apps/web/src/pages/following/hooks/useFollowingPage.ts` & `apps/web/src/pages/following/components/FollowingPageView.vue`（透传 `@comment-count-delta` 更新卡片计数）
  - `apps/web/src/pages/space/hooks/useSpacePage.ts` & `apps/web/src/pages/space/components/SpacePageView.vue`（透传 `@comment-count-delta` 更新卡片计数）
  - `apps/web/src/components/dynamic/__tests__/dynamicCommentsDrawer.spec.ts`（新建：19 位雪花 ID 零精度丢失、`type=11`/`17`/forward/av 分流、`forceShow`、Lightbox 置于 `UiDrawer` Top-Layer 之上、发/删评计数联动）
- **严禁触碰**：`pages/search/**`、`pages/favorites/**`、`components/command/**`、`VideoInteractBar.vue`、`stores/catalog.ts`、`stores/pgcFollow.ts`、`utils/bilibiliUrl.ts`。

---

## 五、合并门禁清单

1. **Rust**：`cargo test --workspace` & `cargo test --workspace --features test-fixtures`（0 warnings，`#![forbid(unsafe_code)]`）；覆盖 SSRF 全矩阵拒绝、`v_voucher` 自动回退、19 位雪花 `u64` 零截断、`media_bangumi`/`media_ft` HTML 清洗、追番/追剧解析。
2. **Web 静态与单测**：`check:architecture`、`check:ui-rules`、`vue-tsc --noEmit`、`vitest run`（全部新增 + 既有测试 100% PASS）、`vite build`。
3. **视觉与性能硬门禁**：`tool/perf-audit.mjs` `EXIT_CODE: 0`（`rAF p99 <= 20ms`、`0` LongTasks）、`320px` 搜索 4 Tab 与收藏 4 Tab 零溢流、动态评论抽屉无重复标题且评论图 Lightbox 在 `UiDrawer` Top-Layer 之上 100% 可见可关闭。
