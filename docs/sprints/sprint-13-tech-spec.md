# MiaoBili Sprint 13 Technical Architecture Blueprint

- **Branch (when opened from `main`)**: `sprint/13-rankings-live-utilities-offline`
- **Brand & Charter**: **MiaoBili** — 100% Pure Bilibili Cross-Platform Client (`product-principles.md` v2.1, Laws 1–6). ZERO karaoke / singing-practice / new DSP code.
- **Target Scope**: Part B of `sprint-12-13-mega-prd.md` — (13.1) 14-Board All-Category Rankings (`/ranking`), (13.2) Bilibili Live Rooms (`/live` + `/live/:roomId`, Law 5 Default-OFF `showLiveNav: false`), (13.3) Cloud Progress Heartbeat + 1-Tap PNG Screenshot + Aspect Ratio/Mirror + 4-Tier History Grouping & Search, (13.4) Local Resumable Offline Video/Audio Cache (`/downloads`, Law 5 Default-OFF `showDownloadsNav: false`).

---

## 0. Critical Live API & Codebase Discoveries (Zero Surprises for Dev 1–3)

1. **Live Popular List Endpoint**:
   - `/xlive/web-interface/v1/second/getList` returns **`-352`** unauthenticated (even with WBI!).
   - **Live Verified (`code: 0` unauthenticated)**: `GET https://api.live.bilibili.com/room/v3/area/getRoomList?platform=web&parent_area_id=0&area_id=0&page={pn}&page_size=20&sort_type=online` (with `Referer: https://live.bilibili.com/`, `Origin: https://live.bilibili.com`, `ensure_buvid3()`), falling back to `GET https://api.live.bilibili.com/xlive/web-interface/v1/webMain/getMoreRecList?platform=web` (`code: 0` verified!).
2. **Live Room Info Endpoint**:
   - `/xlive/web-room/v1/index/getInfoByRoom` returns **`-352`** unauthenticated!
   - **Live Verified (`code: 0` guest & auth)**: `GET https://api.live.bilibili.com/room/v1/Room/get_info?room_id={roomId}` (`room_id, uid, title, live_status, online, area_name, user_cover, keyframe`) + `GET https://api.live.bilibili.com/live_user/v1/Master/info?uid={uid}` (`uname, face`).
3. **Live Stream & Danmaku Endpoints (Live Verified)**:
   - PlayInfo (`code: 0`): `GET https://api.live.bilibili.com/xlive/web-room/v2/index/getRoomPlayInfo?room_id={roomId}&protocol=0,1&format=0,1,2&codec=0,1&qn={qn}&platform=web` returns `http_hls` (`fmp4` CMAF `.m3u8` + `ts`), `http_stream` (`flv`), `g_qn_desc` (`10000:原画, 400:蓝光, 250:超清, 150:高清, 80:流畅`), and `accept_qn[]`.
   - Danmaku Info (**MUST be WBI-signed!** Plain returns `-352`, WBI returns `code: 0`): `GET https://api.live.bilibili.com/xlive/web-room/v1/index/getDanmuInfo?id={roomId}&type=0&w_rid=...&wts=...` → `{ token, host_list: [{ host, port, wss_port, ws_port }] }`.
   - Followed Live UPs: `GET https://api.live.bilibili.com/xlive/web-ucenter/v1/xfetter/GetWebList?page={pn}&page_size=20` (`-101` when logged out).
4. **Rankings & 入站必刷 (`code: 0` Live Verified)**:
   - `GET /x/web-interface/popular/precious?page_size=20&page={pn}` returns 98 items with official **`achievement`** editorial blurb string!
   - `GET /x/web-interface/ranking/v2?rid={rid}&type=all` (WBI-signed + `ensure_buvid3()`) returns 94–100 live items across `rid = 0, 1, 3, 4, 36, 188, 160, 211, 119, 181, 177`!
5. **`pipeline.worker.ts` Audio-Only Offline Guard**:
   - Line 204 currently throws `if (!videoTrack) throw Error('VIDEO_TRACK_MISSING')`!
   - Sprint 13 MUST update `pipeline.worker.ts` so `source.audioOnly === true` skips video track decoding cleanly (`videoTrack = null`, immediately emits `video-end`, plays 48kHz audio + full plugin chain offline with cover poster!).
