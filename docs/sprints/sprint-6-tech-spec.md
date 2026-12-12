# MiaoMusic Sprint 6 Technical Blueprint (`sprint-6-tech-spec.md`)

- **Version**: v1.0
- **Author**: Chief Architect (`studio-architect`)
- **Target Git Branch**: `sprint/6-pitch-charts-portability` (branched from merged Sprint 5 `main`)
- **PRD & Charter References**: [`docs/sprints/sprint-6-prd.md`](./sprint-6-prd.md) · [`docs/sprints/product-principles.md`](./product-principles.md)

---

## 0. Architectural Principles & Non-Negotiable Guardrails

1. **Charter Iron Law #1 (Plugin-First Universal Media Architecture)**:
   - Pitch shifting (`±12` semitones + `±50¢`) and Loudness Leveling **MUST** live 100% inside the standalone universal plugin `plugins/pitch/` (`org.miaobb.pitch` v1.0.0) — **ZERO** DSP, UI, or settings keys hardcoded into Core `WebPipeline.ts`, `PlayerView.vue`, or `AppSettings`.
   - Composes cleanly in the universal DAG via `order: { stage: 250 }` between `org.miaobb.separation` (`stage: 200`) and `org.miaobb.equalizer` (`stage: 300`).
2. **Charter Iron Law #2 (Editorial Minimalist "A · 纯白" Aesthetic)**:
   - Zero box-in-box cards, zero badge soup (chart ranks use bare monospace `01–20` numerals, never colored medals/trophies), hairline `1px solid var(--line)` dividers, strict Light `#ffffff` / Dark `#141414` monochrome tokens.
3. **Codebase Invariants**:
   - `native/core`: `#![forbid(unsafe_code)]`, `#[serde(default)]` lenient deserialization, `test-fixtures` feature parity.
   - `check:architecture`: zero relative imports in `apps/web/src`, zero direct Web I/O outside `hybrid/` & `playback/`, zero Store → Service/Hybrid/Contract imports. (All file download/picker fallback logic belongs in `apps/web/src/hybrid/FileTransfer.ts`!)
   - `check:ui-rules`: **ZERO `box-sizing` / `boxSizing`** declarations anywhere outside `packages/ui/src/styles.css` (including `plugins/pitch/panel.html` and `plugins/pitch/web/panel.js`!), **ZERO `v-html`**, **ZERO H5 `requestFullscreen()`**.
   - Audio budget: `org.miaobb.pitch` processes a 4096-frame stereo block in **`<= 12ms`** (target `< 4ms` pure Float32Array), zero inner-loop heap allocations, zero audio underruns when chained with `org.miaobb.equalizer`.

---

## 1. Universal Plugin #3: `plugins/pitch/` (`org.miaobb.pitch` v1.0.0)

### 1.1 Directory Layout & Manifest (`plugins/pitch/plugin.json`)

```text
plugins/pitch/
├── plugin.json        # manifestVersion: 2, sdk: "^1.1.0", node id: "pitch", blockFrames: 4096
├── panel.html         # Editorial Frame-08 hairline plugin UI (@miaomusic/ui custom elements)
├── README.md
└── web/
    ├── dsp.js         # Zero-dependency Float32 stereo WSOLA pitch shifter + loudness leveler + limiter
    ├── index.js       # WebPlugin entry: createPlan (stage: 250), createNode, call (settings), dispose
    └── panel.js       # Panel controller via @miaobb/plugin-sdk/panel + @miaomusic/ui
```

