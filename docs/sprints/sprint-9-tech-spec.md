# MiaoMusic Sprint 9 Technical Architecture Spec (Draft)

- **Status**: Pre-Planning Draft (move to `docs/sprints/sprint-9-tech-spec.md` once `sprint/9-scenes-lyrics-chapters-resilience` branches from `main`)
- **Author**: Chief Architect (`studio-architect`)
- **Target Branch**: `sprint/9-scenes-lyrics-chapters-resilience`
- **Aligned Docs**:
  - `docs/sprints/product-principles.md` (v2.0 Laws 1–5)
  - `scratch/sprint-9-prd-draft.md`
- **Live Verified Baseline**:
  - Live Bilibili probe on `kubuntu` confirmed `GET /x/player/wbi/v2?bvid=BV1bdZxYCEXi&cid=29177677875` returns `data.view_points[]` even unauthenticated with exact live keys `{ "type": 2, "from": 0, "to": 224, "content": "星と仆らと", "imgUrl": "http://i0.hdslb.com/bfs/vchapter/..." }`.
  - Inspected `pipeline.worker.ts:66` (`prepare()` returns high-level user `nodes: selections`), all 5 plugins (`separation`, `pitch`, `equalizer`, `dynamics`, `reverb` — all store live DSP state directly inside `ProcessingNodeSelection.{parameters, configuration}`), `WebPipeline.ts:15,184,278–306`, `indexedSource.ts:50–75`, `apps/desktop/src/file-dialogs.mjs` (already supports arbitrary `filters` & `maxBytes <= 5 MB` — zero Electron changes required!), `FileTransfer.ts`, `sqlite.rs`, and `CommentSection.vue` / `CommentItem.vue`.

---

## 0. Architectural Invariants (Non-Negotiable Merge Gates)

1. **Law 1 — 100% Plugin-Agnostic Audio Chain Scenes**:
   - **Zero** references to `org.miaobb.*` anywhere in Rust (`native/`) or Web Core (`apps/web/src/`) scene storage, RPCs, stores, commands, or UI.
   - Scenes serialize and restore strictly generic `ProcessingNodeSelection[]` (`{ pluginId, nodeId, parameters?, configuration? }`) — never calling plugin-private `plugin.settings.set`. Every `.mbplugin` panel already hydrates from `player.getGraph().nodes[].{parameters, configuration}` on open, so arbitrary installed and future v2 `.mbplugin`s compose seamlessly.
2. **Law 5 — Strict Zero-Network & Zero-DOM Gating**:
   - `showVideoChapters` defaults to **`false`** in SQLite `AppSettings.extra`.
   - When `showSubtitles === false && showVideoChapters === false`: **0** calls to `/x/player/wbi/v2`, **0** SQLite reads to `local_lyrics_v1`, **0** chapter/lyrics DOM nodes.
   - When `showSubtitles === true && showVideoChapters === true`: **exactly 1** upstream `/x/player/wbi/v2` call per `(cid, authState)` via shared Rust cache + single frontend handoff.
   - When `showVideoChapters === true` on a video without chapters (`chapters.length === 0`): **0** chapter DOM nodes.
3. **Codebase Guardrails**:
   - `#![forbid(unsafe_code)]` in `native/core`; `#[serde(default)]` backwards compatibility on all SQLite & backup JSON structs; full `test-fixtures` parity.
   - `check:architecture`: zero relative imports, zero direct Web I/O outside `hybrid/` & `playback/`, zero Store → Service/Contract imports.
   - `check:ui-rules`: zero `box-sizing` outside `packages/ui/src/styles.css`, zero `v-html`, zero `backdrop-filter`, zero H5 Fullscreen API.
   - Zero degradation to Vocal Separation GPU/cache pipeline, 5-Plugin Master DAG (`200 → 250 → 300 → 325 → 350`), and 60fps A/V sync (`rAF p99 <= 20ms`, `0` long tasks `> 50ms`).

---

## 1. Pillar 1 — 100% Plugin-Agnostic Audio Chain Scenes (`audioScenes.*`)

### 1.1 Data Model & SQLite Storage (`native/core/src/infrastructure/storage/sqlite.rs`)

Stored in `app_state` under key `"audio_scenes_v1"` as a JSON array of `StoredAudioScene`:

```rust
pub const AUDIO_SCENES_STATE_KEY: &str = "audio_scenes_v1";
pub const MAX_AUDIO_SCENES: usize = 20;
pub const MAX_AUDIO_SCENE_NAME_CHARS: usize = 32;
pub const MAX_AUDIO_SCENE_NODES: usize = 16;
pub const MAX_AUDIO_SCENE_PARAMS_PER_NODE: usize = 64;
pub const MAX_AUDIO_SCENE_CONFIG_BYTES: usize = 8 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredAudioSceneNode {
    pub plugin_id: String,
    pub node_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameters: Option<BTreeMap<String, f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub configuration: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredAudioScene {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub nodes: Vec<StoredAudioSceneNode>,
}
```

**Validation & Sanitization Rules (`validate_audio_scene_input`)**:
- `name`: strip control chars (`sanitize_plain_text`), trim; must be `1..=32` Unicode scalar chars (`chars().count()`), else `INVALID_REQUEST`.
- `nodes`: must have `1..=16` entries (`MAX_AUDIO_SCENE_NODES`); empty `nodes` rejected (use `全部直通` to clear active nodes rather than saving an empty scene).
- Per node:
  - `plugin_id` & `node_id`: trimmed, non-empty, `<= 128` chars; reject `plugin_id == "$host"`.
  - Strip any transient `instanceId` field (never persisted).
  - `parameters`: optional map; `<= 64` entries; every key non-empty `<= 64` chars; every value `f64::is_finite()` (reject `NaN`/`Infinity`).
  - `configuration`: optional JSON object; serialized UTF-8 byte length `<= 8192` bytes.