6. **Zero Extra Dependencies Needed**:
   - `fflate` is **already installed** in `apps/web/package.json` (`fflate.unzlibSync` decodes Bilibili Live WS `protover: 2` zlib packets natively!).
   - Native Chromium `MediaSource` + `SourceBuffer` plays Bilibili's live CMAF fMP4 HLS (`http_hls / fmp4 / avc`) cleanly via a ~180-line `LiveStreamPlayer.ts` inside `apps/web/src/playback/` — ZERO 500KB `hls.js` bloat!

---

## 1. Rust Core & Native Host Architecture (`native/core`, `native/host`)

### Invariants
- `#![forbid(unsafe_code)]` in `native/core`.
- `#[serde(default)]` on all new/extended structs.
- `BilibiliClient` adds `live_origin: String` (default `"https://api.live.bilibili.com"`, overridable in unit tests alongside `api_origin`).
- All remote covers/avatars proxied via `NativeMediaGateway::proxy_image`.
- `test-fixtures` (`native/host/src/fixture.rs`) implements every new method cleanly.

### 1.1 All-Category Rankings (`native/core/src/infrastructure/bilibili.rs`)
- Add `#[serde(default)] pub editorial_note: Option<String>` to `VideoSummary` (populated from `achievement` on `/x/web-interface/popular/precious`).
- Extend `BilibiliClient::recommended_feed` / add `ranking_board(board: &str, page: u32) -> Result<FeedPage, BilibiliError>` supporting all **14 boards**:
  - `"popular"` → `/x/web-interface/popular?pn={page}&ps=20`
  - `"weekly"` → `/x/web-interface/popular/series/list` + `/x/web-interface/popular/series/one`
  - `"precious"` → `/x/web-interface/popular/precious?page_size=20&page={page}` (slices 20/page if API returns full 98-item list, preserving `achievement` → `editorial_note`!)
  - `"rank_all"` (`rid=0`), `"rank_anime"` (`1`), `"rank_music"` (`3`), `"rank_game"` (`4`), `"rank_knowledge"` (`36`), `"rank_tech"` (`188`), `"rank_life"` (`160`), `"rank_food"` (`211`), `"rank_kichiku"` (`119`), `"rank_cinephile"` (`181`), `"rank_doc"` (`177`) → WBI-signed `/x/web-interface/ranking/v2?rid={rid}&type=all` (with `ensure_buvid3()`).
- Update `is_valid_feed_category` in `host.rs` if any new board is passed to `feed.home`, and add dedicated RPC **`feed.ranking`** (`{ board, page? }`).

### 1.2 Live Rooms & Secure HLS Proxy (`bilibili.rs`, `media_gateway.rs`, `host.rs`)
- **Domain Structs (`native/core/src/domain/catalog.rs`)**:
  - `LiveRoomSummary { room_id: u64, uid: String, title: String, uname: String, avatar_url: String, cover_url: String, online: u64, area_name: String, parent_area_name: String, live_status: u8 }`
  - `LiveRoomsPage { items: Vec<LiveRoomSummary>, page: u32, has_more: bool }`
  - `LiveRoomDetail { room_id: u64, short_id: u64, uid: String, title: String, uname: String, avatar_url: String, cover_url: String, keyframe_url: Option<String>, area_name: String, online: u64, live_status: u8, description: String }`
  - `LiveQualityOption { qn: u32, label: String }`
  - `LivePlayInfo { room_id: u64, current_qn: u32, accept_qn: Vec<LiveQualityOption>, stream_kind: String /* "hls-fmp4" | "hls-ts" | "flv" */, urls: Vec<String> }`
  - `LiveDanmuInfo { room_id: u64, uid: u64, token: String, buvid: String, hosts: Vec<LiveDanmuHost> }`
