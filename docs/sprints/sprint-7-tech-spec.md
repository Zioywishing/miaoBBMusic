# MiaoMusic Sprint 7 Technical Architecture Spec (Draft)

- **Document Status**: Pre-Planning Draft (move to `docs/sprints/sprint-7-tech-spec.md` once `sprint/7-reverb-hires-queue` branches from `main`)
- **Author**: Chief Architect (`studio-architect`)
- **Target Branch**: `sprint/7-reverb-hires-queue` (branched from post-Sprint-6 `main`)
- **PRD Reference**: `sprint-7-prd-draft.md`
- **Constitutional Guardrails**: 100% compliant with `docs/sprints/product-principles.md` (Laws 1–5), `AGENTS.md`, `unsafe_code = "forbid"` in `native/core`, `check:architecture`, `check:ui-rules`, zero `v-html`, zero `box-sizing` outside `packages/ui/src/styles.css`, zero `backdrop-filter` on scrolling surfaces, zero H5 Fullscreen API, `.media-entry` `<0.1px` stability, and 0 degradation to Vocal Separation 2.2.0 GPU/cache & 60fps A/V sync.

---

## 0. Executive Summary & Critical Architectural Discoveries

Live inspection of `kubuntu` codebase + live read-only probe of Bilibili `/x/player/playurl?fnval=4048&fourk=1` uncovered **5 critical engineering constraints** that this blueprint solves upfront:

1. **Bilibili Audio ID Non-Monotonicity Trap (`30251 < 30280`!)**:
   - Bilibili Hi-Res lossless FLAC carries quality ID **`30251`** (~1,500+ kbps), whereas 192K AAC carries **`30280`**!
   - Existing `native/host/src/source.rs:406, 848` sorts audio streams numerically by `s.quality`, which would rank Hi-Res FLAC **below** 192K AAC!
   - **Solution**: Introduce an explicit canonical rank function `audio_quality_rank(id)` in both Rust and Web (`30216 -> 10`, `30232 -> 20`, `30280 -> 30`, `30251 -> 40`) for sorting, selection, and UI ordering.
2. **Live Bilibili `dash.flac` & `dash.dolby` JSON Shapes**:
   - Verified live on `/x/player/playurl?fnval=4048&fourk=1`:
     - `dash.flac` is an optional **object** `{ display: bool, audio: Option<DashStream> }` (NOT a `Vec`!), and `null` when unavailable.
     - `dash.dolby` is `{ type: u32, audio: Option<Vec<DashStream>> }` (`audio: null` when absent). Multi-channel Dolby E-AC-3/AC-3 MUST be **excluded** because `apps/web/src/playback/decode.ts:17` strictly enforces `![1, 2].includes(sample.numberOfChannels)` (`UNSUPPORTED_AUDIO_LAYOUT_CHANGE`).
     - `dash.video[]` contains `id`, `baseUrl`/`base_url`, `backupUrl`/`backup_url`, `codecs`, `bandwidth`, `width`, `height`, `frameRate`/`frame_rate` (string, e.g. `"25"`, `"29.97"`, `"60.000"`, or rational `"30000/1001"`), `mimeType`/`mime_type`.
     - Existing unit test `source.rs:866` (`dash_selection_preserves_codec_and_does_not_choose_av1_by_quality`) MUST stay green: `supported_video_codec` continues to allow `avc1.`, `hev1.`, `hvc1.` (preferring `avc1.` at equal quality) and excludes `av01.`.
3. **Two-Layer FLAC WebCodecs Safety Net (Zero Black-Screen / Zero Silence)**:
   - Layer 1 (Proactive): `WebPipeline.ts` probes `AudioDecoder.isConfigSupported({ codec: 'flac', sampleRate: 48000, numberOfChannels: 2 })` once (memoized) and passes `allowFlac: boolean` into `media.resolve`. When `false`, Rust excludes `30251` upfront.
   - Layer 2 (Runtime): If `source.selection.audioQuality === 30251` fails to produce audio during `open`/`restart` (e.g., unsupported container/bit-depth quirk or `UNSUPPORTED_AUDIO_LAYOUT_CHANGE`), `WebPipeline.ts` automatically retries **once** with `allowFlac: false, audioQuality: 30280`, attaches `streamInfo.audioFallbackReason = 'flac-to-aac'`, and surfaces a calm one-time HUD toast.
4. **Zero-Proto-Churn `MediaStreamInfo` Architecture**:
   - `MediaQualitySelection` is generated from `packages/contracts/proto/miaobb/v1/hybrid.proto:130` (shared with Dart/Flutter). Rather than churning Protobuf codegen, `host.rs` `prepare_source` emits a backwards-compatible sibling field `"streamInfo"` on `media.resolve` JSON, carried directly into `WebPlayerSnapshot.streamInfo` with **zero extra RPCs**.
5. **Playback Speed (`0.6× / 0.8× / 0.9×` + `±0.05×`) & `pcm.worklet.js` Real-Time Thread Purity**:
   - `apps/web/src/playback/WebPipeline.ts:228` ALREADY accepts continuous `rate ∈ [0.5, 2.0]`, and `pcm.worklet.js` enforces zero DSP/allocation on the audio render thread.
   - We MUST NOT inject heavy WSOLA into `pcm.worklet.js` (would break RT-thread invariants and `PresentationClock` sync). Instead, we enforce `0.05` rounding precision (`Math.round(v * 100) / 100`) across `useWebPlayerPage.ts` and `LoopPanel.vue` so arbitrary `0.05×` steps render cleanly (`0.85×`, never `0.8500000000000001×`), while `org.miaobb.pitch` operates cleanly upstream in the `WebGraph` worker (`stage: 250`) for independent pitch control without clicks or underruns.

---

## 1. Pillar 1: Universal Plugin #4 — `plugins/reverb` (`org.miaobb.reverb`, `stage: 350`)

### 1.1 Plugin Manifest (`plugins/reverb/plugin.json`)