- **Upsert & Cap Semantics (`save_audio_scene`)**:
  - If `id` matches an existing scene OR trimmed case-insensitive `name` matches an existing scene -> update that scene in place (`nodes`, `name`, `updated_at = now_ms`, preserving `id` & `created_at`).
  - Otherwise, if `scenes.len() >= MAX_AUDIO_SCENES` -> return `StorageError::LimitExceeded("声效场景数量已达上限（20 个）")` mapped to `HostError::InvalidRequest`.
  - Sort scenes by `updated_at` descending so most recently saved/updated scenes appear first.

### 1.2 RPC Contracts (`native/host/src/host.rs` & `packages/contracts/src/app-methods.ts`)

| RPC Method | Request | Response |
| :--- | :--- | :--- |
| `audioScenes.list` | `{}` | `{ items: AudioSceneDto[] }` |
| `audioScenes.save` | `{ id?: string; name: string; nodes: AudioSceneNodeDto[] }` | `{ item: AudioSceneDto; items: AudioSceneDto[] }` |
| `audioScenes.remove` | `{ id: string }` | `{ removed: boolean; items: AudioSceneDto[] }` |

### 1.3 `.miaomusic.json` Backup Integration (P1 — Backwards Compatible!)

- Extend `MiaoBackupV1` in `native/core/src/infrastructure/storage/sqlite.rs`:
  ```rust
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub audio_scenes: Vec<StoredAudioScene>,
  ```
  - Keeps `schema_version: 1` so older Sprint 6–8 backups import with zero errors (`audio_scenes` defaults to `[]`).
- Extend `LibraryExportStats`: add `pub audio_scenes: usize` (serialized as `audioScenes` in `host.rs`).
- Extend `LibraryImportSummary`: add `pub imported_audio_scenes: usize` (serialized as `importedAudioScenes` in `host.rs`).
- On `import_library_json`:
  - Validate every incoming scene through `validate_audio_scene_input` (reject malformed backups before opening the write transaction!).
  - Deduplicate against existing scenes by trimmed case-insensitive `name` (skip duplicate -> `summary.skipped_duplicates += 1`).
  - Stop adding once `merged_scenes.len() >= MAX_AUDIO_SCENES` (do not fail import if existing + incoming exceeds 20; simply cap at 20 and count overflow as skipped).
  - Persist `audio_scenes_v1` **atomically inside the same SQLite transaction** as `favorites`, `favorite_videos`, and `loop_bookmarks`!

### 1.4 Frontend Recall & Graceful Degradation (`stores/audioScenes.ts`, `PlayerPluginList.vue`, `App.vue`)

- `stores/audioScenes.ts` (pure Pinia state — ZERO service/contract imports per `check:architecture`):
  - State: `items: AudioSceneSnapshot[]`, `loaded: boolean`.
  - Pure helper `resolveApplicableSceneNodes(scene, installedPlugins)`:
    1. Build map of `installedPlugins` where `plugin.enabled === true`.
    2. For each `node` in `scene.nodes`:
       - Require `plugin` exists & `plugin.enabled`.
       - If `plugin.manifest.nodes?.length`, require `plugin.manifest.nodes.some(n => n.id === node.nodeId)`.
       - If valid, clone `{ pluginId: node.pluginId, nodeId: node.nodeId, instanceId: crypto.randomUUID(), parameters: cloneParams, configuration: cloneConfig }`.
       - Otherwise increment `skippedCount`.
    3. Return `{ applicable, skippedCount }`.
  - **Safety guard**: If `applicable.length === 0`, do **NOT** call `applyNodes([])` — keep current playback chain untouched and notify user: `该场景所需的插件均未启用或已卸载，当前播放未更改。`
  - If `applicable.length > 0 && skippedCount > 0`: call `await applyNodes(applicable)` and show `已应用「${scene.name}」（已跳过 ${skippedCount} 个未启用或缺失的插件）`.
  - If `applicable.length > 0 && skippedCount === 0`: call `await applyNodes(applicable)` and show `已应用「${scene.name}」`.
- `PlayerPluginList.vue`:
  - Quiet hairline section `声效场景` below `activeChainLabel`:
    - When `props.nodes.length > 0`: `全部直通` (`applyNodes([])`) + `保存当前为场景` (inline borderless hairline input, `maxlength="32"`, `@keydown.stop`, `@keydown.escape.stop` cancels inline form without closing drawer).
    - When `audioScenesStore.items.length > 0`: Frame-08 hairline rows (`scene.name` + muted `${scene.nodes.length} 个插件`, click applies scene, right `×` deletes scene; `>= 40px` desktop/Pad, `>= 44px` phone).
- `App.vue` + `commandRegistry.ts` (`Ctrl+K`):
  - `MediaPlayerExposed` (`types/app.ts`) adds optional `setNodes?: (nodes: ProcessingNodeSelection[]) => Promise<void>` and `getActiveNodes?: () => ProcessingNodeSelection[]` (wired in `MediaPlayer.vue` by Dev 3B).
  - When `hasActivePlayer`:
    - If `(playerBridge.value?.getActiveNodes?.().length ?? 0) > 0`: register command `全部直通（关闭所有音效插件）`.
    - Register each saved scene as `声效场景：${scene.name}` (lazy-load `services.audioScenes.list()` on first palette open if `!audioScenesStore.loaded`).

---

## 2. Pillar 2 — External `.lrc` / `.srt` Import & `.lrc` Export

### 2.1 Pure Zero-Dependency Parser & Serializer (`apps/web/src/utils/subtitleFormat.ts`)