**`plugins/pitch/plugin.json`** (verified against `native/plugin-packages/src/registry.rs::Manifest`):
```json
{
  "manifestVersion": 2,
  "id": "org.miaobb.pitch",
  "version": "1.0.0",
  "name": "升降调与音量均衡",
  "description": "零模型实时保速升降调（±12 半音与音分微调）及智能响度平滑，支持与人声分离、均衡器自由串联。",
  "sdk": "^1.1.0",
  "entry": "index.mjs",
  "ui": "panel.html",
  "nodes": [
    {
      "id": "pitch",
      "name": "升降调与音量均衡",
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

### 1.2 Optimal DAG Stage Ordering (`order: { stage: 250 }`)

In `plugins/pitch/web/index.js`:
```js
export function createPlan(_context, selection) {
  if (selection.nodeId !== 'pitch') throw Error('UNKNOWN_EFFECT')
  return {
    nodes: [{ id: 'pitch', nodeId: 'pitch' }],
    edges: [],
    inputs: [{ kind: 'audio', to: { node: 'pitch', port: 0 } }],
    outputs: [{ kind: 'audio', from: { node: 'pitch', port: 0 } }],
    order: { stage: 250 },
  }
}
```

**Why `stage: 250` is mathematically optimal in `planner.ts`**:
1. `$source -> org.miaobb.separation (stage: 200, stems[277440] -> blend[4096]) -> org.miaobb.pitch (stage: 250, pitch[4096]) -> org.miaobb.equalizer (stage: 300, eq[4096]) -> $audioOutput`.
2. MDX-Net stem separation (`200`) always sees the unmodified original frequency spectrum (optimal vocal/instrumental masks).
3. Pitch shifting & loudness leveling (`250`) run *before* 10-band EQ (`300`), so EQ bands shape the final transposed spectrum and EQ's output limiter protects against downstream tonal boosts.
4. Because `pitch` declares `blockFrames: 4096`, `WebGraph.audioWindow()` executes it in the `1920`-frame (`40ms`) tail path — real-time slider changes hit `rpc('parameters')` with **`<= 40ms` latency, 0 restarts, and 0 re-inference of separation**!

### 1.3 Numeric Parameter Slot Contract (`Record<string, number>`)

| Slot | Parameter | Range | Default (Neutral) |
| :--- | :--- | :--- | :--- |
| `0` | Semitones (`半音`) | `-12 .. +12` (step `1`) | `0` |
| `1` | Fine-Tune Cents (`音分`) | `-50 .. +50` (step `5`) | `0` |
| `2` | Loudness Leveling Enabled | `0 \| 1` | `0` |
| `3` | Target Loudness (LUFS) | `-20 .. -12` | `-16` |
| `4` | Active Gate (`1` active, `0` bypass) | `0 \| 1` | `1` |
| `5` | Safety Soft Limiter (`1` on, `0` off) | `0 \| 1` | `1` |

### 1.4 Pure-CPU Zero-Alloc Float32 Stereo DSP Engine (`plugins/pitch/web/dsp.js`)

1. **Tempo-Preserving Stereo-Linked WSOLA + Cubic Resampling Pitch Shifter**:
   - Pitch ratio `r = 2 ** ((semitones + cents / 100) / 12)` (`0.5` at `-12st` .. `2.0` at `+12st`).
   - **Fixed Geometry (pre-allocated once inside `createPitchProcessor`)**:
     - Synthesis grain window `W = 2048` samples (~42.7ms @ 48kHz), synthesis hop `Hs = 1024` (50% COLA Hann window: `hann[i] + hann[i + 1024] === 1.0` → **0.0 dB amplitude ripple**).
     - Power-of-2 stereo input ring buffers `ringL`, `ringR` (`RING_SIZE = 16384`, mask `16383`) + OLA output accumulator ring `olaL`, `olaR` (`OLA_SIZE = 16384`).
     - Analysis grain read length `L_in = ceil(W * r)`, resampled to `W` samples via 4-point Catmull-Rom / Hermite cubic interpolation into pre-allocated scratch buffers `grainL`, `grainR`.
     - **Stereo-Linked WSOLA Phase Search**:
       - Searches `±192` samples around nominal analysis cursor using 4×-decimated mono cross-correlation (`96` candidate lags × `64` taps ≈ `6,144` FMAs per `1024`-sample hop → `< 0.15ms` per `4096` frames!).
       - Applies the **identical optimal lag** to both L and R channels — preserving 100% stereo phase coherence (zero L/R comb-filtering).
     - **Clock-Exact Output**: consumes `frames` samples and emits exact `frames` samples at exact `input.timestamp` (fixed ~42.7ms internal latency, zero tempo/subtitle drift!).
   - **Performance Budget**: ~`1.5–3.5ms` per 4096-frame stereo block in V8 (well below the `<= 12ms` gate and `85.3ms` real-time budget), with **zero heap allocations inside the sample/grain loops**!
2. **Sliding-Window Loudness Leveling + Soft Limiter**:
   - Pre-filter: 1-pole / 2nd-order 80Hz high-pass biquad (blocks DC & sub-sonic rumble from skewing energy estimation; stereo state stored in closure scalars).
   - RMS energy tracker: exponential moving average of `(l*l + r*r) * 0.5` (`tau = 0.40s`, converges in `<= 1.5s` on track change).
   - Silence noise gate: freezes gain adaptation when `rms < 0.004` (`-48 dBFS`) so quiet intros/pauses never pump background hiss!
   - Asymmetric smoother toward `targetRms = 10 ** (targetLufs / 20)` (`-16 LUFS ≈ 0.1585`):
     - Fast attack (`tau_attack = 0.18s`) when turning loud material down (no blast!).
     - Gentle release (`tau_release = 0.85s`) when raising quiet covers (zero breathing!).
     - Clamped gain range: `[-12 dB, +12 dB]` (`[0.251, 3.981]`).
   - Feed-forward `C1`-continuous soft limiter (`knee = 0.89125` = `-1 dBFS`, `tanh` headroom) guarantees strictly `[-1.0, +1.0]` with `0` NaN/Infinity.
3. **Bit-Exact Bypass, Click-Free Transitions & Seek Reset**:
   - **Bit-exact bypass**: when `enabled === 0` OR (`semitones === 0 && cents === 0 && !levelingEnabled`), returns `[input]` directly (`maxAbsError === 0`, zero allocation!).
   - **Seek / sampleRate / contentIdentity discontinuity** (`Math.abs(startFrame - nextExpectedFrame) > 2`): zeros ring/OLA buffers, resets loudness energy to `targetRms^2` (`gain = 1.0`), and snaps parameters cleanly — zero residual audio across seeks!
   - **Contiguous enable/disable or parameter transitions**: `64`-sample (`1.33ms`) linear crossfade eliminates pops/clicks.

### 1.5 Editorial Panel (`plugins/pitch/panel.html` + `web/panel.js`)

Follows `plugins/equalizer/panel.html` & `docs/v2/ui-reference.png` Frame-08 strictly (**zero `box-sizing`**, shared `@miaomusic/ui` tokens & custom elements):
- **Playback mode**:
  1. `.ui-setting-row`: `升降调与音量均衡` + `<m-switch id="enabled">`.
  2. Semitone stepper row: `升降调` + `-` button (`>= 40px`) + `tabular-nums` `<output>` (`原调` / `+2 半音` / `-3 半音`) + `+` button + `<m-slider min="-12" max="12" step="1">`.
  3. Fine-tune row (compact or `<m-accordion label="精细微调">`): `精细微调` + `<output>` (`0¢`) + `<m-slider min="-50" max="50" step="5">`.
  4. `.ui-setting-row`: `智能音量均衡` (hint: `平滑不同视频间的音量落差`) + `<m-switch id="leveling">`.
  5. Right-aligned hairline button `恢复默认`.
- **Settings mode**: default target loudness (`<m-select>`: `-14 LUFS 响亮 / -16 LUFS 标准 / -18 LUFS 柔和`), default leveling switch, safety limiter switch, `恢复默认参数`.
- Persists preferences in plugin-isolated `context.storage` via `plugin.settings.get` / `plugin.settings.set`; clears all timers on `pagehide`.

### 1.6 Build & Verification Tooling (`tool/plugin-pipeline/`)

- **Extend `tool/plugin-pipeline/build-web-plugins.mjs`**:
  - Add `buildPitch()` packaging `target/plugins/web/org.miaobb.pitch-1.0.0-web.mbplugin` (`< 0.5s`, zero ONNX/WASM deps!).
  - Extend `--only=` CLI flag to accept `equalizer | pitch | separation` (default builds `equalizer` + `pitch` + `separation` when models exist).
- **NEW `tool/plugin-pipeline/check-pitch-plugin.mjs`** *(IMPORTANT: do NOT overwrite existing `tool/plugin-pipeline/check-pitch.mjs`, which tests `org.miaobb.separation`'s internal pitch!)*:
  1. Bit-exact bypass (`maxAbsError === 0` when disabled or neutral).
  2. Tempo-preserving pitch accuracy across `[-12, -5, -2, +2, +5, +12]` semitones and `[-50¢, +50¢]` at both `44100 Hz` and `48000 Hz` (dominant zero-crossing / DFT peak matches `f0 * 2^((st + cents/100)/12)` within `±2%`, exact frame count & timestamp preserved).
  3. Stereo phase coherence (correlated stereo sine retains L/R correlation `> 0.95`).
  4. Loudness leveling convergence: `-30 dBFS` quiet sine rises and `-3 dBFS` loud sine attenuates within `<= 1.5s` so output RMS ratio shrinks from `27 dB` gap to `< 4 dB` gap with `0` samples exceeding `1.0` and `0` NaN/Infinity.
  5. Seek discontinuity reset: high-amplitude block at `t = 0s` followed by silent block at `t = 20s` outputs exact `0.0`.
  6. **Performance benchmark**: average processing time over 50 blocks of `4096` frames strictly **`<= 12ms`** (assert fail if exceeded).
  7. **3-Plugin Multi-Stage DAG Composition**: compiles `[equalizer(300), pitch(250), separation(200)]` (deliberately scrambled order!) via `compilePlans()`, asserts exact order `separation -> pitch -> equalizer`, and verifies `WebGraph.audioWindow()` invokes the `277440`-frame separation stub **once** while updating `pitch` and `equalizer` parameters across `1920`-frame tail deliveries.
  8. Archive SHA-256 integrity + `panel.html` zero `box-sizing` override check.

---

## 2. Music Charts & Smart "Similar Radio"

### 2.1 Live-Verified Bilibili Music Chart APIs (Probed on `kubuntu` 2026-12-12)

Live probes against Bilibili public APIs on `kubuntu` revealed **3 critical production behaviors** that prevent broken calls:

| Chart Key | Live Endpoint | Verified Live Result & Schema Traps | Fallback Strategy |
| :--- | :--- | :--- | :--- |
| `popular` | `GET /x/web-interface/popular?pn=1&ps=20` | Already implemented (`code=0`). | — |
| `weekly` | 1. `GET /x/web-interface/popular/series/list` (`data.list[0].number` = `403`, `name` = `"2026第403期 12.04 - 12.10"`)<br>2. `GET /x/web-interface/popular/series/one?number=403` | **CRITICAL**: `series/one` returns **`-352`** without `buvid3` cookie! Seeding `buvid3` via `GET /x/frontend/finger/spi` (`data.b_3`) makes it return **`code=0`, 48 items**! **Schema catch**: `rcmd_reason` is a plain `String` here (not `{ content }`), so deserialize leniently (`String` OR `{ content }`). | Fall back to `fetch_popular_feed(1)` if `-352` or empty. |
| `rank_music` | `GET /x/web-interface/ranking/v2?rid=3&type=all` | **`code=0`, 97 items**! Standard `{ bvid, aid, title, duration (u64 secs), pic, pubdate, owner: { mid, name, face }, stat: { view, danmaku }, tid, tname }`. | Fall back to `fetch_region_feed("music", 3, 1)`. |
| `rank_cover` | `GET /x/web-interface/ranking/region?rid=31&day=7&original=0` | **CRITICAL**: `/x/web-interface/ranking/v2?rid=31` returns **`-400`** and `/x/web-interface/dynamic/region?rid=31` returns **`-404`**! `ranking/region?rid=31&day=7` returns **`code=0`** (9 items) with **different field types**: `aid` is a **String**, `duration` is **`"MM:SS"` String**, `author`/`mid`/`play`/`video_review` are top-level! | Dedupe-enrich to 20 items from `ranking/v2?rid=3` entries matching `tid ∈ {31, 59}` (`翻唱`/`演奏`), then `ranking/v2?rid=3` top 20 if still `< 10`. |

- **Lazy `buvid3` Seeding (`native/core/src/infrastructure/bilibili.rs`)**:
  - Add `buvid_seeded: AtomicBool` (or `Mutex<bool>`) + `async fn ensure_buvid3(&self)` that fetches `GET /x/frontend/finger/spi` once per client lifetime (skipping if `cookies` already contains `buvid3` or custom test origin doesn't mock it), storing `buvid3=<b_3>; Domain=.bilibili.com; Path=/` in `self.cookies`!
- **RPC Extension (`feed.recommended` — backwards-compatible!)**:
  - Extend `FeedCategoryDto`: `'rcmd' | 'popular' | 'weekly' | 'rank_music' | 'rank_cover' | 'music' | 'cover' | 'performance' | 'live'`.
  - Extend `FeedPageDto` with optional `chartLabel?: string` (e.g. `"2026第403期 12.04 - 12.10"` for `weekly`).
  - `HomePage` `热门` tab renders a quiet hairline sub-strip (`全站热门 · 每周必看 · 音乐榜 · 翻唱榜`) + right-aligned ghost button **`播放榜单`** (loads top 20 into `queueStore` and starts track 1).
  - `VideoTile.vue` accepts optional `rankIndex?: number`: displays a stark monochrome `tabular-nums` `01`..`20` prefix (zero colored trophies/medals/badge soup).

### 2.2 Smart "Similar Radio" Mode (Pure Frontend on `queueStore` + `video.related`)

- **Store State (`apps/web/src/stores/queue.ts`)**:
  ```ts
  radioActive: boolean
  radioSeedVideoId: string | null
  radioSeedTitle: string
  radioSeenIds: string[] // bounded FIFO set (max 120) preventing duplicates
  ```
  Actions:
  - `startRadio(seed: QueueItem, related: QueueItem[])`: activates radio, sets `radioSeedVideoId`/`radioSeedTitle`, seeds `radioSeenIds`, replaces queue with `[seed, ...dedupedRelated]` at `index = 0` (forces `playMode = 'order'`, `autoNext = true`).
  - `appendRadioTracks(incoming: QueueItem[])`: filters out `radioSeenIds` and existing `items`, appends up to 10 tracks; trims played head entries when `currentIndex > 30` (adjusting `currentIndex` safely so queue memory stays bounded!).
  - `stopRadio()`: sets `radioActive = false`, clears seed metadata (leaves current remaining queue intact without stopping playback!).
  - `clear()`: also resets `radioActive = false` (AC-RAD-1).
- **Auto-Refill Hook (`apps/web/src/pages/player/hooks/useWebPlayerPage.ts`)**:
  - Watches `() => [queueStore.radioActive, queueStore.currentIndex, queueStore.items.length]` (guarded by `radioRefilling` lock + `radioIntent` token).
  - Whenever `radioActive && remaining <= 2` (`items.length - 1 - currentIndex <= 2`), fetches `services.catalog.related(lastTrack.videoId)` (fallback to `currentTrack.videoId`), converts via `mapRelatedToQueueItem`, and calls `queueStore.appendRadioTracks(...)` silently in background!
  - Works seamlessly with Sprint 2 background `MiniPlayerBar` playback (zero route hijacking!) and Sprint 3 Sleep Timer (`end-of-track` & countdown both intercept cleanly before advancing!).
- **Entry Points**:
  - `WatchQueuePanel.vue` & `PlayerQueuePanel.vue`: quiet hairline `相似电台` trigger + active status line `相似电台 · 自动续播相关推荐` with `退出电台` text button.
  - `CommandPalette.vue` (`Ctrl/Cmd + K`): `开启相似电台` / `退出相似电台` command when a session is active.

---

## 3. Cross-Device Local Playlist & Loop Bookmarks Portability (`.miaomusic.json` & `.m3u8`)

### 3.1 Open Portable Backup Schema (`schemaVersion: 1`)

```ts
export interface MiaoBackupFolderNode {
  name: string
  videoIds: string[]
  children: MiaoBackupFolderNode[]
}

