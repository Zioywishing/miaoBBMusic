# MiaoMusic Sprint 3 Technical Blueprint (`sprint-3-tech-spec.md`)

- **Author**: Chief Architect (`studio-architect`)
- **Target Git Branch**: `sprint/3-practice-studio-subtitles` (branched from merged Sprint 2 `main`)
- **Aligned PRD**: `docs/sprints/sprint-3-prd.md` (v1.0)
- **Live Bilibili Verification**: Completed on `kubuntu` against live `/x/player/wbi/v2` and `/x/web-interface/view` on 2026-12-12.

---

## 0. Codebase Invariants & Non-Negotiable Guardrails

1. **Rust Safety & Parity**:
   - `#![forbid(unsafe_code)]` in `native/core`.
   - All new Bilibili / SQLite serde structs MUST use `#[serde(default)]` and null-safe deserializers (`deserialize_null_default`, `deserialize_u64_lenient`).
   - `native/host` MUST build and pass all tests under BOTH default features and `--features test-fixtures`.
   - **SSRF Guard on `subtitles.fetch`**: Rust MUST strictly validate `https://` scheme and allowlisted Bilibili CDN hosts (`*.hdslb.com`, `*.bilibili.com`, `*.bilivideo.com`; plus loopback/origin override in tests only) before issuing any outbound HTTP request.
2. **Web Architecture & UI Gates**:
   - `npm --prefix apps/web run check:architecture` (zero relative imports, zero direct Web I/O outside `hybrid/` & `playback/`, zero Store → Service/Hybrid/Contract imports, zero Playback → Page/Store/Service imports).
   - `npm --prefix apps/web run check:ui-rules` (ZERO `box-sizing` outside `packages/ui/src/styles.css`, ZERO `v-html`, ZERO H5 Fullscreen API, ZERO implementation jargon).
3. **Anti-Clutter Control Bar Budget (PRD §3.1)**:
   - `PlayerView` bottom `control-row`: add AT MOST **1** compact `CC` button (rendered only when player width `>= 640px`; on narrow viewports lives inside Tools/More drawer).
   - `PlayerView` top bar (`overlay-top` right, left of `?`): add ONLY compact `纯听` icon toggle + conditional `⏱ MM:SS` / `⏱ 本曲后停` badge (0px footprint when sleep timer is off).
   - Mobile topbar: **ZERO** extra command-palette button (`Ctrl/Cmd + K` is keyboard-only).
4. **Zero Degradation to Sprint 1–2 Pipelines**:
   - Vocal Separation 2.2.0 GPU/cache pipeline, 10-band EQ (`AudioEffectsChain`), 60fps A/V sync, Persistent Mini-Player, and `< 0.1px` `.media-entry` stability MUST remain 100% intact.

---

## 1. Official Bilibili CC Subtitles (`subtitles.list`, `subtitles.fetch`)

### 1.1 Live-Verified Bilibili API Findings (Probed on `kubuntu`)

Probing live `/x/player/wbi/v2?bvid=BV1GJ411x7h7&cid=137649199` and `BV1ua411p7iA` on `kubuntu` revealed a critical real-world behavior:
- **Guest (unauthenticated) requests**: Bilibili returns `code: 0`, `data.need_login_subtitle: true`, and `data.subtitle.subtitles: []` (even on videos with 12+ official CC tracks or AI subtitles). In `/x/web-interface/view`, `subtitle.list[]` exposes track metadata but sets `subtitle_url: ""`.
- **Authenticated requests (with `SESSDATA` cookie)**: `/x/player/wbi/v2` returns `need_login_subtitle: false` and populates `data.subtitle.subtitles[]` with signed `subtitle_url` (`//aisubtitle.hdslb.com/...` or `//i0.hdslb.com/bfs/subtitle/...`, requiring `https:` normalization!).
- **Track item fields**: `id: u64`, `id_str: String`, `lan: String` (e.g. `zh-CN`, `ai-zh`, `en-US`), `lan_doc: String`, `subtitle_url: String`, `ai_type: i32` (`1` = AI-generated), `ai_status: i32`, `type: i32`.
- **Subtitle body JSON** (fetched from `subtitle_url`): `{ body: [{ from: f64 (seconds), to: f64 (seconds), location?: i32, content: String }] }`.

