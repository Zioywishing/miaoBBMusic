# MiaoMusic Sprint 10 (Milestone v1.0) Technical Architecture Spec (Draft)

- **Status**: Pre-Planning Draft (move to `docs/sprints/sprint-10-tech-spec.md` once `sprint/10-v1-mobile-richtext-memory` branches from `main`)
- **Author**: Chief Architect (`studio-architect`)
- **Target Branch**: `sprint/10-v1-mobile-richtext-memory`
- **Aligned Docs**:
  - `docs/sprints/product-principles.md` (v2.0 Laws 1–5)
  - `scratch/sprint-10-prd-draft.md`
- **Inspected Baseline on `kubuntu` (Read-Only)**:
  - `WebPlaybackService.kt` (39 lines), `NativeTools.kt` (21 lines), `MainActivity.kt` (64 lines), `mobile_playback_state.dart` (41 lines), `webview_host_page.dart`, `AndroidManifest.xml`, `network_security_config.xml` (cleartext allowed ONLY for `127.0.0.1`/`localhost`; `minSdk = 26`).
  - `MobileHost.ts`, `useMobileNavigation.ts`, `useWebPlayerPage.ts` (`dispatchMediaCommand` 250ms dedup + `mediaCommand` + `publishSystemMedia`).
  - `richText.ts`, `CommentItem.vue`, `CommentSection.vue`, `VideoDetailView.vue`, `VideoInteractBar.vue` (clipboard fallback).
  - `HistoryPageView.vue` (leftover `.remove-history` dead CSS), `WatchLaterView.vue` (leftover `<template #actions>` cover remove overlay despite `menu-remove-label="移出稍后再看"`), `SettingsPageView.vue`.

---

## 0. Architectural Invariants (Milestone v1.0 Merge Gates)

1. **Law 1 — Plugin-First Purity**: Zero DSP code in Core; Per-Video Practice Memory stores strictly generic `audioSceneId?: string` (Sprint 9 plugin-agnostic scene ID) — **0** `org.miaobb.*` references in Core or Rust.
2. **Law 5 — Zero-I/O Default-OFF Gating**: `rememberPerVideoPractice` defaults to **`false`** in SQLite `AppSettings.extra`. When `false`: **0** calls to `practiceMemory.get`, **0** calls to `practiceMemory.save`, **0** automatic overrides of playback rate, audio chain, or subtitle offset.
3. **Security & Redaction**:
   - Zero `v-html` in rich-text descriptions/comments; strict protocol allowlist (`https:` / `http:` only; `javascript:`, `data:`, `file:`, `vbscript:` rendered as inert plain text).
   - `diagnostics.summary` & `formatDiagnosticSummary()` strictly allowlisted — automated unit tests assert **0** `SESSDATA`, `bili_jct`, `DedeUserID`, `Cookie`, tokens, usernames, or filesystem paths.
4. **Android Lifecycle Hygiene**: Zero MainThread network/bitmap decode, bounded cover bitmap (`<= 512×512`, single cached entry), `ACTION_AUDIO_BECOMING_NOISY` registered with `Context.RECEIVER_NOT_EXPORTED` on API 33+ and guaranteed unregistered in `onDestroy()`, `ExecutorService.shutdownNow()` in `onDestroy()`, zero WakeLock leaks, zero double-fires with Web `MediaSession` (unified 250ms dedup).
5. **Codebase Guardrails**: `#![forbid(unsafe_code)]`, `#[serde(default)]`, `check:architecture`, `check:ui-rules` (0 `box-sizing`, 0 `backdrop-filter`, 0 `v-html`), 60fps (`rAF p99 <= 20ms`, `0` long tasks `> 50ms`, `<= 15%` heap delta across 50 navigations).

---

## 1. Pillar 1 — Android Native Lockscreen, Notification, Bluetooth Controls & `ACTION_AUDIO_BECOMING_NOISY`

### 1.1 Critical Upfront Catches Found in Existing Kotlin/Dart Code

