# MiaoBili Sprint 12 Technical Architecture Blueprint

- **Branch (when opened from `main`)**: `sprint/12-space-dynamics-messages-control`
- **Brand & Charter**: **MiaoBili** — 100% Pure Bilibili Cross-Platform Client (`product-principles.md` v2.1, Laws 1–6). ZERO karaoke / singing-practice / audio DSP code.
- **Target Scope**: Part A of `sprint-12-13-mega-prd.md` — (12.1) Complete UP Space (`投稿 | 合集/系列 | 动态`), (12.2) Full Rich Dynamic Feed (`AV / DRAW / FORWARD / WORD` + Lightbox + Like), (12.3) Law 5 Default-OFF Messages Inbox (`/messages`, `showMessagesNav: false`), (12.4) Danmaku 6-Axis Appearance (`preventOverlap`) + Local Content/UP/Keyword Blocklist (`content_blocklist_v1`).
- **Live Bilibili Probe Verification Date**: Verified on `kubuntu` against live `api.bilibili.com` & `message.bilibili.com`.

---

## 0. Critical Live API Discoveries (Zero Surprises for Dev 1)

1. **Space Dynamics Works Unauthenticated with Exact Referer/Origin**:
   - `GET https://api.bilibili.com/x/polymer/web-dynamic/v1/feed/space?host_mid={mid}&features=itemOpusStyle` returns **`-352`** if sent with generic `https://www.bilibili.com/` headers, but returns **`code: 0`** (even as guest with `ensure_buvid3()`) when sent with:
     - `Referer: https://space.bilibili.com/{mid}/dynamic`
     - `Origin: https://space.bilibili.com`
   - Supports optional `&offset={offset}` cursor for infinite scroll.
2. **System Notifications Lives on `message.bilibili.com`, NOT `api.bilibili.com`**:
   - `https://api.bilibili.com/x/sys-msg/query_user_notify` returns **HTTP 404**.
   - `https://message.bilibili.com/x/sys-msg/query_user_notify?page_size=20&build=0&mobi_app=web` returns **JSON `code: -101`** (live verified!).
   - `BilibiliClient` must add `message_origin: String` (default `"https://message.bilibili.com"`; in `with_origin(test_origin)` tests, route to `test_origin` so Wiremock/axum unit tests work seamlessly).
3. **Dual Dynamic Image Schema (`MAJOR_TYPE_OPUS` vs `MAJOR_TYPE_DRAW`)**:
   - With `features=itemOpusStyle`, Bilibili emits image/text dynamics under `modules.module_dynamic.major.type == "MAJOR_TYPE_OPUS"` (`major.opus.{title, summary.{text, rich_text_nodes}, pics[].{url, width, height}}`).
   - Legacy / non-opus items emit `major.type == "MAJOR_TYPE_DRAW"` (`major.draw.items[].{src, width, height}`).
   - Rust parser MUST extract text & images from **both** `major.opus` and `major.draw` + `module_dynamic.desc` (`{text, rich_text_nodes}`) so zero cards ever render blank!
4. **Space Seasons & Series (Live Verified Unauthenticated)**:
   - List: `GET /x/polymer/web-space/seasons_series_list?mid={mid}&page_num={pn}&page_size={ps}` → `data.items_lists.{page: {page_num, page_size, total}, seasons_list[], series_list[]}`.
     - `seasons_list[i].meta`: `{ season_id, mid, name, title, cover, description, total, ptime }`.
     - `series_list[i].meta`: `{ series_id, mid, name, description, total, mtime }` (no `cover` in meta — fall back to `archives[0].pic`!).
   - Season archives: `GET /x/polymer/web-space/seasons_archives_list?mid={mid}&season_id={id}&sort_reverse=false&page_num={pn}&page_size={ps}` → `data.{page, archives[]}` (`aid, bvid, title, pic, duration, pubdate, stat.{view, danmaku}`).
   - Series archives: `GET /x/series/archives?mid={mid}&series_id={id}&only_normal=true&sort=desc&pn={pn}&ps={ps}` → `data.{page, archives[]}`.