> **Architectural Decision**: Expose `needLogin: boolean` (from `data.need_login_subtitle`) on `subtitles.list` so the UI precisely distinguishes **"Video has CC/AI subtitles — login to view"** from **"This video has no subtitles"**.

### 1.2 Rust & SQLite Design

1. **Domain types (`native/core/src/domain/catalog.rs`)**:
   ```rust
   #[derive(Clone, Debug, PartialEq, Eq)]
   pub struct SubtitleTrack {
       pub id: String,
       pub lan: String,
       pub lan_doc: String,
       pub is_ai: bool,
       pub subtitle_url: String,
   }

   #[derive(Clone, Debug, PartialEq, Eq)]
   pub struct SubtitleTracksPage {
       pub cid: u64,
       pub need_login: bool,
       pub tracks: Vec<SubtitleTrack>,
   }

   #[derive(Clone, Debug, PartialEq, Eq)]
   pub struct SubtitleCue {
       pub index: usize,
       pub from_ms: u64,
       pub to_ms: u64,
       pub text: String,
   }
   ```
2. **Client (`native/core/src/infrastructure/bilibili.rs`)**:
   - `pub async fn subtitle_tracks(&self, bvid: Option<&str>, aid: Option<u64>, cid: u64) -> Result<SubtitleTracksPage, BilibiliError>`:
     - WBI-signed `GET /x/player/wbi/v2` with `cid` + (`bvid` or `aid`).
     - Normalizes each track's `subtitle_url` via `normalize_image_url()` (`//...` / `http://...` → `https://...`), filters out tracks with empty `subtitle_url`, computes `is_ai = raw.ai_type == 1 || raw.lan.starts_with("ai-")`.
   - `pub async fn fetch_subtitle_cues(&self, url: &str) -> Result<Vec<SubtitleCue>, BilibiliError>`:
     - Normalizes URL to `https://`.
     - **SSRF host allowlist**: allows ONLY `https` hosts ending in `.hdslb.com`, `.bilibili.com`, or `.bilivideo.com` (plus exact origin match against `self.api_origin` for wiremock unit tests). Rejects all other schemes/hosts!
     - Fetches JSON (`RawSubtitleBody { #[serde(default, deserialize_with = "deserialize_null_default")] body: Vec<RawSubtitleCue> }`).
     - Converts `from`/`to` seconds (`f64`, clamped `>= 0.0`, `to >= from`) to integer milliseconds, trims `content`, drops empty cues, sorts ascending by `(from_ms, to_ms)`, and assigns `0..N` `index`.
3. **Host Caching & Aliases (`native/host/src/host.rs`)**:
   - Add `subtitle_cache: HashMap<String, Vec<SubtitleCue>>` (capped at `32` entries) to `HostState`.
   - Route canonical `"subtitles.list"` (and PRD alias `"subtitle.tracks"`) and `"subtitles.fetch"` (and PRD alias `"subtitle.fetch"`).
   - Persist `subtitleEnabled` (`bool`, default `true`) and `subtitlePreferredLan` (`string`, default `"zh-CN"`) inside `AppSettings.extra` whitelist in `update_settings` & `settings_dto` (zero SQLite migration needed!).
4. **Fixture Parity (`native/host/src/fixture.rs` + `MockNativeTransport.ts`)**:
   - Return 2 deterministic tracks (`zh-CN` 中文, `ai-zh` AI 中文) and 8 realistic timed lyric cues (`0s–45s`) so automated tests and offline development test full CC overlay, lyrics scroll, and Loop-This-Line end-to-end!

### 1.3 TypeScript Contracts (`packages/contracts/src/app-methods.ts`)