- **Rust HTTP Endpoints**:
  - `live_popular(page)` → `GET {live_origin}/room/v3/area/getRoomList?platform=web&parent_area_id=0&area_id=0&page={page}&page_size=20&sort_type=online` (fallback: `/xlive/web-interface/v1/webMain/getMoreRecList?platform=web`).
  - `live_followed(page)` → `GET {live_origin}/xlive/web-ucenter/v1/xfetter/GetWebList?page={page}&page_size=20` (requires auth, returns `NotAuthenticated` on `-101`).
  - `live_room_detail(room_id)` → `GET {live_origin}/room/v1/Room/get_info?room_id={room_id}` + `GET {live_origin}/live_user/v1/Master/info?uid={uid}`.
  - `live_play_info(room_id, qn)` → `GET {live_origin}/xlive/web-room/v2/index/getRoomPlayInfo?room_id={room_id}&protocol=0,1&format=0,1,2&codec=0,1&qn={qn}&platform=web`. Ranks streams: **(1) `http_hls` + `fmp4` + `avc`**, **(2) `http_hls` + `ts` + `avc`**, **(3) `http_stream` + `flv` + `avc`**, returning all CDN mirror URLs (`host + base_url + extra`) in priority order!
  - `live_danmu_info(room_id)` → WBI-signed `GET {live_origin}/xlive/web-room/v1/index/getDanmuInfo?id={room_id}&type=0`. Also returns current logged-in `uid` (0 if guest) and `buvid3` cookie value so Web WS `OP=7` auth packet passes Bilibili's buvid validation!
  - `live_send_danmaku(room_id, msg, color, mode)` → Auth + CSRF `POST {live_origin}/msg/send` (`bubble=0`, `msg`, `color`, `mode`, `fontsize=25`, `rnd`, `roomid`, `csrf`, `csrf_token`).
- **Secure Live HLS Proxy (`media_gateway.rs`)**:
  - Add `register_live_hls(urls: &[String]) -> Result<String, MediaGatewayError>` returning `{origin}/live-hls/{token}/playlist.m3u8`!
  - `serve_live_hls_playlist`: fetches upstream `.m3u8` (with `Referer: https://live.bilibili.com/`, `Origin: https://live.bilibili.com`, multi-mirror failover matching `serve_media`!), parses each `#EXT-X-MAP:URI="..."` and segment URI line, resolves relative URLs against the winning upstream base URL, validates each segment URL via `permits_secure_media_url`, stores an exact **per-token allowed segment map** (`HashMap<String, String>` capped at 64 recent segments — **ZERO open-proxy SSRF!**), and rewrites each URI to `/live-hls/{token}/seg/{seg_id}`!
  - `serve_live_hls_segment`: looks up `(token, seg_id)` in that token's segment map (404 if unknown!), streams upstream bytes with `Referer: https://live.bilibili.com/` and `Access-Control-Allow-Origin: *`.
  - Add `live.releasePlay({ sourceId })` to unregister the live HLS token immediately when exiting `/live/:roomId`!

### 1.3 Cloud Progress Heartbeat (`bilibili.rs`, `host.rs`)
- `report_heartbeat(bvid, aid, cid, played_time_sec)`:
  - Requires auth + CSRF (`bili_jct`). If unauthenticated, return `Ok(false)` silently (zero error spam!).
  - `POST /x/click-interface/web/heartbeat` form-urlencoded: `aid`, `bvid`, `cid`, `played_time` (`-1` if ended, else clamped `>= 0`), `realtime`, `dt=2`, `play_type=0`, `csrf`.
- Settings switches in `SETTINGS_FEATURE_DEFAULTS` & `SETTINGS_EXTRA_KEYS`:
  - `("showLiveNav", false)` (Law 5 Default OFF!)
  - `("showDownloadsNav", false)` (Law 5 Default OFF!)
  - `("syncCloudHistory", true)` (silently no-ops when guest; user can toggle OFF in Settings!)

### 1.4 Resumable Local Offline Cache Engine (`native/host/src/offline_downloads.rs`)
- **Storage Layout**: `{data_dir}/offline_media/{safe_id}/` (`video.m4s`, `audio.m4s`, `cover.bin`, `.part` temp files during download). `safe_id` strictly sanitized (SHA-256 hex of `videoId::partId` — **ZERO path traversal!**).
- **SQLite State**: `app_state` key `"offline_downloads_v1"` storing `{ quotaBytes: u64 (default 2 GiB), items: OfflineDownloadRecord[] }` (max 500 entries).
- **Concurrency & Resumable Range Engine**:
  - `Arc<tokio::sync::Semaphore::new(2)>` enforces **max 2 concurrent downloads** (FIFO queue).
  - Per-task `Arc<AtomicBool>` (`cancelled` / `paused`) checked between every 64 KB chunk.
  - Downloads cover image (best-effort) + audio stream + (if `mode == "video"`) video stream using `prioritize_cdn_urls`, multi-mirror failover, `permits_secure_media_url`, per-mirror `permits_bilibili_cookie`, and HTTP `Range: bytes={existing_part_len}-` (handles `206` append or `200` restart cleanly!).
  - Atomically renames `.part` → final `.m4s` on completion; computes exact `downloaded_bytes`, `total_bytes`, `speed_bytes_per_sec` (EMA smoothed); publishes `events.publish("downloads")` throttled to `>= 400ms`.
  - On `cancel` / `remove` / `clearAll`: signals cancellation, waits for active task handle to release file descriptors, then `tokio::fs::remove_dir_all(&entry_dir)` — **0 orphaned files**!
  - On `NativeHost::new`: resets stale `"downloading"` records to `"paused"` and sweeps any unreferenced directories in `offline_media/`!