1. **`NativeTools.kt:16` Float Truncation Bug**:
   - Currently `is Number -> update.putExtra(key as String, value.toLong())` truncates Dart `double` (`playbackRate: 0.75`) to `0L`!
   - **Fix**: Match `is Float -> update.putExtra(key as String, value)` and `is Double -> update.putExtra(key as String, value.toFloat())` **BEFORE** `is Number -> update.putExtra(key as String, value.toLong())`!
2. **`NativeTools.command(...)` Main-Thread Safety**:
   - Flutter `MethodChannel.invokeMethod` MUST execute on Android's Main Looper (`Handler(Looper.getMainLooper())`). Wrap `NativeTools.command(command, position)` with main-looper posting if `Looper.myLooper() != Looper.getMainLooper()`.
3. **Cover URL Loopback vs HTTPS Policy**:
   - `network_security_config.xml` permits cleartext strictly for `127.0.0.1` and `localhost` (where Rust `NativeMediaGateway` serves proxied Bilibili covers with `Referer`), and requires HTTPS elsewhere.
   - `WebPlaybackService.kt` cover fetcher MUST allow `https://` AND loopback `http://127.0.0.1` / `http://localhost`, while rejecting all other schemes/hosts (`http://example.com`, `file://`, `content://`).

### 1.2 Web → Dart → Kotlin Playback State Contract

1. **`apps/web/src/hybrid/MobileHost.ts`**:
   ```ts
   export type MobileMediaCommand = 'play' | 'pause' | 'stop' | 'seek' | 'next' | 'prev'

   export interface MobilePlaybackPayload {
     attached: boolean
     playing: boolean
     buffering: boolean
     title: string
     artist: string
     positionMs: number
     durationMs: number
     playbackRate: number
     canNext: boolean
     canPrev: boolean
     coverUrl: string
   }
   ```
   - Keep `publishMobilePlayback(session, attached, playing, extras?: { playbackRate?: number; canNext?: boolean; canPrev?: boolean; coverUrl?: string })` backwards-compatible for existing call sites/tests!
2. **`apps/web/src/types/app.ts`**:
   - Add optional `rate?: number` on `PlayerSession` (kept in sync by `useWebPlayerPage.ts` whenever `rate` mutates or snapshot updates).
3. **`apps/web/src/app/navigation/useMobileNavigation.ts`**:
   - Read `useQueueStore()` (`items.length`, `currentIndex`) & `useMediaStore()` (`resolveUrl(player.session?.coverId)`) alongside `usePlayerStore()`.
   - Compute:
     - `canPrev = queueStore.currentIndex > 0`
     - `canNext = queueStore.currentIndex >= 0 && queueStore.currentIndex < queueStore.items.length - 1`
     - `playbackRate = player.session?.rate ?? 1`
     - `coverUrl = player.session?.coverId ? mediaStore.resolveUrl(player.session.coverId) : ''`
   - Watch `[app.ready, router.currentRoute.value.path, player.session?.sessionId, player.session?.coverId, player.session?.rate, player.playbackIntent, player.session?.playing, player.attached, queueStore.currentIndex, queueStore.items.length]` to publish state cleanly on transitions (zero 60fps spam!).
4. **`apps/mobile/lib/host/mobile_playback_state.dart`**:
   - Extend `decodeMobilePlaybackState(String text)` backwards-compatibly:
     - Optional `playbackRate`: finite `num` -> clamped `[0.25, 4.0]` as `double`, default `1.0`.
     - Optional `canNext`: `bool`, default `false`.
     - Optional `canPrev`: `bool`, default `false`.
     - Optional `coverUrl`: `String` (`<= 2048` chars), default `''`.
   - Unit-test all valid/invalid/default cases in `apps/mobile/test/mobile_playback_state_test.dart`.

### 1.3 `WebPlaybackService.kt` Full Design

1. **`MediaSession.Callback`**:
   - Add `override fun onSkipToNext() { NativeTools.command("next") }` and `override fun onSkipToPrevious() { NativeTools.command("prev") }`.
2. **Dynamic `PlaybackState` Actions & Real Speed**:
   - Base actions: `ACTION_PLAY or ACTION_PAUSE or ACTION_PLAY_PAUSE or ACTION_STOP or ACTION_SEEK_TO`.
   - Add `ACTION_SKIP_TO_NEXT` iff `canNext == true`; add `ACTION_SKIP_TO_PREVIOUS` iff `canPrev == true`.
   - Speed: `if (playing && !buffering) playbackRate else 0f` (where `playbackRate = intent.getFloatExtra("playbackRate", 1f).coerceIn(0.25f, 4f)`).