```ts
export interface SubtitleTrackDto {
  id: string
  lan: string
  lanDoc: string
  isAi: boolean
  subtitleUrl: string
}

export interface SubtitleTracksResponseDto {
  cid: number
  needLogin: boolean
  tracks: SubtitleTrackDto[]
}

export interface SubtitleCueDto {
  index: number
  fromMs: number
  toMs: number
  text: string
}

export interface SubtitleFetchResponseDto {
  url: string
  cues: SubtitleCueDto[]
}

// SettingsDto / SettingsPatchDto additions:
subtitleEnabled?: boolean
subtitlePreferredLan?: string

// NativeMethodMap additions:
'subtitles.list': {
  request: { videoId?: string; bvid?: string; aid?: number; cid?: number | string; partId?: string }
  response: SubtitleTracksResponseDto
}
'subtitles.fetch': {
  request: { url: string; cid?: number | string; trackId?: string }
  response: SubtitleFetchResponseDto
}
```

### 1.4 Frontend Architecture (`stores/subtitles.ts`, `SubtitleOverlay.vue`, `SubtitleLyricsPanel.vue`)

1. **O(log N) Active Cue Lookup (`apps/web/src/stores/subtitles.ts`)**:
   - Export pure function `findActiveCueIndex(cues: readonly SubtitleCue[], positionMs: number): number` using binary search on `fromMs` (with linear backward step for overlapping cues), returning `-1` when between cues.
   - Track auto-selection priority when `subtitleEnabled === true`:
     1. Exact `subtitlePreferredLan` match
     2. Manual Chinese (`!isAi && /^zh/i.test(lan)`)
     3. AI Chinese (`isAi && /zh/i.test(lan)`)
     4. First available track
2. **`SubtitleOverlay.vue`**:
   - Monochrome capsule (`rgba(14, 14, 14, 0.74)`, `#fff`, `1px solid rgba(255, 255, 255, 0.14)`, `border-radius: .25rem`, max 2 lines).
   - Hidden automatically when `audioFocusMode === true` (rendered in `AudioFocusStage` instead — no duplicate subtitle!).
   - Control-bar avoidance: transitions `transform: translateY(...)` on `showControls` so bottom edge stays `>= 12px` above `.overlay-controls`.
3. **`SubtitleLyricsPanel.vue` (Shared by Watch Page & Player Sidebar)**:
   - Watch Page desktop (`isDesktop`): `UiSegmented` at top of `.watch-side` switching `播放与推荐` | `歌词字幕`.
   - Watch Page mobile (`!isDesktop`): adds `字幕` tab to `mobileTabOptions`.
   - Player sidebar: `sidebar === 'subtitles'` with top track selector + `关闭` option.
   - Manual scroll guard: user scroll pauses auto-centering for `4000ms` and displays floating `回到当前句` button; timer cleared in `onBeforeUnmount`.
   - Click cue row → `emit('seek', cue.fromMs)`.
   - Click cue **"循环此句"** (`@click.stop`):
     - `startMs = Math.max(0, cue.fromMs - 200)`
     - `endMs = Math.min(durationMs > 0 ? durationMs : cue.toMs + 200, Math.max(cue.toMs + 200, startMs + 600))`
     - Toggles off if current `(loopA, loopB)` matches within `<= 50ms`; otherwise calls `actions.setLoopRange(startMs, endMs, { seekAndPlay: true, toast: '已循环此句（MM:SS – MM:SS）' })`.

---

## 2. Real-Time 60fps Audio Spectrum Visualizer (`WebPipeline` + `AudioFocusStage.vue`)

### 2.1 Zero-GC Spectrum Pull on `WebPipeline` (`apps/web/src/playback/WebPipeline.ts`)

Do NOT send 60fps FFT arrays across JSON RPC. Expose two direct synchronous methods on `WebPipeline` (and matching stubs on `mockWebPipeline.ts`):