```ts
export const MAX_SUBTITLE_FILE_BYTES = 1 * 1024 * 1024 // 1 MB
export const MAX_SUBTITLE_LINES = 5_000
export const BILINGUAL_MERGE_TOLERANCE_MS = 50
export const DEFAULT_LAST_CUE_DURATION_MS = 5_000

export interface ParsedExternalSubtitle {
  format: 'lrc' | 'srt'
  title?: string
  cues: SubtitleCue[]
  secondaryCues: SubtitleCue[]
}

export class SubtitleParseError extends Error {
  readonly code: 'SUBTITLE_TOO_LARGE' | 'SUBTITLE_EMPTY' | 'SUBTITLE_INVALID_FORMAT'
  constructor(code: 'SUBTITLE_TOO_LARGE' | 'SUBTITLE_EMPTY' | 'SUBTITLE_INVALID_FORMAT', message: string)
}

export function parseLrc(raw: string, durationMs?: number): ParsedExternalSubtitle
export function parseSrt(raw: string): ParsedExternalSubtitle
export function parseSubtitleFile(content: string, filename?: string, durationMs?: number): ParsedExternalSubtitle
export function formatCuesToLrc(
  cues: readonly SubtitleCue[],
  options?: { title?: string; creator?: string; secondaryCues?: readonly SubtitleCue[]; offsetMs?: number },
): string
```

**Parser Edge-Case Guarantees**:
1. **Byte Guard**: Check `new TextEncoder().encode(content).byteLength > MAX_SUBTITLE_FILE_BYTES` first -> throw `SubtitleParseError('SUBTITLE_TOO_LARGE', '字幕文件不能超过 1 MB')`.
2. **BOM & Line Endings**: Strip leading `\uFEFF`, normalize `\r\n` and `\r` to `\n`.
3. **`.lrc` Precision**:
   - Metadata headers: extract `[ti:...]`; parse `[offset:+/-N]` (clamped `[-30_000, 30_000]` ms; standard LRC sign: `fromMs = Math.max(0, rawMs - globalOffsetMs)`). Ignore non-timestamp metadata (`[ar:]`, `[al:]`, `[by:]`, `[re:]`, `[ve:]`).
   - Timestamp regex: `/\[(\d{1,3}):(\d{2})(?:[.:](\d{1,3}))?\]/g` — fractional digits normalized via `Number((frac ?? '0').padEnd(3, '0').slice(0, 3))` (so `.5` = `500ms`, `.05` = `50ms`, `.123` = `123ms`!).
   - Multi-timestamp lines (`[00:12.00][01:45.00]副歌`) expand into individual timed entries and stable-sort by `(fromMs, sourceOrder)`.
   - **Empty-text timestamps** (e.g. `[00:24.50]` with blank body) are recorded as explicit end-markers for the preceding cue rather than discarded!
   - **Same-timestamp bilingual clustering** (`entry.fromMs - clusterStartMs <= 50ms`):
     - First non-empty line in cluster -> `cues` (primary).
     - Subsequent non-empty line(s) in cluster -> `secondaryCues` (joined with ` / ` if 3+ lines share the timestamp).
     - `toMs` computed from explicit end-marker (if between `cue[i].fromMs` and `cue[i+1].fromMs`), else `cue[i+1].fromMs`, else `durationMs > fromMs ? Math.min(durationMs, fromMs + 5000) : fromMs + 5000` (enforcing `toMs >= fromMs + 200`). Paired secondary cues inherit the exact matching `toMs`.
   - Cap output at `MAX_SUBTITLE_LINES = 5000` cues.
