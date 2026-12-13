# MiaoMusic Sprint 8 Technical Architecture Spec (Draft)

- **Document Status**: Pre-Planning Draft (move to `docs/sprints/sprint-8-tech-spec.md` once `sprint/8-dynamics-library-subtitles` branches from `main`)
- **Author**: Chief Architect (`studio-architect`)
- **Target Branch**: `sprint/8-dynamics-library-subtitles` (branched from post-Sprint-7 `main`)
- **PRD Reference**: `sprint-8-prd-draft.md`
- **Constitutional Guardrails**: 100% compliant with `docs/sprints/product-principles.md` (v2.0 Laws 1–5), `AGENTS.md`, `#![forbid(unsafe_code)]` in `native/core`, `check:architecture`, `check:ui-rules`, zero `v-html`, zero `box-sizing` outside `packages/ui/src/styles.css`, zero `backdrop-filter` on scrolling surfaces, zero H5 Fullscreen API, `.media-entry` `<0.1px` stability, and 0 degradation to Vocal Separation 2.2.0 GPU/cache & 60fps A/V sync.

---

## 0. Executive Summary & Critical Upfront Catches

Read-only inspection of `kubuntu` uncovered **6 high-value upfront findings** that save significant rework and prevent subtle runtime bugs:

1. **Cloud Favorites Keyword Backend Half-Wired + Two Critical Race/Threshold Traps**:
   - `native/core/src/infrastructure/bilibili.rs:1890-1910` and `native/host/src/host.rs:649-662` ALREADY accept optional `keyword`. However, Bilibili's `/x/v3/fav/resource/list` expects **`type=0`** (search strictly inside `media_id`) and **`order=mtime`** when `keyword` is provided; `bilibili.rs` must append `("type", "0")` and `("order", "mtime")`.
   - **Race Trap in `useCloudFavoritesPage.ts:78`**: `if (inFlightResources.has(folderId)) return` silently DROPS a newer debounced search query if a slower previous request is still in-flight! Only `'append'` pagination should gate on `inFlightResources`; `'search'` / `'refresh'` / `'initial'` must supersede in-flight calls via `nextResourceToken(folderId)`.
   - **Threshold Flicker Trap**: Never derive the `>= 12` search bar visibility from `bucket.items.length` (which drops to `0–3` during a search!); derive it from `selectedFolder.mediaCount >= 12 || activeKeyword.length > 0` so typing a narrow keyword never makes the search bar vanish!
2. **Local Favorite Pure Covers Already Have `···` Removal Ready**:
   - `apps/web/src/pages/favorites/components/FavoritesPageView.vue:102-121` ALREADY wires `menu-remove-label="从收藏夹移除"` and `@menu-remove="emit('removeVideo', video.videoId)"` into `VideoTileContextMenu` (`···`). Removing `<template #actions>`, unused `Trash2`, and `.remove-video` CSS achieves 100% pure covers cleanly!
3. **Bilingual Subtitle Offset Sign Convention & Compact PiP/Phone Protection**:
   - Sign convention: `offsetMs = +500` delays subtitles by `+0.5s` (`effectiveTime = cue.fromMs + offsetMs`, equivalent to querying `findActiveCueIndex(cues, positionMs - offsetMs)`). **All 4 surfaces** (`SubtitleOverlay`, `SubtitleLyricsPanel` active cue + rendered timestamp, `AudioFocusStage`, and `循环此句` `[fromMs + offsetMs - 200, toMs + offsetMs + 200]`) MUST apply the exact same sign so audio, text, and A-B loop stay 100% locked!
   - Compact PiP (`.is-compact`) & short phone inline stage (`@container player (max-height: 260px)`): hide `.subtitle-secondary` (`display: none`) so UXO's strict single-line ellipsis & zero top-bar collision invariant stays intact!
   - `SubtitleLyricsPanel` pairs secondary cues in **O(log N)** per visible row via binary search at `Math.floor((cue.fromMs + cue.toMs) / 2)` (zero O(N²) loops!).
4. **Sleep Timer `end-of-queue` Must Terminate Deterministically Even When `autoNext === false` or `playMode === 'loop'` / `'shuffle'` / `radioActive`**:
   - If a user picks **"播完当前队列停止"** while `queueStore.autoNext === false` (Law 5 default) or `playMode === 'loop'` or `radioActive === true`, `handleEnded()` must:
     1. Suppress `radioActive` auto-refill while `sleepTimerStore.mode === 'end-of-queue'` (so the queue never grows infinitely!).
     2. If `isLastInQueue` (`queueStore.items.length <= 1 || queueStore.currentIndex < 0 || queueStore.currentIndex >= queueStore.items.length - 1`), intercept BEFORE `single`/`loop`/Tier 2–4 auto-next, stop cleanly, and reset sleep timer to `'off'`.
     3. Otherwise advance deterministically to `currentIndex + 1` (even if `autoNext === false`) until the last item finishes!
5. **Single Source of Truth for Shortcuts (`SHORTCUT_GROUPS`)**:
   - `usePlayerShortcuts.ts` already defines `SHORTCUT_GROUPS` and binds `?` (with zero canvas `?` button!), while `SettingsPageView.vue` currently duplicates an outdated hardcoded `SHORTCUTS` array. Unify `SettingsPageView.vue`, `ShortcutHelpDialog.vue`, and `CommandPalette` (`查看快捷键说明`) onto the single truthful `SHORTCUT_GROUPS` reflecting ONLY real bound listeners (no hallucinated keys).