```ts
// Added to WebPipeline:
private spectrumAnalyser?: AnalyserNode
private spectrumEnabled = false

setSpectrumEnabled(enabled: boolean): void {
  this.spectrumEnabled = enabled
  if (!this.audio || (!this.effectsChain && !this.output)) return
  const sourceNode = this.effectsChain?.output ?? this.output!
  if (enabled) {
    if (!this.spectrumAnalyser) {
      this.spectrumAnalyser = this.audio.createAnalyser()
      this.spectrumAnalyser.fftSize = 512           // 256 frequency bins (~93.75Hz/bin @ 48kHz)
      this.spectrumAnalyser.smoothingTimeConstant = 0.78
      this.spectrumAnalyser.minDecibels = -85
      this.spectrumAnalyser.maxDecibels = -15
      sourceNode.connect(this.spectrumAnalyser)
    }
  } else if (this.spectrumAnalyser) {
    try { sourceNode.disconnect(this.spectrumAnalyser) } catch {}
    this.spectrumAnalyser = undefined
  }
}

getSpectrumBins(out: Uint8Array): boolean {
  if (!this.spectrumEnabled || !this.spectrumAnalyser) return false
  if (this.value.desired !== 'playing' || ['idle', 'paused', 'ended', 'error'].includes(this.value.state)) {
    return false
  }
  this.spectrumAnalyser.getByteFrequencyData(out)
  return true
}
```
- In `initializeAudio()`: if `this.spectrumEnabled` is already `true` when `AudioContext` initializes, immediately attach `this.spectrumAnalyser` after `this.effectsChain.output`.
- Separate from `this.analyser` (`diagnostics` / `player.metrics`) so diagnostic metrics remain 100% isolated.
- Zero heap allocations per frame: caller passes a pre-allocated `Uint8Array(256)`.

### 2.2 Low-Power Video Decode Pause via Sprint 2 `player.visibility`

In `stores/player.ts`: add `audioFocusMode: boolean` (default `false`) + `setAudioFocusMode(enabled: boolean)` / `toggleAudioFocusMode()`.

In `MediaPlayer.vue`:
```ts
const stageNeedsVideo = computed(
  () => (vm.value.fullscreen || moving.value || canDock.value) && !player.audioFocusMode,
)
watch(stageNeedsVideo, (visible) => {
  void services.player.visibility?.(visible).catch(() => undefined)
}, { immediate: true })
```
- Turning on **纯听 / 频谱模式** sets `stageNeedsVideo = false` → calls `player.visibility(false)` → aborts ONLY `VideoSampleSink` in `pipeline.worker.ts` and releases all queued `VideoFrame`s (**0 video frames decoded while in Audio Focus Mode!**), while 48kHz audio + Vocal Separation 2.2.0 + 10-band EQ + `spectrumAnalyser` + A-B loop + CC subtitles continue with **0ms dropout**!
- Turning off Audio Focus Mode sets `stageNeedsVideo = true` → calls `player.visibility(true)` → video resyncs seamlessly to `PresentationClock` with **0ms audio dropout**!

### 2.3 `AudioFocusStage.vue` & `AudioVisualizer.vue`

- **Visuals**: Low-saturation blurred cover backdrop (`filter: blur(28px) saturate(0.2) brightness(0.28)`), crisp monochrome cover card + title/author + active studio badges (`EQ`, `人声分离`, `A-B`, `⏱`), 32–44 monochrome `2px–3px` logarithmic frequency bars (`60Hz–14kHz`) with falling `1px` peak dots, and active CC lyric line centered below.
- **Zero-Idle / Zero-Leak Lifecycle**:
  - Pre-allocated `fftBins = new Uint8Array(256)`, `barHeights = new Float32Array(48)`, `peakHeights = new Float32Array(48)`.
  - Runs `rAF` ONLY when `active && !backgroundHidden && !reducedMotion && (playing || decaying)`.
  - When `playing` turns `false`: exponentially decays bars (`bar *= 0.82`) to `< 0.005` within `<= 280ms`, draws `1px` crisp baseline, then stops `rAF` (`rafId = 0`).
  - When `backgroundHidden === true` or `active === false` or `onBeforeUnmount`: immediately cancels `rAF`, disconnects `ResizeObserver`, and calls `services.webPipeline.setSpectrumEnabled(false)`.

