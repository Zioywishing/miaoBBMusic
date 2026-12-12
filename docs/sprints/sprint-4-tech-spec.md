# MiaoMusic Sprint 4 Technical Blueprint (`sprint-4-tech-spec.md`)

- **Author**: Chief Architect (`studio-architect`)
- **Target Git Branch**: `sprint/4-social-watchlater-seasons` (branched from merged Sprint 3 `main`)
- **Aligned PRD**: `docs/sprints/sprint-4-prd.md` (v1.0)
- **Live Bilibili Verification**: Verified live `/x/web-interface/view` `ugc_season` schema on `kubuntu` (`BV1uPCvzzEGC`, `season_id: 9765160`) on 2026-12-12.

---

## 0. Codebase Invariants & Guardrails

1. **Rust Safety & Parity**:
   - `#![forbid(unsafe_code)]` in `native/core`.
   - Every new Bilibili serde struct uses `#[serde(default)]` and null-safe helpers (`deserialize_null_default`, `deserialize_u64_lenient`, `deserialize_string_or_u64`).
   - All authenticated endpoints map missing session / CSRF or Bilibili code `-101` → `BilibiliError::NotAuthenticated` → `AUTH_REQUIRED` (`userAction: "login"`).
   - Full parity across `BilibiliSource`, `FixtureSource` (`--features test-fixtures`), and `MockSource` (`wave1_rpc.rs`).
2. **Web Architecture & UI Gates**:
   - `check:architecture` (zero relative imports, zero direct Web I/O outside `hybrid/` & `playback/`, zero Store → Service/Hybrid/Contract imports).
   - `check:ui-rules` (ZERO `box-sizing` outside `packages/ui/src/styles.css`, ZERO `v-html`, ZERO H5 Fullscreen API, ZERO implementation jargon).
3. **Navigation Density & Zero-Overflow Guard (320px–1440px)**:
   - `AppShell.vue` topbar strictly holds 5 two-character nav links (`首页 | 动态 | 搜索 | 历史 | 收藏`), `white-space: nowrap`, responsive gap/font-size down to `320px` (`<= 350px`: `gap: .55rem; font-size: .75rem`), 0 wrap, 0 clip, 0 horizontal overflow.
   - Watch Later lives as the 3rd tab inside `FavoritesPage` (`本地收藏 | B 站收藏夹 | 稍后再看`) — no 6th topbar item!
   - Cloud History lives as the 2nd tab inside `HistoryPage` (`本地记录 | B 站云端历史`).
4. **Zero-DOM-Bloat & Zero-Leak Guard**:
   - `VideoTile` `⋯` menu uses a **global singleton** mounted ONCE in `App.vue` (`0` popover DOM nodes and `0` document listeners when closed).
   - Zero degradation to Vocal Separation 2.2.0, 10-band EQ, Persistent Mini-Player, CC Subtitles, Audio Focus Spectrum, or Sleep Timer!

---

## 1. Canonical RPC Contracts & Live-Verified Rust Designs

### 1.1 Canonical Method Map (With PRD Routing Aliases in `host.rs`)

| Canonical RPC Method | PRD Alias in `host.rs` | Auth Required | Upstream Bilibili Endpoint |
| :--- | :--- | :--- | :--- |
| `following.feed` | `feed.following` | Yes (`SESSDATA`) | `GET /x/polymer/web-dynamic/v1/feed/all?type=video` (+ `&offset=...`, `&host_mid=...`) |
| `following.portal` | `feed.followingUps` | Yes (`SESSDATA`) | `GET /x/polymer/web-dynamic/v1/portal` |
| `watchLater.list` | `toview.list` | Yes (`SESSDATA`) | `GET /x/v2/history/toview` |
| `watchLater.add` | `toview.add` | Yes (`bili_jct` CSRF) | `POST /x/v2/history/toview/add` (`bvid` or `aid`, `csrf`) |
| `watchLater.remove` | `toview.remove` | Yes (`bili_jct` CSRF) | `POST /x/v2/history/toview/del` (`aid`, `csrf`) |
| `watchLater.clearViewed` | `toview.clearWatched` | Yes (`bili_jct` CSRF) | `POST /x/v2/history/toview/del` (`viewed=true`, `csrf`) |
| `history.cloudList` | `history.cloud.list` | Yes (`SESSDATA`) | `GET /x/web-interface/history/cursor?business=archive&ps=20` (+ `&max=`, `&view_at=`) |
| `history.cloudRemove` | `history.cloud.remove` | Yes (`bili_jct` CSRF) | `POST /x/v2/history/delete` (`kid=archive_{aid}`, `csrf`) |
| `video.getDetail` *(extended)* | — | No | Existing `/x/web-interface/wbi/view` now parses `data.ugc_season` (0 extra API calls!) |
| `comments.delete` | — | Yes (`bili_jct` CSRF) | `POST /x/v2/reply/del` (`type=1`, `oid={aid}`, `rpid`, `csrf`) |