6. **Escape-Bubble Guard on All New Hairline Filter Inputs**:
   - Apply the Sprint 7 `SubtitleLyricsPanel` lesson across ALL new Sprint 8 filter inputs (`CloudFavoritesView`, `FavoritesPageView`, `PlayerQueuePanel`, `WatchQueuePanel`): on `Escape`, if input is non-empty → `preventDefault()` + `stopPropagation()` + clear; if input is empty → allow `Escape` to bubble so parent drawers/modals close cleanly!

---

## 1. Pillar 1: Universal Plugin #5 — `plugins/dynamics` (`org.miaobb.dynamics`, `stage: 325`)

### 1.1 Plugin Manifest (`plugins/dynamics/plugin.json`)

```json
{
  "manifestVersion": 2,
  "id": "org.miaobb.dynamics",
  "version": "1.0.0",
  "name": "深夜动态与耳机声场",
  "description": "零模型实时深夜软拐点动态压缩（DRC）、Bauer BS2B 耳机自然交叉馈送与人声清澈增强，串联于均衡器与空间混响之间。",
  "sdk": "^1.1.0",
  "entry": "index.mjs",
  "ui": "panel.html",
  "nodes": [
    {
      "id": "dynamics",
      "name": "深夜动态与耳机声场",
      "interface": "web-audio",
      "abi": 1,
      "blockFrames": 4096,
      "ports": {
        "inputs": [{ "id": "in", "kind": "audio" }],
        "outputs": [{ "id": "out", "kind": "audio" }]
      }
    }
  ],
  "files": {}
}
```

### 1.2 5-Plugin Master DAG Ordering (`plugins/dynamics/web/index.js`)

- `createPlan(_context, selection)` validates `selection.nodeId === 'dynamics'` and returns `order: { stage: 325 }`.
- Canonical 5-plugin chain compiled automatically by `apps/web/src/playback/planner.ts`:
  **`separation (200) → pitch (250) → equalizer (300) → dynamics (325) → reverb (350)`**
- Plugin RPC methods in `call(method, payload, context)`:
  - `plugin.settings.get` → normalized `DynamicsSettings`
  - `plugin.settings.set` → persists normalized `DynamicsSettings` under `'configuration'`
  - `plugin.presets.list` → `{ items: DYNAMICS_PRESETS }`
- `createNode`: stateful `createDynamicsProcessor(defaults)`; `dispose()` invokes `processor.reset()`.

### 1.3 Canonical Settings Schema & 4 Curated Presets (`plugins/dynamics/web/dsp.js`)

```ts
export interface DynamicsSettings {
  enabled: boolean        // default: true
  preset: 'bypass' | 'night' | 'headphone' | 'clarity' | 'custom'
  compression: number     // 0..100 (%) — Soft-Knee Night Mode DRC intensity
  crossfeed: number       // 0..100 (%) — Bauer BS2B headphone crossfeed intensity
  clarity: number         // 0..100 (%) — 3 kHz vocal clarity peaking boost (0..+4.0 dB)
  limiter: boolean        // default: true (-1 dBFS C1 soft safety limiter)
}
```

| Preset ID | Label | `compression` (%) | `crossfeed` (%) | `clarity` (%) | Acoustic Goal |
| :--- | :--- | :---: | :---: | :---: | :--- |
| `bypass` | 直通 | `0` | `0` | `0` | Zero-copy bit-exact passthrough (`out === input`) |
| `night` | 深夜听歌 | `70` | `35` | `20` | Narrow quiet/loud gap + gentle headphone intimacy |
| `headphone` | 耳机护耳 | `20` | `80` | `10` | Classic Bauer BS2B 700Hz / 4.5dB fatigue reduction |
| `clarity` | 清晰人声 | `45` | `20` | `75` | Crisp 3 kHz lyric presence at low volume |

Default settings on fresh install: `{ enabled: true, preset: 'night', compression: 70, crossfeed: 35, clarity: 20, limiter: true }`. (Note per Law 5: installing the plugin does NOT auto-insert its node into `WebGraph`; audio stays bit-exact untouched until the user activates it in playback!)

### 1.4 Zero-Allocation Pure CPU Acoustic DSP (`plugins/dynamics/web/dsp.js`)

All typed arrays and state scalars are allocated **once** per processor (re-allocated only on sample-rate change; **0 inner-loop heap allocations**).

