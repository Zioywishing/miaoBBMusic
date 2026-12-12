# MiaoMusic Sprint 2 Technical Blueprint (`sprint-2-tech-spec.md`)

- **Author**: Chief Architect (`studio-architect`)
- **Target Git Branch**: `sprint/2-miniplayer-cloud-search` (branched from `main`)
- **Aligned PRD**: `docs/sprints/sprint-2-prd.md` (v1.0)
- **Live Bilibili Verification**: Completed on `kubuntu` against live public Bilibili endpoints (`search_type=video`, `search_type=bili_user`, `/x/v3/fav/folder/created/list`, `/x/v3/fav/folder/created/list-all`, `/x/v3/fav/resource/list`) on 2026-12-12.

---

## 0. Codebase Invariants & Non-Negotiable Guardrails

Every commit on `sprint/2-miniplayer-cloud-search` MUST preserve ALL existing gates without exception:

1. **Rust Safety & Parity**:
   - `native/core/src/lib.rs` enforces `#![forbid(unsafe_code)]`. Zero `unsafe` in `native/core`.
   - All newly introduced serde deserializers on Bilibili payloads MUST use `#[serde(default)]` and `deserialize_null_default` / `deserialize_u64_lenient` / `deserialize_string_or_u64` so null/missing fields never fail decoding.
   - `native/host` MUST compile and pass tests BOTH with default features (`cargo test -p miaobb-native-host`) AND with `--features test-fixtures` (`cargo test -p miaobb-native-host --features test-fixtures`). Every new `SourceAdapter` trait method MUST have a real implementation in `BilibiliSource`, a deterministic implementation in `FixtureSource` (`native/host/src/fixture.rs`), and a mock implementation in `native/host/tests/wave1_rpc.rs`.
2. **Web Architecture Gate (`npm --prefix apps/web run check:architecture`)**:
   - **Zero relative imports** (`./` or `../`) anywhere in `apps/web/src` or `apps/web/e2e`. Always use `@/` or `@contracts/` or `@ui/` or `@test/`.
   - **Zero direct Web I/O** (`fetch`, `XMLHttpRequest`, `WebSocket`, `localStorage`, `sessionStorage`, `indexedDB`, `caches`) outside `hybrid/` and `src/playback/`.
   - **Zero Store → Service/Hybrid/Contract imports** (`src/stores/*` MUST NOT import `@/services/`, `@/hybrid/`, or `@contracts/`).
   - **Zero Playback → Page/Plugin/Store/Service/Hybrid imports** (`src/playback/*` MUST remain strictly decoupled).
3. **UI & Box-Model Gate (`npm --prefix apps/web run check:ui-rules` & `AGENTS.md`)**:
   - **ZERO `box-sizing` / `boxSizing`** declarations anywhere outside `packages/ui/src/styles.css`.
   - **ZERO `v-html`** anywhere in Vue templates (XSS prevention; strip Bilibili `<em class="keyword">` tags in Rust via `strip_html`).
   - **ZERO H5 Fullscreen API** (`requestFullscreen` / `exitFullscreen`). Fullscreen stays application layout + native `window.fullscreen`.
   - **ZERO implementation jargon** in templates (`Native 已连接`, `Native Bridge`, `Bridge Mock`, `Native Core`).
   - All transitions inherit `--motion-duration` / `--motion-easing` and honor `prefers-reduced-motion: reduce`.
4. **Media Continuity & Performance Invariants**:
   - `.media-entry` MUST preserve `aspect-ratio: 16 / 9` with `< 0.1px` layout drift across `MediaCover` morphs, player docking/undocking, and fullscreen expand/collapse.
   - **Vocal Separation 2.2.0 GPU/cache pipeline & 10-band EQ (`AudioEffectsChain`) & 60fps A/V sync MUST NOT degrade or reset** when navigating between `VideoDetailPage` ↔ other routes ↔ Fullscreen.
   - Zero leaked `VideoFrame`s, `AudioNode`s, `ResizeObserver`s, `IntersectionObserver`s, `requestAnimationFrame` loops, timers, or event listeners.

---

## 1. Architecture Blueprint: Persistent Global Mini-Player & Zero-Dropout Pipeline

### 1.1 Root Cause of Current Dropout
Today, `<MediaPlayer>` is mounted inside `VideoDetailPage`'s `#player` slot. On route leave (`onBeforeRouteLeave` / `onDeactivated`), `useVideoDetailPage.actions.deactivate()` sets `playbackStarted = false`, which unmounts `<MediaPlayer>` and runs `useWebPlayerPage`'s `onUnmounted()`, invoking `services.player.stop().finally(() => services.player.detachVideo())`.

### 1.2 Target Single-Instance Architecture
There is **EXACTLY ONE** `<MediaPlayer>` instance in the entire app, mounted at the `App.vue` level whenever `playerStore.session !== null`:

```text
App.vue
├── AppShell (:has-player, :mini-player-visible, :immersive)
│   ├── <header class="topbar">  (hides redundant <Play /> link when miniPlayerVisible === true)
│   ├── <main class="content">
│   │   └── RouterView -> PageTransition -> KeepAlive -> Current Page
│   │       └── VideoDetailPage (videoId)
│   │           └── .media-entry (16:9 fixed geometry, ALWAYS renders <MediaCover> base layer)
│   │               └── <div ref="stageHost" class="media-stage-host" /> (active dock target)
│   └── <MiniPlayerBar v-if="showMiniPlayer" ... /> (fixed bottom monochrome bar)
└── <MediaPlayer v-if="player.session" ref="mediaPlayerRef" /> (persistent single instance!)
    └── <Teleport :to="teleportTarget" :disabled="isBackground">
        └── <div ref="stage" class="media-player-stage" :class="{ expanded: vm.fullscreen || moving }">
            └── <PlayerView :covered="isBackground" :background-hidden="isBackground" ... />
```