3. **Interactive Notification Actions & Real Artist**:
   - Support internal service control actions via `PendingIntent.getService(..., FLAG_IMMUTABLE or FLAG_UPDATE_CURRENT)`:
     - `ACTION_CMD_PREV` -> `NativeTools.command("prev")`
     - `ACTION_CMD_PLAY` -> `NativeTools.command("play")`
     - `ACTION_CMD_PAUSE` -> `NativeTools.command("pause")`
     - `ACTION_CMD_NEXT` -> `NativeTools.command("next")`
   - Handle these action intents at the top of `onStartCommand` (returning `START_NOT_STICKY` without stopping the service or clobbering metadata!).
   - Notification text: `setContentTitle(title.ifBlank { "MiaoMusic" })`, `setContentText(artist.ifBlank { statusFallback })`, `setSubText(if (buffering) "缓冲中" else null)`, `setLargeIcon(cachedCoverBitmap)`.
   - Add `Notification.Action` entries dynamically (Prev if `canPrev`, Pause/Play, Next if `canNext`) and call `Notification.MediaStyle().setMediaSession(session.sessionToken).setShowActionsInCompactView(*compactIndices)`.
4. **Async Bounded Cover Art Loader (`<= 512×512`, Background IO Thread)**:
   - Single-thread `ExecutorService` (`Executors.newSingleThreadExecutor()`), `Handler(Looper.getMainLooper())`, `AtomicLong coverGeneration`, `@Volatile var destroyed = false`.
   - Store `lastCoverUrl: String = ""` and `lastCoverBitmap: Bitmap? = null` (single cached entry — 0 unbounded growth!).
   - URL validator `isAllowedCoverUrl(raw: String)`: `Uri.parse(raw)` -> allow `scheme == "https"` OR `(scheme == "http" && host in setOf("127.0.0.1", "localhost"))`.
   - When `coverUrl` changes:
     - Increment `coverGeneration`.
     - If blank or disallowed -> clear `lastCoverUrl` & `lastCoverBitmap = null`.
     - Otherwise submit to executor: `HttpURLConnection` (`connectTimeout = 4000`, `readTimeout = 4000`, `instanceFollowRedirects = false`, cap stream read `<= 2 MB`), two-pass `BitmapFactory.decodeByteArray` (`inJustDecodeBounds = true` -> compute power-of-two `inSampleSize` so `max(w, h) <= 512` -> decode with `inPreferredConfig = Bitmap.Config.RGB_565`).
     - Post result to `mainHandler`: if `!destroyed && gen == coverGeneration.get() && currentAttached`, set `lastCoverBitmap = bmp` and re-apply `session.setMetadata(...)` (including `METADATA_KEY_ALBUM_ART`) + `NotificationManager.notify(8301, buildNotification(...))`.
     - On any network/decode failure: silently keep `null` cover (0 crashes, 0 playback disruption).
5. **`ACTION_AUDIO_BECOMING_NOISY` BroadcastReceiver (0 Leaks)**:
   - Dynamic `BroadcastReceiver` dispatching `NativeTools.command("pause")` on `AudioManager.ACTION_AUDIO_BECOMING_NOISY`.
   - Register when `playing == true` (guarded by `noisyRegistered` boolean); unregister when `!playing` AND unconditionally in `onDestroy()` wrapped in `runCatching`.
   - On `Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU` (API 33+): `registerReceiver(noisyReceiver, filter, Context.RECEIVER_NOT_EXPORTED)`; below API 33: `registerReceiver(noisyReceiver, filter)`.
6. **Cleanup in `onDestroy()`**:
   - `destroyed = true`, `coverGeneration.incrementAndGet()`, `coverExecutor.shutdownNow()`, unregister `noisyReceiver` if registered, `wake?.let { if (it.isHeld) it.release() }; wake = null`, `lastCoverBitmap = null`, `session.isActive = false`, `session.release()`.