1. **Stage 1 — Stereo-Linked Soft-Knee Night Mode DRC** (skipped when `compression <= 0`):
   - Derived from `c = clamp(compression, 0, 100) / 100`:
     - Threshold `T = -10 - 18 * c` dBFS (`-10` to `-28 dBFS`)
     - Ratio `R = 1 + 4.5 * c` (`1:1` to `5.5:1`)
     - Soft Knee `W = 6.0` dB (`halfW = 3.0` dB)
     - Coupled envelope follower: attack `tauAtk = 0.008` s (`alphaAtk = Math.exp(-1 / (0.008 * sr))`), release `tauRel = 0.180` s (`alphaRel = Math.exp(-1 / (0.180 * sr))`), peak-coupled `det = Math.max(Math.abs(L), Math.abs(R))` so L/R image never shifts!
     - Flush denormals: `if (env < 1e-18) env = 0`.
     - Soft-knee gain reduction in dB (`xDb = 20 * Math.log10(env + 1e-12)`):
       - `delta = xDb - T`
       - If `delta <= -halfW`: `grDb = 0`
       - Else if `delta < halfW`: `u = delta + halfW; grDb = (1 / R - 1) * (u * u) / (2 * W)`
       - Else: `grDb = (1 / R - 1) * delta`
     - Auto-Makeup Gain: `makeupDb = Math.min(10, (-T) * (1 - 1 / R) * 0.42)`
     - Linear gain `g = Math.pow(10, (grDb + makeupDb) / 20)` applied identically to `L` and `R`.
2. **Stage 2 — Canonical Bauer BS2B Headphone Crossfeed** (skipped when `crossfeed <= 0`):
   - Pre-allocated ITD ring buffers: `itdBufL = new Float32Array(64)`, `itdBufR = new Float32Array(64)` (covers `250 µs` up to `192 kHz`; at `48 kHz`, `itdSamples = 12`).
   - 1st-order crossfeed low-pass (`fc = 700 Hz`): `lpCoeff = 1 - Math.exp(-2 * Math.PI * 700 / sr)`.
   - Crossfeed depth scaled by `xf = crossfeed / 100`: `feedGain = xf * Math.pow(10, -4.5 / 20)` (`~0.5957` at 100%, canonical 700Hz / 4.5dB BS2B profile).
   - High-frequency ipsilateral direct-path tilt & exact DC/mono unity normalization `norm = 1 / (1 + feedGain)`:
     ```js
     // Write current samples to ITD ring
     itdBufL[itdW] = L; itdBufR[itdW] = R
     let rIdx = itdW - itdSamples; if (rIdx < 0) rIdx += itdLen
     const delL = itdBufL[rIdx], delR = itdBufR[rIdx]
     if (++itdW === itdLen) itdW = 0
     // 700 Hz 1st-order lowpass on contralateral delayed feed (denormal flushed)
     lpL += lpCoeff * (delL - lpL); if (lpL > -1e-18 && lpL < 1e-18) lpL = 0
     lpR += lpCoeff * (delR - lpR); if (lpR > -1e-18 && lpR < 1e-18) lpR = 0
     // Mix ipsilateral + low-passed delayed contralateral, unity-normalized on mono/DC
     const outL = (L + lpR * feedGain) * norm
     const outR = (R + lpL * feedGain) * norm
     ```
   - Exact Acoustic Properties Verified:
     - **Mono unity**: When `L === R` at low frequencies (`lpR ≈ L`), `(L + L * feedGain) / (1 + feedGain) === L` (0 dB loudness shift!).
     - **Hard-panned L (`L = sin(300Hz), R = 0`)**: Produces smooth `250 µs`-delayed low-frequency crossfeed into `R`, while high frequencies (`6 kHz`) stay heavily attenuated in `R` (`< -14 dB` relative to `300 Hz`), matching acoustic head shadowing!
3. **Stage 3 — Vocal Clarity Presence Bell** (skipped when `clarity <= 0`):
   - Single Audio EQ Cookbook peaking biquad at `f0 = 3000 Hz`, `Q = 0.9`, `gainDb = (clarity / 100) * 4.0`.
   - Direct Form II Transposed with denormal flush (`1e-18`), coefficients cached and recomputed ONLY when `clarity` or `sampleRate` changes.
4. **Stage 4 — C1 Soft Safety Limiter** (`limiter === true`):
   - `-1 dBFS` knee (`0.89125`), C1 `tanh` curve strictly bounded in `[-1.0, 1.0]`, zero NaN/Infinity.
5. **Zero-Copy Bypass, 64-Frame Crossfade & Seek Flush**:
   - `shouldBypass = !active.enabled || active.preset === 'bypass' || (active.compression <= 0 && active.crossfeed <= 0 && active.clarity <= 0)`.
   - Steady bypass returns exact `[input]` reference (`out === input`, 0 alloc).
   - Contiguous wet↔dry transitions apply 64-frame linear crossfade; exiting wet resets internal state afterward.
   - Seek timestamp discontinuity (`Math.abs(startFrame - nextExpectedFrame) > 2`) resets envelope follower, ITD rings, BS2B lowpass states, and clarity biquad states immediately!

### 1.5 Panel UI & Build/Verification Scripts

- **`plugins/dynamics/panel.html` + `web/panel.js`**:
  - Matches `plugins/reverb/panel.html` Frame-08 `A · 纯白` editorial aesthetic: **0 `box-sizing`**, `var(--error, #b44137)`, `<m-switch>` master enable + limiter, underline preset tabs (`直通 | 深夜听歌 | 耳机护耳 | 清晰人声`), 3 hairline `<m-slider>` rows (`动态压缩强度 0–100%`, `耳机自然声场 0–100%`, `人声清澈 0–100%`) with real `<button>` value resets, `2.5rem` (`2.75rem` on `<= 600px`) touch targets, right-aligned `恢复默认`, and `pagehide` timer cleanup.