### 1.3 Three Deterministic Visual Modes of `<MediaPlayer>`

Let `canDock` be:
```ts
const canDock = computed(
  () =>
    !!player.session &&
    !!player.dockHost &&
    player.dockHost.isConnected &&
    player.dockVideoId === player.session.videoId,
)
```

| Mode | Condition | `<Teleport :to>` | `:disabled` | Stage CSS & Focus | `player.visibility` |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **1. Fullscreen / Animating** | `vm.fullscreen \|\| moving` | `'body'` | `false` | `.expanded` (`fixed; 100vw × 100dvh; z-index: 1000`), interactive | `true` |
| **2. Docked Inline** | `!vm.fullscreen && !moving && canDock` | `player.dockHost!` (`HTMLElement`) | `false` | `position: absolute; inset: 0; width: 100%; height: 100%` inside `.media-stage-host`, interactive | `true` |
| **3. Background / Mini-Player** | `!vm.fullscreen && !moving && !canDock` | `'body'` (unused) | `true` (parked in hidden offscreen host in `App.vue`) | Parked inside `.player-background-dock` (`position: fixed; left: -9999px; width: 1px; height: 1px; opacity: 0; pointer-events: none; visibility: hidden;`, `inert`, `aria-hidden="true"`). `PlayerView` receives `:covered="true"` (disables all shortcuts & Esc/back handlers) AND `:background-hidden="true"` (stops `DanmakuOverlay` rAF loop!). | `false` |

> **CRITICAL ARCHITECTURAL FIX — Playback Plugin Detail Drawer (Vocal Separation 2.2.0!)**:
> Previously, `<MediaPlayer>` lived inside `VideoDetailPage`, so `<RouterView>` inside `#plugin-detail` was a depth-2 nested outlet. Once `<MediaPlayer>` moves to `App.vue` (outside the depth-1 `<RouterView>`), a `<RouterView>` inside `MediaPlayer` would become depth-1 and infinitely recurse!
> **Solution**: Replace the `#plugin-detail` `<RouterView>` in `MediaPlayer.vue` with a lazy `defineAsyncComponent(() => import('@/pages/plugin-detail/index.vue'))` rendered conditionally when `route.meta.pluginMode === 'playback' && Boolean(route.params.pluginId)` (keyed by `String(route.params.pluginId)`). `plugin-detail/index.vue` already reads `route.meta.pluginMode` and `route.params.pluginId` directly from `useRoute()`, and because `/video/:videoId/plugins/:pluginId` is a child route of `/video/:videoId`, `VideoDetailPage` remains mounted and docked while Vocal Separation 2.2.0's panel is open!

### 1.4 Zero-Audio-Dropout Video-Only Visibility Pause/Resume (`WebPipeline.ts` + `pipeline.worker.ts`)

**Why the current `WebPipeline.ts` visibility listener is NOT sufficient**:
Currently, `WebPipeline.ts`:
1. Does NOT handle the `'player.visibility'` RPC in `request()`/`mutate()` (it falls through as a no-op!).
2. On `document.visibilitychange` `false → true`, it calls `player.seek` → `restart(position)`, which aborts and resets the **AudioWorklet + WebGraph + Vocal Separation pipeline**, causing an audible dropout!

**Sprint 2 Zero-Dropout Design**:

1. **`WebPipeline.ts`**:
   - Maintain two independent visibility flags:
     - `private docVisible = !document.hidden` (updated by `document.visibilitychange`)
     - `private stageVisible = true` (updated by `player.visibility` RPC `{ visible: boolean }`)
     - Effective visibility: `this.visible = this.docVisible && this.stageVisible`.
   - Maintain `private videoCatchingUp = false` so when transitioning `false → true`, `effectiveHorizon` stays `Infinity` until the first resynced video frame arrives (`d.type === 'video'` or `d.type === 'video-end'`), guaranteeing **ZERO AudioWorklet stalls** while the video decoder seeks to the nearest keyframe!
   - Add `private applyVisibility(nextVisible: boolean)`:
     - If `nextVisible === this.visible`: no-op.
     - Set `this.visible = nextVisible`.
     - If `!nextVisible` (entering audio-only background mode):
       - `this.videoCatchingUp = false`
       - `this.clearVideo()` (immediately calls `.close()` on every queued `VideoFrame` and cancels `this.raf` — **zero GPU/VideoFrame leak!**)
       - `this.worker?.postMessage({ type: 'visibility', visible: false, epoch: this.value.epoch })`
       - `this.sendControl()` (publishes `horizon: Infinity` so audio runs freely!)
     - If `nextVisible` (returning to visible video stage):
       - `const position = this.position()` (exact AudioContext `PresentationClock` position in seconds)
       - `this.clearVideo()`
       - `this.videoEnded = false`
       - `this.videoCatchingUp = true` (keep `horizon: Infinity` until first frame arrives!)
       - `this.sendControl()`
       - `this.worker?.postMessage({ type: 'visibility', visible: true, position, epoch: this.value.epoch })`
   - In `WebPipeline.request(method, payload)`:
     - Handle `method === 'player.visibility'` immediately without queueing a full `restart`: update `this.stageVisible = Boolean(payload?.visible)` and call `this.applyVisibility(this.docVisible && this.stageVisible)`, returning `Promise.resolve(this.snapshot())`.
     - Update `document.visibilitychange` handler to set `this.docVisible = !document.hidden` and call `this.applyVisibility(this.docVisible && this.stageVisible)` — so tab-switch back ALSO avoids audio dropout!
   - In `onmessage` for `d.type === 'video'`:
     - If `this.videoCatchingUp`: set `this.videoCatchingUp = false; this.horizon = d.timestamp + (d.frame.duration ?? 33333) / 1e6;`.
     - Otherwise update `this.horizon = Math.max(this.horizon, d.timestamp + (d.frame.duration ?? 33333) / 1e6);`.
   - In `position()` and `sendControl()`:
     - Use `(this.visible && !this.videoCatchingUp) ? this.horizon : Infinity`.