### 1.4 Web Single-Source 250ms Dedup (`useWebPlayerPage.ts`)

- Upgrade `mediaCommand(command: MobileMediaCommand, positionMs?: number)`:
  - `'seek'` -> `if (positionMs !== undefined && Number.isFinite(positionMs)) void actions.seek(positionMs)`
  - `'play' | 'pause' | 'stop' | 'next' | 'prev'` -> call `dispatchMediaCommand(command, 'native')` (sharing the exact 250ms `lastMediaKeyAt` / `lastMediaKeyGroup` dedup window with `navigator.mediaSession` `'session'` and Electron `'desktop'`!).
- Sync `store.session.rate = rate.value` whenever `rate` changes so `useMobileNavigation.ts` pushes real `playbackRate` (`0.75x`, `1.25x`, etc.) immediately to Android `WebPlaybackService` AND Desktop/Web `navigator.mediaSession.setPositionState`!

---

## 2. Pillar 2 — Shared `richText.ts` (`BV`/`av` + Safe `https://`), Description Rich-Text & Comment 1-Tap `复制`

### 2.1 Shared Clipboard Utility (`apps/web/src/utils/clipboard.ts`)

```ts
export async function copyTextToClipboard(text: string): Promise<boolean>
```
- Primary: `navigator.clipboard?.writeText(text)`.
- Fallback: off-screen `readonly` `<textarea>` + `select()` + `document.execCommand('copy')` + guaranteed `.remove()` in `finally`.
- Used cleanly by `CommentItem.vue` AND `SettingsPageView.vue` (`复制诊断摘要`).

### 2.2 Extended Pure Tokenizer (`apps/web/src/components/comments/richText.ts`)

```ts
export type CommentSegment =
  | { type: 'text'; text: string }
  | { type: 'emote'; text: string; url: string }
  | { type: 'mention'; text: string; name: string }
  | { type: 'timestamp'; text: string; ms: number }
  | { type: 'videoRef'; text: string; videoId: string }
  | { type: 'link'; text: string; href: string }

export interface ParseRichTextOptions {
  emotes?: Record<string, CommentEmoteInfo>
  allowLinks?: boolean       // default false for comments, true for video descriptions
  allowVideoRefs?: boolean   // default true
}
```
Backwards-compatible signature: `parseCommentRichText(content: string, emotesOrOptions?: Record<string, CommentEmoteInfo> | ParseRichTextOptions): CommentSegment[]` (still accepts legacy `emotes` map as 2nd argument so 100% of existing callers/tests pass unchanged!).

**Exact Token Precedence & Security Rules at Index `pos`**:
1. **URL Prefix (`/^https?:\/\/[^\s\u3000<>"'“”‘’]+/i`)**:
   - Strip trailing sentence punctuation (`[.,;:!?)\]】》」』]+`, preserving balanced `)`).
   - Validate via `new URL(candidate)`: require `protocol === 'https:' || protocol === 'http:'` (100% blocks `javascript:`, `data:`, `vbscript:`, `file:`).
   - Check if URL is a Bilibili video link (`/(?:^|\.)bilibili\.com\/video\/(BV1[0-9A-Za-z]{9}|av[1-9]\d{3,11})/i`):
     - If `allowVideoRefs`: emit `{ type: 'videoRef', text: matchedId, videoId: normalizedId }` (in-app navigation!).
   - Otherwise, if `allowLinks`: emit `{ type: 'link', text: candidate, href: parsed.href }`.
   - Otherwise (`!allowLinks`, e.g. comment text): consume as plain `'text'` (keeps timestamps inside URLs from falsely tokenizing!).
2. **Emote** (`[name]`): exact existing logic when `emotes` present.
3. **Standalone Video Reference (`allowVideoRefs !== false`)**:
   - Boundary check BEFORE `pos`: must be start-of-string OR `!ASCII_WORD_CHAR.test(content[pos - 1])` (prevents `save12345` or `ABV1xxxxxxxxx` false positives!).
   - Match `^(BV1[0-9A-Za-z]{9})(?![0-9A-Za-z_])` -> `videoId = match[1]` (case-preserved 12-char BV).
   - Or match `^(av[1-9]\d{3,11})(?![0-9A-Za-z_])` (case-insensitive) -> `videoId = match[1].toLowerCase()`.