### 1.2 Upstream Parsing Details & Caught Edge Cases (Rust `native/core` + `native/host`)

#### A. Following Feed & Portal (`following.feed`, `following.portal`)
- `GET /x/polymer/web-dynamic/v1/feed/all?type=video&timezone_offset=-480` (+ `&offset={offset}` when non-empty, `&host_mid={hostMid}` when filtering by UP).
- Nested path per item:
  - `id_str` → `dynamicId`
  - `modules.module_author`: `mid`, `name`, `face` (normalize + `proxy_image`!), `pub_ts` (Unix secs), `pub_time` (e.g. `"2小时前"`).
  - `modules.module_dynamic.major.archive`: `bvid`, `aid`, `title`, `cover` (normalize + `proxy_image`!), `duration_text` (`"MM:SS"` → reuse `parse_duration_ms()`), `stat: { play, danmaku }`.
  - **CRITICAL EDGE CASE**: `archive.stat.play` and `archive.stat.danmaku` are formatted strings (`"1.2万"`, `"3.4亿"`, `"850"`, `"-"`). Add pure helper `parse_cn_count(raw: &str) -> u64` in `bilibili.rs` handling `"万"` (`* 10_000.0`) and `"亿"` (`* 100_000_000.0`)!
  - Skip dynamic cards without `major.archive` or empty `bvid`.
  - `data.offset: String`, `data.has_more: bool`.
- `GET /x/polymer/web-dynamic/v1/portal`:
  - `data.up_list: Vec<RawPortalUp>` (`deserialize_null_default`): `mid`, `uname`, `face` (`proxy_image`), `has_update: bool`.
- `NativeHost` calls `self.remember_summaries(...)` so subsequent Watch Later / Favorite actions already have cached `aid` and summary!

#### B. Watch Later (`watchLater.list`, `watchLater.add`, `watchLater.remove`, `watchLater.clearViewed`)
- `GET /x/v2/history/toview`:
  - `data`: `{ count: u64, list: Vec<RawToViewItem> (nullable!) }`.
  - **CRITICAL EDGE CASE — `progress == -1`**:
    - `progress < 0` (`-1`) means **fully watched** (`watched = true`, `progress_ms = duration_ms`, `progress_percent = 100`).
    - `progress == 0` means unwatched (`watched = false`, `progress_ms = 0`, `progress_percent = 0`).
    - `progress > 0`: `progress_ms = (progress as u64) * 1000`, `progress_percent = ((progress_ms * 100) / duration_ms.max(1)).min(100)`, `watched = progress_percent >= 95`.
  - `invalid = item.state < 0 || item.bvid.is_empty()`.
  - Proxy `pic` and `owner.face` via `proxy_image()`.
- `POST /x/v2/history/toview/add`: accepts `{ videoId?, bvid?, aid? }`; sends `bvid` (or `aid`) + `csrf`.
- `POST /x/v2/history/toview/del`:
  - Single remove: resolves `aid` via `self.resolve_aid(payload).await?` (so frontend can pass either `videoId` OR `aid`!) and sends `aid={aid}&csrf={csrf}`.
  - Clear viewed: sends `viewed=true&csrf={csrf}`.

#### C. Bilibili Cloud Watch History (`history.cloudList`, `history.cloudRemove`)
- `GET /x/web-interface/history/cursor?business=archive&ps={1..=30}` (+ `&max={max}&view_at={viewAt}` when provided).
- Each item in `data.list`:
  - `title`, `cover` (`proxy_image`!), `author_name`, `author_mid`, `duration` (secs → `duration_ms`), `progress: i64` (**`-1` = finished!**), `view_at` (Unix secs → `watchedAt`), `history: { oid (aid!), bvid, cid, page, business }`.
  - Filter `history.business == "archive"` & `!bvid.is_empty()`.
  - Cursor response: `{ max: u64, viewAt: u64, hasMore: bool }`.