- **`tool/plugin-pipeline/build-web-plugins.mjs`**: Add `buildDynamics()` and `--only=dynamics`.
- **`tool/plugin-pipeline/check-dynamics-plugin.mjs`** (9 mandatory assertions):
  1. Zero-copy bypass (`disabled`, `bypass` preset, all-zero) + 64-frame dry↔wet crossfade.
  2. Night Mode DRC: verify `-30 dBFS` quiet tone vs `-2 dBFS` loud tone level gap narrows by **`>= 8 dB`** while peak stays strictly `<= 1.0` and L/R stereo balance of stereo test signal stays exact (`L/R` ratio preserved).
  3. Bauer BS2B Crossfeed: verify hard-panned `L=300Hz, R=0` produces significant low-frequency bleed into `R`, `L=6000Hz, R=0` produces `< 0.35×` as much bleed into `R` (head-shadow rolloff), and mono low-frequency signal preserves unity gain (`±0.3 dB`).
  4. Vocal Clarity: verify `clarity=100%` boosts `3 kHz` tone by `+3.0 to +4.5 dB` while `200 Hz` stays within `±0.5 dB`.
  5. Soft Limiter safety on `+9 dBFS` overload (`<= 1.0`, zero NaN).
  6. Seek discontinuity flush: loud burst → seek jump → silent block yields exact `0.0` (no envelope/ITD/IIR bleed!).
  7. Sample-rate switch determinism (`48kHz → 44.1kHz → 48kHz`).
  8. Performance gate: 100 blocks of 4096 stereo frames at 48 kHz average **`<= 2.0 ms`**.
  9. **5-Plugin Master DAG** (`compilePlans` + end-to-end execution): `separation(200) → pitch(250) → equalizer(300) → dynamics(325) → reverb(350)` verifies exact stages `[200, 250, 300, 325, 350]`, `separation` runs once, non-zero reverb tail persists cleanly, AND `.mbplugin` archive has valid SHA-256 hashes + 0 `box-sizing` / 0 `v-html`.

---

## 2. Pillar 2: Large Library Search, Local Sort & 100% Pure Covers

### 2.1 Rust Cloud Favorites Keyword Search Hardening (`native/core` + `native/host`)

1. **`native/core/src/infrastructure/bilibili.rs:1890-1910`** (`cloud_favorite_resources`):
   - Include `("order", "mtime".to_owned())` and `("type", "0".to_owned())` in query params (`type=0` locks search strictly to `media_id`, preventing cross-folder bleed on Bilibili!).
   - Keep `keyword` trimmed and omitted when blank; `reqwest::RequestBuilder::query` handles UTF-8 URL-encoding safely.
   - Tolerate `medias: null` / `data: null` (zero panic on empty search results).
2. **`native/host/src/fixture.rs:638-680`** (`cloud_favorite_resources`):
   - Support case-insensitive search across both `title` and `creator`, and provide a fixture folder with `>= 12` videos for `test-fixtures` parity.
3. **`native/host/tests/sprint8_rpc.rs`**:
   - Verify `cloudFavorites.resources` / `fav.cloud.resources` with `keyword`, empty match, pagination (`page=1` vs `page=2`), and invalid `folderId` handling.

### 2.2 Frontend Cloud Folder Search (`stores/cloudFavorites.ts`, `useCloudFavoritesPage.ts`, `CloudFavoritesView.vue`)

1. **Bucket Keyword & Total Count Isolation (`stores/cloudFavorites.ts`)**:
   - Extend `CloudFolderBucket` with `keyword: string` (default `''`).
   - Do **NOT** overwrite `folder.mediaCount` in `this.folders[]` with a filtered search response's `mediaCount` when `keyword` is non-empty! (So a 509-video folder still knows its true size is `509 >= 12` even if searching `"不存在"` returns `0` videos!)
2. **Race-Free Debounced Search (`useCloudFavoritesPage.ts`)**:
   - Add `searchQuery = ref('')` + 300 ms trailing debounce timer (`searchTimer`, cleared in `onBeforeUnmount` and on folder switch).
   - **CRITICAL FIX**: In `fetchResources(folderId, mode, keyword)`:
     - Only skip on `inFlightResources.has(folderId)` when `mode === 'append'`.
     - For `'initial' | 'refresh' | 'search'`, increment `nextResourceToken(folderId)` immediately so any slower earlier request's response is cleanly discarded!
   - Switching `selectedFolderId` clears `searchQuery = ''` and cancels any pending debounce timer.
   - `showCloudSearch`: `computed(() => (selectedFolder.value?.mediaCount ?? 0) >= 12 || searchQuery.value.trim().length > 0)`.
3. **UI (`CloudFavoritesView.vue`)**:
   - When `showCloudSearch`: render borderless bottom-hairline search row (`Q 搜夹内视频…` + clear `×`, `min-height: 2.5rem`, `2.75rem` on `<= 600px`), Escape clears when non-empty / bubbles when empty; `< 12` folders render **0 DOM**.
   - Empty match state: `未找到包含「{{ model.searchQuery }}」的收藏视频` + quiet `清除搜索` button.

### 2.3 Local Favorites Filter, 4-Way Sort & Pure Covers (`useFavoritesPage.ts`, `FavoritesPageView.vue`)