```json
{
  "manifestVersion": 2,
  "id": "org.miaobb.reverb",
  "version": "1.0.0",
  "name": "空间混响与氛围",
  "description": "零模型实时立体声空间混响（录音棚 / Livehouse / 音乐厅 / KTV 练唱），串联于人声分离、升降调与均衡器之后。",
  "sdk": "^1.1.0",
  "entry": "index.mjs",
  "ui": "panel.html",
  "nodes": [
    {
      "id": "reverb",
      "name": "空间混响与氛围",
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

### 1.2 DAG Stage Ordering (`plugins/reverb/web/index.js`)

- `createPlan(_context, selection)` validates `selection.nodeId === 'reverb'` and returns:
  - `order: { stage: 350 }`
  - Canonical 4-plugin master chain compiled automatically by `apps/web/src/playback/planner.ts`:
    `separation (200) → pitch (250) → equalizer (300) → reverb (350)`
- Plugin RPC methods in `call(method, payload, context)`:
  - `plugin.settings.get` → normalized `ReverbSettings`
  - `plugin.settings.set` → persists normalized `ReverbSettings` to `context.storage.put('configuration', next)`
  - `plugin.presets.list` → `{ items: REVERB_PRESETS }`
- `createNode(id, context, configuration)`: creates stateful `createReverbProcessor(defaults)`; `dispose()` calls `processor.reset()`.

### 1.3 Settings Schema & 5 Curated Presets (`plugins/reverb/web/dsp.js`)

```ts
export interface ReverbSettings {
  enabled: boolean        // default: true
  preset: 'bypass' | 'studio' | 'livehouse' | 'hall' | 'ktv' | 'custom'
  wet: number             // 0..80 (%) — default: 24 (when enabled) or 0 for bypass preset
  roomSize: number        // 0.20..0.92 — default: 0.58
  damping: number         // 0.10..0.85 — default: 0.48
  preDelayMs: number      // 0..60 (ms) — default: 14
}
```

| Preset ID | Label | `wet` (%) | `roomSize` | `damping` | `preDelayMs` |
| :--- | :--- | :---: | :---: | :---: | :---: |
| `bypass` | 直通 | `0` | `0.50` | `0.50` | `0` |
| `studio` | 录音棚 | `18` | `0.42` | `0.62` | `8` |
| `livehouse` | Livehouse | `30` | `0.64` | `0.45` | `18` |
| `hall` | 音乐厅 | `42` | `0.82` | `0.35` | `32` |
| `ktv` | KTV 练唱 | `36` | `0.72` | `0.48` | `24` |

Default settings on fresh install: `{ enabled: true, preset: 'studio', wet: 18, roomSize: 0.42, damping: 0.62, preDelayMs: 8 }` (warm, subtle vocal intimacy on first enable; selecting `直通` or toggling switch OFF gives bit-exact zero-copy bypass).

### 1.4 Zero-Allocation Stereo Freeverb / Schroeder DSP Algorithm (`plugins/reverb/web/dsp.js`)

1. **Sample-Rate Scaling (48 kHz Native, Supports 22.05–96 kHz)**:
   - Base 44.1 kHz comb lengths: `COMB_44100 = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617]`
   - Right-channel stereo spread offset: `SPREAD_44100 = 23`
   - Base 44.1 kHz allpass lengths: `ALLPASS_44100 = [556, 441, 341, 225]`
   - For active `sampleRate` (default `48000`): `scale = sampleRate / 44100`:
     - Left combs: `Math.max(16, Math.round(len * scale))`
     - Right combs: `Math.max(16, Math.round((len + SPREAD_44100) * scale))`
     - Left allpasses: `Math.max(16, Math.round(len * scale))`
     - Right allpasses: `Math.max(16, Math.round((len + SPREAD_44100) * scale))`
   - Pre-delay ring buffer per channel: `maxPreDelaySamples = Math.ceil(0.060 * sampleRate) + 4` (`2884` samples at 48 kHz).
   - **Pre-allocation Invariant**: Allocate all 16 comb `Float32Array`s, 8 allpass `Float32Array`s, 2 pre-delay `Float32Array`s, comb filter states (`Float32Array(16)`), ring indices (`Int32Array(26)`), and 64-frame wet↔dry fade scratch ONCE on init (re-allocate ONLY if `sampleRate` changes — **0 allocations per `process()` block** except the single returned interleaved `Float32Array(frames * 2)` required by `WebGraph` ownership semantics).
2. **Per-Sample Signal Flow (BIBO-Stable, Denormal-Free)**:
   - Input mono-summed stereo feed:
     - `monoIn = (inL + inR) * FIXED_GAIN` (`FIXED_GAIN = 0.015`, prevents internal comb saturation while preserving stereo width via independent L/R delay lines + stereo spread; optionally feed `inL * 0.7 + inR * 0.3` to left pre-delay and `inR * 0.7 + inL * 0.3` to right pre-delay for true stereo imaging!).
     - Let's use **True Stereo Feed** (`feedL = (inL * 0.75 + inR * 0.25) * 0.015`, `feedR = (inR * 0.75 + inL * 0.25) * 0.015`) into L/R pre-delay ring buffers so stereo panning in live recordings stays intact!
   - Pre-delay read: `readIdx = (preWriteIdx - preDelaySamples + preLen) % preLen` (smoothly slew `preDelaySamples` or step-crossfade when parameter changes).
   - 8 parallel damped comb filters per channel:
     - `feedback = Math.min(0.95, 0.28 + roomSize * 0.67)` (strictly `< 1.0`, guaranteed BIBO stability).
     - `damp1 = damping * 0.85`, `damp2 = 1.0 - damp1`.
     - For each comb `k`:
       ```js
       const delayed = buf[idx]
       let filt = delayed * damp2 + filterStore[k] * damp1
       if (filt > -1e-18 && filt < 1e-18) filt = 0 // denormal flush
       filterStore[k] = filt
       let writeVal = preOut + filt * feedback
       if (writeVal > -1e-18 && writeVal < 1e-18) writeVal = 0
       buf[idx] = writeVal
       idx = idx + 1 === len ? 0 : idx + 1
       sum += delayed
       ```
   - 4 series Schroeder allpass filters per channel (`AP_FEEDBACK = 0.5`):
     ```js
     const bufOut = apBuf[apIdx]
     let nextWrite = acc + bufOut * 0.5
     if (nextWrite > -1e-18 && nextWrite < 1e-18) nextWrite = 0
     apBuf[apIdx] = nextWrite
     apIdx = apIdx + 1 === apLen ? 0 : apIdx + 1
     acc = bufOut - acc
     ```
   - Equal-power Dry/Wet + Stereo Width (`WIDTH = 0.85`) + C1 Soft Safety Limiter:
     - `wetNorm = clamp(wet, 0, 80) / 100`
     - `dryGain = Math.cos(wetNorm * Math.PI * 0.5)`
     - `wetGain = Math.sin(wetNorm * Math.PI * 0.5) * 2.8`
     - `wet1 = wetGain * (1 + 0.85) * 0.5`, `wet2 = wetGain * (1 - 0.85) * 0.5`
     - `outL = softLimit(inL * dryGain + accL * wet1 + accR * wet2)`
     - `outR = softLimit(inR * dryGain + accR * wet1 + accL * wet2)`
     - `softLimit(x)`: identity for `|x| <= 0.89125` (`-1 dBFS`), C1-continuous `0.89125 + 0.10875 * Math.tanh((|x| - 0.89125) / 0.10875)` above knee — hard-capped strictly within `[-1.0, 1.0]`.
3. **Zero-Copy Bypass, Seek Flush & Click-Free Crossfade**:
   - **Seek Discontinuity Detection**: Track `nextExpectedFrame`. If `Math.abs(startFrame - nextExpectedFrame) > 2`, call `reset()` immediately before processing block (clears all comb/allpass/pre-delay buffers and filter states so zero tail leaks across seeks!).
   - **Zero-Copy Bypass**: When `!enabled || preset === 'bypass' || wet <= 0.001`:
     - If previous block was wet (`wasWet === true`), execute a 64-frame wet→dry crossfade (and clear delay lines afterward), then mark `wasWet = false`.
     - On subsequent dry blocks, return exact `input` frame reference (`return [input]`) — **0 allocation, bit-exact identity**!
   - **Dry→Wet Entry**: 64-frame linear crossfade from dry input to wet output to eliminate activation click.
4. **Panel UI (`plugins/reverb/panel.html` + `web/panel.js`)**:
   - Matches `plugins/pitch/panel.html` & `plugins/equalizer/panel.html` editorial `A · 纯白` hairline style (`docs/v2/ui-reference.png` Frame 08).
   - **ZERO** `box-sizing` CSS rules (inherited from `__PLUGIN_UI_STYLES__` / `packages/ui/src/styles.css`).
   - Top enable `<m-switch>`, underline preset selector (`直通 | 录音棚 | Livehouse | 音乐厅 | KTV 练唱`), 4 hairline `<m-slider>` rows (`干湿比 0–80%`, `空间大小 20–92%`, `高频阻尼 10–85%`, `预延迟 0–60ms`) with `2.5rem` (`40px`, `2.75rem`/`44px` on `<= 600px`) touch targets, and right-aligned text `<button>` `恢复默认`.
   - `pagehide` listener clears any debounce timers cleanly.

### 1.5 Build & Verification Scripts

- **`tool/plugin-pipeline/build-web-plugins.mjs`**:
  - Add `buildReverb()` producing `target/plugins/web/org.miaobb.reverb-1.0.0-web.mbplugin`.
  - Extend `--only=` allowlist to `['equalizer', 'pitch', 'reverb', 'separation']`.
- **`tool/plugin-pipeline/check-reverb-plugin.mjs`** (8 mandatory automated assertions):
  1. `bypass` / `enabled=false` / `wet=0`: exact reference equality (`out === input`, 0 diff, 0 alloc).
  2. Impulse response decay: impulse produces non-zero stereo tail (`L !== R` verifying stereo spread) that decays smoothly to `< -60 dB` with zero NaN/Infinity and zero explosion (`roomSize = 0.92`).
  3. 5 presets distinctness: `studio < livehouse < ktv < hall` tail energy / decay progression, `preDelayMs` shifts first wet reflection onset accurately (`±2` samples).
  4. Soft limiter peak bound: hot `+6 dBFS` input + `wet=80%` stays strictly `<= 1.0` with zero NaN.
  5. Seek discontinuity reset: jumping `timestamp` after loud burst immediately flushes tail (`peak === 0` on silent post-seek block!).
  6. Performance budget: 100 consecutive 4096-frame stereo blocks at 48 kHz average **`<= 8.0 ms`** (target `< 2.5 ms`).
  7. **4-Plugin DAG Composition**: `compilePlans` + end-to-end execution of `separation(200) → pitch(250) → equalizer(300) → reverb(350)` verifies exact stage ordering (`[200, 250, 300, 350]`), `separation` runs once (0 re-inference), and reverb tail persists cleanly after EQ-boosted pitch-shifted tone!
  8. `.mbplugin` archive verification: `manifest.json` (`manifestVersion: 2`, `id: "org.miaobb.reverb"`), `index.mjs`, `panel.html` (0 `box-sizing`, 0 `v-html`), valid SHA-256 hashes.

---

## 2. Pillar 2: High-Spec Bilibili DASH Upgrade, Quality Preferences & Read-Only `媒体信息`

### 2.1 Rust Domain & Bilibili Client (`native/core`)

1. **`native/core/src/domain/catalog.rs`**:
   Extend `MediaStream` with backwards-compatible metadata fields (keeping `Default` or defaults in constructors):
   ```rust
   #[derive(Clone, Debug, PartialEq, Eq)]
   pub struct MediaStream {
       pub quality: u32,
       pub url: String,
       pub backup_urls: Vec<String>,
       pub codecs: String,
       pub width: u32,
       pub height: u32,
       pub bandwidth: u64,
       pub frame_rate: String,
       pub mime_type: String,
   }
   ```
2. **`native/core/src/infrastructure/bilibili.rs`**:
   - Upgrade `get_play_streams` WBI params from `("fnval", "16")` to:
     ```rust
     ("fnval", "4048"),
     ("fourk", "1"),
     ("qn", &quality_value),
     ```
   - Update `DashData` and `DashStream` with `#[serde(default)]` and snake/camel aliases:
     ```rust
     #[derive(Deserialize)]
     struct DashData {
         #[serde(default, deserialize_with = "deserialize_null_default")]
         video: Vec<DashStream>,
         #[serde(default, deserialize_with = "deserialize_null_default")]
         audio: Vec<DashStream>,
         #[serde(default)]
         flac: Option<DashFlac>,
         // Intentionally do NOT ingest `dolby` (multi-channel E-AC-3/AC-3 breaks decode.ts stereo invariant!)
     }

     #[derive(Deserialize)]
     struct DashFlac {
         #[serde(default)]
         display: bool,
         #[serde(default)]
         audio: Option<DashStream>,
     }

     #[derive(Deserialize)]
     struct DashStream {
         id: u32,
         #[serde(rename = "baseUrl", alias = "base_url", default)]
         base_url: String,
         #[serde(rename = "backupUrl", alias = "backup_url", default, deserialize_with = "deserialize_null_default")]
         backup_url: Vec<String>,
         #[serde(default, deserialize_with = "deserialize_null_default")]
         codecs: String,
         #[serde(default)]
         width: u32,
         #[serde(default)]
         height: u32,
         #[serde(default)]
         bandwidth: u64,
         #[serde(rename = "frameRate", alias = "frame_rate", default, deserialize_with = "deserialize_null_default")]
         frame_rate: String,
         #[serde(rename = "mimeType", alias = "mime_type", default, deserialize_with = "deserialize_null_default")]
         mime_type: String,
     }
     ```
   - In `get_play_streams`:
     - Map `dash.video` → `PlayStreams.video`.
     - Map `dash.audio` → `PlayStreams.audio`.
     - If `let Some(flac) = dash.flac` and `let Some(mut flac_audio) = flac.audio` and `!flac_audio.base_url.is_empty()`:
       - Ensure `if flac_audio.id == 0 { flac_audio.id = 30251; }`
       - Ensure `if flac_audio.codecs.is_empty() { flac_audio.codecs = "fLaC".into(); }`
       - Ensure `if flac_audio.mime_type.is_empty() { flac_audio.mime_type = "audio/mp4".into(); }`
       - Push `MediaStream::from(flac_audio)` into `audio`.
     - **Explicitly ignore `dash.dolby`** (never parsed into `PlayStreams.audio`).
   - Also keep `get_progressive_stream` populating new `MediaStream` metadata fields with `0 / ""`.