2. **`pipeline.worker.ts`**:
   - Extend `active` state to hold `{ abort: AbortController; videoAbort?: AbortController; videoTrack?: any; inputs: ReturnType<typeof mediaInput>[] }`.
   - Extract `startVideoLoop(videoTrack, start, current, masterSignal, videoAbort)` so ONLY the video `VideoSampleSink(videoTrack).samples(start)` loop runs under `videoAbort.signal` (aborted when either `masterSignal` OR `videoAbort` aborts).
   - On `open`:
     - Audio loop starts unconditionally (48kHz audio + Vocal Separation 2.2.0 + EQ).
     - Video loop starts ONLY if `visible === true`. If `visible === false` (e.g. background Auto-Next to track B!), video decoding does not even begin until `visible` becomes `true` — **0% wasted video decode CPU/GPU in background!**
   - On `d.type === 'visibility'`:
     - If `!d.visible`: set `visible = false`; abort `active?.videoAbort` and set `active.videoAbort = undefined` (releases decoder immediately, does NOT emit `video-end` or `failure`, audio loop untouched!).
     - If `d.visible`: set `visible = true`; if `active && active.videoTrack && d.epoch === epoch && !active.abort.signal.aborted`:
       - Abort any stale `active.videoAbort`, create fresh `videoAbort = new AbortController()`, store on `active.videoAbort`, and launch `startVideoLoop(active.videoTrack, Math.max(0, Number(d.position ?? 0)), epoch, active.abort.signal, videoAbort)`.
   - On `stop()`: abort both `active.videoAbort` and `active.abort`, dispose all `active.inputs`.

3. **Resulting Guarantees**:
   - **0ms** audio dropout on leave/return/fullscreen.
   - **0** calls to `media.resolve` on return.
   - **0** resets to Vocal Separation 2.2.0 GPU cache, WebGraph, `AudioEffectsChain`, or A-B loop state.
   - **0** leaked `VideoFrame`s in background mode.

### 1.5 `stores/player.ts` State & Actions (Zero Service/Contract Imports!)

```ts
export interface PlayerVideoContext {
  videoId: string
  posterUrl: string
  parts: VideoPartModel[]
  nextRelated: VideoCardModel | null
  detail: VideoDetailModel | null
}

// In usePlayerStore():
state: () => ({
  session: null as PlayerSession | null,
  playbackIntent: false,
  attached: false,
  expanded: false,
  dockVideoId: null as string | null,
  dockHost: null as HTMLElement | null, // ALWAYS wrap with markRaw(el) so Vue never proxies DOM!
  videoContext: null as PlayerVideoContext | null,
  pendingAutoExpand: false,
  // Lightweight reactive mirrors for MiniPlayerBar (updated by useWebPlayerPage)
  buffering: false,
  playbackError: '',
  loopActive: false,
  canPrev: false,
  canNext: false,
})
```
Actions on `usePlayerStore()`:
- `replace(session: PlayerSession | null)`: sets `this.session = session`, `this.playbackIntent = !!session`; if `session === null`, clears `attached`, `expanded`, `buffering`, `playbackError`, `loopActive`, `canPrev`, `canNext`, `pendingAutoExpand`, `videoContext`.
- `setDockTarget(videoId: string, element: HTMLElement)`: sets `this.dockVideoId = videoId; this.dockHost = markRaw(element)`.
- `clearDockTarget(videoId: string, element?: HTMLElement | null)`: only clears if `this.dockVideoId === videoId && (!element || this.dockHost === element)` — prevents race conditions during rapid `/video/A` → `/video/B` transitions!
- `setVideoContext(ctx: PlayerVideoContext)`: updates `this.videoContext`.
- `requestAutoExpand()` / `consumeAutoExpand()`.

### 1.6 `VideoDetailPage`, `WebVideoSurface`, `MediaTransition`, and Background Auto-Next Rules

1. **`.media-entry` + `MediaCover` + `stageHost` (`VideoDetailView.vue` + `VideoDetailPage`)**:
   - `.media-entry` ALWAYS keeps `<MediaCover v-if="presentation" class="cover" ... />` (or `<UiSkeleton v-else cover />`) as the base layer.
   - On top of it sits `<div ref="stageHost" class="media-stage-host" :class="{ 'is-docked': isDocked }" />` (`position: absolute; inset: 0; width: 100%; height: 100%; z-index: 1;`).
   - `.media-entry` NEVER changes dimensions when docking/undocking (`< 0.1px` drift guaranteed).
   - `VideoDetailPage` registers `playerStore.setDockTarget(props.videoId, stageHost)` when active (`isCurrentRoute && stageHost.value && playerStore.session?.videoId === props.videoId`) and clears via `clearDockTarget` on `onBeforeRouteLeave`, `onDeactivated`, and `onBeforeUnmount`.
   - `useVideoDetailPage.actions.deactivate()` MUST **NOT** call `services.player.stop()` or clear `playerStore.session`! It only cancels in-flight `playIntent`, resets `playPending`, resets `autoplayAttempted`, and closes `favoriteDialogOpen`.
   - `useVideoDetailPage.actions.autoplay()`:
     - **CRITICAL**: If `playerStore.attached && playerStore.session?.videoId === id && (!requestedPartId || playerStore.session.partId === requestedPartId)`:
       - Reuse the live session WITHOUT calling `services.playback.create()` or `playerStore.replace()` and WITHOUT overwriting `playerStore.playbackIntent` (if user paused in MiniPlayerBar, respect paused state!). Just set `playbackStarted.value = true` and sync `queueStore`!
     - Otherwise, if `!playerStore.attached && !preferredPart && settingsStore.settings.resumePlayback && session?.videoId === id && parts.some(...)`, preserve existing cold-resume behavior.
     - Otherwise call `play(part.partId)` (which replaces `session` with the new video B and releases video A cleanly!).
   - `useWebPlayerPage.actions.selectPart(partId)`: pass `prepared = store.videoContext?.videoId === session.videoId ? (store.videoContext.detail ?? undefined) : undefined` to `services.playback.create({ videoId: session.videoId, partId }, prepared)` so switching P1 → P2 makes **0 extra `catalog.getVideo()` requests** both docked and in background!