1. **Threshold-Gated Filter & Sort (`useFavoritesPage.ts`)**:
   - `export type LocalFavoriteSortKey = 'added' | 'title' | 'author' | 'duration'` (default `'added'`).
   - `localQuery = ref('')`, `localSort = ref<LocalFavoriteSortKey>('added')` — reset `localQuery = ''` when switching local folder.
   - `showLocalControls = computed(() => rawSelectedVideos.value.length >= 12 || localQuery.value.trim().length > 0)`.
   - `visibleVideos`: computed non-mutating filtered + sorted copy (`localeCompare(..., 'zh-CN')` for `title`/`author`, descending `durationMs` for `duration`, original order for `added`). Underlying `favoriteStore` order and `playAll` / `enqueueAll` remain untouched!
2. **100% Pure Covers (`FavoritesPageView.vue`)**:
   - Delete lines 110–120 (`<template #actions>` containing `.remove-video` `<Trash2 />`), unused `Trash2` import, and `.remove-video` styles.
   - Retain `menu-remove-label="从收藏夹移除"` and `@menu-remove="emit('removeVideo', video.videoId)"` on `<VideoTile>` so removal works seamlessly via `···` across Desktop, Pad, and Phone!

---

## 3. Pillar 3: Bilingual Dual-Line CC Subtitles & `±5.0s` Sync Offset

### 3.1 Store Extension (`apps/web/src/stores/subtitles.ts`)

- Constants:
  - `SUBTITLE_OFFSET_MIN_MS = -5_000`
  - `SUBTITLE_OFFSET_MAX_MS = 5_000`
  - `SUBTITLE_OFFSET_STEP_MS = 500`
- State additions:
  - `secondaryTrackId: string | null` (default **`null`** — Law 5: zero extra fetches unless user opts in!)
  - `secondaryCuesStatus: SubtitleLoadStatus` (default `'idle'`)
  - `secondaryCues: SubtitleCue[]` (default `[]`)
  - `offsetMs: number` (default `0`)
- Getters (exact sign convention: `lookupMs = positionMs - state.offsetMs`):
  - `secondaryTrack`: finds track by `secondaryTrackId`
  - `activeCueIndexAt(positionMs)`: `findActiveCueIndex(state.cues, positionMs - state.offsetMs)`
  - `activeCueAt(positionMs)`: returns cue at `activeCueIndexAt(positionMs)`
  - `activeSecondaryCueAt(positionMs)`: if `!state.enabled || !state.activeTrackId || !state.secondaryTrackId` return `null`; lookup `findActiveCueIndex(state.secondaryCues, positionMs - state.offsetMs)`.
- Actions:
  - `selectSecondaryTrack(trackId: string | null): SubtitleTrack | null`:
    - If `trackId === null` or `trackId === this.activeTrackId`: clear `secondaryTrackId = null`, `secondaryCues = []`, `secondaryCuesStatus = 'idle'`, return `null`.
    - Otherwise check `cuesCache[track.subtitleUrl]`; if cached, populate `secondaryCues` with `'ready'` (0 network fetch!); else set `'loading'` and return `track` for caller to fetch via `services.subtitles.load`.
  - `completeSecondaryCues(url: string, cues: SubtitleCue[])` & `failSecondaryCues()`.
  - `setOffsetMs(nextMs: number)`: clamp to `[-5000, 5000]`, snap to integer.
  - `stepOffsetMs(deltaMs: number)`: calls `setOffsetMs(this.offsetMs + deltaMs)`.
  - `resetOffset()`: sets `this.offsetMs = 0`.
  - **Auto-reset invariants**:
    - `selectTrack(trackId)`: if `this.secondaryTrackId === trackId`, clear secondary track!
    - `beginTracks(cid)` & `reset()` & `setPreference(false)`: reset `secondaryTrackId = null`, `secondaryCues = []`, `secondaryCuesStatus = 'idle'`, `offsetMs = 0`!

### 3.2 Dual-Line Surfaces & Offset Consistency

1. **`SubtitleOverlay.vue`**:
   - Add optional prop `secondaryText?: string` (default `''`).
   - Inside `.subtitle-pill`:
     ```html
     <span class="subtitle-primary">{{ text }}</span>
     <span v-if="secondaryText" class="subtitle-secondary" data-testid="subtitle-secondary-line">{{ secondaryText }}</span>
     ```
   - `.subtitle-secondary`: `display: block; margin-top: 0.12rem; font-size: 0.84em; line-height: 1.35; color: rgba(255, 255, 255, 0.78);`
   - **Compact/Phone Safety**: In `.subtitle-overlay.is-compact .subtitle-secondary` AND `@container player (max-height: 260px) { .subtitle-overlay .subtitle-secondary }`, set **`display: none`** so single-line ellipsis & top-bar clearance (`>= 12px` above `.overlay-controls`) stay 100% rock-solid!
2. **`AudioFocusStage.vue`**:
   - Add optional prop `secondaryCueText?: string` (default `''`). Render calm muted `<p v-if="secondaryCueText" class="focus-lyric-secondary">{{ secondaryCueText }}</p>` directly beneath `.focus-lyric`.
