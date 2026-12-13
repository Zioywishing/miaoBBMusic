# MiaoMusic Sprint 11 Technical Architecture Spec (Draft — 100% Pure Bilibili Core)

- **Status**: Pre-Planning Draft (move to `docs/sprints/sprint-11-tech-spec.md` once `sprint/11-bilibili-watch-comments` branches from `main`)
- **Author**: Chief Architect (`studio-architect`)
- **Target Branch**: `sprint/11-bilibili-watch-comments`
- **Aligned Docs**:
  - `docs/sprints/product-principles.md` (v2.1 — **All 6 Laws**, including **Law 6: 100% Pure Bilibili Client**)
  - `scratch/sprint-11-prd-draft.md`
- **Live Bilibili API Verification (`kubuntu`, Read-Only Public Probes)**:
  1. `GET /x/player/videoshot?bvid=BV1GJ411x7h7&cid=137649199&index=1` → confirmed live shape: `img_x_len: 10`, `img_y_len: 10`, `img_x_size: 160`, `img_y_size: 90`, `image: ["//i0.hdslb.com/bfs/videoshot/137649199.jpg"]` (protocol-relative `//`!), `index: [0, 0, 5, 11, 17, 23, ...]` (leading redundant `0` sentinel!).
  2. `GET /x/tag/archive/tags?bvid=BV1GJ411x7h7` → confirmed live `code: 0`, unauthenticated, no WBI required, clean `data: [{ tag_id, tag_name, ... }]` (avoids `/view/detail`'s noisy `tag_type: "bgm"` promo banner!).
  3. `GET /x/v2/reply?type=1&oid=80433022` → confirmed live `up_action: { like: bool, reply: bool }`; verified `host.rs:1786–1793` already proxies `emote.url` through `self.proxy_image(&emote.url)`, while `CommentItem.vue:242` lacks `@error` fallback + `size: 2` large-emote sizing and `CommentSection.vue:462` lacks nested `回复 @用户名 :` prefixing.

---

## 0. Architectural Invariants (Laws 1–6 Merge Gates)

1. **Law 6 — 100% Pure Bilibili Core**: **0** occurrences of `唱练`/`练唱`/`K歌`/`KTV`/`练歌` in Core source, **0** new Core DSP or audio plugins.
2. **Law 4 & 5 — Strict Lazy Network & Zero Default Clutter**:
   - **0** `video.videoshot` requests until the user first hovers or scrubs `.timeline`.
   - **0** `video.tags` requests until the user expands `<UiAccordion label="简介">`.
   - **0** new static buttons on the video canvas or collapsed `简介`.
3. **Zero Stuck-Rate / Zero Leak Guarantees**:
   - Long-press `2.0×` boost (touch, mouse, and keyboard `ArrowRight`) guarantees exact `savedRateBeforeBoost` restoration across `pointerup`, `pointercancel`, `lostpointercapture`, `keyup`, `window blur`, `document visibilitychange`, pause/sidebar open, session switch, and `onBeforeUnmount`.
   - All `videoshot` sprite URLs normalized (`//` → `https://`) and proxied through `NativeMediaGateway` (`0` Referer `403`s on Electron & Android WebView).
4. **Codebase Guardrails**: `#![forbid(unsafe_code)]`, `#[serde(default)]`, `check:architecture`, `check:ui-rules` (`0` `box-sizing`, `0` `v-html`, `0` `backdrop-filter`), `rAF p99 <= 20ms`, `0` long tasks `> 50ms`.

---

## 1. Pillar 1 — Long-Press `2.0×` Fast-Forward Gesture & Keyboard Hold `ArrowRight`

### 1.1 Dedicated Silent Boost Action (`useWebPlayerPage.ts` & `MediaPlayer.vue`)

Instead of overloading `emit('rate', 2)` (which fires noisy `倍速 2×` / `倍速 1×` HUD toasts and risks race conditions with user speed changes), introduce a dedicated boost control channel:

- **`useWebPlayerPage.ts`**:
  - State: `const boostActive = ref(false)`, `let savedRateBeforeBoost: number | null = null`.
  - Action `setBoostRate(active: boolean)`:
    - If `active`:
      - If `boostActive.value || !store.session || !wanted.value` → return.
      - `savedRateBeforeBoost = rate.value`
      - `boostActive.value = true`
      - If `rate.value < 2`: set `rate.value = 2`, update `store.session.rate = 2`, call `void action(() => services.player.rate(2))` **without** calling `showHudToast` (the dedicated top pill `▸▸ 2.0× 快进中` renders cleanly in `PlayerView.vue`).
    - If `!active`:
      - If `!boostActive.value` → return.
      - `const restore = savedRateBeforeBoost`
      - `savedRateBeforeBoost = null`
      - `boostActive.value = false`
      - If `restore !== null && Math.abs(rate.value - restore) > 0.001`: set `rate.value = restore`, update `store.session.rate = restore`, call `void action(() => services.player.rate(restore))` **without** HUD toast.
  - **Double Safety Net**: Automatically invoke `actions.setBoostRate(false)` on session/video switch, pause (`togglePlayback` pausing / `dispatchMediaCommand('pause'|'pauseNoisy'|'stop')`), manual `setPlaybackRate(...)` (clears `savedRateBeforeBoost` so user's explicit choice wins), and `onBeforeUnmount`.
  - Expose `vm.boostActive` and `actions.setBoostRate` through `MediaPlayer.vue` → `PlayerView.vue` (`:boost-active="vm.boostActive"`, `@boost="actions.setBoostRate"`).

### 1.2 Pointer Long-Press State Machine (`PlayerView.vue`)

- Constants: `LONG_PRESS_DELAY_MS = 350`, `LONG_PRESS_MOVE_LIMIT_PX = 12`.
- State:
  - `const activePointers = new Set<number>()`
  - `let longPressTimer: ReturnType<typeof setTimeout> | undefined`
  - `let longPressPointerId: number | null = null`
  - `let longPressOrigin: { x: number; y: number } | null = null`
  - `let localBoostActive = false`
  - `let suppressClickUntil = 0`
- **Start (`onStagePointerDown`)**:
  - Track `activePointers.add(event.pointerId)`. If `activePointers.size > 1` (multi-touch pinch/zoom) → `cancelOrEndLongPress()` immediately.
  - Preconditions: `playing.value && !sidebar.value && !props.desktopMini && !props.covered && !props.audioFocusMode`.
  - Mouse filter: if `event.pointerType === 'mouse' && event.button !== 0` → ignore.
  - Interactive-target exclusion: ignore if `(event.target as Element | null)?.closest('.overlay-controls, .overlay-top, button, input, a, [role="dialog"]')`.
  - Record `longPressPointerId = event.pointerId`, `longPressOrigin = { x: event.clientX, y: event.clientY }`, attach `window` `blur` + `document` `visibilitychange` guard listeners, and start `350ms` timer:
    - On timer fire: clear any pending `tapTimer`, set `localBoostActive = true`, `suppressClickUntil = Date.now() + 450`, `emit('boost', true)`.
- **Move (`onStagePointerMove`)**:
  - If `!localBoostActive && longPressOrigin && event.pointerId === longPressPointerId`: if `Math.hypot(event.clientX - longPressOrigin.x, event.clientY - longPressOrigin.y) > LONG_PRESS_MOVE_LIMIT_PX`, cancel pending timer (`clearLongPressTimer()`).
- **Release (`onStagePointerUp`, `onStagePointerCancel`, `lostpointercapture`, `blur`, `visibilitychange`, `onBeforeUnmount`)**:
  - Remove `event.pointerId` from `activePointers`.
  - If `localBoostActive`: set `suppressClickUntil = Date.now() + 450`, `localBoostActive = false`, `emit('boost', false)`, clear timers/listeners, **and return early before tap/double-tap handling** (guarantees 0 accidental pause or toggle-controls!).
  - Watch `[playing, sidebar, () => props.covered]`: if playback pauses, a sidebar opens, or stage becomes covered while `localBoostActive` → immediately release boost!
- **Context Menu Guard**: `@contextmenu` on `stageSurface` calls `event.preventDefault()` when `localBoostActive || longPressTimer !== undefined` (prevents Android/iOS touch long-press context menu).
- **Visual Pill**: When `props.boostActive`, render top-center quiet dark pill (`data-testid="boost-pill"`): `▸▸ 2.0× 快进中` (`pointer-events: none`, monochrome `#f5f5f5` on `rgba(14, 14, 14, 0.82)`, respects `prefers-reduced-motion`).

### 1.3 P1 Desktop Keyboard Hold `ArrowRight` (`usePlayerShortcuts.ts`)

- Add optional `setBoost?: (active: boolean) => void` to `PlayerShortcutOptions`.
- Keep single-tap `ArrowRight` (`!event.repeat`) firing `seekBy(+5000)` instantaneously (**0ms tap lag** and **100% backwards-compatible** with existing `usePlayerShortcuts.spec.ts`!).
- On `event.key === 'ArrowRight' && event.repeat`:
  - Call `event.preventDefault()`.
  - If `options.setBoost` is provided and `!arrowRightBoosting`: set `arrowRightBoosting = true`, call `options.setBoost(true)` (suppressing repeated `seekBy` stutter while held!).
- Attach `keyup` + `blur` + `visibilitychange` cleanup in `usePlayerShortcuts.ts` (removed cleanly on `dispose` / `onBeforeUnmount`): when `event.key === 'ArrowRight'` releases (or window blurs), if `arrowRightBoosting`, set `arrowRightBoosting = false` and call `options.setBoost?.(false)`.

---

## 2. Pillar 2 — Official Bilibili `videoshot` Scrubbing Thumbnail Preview

### 2.1 Rust Backend (`catalog.rs`, `bilibili.rs`, `source.rs`, `fixture.rs`, `host.rs`)

1. **Domain Type (`native/core/src/domain/catalog.rs`)**:
   ```rust
   #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct VideoShotData {
       pub available: bool,
       pub img_x_len: u32,
       pub img_y_len: u32,
       pub img_x_size: u32,
       pub img_y_size: u32,
       pub images: Vec<String>,
       pub index: Vec<u32>,
   }
   ```
2. **Bilibili Client (`native/core/src/infrastructure/bilibili.rs`)**:
   - Endpoint: `GET /x/player/videoshot?bvid=...&cid=...&index=1` (falls back to `aid` if `bvid` absent; public, no WBI required).
   - Bounded 16-entry FIFO cache `videoshot_cache: Mutex<VideoShotCache>` keyed by `cid: u64`, TTL `1800s`.
   - Response parsing (`RawVideoshotData`):
     - If `code != 0` or `data` is `None` or normalized `images` is empty → cache & return `VideoShotData { available: false, ..Default::default() }` (never fails playback!).
     - Normalize every URL via `normalize_image_url(url)` (`//i0.hdslb.com/...` → `https://i0.hdslb.com/...`).
     - Defaults for zero/missing dimensions: `img_x_len = if raw > 0 { raw } else { 10 }`, `img_y_len = 10`, `img_x_size = 160`, `img_y_size = 90`.
     - **Verified Live Index Normalization**: If `index.len() >= 2 && index[0] == 0 && index[1] == 0`, strip the single redundant leading `0` sentinel (`index.remove(0)`) so `index[tileIdx]` aligns 0-based with sprite tiles `0, 1, 2...`!
3. **`SourceAdapter` & `NativeHost` (`source.rs`, `fixture.rs`, `host.rs`)**:
   - `SourceAdapter::video_videoshot(bvid, aid, cid)` with default `Ok(VideoShotData::default())` so legacy mock adapters require **0** edits.
   - `FixtureSource::video_videoshot`: returns deterministic 10-tile mock `VideoShotData` on `cid == 1000` (`available: true`, `10×10`, `160×90`, `index: [0, 20, 40, 60, 90, 120, 150, 180, 210, 230]`) and `available: false` on other cids.
   - `host.rs`: `"video.videoshot"` RPC resolves `(bvid, aid, cid)` via existing `resolve_player_v2_target(&payload)` and proxies **every** sprite URL in `data.images` through `self.proxy_image(&url)` (**0 Referer 403s**!). Add `"videoshot"` & `"video-tags"` to `app.getCapabilities`.

### 2.2 Pure Tile Math (`apps/web/src/utils/videoshot.ts`) & Unified Scrub Preview (`PlayerView.vue`)

```ts
export interface VideoshotSpriteTile {
  sheetUrl: string
  tileIndex: number
  col: number
  row: number
  imgXLen: number
  imgYLen: number
  imgXSize: number
  imgYSize: number
}

export function resolveVideoshotTile(
  shot: VideoShotData | null | undefined,
  positionMs: number,
  durationMs: number,
): VideoshotSpriteTile | null
```
- Binary-searches `shot.index` for the largest `i` where `shot.index[i] <= Math.floor(positionMs / 1000)` (or proportional fallback if `index` is empty); clamps `tileIndex` to `[0, shot.images.length * perSheet - 1]`.
- Computes `sheetIdx = Math.floor(tileIndex / perSheet)`, `inSheet = tileIndex % perSheet`, `col = inSheet % imgXLen`, `row = Math.floor(inSheet / imgXLen)`.
- **GPU-Composited Cropped `<img>` Rendering (Zero `background-image` injection, native `@error` fallback)**:
  - Container `.scrub-thumb-frame`: `width: 10rem; height: 5.625rem` (`160×90px`), `@media (max-width: 480px)`: `width: 8rem; height: 4.5rem` (`128×72px`), `overflow: hidden; border-radius: .25rem; border: 1px solid rgba(255, 255, 255, .18);`.
  - Inner `<img class="scrub-thumb-sprite">`:
    ```ts
    width: `${tile.imgXLen * 100}%`,
    height: `${tile.imgYLen * 100}%`,
    maxWidth: 'none',
    transform: `translate3d(-${(tile.col / tile.imgXLen) * 100}%, -${(tile.row / tile.imgYLen) * 100}%, 0)`,
    ```
  - `@error="markSheetFailed(tile.sheetUrl)"`: hides `.scrub-thumb-frame` cleanly on any broken sprite sheet without breaking the time/chapter caption!
- **Strict Lazy Loading**:
  - `PlayerView.vue` emits `requestVideoshot` **at most once** per `${session.videoId}::${session.partId}` on the first `onTimelinePointerMove` or `beginSeek`.
  - `useWebPlayerPage.ts` fetches `services.catalog.videoshot({ videoId, cid, aid })` once and caches in a bounded 16-entry Map (`videoshotCache`), resetting active `videoshot` on session/part change.
- **Unified Preview Popover**:
  - Single `.timeline-scrub-preview` shows `.scrub-thumb-frame` (when available & loaded) + caption line `04:20` (or `04:20 · 章节名` when `showVideoChapters && chapter` matches — **never two stacked popovers!**).
  - Horizontal edge clamping computed against `timelineRef.getBoundingClientRect().width` and preview half-width (`84px` / `68px` narrow) so preview frame stays `>= 8px` inside both left and right edges at `00:00` and `duration`.

---

## 3. Pillar 3 — Video Tags (`video.tags`) + Click-to-Search

### 3.1 Rust Backend (`catalog.rs`, `bilibili.rs`, `source.rs`, `fixture.rs`, `host.rs`)

- Domain struct: `VideoTag { pub tag_id: u64, pub tag_name: String }`.
- `BilibiliClient::video_tags(bvid, aid)`:
  - Calls `GET /x/tag/archive/tags` (`bvid` or `aid`), unauthenticated, no WBI needed.
  - Filters empty `tag_name`, deduplicates case-insensitively, caps at `12` tags, caches in bounded 32-entry `video_tags_cache` (TTL `1800s`).
  - On non-zero code or empty data → returns `Ok(Vec::new())` cleanly.
- `SourceAdapter::video_tags` (default `Ok(Vec::new())`), `FixtureSource` returns 4 fixture tags (`原创音乐`, `现场Live`, `吉他指弹`, `高清MV`).
- `host.rs`: `"video.tags"` RPC (`{ videoId?, bvid?, aid? }`) → `{ tags: [{ tagId, tagName }] }`.

### 3.2 Lazy Expanded `简介` Tags UI (`useVideoDetailPage.ts`, `VideoDetailView.vue`, `video-detail/index.vue`)

- **Strict Lazy Fetch**: `useVideoDetailPage.ts` fetches `services.catalog.tags({ videoId, aid })` **ONLY** when `VideoDetailView.vue` emits `requestTags` on `<UiAccordion label="简介" @toggle="onDescriptionToggle">` expanding for the first time for that `videoId` (cached in `tagsByVideo` bounded Map, request-token guarded).
- **Zero Default Noise**: While `简介` is collapsed, **0** tag DOM nodes and **0** `video.tags` RPCs!
- **Editorial Styling**: Inside expanded `简介` below `.description-body`:
  - Quiet flex-wrap `<div v-if="tags.length" class="video-tags" data-testid="video-tags">` with borderless monochrome buttons `# {{ tag.tagName }}` (`color: var(--muted)`, hover `color: var(--ink)` + underline, `min-height: 2.25rem` / `2.75rem` on `<= 600px`, **0** thick gray pills!).
  - Click emits `searchTag(tag.tagName)` → `router.push({ path: '/search', query: { q: tagName } })`.

---

## 4. Pillar 4 — Complete Bilibili Comment Experience

### 4.1 Rust Backend (`catalog.rs`, `bilibili.rs`, `host.rs`, `fixture.rs`)

1. **`up_action.like` → `upLiked`**:
   - Add `#[serde(default)] pub up_liked: bool` on `CommentItem` (`catalog.rs`).
   - Add `#[serde(default)] up_action: Option<RawReplyUpAction>` on `RawReply` (`bilibili.rs`), mapping `up_liked: raw.up_action.map(|a| a.like).unwrap_or(false)`.
   - Serialize `"upLiked": item.up_liked` in `host.rs` `comment_item_dto`.
2. **Emote `size` & Proxy Verification**:
   - Add `#[serde(default = "default_emote_size")] pub size: u8` (`1` regular, `2` large) on `CommentEmote` (`catalog.rs`).
   - Parse `meta: Option<RawReplyEmoteMeta>` (`size`) in `RawReplyEmote` (`bilibili.rs`).
   - `host.rs` `comment_item_dto` already proxies every `emote.url` through `self.proxy_image(&emote.url)`; include `"size": emote.size` in each emote object.
   - Update `FixtureSource` comments to include `up_liked: true`, a proxied `[doge]` emote, and a sub-reply for deterministic fixture verification.

### 4.2 Frontend Comments Polish (`richText.ts`, `CommentItem.vue`, `CommentSection.vue`)

1. **Emote `@error` Fallback & Size Constraint (`richText.ts`, `CommentItem.vue`)**:
   - Extend `CommentEmoteInfo` & `CommentSegment` (`type: 'emote'`) with optional `size?: 1 | 2`.
   - In `CommentItem.vue`, track `brokenEmotes = ref<Set<string>>(new Set())` (reset when `props.comment.rpid` changes).
   - Render `<img v-if="!brokenEmotes.has(segment.url)" class="seg-emote" :class="{ 'is-large': segment.size === 2 }" :src="segment.url" :alt="segment.text" @error="markEmoteBroken(segment.url)" />` and `<span v-else class="seg-text">{{ segment.text }}</span>` (**0 broken image icons, 0 `v-html`**!).
   - `.seg-emote { height: 1.35em; }`, `.seg-emote.is-large { height: 2.15rem; max-height: 2.25rem; }`.
2. **Editorial `UP 觉得很赞` (`CommentItem.vue`)**:
   - Render `<span v-if="comment.upLiked" class="up-liked-note" data-testid="comment-up-liked">UP 觉得很赞</span>` inside the comment meta row (quiet `var(--muted)` `.74rem` editorial text, **never** hidden by `showCommentBadges`, **0** colored badge!).
3. **True Sub-Reply `@回复某人` (`CommentItem.vue` & `CommentSection.vue`)**:
   - Pass optional `rootRpid?: number` from parent `<CommentItem>` to recursive sub-reply `<CommentItem>` so `root` is always guaranteed non-zero (`props.isSubReply ? (props.comment.root || props.rootRpid || props.comment.rpid) : props.comment.rpid`).
   - Pure helper `formatSubReplyMessage(raw: string, target: CommentReplyRequest): string` in `CommentSection.vue`:
     - When `target.parent !== target.root && target.memberName.trim()`:
       - If `raw` does NOT already start with `回复 @${target.memberName}` (regex allowing optional space before `:`), prepend `回复 @${target.memberName} :${raw}`!
     - Otherwise return `raw` as-is.
   - Pass formatted message + `root: target.root` + `parent: target.parent` to `services.comments.post(...)`!

---

## 5. 100% Disjoint 4-Engineer File Ownership & Wave Plan

**Zero file overlaps across all 4 engineers.** Execute **Wave 1 (Dev 1 + Dev 2 in parallel)** → **Wave 2 (Dev 3A + Dev 3B in parallel)**!

| Engineer | Wave | Exclusive File Ownership |
| :--- | :---: | :--- |
| **Dev 1** (`kubuntu-rust-engineer`) | Wave 1 | `native/core/src/domain/catalog.rs`, `native/core/src/infrastructure/bilibili.rs`, `native/core/tests/bilibili_adapter.rs`, `native/host/src/source.rs`, `native/host/src/fixture.rs`, `native/host/src/host.rs`, `native/host/tests/sprint11_rpc.rs`, *(+ `up_liked: false` / `size: 1` on struct literals in `native/host/tests/*.rs` if needed)* |
| **Dev 2** (`kubuntu-web-engineer` — Contracts, Services, Mocks & `videoshot` Math) | Wave 1 | `packages/contracts/src/app-methods.ts`, `apps/web/src/services/NativeServices.ts`, `apps/web/test-support/MockNativeTransport.ts`, `apps/web/src/types/app.ts`, `apps/web/src/types/comments.ts`, `apps/web/src/utils/videoshot.ts`, `apps/web/src/utils/__tests__/videoshot.spec.ts` |
| **Dev 3A** (`kubuntu-web-engineer` — Long-Press `2.0×`, `ArrowRight` Boost & `videoshot` Scrub UI) | Wave 2 | `apps/web/src/pages/player/hooks/usePlayerShortcuts.ts`, `apps/web/src/pages/player/hooks/useWebPlayerPage.ts`, `apps/web/src/components/media/MediaPlayer.vue`, `apps/web/src/pages/player/components/PlayerView.vue`, `apps/web/src/pages/__tests__/playerGesturesAndVideoshot.spec.ts` |
| **Dev 3B** (`kubuntu-web-engineer` — Video Tags & Complete Comment Experience) | Wave 2 | `apps/web/src/components/comments/richText.ts`, `apps/web/src/components/comments/CommentItem.vue`, `apps/web/src/components/comments/CommentSection.vue`, `apps/web/src/pages/video-detail/hooks/useVideoDetailPage.ts`, `apps/web/src/pages/video-detail/components/VideoDetailView.vue`, `apps/web/src/pages/video-detail/index.vue`, `apps/web/src/pages/__tests__/videoTagsAndComments.spec.ts` |

### Interface Freeze Checklist (Wave 1 → Wave 2 Handoff)
- **Dev 2 → Dev 3A**:
  - `VideoShotData` (`@/types/app`), `services.catalog.videoshot({ videoId?, bvid?, aid?, cid })`
  - `resolveVideoshotTile(shot, positionMs, durationMs)` (`@/utils/videoshot`)
- **Dev 2 → Dev 3B**:
  - `VideoTag` (`@/types/app`), `services.catalog.tags({ videoId?, bvid?, aid? })`
  - `CommentModel.upLiked: boolean`, `CommentEmote.size?: 1 | 2` (`@/types/comments`)

---

## 6. Verification & Acceptance Test Matrix

1. **Rust (`cargo test --workspace` + `--features test-fixtures`)**:
   - `bilibili_adapter.rs`: `/x/player/videoshot` leading double-`0` normalization, protocol-relative `//` → `https://`, empty/`code != 0` graceful `{ available: false }`, 16-entry cache; `/x/tag/archive/tags` dedup/12-cap/32-entry cache; `RawReply` `up_action.like` + `emote.meta.size`.
   - `sprint11_rpc.rs`: `video.videoshot` sprite URL proxying via `NativeMediaGateway`, `video.tags` RPC, `comments.list` `upLiked` & `emotes[].size` DTO fields.
2. **Web (`vitest`, `check:architecture`, `check:ui-rules`, `vue-tsc`, `vite build`)**:
   - `videoshot.spec.ts`: binary search boundary indices, multi-sheet coordinates (`sheetIdx`, `col`, `row`), proportional fallback when `index` empty, zero-dimension guard.
   - `playerGesturesAndVideoshot.spec.ts`: touch/mouse `>= 350ms` boost to `2.0×` & exact restore (from `1.25×` / `0.75×`) on `pointerup`, `pointercancel`, `blur`, `visibilitychange`, unmount; drag `> 12px` & multi-touch cancellation; zero click/pause leak on release; `ArrowRight` single-tap `+5s` + `repeat` `2.0×` boost; lazy `0`-request videoshot until first hover/scrub + unified chapter caption + `@error` graceful text fallback.
   - `videoTagsAndComments.spec.ts`: collapsed `简介` = `0` tag RPCs & `0` DOM; expanded `简介` loads & navigates `/search?q=<tag>`; emote `@error` fallback to `[doge]` (0 `v-html`); monochrome `UP 觉得很赞` visible even when `showCommentBadges === false`; sub-reply prepends `回复 @用户名 :` with exact `root`/`parent` without double-prefixing.
3. **Hard Gates**: `ZERO_KARAOKE_COPY_IN_CORE`, `node tool/perf-audit.mjs` (`rAF p99 <= 20ms`, `0` long tasks `> 50ms`, `<= 15%` heap delta across 50 navigations), and real Xiaomi Pad 5 Pro verification.