2. **`WebVideoSurface.vue` Session Change Reset**:
   - Add optional prop `sessionKey?: string` (pass `session.videoId + ':' + session.partId`).
   - When `sessionKey` changes to a different truthy string, reset `painted.value = false`, reset `canvas.width = 0; canvas.height = 0`, and re-observe with `firstFrame` MutationObserver so switching Video A → Video B in the persistent `<MediaPlayer>` shows Video B's poster until Video B's first frame paints (ZERO stale Video A frame!).
   - When `sessionKey` is unchanged (fullscreen toggle, quality switch, dock/undock, visibility resume), preserve `painted` and `canvas` untouched!
3. **Background Auto-Next / MiniPlayer Track Switching (NO Route Hijacking!)**:
   - In `MediaPlayer.vue`, define `isBackground = computed(() => !vm.value.fullscreen && !moving.value && !canDock.value)`.
   - In `onNavigateVideo(videoId, options)`:
     - If `!isBackground.value` (docked on `VideoDetailPage` OR fullscreen): `router.push({ path: '/video/' + encodeURIComponent(videoId), query })` (preserving `fs: '1'` when `keepFullscreen`).
     - If `isBackground.value` (playing in MiniPlayerBar while user browses another route): **DO NOT call `router.push`!** Instead:
       1. Resolve `detail = await services.catalog.getVideo(videoId)` (or reuse if matching).
       2. Pick `targetPartId = options?.partId || detail.parts[0]?.partId`.
       3. Create `nextSession = await services.playback.create({ videoId, partId: targetPartId }, detail)`.
       4. Update `playerStore.setVideoContext({ videoId, posterUrl: mediaStore.previews[videoId]?.coverUrl ?? detail.coverId, parts: detail.parts, nextRelated: null, detail })` (and fire-and-forget `services.catalog.related(videoId)` to populate `nextRelated`).
       5. Call `playerStore.replace(nextSession)` (triggers `bind()` in audio-only background mode since `stageVisible === false`!).
   - In `useWebPlayerPage.ts` `handleEnded`:
     - Accept optional `isBackground?: () => boolean` option.
     - When `options.isBackground?.()` is `true`, skip the 3-second visual countdown pill and immediately call `navigateToTarget(target)` so background queue progression is instant and seamless!
4. **MiniPlayerBar (`apps/web/src/components/media/MiniPlayerBar.vue`) & `AppShell.vue` / `PageFrame.vue`**:
   - Show condition in `App.vue`:
     ```ts
     const showMiniPlayer = computed(
       () =>
         !!player.session &&
         !player.expanded &&
         route.path !== '/login' &&
         !(route.meta.mediaEntry === true && route.params.videoId === player.session.videoId),
     )
     ```
   - `AppShell.vue`:
     - Props: `hasPlayer?: boolean; miniPlayerVisible?: boolean; immersive?: boolean`.
     - Topbar deduplication: hide `<RouterLink to="/player" ...>` when `miniPlayerVisible` is `true` (so only ONE return-to-player affordance exists on screen!).
     - Set CSS variable on `.shell`:
       - Default: `--mini-player-offset: 0px;`
       - `.shell.has-mini-player`: `--mini-player-offset: 5rem;` (and at `@media (max-width: 600px)`: `--mini-player-offset: calc(4.75rem + env(safe-area-inset-bottom, 0px));`).
     - Keep `.content { height: calc(100% - var(--bar-height)); }` invariant (NO KeepAlive page height reflow!).
   - `PageFrame.vue`:
     - `.page-frame`: `padding: 1.75rem 2.5rem calc(4rem + var(--mini-player-offset, 0px));`
     - `@media (max-width: 750px)`: `.page-frame { padding: 1.5rem 1.25rem calc(2rem + var(--mini-player-offset, 0px)); }`
     - Guarantees `>= 8px` (actual `>= 32px` desktop / `>= 24px` mobile) clearance below the last interactive item on every page!
   - `MiniPlayerBar.vue`:
     - Monochrome tokens (`var(--surface)`, `var(--ink)`, `var(--muted)`, `var(--line)`, `var(--soft)`), height `3.75rem` (`60px`), top `2px` progress bar (`positionMs / durationMs`, subtle pulse when `buffering`).
     - Desktop & Pad (`> 600px`): floating bottom bar `max-width: min(calc(100% - 5rem), 73rem)`, `bottom: .75rem`, `border: 1px solid var(--line)`, `border-radius: .25rem`. Pad portrait (`601px–750px`): `max-width: calc(100% - 2.5rem)`.
     - Phone (`<= 600px`): full-width bottom dock (`left: 0; right: 0; bottom: 0; border-radius: 0; border-top: 1px solid var(--line); padding-bottom: env(safe-area-inset-bottom, 0px)`).
     - Controls:
       - Left clickable body (`@click="emit('open')"`): 16:9 thumbnail (`4rem × 2.25rem`), single-line ellipsis title, single-line ellipsis author + compact monochrome badges (`P2`, `2/12`, `EQ`, `A-B`, or error dot if `playbackError`).
       - Right controls (`min-width/height >= 2.5rem`, phone `>= 2.25rem`): Play/Pause, Next (`:disabled="!canNext"`), Queue toggle (`ListMusic`, opens compact monochrome `UiDrawer` / popover listing `parts` + `queueItems`; clicking switches track in background!), Close (`X`, calls `playerStore.replace(null)` which unmounts `<MediaPlayer>` and stops `WebPipeline` cleanly).
     - `registerBackHandler` closes the queue drawer ONLY if open; Android Back NEVER closes MiniPlayerBar.