- **Seamless Offline Playback Integration (`host.rs`)**:
  - `prepare_source`: **FIRST** checks `offline_downloads` for a `"completed"` record matching `(video_id, part_id)` whose file(s) exist on disk!
    - `mode == "video"`: registers local `video.m4s` & `audio.m4s` via `self.gateway.register(&path, &mime)`, returns `{ offline: true, audioOnly: false, ... }` — **0 network calls**!
    - `mode == "audio"`: registers local `audio.m4s` via `self.gateway.register(&audio_path, &audio_mime)`, returns `{ offline: true, audioOnly: true, videoUrl: "", audioUrl, ... }` — **0 network calls**!
  - `video_get_detail`: if `self.source.detail(video_id)` fails (airplane mode / offline) AND a completed offline record exists for `video_id`, synthesize a clean `VideoDetailDto` from the cached SQLite record + local `cover.bin` proxy URL so `/video/:id` renders and plays seamlessly completely offline!
- **RPCs (`host.rs`)**:
  - `downloads.list` → `{ items, totalBytes, quotaBytes }`
  - `downloads.start({ videoId, partId, mode: 'video' | 'audio', quality?, audioQuality? })` → `OfflineDownloadRecord`
  - `downloads.pause({ id })`, `downloads.resume({ id })`, `downloads.cancel({ id })`, `downloads.remove({ id })`, `downloads.clearAll()`
  - `downloads.setQuota({ quotaBytes })` (clamped `256 MB .. 20 GB`)

---

## 2. Shared RPC Contracts (`packages/contracts/src/app-methods.ts` + Desktop IPC)

Add to `AppMethods`:
- `'feed.ranking'`: `{ board: RankingBoardId; page?: number }` → `FeedPageDto` (with `editorialNote?: string` on `VideoSummaryDto`)
- `'live.popular'`: `{ page?: number }` → `LiveRoomsPageDto`
- `'live.followed'`: `{ page?: number }` → `LiveRoomsPageDto`
- `'live.roomDetail'`: `{ roomId: number }` → `LiveRoomDetailDto`
- `'live.playInfo'`: `{ roomId: number; qn?: number }` → `LivePlayInfoDto` (`{ sourceId, roomId, currentQn, acceptQn, streamKind, streamUrl }`)
- `'live.releasePlay'`: `{ sourceId: string }` → `{ released: boolean }`
- `'live.danmuInfo'`: `{ roomId: number }` → `LiveDanmuInfoDto`
- `'live.sendDanmaku'`: `{ roomId: number; msg: string; color?: number; mode?: number }` → `{ sent: boolean }`
- `'history.reportProgress'`: `{ videoId: string; aid?: number; cid: number; playedTimeSec: number; ended?: boolean }` → `{ reported: boolean }`
- `'downloads.list'`, `'downloads.start'`, `'downloads.pause'`, `'downloads.resume'`, `'downloads.cancel'`, `'downloads.remove'`, `'downloads.clearAll'`, `'downloads.setQuota'`
- `'system.saveBinaryFile'`: `{ suggestedName: string; base64: string; mimeType: string; filters?: SystemFileFilter[] }` → `{ supported?: boolean; saved: boolean; canceled?: boolean }` (Desktop Electron `file-dialogs.mjs`, max 25 MB cap, graceful `{ supported: false }` browser `<a download>` fallback on Web/Android!)
- Add `showLiveNav?: boolean`, `showDownloadsNav?: boolean`, `syncCloudHistory?: boolean` to `SettingsDto`.

---

## 3. Frontend & Playback Architecture (`apps/web`, `apps/desktop`)