---

## 3. Global Sleep Timer (`stores/sleepTimer.ts` + `useSleepTimerController.ts`)

### 3.1 Pure Pinia Store (`apps/web/src/stores/sleepTimer.ts`)

Zero Service/Hybrid/Contract imports (`check:architecture` compliant!):
```ts
export type SleepTimerMode = 'off' | 'countdown' | 'end-of-track'
export type SleepTimerPreset = 0 | 15 | 30 | 45 | 60 | 'end-of-track'

export interface SleepTimerState {
  mode: SleepTimerMode
  preset: SleepTimerPreset
  endsAtMs: number | null
  remainingMs: number
  fading: boolean
  savedVolume: number | null
}
```
Actions: `startCountdown(minutes: 15 | 30 | 45 | 60, nowMs?: number)`, `startEndOfTrack()`, `updateRemaining(remainingMs: number)`, `beginFade(savedVolume: number)`, `cancel()`, `complete()`.
Getters: `isActive`, `formattedRemaining` (`MM:SS` or `'本曲后停'`).

### 3.2 Controller Lifecycle & 5-Second Linear Volume Fade (`useSleepTimerController.ts`)

Mounted inside `useWebPlayerPage.ts` (lives for the entire global `player.session` lifetime across routes & `MiniPlayerBar`):
- **Drift-free clock**: computes `remainingMs = Math.max(0, endsAtMs - Date.now())` on a `250ms` interval, switching to `100ms` during the final `5000ms` fade window.
- **Smooth 5-Second Linear Fade-Out**:
  - When `remainingMs <= 5000`:
    - If `!isPlaying()`: do NOT fade; when `remainingMs <= 0`, silently `sleepTimerStore.complete()` without starting playback or touching volume.
    - If `isPlaying()`: capture `savedVolume = currentVolume()`, set `fading = true`, and every `100ms` apply `savedVolume * (remainingMs / 5000)` via internal `applyFadeVolume(v)` (bypasses manual-volume-change cancellation!).
    - At `remainingMs <= 0`:
      1. `await pausePlayback()` (sets `wanted = false`, `playerStore.playbackIntent = false`).
      2. **Restore exact volume**: `await restoreVolume(savedVolume)` so `volume === savedVolume` (error `0` — next playback is never muted!).
      3. `sleepTimerStore.complete()` + `showHudToast('定时关闭已生效，已暂停播放')`.
- **Safe Interruption / Cleanup**:
  - Manual volume change during fade (`actions.setVolume` / `toggleMute` / `adjustVolume`): cancels fade & resets sleep timer to `'off'` while keeping the user's newly selected volume.
  - User cancels/changes preset during fade: immediately calls `restoreVolume(savedVolume)` and stops fade.
  - `MiniPlayerBar` `×` close (unmounts `<MediaPlayer>`): `onUnmounted` clears interval, restores `savedVolume` if fading, and resets `sleepTimerStore.cancel()` (**0 leaked timers!**).
- **`end-of-track` Mode**:
  - Checked at the top of `useWebPlayerPage.ts` `handleEnded()` BEFORE single-loop / next-part / queue / related Auto-Next: sets `wanted = false`, `store.playbackIntent = false`, calls `sleepTimerStore.complete()`, shows `定时关闭已生效，已暂停播放`, and returns immediately!

---

## 4. Persistent Per-Video Practice A-B Bookmarks (SQLite `app_state`)

### 4.1 SQLite Storage (`native/core/src/infrastructure/storage/sqlite.rs`)