4. **`.srt` Precision**:
   - Split blocks on `/\n{2,}/`; match `(\d{1,2}):(\d{2}):(\d{2})[,.](\d{3})\s*-->\s*(\d{1,2}):(\d{2}):(\d{2})[,.](\d{3})` (allowing optional index line before timing line and trailing WebVTT/SRT cue settings after end timestamp).
   - Strip HTML tags (`/<\/?[a-z][^>]*>/gi`) and ASS override tags (`\{\\[^}]*\}`), decode basic entities (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&#39;`, `&nbsp;`) into plain text — **zero `v-html`**!
   - Join multi-line SRT cue text cleanly (preserve `\n` or collapse empty lines; if a 2-line SRT block exists, keep as single cue text joined by `\n` so user's line breaks stay legible).
   - Sort by `(fromMs, toMs)`, enforce `toMs >= fromMs + 200`, cap at `5000`.
5. **`.lrc` Serializer (`formatCuesToLrc`)**:
   - Optional `[ti:...]` and `[ar:...]` headers (strip `\r`, `\n`, `]`).
   - Apply `offsetMs` (`Math.max(0, Math.round(cue.fromMs + offsetMs))`) so exported `.lrc` preserves user's sync adjustment!
   - Format `[MM:SS.xx]text`; when `secondaryCues` are active, pair via `findPairedCueText` and emit secondary line right after primary with the identical `[MM:SS.xx]` timestamp (100% lossless bilingual round-trip!).

### 2.2 `FileTransfer.ts` Parameterized Size Error (`apps/web/src/hybrid/FileTransfer.ts`)

Add optional fields to `OpenTextFileOptions`:
```ts
export interface OpenTextFileOptions {
  accept?: string
  filters?: SystemFileFilter[]
  maxBytes?: number
  tooLargeCode?: string        // default: 'BACKUP_TOO_LARGE' (100% backwards-compatible!)
  tooLargeMessage?: string     // default: '备份文件不能超过 5 MB'
}
```
Notice `apps/desktop/src/file-dialogs.mjs` ALREADY supports `filters` and `maxBytes` (throwing `FILE_TOO_LARGE`) — **zero Electron changes needed**! In `NativeServices.ts`, catch `FILE_TOO_LARGE` as today; in `SubtitleLyricsPanel.vue`, map `FILE_TOO_LARGE` / `SUBTITLE_TOO_LARGE` cleanly to `'字幕文件不能超过 1 MB'`.

### 2.3 SQLite Persistence (`subtitles.local.*` — `app_state` key `"local_lyrics_v1"`, LRU 50)

```rust
pub const LOCAL_LYRICS_STATE_KEY: &str = "local_lyrics_v1";
pub const MAX_LOCAL_LYRICS_SCOPES: usize = 50;
pub const MAX_LOCAL_LYRICS_CUES: usize = 5_000;
pub const MAX_LOCAL_LYRICS_LABEL_CHARS: usize = 80;
pub const MAX_LOCAL_LYRICS_CUE_CHARS: usize = 500;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredLocalLyrics {
    pub scope_key: String, // "{videoId}::{partId}" or "{videoId}"
    pub video_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_id: Option<String>,
    pub label: String,
    pub format: String, // "lrc" | "srt"
    #[serde(default)]
    pub cues: Vec<SubtitleCue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secondary_cues: Vec<SubtitleCue>,
    pub updated_at: u64,
}
```

| RPC Method | Request | Response |
| :--- | :--- | :--- |
| `subtitles.local.get` | `{ videoId: string; partId?: string }` | `{ item: StoredLocalLyricsDto \| null }` |
| `subtitles.local.save` | `{ videoId: string; partId?: string; label: string; format: 'lrc' \| 'srt'; cues: SubtitleCueDto[]; secondaryCues?: SubtitleCueDto[] }` | `{ item: StoredLocalLyricsDto }` |
| `subtitles.local.remove` | `{ videoId: string; partId?: string }` | `{ removed: boolean }` |

**LRU Eviction**: On `save_local_lyrics`, insert/update `scope_key` with `updated_at = now_ms`. If `map.len() > 50`, evict the oldest `updated_at` entry(ies) deterministically until `map.len() == 50`.

### 2.4 Frontend Integration (Law 5 Strictly Gated!)

- **Zero SQLite reads & zero DOM when `settingsStore.showSubtitles === false`**!
- When `showSubtitles === true`:
  - `useWebPlayerPage.ts` `loadSubtitles()` fetches `services.subtitles.getLocal({ videoId, partId })` in parallel with `services.subtitles.list(...)`.
  - If a local entry exists, `subtitlesStore.setLocalLyrics(item)` registers synthetic track `{ id: 'local-lyrics', lan: 'local', lanDoc: `本地歌词 · ${item.label}`, isAi: false, subtitleUrl: 'local://lyrics', isLocal: true }` (and if `item.secondaryCues.length > 0`, registers `'local-lyrics-secondary'` and activates bilingual pairing automatically!).
  - Local lyrics take priority if Bilibili returned 0 CC tracks or `needLogin: true`, and also remain selectable alongside official CC tracks via the track switcher!
  - `SubtitleLyricsPanel.vue`: quiet borderless text actions in header/empty state (strictly inside `v-if="showSubtitlesFlag"`):
    - `导入歌词` -> `openTextFile(services, { accept: '.lrc,.srt,text/plain', filters: [{ name: '歌词文件', extensions: ['lrc', 'srt'] }], maxBytes: 1 * 1024 * 1024, tooLargeCode: 'SUBTITLE_TOO_LARGE', tooLargeMessage: '字幕文件不能超过 1 MB' })` -> `parseSubtitleFile` -> `services.subtitles.saveLocal` -> immediately active!
    - `导出 .lrc` (only shown when active cues `length > 0`) -> `formatCuesToLrc` -> `saveTextFile(services, { suggestedName: `${safeTitle}.lrc`, content, mimeType: 'text/plain;charset=utf-8', filters: [{ name: 'LRC 歌词', extensions: ['lrc'] }] })`.
    - `移除本地` (only shown when local lyrics exist for current `(videoId, partId)`) -> `services.subtitles.removeLocal` -> reverts cleanly to official CC track or empty state.

---

## 3. Pillar 3 — Bilibili Video Chapters (`view_points`) + `showVideoChapters: false`

### 3.1 Backend Shared `/x/player/wbi/v2` Parser & Cache (`bilibili.rs`, `catalog.rs`, `host.rs`)

1. **Domain Types (`native/core/src/domain/catalog.rs`)**:
   ```rust
   #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct VideoChapter {
       pub title: String,
       pub from_ms: u64,
       pub to_ms: u64,
   }

   #[derive(Clone, Debug, Default, PartialEq, Eq)]
   pub struct VideoChaptersPage {
       pub cid: u64,
       pub chapters: Vec<VideoChapter>,
   }
   ```
   Add `#[serde(default)] pub chapters: Vec<VideoChapter>` to `SubtitleTracksPage` so `subtitles.list` ALSO carries parsed chapters for zero-second-RPC consumption when both features are ON!
2. **`PlayerV2Data` Parsing (`native/core/src/infrastructure/bilibili.rs`)**:
   ```rust
   #[derive(Default, Deserialize)]
   struct PlayerV2Data {
       #[serde(default)]
       need_login_subtitle: bool,
       #[serde(default)]
       subtitle: Option<PlayerV2Subtitle>,
       #[serde(default, deserialize_with = "deserialize_null_default")]
       view_points: Vec<RawViewPoint>,
   }

   #[derive(Default, Deserialize)]
   struct RawViewPoint {
       #[serde(default, rename = "type")]
       kind: i32,
       #[serde(default)]
       from: f64,
       #[serde(default)]
       to: f64,
       #[serde(default)]
       content: String,
       #[serde(default, rename = "imgUrl", alias = "img_url")]
       img_url: String,
   }
   ```
   - Filter strictly `vp.kind == 2` (official chapter markers; ignores `type == 1` ad/highlight markers), `trimmed = vp.content.trim()` non-empty, `vp.from.is_finite() && vp.to.is_finite() && vp.from >= 0.0 && vp.to > vp.from`.
   - Convert `from_ms = (vp.from * 1000.0).round() as u64`, `to_ms = (vp.to * 1000.0).round() as u64`; sort by `(from_ms, to_ms)`.
3. **Bounded 32-Entry Shared `player_v2_meta` Cache in `BilibiliClient`**:
   - Cache key: `(cid: u64, is_authenticated: bool)` -> `(Instant, SubtitleTracksPage)` (TTL `300s`, max `32` entries, FIFO/LRU eviction; auth flag ensures logging in never serves stale guest `need_login: true` entries!).
   - `subtitle_tracks(...)` and `video_chapters(...)` both delegate to `player_v2_meta(...)` -> guaranteed **<= 1 upstream `/x/player/wbi/v2` call** even if both RPCs are called concurrently/sequentially!
4. **RPC & Settings (`native/host/src/host.rs`)**:
   - New RPC: `video.chapters` (`{ videoId?: string, bvid?: string, aid?: number, cid: number }`) -> `{ cid: number, chapters: VideoChapterDto[] }`.
   - Existing RPC `subtitles.list` response adds `chapters: VideoChapterDto[]` (100% backwards-compatible additive field).
   - `SETTINGS_FEATURE_DEFAULTS`: add `("showVideoChapters", false)`.
   - `SETTINGS_EXTRA_KEYS` + `is_bool_settings_key`: add `"showVideoChapters"`.
   - `FixtureCatalogSource` (`native/host/src/fixture.rs`): return 4 realistic chapters on default video cid (`00:00 前奏`, `00:45 主歌 · 夜曲`, `01:40 副歌`, `02:45 尾奏`) and `vec![]` on other cids so both chaptered and non-chaptered states are deterministically testable!

### 3.2 Frontend Chapters Flow & UI (Law 5 Strictly Gated!)

- **Zero-Network & Zero-DOM Gating (`useWebPlayerPage.ts`)**:
  - `loadSubtitles()` already runs only when `settingsStore.showSubtitles === true`. When it completes, if `settingsStore.showVideoChapters === true`, it directly populates `subtitlesStore.setChapters(cid, res.chapters ?? [])` — **0** extra `video.chapters` RPC!
  - Dedicated `loadChapters()` runs **ONLY** when `settingsStore.showVideoChapters === true && !settingsStore.showSubtitles` -> calls `services.catalog.chapters({ videoId, cid })` -> populates `subtitlesStore.setChapters(cid, res.chapters)`.
  - Reactive watcher on `settingsStore.showVideoChapters`:
    - Turning OFF (`false`) immediately cancels in-flight chapter tokens and clears `subtitlesStore.clearChapters()` (**0 DOM**).
    - Turning ON (`true`) immediately triggers `loadChapters()` for active session if chapters haven't been loaded for current `cid`!
- **Timeline `1px` Ticks & Hover/Scrub Chapter Readout (`PlayerView.vue`)**:
  - Render chapter ticks inside `.timeline-track` **only** when `showVideoChapters && chapters.length > 0 && session.durationMs > 0` (skip `fromMs <= 0` so tick doesn't sit on left edge):
    ```html
    <span
      v-for="(ch, i) in chapterTicks"
      :key="`${ch.fromMs}-${i}`"
      class="timeline-chapter-tick"
      :style="{ left: `${ch.percent}%` }"
    />
    ```
    CSS: `width: 1px; top: 0; bottom: 0; background: rgba(255, 255, 255, .42); pointer-events: none;`.
  - When scrubbing (`seeking`) OR hovering timeline on fine pointer (`pointermove` on `.timeline`, cleared on `pointerleave` — zero rAF loops!): find chapter containing `previewMs` via binary search and display compact quiet tooltip above `.timeline` (`04:50 · 唯一`, clamped horizontally within `[8%, 92%]` so it never overflows left/right!).
- **Chapters Tab & One-Tap `循环此章节` (`WatchQueuePanel.vue`, `PlayerQueuePanel.vue`, `VideoDetailView.vue`)**:
  - Add `'chapters'` to `PanelTab` (`'chapters' | 'season' | 'parts' | 'queue'`).
  - `hasChapters = computed(() => props.showVideoChapters && props.chapters.length > 0)`.
  - In `VideoDetailView.vue`, include `hasChapters` in `hasPartsOrQueue` so single-part videos with chapters expose the `章节` panel cleanly on both Desktop & Mobile/Pad.
  - Rows: `01`, `mm:ss` (`tabular-nums`), chapter `title`, active highlight when `positionMs >= ch.fromMs && positionMs < ch.toMs`, click -> `emit('seek', ch.fromMs)`, right `Repeat` button (`aria-label="循环此章节"`, `aria-pressed` when active loop matches `[ch.fromMs, ch.toMs]` within `±250ms`) -> `emit('toggleChapterLoop', ch)`.
  - If `chapters.length >= 15`, reuse Sprint 8's `LIST_FILTER_THRESHOLD = 15` filter bar (with Escape-bubble guard!).
  - `toggleChapterLoop(ch)` in `useWebPlayerPage.ts`:
    - If `loopA`/`loopB` already matches `[ch.fromMs, ch.toMs]` (±250ms) -> `clearLoop()` + HUD `已关闭章节循环`.
    - Else set `loopA = ch.fromMs`, `loopB = Math.max(ch.fromMs + 600, Math.min(durationMs || ch.toMs, ch.toMs))`, seek to `ch.fromMs`, HUD `已开启章节循环：${ch.title}`.
    - From `VideoDetailView.vue` (Watch Page): delegates cleanly via existing `subtitlesStore.requestLoopRange(...)` (zero duplicate loop logic!).

---

## 4. Pillar 4 — Long-Pause CDN Auto-Healing (`WebPipeline.ts`) & Multi-Image Comment Gallery

### 4.1 `WebPipeline.ts` Rolling Refresh Budget, Adaptive Stream Refresh & Online Recovery

**Root Causes Fixed in `apps/web/src/playback/WebPipeline.ts`**:
1. Scalar `private refreshBudget = 1` permanently exhausts after one long pause; overnight pauses fail on 2nd expiry.
2. `source.selection.videoQuality !== refreshed.selection.videoQuality || source.selection.audioQuality !== refreshed.selection.audioQuality` throws fatal `SOURCE_SELECTION_CHANGED` even though `restart(position)` completely rebuilds the worker decoders!
3. Transient network drops / Wi-Fi↔5G handoffs don't match `/\b(?:403|410)\b/` and don't recover on `window 'online'`.

**Exact Design (`apps/web/src/playback/WebPipeline.ts` & `packages/contracts/src/player.ts`)**:
- Add optional `reconnectCount?: number` to `WebPlayerSnapshot` (`packages/contracts/src/player.ts`), initialized to `0` on `WebPipeline.value` and reset on `player.open` / `player.stop`.
- Constants (exported or configurable via optional constructor opts for deterministic unit tests with fake clocks!):
  ```ts
  export const REFRESH_WINDOW_MS = 60_000
  export const REFRESH_MAX_PER_WINDOW = 2
  export const HEALTHY_PLAY_RESET_MS = 30_000
  ```
- Error Classifier (`export function isRecoverableStreamError(error: string): boolean`):
  - **Returns `false` immediately** for non-recoverable media/graph errors: `/AUDIO_TRACK_MISSING|UNSUPPORTED_AUDIO_LAYOUT_CHANGE|HDR_DISPLAY_UNSUPPORTED|MEDIA_WORKER_FAILED|GRAPH_REVISION_CONFLICT|INVALID_|\b404\b/i`.
  - **Returns `true`** for expired CDN URLs & transient upstream/network failures: `/\b(?:403|410)\b|MEDIA_HTTP_STATUS:(?:403|410|502|503|504)\b|Failed to fetch|NetworkError|Load failed|ERR_NETWORK|ERR_INTERNET_DISCONNECTED|MEDIA_NETWORK/i`.
- Rolling Budget & Healthy Reset:
  - `private refreshTimestamps: number[] = []`
  - `private healthyPlaySinceMs: number | null = null`
  - `private lastRecoverableFailure: { position: number; error: string } | null = null`
  - `private onlineRecoveryAttempted = false`
  - `private onlineRecoveryInFlight = false`
  - Inside `output.port.onmessage` (`d.type === 'position'`):
    - When `d.state === 'playing' && this.value.desired === 'playing'`:
      - If `this.healthyPlaySinceMs === null`, set `this.healthyPlaySinceMs = now()`.
      - Else if `now() - this.healthyPlaySinceMs >= HEALTHY_PLAY_RESET_MS`: reset `this.refreshTimestamps = []`, `this.onlineRecoveryAttempted = false`, `this.healthyPlaySinceMs = now()`.
    - Otherwise (`buffering`/`paused`/`ended`): reset `this.healthyPlaySinceMs = null`.
  - `consumeRefreshBudget(nowMs = now())`: prunes entries older than `REFRESH_WINDOW_MS`, returns `false` if `length >= REFRESH_MAX_PER_WINDOW`, else pushes `nowMs` and returns `true`.
- Seamless Stream Quality Drift Tolerance (Eliminating `SOURCE_SELECTION_CHANGED`):
  - In BOTH `refreshSource(epoch)` AND `restart(position)` catch handler:
    - Call `const refreshed = await this.host('media.resolve', { ...this.opening })` (note: preserves `allowFlac: false` if FLAC fallback already occurred!).
    - Verify `refreshed?.audioUrl` or `refreshed?.videoUrl` exists; DO NOT reject if `videoQuality` or `audioQuality` changed!
    - Update `this.source = refreshed`, `this.value.contentIdentity = refreshed.contentIdentity`, `this.value.durationMs = refreshed.durationMs || this.value.durationMs`, `this.streamInfo = refreshed.streamInfo ?? this.streamInfo`, `this.value.streamInfo = this.streamInfo`.
    - Increment `this.value.reconnectCount = (this.value.reconnectCount ?? 0) + 1`.
    - Release `previous.sourceId` cleanly after `restart(position)` succeeds (or release `refreshed.sourceId` on stale epoch!).
- `window 'online'` Recovery & Safe Manual `player.play` Retry:
  - Register `window.addEventListener('online', this.onOnline)` in constructor (guarded by `typeof window !== 'undefined'`) and expose `dispose()` to remove both `visibilitychange` and `online` listeners cleanly.
  - When a recoverable failure exhausts the 60s budget (e.g. device truly offline), record `this.lastRecoverableFailure = { position: this.position(), error }` before calling `this.fail(error)`.
  - On `window 'online'`: if `this.value.state === 'error' && this.lastRecoverableFailure && !this.onlineRecoveryAttempted && !this.onlineRecoveryInFlight && this.opening`, set `this.onlineRecoveryAttempted = true`, `this.onlineRecoveryInFlight = true`, restore `this.value.desired = 'playing'`, clear `this.refreshTimestamps = []`, and run `this.recoverFromError(this.lastRecoverableFailure.position)`.
  - When user clicks Retry / `player.play` on a recoverable error state with `this.opening`: reset `refreshTimestamps = []`, `onlineRecoveryAttempted = false`, `lastRecoverableFailure = null`, re-resolve and resume at saved `this.clock.position`!
- Frontend HUD Notification (`useWebPlayerPage.ts`):
  - Track `lastReconnectCount`; whenever `snapshot.reconnectCount > lastReconnectCount`, update `lastReconnectCount` and call `showHudToast('已重新连接媒体流')` — zero extra DOM listeners!

### 4.2 Multi-Image Comment Gallery Lightbox (`CommentItem.vue`, `CommentSection.vue`)

- **Emit Upgrade (`CommentItem.vue`)**:
  - Change `previewImage: [url: string]` -> `previewImage: [payload: { images: string[]; index: number }]`.
  - Top-level thumbnail click (`@click="emit('previewImage', { images: comment.pictures, index: idx })"`) and recursive sub-reply forward (`@preview-image="emit('previewImage', $event)"`) both pass the full sibling array + clicked index.
- **Gallery Lightbox (`CommentSection.vue`)**:
  - State: `lightboxImages = ref<string[]>([])`, `lightboxIndex = ref(0)`, `lightboxZoomed = ref(false)`, `swipeOffsetX = ref(0)`, `previousFocusEl: HTMLElement | null = null`.
  - **Single-image mode (`lightboxImages.length === 1`)**: NO prev/next buttons, NO `1 / 1` counter; keeps clean editorial modal + click `1× ↔ 2×` zoom.
  - **Multi-image mode (`lightboxImages.length > 1`)**:
    - Header counter (`data-testid="lightbox-counter"`): `{{ lightboxIndex + 1 }} / {{ lightboxImages.length }}` (`font-variant-numeric: tabular-nums`).
    - Desktop prev/next buttons (`ChevronLeft`, `ChevronRight`, `min-width/height: 2.5rem`, `2.75rem` on `<= 600px`, `:disabled` at ends `0` and `length - 1`).
    - Capture-phase `window` keydown listener (attached **only** while `lightboxOpen` is true; removed immediately on close & `onBeforeUnmount`!):
      - `ArrowLeft` -> prev (`preventDefault()`, `stopPropagation()`)
      - `ArrowRight` -> next (`preventDefault()`, `stopPropagation()`)
      - `Escape` -> `closeLightbox()` (`preventDefault()`, `stopPropagation()` — isolates from Watch Page / Player shortcuts!)
    - Touch horizontal swipe (active **only** when `lightboxImages.length > 1 && !lightboxZoomed` — when zoomed `2×`, dragging pans the scrollable `.lightbox-stage` instead of flipping images!):
      - Single-touch `touchstart`, horizontal-dominant `touchmove` (`|dx| > |dy| * 1.2`, clamped `±80px` visual feedback via `translate3d`), `touchend` threshold `>= 48px` flips prev/next and resets `lightboxZoomed = false`.
    - Zoom toggle (`1× ↔ 2×`): click/double-tap on `.lightbox-image` toggles `lightboxZoomed`; resets to `false` on image change or close; zoomed image switches to `width: 200%; max-width: none; max-height: none; cursor: zoom-out` inside scrollable `.lightbox-stage` (`overflow: auto`).
    - Focus restore: save `document.activeElement` on open, restore on close if `isConnected`.
    - Reset `closeLightbox()` on `videoId` change, `onDeactivated`, and `onBeforeUnmount`.
    - **0** `backdrop-filter`, **0** `box-sizing`, **0** `v-html`.

---

## 5. 100% Disjoint 4-Engineer File Ownership & Wave Plan

**Zero overlapping files across all 4 engineers.** Execute **Wave 1 (Dev 1 + Dev 2 + Dev 3A in parallel)** -> **Wave 2 (Dev 3B)**!

| Engineer | Wave | Exclusive File Ownership |
| :--- | :---: | :--- |
| **Dev 1** (`kubuntu-rust-engineer`) | Wave 1 | `native/core/src/domain/catalog.rs`, `native/core/src/infrastructure/bilibili.rs`, `native/core/src/infrastructure/storage/sqlite.rs`, `native/core/tests/bilibili_adapter.rs`, `native/host/src/source.rs`, `native/host/src/fixture.rs`, `native/host/src/host.rs`, `native/host/tests/sprint9_rpc.rs`, *(+ `chapters: vec![]` field on mock `SubtitleTracksPage` in `wave1_rpc.rs`, `sprint2_rpc.rs`, `sprint3_rpc.rs`, `sprint4_rpc.rs`, `sprint6_rpc.rs`)* |
| **Dev 2** (`kubuntu-web-engineer` — Playback & Format) | Wave 1 | `packages/contracts/src/player.ts`, `apps/web/src/playback/WebPipeline.ts`, `apps/web/src/playback/__tests__/webPipelineResilience.spec.ts`, `apps/web/src/utils/subtitleFormat.ts`, `apps/web/src/utils/__tests__/subtitleFormat.spec.ts`, `apps/web/src/hybrid/FileTransfer.ts`, `apps/web/test-support/mockWebPipeline.ts` |
| **Dev 3A** (`kubuntu-web-engineer` — Contracts, Scenes, Settings, `Ctrl+K`) | Wave 1 | `packages/contracts/src/app-methods.ts`, `apps/web/src/services/NativeServices.ts`, `apps/web/test-support/MockNativeTransport.ts`, `apps/web/src/types/app.ts`, `apps/web/src/types/library.ts`, `apps/web/src/types/subtitles.ts`, `apps/web/src/stores/audioScenes.ts`, `apps/web/src/stores/settings.ts`, `apps/web/src/components/PlayerPluginList.vue`, `apps/web/src/components/command/commandRegistry.ts`, `apps/web/src/components/command/CommandPalette.vue`, `apps/web/src/App.vue`, `apps/web/src/pages/settings/components/SettingsPageView.vue`, `apps/web/src/stores/__tests__/audioScenes.spec.ts` |
| **Dev 3B** (`kubuntu-web-engineer` — Chapters, Local Lyrics UI, Gallery Lightbox) | Wave 2 | `apps/web/src/stores/subtitles.ts`, `apps/web/src/pages/player/hooks/useWebPlayerPage.ts`, `apps/web/src/components/media/MediaPlayer.vue`, `apps/web/src/pages/player/components/PlayerView.vue`, `apps/web/src/components/player/PlayerQueuePanel.vue`, `apps/web/src/components/video/WatchQueuePanel.vue`, `apps/web/src/pages/video-detail/components/VideoDetailView.vue`, `apps/web/src/components/subtitles/SubtitleLyricsPanel.vue`, `apps/web/src/components/comments/CommentItem.vue`, `apps/web/src/components/comments/CommentSection.vue`, `apps/web/src/components/comments/__tests__/commentGalleryLightbox.spec.ts`, `apps/web/src/pages/__tests__/videoChaptersAndLocalLyrics.spec.ts` |

### Interface Freeze Checklist (Wave 1 → Wave 2 Handoff)
- **Dev 2 → Dev 3B**:
  - `WebPlayerSnapshot.reconnectCount?: number` (`packages/contracts/src/player.ts`)
  - `parseSubtitleFile`, `formatCuesToLrc`, `SubtitleParseError`, `MAX_SUBTITLE_FILE_BYTES` (`@/utils/subtitleFormat`)
  - `openTextFile(..., { tooLargeCode?, tooLargeMessage? })` & `saveTextFile(...)` (`@/hybrid/FileTransfer`)
- **Dev 3A → Dev 3B**:
  - `services.catalog.chapters({ videoId?, bvid?, aid?, cid })` -> `Promise<{ cid: number; chapters: VideoChapter[] }>`
  - `services.subtitles.list(...)` -> includes optional `chapters?: VideoChapter[]`
  - `services.subtitles.getLocal({ videoId, partId? })`, `saveLocal(...)`, `removeLocal(...)`
  - `settingsStore.showVideoChapters` (boolean, default `false`)
  - `VideoChapter`, `LocalLyricsEntry` (`@/types/subtitles`)
  - `MediaPlayerExposed.setNodes?` & `getActiveNodes?` (`@/types/app`)

---

## 6. Verification & Acceptance Test Matrix

1. **Rust (`cargo test --workspace` + `--features test-fixtures`)**:
   - `bilibili_adapter.rs`: `view_points` `type == 2` parsing, `type == 1` exclusion, empty-title filtering, shared `player_v2_meta` cache dedup (1 HTTP hit when calling `subtitle_tracks` + `video_chapters` for same `cid`, cache bypass on auth state change).
   - `sprint9_rpc.rs`: `audioScenes.{list,save,remove}` upsert/20-cap/validation/`$host`-rejection; `library.{exportJson,importJson}` atomic `audioScenes` roundtrip + Sprint 6 legacy v1 compat; `subtitles.local.{get,save,remove}` 50-LRU eviction; `video.chapters` fixture & live shape; `showVideoChapters` default `false` persistence.
2. **Web Resilience & Format (`vitest`)**:
   - `webPipelineResilience.spec.ts`: rolling 60s budget (`<= 2`), healthy 30s playback budget reset, overnight multi-cycle `403` recovery, adaptive quality/bitrate drift WITHOUT `SOURCE_SELECTION_CHANGED`, `window 'online'` single auto-recovery, non-recoverable error (`404`/`HDR_DISPLAY_UNSUPPORTED`) immediate fail without retry loop.
   - `subtitleFormat.spec.ts`: `.lrc` BOM/CRLF, `.5`/`.05`/`.123` fractional ms, multi-timestamp expansion, `[offset:+/-ms]`, empty end-markers, `<= 50ms` bilingual splitting, `.srt` HTML/ASS stripping (0 `v-html`), `> 1 MB` & malformed rejection, bilingual `.lrc` export round-trip.
3. **Web Integration (`vitest`)**:
   - `audioScenes.spec.ts`: 0 `org.miaobb.*` static check; save/bypass/recall; partial-disabled degradation; all-disabled safe no-op; `Ctrl+K` scene command dispatch.
   - `videoChaptersAndLocalLyrics.spec.ts`: `showVideoChapters: false` -> 0 DOM & 0 `video.chapters` RPC; `showSubtitles: false` -> 0 DOM & 0 `subtitles.local.get` RPC; both ON -> single `subtitles.list` populates chapters with 0 `video.chapters` RPC; timeline ticks + chapter seek + `循环此章节` A-B loop toggle; `.lrc`/`.srt` import -> persist -> remove -> `.lrc` export.
   - `commentGalleryLightbox.spec.ts`: single-image (0 arrows/counter), multi-image (`1 / 3`, `←/→/Esc` capture isolation, touch swipe `>= 48px`, `2×` zoom disables swipe, focus restore).
4. **Gates**: `check:architecture`, `check:ui-rules`, `vue-tsc --noEmit`, `vite build`, `node tool/perf-audit.mjs` (`rAF p99 <= 20ms`, `0` long tasks `> 50ms`, `<= 15%` heap delta across 50 navigations), and real Xiaomi Pad 5 Pro verification.