4. **Timestamp** (`HH:MM:SS` / `MM:SS`): exact existing logic.
5. **Mention** (`@username`): exact existing logic.

### 2.3 Video Description Integration (`VideoDetailView.vue` + `video-detail/index.vue`)

- Replace `<p>{{ detail.description }}</p>` (both Desktop and Mobile `简介` `<UiAccordion>`) with `parseCommentRichText(detail.description, { allowLinks: true, allowVideoRefs: true })` rendered inside `<p class="description-body">` (`white-space: pre-wrap; overflow-wrap: anywhere;`):
  - `timestamp` -> `<button type="button" class="rich-timestamp" @click="handleTimestampSeek(seg.ms)">{{ seg.text }}</button>`
  - `videoRef` -> `<button type="button" class="rich-video-ref" @click="emit('openVideo', seg.videoId)">{{ seg.text }}</button>`
  - `link` -> `<a class="rich-link" :href="seg.href" target="_blank" rel="noopener noreferrer">{{ seg.text }}</a>`
  - `text` / `mention` -> safe Vue text interpolation (`0` `v-html`!).
- Ensure `CommentSection.vue` + `CommentItem.vue` wire `@open-video="emit('openVideo', $event)"` (or `router.push('/video/' + encodeURIComponent(videoId))`) so clicking `BV`/`av` in comments ALSO jumps directly in-app!

### 2.4 Comment 1-Tap `复制` Action (`CommentItem.vue`)

- In `CommentItem.vue` footer action row (for both root comments and sub-replies), add quiet borderless text button `复制` (`data-testid="comment-copy-btn"`, `min-height: 2.5rem` / `2.75rem` on `<= 600px`, zero extra icon clutter):
  - Calls `copyTextToClipboard(comment.content)` -> toggles local `copied` state to `已复制` for `1500ms` (timer cleared in `onBeforeUnmount` — zero leaks!).

---

## 3. Pillar 3 — Opt-In Per-Video Practice Memory (`rememberPerVideoPractice: false`)

### 3.1 SQLite Storage & Validation (`native/core/src/infrastructure/storage/sqlite.rs`)

```rust
pub const PER_VIDEO_PRACTICE_STATE_KEY: &str = "per_video_practice_v1";
pub const MAX_PRACTICE_MEMORY_ENTRIES: usize = 100;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredPracticeMemory {
    pub scope_key: String, // "{videoId}::{partId}" or "{videoId}"
    pub video_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playback_rate: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_scene_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle_offset_ms: Option<i32>,
    pub updated_at: u64,
}
```
- **Sanitization**:
  - `playback_rate`: optional finite `f64`, clamped `[0.5, 2.0]`, rounded to 2 decimals; treated as default (`None`) if `(rate - 1.0).abs() < 0.005`.
  - `audio_scene_id`: optional single-line sanitized string `1..=64` chars (generic ID only — never validated against hardcoded plugin IDs!).
  - `subtitle_offset_ms`: optional `i32`, clamped `[-5000, 5000]`; treated as default (`None`) if `== 0`.
  - **Auto-Prune Default Entries**: If all 3 fields normalize to `None`, remove `scope_key` from the map and return `Ok(None)`!
  - **100-Entry LRU Eviction**: On save, if `map.len() > 100`, evict lowest `(updated_at, scope_key)` entries until `map.len() == 100`.

### 3.2 RPCs & Settings Switch (`native/host/src/host.rs`, `packages/contracts/src/app-methods.ts`)

| RPC Method | Request | Response |
| :--- | :--- | :--- |
| `practiceMemory.get` | `{ videoId: string; partId?: string }` | `{ item: PracticeMemoryDto \| null }` |
| `practiceMemory.save` | `{ videoId: string; partId?: string; playbackRate?: number \| null; audioSceneId?: string \| null; subtitleOffsetMs?: number \| null }` | `{ item: PracticeMemoryDto \| null }` |
| `practiceMemory.clear` | `{ videoId?: string; partId?: string }` | `{ cleared: number }` |