### 2.2 Rust Stream Filtering, Canonical Audio Ranking & `MediaStreamInfo` (`native/host/src/source.rs` & `host.rs`)

1. **Canonical Audio Quality Rank & Stereo Allowlist (`source.rs`)**:
   ```rust
   pub const AUDIO_QUALITY_FLAC: u32 = 30251;
   pub const AUDIO_QUALITY_HIGH_AAC: u32 = 30280;
   pub const AUDIO_QUALITY_MED_AAC: u32 = 30232;
   pub const AUDIO_QUALITY_STD_AAC: u32 = 30216;

   pub fn audio_quality_rank(quality: u32) -> u32 {
       match quality {
           30216 => 10,
           30232 => 20,
           30280 => 30,
           30251 => 40, // Hi-Res lossless FLAC strictly outranks 30280 AAC!
           other => other,
       }
   }

   fn is_flac_codec(codec: &str) -> bool {
       codec.eq_ignore_ascii_case("flac")
   }

   fn supported_audio_codec(codec: &str, quality: u32, allow_flac: bool) -> bool {
       if codec == "mp4a.40.2" || codec == "mp4a.40.5" {
           return true;
       }
       if allow_flac && (quality == AUDIO_QUALITY_FLAC || is_flac_codec(codec)) {
           // Reject Dolby/multi-channel codecs explicitly even if mislabeled
           let lower = codec.to_ascii_lowercase();
           return !lower.starts_with("ec-3") && !lower.starts_with("ac-3") && !lower.contains("atmos");
       }
       false
   }
   ```
   - `supported_video_codec` remains: `codec.starts_with("avc1.") || codec.starts_with("hev1.") || codec.starts_with("hvc1.")` (preserving existing test `dash_selection_preserves_codec_and_does_not_choose_av1_by_quality` and guaranteeing hardware WebCodecs stability across Electron & Android WebView).
   - **Important**: `download_audio` / `download_audio_to` (used by Vocal Separation offline download) continues preferring AAC (`mp4a.40.2` / `mp4a.40.5`) so offline stem downloads remain compact and 100% compatible with existing separation pipeline!