---

## 2. Verified Bilibili APIs & Canonical RPC Contracts

### 2.1 Canonical Method Names (Unified Across Rust, Contracts, Services & Mocks)

| Canonical RPC Method | PRD Alias Accepted in `host.rs` | Auth Required | Upstream Bilibili API |
| :--- | :--- | :--- | :--- |
| `cloudFavorites.folders` | `fav.cloud.folders` | Yes (optional explicit `mid`) | `GET /x/v3/fav/folder/created/list` (when no `rid`, returns `cover`!) OR `GET /x/v3/fav/folder/created/list-all?up_mid={mid}&type=2&rid={aid}` (when `rid` given, returns `fav_state`!) |
| `cloudFavorites.resources` | `fav.cloud.resources` | Optional (session used for private folders) | `GET /x/v3/fav/resource/list?media_id={folderId}&pn={page}&ps={pageSize}&platform=web` |
| `cloudFavorites.deal` | `fav.cloud.deal` | Yes (`bili_jct` CSRF) | `POST /x/v3/fav/resource/deal` (`rid`, `type=2`, `add_media_ids`, `del_media_ids`, `platform=web`, `csrf`) |
| `danmaku.send` | `danmaku.post` | Yes (`bili_jct` CSRF) | `POST /x/v2/dm/post` (`type=1`, `oid`, `msg`, `bvid`, `progress`, `color`, `fontsize=25`, `pool=0`, `mode`, `rnd`, `csrf`) |
| `search.videos` *(extended)* | — | No (WBI-signed) | `GET /x/web-interface/wbi/search/type?search_type=video&order={order}&duration={duration}` |
| `search.users` | — | No (WBI-signed) | `GET /x/web-interface/wbi/search/type?search_type=bili_user` |

### 2.2 Live-Verified Upstream JSON Shapes (Probed on `kubuntu`)

1. **`GET /x/v3/fav/folder/created/list?pn=1&ps=50&up_mid={mid}`** (verified live, `code: 0`):
   - `data.list[]`: `{ id: u64 (mlid!), fid: u64, mid: u64, attr: u32, title: String, cover: String ("http://..."), media_count: u64, fav_state: i32, intro: String }`.
   - `data` or `data.list` can be `null` when empty.
   - `isPrivate = (attr & 1) == 1`; `isDefault = ((attr >> 1) & 1) == 0`.
2. **`GET /x/v3/fav/folder/created/list-all?up_mid={mid}&type=2&rid={aid}`** (verified live, `code: 0`):
   - `data.list[]`: `{ id: u64 (mlid!), fid: u64, mid: u64, attr: u32, title: String, fav_state: i32 (1 = video is in folder), media_count: u64 }` (note: NO `cover` field in `list-all`).
3. **`GET /x/v3/fav/resource/list?media_id={folderId}&pn={page}&ps={1..=20}&platform=web`** (verified live, `code: 0`):
   - `data`: `{ has_more: bool, info: { id, title, cover, media_count, attr, intro }, medias: [...] | null }`.
   - Each `media`: `{ id: u64 (aid), bvid: String, bv_id: String, title: String, cover: String ("http://..."), duration: u64 (seconds!), upper: { mid: u64, name: String, face: String }, cnt_info: { play: u64, danmaku: u64, collect: u64 }, pubtime: u64, attr: i32 (0 = normal; != 0 or title == "已失效视频" = invalid!), type: i32 }`.
   - **Important**: Clamp `ps` to `1..=20` (Bilibili rejects `ps > 20`). Preserve invalid entries with `invalid: true` so UI displays grayscale `已失效` badge while excluding them from Play All / Enqueue / Import!
4. **`GET /x/web-interface/wbi/search/type?search_type=video&order=click&duration=1`** (verified live, `code: 0`, works even without cookies):
   - Same `SearchData` shape already parsed by `BilibiliClient::search_videos`.
5. **`GET /x/web-interface/wbi/search/type?search_type=bili_user&keyword=...&page=...`** (verified live, `code: 0`, works even without cookies):
   - `data`: `{ numResults: u64, numPages: u64, result: [...] | null }`.
   - Each `result` item: `{ mid: u64, uname: String (strip HTML!), upic: String ("//i1.hdslb.com/..." -> normalize_image_url -> proxy_image!), usign: String, fans: u64, videos: u64, level: u32, is_live: i32, official_verify: { type: i32, desc: String } }`.
   - Note: `is_following` is not returned by anonymous `bili_user`; default to `false` (and honor `is_follow`/`is_following` if present).
6. **Batch Local Import Optimization (`NativeHost::favorite_video`)**:
   - Add `video_summaries: HashMap<String, VideoSummary>` (capped at 2048 entries) to `HostState`, populated inside `remember_summaries()`.
   - In `NativeHost::favorite_video(..., add = true)`: check `state.videos.get(video)` → then `state.video_summaries.get(video)` → then optional metadata in payload → only fall back to `self.source.detail(video).await?` if unknown. This makes **导入到本地** for 100-video cloud folders execute with **0** redundant `/wbi/view` API calls!