### 3.1 Playback Core Enhancements (`apps/web/src/playback/`)
1. **Audio-Only Offline Support (`pipeline.worker.ts` + `WebPipeline.ts`)**:
   - In `pipeline.worker.ts` `decode()`: when `source.audioOnly === true`, skip `videoInput` completely, require `audioTrack`, emit `post({ type: 'video-end', epoch: current, videoGeneration: initialVideoGeneration })`, and stream audio cleanly through `WebGraph` (keeping all installed plugins working offline!).
   - In `WebPipeline.ts`: expose `captureFramePng(): Promise<Blob | null>` returning original-resolution PNG from `this.canvas` (returns `null` when canvas is `0×0` or audio-only).
2. **Zero-Dep Live fMP4 HLS Player (`apps/web/src/playback/LiveStreamPlayer.ts`)**:
   - Allowed in `playback/` per `check:architecture`.
   - Manages `<video>` playback for proxied `/live-hls/{token}/playlist.m3u8`:
     - Native HLS fast path if `video.canPlayType('application/vnd.apple.mpegurl')`.
     - MSE path (`MediaSource` + `SourceBuffer` in `segments`/`sequence` mode): parses `#EXT-X-MAP` init segment + `#EXT-X-TARGETDURATION` + segment URIs; appends only unseen segments; trims buffered history `> 30s` behind `video.currentTime` (flat memory!); auto-jumps if live drift `> 8s`; cleans up `AbortController`, poll timer, `MediaSource`, and object URL 100% on `destroy()`.
3. **Zero-Leak Live Danmaku WebSocket (`apps/web/src/playback/LiveDanmakuClient.ts`)**:
   - Allowed in `playback/` per `check:architecture`.
   - Connects to `wss://{host}:{wssPort}/sub`, sends 16-byte BE binary `OP=7` auth packet (`protover: 2`), sends `OP=2` heartbeat every `30s`, decodes `OP=3` popularity & `OP=5` (`ver=0` JSON, `ver=2` `fflate.unzlibSync` recursive framing) → emits typed `LiveChatMessage` (`DANMU_MSG`, `ONLINE_RANK_COUNT`)!
   - Strict `disconnect()`: sets `disposed = true`, clears heartbeat + reconnect timers, closes WS with code `1000`, nulls handlers — **0 leaked sockets or timers** on unmount/deactivate/background!

### 3.2 Pure Everyday Utilities & UI (`apps/web/src/`)
1. **14-Board Rankings (`/ranking` + Home `热门` link)**:
   - Route `/ranking` (`RankingPageView.vue` + `useRankingPage.ts`) with horizontal frameless underline board tabs (14 boards), monochrome tabular rank index `01–100`, `editorialNote` 1-line subtitle on `入站必刷`, top quiet `播放榜单`, Pull-to-Refresh + Infinite Scroll, `Ctrl+K` `打开全站排行榜`. Home remains 100% untouched when `showHomeCategories: false`!
2. **Live Hub (`/live`) & Live Room (`/live/:roomId`)**:
   - Routes `/live` & `/live/:roomId`.
   - Law 5: `showLiveNav` defaults to **`false`** → **0** nav DOM & **0** requests when OFF. Always reachable via `Ctrl+K` or pasting `live.bilibili.com/<roomId>` (`bilibiliUrl.ts` parser!).
   - `/live`: `关注主播 | 热门直播` frameless tabs, Pull-to-Refresh + Infinite Scroll, pure 16:9 covers (0 neon badges).
   - `/live/:roomId`: `<video>` driven by `LiveStreamPlayer` + reused `<DanmakuOverlay>` (honoring `showDanmaku` & `blocklistStore`!) + minimal control bar (`暂停/刷新 · 音量 · 弹幕开关 · 画质 · 全屏`) + clean chat stream (200-msg ring buffer) + auth-gated send bar. Leaving page (`onBeforeUnmount` / `onDeactivated`) calls `livePlayer.destroy()`, `liveDanmaku.disconnect()`, and `services.live.releasePlay(sourceId)`!