2. **Selection Logic (`select_playback_tracks`)**:
   - Signature: `select_playback_tracks(streams: PlayStreams, quality: u32, audio_quality: Option<u32>, allow_flac: bool)` (provide helper or update internal caller + tests).
   - Video selection: sort by `(s.quality, u8::from(s.codecs.starts_with("avc1.")), s.bandwidth)` → `rposition(|s| s.quality <= quality).unwrap_or(0)`.
   - Audio selection:
     - Filter by `supported_audio_codec(&s.codecs, s.quality, allow_flac)`.
     - Sort by `(audio_quality_rank(s.quality), u8::from(s.codecs == "mp4a.40.2"), s.bandwidth)`.
     - Requested rank: `let requested_rank = audio_quality.filter(|q| *q != 0).map(audio_quality_rank).unwrap_or(u32::MAX);`
     - `let selected = audio.iter().rposition(|s| audio_quality_rank(s.quality) <= requested_rank).unwrap_or(0);`
   - `selection.audio_qualities`: deduplicated and sorted by `audio_quality_rank(q)` ascending (so Web `.reverse()` displays `[Hi-Res 无损, 高品质, 清晰, 标准]` in true quality order!).

3. **`MediaStreamInfo` DTO (Serialized in `media.resolve` Response)**:
   ```rust
   #[derive(Clone, Debug, Default, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct MediaStreamInfo {
       pub video_quality: u32,
       pub video_codec: String,
       pub video_codec_label: String,
       pub video_width: u32,
       pub video_height: u32,
       pub fps: Option<f64>,
       pub video_bitrate_kbps: u32,
       pub audio_quality: u32,
       pub audio_codec: String,
       pub audio_codec_label: String,
       pub audio_bitrate_kbps: u32,
   }
   ```
   - `parse_frame_rate(raw: &str) -> Option<f64>`: handles both decimal (`"60"`, `"29.97"`, `"59.940"`) and rational (`"30000/1001"`, `"60000/1001"`) rounded to 2 decimals; returns `None` if `<= 0.0` or invalid.
   - `video_codec_label`: `avc1.*` → `"H.264 (AVC)"`, `hev1.*` / `hvc1.*` → `"H.265 (HEVC)"`, fallback raw codec.
   - `audio_codec_label`: `30251` / `fLaC` → `"Hi-Res FLAC"`, `mp4a.40.2` → `"AAC-LC"`, `mp4a.40.5` → `"HE-AAC"`, fallback raw codec.
   - `PlaybackSources` adds `pub stream_info: Option<MediaStreamInfo>` (default `None` in trait default impl; populated in `BilibiliSource::playback_sources` and `FixtureSource::playback_sources`).
   - `prepare_source` (`host.rs:130-151`):
     - Reads `let allow_flac = payload["allowFlac"].as_bool().unwrap_or(true);`
     - Passes `allow_flac` into `playback_sources_with_options(video_id, part_id, quality, audio_quality, allow_flac)`.
     - Includes `"streamInfo": streams.stream_info` in the returned JSON object!