- `POST /x/v2/history/delete`: resolves `aid` via `resolve_aid`, posts `kid=archive_{aid}&csrf={csrf}`.

#### D. Live-Verified `ugc_season` Parsing on `video.getDetail` (0 Extra Requests!)
Probed live on `BV1uPCvzzEGC` (`season_id: 9765160`):
```text
data.ugc_season:
  id: u64, title: String, cover: String (https://archive.biliimg.com/...),
  mid: u64, intro: String, ep_count: u64,
  sections[]:
    id: u64, title: String,
    episodes[]:
      id: u64, aid: u64, cid: u64, bvid: String, title: String,
      arc: { pic: "http://i2.hdslb.com/...", duration: u64 (secs), author: { mid, name, face }, stat: { view, danmaku } },
      page: { cid: u64, part: String, duration: u64 (secs) }
```
- `NativeMediaGateway::permits_secure_media_url` accepts any `https://` host (`archive.biliimg.com`, `i2.hdslb.com`, etc.).
- Normalize & proxy `ugc_season.cover` and each episode's `arc.pic` via `self.proxy_image(...)`.
- Episode `duration_ms = arc.duration.max(page.duration) * 1000`; `part_id = (episode.cid or page.cid).to_string()`.
- Remember episode `(bvid, aid, cover)` into `HostState.video_aids` / `cover_urls`.
- `FixtureSource` & `MockNativeTransport`: attach a 2-section, 4-episode fixture `season` to `video-1` so Watch Page, PlayerQueuePanel, and 4-tier Auto-Next are deterministically testable!

#### E. Comment Deletion (`comments.delete`)
- Request: `{ videoId?: string; aid?: number; rpid: number }`.
- Rust resolves `aid` via `self.resolve_aid(payload).await?`, requires `csrf_token()`, posts `type=1&oid={aid}&rpid={rpid}&csrf={csrf}` to `POST /x/v2/reply/del`.
- Response: `{ aid: number; rpid: number; deleted: true }`.
- **Frontend Auth Ownership Match**: Compare `String(comment.memberMid) === String(authStore.user?.userId)` (note: `AppUser` field in `apps/web/src/types/app.ts` is `userId`, NOT `mid`!).

---

### 1.3 Exact TypeScript RPC Contracts (`packages/contracts/src/app-methods.ts`)

```ts
export interface FollowingUpDto {
  mid: string
  name: string
  avatarResourceId: string
  hasUpdate: boolean
}

export interface FollowingVideoItemDto extends VideoSummaryDto {
  dynamicId: string
  pubTs: number
  pubTimeLabel: string
}

export interface WatchLaterItemDto extends VideoSummaryDto {
  partId: string | null
  progressMs: number
  progressPercent: number
  watched: boolean
  addAt: number
  invalid: boolean
}

export interface CloudHistoryItemDto {
  videoId: string
  aid: number
  partId: string | null
  title: string
  authorName: string
  authorId: string | null
  coverResourceId: string
  durationMs: number
  positionMs: number
  progressPercent: number
  finished: boolean
  watchedAt: number
}

export interface VideoSeasonEpisodeDto {
  epId: number
  aid: number
  videoId: string
  partId: string
  title: string
  durationMs: number
  coverResourceId: string
}

export interface VideoSeasonSectionDto {
  sectionId: number
  title: string
  episodes: VideoSeasonEpisodeDto[]
}

export interface VideoSeasonDto {
  seasonId: number
  title: string
  coverResourceId: string | null
  epCount: number
  sections: VideoSeasonSectionDto[]
}

// Extend VideoDetailDto:
//   season?: VideoSeasonDto | null

// Additions inside NativeMethodMap:
'following.feed': {
  request: { offset?: string; hostMid?: string }
  response: { items: FollowingVideoItemDto[]; offset: string; hasMore: boolean }
}
'following.portal': {
  request: Record<string, never>
  response: { items: FollowingUpDto[] }
}
'watchLater.list': {
  request: Record<string, never>
  response: { total: number; items: WatchLaterItemDto[] }
}
'watchLater.add': {
  request: { videoId?: string; bvid?: string; aid?: number }
  response: { added: boolean }
}
'watchLater.remove': {
  request: { videoId?: string; aid?: number }
  response: { removed: boolean }
}
'watchLater.clearViewed': {
  request: Record<string, never>
  response: { cleared: boolean }
}
'history.cloudList': {
  request: { max?: number; viewAt?: number; pageSize?: number }
  response: { items: CloudHistoryItemDto[]; max: number; viewAt: number; hasMore: boolean }
}
'history.cloudRemove': {
  request: { videoId?: string; aid?: number }
  response: { removed: boolean }
}
'comments.delete': {
  request: { videoId?: string; aid?: number; rpid: number }
  response: { aid: number; rpid: number; deleted: boolean }
}
```