3. **Watch Utilities (Zero Permanent Canvas Buttons!)**:
   - **Cloud Heartbeat**: `useWebPlayerPage.ts` reports progress every `15s` while playing + on pause/switch/end/unmount when `settingsStore.syncCloudHistory && authStore.status === 'authenticated'`.
   - **1-Tap Screenshot (`S` & `[ ··· ] → 截取当前画面`)**: calls `webPipeline.captureFramePng()` → `saveBinaryFile(services, { suggestedName: '${bvid}_${MM}-${SS}.png', ... })` → HUD toast `已保存画面截图`.
   - **Aspect Ratio & Mirror (`[ ··· ] → 画面设置`)**: `适应 | 填充 | 16:9 | 4:3` + `水平镜像` toggle applied ONLY to `<WebVideoSurface>` (`canvas` CSS `object-fit` / aspect crop + `transform: scaleX(-1)`), leaving `<DanmakuOverlay>` & `<SubtitleOverlay>` untouched!
   - **History 4-Tier Grouping (`utils/historyGroups.ts`)**: unified `今天 / 昨天 / 本周 / 更早` + keyword filter across BOTH Local History (`useHistoryPage.ts`) and Cloud History (`CloudHistoryView.vue`)!
4. **Offline Downloads (`/downloads`)**:
   - Route `/downloads`, Law 5 `showDownloadsNav: false` (0 nav DOM when OFF; reachable via `Ctrl+K` & Settings).
   - Watch Page `[ ··· ]` hub adds **`缓存到本地`** (`视频完整缓存` with quality picker / `仅缓存音频`).
   - `/downloads`: quota usage bar (`已用 X MB / 2.0 GB`), active tasks (progress, speed, pause/resume/cancel), completed tasks (1-tap offline play, delete), `清空全部` confirmation dialog. Clicking a completed entry navigates directly to `/video/:videoId?part=:partId` where `media.resolve` serves local files with **0 network calls**!

---

## 4. 100% Disjoint 4-Engineer Parallel File Ownership

### Wave 1 (100% Disjoint — Run in Parallel!)
- **Dev 1 (`kubuntu-rust-engineer`) — Rust Backend, Live HLS Proxy, Offline Download Engine & Desktop Binary Save**:
  - `native/core/src/domain/catalog.rs`
  - `native/core/src/infrastructure/bilibili.rs`
  - `native/core/src/infrastructure/media_gateway.rs` (secure `/live-hls/{token}` proxy)
  - `native/core/tests/bilibili_adapter.rs`
  - `native/host/src/offline_downloads.rs` (new — resumable Range manager, concurrency <= 2, quota, orphan sweep)
  - `native/host/src/source.rs`
  - `native/host/src/fixture.rs`
  - `native/host/src/host.rs`
  - `native/host/tests/sprint13_rpc.rs` (new)
  - `apps/desktop/src/file-dialogs.mjs` + `apps/desktop/src/main.mjs` (`system.saveBinaryFile`)
- **Dev 2 (`kubuntu-web-engineer`) — Contracts, Playback Engines (`LiveStreamPlayer`, `LiveDanmakuClient`, Audio-Only Offline, Screenshot), Services, Stores & Utilities**:
  - `packages/contracts/src/app-methods.ts`
  - `apps/web/src/types/live.ts` (new)
  - `apps/web/src/types/downloads.ts` (new)
  - `apps/web/src/types/ranking.ts` (new)
  - `apps/web/src/types/app.ts` (`editorialNote`, `showLiveNav`, `showDownloadsNav`, `syncCloudHistory`)
  - `apps/web/src/utils/bilibiliUrl.ts` (parse `live.bilibili.com/<roomId>`)
  - `apps/web/src/utils/historyGroups.ts` (new — shared 4-tier `今天/昨天/本周/更早` grouping + test)
  - `apps/web/src/hybrid/FileTransfer.ts` (add `saveBinaryFile`)
  - `apps/web/src/playback/pipeline.worker.ts` (`source.audioOnly` support!)
  - `apps/web/src/playback/WebPipeline.ts` (`captureFramePng()`)
  - `apps/web/src/playback/LiveStreamPlayer.ts` (new — zero-dep fMP4 HLS MSE player + test)
  - `apps/web/src/playback/LiveDanmakuClient.ts` (new — WS `protover: 2` + `fflate` + zero-leak teardown + test)
  - `apps/web/src/stores/downloads.ts` (new)
  - `apps/web/src/stores/settings.ts` (`showLiveNav: false`, `showDownloadsNav: false`, `syncCloudHistory: true`)
  - `apps/web/src/services/NativeServices.ts`
  - `apps/web/test-support/MockNativeTransport.ts`