export interface MiaoBackupVideo {
  videoId: string
  bvid: string
  title: string
  creator: string
  durationMs: number
  coverUrl: string
}

export interface MiaoBackupBookmark {
  videoId: string
  partId?: string | null
  label: string
  startMs: number
  endMs: number
  createdAt: number
}

export interface MiaoBackupV1 {
  schemaVersion: 1
  app: 'MiaoMusic'
  exportedAt: string // ISO-8601
  favorites: {
    rootName: string
    videoIds: string[]
    children: MiaoBackupFolderNode[]
  }
  videos: MiaoBackupVideo[]
  bookmarks: MiaoBackupBookmark[]
}
```

**M3U8 Format (`library.exportM3u8`)**:
```m3u8
#EXTM3U
#PLAYLIST:练唱歌单
#EXTINF:245,音乐现场 - 晴天 Live
https://www.bilibili.com/video/BV1xx411c7mD
```
(Sanitizes `\r`/`\n` in titles/creators so M3U8 lines can never inject directives!)

### 3.2 Rust RPCs & Non-Destructive Merge Guarantees

| RPC Method | Request | Response |
| :--- | :--- | :--- |
| `library.exportJson` | `{}` | `{ filename, mimeType, content, stats: { folders, videos, bookmarks } }` |
| `library.exportM3u8` | `{ nodeId: string }` | `{ filename, mimeType, content, count }` |
| `library.importJson` | `{ content: string; mode?: 'merge' \| 'subfolder' }` | `{ importedFolders, importedVideos, importedBookmarks, skippedDuplicates, revision }` |

**Strict Validation & Non-Destructive Merge (`native/core/src/infrastructure/storage/sqlite.rs`)**:
1. Hard bounds before mutating anything: `content.len() <= 5 * 1024 * 1024` (5 MB), `schemaVersion == 1`, max tree depth `<= 10`, total folders `<= 200`, total videos `<= 5000`, total bookmarks `<= 2000`. Any malformed JSON or invalid schema returns `INVALID_BACKUP_FORMAT` (0 partial writes, 0 panic!).
2. **Non-destructive folder merge**:
   - `mode: 'merge'` (default): matches child folders by trimmed name under each parent; reuses existing folder or creates new folder with fresh UUID; deduplicates `video_ids` preserving existing order.
   - `mode: 'subfolder'`: mounts imported tree under a new root child `导入的收藏 · YYYY-MM-DD`.
3. **Video metadata merge**: preserves existing `StoredFavoriteVideo` records; inserts missing `videoId`s with sanitized strings.
4. **Bookmark merge**: deduplicates by `(video_id, part_id, start_ms, end_ms)` (skipping invalid spans `< 100ms`), enforces UTF-8-safe 40-char labels and 50/scope cap, preserves all existing user bookmarks.
5. Persists updated favorites, videos, and bookmarks atomically in SQLite transaction, bumps `revision`, and publishes `favorites.changed` event!

### 3.3 3-Platform File Save / Open (`apps/web/src/hybrid/FileTransfer.ts`)

Keeps 100% of file/Blob/native-dialog I/O strictly inside `apps/web/src/hybrid/` (`check:architecture` compliant!):
- **Electron Desktop (`apps/desktop/src/main.mjs`)**:
  - `system.saveTextFile`: `{ suggestedName, content, filters }` → `dialog.showSaveDialog` + `writeFile(..., 'utf8')` → `{ saved: boolean }`.
  - `system.openTextFile`: `{ filters, maxBytes }` → `dialog.showOpenDialog` + size guard (`<= 5 MB`) + `readFile(..., 'utf8')` → `{ canceled: boolean, filename?: string, content?: string }`.
- **Web & Android WebView Fallback (`FileTransfer.ts`)**:
  - Export: creates `new Blob([content], { type: mimeType })`, triggers ephemeral `<a download>` click, immediately revokes object URL (`setTimeout(() => URL.revokeObjectURL(url), 1000)`).
  - Import: creates ephemeral `<input type="file" accept=".json,.miaomusic.json">`, reads via `file.text()` with `<= 5 MB` size guard before invoking `services.library.importJson(...)`.

---

## 4. Paste URL Jump (`?p=&t=`), Timestamp Share, UP-Only Comments & `-101` Session Expiry

### 4.1 Bilibili URL / BV / AV Parser (`apps/web/src/utils/bilibiliUrl.ts`) & Rust `av` Support

- **Pure parser `parseBilibiliVideoInput(raw: string)`**:
  - Matches:
    - Bare BV: `BV1[0-9A-Za-z]{9,11}`
    - Bare AV: `av\d+` / `AV\d+`
    - URLs: `https?://(www\.|m\.)?bilibili\.com/video/(BV[0-9A-Za-z]{9,11}|av\d+)` with query params:
      - `p=<int >= 1>` (1-based part number)
      - `t=<seconds>` supporting `83`, `83s`, `1m23s`, `1h02m03s`, `83.5` (clamped `>= 0`, rounded integer seconds)
  - Returns `{ videoId, partNumber, startSeconds, label } | null`.