- `SETTINGS_FEATURE_DEFAULTS`: add `("rememberPerVideoPractice", false)`.
- `SETTINGS_EXTRA_KEYS` + `is_bool_settings_key`: add `"rememberPerVideoPractice"`.
- Settings UI (`播放体验` group in `SettingsPageView.vue`): `单曲练唱记忆` / `按视频记住上次使用的倍速、声效场景与字幕偏移` (default `false`).

### 3.3 Playback Lifecycle & Race-Free Restoration (`useWebPlayerPage.ts`)

1. **Strict Law 5 Gate**: When `!settingsStore.rememberPerVideoPractice`, **zero** calls to `practiceMemory.get` and **zero** calls to `practiceMemory.save`.
2. **Restore Flow** (`restorePracticeMemory(videoId, partId)`):
   - Guarded by monotonic `practiceMemoryToken++` and `restoringPracticeMemory = true` (prevents save echo!).
   - Runs after `open()` succeeds for the target `(videoId, partId)`:
     - Fetch `const saved = await services.practiceMemory.get({ videoId, partId })`.
     - Re-check `mounted && token === practiceMemoryToken && settingsStore.rememberPerVideoPractice && store.session?.videoId === videoId && store.session?.partId === partId`.
     - If `!saved`: if `rateRestoredFromMemory` was true from the previous track, reset rate cleanly to `1.0` and set `rateRestoredFromMemory = false`; return.
     - Track `let restoredAny = false`:
       - If `saved.playbackRate && Math.abs(saved.playbackRate - 1) >= 0.005`: call `await actions.setRate(saved.playbackRate)`; `rateRestoredFromMemory = true`; `restoredAny = true`.
       - If `settingsStore.showSubtitles && saved.subtitleOffsetMs`: call `subtitlesStore.setOffsetMs(saved.subtitleOffsetMs)`; `restoredAny = true`.
       - If `saved.audioSceneId`: ensure `audioScenesStore.items` loaded (`services.audioScenes.list()`), find scene by `id`; if found, resolve against `services.plugins.list()` via `resolveApplicableSceneNodes(scene, installed.items)` and if `applicable.length > 0`, apply via `actions.setNodes(applicable)` and set `restoredAny = true` (if scene deleted or plugins disabled -> silently ignore, 0 errors!).
     - If `restoredAny`: `showHudToast('已恢复单曲练习设置', 1_800)`.
3. **Save Flow** (`scheduleSavePracticeMemory()`):
   - No-op if `!settingsStore.rememberPerVideoPractice || restoringPracticeMemory || !store.session`.
   - Debounced `350ms` (timer cleared on video/part switch and `onBeforeUnmount`).
   - Resolves `matchedSceneId = audioScenesStore.items.find(s => isSceneMatchingActiveNodes(s, nodes.value))?.id ?? null`.
   - Calls `services.practiceMemory.save({ videoId, partId, playbackRate: rate.value, audioSceneId: matchedSceneId, subtitleOffsetMs: settingsStore.showSubtitles ? subtitlesStore.offsetMs : 0 })`.

---

## 4. Pillar 4 — v1.0 Pure Cover Final Sweep & Redacted `关于与诊断`

### 4.1 Final Pure Cover Sweep (`HistoryPageView.vue`, `WatchLaterView.vue`)

1. **`apps/web/src/pages/favorites/components/WatchLaterView.vue`**:
   - Delete `<template #actions>` (lines 154–166) inside `<VideoTile>` — valid Watch Later tiles ALREADY pass `menu-remove-label="移出稍后再看"` + `@menu-remove="emit('remove', video.videoId)"` to the singleton `···` `VideoTileContextMenu`!
   - Keep the inline `×` remove button ONLY on `<article class="invalid-tile">` (inaccessible/deleted videos that do not render `<VideoTile>`). Scope `.remove-video` CSS cleanly to `.invalid-actions .remove-video`.
2. **`apps/web/src/pages/history/components/HistoryPageView.vue`**:
   - Delete dead `.remove-history` CSS rules (lines 149–157, 166) and any unused icon imports (`Trash2`/`X` if not used by filter/clear).

### 4.2 Redacted `diagnostics.summary` & Frame-07 `关于与诊断`