- Key: `"loop_bookmarks"` in existing `app_state` table (`HashMap<String, Vec<StoredLoopBookmark>>` keyed by `video_id`).
- Validation:
  - `start_ms < end_ms` (minimum span `>= 100ms`), else `HostError::InvalidPayload`.
  - Label trimmed, truncated cleanly to `<= 40` Unicode chars; if empty, auto-formatted `"片段 MM:SS–MM:SS"`.
  - Max `50` bookmarks per `(video_id, part_id)` (reject or evict oldest; spec enforces cap `50` with clear error or FIFO trim — cap `50` dropping oldest keeps UX frictionless).
  - Always returned sorted ascending by `(start_ms, end_ms, created_at)`.
  - Works 100% offline & unauthenticated.

### 4.2 TypeScript Contracts (`packages/contracts/src/app-methods.ts`)

```ts
export interface PracticeBookmarkDto {
  id: string
  videoId: string
  partId: string | null
  label: string
  startMs: number
  endMs: number
  createdAt: number
}

// NativeMethodMap additions (host.rs also routes 'bookmarks.delete' -> 'bookmarks.remove'):
'bookmarks.list': {
  request: { videoId: string; partId?: string }
  response: { videoId: string; items: PracticeBookmarkDto[] }
}
'bookmarks.save': {
  request: { videoId: string; partId?: string; label?: string; startMs: number; endMs: number }
  response: { item: PracticeBookmarkDto; items: PracticeBookmarkDto[] }
}
'bookmarks.remove': {
  request: { videoId?: string; partId?: string; id: string }
  response: { removedId: string; items: PracticeBookmarkDto[] }
}
```

### 4.3 `LoopPanel.vue` Integration

- Adds a monochrome `练唱书签` section below `练唱倍速`:
  - When `loopA !== null && loopB !== null && loopB > loopA`: inline `UiTextField` (`maxlength="40"`, Enter submits) + `保存` primary `UiButton` (loading state prevents duplicate saves).
  - Bookmark list: label + `MM:SS.d – MM:SS.d` (`tabular-nums`) + active highlight border if matching current `[loopA, loopB]` within `<= 100ms` + `Trash2` delete button (`@click.stop`, optimistic remove + rollback on error).
  - Clicking a bookmark clamps `[startMs, endMs]` to `[0, durationMs]` and invokes `actions.setLoopRange(startMs, endMs, { seekAndPlay: true, toast: '已加载书签：' + label })`.

---

## 5. Global Command Palette (`Ctrl/Cmd + K` — `CommandPalette.vue`, P1)

1. Mounted once in `App.vue` (inside `<Transition name="dialog-motion">`), toggled via `window` `keydown` (`(ctrlKey || metaKey) && !altKey && key.toLowerCase() === 'k'`), calling `event.preventDefault()`.
2. Uses existing `<ModalDialog title="命令面板">` (native `<dialog>` top-layer):
   - Automatic Escape handling & exact focus restoration to trigger element via `ModalDialog.vue`'s `MutationObserver`.
   - `usePlayerShortcuts.ts` already ignores all events inside `dialog[open]`; additionally `CommandPalette` sets `playerStore.commandPaletteOpen = true` while open so any global shortcut listener stays 100% isolated.
3. Pure `commandRegistry.ts` builds filtered command groups:
   - **页面导航**: 首页, 搜索, 观看历史, 收藏夹, 插件管理, 设置, 返回正在播放 *(if `player.session`)*.
   - **即时搜索** *(when query non-empty)*: `搜索视频：「{q}」` → `/search?q={q}&tab=video`, `搜索 UP 主：「{q}」` → `/search?q={q}&tab=user`.
   - **主题外观**: 浅色外观, 深色外观, 跟随系统外观.
   - **播放与唱练** *(only if `player.session`)*: 播放/暂停, 下一首, 切换纯听/频谱模式, 开关弹幕, 开关 CC 字幕, EQ 预设（原声/人声增强/现场/流行/摇滚/低音）, 定时关闭（15分/30分/60分/播完当前/关闭）.