7. **Auth Error Mapping (`-101` → `AUTH_REQUIRED`)**:
   - In `cloudFavorites.folders`, `cloudFavorites.deal`, and `danmaku.send`, if `BilibiliClient` gets missing session/CSRF OR Bilibili API code `-101`, return `BilibiliError::NotAuthenticated` → mapped in `host.rs` `error_dto` to `code: "AUTH_REQUIRED"`, `category: "auth"`, `userAction: "login"`.
   - In `NativeHost::cloud_favorites_folders`: resolve `mid` from optional `payload["mid"]`, else `state.auth.id`, else lazily call `self.source.current_user().await` if `self.source.session().is_some()`, else return `SourceError::NotAuthenticated`.

### 2.3 Exact TypeScript RPC Contracts (`packages/contracts/src/app-methods.ts`)

```ts
export type SearchVideoOrderDto = 'totalrank' | 'click' | 'pubdate' | 'dm' | 'stow'
export type SearchVideoDurationDto = 0 | 1 | 2 | 3 | 4
export type DanmakuModeDto = 1 | 4 | 5

export interface CloudFavoriteFolderDto {
  id: number              // media_id (mlid), e.g. 3709891227
  fid: number
  mid: string
  title: string
  coverResourceId: string | null
  mediaCount: number
  attr: number
  isPrivate: boolean
  isDefault: boolean
  favState: boolean       // true if queried video is inside this folder
}

export interface CloudFavoriteVideoDto extends VideoSummaryDto {
  invalid: boolean        // true when attr !== 0 || title === '已失效视频' || !bvid
  favTime?: number | null
}

export interface CloudFavoriteResourcesPageDto {
  folderId: number
  title: string
  coverResourceId: string | null
  mediaCount: number
  items: CloudFavoriteVideoDto[]
  page: number
  pageSize: number
  hasMore: boolean
}

export interface CloudFavoriteDealResponseDto {
  aid: number
  addedFolderIds: number[]
  removedFolderIds: number[]
  favorited: boolean
  prompt: boolean
}

export interface DanmakuSendResponseDto {
  cid: number
  dmid: string
  item: DanmakuItemDto
}

export interface SearchUserItemDto {
  mid: string
  name: string
  avatarResourceId: string
  sign: string
  fans: number
  videos: number
  level: number
  officialDesc: string | null
  isLive: boolean
  isFollowing: boolean
}

export interface SearchUsersPageDto {
  items: SearchUserItemDto[]
  page: number
  total: number
  nextCursor: string
  hasMore: boolean
}

// Additions / extensions inside NativeMethodMap:
'search.videos': {
  request: {
    query: string
    cursor: string
    order?: SearchVideoOrderDto
    duration?: SearchVideoDurationDto
  }
  response: EnrichedSearchPageDto
}
'search.users': {
  request: {
    query: string
    cursor?: string
    page?: number
  }
  response: SearchUsersPageDto
}
'cloudFavorites.folders': {
  request: {
    videoId?: string
    aid?: number
    mid?: string
  }
  response: {
    mid: string
    folders: CloudFavoriteFolderDto[]
  }
}
'cloudFavorites.resources': {
  request: {
    folderId: number
    page?: number
    pageSize?: number
    keyword?: string
  }
  response: CloudFavoriteResourcesPageDto
}
'cloudFavorites.deal': {
  request: {
    videoId?: string
    aid?: number
    addFolderIds?: number[]
    delFolderIds?: number[]
  }
  response: CloudFavoriteDealResponseDto
}
'danmaku.send': {
  request: {
    cid?: number | string
    partId?: string
    videoId?: string
    bvid?: string
    text: string
    timeMs: number
    color?: string | number
    mode?: DanmakuModeDto
    fontSize?: number
  }
  response: DanmakuSendResponseDto
}
```

### 2.4 `NativeServices.ts` Additions

1. `services.player`:
   - Add `visibility: (visible: boolean) => this.webPipeline.request('player.visibility', { visible })`.
2. `services.catalog`:
   - Extend `search(input: { keyword: string; cursor: string; order?: SearchVideoOrder; duration?: SearchVideoDuration }): Promise<SearchResultModel>`.
   - Add `searchUsers(input: { keyword: string; cursor?: string; page?: number }): Promise<SearchUsersPageModel>`.
3. `services.danmaku`:
   - Add `send(input: DanmakuSendInput): Promise<DanmakuSendResult>`.
4. `services.cloudFavorites` (new namespace):
   - `folders(input?: { videoId?: string; aid?: number; mid?: string }): Promise<{ mid: string; folders: CloudFavoriteFolderModel[] }>`
   - `resources(input: { folderId: number; page?: number; pageSize?: number; keyword?: string }): Promise<CloudFavoriteResourcesPageModel>`
   - `deal(input: { videoId?: string; aid?: number; addFolderIds?: number[]; delFolderIds?: number[] }): Promise<CloudFavoriteDealResult>`

---

## 3. Live Danmaku Sending Design (`DanmakuComposer.vue` + `DanmakuOverlay.vue`)

1. **8 Classic Bilibili Colors**:
   `['#FFFFFF', '#FE0302', '#FF7204', '#FFFF00', '#00CD00', '#66CCFF', '#CC0273', '#89D5FF']` (default `#FFFFFF`).
   - Modes: `1` (`滚动`), `5` (`顶部`), `4` (`底部`).
2. **Responsive Placement**:
   - In `PlayerView.vue`, observe `.player-page` width via a single cleaned-up `ResizeObserver` (`isWidePlayer = computed(() => props.fullscreen || containerWidth.value >= 760)`).
   - When `isWidePlayer === true`: render compact `<DanmakuComposer variant="inline" />` inside `.overlay-controls` (middle of `.control-row` or compact integrated row without wrapping/truncating buttons!).
   - When `isWidePlayer === false` (narrow `< 760px`): render `<DanmakuComposer variant="panel" />` at the top of `<DanmakuPanel>` (below the enable switch, above opacity slider).