1. **Rust RPC (`native/host/src/host.rs` — `diagnostics.summary`)**:
   - Returns **strictly allowlisted, privacy-safe aggregate data** (0 paths, 0 cookies, 0 tokens, 0 UIDs, 0 titles):
     ```json
     {
       "appName": "MiaoMusic",
       "appVersion": "1.0.0",
       "platform": "desktop",
       "storageBytes": 12582912,
       "counts": {
         "folders": 3,
         "favoriteVideos": 42,
         "watchHistory": 18,
         "bookmarks": 5,
         "audioScenes": 2,
         "localLyrics": 1,
         "practiceMemories": 4
       },
       "plugins": [
         { "name": "人声分离", "version": "2.2.0", "enabled": true }
       ]
     }
     ```
2. **Frontend Formatter & Redaction Guard (`apps/web/src/utils/diagnostics.ts`)**:
   - `formatDiagnosticSummary(summary, runtime)`: produces crisp multi-line plain-text summary (version, platform, viewport, theme, installed plugin names/versions, local library counts, cache size).
   - `redactDiagnosticText(raw)`: defense-in-depth regex scrubber stripping any accidental `SESSDATA=...`, `bili_jct=...`, `DedeUserID=...`, `Cookie:...`, `Authorization:...`, `Bearer ...`, Unix `/home/...` / `/Users/...` / `/data/user/...`, or Windows `C:\Users\...` paths!
3. **Settings UI (`SettingsPageView.vue` + `useSettingsPage.ts` + `CommandPalette.vue`)**:
   - At the bottom of `SettingsPageView.vue`: quiet collapsed Frame-07 `<UiAccordion label="关于与诊断" :open="aboutOpen" @toggle="onToggleAbout">`:
     - Lazy-fetches `services.diagnostics.summary()` on first expand (0 startup cost when collapsed!).
     - Renders flat hairline rows (`版本`, `运行环境`, `已安装插件`, `本地数据`) + quiet button `复制诊断摘要` (uses `copyTextToClipboard` -> `已复制` 1.5s feedback).
   - P1 `Ctrl+K`: add command `关于与诊断` (`keywords: ['about', 'diagnostics', 'version', '关于', '诊断', '版本']`) navigating to `/settings?section=about` (which auto-expands and scrolls smoothly to `关于与诊断`!).

---

## 5. 100% Disjoint 4-Engineer File Ownership & Wave Plan

**Zero file overlaps across all 4 engineers.** Run **Wave 1 (Dev 1 + Dev 2 + Dev 3A in parallel)** → **Wave 2 (Dev 3B)**!

| Engineer | Wave | Exclusive File Ownership |
| :--- | :---: | :--- |
| **Dev 1** (`kubuntu-rust-engineer`) | Wave 1 | `native/core/src/infrastructure/storage/sqlite.rs`, `native/host/src/host.rs`, `native/host/tests/sprint10_rpc.rs` |
| **Dev 2** (`kubuntu-android-flutter-engineer`) | Wave 1 | `apps/mobile/android/app/src/main/kotlin/com/miaobb/music/miaobbmusic_mobile/WebPlaybackService.kt`, `apps/mobile/android/app/src/main/kotlin/com/miaobb/music/miaobbmusic_mobile/NativeTools.kt`, `apps/mobile/lib/host/mobile_playback_state.dart`, `apps/mobile/test/mobile_playback_state_test.dart`, `apps/web/src/hybrid/MobileHost.ts`, `apps/web/src/app/navigation/useMobileNavigation.ts` |
| **Dev 3A** (`kubuntu-web-engineer` — Contracts, Settings, Diagnostics, Pure Covers, `Ctrl+K`) | Wave 1 | `packages/contracts/src/app-methods.ts`, `apps/web/src/services/NativeServices.ts`, `apps/web/test-support/MockNativeTransport.ts`, `apps/web/src/types/app.ts`, `apps/web/src/stores/settings.ts`, `apps/web/src/utils/clipboard.ts`, `apps/web/src/utils/diagnostics.ts`, `apps/web/src/utils/__tests__/diagnostics.spec.ts`, `apps/web/src/pages/settings/components/SettingsPageView.vue`, `apps/web/src/pages/settings/hooks/useSettingsPage.ts`, `apps/web/src/pages/settings/index.vue`, `apps/web/src/pages/history/components/HistoryPageView.vue`, `apps/web/src/pages/favorites/components/WatchLaterView.vue`, `apps/web/src/components/command/commandRegistry.ts`, `apps/web/src/components/command/CommandPalette.vue` |
| **Dev 3B** (`kubuntu-web-engineer` — RichText, Description, Comment Copy, Practice Memory Playback, Mobile Next/Prev) | Wave 2 | `apps/web/src/components/comments/richText.ts`, `apps/web/src/components/comments/__tests__/richText.spec.ts`, `apps/web/src/components/comments/CommentItem.vue`, `apps/web/src/components/comments/CommentSection.vue`, `apps/web/src/pages/video-detail/components/VideoDetailView.vue`, `apps/web/src/pages/video-detail/index.vue`, `apps/web/src/pages/player/hooks/useWebPlayerPage.ts`, `apps/web/src/pages/__tests__/sprint10Features.spec.ts` |