4. `MediaPlayer.vue` `defineExpose` frozen command bridge consumed by `App.vue` (for both `MiniPlayerBar` and `CommandPalette`):
   ```ts
   export interface MediaPlayerExposed {
     togglePlayback: () => void
     playNext: () => void
     playPrev: () => void
     selectPart: (partId: string) => void | Promise<void>
     selectQueueItem: (index: number) => void
     toggleDanmaku: () => void
     toggleSubtitles: () => void
     setEqPreset: (preset: AudioEffectsPresetModel) => void | Promise<void>
     toggleAudioFocus: () => void
   }
   ```

---

## 6. 100% Disjoint File Ownership & Execution Plan (`sprint/3-practice-studio-subtitles`)

### Strict Disjoint Ownership Matrix (Zero File Overlap!)

| Engineer | Role / Scope | Exclusive Owned Files |
| :--- | :--- | :--- |
| **Dev 1** (`kubuntu-rust-engineer`) | Rust Core (`subtitle_tracks`, `fetch_subtitle_cues` w/ SSRF guard, SQLite `loop_bookmarks`) + Host RPCs (`subtitles.list`/`subtitle.tracks`, `subtitles.fetch`/`subtitle.fetch`, `bookmarks.list/save/remove/delete`, `settings` `subtitleEnabled`/`subtitlePreferredLan`, `test-fixtures` parity & tests) | `native/core/src/domain/catalog.rs`<br>`native/core/src/infrastructure/bilibili.rs`<br>`native/core/src/infrastructure/storage/sqlite.rs`<br>`native/core/tests/bilibili_adapter.rs`<br>`native/core/tests/native_storage.rs`<br>`native/host/src/source.rs`<br>`native/host/src/fixture.rs`<br>`native/host/src/host.rs`<br>`native/host/tests/wave1_rpc.rs`<br>`native/host/tests/sprint3_rpc.rs` *(new)* |
| **Dev 2** (`kubuntu-web-engineer-a`) | **Phase 0 Frozen Contracts/Services/Mocks/Types** + `WebPipeline` Zero-GC Spectrum Analyser + `AudioFocusStage`/`AudioVisualizer` + `SleepTimer` Store/Controller/Panel + `CommandPalette` (`Ctrl/Cmd+K`) + `App.vue` / `MiniPlayerBar` / `SearchPage` query trigger | `packages/contracts/src/app-methods.ts`<br>`apps/web/src/services/NativeServices.ts`<br>`apps/web/src/services/__tests__/NativeServices.spec.ts`<br>`apps/web/test-support/MockNativeTransport.ts`<br>`apps/web/src/hybrid/__tests__/MockNativeTransport.spec.ts`<br>`apps/web/src/types/app.ts`<br>`apps/web/src/types/subtitles.ts` *(new)*<br>`apps/web/src/types/bookmarks.ts` *(new)*<br>`apps/web/src/playback/WebPipeline.ts`<br>`apps/web/src/playback/__tests__/webPipeline.spec.ts`<br>`apps/web/test-support/mockWebPipeline.ts`<br>`apps/web/src/stores/sleepTimer.ts` *(new)*<br>`apps/web/src/stores/player.ts`<br>`apps/web/src/App.vue`<br>`apps/web/src/components/app-shell/CommandPalette.vue` *(new)*<br>`apps/web/src/components/app-shell/commandRegistry.ts` *(new)*<br>`apps/web/src/components/app-shell/__tests__/commandPalette.spec.ts` *(new)*<br>`apps/web/src/components/media/MiniPlayerBar.vue`<br>`apps/web/src/components/player/AudioVisualizer.vue` *(new)*<br>`apps/web/src/components/player/AudioFocusStage.vue` *(new)*<br>`apps/web/src/components/player/SleepTimerPanel.vue` *(new)*<br>`apps/web/src/components/player/__tests__/audioVisualizer.spec.ts` *(new)*<br>`apps/web/src/pages/player/hooks/useSleepTimerController.ts` *(new)*<br>`apps/web/src/pages/player/hooks/__tests__/sleepTimer.spec.ts` *(new)*<br>`apps/web/src/pages/search/index.vue` |
| **Dev 3** (`kubuntu-web-engineer-b`) | CC Subtitles Store + `SubtitleOverlay` + `SubtitleLyricsPanel` + Practice A-B Bookmarks in `LoopPanel` + `MediaPlayer` / `PlayerView` / `useWebPlayerPage` / `VideoDetailView` wiring & integration tests | `apps/web/src/stores/subtitles.ts` *(new)*<br>`apps/web/src/stores/__tests__/subtitles.spec.ts` *(new)*<br>`apps/web/src/components/player/SubtitleOverlay.vue` *(new)*<br>`apps/web/src/components/player/SubtitleLyricsPanel.vue` *(new)*<br>`apps/web/src/components/player/LoopPanel.vue`<br>`apps/web/src/components/player/__tests__/subtitleLyrics.spec.ts` *(new)*<br>`apps/web/src/components/player/__tests__/loopBookmarks.spec.ts` *(new)*<br>`apps/web/src/components/media/MediaPlayer.vue`<br>`apps/web/src/pages/player/hooks/useWebPlayerPage.ts`<br>`apps/web/src/pages/player/hooks/__tests__/useWebPlayerPage.spec.ts`<br>`apps/web/src/pages/player/components/PlayerView.vue`<br>`apps/web/src/pages/video-detail/components/VideoDetailView.vue`<br>`apps/web/src/pages/video-detail/index.vue`<br>`apps/web/src/pages/__tests__/playerUi.spec.ts`<br>`apps/web/src/pages/__tests__/videoDetailIntegration.spec.ts` |