- **Rust `av` ID Support (`native/core/src/infrastructure/bilibili.rs::get_video_detail`)**:
  - Currently `get_video_detail` passes `("bvid", bvid)` unconditionally!
  - Fix: detect `av<digits>` (case-insensitive) → sign `/x/web-interface/wbi/view` with `("aid", digits)` instead of `("bvid", ...)`! Bilibili returns the canonical `data.bvid`, so `VideoDetail.summary.bvid` seamlessly resolves `av170001` → canonical `BV...`!
- **Integration**:
  - `SearchPageView` / `useSearchPage`: shows top hairline quick-jump row `打开视频 BV...（P2 · 跳至 01:23）` whenever `parseBilibiliVideoInput(query)` matches; pressing Enter on a full URL or clicking the row navigates to `/video/${videoId}` with `{ p?, t? }` query params!
  - `CommandPalette` (`Ctrl/Cmd + K`): pins the identical quick-jump command at index `0` when query matches.
  - `VideoDetailPage`: resolves `p` (1-based index into `detail.parts`) & `t` (seconds → `startMs`, overriding local watch-history resume!), starts playback at `(partId, startMs)`, and calls `router.replace` stripping consumed `t` (and `p`) from query so reloads never re-seek!

### 4.2 Copy Timestamp Share Link (`VideoInteractBar.vue`)
- Clicking the compact BV copy trigger opens a minimal 2-row hairline `UiPopover`:
  1. `复制视频链接` → `https://www.bilibili.com/video/${bvid}`
  2. `复制当前进度链接（${mm:ss}）` → `https://www.bilibili.com/video/${bvid}?t=${sec}` (enabled whenever current position `> 0`, copies and flashes `已复制 01:23 进度链接`).