---

## 2. Zero-DOM-Bloat Singleton `VideoTileContextMenu` (`⋯`) Architecture

To prevent mounting 100+ duplicate popovers and global listeners across video grids (`HomePage`, `FollowingPage`, `SearchPage`, `FavoritesPage`, `HistoryPage`, `SpacePage`), use a **global singleton pattern**:

1. **Store (`apps/web/src/stores/tileMenu.ts`)** — pure Pinia state (0 service/contract imports):
   ```ts
   export interface VideoTileMenuTarget {
     videoId: string
     aid?: number | null
     partId?: string | null
     title: string
     authorName: string
     authorId?: string | null
     coverUrl: string
     durationMs?: number
   }
   // state:
   //   active: { target: VideoTileMenuTarget; anchorRect: DOMRectReadOnly; anchorEl: HTMLElement | null } | null
   //   toast: string | null
   ```
   - Wraps `anchorEl` in `markRaw(el)` so Vue never proxies DOM elements.
   - `open(target, anchorEl)`: replaces any previously open menu immediately (guaranteeing max 1 open menu globally!).
2. **Card Trigger (`VideoTile.vue`)**:
   - Adds ONLY a single `<button type="button" class="tile-menu-btn" aria-label="更多操作" @click.stop="openMenu"><MoreHorizontal /></button>` inside `.caption` / bottom-right (never collides with `#actions` delete button on top-right of cover!).
   - `@media (hover: hover)`: `opacity: 0;` default, revealed on `.video-tile:hover`, `:focus-within`, `:focus-visible`.
   - `@media (hover: none)`: `opacity: .72;` always reachable on Xiaomi Pad 5 Pro & phones (`min-width: 2.25rem; min-height: 2.25rem`).
   - Zero popover DOM and zero document listeners per card!
3. **Global Singleton Overlay (`apps/web/src/components/media/VideoTileContextMenu.vue`)**:
   - Mounted **ONCE** in `App.vue`.
   - When `tileMenu.active === null`: renders nothing (`v-if="tileMenu.active"`) and attaches **0** event listeners!
   - When `tileMenu.active !== null`:
     - Teleports a single monochrome floating menu (`role="menu"`) to `body`, positioned relative to `anchorRect` and clamped strictly inside `(8px .. innerWidth - menuW - 8px, 8px .. innerHeight - menuH - 8px)` (0 horizontal/vertical overflow!).
     - Attaches `pointerdown` (outside click), `keydown` (`Escape` / `ArrowUp` / `ArrowDown`), `scroll` (`capture: true` → auto-closes on any scroll!), `resize`, and `registerBackHandler` — and cleans up EVERY listener the instant `active` closes or on `onBeforeUnmount`!
     - Restores focus to `anchorEl` on `Escape` close.
   - **4 Actions**:
     1. **`下一首播放`**: calls `queueStore.insertNext(item)` (inserts right after `currentIndex`, deduplicating cleanly) + brief monochrome toast `"已设为下一首播放"`.
     2. **`加入队列`**: calls `queueStore.enqueue(item)` + toast `"已加入播放队列"`.
     3. **`稍后再看` / `移出稍后再看`**: checks `watchLaterStore.hasVideo(videoId)`; calls `services.watchLater.add` / `remove` with optimistic `watchLaterStore` update & rollback on error (`AUTH_REQUIRED` → toast `"请先登录 B 站账号"` + `"去登录"` link).
     4. **`查看 UP 主`** *(shown when `authorId` exists)*: closes menu and navigates to `/space/${encodeURIComponent(authorId)}`.