### Wave 2 (100% Disjoint — Start right after Dev 2 finishes!)
- **Dev 3A (`kubuntu-web-engineer`) — Rankings Hub (`/ranking`), Live Hub & Room (`/live`, `/live/:roomId`), Offline Downloads UI (`/downloads`), Shell/Router/`Ctrl+K`**:
  - `apps/web/src/app/router/index.ts` (add `/ranking`, `/live`, `/live/:roomId`, `/downloads`)
  - `apps/web/src/components/app-shell/AppShell.vue` (Law 5 gated Live & Downloads nav items)
  - `apps/web/src/components/app-shell/CommandPalette.vue` (`打开全站排行榜`, `打开直播广场`, `打开离线缓存`, live URL paste jump)
  - `apps/web/src/pages/ranking/**` (new — 14-board hub + `播放榜单` + tests)
  - `apps/web/src/pages/live/**` (new — `index.vue`, `room.vue`, `hooks/`, `components/`, tests verifying 0 leaked WS/timers)
  - `apps/web/src/pages/downloads/**` (new — `index.vue`, `hooks/`, `components/`, quota + tasks + offline play + tests)
  - `apps/web/src/pages/search/hooks/useSearchPage.ts` (paste `live.bilibili.com/<roomId>` instant jump)
- **Dev 3B (`kubuntu-web-engineer`) — Watch Power Utilities (Heartbeat, Screenshot `S`, Aspect/Mirror, `缓存到本地` Menu), History 4-Tier Grouping, Settings Switches**:
  - `apps/web/src/components/media/WebVideoSurface.vue` (`aspectRatio` & `mirrorHorizontal` video-canvas-only CSS)
  - `apps/web/src/components/media/MediaPlayer.vue` (forward `captureFrame`, `aspectRatio`, `mirrorHorizontal`, `startDownload`)
  - `apps/web/src/pages/player/hooks/usePlayerShortcuts.ts` (`S` screenshot shortcut + `SHORTCUT_GROUPS`)
  - `apps/web/src/pages/player/hooks/useWebPlayerPage.ts` (15s throttled cloud heartbeat, screenshot action, offline download trigger)
  - `apps/web/src/pages/player/components/PlayerView.vue` (`[ ··· ]` hub entries: `截取当前画面`, `画面设置` sub-panel, `缓存到本地` sheet — 0 permanent canvas buttons!)
  - `apps/web/src/pages/history/hooks/useHistoryPage.ts` & `apps/web/src/pages/history/components/CloudHistoryView.vue` (shared 4-tier `今天/昨天/本周/更早` + cloud keyword search)
  - `apps/web/src/pages/settings/components/SettingsPageView.vue` (`showLiveNav`, `showDownloadsNav`, `syncCloudHistory`, offline storage usage link)
  - `apps/web/src/pages/__tests__/watchUtilitiesAndHistory.spec.ts` (new)

---

## 5. Verification & Hard Gates Checklist

1. **Rust**: `cargo test --workspace` + `test-fixtures` (0 warnings, `#![forbid(unsafe_code)]`), live smoke for `ranking_board("precious")`, `ranking_board("rank_all")`, `live_popular`, `live_room_detail`, `live_play_info`, `live_danmu_info`, PLUS unit tests for HLS proxy SSRF allowlist, Range resume (`206` & `200`), concurrency cap `<= 2`, zero orphan files on cancel/delete, and airplane-mode offline `prepare_source` + `video.getDetail` fallback!
2. **Web Static Gates**: `npm run check:architecture`, `npm run check:ui-rules`, `vue-tsc --noEmit`, `vite build`, zero `hls.js` / zero karaoke copy (`Law 6`).
3. **Behavioral & Leak Tests**:
   - Live WS teardown test: unmount `/live/:roomId` → `0` open WebSockets, `0` heartbeat timers, `live.releasePlay` called.
   - Offline audio-only playback test: `pipeline.worker.ts` plays `audioOnly: true` without throwing `VIDEO_TRACK_MISSING`.
   - Mirror & Screenshot test: `scaleX(-1)` applies ONLY to `<WebVideoSurface>` (not `DanmakuOverlay`/`SubtitleOverlay`); `S` shortcut isolated from inputs; PNG export filename `${bvid}_${MM}-${SS}.png`.
   - Law 5 default-OFF test: `showLiveNav === false` & `showDownloadsNav === false` → `0` nav DOM & `0` network calls.
4. **Performance**: `node tool/perf-audit.mjs` (`rAF p99 <= 20ms`, `0` LongTasks `> 50ms`, `0px` horizontal overflow across `320px–1440px`).