3. **`SubtitleLyricsPanel.vue`** (strictly unmounted when `settingsStore.showSubtitles === false` → **0 DOM, 0 fetches**):
   - **Secondary Track Row** (shown ONLY when `subtitlesStore.tracks.length >= 2 && subtitlesStore.activeTrackId`):
     - Horizontal hairline strip: `双语：` + `关闭` tab + non-primary tracks. Clicking loads via `services.subtitles.load({ url: track.subtitleUrl, cid, trackId: track.id })` with independent `secondaryCuesIntent` race guard!
   - **Offset Stepper Row** (shown when `subtitlesStore.activeTrackId && cues.length > 0`):
     - Compact hairline control: `偏移` · `-0.5s` button (disabled at `-5000`) · clickable readout button (`0.0s` / `+0.5s` / `-1.0s`, click resets to `0.0s`, disabled at `0`) · `+0.5s` button (disabled at `+5000`). Touch targets `2.5rem` (`2.75rem` on `<= 600px`).
   - **O(log N) Paired Secondary Line per Visible Cue**:
     - Helper `pairedSecondaryText(cue: SubtitleCue): string`: when `secondaryCues.length > 0`, compute `mid = Math.floor((cue.fromMs + cue.toMs) / 2)` and return `secondaryCues[findActiveCueIndex(secondaryCues, mid)]?.text ?? ''`.
   - **Offset-Consistent Timestamps, Seek & `循环此句`**:
     - Displayed cue timestamp: `formatCueTime(Math.max(0, cue.fromMs + subtitlesStore.offsetMs))`.
     - Active cue lookup: `findActiveCueIndex(cues.value, effectivePositionMs.value - subtitlesStore.offsetMs)`.
     - Click-to-seek: `emit('seek', Math.max(0, cue.fromMs + subtitlesStore.offsetMs))`.
     - Click **"循环此句"**: `startMs = Math.max(0, cue.fromMs + offset - LOOP_PAD_MS)`, `endMs = clamp(cue.toMs + offset + LOOP_PAD_MS, startMs + LOOP_MIN_SPAN_MS, durationMs || Infinity)`.
4. **`useWebPlayerPage.ts` / `PlayerView.vue` / `MediaPlayer.vue`**:
   - Expose `activeSecondarySubtitleText` (from `subtitlesStore.activeSecondaryCueAt(positionMs)?.text ?? ''`), `subtitleOffsetMs`, `selectSecondarySubtitleTrack`, `stepSubtitleOffset`, `resetSubtitleOffset`, and wire into `<SubtitleOverlay>` and `<AudioFocusStage>`.
   - Update `toggleCueLoop` in `useWebPlayerPage.ts` to honor `subtitlesStore.offsetMs` consistently!

---

## 4. Pillar 4: Long Parts/Season Filter (`>= 15`), Sleep Timer `end-of-queue`, Full `ShortcutHelpDialog` & P1 Plugin Chain Footer

### 4.1 Threshold-Gated Parts & Season Filter (`>= 15` items)

- **Files**: `apps/web/src/components/player/PlayerQueuePanel.vue` & `apps/web/src/components/video/WatchQueuePanel.vue`.
- Constant: `const LIST_FILTER_THRESHOLD = 15`.
- **Parts Tab**: Show borderless bottom-hairline input (`Q 筛选分 P…` + clear `×`) ONLY when `parts.length >= LIST_FILTER_THRESHOLD` (strictly **0 DOM** for 1–14P videos!). Matches case-insensitive substring on `part.title` OR 1-based part number (`"12"`, `"p12"`). Reset filter when `activeVideoId` / `videoId` changes.
- **Season Tab**: Show borderless bottom-hairline input (`Q 筛选合集…` + clear `×`) ONLY when `activeSectionEpisodes.length >= LIST_FILTER_THRESHOLD` (strictly **0 DOM** for `< 15` episodes!). Matches case-insensitive substring on `ep.title` OR 1-based episode index. Reset filter when `selectedSectionId` or `season.id` changes.
- **Escape-Bubble Guard**: On `keydown`, `Escape` clears & stops propagation ONLY when query is non-empty; when empty, lets `Escape` bubble to close parent panel/drawer! All other keys call `stopPropagation()` so player shortcuts never fire while typing!

### 4.2 Sleep Timer `end-of-queue` (`stores/sleepTimer.ts`, `useSleepTimerController.ts`, `SleepTimerPanel.vue`, `useWebPlayerPage.ts`)

1. **`stores/sleepTimer.ts`**:
   - `export type SleepTimerMode = 'off' | 'countdown' | 'end-of-track' | 'end-of-queue'`
   - `export type SleepTimerPreset = 0 | 15 | 30 | 45 | 60 | 'end-of-track' | 'end-of-queue'`
   - Add action `startEndOfQueue()` (`mode = 'end-of-queue'`, `preset = 'end-of-queue'`, `endsAtMs = null`, `remainingMs = 0`, `fading = false`, `savedVolume = null`).
   - `formattedRemaining` getter: returns `'队列播完停'` when `mode === 'end-of-queue'`.
2. **`useSleepTimerController.ts`**:
   - Handle `preset === 'end-of-queue'` in `selectPreset`: calls `store.startEndOfQueue()`, restores volume if cancelling mid-fade, notifies `'已设定：播完当前队列后暂停'`.
   - Update `handleTrackEnded(context?: { isLastInQueue?: boolean }): boolean`:
     - If `store.mode === 'end-of-track'`: `store.complete()`, notify `'定时关闭已生效，已暂停播放'`, return `true`.
     - If `store.mode === 'end-of-queue'`:
       - If `context?.isLastInQueue !== false`: `store.complete()`, notify `'当前队列已播完，定时关闭已生效'`, return `true`.
       - Else: return `false` (let caller advance to next track in queue!).