### 2.3 `WebPipeline.ts` FLAC Capability Guard, Automatic Runtime Fallback & `streamInfo` Snapshot

- **`packages/contracts/src/player.ts`**:
  - Add `export interface MediaStreamInfo { videoQuality: number; videoCodec: string; videoCodecLabel: string; videoWidth: number; videoHeight: number; fps: number | null; videoBitrateKbps: number; audioQuality: number; audioCodec: string; audioCodecLabel: string; audioBitrateKbps: number; audioFallbackReason?: string | null }`
  - Add `streamInfo?: MediaStreamInfo | null` to `WebPlayerSnapshot`.
  - Add `allowFlac?: boolean` to `WebPlayerOpen`.
- **`apps/web/src/playback/WebPipeline.ts`**:
  - Memoized `detectFlacSupport()`:
    ```ts
    private flacSupport?: Promise<boolean>
    private supportsFlacAudio(): Promise<boolean> {
      return (this.flacSupport ??= (async () => {
        if (typeof AudioDecoder === 'undefined' || typeof AudioDecoder.isConfigSupported !== 'function') return false
        try {
          const result = await AudioDecoder.isConfigSupported({
            codec: 'flac',
            sampleRate: 48000,
            numberOfChannels: 2,
          })
          return Boolean(result?.supported)
        } catch {
          return false
        }
      })())
    }
    ```
  - In `player.open`:
    1. Resolve `allowFlac = p.allowFlac === false ? false : await this.supportsFlacAudio()`.
    2. Call `this.host('media.resolve', { videoId, partId, quality, audioQuality, allowFlac })`.
    3. Store `this.value.streamInfo = source.streamInfo ?? null`.
    4. Run `await this.restart(...)`.
    5. **Runtime FLAC Fallback Guard**: In `worker.onmessage` (`type === 'error'`), if `this.source?.selection?.audioQuality === 30251 && this.submitted === 0 && this.opening && !this.flacFallbackTried && /UNSUPPORTED_AUDIO|flac|AudioDecoder|AUDIO_TRACK/i.test(data.message)`:
       - Set `this.flacFallbackTried = true` (reset on every new `player.open`), transparently re-resolve `media.resolve` with `{ ...this.opening, audioQuality: 30280, allowFlac: false }`, update `this.value.streamInfo = { ...fallbackSource.streamInfo, audioFallbackReason: 'flac-to-aac' }`, call `restart(this.position())`, and release old source!
       - **Zero black screen, zero uncaught rejection, zero infinite retry loop!**
  - Expose `streamInfo` on `snapshot()` (dynamically merging `videoWidth: this.value.videoWidth || streamInfo.videoWidth`, `videoHeight: this.value.videoHeight || streamInfo.videoHeight`).

### 2.4 Global Quality Preferences (`SETTINGS_EXTRA_KEYS` + Settings UI + Auto-Pick)

- **SQLite `AppSettings.extra` Keys (`native/host/src/host.rs`)**:
  - `preferredVideoQuality`: `"auto" | "2160p" | "1080p60" | "1080p" | "720p" | "480p"` (default `"auto"`).
  - `preferredAudioQuality`: `"auto" | "flac" | "high" | "standard"` (default `"auto"`).
  - Validation helpers `is_valid_video_quality_pref` & `is_valid_audio_quality_pref` in `host.rs` (mirrors `is_valid_mobile_nav_position`); invalid values are ignored on write and default to `"auto"` on read.
- **Mapping to Bilibili Numeric IDs (`useWebPlayerPage.ts`)**:
  ```ts
  const PREFERRED_VIDEO_QN: Record<PreferredVideoQuality, number> = {
    auto: 80,
    '2160p': 120,
    '1080p60': 116,
    '1080p': 80,
    '720p': 64,
    '480p': 32,
  }
  const PREFERRED_AUDIO_ID: Record<PreferredAudioQuality, number | undefined> = {
    auto: undefined,   // highest available supported (30251 Hi-Res FLAC > 30280 > 30232 > 30216)
    flac: 30251,
    high: 30280,
    standard: 30232,
  }
  ```
  - On new video open (`watch(() => store.session?.sessionId)`), request `quality = PREFERRED_VIDEO_QN[settingsStore.settings.preferredVideoQuality]` and `audioQuality = PREFERRED_AUDIO_ID[settingsStore.settings.preferredAudioQuality]`.
  - Manual quality change in Player `[ ··· ] → 画质/音质` updates only the current session (never overwrites global Settings).
  - Update `audioQuality(value)` labels in `useWebPlayerPage.ts`:
    - `30251`: `'Hi-Res 无损 · FLAC'`
    - `30280`: `'高品质 · 192K AAC'`
    - `30232`: `'清晰 · 132K AAC'`
    - `30216`: `'标准 · 64K AAC'`
  - **One-time Fallback Toast**: Watch `snapshot.value?.streamInfo?.audioFallbackReason`; when `'flac-to-aac'` triggers once per session, invoke `showHudToast('当前设备不支持无损 FLAC，已自动回落高品质 AAC')`.
- **Settings UI (`SettingsPageView.vue` → `播放体验`)**:
  - Two clean underline radio-option rows matching the existing `外观` / `导航栏位置` editorial pattern (`role="radiogroup"`):
    - **`默认画质`**: `自动` | `4K` | `1080P 60帧` | `1080P` | `720P` | `480P`
    - **`默认音质`**: `自动最高` | `Hi-Res 无损` | `高品质` | `标准`

### 2.5 Quiet Read-Only `媒体信息` Panel (`MediaInfoPanel.vue`) + P1 Plugin Chain Footer

- **Entry**: Single hairline row **`媒体信息 >`** inside `PlayerView.vue` `[ ··· ]` hub under a subtle `播放信息` group label (`sidebar === 'mediaInfo'`). **ZERO** buttons added to video canvas or control bar!
- **`apps/web/src/components/player/MediaInfoPanel.vue`**:
  - Pure editorial Frame-07/08 key-value rows separated by `1px solid var(--line)`:
    - `视频规格`: `${width} × ${height} · ${fps}fps · ${videoCodecLabel} · ${bitrate}` (omits unknown segments gracefully)
    - `音频规格`: `${audioCodecLabel} · 48 kHz · ${audioBitrateKbps} kbps` (with `（已自动回落 AAC）` note if `audioFallbackReason`)
    - `画面解码`: `audioFocusMode || backgroundHidden ? '纯听模式已暂停' : '运行中'`
    - `音频处理链`: active plugin names joined by ` → ` (e.g. `人声分离 → 升降调 → 均衡器 → 空间混响`), or `直通（未启用插件）`
    - `播放倍速`: `${playbackRateLabel}`