---

## 3. Unified Auto-Next & Prev/Next Priority Chain (`ugc_season` Integration)

1. **Extend `PlayerVideoContext` (`stores/player.ts`)**:
   - Add `season: VideoSeasonModel | null` (set by `VideoDetailPage` when detail loads, AND set by `MediaPlayer.vue` during silent background `onNavigateVideo`!).
2. **Pure Helper `findAdjacentSeasonEpisode(season, currentVideoId, delta: -1 | 1)`**:
   - Flattens `season.sections.flatMap(section => section.episodes)` in order, finds `idx` where `ep.videoId === currentVideoId`, and returns `flat[idx + delta] ?? null` (seamlessly crossing sections!).
3. **Exact Priority Chain in `useWebPlayerPage.ts`**:
   - **On Track End (`handleEnded`)**:
     1. **Sleep Timer `end-of-track`** (Sprint 3): stop & reset sleep timer (blocks all Auto-Next!).
     2. **Single-track repeat (`playMode === 'single'`)**: replay from 0.
     3. **Multi-Part (`parts`)**: next part `partIndex + 1`.
     4. **Manual Queue (`queueStore.items.length > 0`)**: `queueStore.nextItem()`.
     5. **UGC Season (`videoContext.season`)**: `findAdjacentSeasonEpisode(season, session.videoId, +1)` (works BOTH docked/fullscreen AND silently in background `MiniPlayerBar` without hijacking current route!).
     6. **Related Recommendation (`nextRelated`)** *(only if `queueStore.autoNext === true`)*.
   - **Manual `playNext()` / `canNext`**: steps 3 → 4 → 5 → 6.
   - **Manual `playPrev()` / `canPrev`**: `parts[partIndex - 1]` → `queueStore.prevItem()` → `findAdjacentSeasonEpisode(season, session.videoId, -1)`.
4. **Season UI (`WatchQueuePanel.vue` & `PlayerQueuePanel.vue`)**:
   - When `season` is present: show `合集` tab alongside `分 P` / `播放队列` (`UiSegmented`); default to `合集` tab when manual queue is not driving playback.
   - Header: season title + `{currentIdx + 1} / {totalCount}` + `加入队列` button (enqueues all flattened episodes into `queueStore`).
   - Multi-section (`sections.length > 1`): compact `UiSelect` section switcher.
   - Active episode highlighted & scrolled into view; clicking switches playback cleanly (remembering cover via `mediaStore.remember`).

---

## 4. Cross-Device Cloud History Resume Handoff

- Add lightweight in-memory `cloudResumeHints: Record<string, { partId: string | null; positionMs: number }>` to `stores/history.ts` (does NOT write to local SQLite!).
- When clicking an unfinished cloud history video (`positionMs > 5000 && !finished`) on `HistoryPage`, call `historyStore.setCloudResumeHint(videoId, { partId, positionMs })` before `router.push('/video/' + videoId)`.
- `historyStore.getProgress(videoId)` checks `cloudResumeHints[videoId]` first (preferring the fresher cross-device cloud position), so `VideoDetailPage`'s existing `"上次看到 MM:SS · 继续播放"` banner works out of the box with zero extra boilerplate!

---

## 5. 100% Disjoint File Ownership & Parallel Execution Plan (`sprint/4-social-watchlater-seasons`)

### Strict Disjoint Ownership Matrix (Zero File Overlap!)