3. **Shortcut & Auto-Hide Isolation**:
   - `usePlayerShortcuts.ts` already ignores `INPUT` / `TEXTAREA` / `SELECT` targets (`isEditableOrDialogTarget`).
   - Additionally, `DanmakuComposer` emits `focusChange(focused: boolean)` to `PlayerView.vue`: while `composerFocused === true`, `showControls` stays `true` (never auto-hides), and `Escape` inside the input blurs the input & stops propagation (does NOT exit fullscreen!).
4. **Optimistic Zero-Flicker Canvas Injection (`<= 50ms`)**:
   - Add optional `isSelf?: boolean` to `DanmakuOverlayItem`.
   - In `DanmakuOverlay.vue`, add a `latestSent?: DanmakuOverlayItem | null` prop (or `defineExpose({ injectBullet })`):
     - **DO NOT** trigger `resetBulletsForPosition()` when injecting a newly sent bullet (otherwise all currently flying bullets disappear!).
     - Instead, insert into `sortedItems` in sorted `timeMs` order AND immediately spawn onto an active lane on the very next frame!
     - When `bullet.isSelf === true`, draw a crisp `1px solid rgba(255, 255, 255, 0.9)` rectangle around the text metrics (`padding: 4px 6px`).
   - In `useWebPlayerPage.ts` `actions.sendDanmaku({ text, color, mode })`:
     1. Validate `trimmed = text.trim()`, `1..=100` chars.
     2. If `!settingsStore.settings.danmaku.enabled`, auto-enable danmaku (`updateDanmaku({ enabled: true })`) and note `"已发送（已开启弹幕）"`.
     3. Immediately emit optimistic `DanmakuOverlayItem` (`id: 'local-' + crypto.randomUUID()`, `isSelf: true`, `timeMs: currentPositionMs()`) → renders in `< 16ms`!
     4. Call `services.danmaku.send({ cid: session.partId, videoId: session.videoId, bvid: session.videoId, text: trimmed, timeMs, color, mode })`.
     5. On success: swap synthetic `id` to returned `result.dmid`, show HUD toast `"弹幕已发送"` (or `"已发送（已开启弹幕）"`).
     6. On failure: show mapped Chinese error message (`AUTH_REQUIRED` / `-101` → `"请先登录 B 站账号"`, `36703` → `"发送过于频繁，请稍后再试"`, `36704` → `"该视频禁止发送弹幕"`, `36701`/`36702` → `"弹幕内容或长度不符合规范"`, fallback `"弹幕发送失败，请重试"`), and return `{ ok: false, draft: trimmed, needsLogin }` so `DanmakuComposer` restores the unsent draft text into the input!

---

## 4. Unified Favorite Modal Contract (Cross-Engineer Boundary!)

To keep Dev 2 and Dev 3 **100% file-disjoint**, **Dev 3** owns `apps/web/src/components/video/FavoritePickerDialog.vue` with this **FROZEN** interface, and **Dev 2** mounts it inside `VideoDetailView.vue`:

```ts
// Frozen component path: @/components/video/FavoritePickerDialog.vue (Owned by Dev 3)
interface FavoritePickerDialogProps {
  open: boolean
  videoId: string
  aid?: number | null
  favoriteFolders: FavoriteFolderOption[] // existing local folder tree options
  localCheckedIds: string[]               // local folder nodeIds currently containing videoId
  localPending?: boolean
  localMessage?: string
}
interface FavoritePickerDialogEmits {
  close: []
  saveLocal: [payload: { addNodeIds: string[]; removeNodeIds: string[] }]
  cloudChanged: [payload: { favorited: boolean; delta: number }]
}
```
- **Local block**: uses `UiCheckbox` multi-select across `favoriteFolders`; submitting calls `saveLocal` with diff (`addNodeIds`, `removeNodeIds`).
- **Cloud block**: when authenticated, loads `services.cloudFavorites.folders({ videoId, aid })`, pre-checks `favState === true` with `UiCheckbox`, shows private lock badge & media count, submits `services.cloudFavorites.deal(...)`, emits `cloudChanged({ favorited, delta })` optimistically and rolls back cleanly on error! When anonymous, displays concise `"登录后可同步到 B 站云端收藏夹"` + `"去登录"` button (navigating to `/login` without losing MiniPlayer playback!).

---

## 5. 100% Disjoint File Ownership & Parallel Execution Plan

### Strict Disjoint Ownership Matrix (Zero File Overlap!)