- **P1 Quiet Chain Footer (`PlayerPluginList.vue`)**:
  - When `nodes.length > 0`, render a single quiet bottom line (`font-size: 0.75rem; color: var(--muted); border-top: 1px solid var(--line); padding-top: 0.75rem; margin-top: 1rem`) showing:
    `处理链：${resolvedNames.join(' → ')}` (zero extra controls, zero badges).

---

## 3. Pillar 3: Queue Reorder (`moveItem`) & Opt-In Cross-Restart Persistence (`restoreQueueOnLaunch`, Default `false`)

### 3.1 `queueStore.moveItem(fromIndex, toIndex)` & State Revision (`apps/web/src/stores/queue.ts`)

```ts
moveItem(fromIndex: number, toIndex: number): boolean {
  if (
    !Number.isInteger(fromIndex) ||
    !Number.isInteger(toIndex) ||
    fromIndex === toIndex ||
    fromIndex < 0 ||
    toIndex < 0 ||
    fromIndex >= this.items.length ||
    toIndex >= this.items.length
  ) {
    return false
  }
  const [moved] = this.items.splice(fromIndex, 1)
  if (!moved) return false
  this.items.splice(toIndex, 0, moved)

  if (this.currentIndex === fromIndex) {
    this.currentIndex = toIndex
  } else if (fromIndex < this.currentIndex && toIndex >= this.currentIndex) {
    this.currentIndex -= 1
  } else if (fromIndex > this.currentIndex && toIndex <= this.currentIndex) {
    this.currentIndex += 1
  }
  this.revision += 1
  return true
}
```

- **Invariants Guaranteed**:
  - `currentItem` BEFORE `moveItem` === `currentItem` AFTER `moveItem` (strict identity).
  - Never mutates `playerStore.session` → **0.000 ms audio dropout, 0 stream reloads**.
  - Increment `revision: number` on every mutating action (`setQueue`, `enqueue`, `insertNext`, `removeAt`, `moveItem`, `clear`, `setCurrentIndex`, `setCurrentByVideo`, `setPlayMode`, `startRadio`, `appendRadioItems`) so persistence watcher avoids expensive deep-object traversal!
- **Hydration & Snapshot Helpers**:
  - `hydrateSaved(saved: SavedQueueState)`: caps at `MAX_SAVED_QUEUE_ITEMS = 100`, clamps `currentIndex` to `[-1, items.length - 1]`, validates `playMode`, sets `radioActive = false`, does **NOT** bump `revision` (avoids immediate echo-write back to SQLite!).
  - `toSavedState(): SavedQueueState`: returns `{ items: this.items.slice(0, 100), currentIndex: Math.min(this.currentIndex, 99), playMode: this.playMode }`.

### 3.2 SQLite Queue Persistence RPCs (`native/core` + `native/host`)

- **App State Key**: `"saved_queue_v1"` in SQLite `app_state` table.
- **Rust Structs (`native/core/src/infrastructure/storage/sqlite.rs`)**:
  ```rust
  pub const MAX_SAVED_QUEUE_ITEMS: usize = 100;

  #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
  #[serde(rename_all = "camelCase")]
  pub struct SavedQueueItem {
      pub video_id: String,
      #[serde(default)]
      pub part_id: String,
      pub title: String,
      #[serde(default)]
      pub author_name: String,
      #[serde(default)]
      pub author_id: Option<String>,
      #[serde(default)]
      pub cover_id: Option<String>,
      #[serde(default)]
      pub duration_ms: u64,
  }

  #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
  #[serde(rename_all = "camelCase")]
  pub struct SavedQueueState {
      #[serde(default)]
      pub items: Vec<SavedQueueItem>,
      #[serde(default = "default_neg_one")]
      pub current_index: i32,
      #[serde(default = "default_play_mode")]
      pub play_mode: String,
  }
  ```
- **SQLite Methods**:
  - `load_saved_queue(&self) -> Result<SavedQueueState, StorageError>` (returns empty default if missing; tolerates corrupted JSON by returning default rather than failing boot).
  - `save_saved_queue(&self, state: &SavedQueueState) -> Result<usize, StorageError>` (filters blank `video_id`, truncates to `MAX_SAVED_QUEUE_ITEMS = 100`, clamps `current_index` to `[-1, items.len() as i32 - 1]`, normalizes `play_mode`, writes `"saved_queue_v1"`).
  - `clear_saved_queue(&self) -> Result<bool, StorageError>` (`DELETE FROM app_state WHERE state_key = 'saved_queue_v1'`).
- **Host RPCs (`native/host/src/host.rs`)**:
  - `queue.getSaved`: `{}` → `SavedQueueState`
  - `queue.save`: `SavedQueueState` → `{ savedCount: number }`
  - `queue.clearSaved`: `{}` → `{ cleared: boolean }`
  - **Law 5 Settings Hook**: Inside `settings.update`, when `restoreQueueOnLaunch` is explicitly set to `false`, automatically execute `store.clear_saved_queue()` so zero orphaned queue data lingers on disk!
- **Frontend Persistence Lifecycle (Law 5 Zero-I/O Default)**:
  - `useAppBootstrap.ts` (`hydrate()`, `if (!hydrated)`):
    - ONLY when `snapshot.settings.restoreQueueOnLaunch === true`: `await services.queue.getSaved()` → if `queueStore.items.length === 0 && saved.items.length > 0`, call `queueStore.hydrateSaved(saved)`. **NEVER** calls `playerStore.replace()` or `player.open()` (strictly zero auto-play!).
    - When `restoreQueueOnLaunch === false` (default): **0 RPC calls, 0 reads**.
  - `apps/web/src/composables/useQueuePersistence.ts` (mounted once in `App.vue`):
    - Watches `[() => appStore.ready, () => settingsStore.settings.restoreQueueOnLaunch, () => queueStore.revision]`.
    - When `!ready || !restoreQueueOnLaunch`: clears pending debounce timer and returns immediately (**0 writes**!).
    - When `restoreQueueOnLaunch === true` and `revision` changes: 500 ms trailing debounce → `void services.queue.save(queueStore.toSavedState()).catch(() => undefined)`.
    - `onBeforeUnmount`: clears timer cleanly.

### 3.3 Reorder Interaction Across Desktop, Pad & Phone (`PlayerQueuePanel.vue` & `WatchQueuePanel.vue`)