| Engineer | Role / Scope | Exclusive Owned Files |
| :--- | :--- | :--- |
| **Dev 1** (`kubuntu-rust-engineer`) | Rust Core (`following_feed` w/ `parse_cn_count`, `following_portal`, `watch_later_*` w/ `progress == -1`, `cloud_history_*`, `ugc_season` parsing in `get_video_detail`, `delete_comment`) + Host RPCs (+ PRD aliases) + `test-fixtures` parity & tests | `native/core/src/domain/catalog.rs`<br>`native/core/src/infrastructure/bilibili.rs`<br>`native/core/tests/bilibili_adapter.rs`<br>`native/host/src/source.rs`<br>`native/host/src/fixture.rs`<br>`native/host/src/host.rs`<br>`native/host/tests/wave1_rpc.rs`<br>`native/host/tests/sprint4_rpc.rs` *(new)* |
| **Dev 2** (`kubuntu-web-engineer-a`) | **Phase 0 Frozen Contracts/Services/Mocks/Types** + `/following` Page & Store + 5-item Responsive `AppShell` Nav + Router + `CommandPalette` links + Watch Later Store & `FavoritesPage` 3rd Tab + Cloud History Store & `HistoryPage` 2nd Tab | `packages/contracts/src/app-methods.ts`<br>`apps/web/src/services/NativeServices.ts`<br>`apps/web/src/services/__tests__/NativeServices.spec.ts`<br>`apps/web/test-support/MockNativeTransport.ts`<br>`apps/web/src/hybrid/__tests__/MockNativeTransport.spec.ts`<br>`apps/web/src/types/app.ts`<br>`apps/web/src/types/following.ts` *(new)*<br>`apps/web/src/types/watchLater.ts` *(new)*<br>`apps/web/src/types/history.ts`<br>`apps/web/src/app/router/index.ts`<br>`apps/web/src/components/app-shell/AppShell.vue`<br>`apps/web/src/components/app-shell/commandRegistry.ts`<br>`apps/web/src/stores/following.ts` *(new)*<br>`apps/web/src/stores/watchLater.ts` *(new)*<br>`apps/web/src/stores/history.ts`<br>`apps/web/src/pages/following/**` *(new)*<br>`apps/web/src/pages/favorites/**`<br>`apps/web/src/pages/history/**` |
| **Dev 3** (`kubuntu-web-engineer-b`) | Singleton `VideoTileContextMenu` (`⋯`) + `stores/tileMenu.ts` + `queueStore.insertNext` + `App.vue` (`FollowingPage` `KeepAlive` + singleton menu mount) + `ugc_season` Panels & 4-Tier Auto-Next + `VideoInteractBar` Watch Later Toggle + Comment Deletion | `apps/web/src/stores/tileMenu.ts` *(new)*<br>`apps/web/src/stores/queue.ts`<br>`apps/web/src/stores/player.ts`<br>`apps/web/src/stores/comments.ts`<br>`apps/web/src/App.vue`<br>`apps/web/src/components/media/VideoTile.vue`<br>`apps/web/src/components/media/VideoTileContextMenu.vue` *(new)*<br>`apps/web/src/components/media/__tests__/videoTileMenu.spec.ts` *(new)*<br>`apps/web/src/components/media/MediaPlayer.vue`<br>`apps/web/src/components/video/WatchQueuePanel.vue`<br>`apps/web/src/components/video/VideoInteractBar.vue`<br>`apps/web/src/components/player/PlayerQueuePanel.vue`<br>`apps/web/src/components/comments/CommentItem.vue`<br>`apps/web/src/components/comments/CommentSection.vue`<br>`apps/web/src/pages/player/hooks/useWebPlayerPage.ts`<br>`apps/web/src/pages/player/components/PlayerView.vue`<br>`apps/web/src/pages/video-detail/**`<br>`apps/web/src/pages/__tests__/commentSection.spec.ts`<br>`apps/web/src/pages/__tests__/videoDetailIntegration.spec.ts`<br>`apps/web/src/pages/player/hooks/__tests__/useWebPlayerPage.spec.ts` |

### Recommended Orchestration Sequence
1. Branch `sprint/4-social-watchlater-seasons` from merged Sprint 3 `main` on `kubuntu`.
2. **Wave 1 (Parallel)**: **Dev 1** starts immediately on all Rust crates; **Dev 2 — Step 2A (5 min)** commits frozen `app-methods.ts`, `types/{app,following,watchLater,history}.ts`, `NativeServices.ts`, `MockNativeTransport.ts`, and `stores/watchLater.ts` (`hasVideo`, `markAdded`, `markRemoved`).
3. **Wave 2 (Full Parallel)**: **Dev 1**, **Dev 2 Step 2B**, and **Dev 3** execute 100% concurrently with zero overlapping files and green `vue-tsc` / `vitest` from second 1.
4. **Wave 3 (Verification Gate)**: `cargo test --workspace`, `cargo test -p miaobb-native-host --features test-fixtures`, `check:architecture`, `check:ui-rules`, `vitest`, `vue-tsc`, `vite build`, Architect diff audit, and UXO + QA real-device verification!