| Engineer | Role / Scope | Owned Files (Exclusive Write Access) |
| :--- | :--- | :--- |
| **Dev 1** (`kubuntu-rust-engineer`) | Rust Core + Host APIs (`cloudFavorites.*`, `danmaku.send`, `search.videos` filters, `search.users`, batch local favorite summary cache, `test-fixtures` parity & tests) | `native/core/src/domain/catalog.rs`<br>`native/core/src/infrastructure/bilibili.rs`<br>`native/core/tests/bilibili_adapter.rs`<br>`native/host/src/source.rs`<br>`native/host/src/fixture.rs`<br>`native/host/src/host.rs`<br>`native/host/tests/wave1_rpc.rs`<br>`native/host/tests/sprint2_rpc.rs` *(new)* |
| **Dev 3** (`kubuntu-web-engineer-b`) | **Phase 0 Frozen Contracts/Services/Mocks** + Cloud Favorites Store & Page + Unified `FavoritePickerDialog.vue` + Advanced Search Filters & UP Search | `packages/contracts/src/app-methods.ts`<br>`apps/web/src/services/NativeServices.ts`<br>`apps/web/src/services/__tests__/NativeServices.spec.ts`<br>`apps/web/test-support/MockNativeTransport.ts`<br>`apps/web/src/hybrid/__tests__/MockNativeTransport.spec.ts`<br>`apps/web/src/types/app.ts`<br>`apps/web/src/types/danmaku.ts`<br>`apps/web/src/types/cloudFavorites.ts` *(new)*<br>`apps/web/src/stores/cloudFavorites.ts` *(new)*<br>`apps/web/src/stores/catalog.ts`<br>`apps/web/src/components/video/FavoritePickerDialog.vue` *(new)*<br>`apps/web/src/pages/favorites/**`<br>`apps/web/src/pages/search/**` |
| **Dev 2** (`kubuntu-web-engineer-a`) | Persistent Global Mini-Player + Zero-Dropout `WebPipeline` Visibility + Live Danmaku Sending UI + `VideoDetailPage` Stage Docking & `FavoritePickerDialog` Wiring | `apps/web/src/playback/WebPipeline.ts`<br>`apps/web/src/playback/pipeline.worker.ts`<br>`apps/web/src/playback/__tests__/webPipeline.spec.ts`<br>`apps/web/test-support/mockWebPipeline.ts`<br>`apps/web/src/stores/player.ts`<br>`apps/web/src/App.vue`<br>`apps/web/src/components/app-shell/AppShell.vue`<br>`apps/web/src/components/app-shell/PageFrame.vue`<br>`apps/web/src/components/media/MiniPlayerBar.vue` *(new)*<br>`apps/web/src/components/media/MediaPlayer.vue`<br>`apps/web/src/components/media/WebVideoSurface.vue`<br>`apps/web/src/components/media/__tests__/WebVideoSurface.spec.ts`<br>`apps/web/src/components/player/DanmakuComposer.vue` *(new)*<br>`apps/web/src/components/player/DanmakuOverlay.vue`<br>`apps/web/src/components/player/DanmakuPanel.vue`<br>`apps/web/src/pages/player/**`<br>`apps/web/src/pages/video-detail/**`<br>`apps/web/src/pages/__tests__/playerUi.spec.ts`<br>`apps/web/src/pages/__tests__/videoDetailIntegration.spec.ts`<br>`apps/web/src/pages/__tests__/pageHooks.spec.ts` |

### Recommended Orchestration Sequence (Zero Conflicts, Instant Green Typecheck!)
1. **Create branch**: `git checkout -b sprint/2-miniplayer-cloud-search` on `kubuntu`.
2. **Wave 1 (Parallel)**:
   - **Dev 1** starts immediately on all Rust crates (`native/**`).
   - **Dev 3 — Step 3A (First 5 min, atomic commit)**: Land the frozen TS contracts (`packages/contracts/src/app-methods.ts`), types (`types/app.ts`, `types/danmaku.ts`, `types/cloudFavorites.ts`), `NativeServices.ts`, `MockNativeTransport.ts`, and `FavoritePickerDialog.vue` (full or interface-complete).
3. **Wave 2 (Full Parallel — Zero Contention)**:
   - **Dev 1** continues & finishes Rust unit + host RPC tests (`cargo test --workspace` + `--features test-fixtures`).
   - **Dev 2** builds Persistent Mini-Player, `WebPipeline` visibility pause/resume, `DanmakuComposer` + `DanmakuOverlay` `isSelf`, and `VideoDetailPage` docking/modal integration — with green `vue-tsc` & `vitest` from second 1!
   - **Dev 3 — Step 3B** builds `stores/cloudFavorites.ts`, `FavoritePickerDialog.vue`, `FavoritesPage` Cloud tab + Import to Local, and `SearchPage` Filters + UP Search + unit tests.
4. **Wave 3 (Verification Gate before Architect Review & QA)**:
   - `cargo test --workspace`
   - `cargo test -p miaobb-native-host --features test-fixtures`
   - `npm --prefix apps/web run check:architecture`
   - `npm --prefix apps/web run check:ui-rules`
   - `npm --prefix apps/web test`
   - `npm --prefix apps/web run build`

---

## 6. Verification Checklist (Architect Merge Gate)

Before merging `sprint/2-miniplayer-cloud-search` to `main`, Chief Architect will audit `git diff main...HEAD` against:
- [ ] Zero `unsafe` in `native/core`; all new Bilibili structs use `#[serde(default)]` & null-safe deserializers.
- [ ] `test-fixtures` builds and passes all RPC tests cleanly.
- [ ] `WebPipeline` visibility `false` closes every queued `VideoFrame`, pauses video worker loop, keeps audio + EQ + Vocal Separation 2.2.0 running without resetting `epoch` or `AudioWorklet`; visibility `true` restarts ONLY `VideoSampleSink` from current `PresentationClock` position with zero audio stutter.
- [ ] `MediaPlayer` in `App.vue` renders `#plugin-detail` via `defineAsyncComponent` (zero `<RouterView>` recursion), teleports cleanly to active `dockHost` or `body`, and stops `DanmakuOverlay` rAF loop + shortcuts when in background mode.
- [ ] Background Auto-Next switches track silently without hijacking current route; clicking `×` on `MiniPlayerBar` unmounts `<MediaPlayer>` and stops/releases resources cleanly.
- [ ] `AppShell` hides topbar `<Play />` when `MiniPlayerBar` is visible; `PageFrame` adds dynamic `--mini-player-offset` bottom padding (`>= 8px` clearance) without reflowing `.content` height.
- [ ] `DanmakuOverlay` injects `isSelf` bullets in `<= 50ms` with white border WITHOUT wiping currently flying bullets; focus inside `DanmakuComposer` blocks player shortcuts and locks overlay controls visible.
- [ ] `SearchPage` uses a monotonic request-version guard so rapid filter/tab switches never render stale results; UP follow button stops event propagation and rolls back on failure.
- [ ] `check:architecture`, `check:ui-rules`, `vue-tsc`, `vitest`, and `cargo test` all pass with ZERO warnings/errors.