5. **Existing Fields Already Wired (Don't Duplicate!)**:
   - `SpaceProfile` (`native/core/src/domain/catalog.rs:166`) & `host.rs:1581` **already return** `followingCount` and `likeNum` — only `SpacePageView.vue` needs to render `粉丝 · 关注 · 获赞`!
   - `DanmakuPanel.vue` **already has** 5 of 6 axes (`opacity`, `area`, `fontSize`, `speed`, `blockTop/Bottom/Scroll`) — only `preventOverlap: boolean` (default `true`) needs to be added across `types/danmaku.ts`, `DanmakuPanel.vue`, `DanmakuOverlay.vue`, and `host.rs`!

---

## 1. Rust Core & Native Host Architecture (`native/core`, `native/host`)

### Invariants
- `#![forbid(unsafe_code)]` in `native/core`.
- All new DTO/domain structs use `#[serde(default)]` for backwards compatibility.
- **Every remote image URL** (dynamic author avatars, dynamic draw/opus photos, dynamic emotes, season covers, message sender avatars, message target covers) MUST be normalized (`//` → `https://`) and proxied through `NativeMediaGateway::proxy_image` in `native/host/src/host.rs` to eliminate Referer `403` on Android WebView & Electron.
- `test-fixtures` (`native/host/src/fixture.rs`) MUST implement every new `SourceAdapter` method with rich deterministic fixtures (seasons+series, all 4 dynamic types including deleted forward, all 4 message tabs + unread counts).

### 1.1 Domain Structs (`native/core/src/domain/catalog.rs`)

```rust
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceCollectionSummary {
    pub kind: String, // "season" | "series"
    pub id: u64,
    pub mid: String,
    pub title: String,
    pub cover_url: String,
    pub description: String,
    pub total: u64,
    pub updated_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpaceCollectionsPage {
    pub items: Vec<SpaceCollectionSummary>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
    pub has_more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpaceCollectionArchivesPage {
    pub kind: String,
    pub id: u64,
    pub title: String,
    pub items: Vec<VideoSummary>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
    pub has_more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DynamicImage {
    pub url: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DynamicFeedItem {
    pub id: String,
    /// "av" | "draw" | "forward" | "word"
    pub kind: String,
    pub author_mid: String,
    pub author_name: String,
    pub author_avatar_url: String,
    pub pub_ts: u64,
    pub pub_time_label: String,
    pub text: String,
    pub emotes: Vec<CommentEmote>,
    pub title: Option<String>,
    pub video: Option<VideoSummary>,
    pub images: Vec<DynamicImage>,
    pub forward_count: u64,
    pub comment_count: u64,
    pub like_count: u64,
    pub liked: bool,
    pub orig: Option<Box<DynamicOriginItem>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DynamicOriginItem {
    pub deleted: bool,
    pub deleted_reason: Option<String>,
    pub id: String,
    pub kind: String,
    pub author_mid: String,
    pub author_name: String,
    pub text: String,
    pub emotes: Vec<CommentEmote>,
    pub video: Option<VideoSummary>,
    pub images: Vec<DynamicImage>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DynamicFeedPage {
    pub items: Vec<DynamicFeedItem>,
    pub offset: String,
    pub has_more: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessagesUnread {
    pub reply: u64,
    pub at: u64,
    pub like: u64,
    pub system: u64,
    pub total: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageTarget {
    pub kind: String, // "video" | "dynamic" | "other"
    pub bvid: Option<String>,
    pub aid: Option<u64>,
    pub rpid: Option<u64>,
    pub root_rpid: Option<u64>,
    pub title: String,
    pub cover_url: Option<String>,
    pub uri: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageItem {
    pub id: u64,
    /// "reply" | "at" | "like" | "system"
    pub kind: String,
    pub actor_mid: Option<String>,
    pub actor_name: String,
    pub actor_avatar_url: Option<String>,
    pub extra_actors_count: u64, // for aggregated "like" items ("等 N 人赞了")
    pub title: Option<String>,   // system notify title
    pub content: String,
    pub source_excerpt: Option<String>, // original comment/post being replied to or liked
    pub time: u64,
    pub target: Option<MessageTarget>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessagesPage {
    pub items: Vec<MessageItem>,
    pub cursor_id: Option<u64>,
    pub cursor_time: Option<u64>,
    pub has_more: bool,
}
```

### 1.2 New & Upgraded Bilibili Endpoints (`native/core/src/infrastructure/bilibili.rs`)

| Rust Method | Bilibili HTTP Endpoint | Auth / Headers | Notes |
| :--- | :--- | :--- | :--- |
| `space_collections(mid, page, page_size)` | `GET /x/polymer/web-space/seasons_series_list?mid={mid}&page_num={page}&page_size={ps}` | Guest OK (`ensure_buvid3`) | Merges `seasons_list` (`kind="season"`) + `series_list` (`kind="series"`). Strips leading `"合集·"` prefix only if `meta.title` is non-empty (prefer `meta.title` when present, else `meta.name`). |
| `space_collection_archives(mid, kind, id, page, page_size)` | `season`: `GET /x/polymer/web-space/seasons_archives_list?mid={mid}&season_id={id}&sort_reverse=false&page_num={pn}&page_size={ps}`<br>`series`: `GET /x/series/archives?mid={mid}&series_id={id}&only_normal=true&sort=desc&pn={pn}&ps={ps}` | Guest OK (`ensure_buvid3`) | Maps `archives[]` → `VideoSummary` (sets `author_id = Some(mid)` if missing in archive JSON). |
| `space_dynamics(mid, offset)` | `GET /x/polymer/web-dynamic/v1/feed/space?host_mid={mid}&features=itemOpusStyle[&offset=...]` | Guest OK (`ensure_buvid3` + **`Referer: https://space.bilibili.com/{mid}/dynamic`** + **`Origin: https://space.bilibili.com`**) | Uses shared `map_rich_dynamic_item` parser. |
| `following_dynamic_feed(feed_type, offset, host_mid)` | `GET /x/polymer/web-dynamic/v1/feed/all?type={all\|video}&features=itemOpusStyle&page=1[&offset=...][&host_mid=...]` | Auth (`-101` when logged out) | When `feed_type == "draw"`, fetch `type=all` (or `type=all` + server-side filter `kind == "draw" \|\| kind == "word" \|\| (kind == "forward" && orig.kind != "av")`? Better: Bilibili `type` supports `all` and `video`; for `draw` filter to `kind == "draw" \|\| kind == "word"` while keeping `offset` & `has_more` intact, fetching up to 2 pages if a page yields 0 matches!). Preserves backwards-compatible `items` (legacy video summary shape if needed) OR returns unified `DynamicFeedItemDto[]` (see §2.1). |
| `dynamic_like(dynamic_id, like)` | `POST /x/dynamic/feed/operate/like?csrf={bili_jct}` JSON `{"dyn_id_str": id, "up": 1\|2}` | Auth + CSRF (`bili_jct`) | `up: 1` = like, `up: 2` = unlike. |
| `messages_unread()` | `GET /x/msgfeed/unread` | Auth (`-101`) | Maps `reply + at + like + sys_msg` → `total`. |
| `messages_reply(cursor_id, cursor_time)` | `GET /x/msgfeed/reply?build=0&mobi_app=web[&id=...&reply_time=...]` | Auth (`-101`) | Extracts `bvid`/`aid` from `item.uri` (`https://www.bilibili.com/video/BV...`) or `item.subject_id` (`business_id == 1` → video aid `av{subject_id}`!) + `item.source_id` (`rpid`) + `item.root_id`. |
| `messages_at(cursor_id, cursor_time)` | `GET /x/msgfeed/at?build=0&mobi_app=web[&id=...&at_time=...]` | Auth (`-101`) | Same target extractor (`business_id == 1` → video). |
| `messages_like(cursor_id, cursor_time)` | `GET /x/msgfeed/like?build=0&mobi_app=web[&id=...&like_time=...]` | Auth (`-101`) | Parses `total.items` + `latest.items` cleanly (deduped by `id`), extracts `users[0]` + `counts` (`extra_actors_count = counts.saturating_sub(1)`). |
| `messages_system(cursor)` | `GET {message_origin}/x/sys-msg/query_user_notify?page_size=20&build=0&mobi_app=web[&cursor=...]` | Auth (`-101`) | Parses `system_notify_list[]` (`id, title, content, time_at` / `cursor`). Strips/sanitizes Bilibili `#{text}{"url"}` markup to plain text safely (zero raw HTML). |

**Dynamic Target Video Navigation Helper (`extract_video_target`)**:
- For `messages.{reply, at, like}`, Bilibili's `item.business_id == 1` means a video comment/video target:
  - First look for `BV1[0-9A-Za-z]{9}` inside `item.uri` or `item.native_uri`.
  - Fallback: if `item.subject_id > 0` and `business_id == 1`, set `aid = Some(subject_id)` and `bvid = Some(format!("av{subject_id}"))` (Sprint 6 already taught `video.getDetail` to resolve `av\d+`!).

### 1.3 SQLite Persistence (`native/host/src/host.rs`)

1. **Law 5 Feature Switch**:
   - Add `("showMessagesNav", false)` to `SETTINGS_FEATURE_DEFAULTS` and `"showMessagesNav"` to `SETTINGS_EXTRA_KEYS`.
   - When `showMessagesNav` is absent in legacy SQLite rows, `settings_dto` emits `false` (default OFF).
2. **Danmaku 6-Axis Persistence**:
   - In `update_settings` & `settings_dto`, when `danmaku` is provided as a JSON object, sanitize & preserve all 9 fields including `preventOverlap` (bool, default `true`), clamping numeric ranges (`opacity: 0.2..=1.0`, `area: 0.25..=1.0`, `fontSize: 14.0..=28.0`, `speed: 0.6..=1.6`).
3. **Content Blocklist (`app_state` key `"content_blocklist_v1"`)**:
   - Offline-compatible, zero network calls, zero migration tables needed.
   - Caps: `MAX_BLOCKED_KEYWORDS = 200`, `MAX_BLOCKED_UPS = 200`, `MAX_KEYWORD_LEN = 80`.
   - **Rust ReDoS Guard (`validate_regex_pattern(pattern: &str)`)**:
     - Reject empty patterns or length > 80 chars.
     - When `isRegex == true`, reject backreferences (`\1`–`\9`), lookarounds (`(?=`, `(?!`, `(?<=`, `(?<!`), and nested quantifiers (`(+`, `(*`, `++`, `*+`, `+*`, `**`, `)+`, `)*`, `){`, `}+`, `}*`, `{n,m}` followed by `+`/`*`/`?`). Return `INVALID_REQUEST` (`validation`) with descriptive error.
   - RPCs:
     - `blocklist.get` → `{ keywords: BlockedKeywordRule[], ups: BlockedUpRule[] }`
     - `blocklist.addKeyword({ pattern, isRegex?: boolean })` → dedupes case-insensitively (`(pattern.toLowerCase(), isRegex)`), enforces 200 cap, saves to SQLite, returns updated `ContentBlocklist`.
     - `blocklist.removeKeyword({ id })` → removes by `id`, saves, returns updated `ContentBlocklist`.
     - `blocklist.addUp({ mid, name })` → dedupes by `mid`, enforces 200 cap, saves, returns updated `ContentBlocklist`.
     - `blocklist.removeUp({ mid })` → removes by `mid`, saves, returns updated `ContentBlocklist`.

---

## 2. Shared RPC Contracts (`packages/contracts/src/app-methods.ts`)

Add to `AppMethods`:

```ts
// 12.1 Space Collections & Dynamics
'space.collections': {
  request: { mid: string; page?: number; pageSize?: number }
  response: SpaceCollectionsPageDto
}
'space.collectionArchives': {
  request: { mid: string; kind: 'season' | 'series'; id: number; page?: number; pageSize?: number }
  response: SpaceCollectionArchivesPageDto
}
'space.dynamics': {
  request: { mid: string; offset?: string }
  response: DynamicFeedPageDto
}

// 12.2 Full Rich Dynamic Feed + Like
// Upgrade existing `following.feed`: adds optional `feedType?: 'all' | 'video' | 'draw'`
// and `dynamics: DynamicFeedItemDto[]` alongside legacy `items` (when `feedType === 'video'` or for AV items)
// so existing Sprint 4 tests stay 100% backwards-compatible!
'following.feed': {
  request: { offset?: string; hostMid?: string; feedType?: 'all' | 'video' | 'draw' }
  response: FollowingFeedPageDto // now includes `dynamics: DynamicFeedItemDto[]`
}
'dynamic.like': {
  request: { dynamicId: string; like: boolean }
  response: { dynamicId: string; liked: boolean }
}

// 12.3 Messages Inbox (Law 5 Default-OFF)
'messages.unread': {
  request: Record<string, never>
  response: MessagesUnreadDto
}
'messages.reply': {
  request: { cursorId?: number; cursorTime?: number }
  response: MessagesPageDto
}
'messages.at': {
  request: { cursorId?: number; cursorTime?: number }
  response: MessagesPageDto
}
'messages.like': {
  request: { cursorId?: number; cursorTime?: number }
  response: MessagesPageDto
}
'messages.system': {
  request: { cursor?: number }
  response: MessagesPageDto
}

// 12.4 Content Blocklist (SQLite offline)
'blocklist.get': {
  request: Record<string, never>
  response: ContentBlocklistDto
}
'blocklist.addKeyword': {
  request: { pattern: string; isRegex?: boolean }
  response: ContentBlocklistDto
}
'blocklist.removeKeyword': {
  request: { id: string }
  response: ContentBlocklistDto
}
'blocklist.addUp': {
  request: { mid: string; name: string }
  response: ContentBlocklistDto
}
'blocklist.removeUp': {
  request: { mid: string }
  response: ContentBlocklistDto
}
```

And add `showMessagesNav?: boolean` to `SettingsDto` / `SettingsUpdatePayload`.

---

## 3. Frontend Architecture (`apps/web`)

### Architecture Invariants
- Zero relative imports (`@/` / `@contracts/` only).
- Zero Store → Service/Contract imports (`stores/blocklist.ts`, `stores/messages.ts`, `stores/following.ts` remain 100% pure Pinia stores).
- Zero `v-html`, zero `box-sizing`, zero `backdrop-filter`.
- Reuse existing `usePullToRefresh` and `useInfiniteScroll` (strict `onActivated` / `onDeactivated` lifecycle, zero manual `加载更多` / `换一换` buttons).

### 3.1 Reusable Shared Components (Zero Duplication!)

1. **`apps/web/src/components/media/ImageGalleryLightbox.vue`** (Extracted from Sprint 9 `CommentSection.vue` Lightbox):
   - Props: `images: string[]`, `initialIndex: number`, `open: boolean`.
   - Emits: `close`.
   - Features preserved 1:1 from Sprint 9: `1 / N` counter, `2×` zoom toggle (`ZoomIn`/`ZoomOut` + `dblclick`), touch horizontal swipe (`>= 48px`, disabled when zoomed, `28px` Android edge guard), capture-phase `ArrowLeft/ArrowRight/Escape` keyboard isolation, `registerBackHandler`, `0` nav arrows on single-image, `0` `backdrop-filter`, focus restoration on close.
   - Used by **BOTH** `CommentSection.vue` AND `DynamicFeedList.vue`!

2. **`apps/web/src/components/dynamic/DynamicFeedCard.vue` & `DynamicFeedList.vue`**:
   - Shared cleanly between `/following` (12.2) AND `/space/:mid` `动态` tab (12.1)!
   - Renders all 4 Bilibili dynamic types in A · Pure White (`#ffffff` / `#141414`) frameless `1px` hairline layout:
     - **`av`**: Pure 16:9 `<MediaCover>` (zero cover badges/overlays, triggers shared-element cover morph to `/video/:bvid`), title, duration & play/danmaku dot-meta, optional dynamic caption.
     - **`draw`**: Plain monochrome text via `parseCommentRichText` (supports proxied Bilibili emotes with `@error` fallback, `BV`/`av` in-app links, `@mentions`, safe `https://` links — 0 `v-html`) + responsive image grid (`1` image `max-width: 24rem` aspect-preserving, `2–4` images `2`-col square grid, `5–9` images `3`-col square grid). Clicking any image opens `ImageGalleryLightbox` at that exact index!
     - **`forward`**: Repost text above + `border-left: 2px solid var(--line); padding-left: 0.85rem;` indented origin block (clickable to original video or original UP space; renders quiet `原动态已失效` when `orig.deleted === true`). Zero boxed cards inside cards!
     - **`word`**: Clean typographic text + quiet footer stats (`转发 · 评论 · 点赞`).
   - Optimistic Like button (`ThumbsUp` + count): immediately toggles `liked` & `likeCount`, calls `services.dynamic.like(id, next)`, rolls back on error (or prompts login on `-101`).
   - Pull-to-Refresh + Infinite Scroll wired cleanly via `usePullToRefresh` + `useInfiniteScroll`.

### 3.2 Complete UP Space (`/space/:mid` — 12.1)
- **Header Stats**: Render single quiet dot-separated line using already-fetched `profile` fields:
  `粉丝 {{ formatCount(profile.fans) }} · 关注 {{ formatCount(profile.followingCount) }} · 获赞 {{ formatCount(profile.likeNum) }}` (0 colorful badges).
- **Frameless Underline Tabs (`投稿 | 合集/系列 | 动态`)**:
  - Active tab defaults to `videos` (`投稿`).
  - **Strict Lazy Loading**:
    - `collections` (`合集/系列`) calls `services.space.collections({ mid })` ONLY on first click of `合集/系列` for that `mid`.
    - `dynamics` (`动态`) calls `services.space.dynamics({ mid })` ONLY on first click of `动态` for that `mid`.
    - Reset all 3 tab states & request-version tokens cleanly when `props.mid` changes!
  - **Collection Drill-Down**:
    - Clicking a collection card loads `services.space.collectionArchives({ mid, kind, id })` in-place with a clean `← 返回合集列表` header, **`播放全部`** (replaces queue with all loaded episodes & starts playing ep 1 via `router.push`), **`加入队列`** (appends all episodes to `queueStore`), and infinite-scroll episode list.
  - **Blocked UP Banner**: If `blocklistStore.isUpBlocked(profile.mid)` is true, show a quiet hairline notice `已屏蔽此 UP 主（推荐/搜索中将隐藏其内容）` with `取消屏蔽` button.

### 3.3 Full Rich Dynamic Feed (`/following` — 12.2)
- Keep existing horizontal UP avatar strip (`following.portal`) at top.
- Below UP strip, add frameless underline filter tabs: **`全部`** (`'all'`) \| **`视频`** (`'video'`) \| **`图文`** (`'draw'`).
  - Switching filter resets `offset`, increments `feedToken` (race-condition guard!), and fetches `services.following.feed({ feedType, hostMid })`.
  - When `feedType === 'video'`, keep crisp video grid or unified feed view; when `all` or `draw`, render `DynamicFeedList` (single-column centered editorial stream `max-width: 44rem` on Desktop/Pad, full-width hairline rows on Phone).
  - Pull-to-Refresh + Infinite Scroll throughout (0 `加载更多` buttons).

### 3.4 Messages Inbox (`/messages` — 12.3, Law 5 Default-OFF)
- **Route**: `{ path: '/messages', name: 'messages', component: () => import('@/pages/messages/index.vue'), meta: { motionOrder: 3.5 } }` in `apps/web/src/app/router/index.ts`.
- **Law 5 Strict Gating**:
  - `settingsStore.showMessagesNav` defaults to `false`.
  - In `AppShell.vue`:
    - When `showMessagesNav === false`: **0 DOM** for bell button/dot on Desktop, Pad, and Phone!
    - When `showMessagesNav === true`: show monochrome `<Bell>` icon button next to Settings in topbar (and Phone topbar right — never bloating the 4–5 item Phone bottom tab bar!), with a quiet `5px` monochrome dot when `messagesStore.unread.total > 0`.
  - **Zero Background Polling When OFF**:
    - In `useAppBootstrap.ts` / `App.vue`: fetch `services.messages.unread()` **ONLY** when `settingsStore.showMessagesNav && authStore.status === 'authenticated'` (on launch / login / tab visibility regain with `>= 60s` throttle). When `showMessagesNav === false`, **0** calls to `messages.unread` EVER!
    - Entering `/messages` clears unread dot optimistically (`messagesStore.clearUnread()`).
  - **`Ctrl+K` Command Palette**: Add `打开消息中心` quick jump regardless of `showMessagesNav` state.
- **4 Lazy Frameless Tabs (`回复我的 | @我的 | 收到的赞 | 系统通知`)**:
  - Default active tab: `reply`. Other 3 tabs lazy-load on first click.
  - Pull-to-Refresh + Infinite Scroll per tab.
  - Unauthenticated state: clean empty view `登录后查看 B 站回复、@ 与点赞通知` + `去登录`.
  - **Target Navigation**: Clicking a `reply`/`at`/`like` item whose `target.bvid` is set navigates to `/video/${bvid}` with query `{ tab: 'comments', ...(target.rpid ? { rpid: String(target.rpid) } : {}) }`, and `VideoDetailView.vue` activates the `评论` tab & scrolls smoothly to the comment section!

### 3.5 Danmaku 6-Axis & Global Content Blocklist (12.4)
1. **Danmaku `preventOverlap` (`DanmakuSettings`, `DanmakuPanel.vue`, `DanmakuOverlay.vue`)**:
   - Add `preventOverlap: boolean` (default `true`) to `DanmakuSettings` & `DEFAULT_DANMAKU_SETTINGS`.
   - `DanmakuPanel.vue`: add `<label class="toggle-row"><span>防重叠</span><UiSwitch ... /></label>` inside `.block-list`.
   - `DanmakuOverlay.vue`:
     - When `props.settings.preventOverlap` is `true`: `pickScrollLane` ONLY returns a lane with BOTH `clearance >= HORIZONTAL_GAP_PX` AND `travelIncoming <= cssWidth - HORIZONTAL_GAP_PX`; if none found, returns `-1` (unless `force` for `isSelf`). `pickFixedLane` returns `-1` if all lanes occupied (unless `force`).
     - When `props.settings.preventOverlap` is `false`: `pickScrollLane` picks `bestLane >= 0 ? bestLane : 0` (allows dense overlap instead of dropping bullets), and `pickFixedLane` picks the lane with earliest remaining expiry (or `0`).
     - All 6 controls persist immediately via `settings.update({ danmaku })` to SQLite!
2. **Pure Blocklist Matcher (`apps/web/src/utils/blocklist.ts`) & Store (`apps/web/src/stores/blocklist.ts`)**:
   - `validateBlocklistPattern(pattern: string, isRegex: boolean): { ok: true } | { ok: false; reason: string }` (mirrors Rust ReDoS guard — length `<= 80`, no backreferences, no lookarounds, no nested quantifiers, valid `new RegExp(pattern, 'i')`).
   - `compileBlocklist(state: ContentBlocklist)` returns pre-compiled `{ upMidSet: Set<string>, substrings: string[], regexes: RegExp[] }` (rebuilt ONLY on rule add/remove, never inside render loops!).
   - `stores/blocklist.ts` exposes pure getters:
     - `isUpBlocked(mid?: string | null): boolean`
     - `isTextBlocked(text?: string | null): boolean`
     - `isVideoBlocked(video: { title?: string; authorId?: string | null }): boolean`
     - `isCommentBlocked(comment: { message?: string; mid?: string | null }): boolean`
     - `isDanmakuBlocked(item: { text: string; isSelf?: boolean }): boolean` (`isSelf` NEVER blocked!)
   - Hydrated once at app bootstrap (`services.blocklist.get()`) alongside settings.
3. **Silent Filtering Integration (Zero Blank Holes!)**:
   - `HomePage` (`useHomePage.ts`): filter displayed `items` via `!blocklistStore.isVideoBlocked(item)`.
   - `VideoDetailView` (`related` computed): filter `props.related` via `!blocklistStore.isVideoBlocked(item)`.
   - `SearchPage` (`useSearchPage.ts`): filter `items` (videos) via `!blocklistStore.isVideoBlocked(item)` and `users` via `!blocklistStore.isUpBlocked(u.mid)`.
   - `Danmaku` (`useWebPlayerPage.ts`): filter `danmakuItems` passed to `<DanmakuOverlay>` via `!blocklistStore.isDanmakuBlocked(d)`.
   - `Comments` (`CommentSection.vue`): filter top-level comments AND sub-replies via `!blocklistStore.isCommentBlocked(c)`.
4. **Settings `屏蔽管理` (`apps/web/src/pages/settings/components/BlocklistSettingsSection.vue` mounted in `SettingsPageView.vue`)**:
   - Collapsible `UiAccordion` section (`屏蔽管理 · 共 N 条规则`):
     - Tab/sub-header: `关键词屏蔽 (N/200)` + input + `正则` toggle (`UiSwitch`) + `添加` button + quiet inline removable list.
     - `UP 主屏蔽 (N/200)` + quiet list showing UP name + `UID` + `移除` button.
5. **`VideoTileContextMenu.vue` (`屏蔽此 UP 主` + 5s Undo Toast)**:
   - When `target.authorId` is non-empty, render menuitem `屏蔽此 UP 主` (or `取消屏蔽此 UP 主` if already blocked).
   - Clicking adds UP via `services.blocklist.addUp({ mid, name })`, syncs `blocklistStore`, closes menu, and shows a 5-second toast with an **`撤回`** action button (`tileMenu.showToast('已屏蔽 UP 主「...」', { undoAction })`) so accidental taps undo in 1 click!

---

## 4. 100% Disjoint 4-Engineer Parallel File Ownership

Execute in **2 clean waves** (zero merge conflicts!):

### Wave 1 (100% Disjoint — Run in Parallel!)
- **Dev 1 (`kubuntu-rust-engineer`) — Rust Backend + Fixtures + RPC Tests**:
  - `native/core/src/domain/catalog.rs`
  - `native/core/src/infrastructure/bilibili.rs`
  - `native/core/tests/bilibili_adapter.rs`
  - `native/host/src/source.rs`
  - `native/host/src/fixture.rs`
  - `native/host/src/host.rs`
  - `native/host/tests/sprint12_rpc.rs` (new)
- **Dev 2 (`kubuntu-web-engineer`) — Contracts, Services, Mocks, Pure Stores & Shared Primitives**:
  - `packages/contracts/src/app-methods.ts`
  - `apps/web/src/types/danmaku.ts`
  - `apps/web/src/types/dynamic.ts` (new)
  - `apps/web/src/types/messages.ts` (new)
  - `apps/web/src/types/blocklist.ts` (new)
  - `apps/web/src/types/app.ts` (add `SpaceCollectionSummary`, `SpaceCollectionsPage`, `SpaceCollectionArchivesPage`, `showMessagesNav`)
  - `apps/web/src/utils/blocklist.ts` (new) + `apps/web/src/utils/__tests__/blocklist.spec.ts` (new)
  - `apps/web/src/stores/blocklist.ts` (new)
  - `apps/web/src/stores/messages.ts` (new)
  - `apps/web/src/stores/settings.ts` (add `showMessagesNav: false` + `danmaku.preventOverlap: true`)
  - `apps/web/src/stores/tileMenu.ts` (add optional `actionLabel` / `onAction` for 5s Undo Toast)
  - `apps/web/src/services/NativeServices.ts` (add `space.collections/collectionArchives/dynamics`, upgraded `following.feed`, `dynamic.like`, `messages.*`, `blocklist.*`)
  - `apps/web/test-support/MockNativeTransport.ts`
  - `apps/web/src/components/media/ImageGalleryLightbox.vue` (new — extracted from Sprint 9 Lightbox)
  - `apps/web/src/components/dynamic/DynamicFeedCard.vue` (new)
  - `apps/web/src/components/dynamic/DynamicFeedList.vue` (new)

### Wave 2 (100% Disjoint — Start right after Dev 2 finishes!)
- **Dev 3A (`kubuntu-web-engineer`) — Complete UP Space + Rich Following Feed + Messages Inbox + Router/Shell/Bootstrap**:
  - `apps/web/src/app/router/index.ts` (add `/messages`)
  - `apps/web/src/app/bootstrap/useAppBootstrap.ts` (hydrate `blocklistStore`; conditional `messages.unread` ONLY when `showMessagesNav && authenticated`)
  - `apps/web/src/components/app-shell/AppShell.vue` (Law 5 gated bell icon + 5px dot)
  - `apps/web/src/components/app-shell/CommandPalette.vue` (add `打开消息中心`)
  - `apps/web/src/App.vue` (pass `unreadMessagesCount` to `AppShell`, clear/refresh unread on auth/switch change with 60s throttle)
  - `apps/web/src/pages/space/**` (lazy 3-tab `投稿 | 合集/系列 | 动态`, quiet `粉丝 · 关注 · 获赞` stats, collection drill-down + `播放全部` + `加入队列`, blocked-UP banner)
  - `apps/web/src/pages/following/**` (`全部 | 视频 | 图文` underline tabs + `DynamicFeedList` + optimistic like)
  - `apps/web/src/pages/messages/**` (new — `index.vue`, `hooks/useMessagesPage.ts`, `components/MessagesPageView.vue`, `__tests__/messagesPage.spec.ts`)
- **Dev 3B (`kubuntu-web-engineer`) — Danmaku 6-Axis + Settings Blocklist + TileMenu Block UP + Full-Site Silent Filtering + Comment Lightbox Reuse**:
  - `apps/web/src/components/player/DanmakuPanel.vue` (`防重叠` switch)
  - `apps/web/src/components/player/DanmakuOverlay.vue` (`preventOverlap` lane enforcement)
  - `apps/web/src/pages/player/hooks/useWebPlayerPage.ts` (danmaku blocklist filter, exempt `isSelf`)
  - `apps/web/src/pages/settings/components/BlocklistSettingsSection.vue` (new)
  - `apps/web/src/pages/settings/components/SettingsPageView.vue` (add `showMessagesNav` switch in `界面精简` + mount `BlocklistSettingsSection`)
  - `apps/web/src/components/media/VideoTileContextMenu.vue` (`屏蔽此 UP 主` + 5s Undo Toast button)
  - `apps/web/src/components/comments/CommentSection.vue` (swap inline Lightbox → shared `ImageGalleryLightbox.vue` + blocklist filter on comments & sub-replies)
  - `apps/web/src/pages/home/hooks/useHomePage.ts` (silent blocklist filter on feed items)
  - `apps/web/src/pages/search/hooks/useSearchPage.ts` (silent blocklist filter on videos & UP results)
  - `apps/web/src/pages/video-detail/components/VideoDetailView.vue` (silent blocklist filter on `related` + support `?tab=comments` query from Messages Inbox)
  - `apps/web/src/pages/__tests__/blocklistAndDanmaku.spec.ts` (new)

---

## 5. Verification & Hard Gates Checklist

1. **Rust**: `cargo test --workspace` + `cargo test --workspace --features test-fixtures` (0 warnings, `#![forbid(unsafe_code)]`), live smoke tests for `space_collections`, `space_collection_archives`, and `space_dynamics` (with `space.bilibili.com` Referer/Origin!).
2. **Web Static Gates**: `npm run check:architecture`, `npm run check:ui-rules`, `vue-tsc --noEmit`, `vite build`.
3. **Unit & Integration Tests**:
   - `blocklist.spec.ts`: ReDoS rejection (nested quantifiers, lookarounds, backrefs, >80 chars), case-insensitive substring, 200-cap enforcement, instant reactive filtering.
   - `messagesPage.spec.ts`: Law 5 OFF (`showMessagesNav === false` → 0 bell DOM & 0 `messages.unread` RPCs), ON unread dot, 4 lazy tabs, click target → `/video/:bvid?tab=comments`, unauth prompt.
   - `spacePage.spec.ts` & `followingPage.spec.ts`: strict lazy loading of `合集/系列` & `动态`, `播放全部` replaces queue, all 4 dynamic types (`av`, `draw` + Lightbox open, `forward` + `原动态已失效`, `word`), optimistic dynamic like + rollback.
   - `blocklistAndDanmaku.spec.ts`: `preventOverlap` true vs false lane behavior, 6-axis SQLite persistence, `VideoTileContextMenu` `屏蔽此 UP 主` + 5s undo, silent filtering across Home/Search/Related/Danmaku/Comments (with `isSelf` danmaku exempt).
4. **Performance & Multi-Device (`320px–1440px`)**: `node tool/perf-audit.mjs` (`rAF p99 <= 20ms`, `0` LongTasks `> 50ms`, `0px` horizontal overflow, `>= 44px` phone touch targets, `0` console errors).