### 4.3 Comment "只看 UP 主" Filter (`CommentSection.vue`)
- Add optional `authorMid?: string | null` prop on `CommentSection.vue` (passed from `VideoDetailView.vue` via `detail.authorId`).
- Add frameless text toggle **`只看 UP 主`** (active = `var(--ink)` bold + hairline underline) on the right side of the `按热度 | 按时间` header row.
- Client-side predicate (zero extra Bilibili API calls!):
  - `isFromUp(comment) = comment.isUp || (Boolean(authorMid) && comment.memberMid === authorMid)`.
  - Keeps any root/pinned comment where `isFromUp(root)` OR any item in `root.repliesPreview` OR loaded `state.replies[root.rpid]?.items` satisfies `isFromUp`.
  - Empty match shows quiet copy `已加载评论中暂无 UP 主发言` while preserving the `加载更多` trigger so users can scan deeper pages.
- *(P1)*: When loaded comments `>= 20`, show a subtle borderless keyword filter input (`筛选已加载评论…`).

### 4.4 Unified `-101` Session Expiry Banner (`NativeServices` → `useAppBootstrap` → `AppShell`)
- **Zero Store Import in `NativeServices.ts`**:
  - Inside `NativeServices.ts` `call()`: when an error normalizes to `AppError` with `code === 'AUTH_REQUIRED'`, emit a local synthetic event `{ topic: 'auth.expired', revision: '0' }` to `this.#listeners`.
  - In `useAppBootstrap.ts`: subscribe to `event.topic === 'auth.expired'`; **only if `authStore.status === 'authenticated'`** (distinguishing expired cookie from normal guest browsing!), call `authStore.markSessionExpired()`.
  - In `useAuthStore`: add `sessionExpired: boolean` (default `false`), `markSessionExpired()`, `clearSessionExpired()`; reset `sessionExpired = false` inside `replace('authenticated', ...)` and `replace('anonymous', null)`.
  - In `AppShell.vue`: render a quiet, non-blocking monochrome hairline bar under the topbar when `sessionExpired === true`:
    `B 站登录状态已过期` · `重新扫码登录` (`/login`) + `×` dismiss — local playback, local favorites, and local bookmarks remain 100% functional!