1. **Desktop (`@media (hover: hover)`)**:
   - Hovering any queue row reveals a subtle monochrome `GripVertical` drag handle on the left (always visible when `reorderMode` is toggled ON).
   - Native HTML5 drag (`draggable` on row when not clicking interactive buttons; `dragstart`, `dragover` with `preventDefault()`, `drop`, `dragend`) computes whether pointer is in upper/lower half of target row and draws a crisp `2px solid var(--ink)` hairline indicator (`border-top` / `border-bottom`) with zero layout jump!
   - Dropping calls `emit('moveQueueItem', fromIndex, targetIndex)` (in `PlayerQueuePanel`) or `queueStore.moveItem(fromIndex, targetIndex)` (in `WatchQueuePanel`).
2. **Pad & Phone (Default Zero-Clutter)**:
   - Default browse mode renders **0** up/down arrow buttons per row!
   - When `queueItems.length > 1`, queue header right side shows a borderless text button **`排序`** (`aria-pressed`, `min-height: 2.5rem`, `2.75rem` on `<= 600px`).
   - Clicking toggles to **`完成`**, exposing clean `ArrowUp` / `ArrowDown` (`min-width/height: 2.5rem`, `2.75rem` on `<= 600px`) buttons per row (`disabled` at boundaries `0` / `length - 1`), hiding the trash icon during reorder mode to prevent accidental deletion on narrow phones!
   - Leaving queue tab or emptying queue to `<= 1` item auto-exits `reorderMode`.
3. **Keyboard Accessibility (All Devices)**:
   - Focused queue row supports `Alt + ArrowUp` / `Alt + ArrowDown` (`@keydown.alt.up.prevent` / `@keydown.alt.down.prevent`) to move item and keep focus on the moved row via `nextTick`!

---

## 4. Pillar 4: Practice Micro-Speed (`LoopPanel`) & Lyrics Quick-Search (`SubtitleLyricsPanel`)

### 4.1 Fine-Grained Practice Micro-Speed (`LoopPanel.vue`, `useWebPlayerPage.ts`, `PlayerView.vue`)

- **`useWebPlayerPage.ts`**:
  - Update `PLAYBACK_RATES = [0.5, 0.6, 0.75, 0.8, 0.9, 1, 1.25, 1.5, 2] as const`.
  - Normalize all rates in `setPlaybackRate(nextRate)` with:
    `const clamped = Math.round(Math.max(0.5, Math.min(2, nextRate)) * 100) / 100`
  - Format `playbackRateLabel`: `${Number(rate.value.toFixed(2))}×` (renders `1×`, `0.8×`, `0.85×`, `0.95×`, `1.25×` cleanly without trailing zeroes or IEEE-754 noise!).
- **`LoopPanel.vue`**:
  - Expand `PRACTICE_RATES = [0.5, 0.6, 0.75, 0.8, 0.9, 1] as const`.
  - Add compact micro-step row immediately beside/under presets:
    - `-0.05×` button (`aria-label="减速 0.05 倍"`, disabled at `rate <= 0.501`, emits `emit('rate', roundRate(rate - 0.05))`)
    - Tabular-nums readout `{{ formattedRate }}`
    - `+0.05×` button (`aria-label="加速 0.05 倍"`, disabled at `rate >= 1.999`, emits `emit('rate', roundRate(rate + 0.05))`)
  - Touch targets: `min-height: 2.5rem` (`2.75rem` on `<= 600px`); wraps cleanly on `320px` phone width with `0px` horizontal overflow.

### 4.2 Borderless Hairline Lyrics Quick-Search (`SubtitleLyricsPanel.vue`)

- **Strict Law 5 Gating**:
  - `SubtitleLyricsPanel.vue` is ALREADY unmounted when `settingsStore.showSubtitles === false` (0 DOM).
  - Inside `SubtitleLyricsPanel.vue`, render the search row **ONLY** when `cues.value.length >= 15` (`const LYRICS_SEARCH_MIN_CUES = 15`).
- **Editorial Hairline UX**:
  - Single borderless bottom-hairline input (`border: 0; border-bottom: 1px solid var(--line); background: transparent`) directly beneath the track bar, placeholder `搜歌词…`, `aria-label="搜索歌词"`, `@keydown.stop` (isolates player shortcuts `Space`/`Arrow`/`A`/`B`/`L` while typing!), plus inline clear `×` button (`min-width/height: 2.5rem`) and subtle match count (`${filteredCues.length}/${cues.length}`) when query is non-empty.
- **Filtering & Virtualization Correctness**:
  - `const normalizedQuery = computed(() => searchQuery.value.trim().toLowerCase())`
  - `const displayedCues = computed(() => normalizedQuery.value ? cues.value.filter(c => c.text.toLowerCase().includes(normalizedQuery.value)) : cues.value)`
  - When `normalizedQuery.value` is non-empty:
    - Render `displayedCues` (disable active-cue auto-scroll while searching so results don't jump under the user's finger!).
    - Clicking a matched cue calls `handleCueClick(cue)` (`emit('seek', cue.fromMs)`) without forcefully wiping the search query (user clears via `×` or `Escape` when done!).
    - One-tap **"循环此句"** (`handleToggleCueLoop(cue)`) continues to work identically on matched cues!
    - Empty match state shows calm inline text `未找到包含「{{ searchQuery }}」的歌词`.
  - Watch `effectiveCidKey` & `subtitlesStore.activeTrackId` to reset `searchQuery = ''` on video/track switch.

---

## 5. 100% Disjoint File Ownership Plan (4 Parallel Sprint 7 Engineers)

Every file below is owned by **strictly ONE engineer** — zero merge conflicts across parallel tracks.