3. **`useWebPlayerPage.ts` (`handleEnded` & `refillRadioIfNeeded`)**:
   - In `refillRadioIfNeeded()`: add guard `if (sleepTimerStore.mode === 'end-of-queue') return` so radio doesn't endlessly grow the queue!
   - In `handleEnded(value)`:
     - Compute `const isLastInQueue = queueStore.items.length <= 1 || queueStore.currentIndex < 0 || queueStore.currentIndex >= queueStore.items.length - 1`.
     - Call `if (sleepTimer.handleTrackEnded({ isLastInQueue })) { wanted.value = false; store.playbackIntent = false; return }`.
     - Immediately after: if `sleepTimerStore.mode === 'end-of-queue' && !isLastInQueue`:
       - Deterministically advance `const nextIdx = queueStore.currentIndex + 1; queueStore.setCurrentIndex(nextIdx); const next = queueStore.items[nextIdx]` and transition to `next` (even if `queueStore.autoNext === false` or `playMode === 'single'`/`'loop'`/`'shuffle'`) so `end-of-queue` ALWAYS finishes every remaining track in order and stops cleanly at the last track!
4. **`SleepTimerPanel.vue`**:
   - Add optional prop `queueLength?: number` (default `0`).
   - Render `{ value: 'end-of-queue', label: '播完当前队列停止' }` when `queueLength > 1 || preset === 'end-of-queue'`.
   - Status row copy: `当前队列播完后自动停止`.
   - Forward `queueLength` from `PlayerView.vue`, `PracticeStudioPanel.vue`, and `MiniPlayerBar.vue`.

### 4.3 Unified `ShortcutHelpDialog` + `Ctrl+K` Command + Settings Unification + P1 `PluginsPage` Footer

1. **`apps/web/src/pages/player/hooks/usePlayerShortcuts.ts`**:
   - Update `SHORTCUT_GROUPS` as the single truthful source of truth (4 groups: `播放控制`, `声音与画面`, `唱练与队列` including `Alt + ↑ / ↓`, `全局效率` including `Ctrl/Cmd + K`, `Ctrl/Cmd + Shift + M`, `?`, `Esc`).
2. **`apps/web/src/components/command/commandRegistry.ts` & `CommandPalette.vue` & `App.vue`**:
   - Add `'keyboard'` to `CommandIconKey` (`Keyboard` from `@lucide/vue`).
   - Add `openShortcuts?: () => void` to `CommandContext`; add command `id: 'help.shortcuts'`, `group: 'navigation'`, `title: '查看快捷键说明'`, `keywords: ['快捷键', '热键', 'shortcut', 'shortcuts', 'keyboard', 'help', '?']`, `hint: '?'`.
   - In `App.vue`: manage `shortcutHelpOpen = ref(false)`, pass `:on-open-shortcuts="() => { shortcutHelpOpen = true }"` to `<CommandPalette>`, and mount `<Transition name="dialog-motion"><ShortcutHelpDialog v-if="shortcutHelpOpen" @close="shortcutHelpOpen = false" /></Transition>`.
   - **Zero** floating `?` button on video canvas!
3. **`apps/web/src/pages/settings/components/SettingsPageView.vue`**:
   - Replace hardcoded `SHORTCUTS` array with `SHORTCUT_GROUPS` imported from `@/pages/player/hooks/usePlayerShortcuts` so Settings and `ShortcutHelpDialog` never drift!
4. **`apps/web/src/pages/plugins/index.vue` (P1)**:
   - Add quiet single-line chain footer at bottom of plugin list:
     `<p class="plugin-chain-note" data-testid="plugins-chain-note">音频串联顺序：人声分离 → 升降调 → 均衡器 → 深夜动态 → 空间混响</p>` (`font-size: 0.75rem; color: var(--muted); border-top: 1px solid var(--line); padding-top: 0.75rem; margin-top: 1.5rem;`).

---

## 5. 100% Disjoint File Ownership Plan (4 Parallel Sprint 8 Engineers)

Zero shared files across all 4 engineers — safe for immediate parallel execution!