### Interface Freeze Checklist (Wave 1 → Wave 2 Handoff)
- **Dev 2 → Dev 3B**: `MobileMediaCommand = 'play' | 'pause' | 'stop' | 'seek' | 'next' | 'prev'` (`@/hybrid/MobileHost`).
- **Dev 3A → Dev 3B**:
  - `PlayerSession.rate?: number` (`@/types/app`)
  - `settingsStore.rememberPerVideoPractice` (boolean, default `false`)
  - `services.practiceMemory.{get, save, clear}` (`@/services/NativeServices`)
  - `copyTextToClipboard(text: string): Promise<boolean>` (`@/utils/clipboard`)

---

## 6. Verification & v1.0 Milestone Acceptance Matrix

1. **Rust (`cargo test --workspace` + `--features test-fixtures`)**:
   - `sprint10_rpc.rs`: `practiceMemory.{get,save,clear}` clamping/auto-prune-on-default/100-LRU eviction; `rememberPerVideoPractice: false` default; `diagnostics.summary` returns version/counts/plugins with **0** credential/path keys.
2. **Flutter / Android (`flutter test` + Gradle debug/release APK + real Xiaomi Pad 5 Pro)**:
   - `mobile_playback_state_test.dart`: valid/default/clamped `playbackRate`, `canNext`, `canPrev`, `coverUrl`, oversized-payload rejection.
   - Real Xiaomi Pad 5 Pro check: notification & lockscreen cover + artist + Prev/Play-Pause/Next actions, `0.75x` rate sync, Bluetooth/notification next/prev with 0 double-fire, `ACTION_AUDIO_BECOMING_NOISY` pause, 0 Receiver/WakeLock/Logcat leaks.
3. **Web (`vitest`, `check:architecture`, `check:ui-rules`, `vue-tsc`, `vite build`)**:
   - `richText.spec.ts`: `BV1...`, `av...` (no `save12345` false match), `https://` URLs (in-app Bilibili URL upgrade, `javascript:`/`data:`/`file:` rejected), timestamps, emotes, mentions, 0 `v-html`.
   - `diagnostics.spec.ts`: adversarial input containing `SESSDATA`, `bili_jct`, `Cookie`, `Bearer`, `/home/miaospring`, `/data/user/0` yields **0** leaks.
   - `sprint10Features.spec.ts`: description timestamp seek + BV in-app jump; comment `复制` -> `已复制`; `rememberPerVideoPractice: false` -> 0 RPCs, `true` -> restore rate/scene/offset + graceful missing-scene skip + rate reset on unmemorized video; `MobileMediaCommand` `'next'`/`'prev'` unified 250ms dedup; `WatchLaterView` & `HistoryPageView` 0 cover delete overlays.
4. **v1.0 Perf & Multi-Device Gates**: `node tool/perf-audit.mjs` across all 12 viewport/theme combinations (`rAF p99 <= 20ms`, `0` long tasks `> 50ms`, `<= 15%` heap delta across 50 navigations) + Linux AppImage + real Xiaomi Pad 5 Pro cold start `<= 850ms`.