| Engineer | Owned Files (100% Disjoint) | Key Deliverables |
| :--- | :--- | :--- |
| **Dev 1**<br>(`kubuntu-rust-engineer`) | `native/core/src/domain/catalog.rs`<br>`native/core/src/infrastructure/bilibili.rs`<br>`native/core/src/infrastructure/storage/sqlite.rs`<br>`native/host/src/source.rs`<br>`native/host/src/fixture.rs`<br>`native/host/src/host.rs`<br>`native/host/tests/sprint7_rpc.rs` | `fnval=4048` + `fourk=1` DASH + `dash.flac` (`30251`) parsing; strict Dolby exclusion; `audio_quality_rank`; `allowFlac` & `MediaStreamInfo` on `media.resolve`; `SETTINGS_EXTRA_KEYS` (`preferredVideoQuality`, `preferredAudioQuality`, `restoreQueueOnLaunch`); `queue.{getSaved,save,clearSaved}` SQLite RPCs + auto-clear on toggle OFF; full Cargo + `test-fixtures` tests. |
| **Dev 2**<br>(`kubuntu-plugin-engineer`) | `plugins/reverb/plugin.json`<br>`plugins/reverb/web/dsp.js`<br>`plugins/reverb/web/index.js`<br>`plugins/reverb/panel.html`<br>`plugins/reverb/web/panel.js`<br>`tool/plugin-pipeline/build-web-plugins.mjs`<br>`tool/plugin-pipeline/check-reverb-plugin.mjs` | Universal Plugin #4 `org.miaobb.reverb` v1.0.0 (`stage: 350`), zero-alloc stereo Freeverb/Schroeder DSP, 5 presets, Frame-08 panel (0 `box-sizing`), `.mbplugin` build + 8-assertion `check-reverb-plugin.mjs` including 4-plugin DAG (`200→250→300→350`) & `<= 8ms` perf gate. |
| **Dev 3A**<br>(`kubuntu-web-engineer-a`) | `packages/contracts/src/player.ts`<br>`packages/contracts/src/app-methods.ts`<br>`apps/web/src/types/app.ts`<br>`apps/web/src/types/queue.ts`<br>`apps/web/src/stores/settings.ts`<br>`apps/web/src/services/NativeServices.ts`<br>`apps/web/src/testing/MockNativeTransport.ts`<br>`apps/web/src/playback/WebPipeline.ts`<br>`apps/web/src/components/player/MediaInfoPanel.vue`<br>`apps/web/src/components/PlayerPluginList.vue`<br>`apps/web/src/pages/settings/**`<br>`apps/web/src/pages/player/hooks/useWebPlayerPage.ts`<br>`apps/web/src/pages/player/components/PlayerView.vue`<br>`apps/web/src/components/media/MediaPlayer.vue`<br>`apps/web/src/services/__tests__/NativeServices.spec.ts` | Contracts & services for `streamInfo`, `queue.*`, quality prefs & `restoreQueueOnLaunch`; `WebPipeline.ts` FLAC WebCodecs probe + runtime FLAC→AAC fallback; Settings UI rows; `MediaInfoPanel.vue` (`[ ··· ] → 媒体信息`); `PlayerPluginList.vue` quiet chain footer; `useWebPlayerPage` auto quality pref + `30251` label + `0.05` rate precision + `moveQueueItem` forwarding. |
| **Dev 3B**<br>(`kubuntu-web-engineer-b`) | `apps/web/src/stores/queue.ts`<br>`apps/web/src/composables/useQueuePersistence.ts`<br>`apps/web/src/app/bootstrap/useAppBootstrap.ts`<br>`apps/web/src/App.vue`<br>`apps/web/src/components/media/MiniPlayerBar.vue`<br>`apps/web/src/components/player/PlayerQueuePanel.vue`<br>`apps/web/src/components/video/WatchQueuePanel.vue`<br>`apps/web/src/components/player/LoopPanel.vue`<br>`apps/web/src/components/subtitles/SubtitleLyricsPanel.vue`<br>`apps/web/src/stores/__tests__/queueReorderPersist.spec.ts`<br>`apps/web/src/components/subtitles/__tests__/subtitleLyricsSearch.spec.ts`<br>`apps/web/src/pages/__tests__/playerUi.spec.ts` | `queueStore.moveItem(from, to)` + `revision` + `hydrateSaved`/`toSavedState`; `useQueuePersistence.ts` (500ms debounce, Law 5 strict OFF = 0 I/O); cold-start hydration in `useAppBootstrap.ts` (no auto-play); Desktop drag-and-drop + Pad/Phone `排序` mode + `Alt+↑/↓` in `PlayerQueuePanel` & `WatchQueuePanel`; `LoopPanel` `0.6/0.8/0.9×` + `±0.05×`; `SubtitleLyricsPanel` hairline `搜歌词…` (`>= 15` cues, 0 DOM when `showSubtitles: false`). |

### Coordination Rule Between Dev 3A & Dev 3B
- Dev 1, Dev 2, Dev 3A, and Dev 3B can start **immediately in parallel** (zero shared files).
- Dev 3A commits/lands `packages/contracts/*`, `apps/web/src/types/*`, `apps/web/src/stores/settings.ts`, `NativeServices.ts`, and `MockNativeTransport.ts` early (first ~5 min) so Dev 3B's TypeScript typecheck & Vitest runs cleanly against the exact Sprint 7 contracts.

---

## 6. Verification & Merge Gate Checklist

1. **Rust**: `cargo test --workspace` + `cargo test -p miaobb-native-host --features test-fixtures` (0 warnings, `unsafe_code = "forbid"` in `native/core` intact, existing `dash_selection_preserves_codec_and_does_not_choose_av1_by_quality` green, new tests for `30251` FLAC ranking, Dolby exclusion, `streamInfo`, `queue.*` cap=100, `restoreQueueOnLaunch: false` auto-clear).
2. **Plugins**:
   - `node tool/plugin-pipeline/build-web-plugins.mjs --only=reverb`
   - `node tool/plugin-pipeline/check-reverb-plugin.mjs` (8/8 PASS, `<= 8ms`, 4-plugin DAG `200→250→300→350` PASS)
   - Re-run `check-equalizer.mjs` & `check-pitch-plugin.mjs` (100% green).
3. **Web Static & Unit Gates**:
   - `npm run check:architecture` (0 relative imports, 0 direct Web I/O outside `hybrid/` & `playback/`, 0 Store→Service/Contract imports)
   - `npm run check:ui-rules` (0 `box-sizing` outside `packages/ui/src/styles.css`, 0 `v-html`, 0 H5 Fullscreen API)
   - `vue-tsc --noEmit` (0 errors) + `vitest run` (all existing + new Sprint 7 suites green)
   - `npm run build` clean.
4. **Perf & Multi-Device Gates**:
   - `node tool/perf-audit.mjs` across all 6 viewports (`320/360/390/710/1138/1440`) × 2 themes (`rAF p99 <= 20ms`, `0` long tasks `> 50ms`, `<= 15%` heap delta across 50 navigations, `0px` horizontal overflow).
   - Desktop AppImage + Android Pad APK real-device verification (Xiaomi Pad 5 Pro): cold start `<= 1200ms`, 4-plugin chain live audio playback, queue reorder 0ms dropout, opt-in queue restore without auto-play.