| Engineer | Owned Files (100% Disjoint) | Deliverables |
| :--- | :--- | :--- |
| **Dev 1**<br>(`kubuntu-rust-engineer`) | `native/core/src/infrastructure/bilibili.rs`<br>`native/core/tests/bilibili_adapter.rs`<br>`native/host/src/fixture.rs`<br>`native/host/tests/sprint8_rpc.rs` | Pass `type=0` + `order=mtime` on `/x/v3/fav/resource/list` keyword search; `fixture.rs` case-insensitive title/creator search + 15-item folder parity; full Wiremock & Rust RPC integration tests. |
| **Dev 2**<br>(`kubuntu-plugin-engineer`) | `plugins/dynamics/plugin.json`<br>`plugins/dynamics/web/dsp.js`<br>`plugins/dynamics/web/index.js`<br>`plugins/dynamics/panel.html`<br>`plugins/dynamics/web/panel.js`<br>`tool/plugin-pipeline/build-web-plugins.mjs`<br>`tool/plugin-pipeline/check-dynamics-plugin.mjs` | Universal Plugin #5 `org.miaobb.dynamics` v1.0.0 (`stage: 325`), zero-alloc Night Mode DRC + Bauer BS2B crossfeed + 3 kHz Vocal Clarity + C1 soft limiter, 4 presets, Frame-08 panel (0 `box-sizing`), `.mbplugin` build + 9-assertion `check-dynamics-plugin.mjs` including `<= 2ms` gate & **5-plugin DAG** (`200→250→300→325→350`). |
| **Dev 3A**<br>(`kubuntu-web-engineer-a`) | `apps/web/src/stores/cloudFavorites.ts`<br>`apps/web/src/pages/favorites/**`<br>`apps/web/src/stores/sleepTimer.ts`<br>`apps/web/src/pages/player/hooks/useSleepTimerController.ts`<br>`apps/web/src/components/player/SleepTimerPanel.vue`<br>`apps/web/src/pages/player/hooks/usePlayerShortcuts.ts`<br>`apps/web/src/components/player/ShortcutHelpDialog.vue`<br>`apps/web/src/components/command/commandRegistry.ts`<br>`apps/web/src/components/command/CommandPalette.vue`<br>`apps/web/src/pages/settings/components/SettingsPageView.vue`<br>`apps/web/src/pages/plugins/index.vue`<br>`apps/web/src/App.vue`<br>`apps/web/src/components/media/MiniPlayerBar.vue`<br>`apps/web/src/types/app.ts`<br>`apps/web/test-support/MockNativeTransport.ts`<br>`apps/web/src/stores/__tests__/sleepTimerEndOfQueue.spec.ts` | Cloud favorites `>= 12` debounced search (superseding race guard, non-flickering threshold); local favorites `>= 12` filter + 4-way sort; pure covers (remove `#actions` cover delete); `SleepTimer` `end-of-queue` store/controller/panel; unified `SHORTCUT_GROUPS` + `ShortcutHelpDialog` via `Ctrl+K` & Settings; P1 `PluginsPage` 5-stage chain footer. |
| **Dev 3B**<br>(`kubuntu-web-engineer-b`) | `apps/web/src/stores/subtitles.ts`<br>`apps/web/src/components/player/SubtitleOverlay.vue`<br>`apps/web/src/components/player/AudioFocusStage.vue`<br>`apps/web/src/components/subtitles/SubtitleLyricsPanel.vue`<br>`apps/web/src/components/player/PracticeStudioPanel.vue`<br>`apps/web/src/pages/player/hooks/useWebPlayerPage.ts`<br>`apps/web/src/pages/player/components/PlayerView.vue`<br>`apps/web/src/components/media/MediaPlayer.vue`<br>`apps/web/src/components/player/PlayerQueuePanel.vue`<br>`apps/web/src/components/video/WatchQueuePanel.vue`<br>`apps/web/src/components/subtitles/__tests__/subtitleBilingualOffset.spec.ts`<br>`apps/web/src/pages/__tests__/playerUi.spec.ts` | Bilingual secondary CC track (`default: null`, 0 extra fetches unless chosen, auto-clear on primary match / video change) + `±5.0s` (`±0.5s` step) offset locked across Overlay/Lyrics/AudioFocus/A-B loop + compact PiP/phone single-line protection; `>= 15` parts/season borderless filter with Escape-bubble guard; `end-of-queue` deterministic handling & radio refill suppression in `useWebPlayerPage.ts`. |

### Coordination Rule Between Dev 3A & Dev 3B
- Dev 3A lands `stores/sleepTimer.ts`, `useSleepTimerController.ts`, `SleepTimerPanel.vue`, and `types/app.ts` (`'end-of-queue'` type) early (~5 min) so Dev 3B's `useWebPlayerPage.ts` & `PlayerView.vue` compile against the exact `'end-of-queue'` signature cleanly with zero file conflicts.

---

## 6. Verification & Merge Gate Checklist

1. **Rust**: `cargo test --workspace` + `cargo test -p miaobb-native-host --features test-fixtures` (0 warnings, `#![forbid(unsafe_code)]` intact).
2. **Plugins**:
   - `node tool/plugin-pipeline/build-web-plugins.mjs --only=dynamics`
   - `node tool/plugin-pipeline/check-dynamics-plugin.mjs` (9/9 PASS, `<= 2ms`, 5-plugin DAG `200→250→300→325→350` PASS)
   - Re-verify `check-reverb-plugin.mjs`, `check-pitch-plugin.mjs`, `check-equalizer.mjs` (100% green).
3. **Web Static & Unit Gates**:
   - `npm run check:architecture`, `npm run check:ui-rules`, `vue-tsc --noEmit`, `vitest run`, `npm run build`.
4. **Perf & Multi-Device Gates**:
   - `node tool/perf-audit.mjs` across all 6 viewports × 2 themes (`rAF p99 <= 20ms`, `0` long tasks `> 50ms`, `<= 15%` heap delta, `0px` horizontal overflow).
   - Desktop AppImage + Xiaomi Pad 5 Pro real-device verification: 5-plugin golden matrix live playback (0 underruns), 509-video cloud folder search, 46P part filter, bilingual subtitles + offset, `end-of-queue` stop, cold start `<= 1000ms`.