---

## 5. 100% Disjoint File Ownership & Parallel Execution Plan (`sprint/6-pitch-charts-portability`)

### Stage 0 — Shared Contracts Prerequisite (~5 min, Commit First)
| File | Scope |
| :--- | :--- |
| `packages/contracts/src/app-methods.ts` | Extend `FeedCategoryDto` (`weekly`, `rank_music`, `rank_cover`), `FeedPageDto.chartLabel`, add `library.exportJson`, `library.exportM3u8`, `library.importJson`, `system.saveTextFile`, `system.openTextFile` |
| `apps/web/src/types/feed.ts`, `apps/web/src/types/library.ts` *(new)* | Shared chart & backup TypeScript domain models |

### Stage 1 — 100% Disjoint 3-Engineer Parallel Fan-Out (ZERO File Overlap!)

| Engineer | Exclusive File Ownership |
| :--- | :--- |
| **Dev 1 — Rust Core/Host & Electron File IPC** | `native/core/src/domain/catalog.rs`, `native/core/src/infrastructure/bilibili.rs`, `native/core/src/infrastructure/storage/sqlite.rs`, `native/core/tests/bilibili_adapter.rs`, `native/core/tests/native_storage.rs`, `native/host/src/source.rs`, `native/host/src/fixture.rs`, `native/host/src/host.rs`, `native/host/tests/sprint6_rpc.rs` *(new)*, `apps/desktop/src/main.mjs` |
| **Dev 2 — Universal Plugin #3 (`plugins/pitch`) & Pipeline Tooling** | `plugins/pitch/**` *(new: `plugin.json`, `panel.html`, `README.md`, `web/dsp.js`, `web/index.js`, `web/panel.js`)*, `tool/plugin-pipeline/build-web-plugins.mjs`, `tool/plugin-pipeline/check-pitch-plugin.mjs` *(new)* |
| **Dev 3 — Web Core (Charts, Smart Radio, Portability UI, URL Jump, Timestamp Share, UP-Only Comments, `-101` Banner)** | `apps/web/src/utils/bilibiliUrl.ts` *(new)*, `apps/web/src/hybrid/FileTransfer.ts` *(new)*, `apps/web/src/services/NativeServices.ts`, `apps/web/test-support/MockNativeTransport.ts`, `apps/web/src/app/bootstrap/useAppBootstrap.ts`, `apps/web/src/stores/auth.ts`, `apps/web/src/stores/feed.ts`, `apps/web/src/stores/queue.ts`, `apps/web/src/App.vue`, `apps/web/src/components/app-shell/AppShell.vue`, `apps/web/src/components/command/commandRegistry.ts`, `apps/web/src/components/command/CommandPalette.vue`, `apps/web/src/components/media/VideoTile.vue`, `apps/web/src/pages/home/**`, `apps/web/src/pages/player/hooks/useWebPlayerPage.ts`, `apps/web/src/components/player/PlayerQueuePanel.vue`, `apps/web/src/components/video/WatchQueuePanel.vue`, `apps/web/src/pages/favorites/**`, `apps/web/src/pages/settings/**`, `apps/web/src/pages/search/**`, `apps/web/src/pages/video-detail/**`, `apps/web/src/components/video/VideoInteractBar.vue`, `apps/web/src/components/comments/CommentSection.vue`, `apps/web/src/**/__tests__/**` |

### Verification Checklist (Merge Gate)
1. `node tool/plugin-pipeline/build-web-plugins.mjs --only=pitch` & `node tool/plugin-pipeline/check-pitch-plugin.mjs` (all 8 DSP/perf/3-plugin DAG/archive assertions PASS, `<= 12ms` per 4096-frame block).
2. `cargo test --workspace` & `cargo test --manifest-path native/host/Cargo.toml --features test-fixtures` (all chart, `av` detail, backup merge/validation tests PASS).
3. `npm --prefix apps/web run check:architecture && npm --prefix apps/web run check:ui-rules && npm --prefix apps/web run lint && npm --prefix apps/web test && npm --prefix apps/web run build`.
4. Chief Architect Merge Gate + UXO + QA sign-off (Desktop AppImage + Xiaomi Pad 5 Pro + Phone viewports, Light & Dark).