### Frozen Cross-Component Interfaces (Dev 2 → Dev 3)

1. **`AudioFocusStage.vue` (Owned by Dev 2, mounted in `PlayerView.vue` by Dev 3)**:
   - Props: `active: boolean; backgroundHidden?: boolean; playing: boolean; title: string; authorName: string; posterUrl?: string; activeCueText?: string; eqEnabled?: boolean; loopActive?: boolean; sleepLabel?: string | null; vocalActive?: boolean`
2. **`SleepTimerPanel.vue` (Owned by Dev 2, mounted in `PlayerView.vue` & `MiniPlayerBar.vue`)**:
   - Props: `mode: SleepTimerMode; preset: SleepTimerPreset; formattedRemaining: string; fading: boolean`
   - Emits: `select: [preset: SleepTimerPreset]`
3. **`useSleepTimerController(options)` (Owned by Dev 2, called in `useWebPlayerPage.ts` by Dev 3)**:
   - Options: `{ isPlaying: () => boolean; getVolume: () => number; applyFadeVolume: (v: number) => Promise<void>; restoreVolume: (v: number) => Promise<void>; pausePlayback: () => Promise<void>; notify: (msg: string) => void }`
   - Returns: `{ selectPreset(preset: SleepTimerPreset): void; onManualVolumeChange(): void; handleTrackEnded(): boolean }`

### Recommended Orchestration Sequence
1. Branch `sprint/3-practice-studio-subtitles` from merged Sprint 2 `main` on `kubuntu`.
2. **Wave 1 (Parallel)**: **Dev 1** starts immediately on all Rust crates; **Dev 2 — Step 2A (5 min)** commits the frozen Contracts/Types/Services/Mocks + `stores/sleepTimer.ts` + `stores/player.ts` + component interface stubs (`AudioFocusStage.vue`, `SleepTimerPanel.vue`, `useSleepTimerController.ts`).
3. **Wave 2 (Full Parallel)**: **Dev 1**, **Dev 2 Step 2B**, and **Dev 3** execute 100% concurrently with zero conflicts and green `vue-tsc`/`vitest` from second 1.
4. **Wave 3 (Verification Gate)**: `cargo test --workspace`, `cargo test -p miaobb-native-host --features test-fixtures`, `check:architecture`, `check:ui-rules`, `vitest`, `vue-tsc`, `vite build`, Architect diff review, and UXO + QA real-device verification!
