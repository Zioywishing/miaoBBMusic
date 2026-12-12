# MiaoMusic Plugin-First Architecture Spec — Equalizer & Soundfield Plugin (`plugin-equalizer-spec.md`)

- **Version**: v1.0
- **Author**: Chief Architect (`studio-architect`)
- **Plugin ID**: `org.miaobb.equalizer` (`version: 1.0.0`, `manifestVersion: 2`, `sdk: "^1.1.0"`)
- **Pipeline Stage**: `order: { stage: 300 }` (automatically composes **after** `org.miaobb.separation` at `stage: 200` via `apps/web/src/playback/planner.ts`)
- **Mandate**: Direct user course correction — *"该用插件的用插件，别什么功能都堆在一起。均衡器及同类音频处理能力必须作为通用 `.mbplugin` 插件实现，保持播放器内核极简纯净。"*

---

## 0. Architectural Principle & Non-Negotiable Guardrails

MiaoMusic's crown jewel is its universal `.mbplugin` DAG (`WebGraph` + `planner.ts` + `order.stage` + `audioWindow()`). Audio DSP effects (equalizer, bass boost, stereo width, future visualizers/reverbs) **NEVER** belong hardcoded inside `WebPipeline.ts`, `SettingsDto`, or `PlayerView.vue`.

1. **Pure Playback Core**: `WebPipeline.ts` owns ONLY decoding, A/V clock synchronization, `AudioWorklet` PCM output (`output -> audio.destination`), visibility video-decode pause/resume, and universal `WebGraph` plugin hosting.
2. **Real-Time Tail Execution (`<= 40ms`)**: Because `org.miaobb.equalizer` declares `blockFrames: 4096`, `WebGraph.audioWindow()` executes windowed heavy ancestors (`org.miaobb.separation:stems`, `blockFrames: 277440`) ONCE per ~6s window, while executing `org.miaobb.equalizer:eq` in the `1920`-frame (`40ms`) small-block delivery tail! Adjusting any EQ band, bass boost, or stereo width slider via `player.setNodes` hits `WebPipeline`'s same-topology fast path (`rpc('parameters', { nodes })`) — **0 restarts, 0 audio dropout, 0 GPU re-inference of Vocal Separation!**
3. **Invariant Compliance**:
   - `npm --prefix apps/web run check:ui-rules` scans `plugins/` directly: **ZERO `box-sizing` / `boxSizing`** declarations anywhere in `plugins/equalizer/`, **ZERO `v-html`**, **ZERO `font-size: 1vw`**.
   - `npm --prefix apps/web run check:architecture` passes cleanly with zero relative imports or direct Web I/O in `apps/web/src`.
   - `native/core` keeps `#![forbid(unsafe_code)]`; `native/host` keeps `#[serde(default, flatten)]` tolerance for any legacy stored `"audioEffects"` key in user SQLite databases.

---

## 1. Clean Extraction From Core (Complete Checklist)

### 1.1 Files to Delete
- `apps/web/src/playback/AudioEffectsChain.ts`
- `apps/web/src/playback/__tests__/audioEffects.spec.ts`
- `apps/web/src/components/player/EqPanel.vue`
- `apps/web/src/components/player/__tests__/EqPanel.spec.ts`

### 1.2 Core Playback, Contracts, Rust & Services Extraction (Track A2)

| File | Exact Removal / Simplification |
| :--- | :--- |
| `packages/contracts/src/player.ts` | Remove `AudioEffectsPreset`, `AudioEffectsConfig`, and `'player.audioEffects'` from `WebPlayerMethods`. |
| `packages/contracts/src/app-methods.ts` | Remove `audioEffects?: AudioEffectsConfig` from `SettingsDto` and `audioEffects?: AudioEffectsConfig \| null` from `SettingsPatchDto` (and remove unused `AudioEffectsConfig` import). |
| `native/host/src/host.rs` | Remove `"audioEffects"` from the allowlist arrays in `update_settings()` (line ~1723) and `settings_dto()` (line ~1782). **Backwards-Compatibility Invariant**: `AppSettings` in `native/core/src/infrastructure/storage/sqlite.rs` uses `#[serde(default, flatten)] pub extra: BTreeMap<String, Value>`, so existing SQLite DBs containing a legacy `"audioEffects"` key continue loading and saving with **zero error** (silently ignored on read/write). |
| `native/host/tests/wave1_rpc.rs` | Update settings round-trip test to stop asserting `"audioEffects"` emission; add explicit legacy-tolerance assertion proving a patch or pre-existing SQLite record with `"audioEffects"` succeeds without error and omits `"audioEffects"` from `settings_dto`. |
| `apps/web/src/playback/WebPipeline.ts` | 1. Remove `AudioEffectsChain` import, `effectsChain`, `audioEffectsConfig`, all `this.effectsChain?.silenceTails()` / `setActive()` calls, and `if (method === 'player.audioEffects')` handler.<br>2. Restore clean audio routing in `initializeAudio()`: `this.output.connect(this.audio.destination)` and optional diagnostics `this.output.connect(this.analyser)`.<br>3. Remove `spectrumAnalyser`, `spectrumEnabled`, `syncSpectrumAnalyser()`, `setSpectrumEnabled()`, and `getSpectrumBins()` so core `WebPipeline` remains 100% pure playback without hardcoded audio-visualizer DSP. |
| `apps/web/src/playback/__tests__/webPipeline.spec.ts` | Remove `AudioEffectsChain` / `player.audioEffects` and `spectrumAnalyser` test blocks; keep all visibility, ended-guard, and plugin DAG tests green. |
| `apps/web/test-support/mockWebPipeline.ts` | Remove `AudioEffectsChain` import, `audioEffects` state/handler, and `setSpectrumEnabled`/`getSpectrumBins` stubs. |
| `apps/web/test-support/MockNativeTransport.ts` | Remove `DEFAULT_AUDIO_EFFECTS` import and `audioEffects` from default snapshot & `#updateSettings`. |
| `apps/web/src/types/app.ts` | Remove `AudioEffectsState` and `SettingsModel.audioEffects`. |
| `apps/web/src/stores/settings.ts` & `settings.spec.ts` | Remove `audioEffects` state, `cloneAudioEffects`, normalization, and `audioEffects` test assertions. |
| `apps/web/src/services/NativeServices.ts` & `NativeServices.spec.ts` | Remove `normalizeAudioEffects` import, `audioEffects` mapping in `mapSettings`, `player.audioEffects`, `player.setSpectrumEnabled`, `player.getSpectrumBins`, and corresponding test assertions. |
| `apps/web/src/app/bootstrap/useAppBootstrap.ts` | Remove `services.player.audioEffects(snapshot.settings.audioEffects)` hydration block. |

### 1.3 Core UI Cleanup & Pure Audio Focus Mode (Owned by Track B)

| File | Exact Change |
| :--- | :--- |
| `apps/web/src/pages/player/components/PlayerView.vue` | Remove `EqPanel` import, `DEFAULT_AUDIO_EFFECTS`, `audioEffects` prop, `updateAudioEffects` emit, hardcoded `EQ` bottom-bar button, and `sidebar === 'eq'` branch. Equalizer is accessed cleanly via the unified **插件 (`plugins`)** drawer alongside Vocal Separation! |
| `apps/web/src/components/media/MediaPlayer.vue` | Remove `:audio-effects="vm.audioEffects"` and `@update-audio-effects="actions.updateAudioEffects"`. |
| `apps/web/src/pages/player/hooks/useWebPlayerPage.ts` & `useWebPlayerPage.spec.ts` | Remove `normalizeAudioEffects` import, `audioEffects` computed, `updateAudioEffects` action, `eqPersistTimer` / `EQ_PERSIST_DEBOUNCE_MS`, and EQ unit test. |
| `apps/web/src/components/media/MiniPlayerBar.vue` & `apps/web/src/App.vue` | Remove hardcoded `eqEnabled` prop and `<span v-if="eqEnabled">EQ</span>` badge (if desired, replace with plugin-agnostic active indicator driven by `player.activePluginCount > 0`). |
| `apps/web/src/components/player/AudioFocusStage.vue` | Keep **Pure Audio Focus Mode** ultra-clean and zero-DSP: editorial monochrome cover art + track title/artist + active CC subtitle cue + `player.visibility(false)` eco video-decode pause — **remove `eqEnabled` prop and any spectrum canvas / `getSpectrumBins` rAF loop**! |
| `apps/web/src/pages/__tests__/playerUi.spec.ts` & `videoDetailIntegration.spec.ts` | Remove hardcoded `EqPanel` / `:eq-enabled` assertions. |

---

## 2. Universal Plugin Design: `plugins/equalizer/` (`org.miaobb.equalizer`)

### 2.1 Directory Layout

```text
plugins/equalizer/
├── plugin.json        # Universal manifest v2 (verified against native/plugin-packages/src/registry.rs)
├── panel.html         # Editorial flat hairline plugin UI (uses @miaomusic/ui custom elements)
├── README.md          # Usage & DSP spec summary
└── web/
    ├── dsp.js         # Pure zero-dependency Float32 stereo DSP kernel (10-band EQ + Bass + M/S + Limiter)
    ├── index.js       # WebPlugin entry: createPlan (stage: 300), createNode, call (settings), dispose
    └── panel.js       # Panel controller via @miaobb/plugin-sdk/panel + @miaomusic/ui
```

### 2.2 Manifest (`plugins/equalizer/plugin.json`)

Strictly matches `native/plugin-packages/src/registry.rs::Manifest` (`manifestVersion: 2`, NOT `apiVersion`):

```json
{
  "manifestVersion": 2,
  "id": "org.miaobb.equalizer",
  "version": "1.0.0",
  "name": "均衡器与声场",
  "description": "10 段参量均衡器、低音增强与立体声声场扩展，支持与人声分离自由串联。",
  "sdk": "^1.1.0",
  "entry": "index.mjs",
  "ui": "panel.html",
  "nodes": [
    {
      "id": "eq",
      "name": "均衡器与声场",
      "interface": "web-audio",
      "abi": 1,
      "blockFrames": 4096,
      "ports": {
        "inputs": [
          { "id": "in", "kind": "audio" }
        ],
        "outputs": [
          { "id": "out", "kind": "audio" }
        ]
      }
    }
  ],
  "files": {}
}
```

### 2.3 DAG Plan & Multi-Plugin Composition (`plugins/equalizer/web/index.js`)

```js
export function createPlan(_context, selection) {
  if (selection.nodeId !== 'eq') throw Error('UNKNOWN_EFFECT')
  return {
    nodes: [{ id: 'eq', nodeId: 'eq' }],
    edges: [],
    inputs: [{ kind: 'audio', to: { node: 'eq', port: 0 } }],
    outputs: [{ kind: 'audio', from: { node: 'eq', port: 0 } }],
    order: { stage: 300 },
  }
}
```

**Verified Composition Topology (`planner.ts` + `graph.ts`)**:
- `org.miaobb.separation` returns `order: { stage: 200 }` (`stems [277440] -> blend [4096]`).
- `org.miaobb.equalizer` returns `order: { stage: 300 }` (`eq [4096]`).
- `compilePlans()` in `planner.ts` guarantees:
  `$source:0 -> separation/stems:0,1 -> separation/blend:0 -> equalizer/eq:0 -> $audioOutput:0`
  regardless of user activation order!
- `WebGraph.audioWindow()` precomputes `separation/stems` once per window and executes `separation/blend -> equalizer/eq` just-in-time on each `1920`-frame (`40ms`) tail delivery block.

### 2.4 Numeric Parameter Slot Contract (`Record<string, number>`)

`WebNode.process(inputs, parameters, signal)` receives `parameters: Record<string, number>`:

| Slot | Parameter | Range | Neutral / Default |
| :--- | :--- | :--- | :--- |
| `0` | 31 Hz Peaking EQ (dB) | `-12 .. +12` | `0` |
| `1` | 62 Hz Peaking EQ (dB) | `-12 .. +12` | `0` |
| `2` | 125 Hz Peaking EQ (dB) | `-12 .. +12` | `0` |
| `3` | 250 Hz Peaking EQ (dB) | `-12 .. +12` | `0` |
| `4` | 500 Hz Peaking EQ (dB) | `-12 .. +12` | `0` |
| `5` | 1 kHz Peaking EQ (dB) | `-12 .. +12` | `0` |
| `6` | 2 kHz Peaking EQ (dB) | `-12 .. +12` | `0` |
| `7` | 4 kHz Peaking EQ (dB) | `-12 .. +12` | `0` |
| `8` | 8 kHz Peaking EQ (dB) | `-12 .. +12` | `0` |
| `9` | 16 kHz Peaking EQ (dB) | `-12 .. +12` | `0` |
| `10` | Bass Boost (85 Hz Low-Shelf) | `0 .. 100` (`0 .. +9 dB`) | `0` |
| `11` | M/S Stereo Width (%) | `0 .. 200` (`100` = identity) | `100` |
| `12` | Active Gate (`1` active, `0` bypass) | `0 \| 1` | `1` |
| `13` | Safety Soft Limiter (`1` on, `0` off) | `0 \| 1` | `1` |

### 2.5 Presets (`plugins/equalizer/web/dsp.js`)

Preserves all 8 presets (`flat`, `vocal`, `live`, `pop`, `rock`, `bass`, `edm`, `custom`):

| Preset | 10-Band Gains (dB: 31..16k Hz) | Bass Boost | Stereo Width |
| :--- | :--- | :---: | :---: |
| `flat` (原声) | `[0, 0, 0, 0, 0, 0, 0, 0, 0, 0]` | `0` | `100%` |
| `vocal` (人声) | `[-2, -1.5, -1, 0.5, 2, 3.5, 4, 3, 1.5, 0.5]` | `0` | `100%` |
| `live` (现场) | `[2.5, 2, 1, 0, -0.5, 0.5, 2, 3, 3.5, 2.5]` | `15` | `130%` |
| `pop` (流行) | `[1.5, 2.5, 2, 0.5, -0.5, 0.5, 2, 3, 2.5, 1.5]` | `15` | `110%` |
| `rock` (摇滚) | `[3.5, 3, 1.5, -1, -1.5, 0.5, 2.5, 3.5, 3.5, 2.5]` | `20` | `115%` |
| `bass` (重低音) | `[6, 5.5, 4, 2, 0, -0.5, 0, 0.5, 1, 0.5]` | `55` | `100%` |
| `edm` (电音) | `[5, 4.5, 2.5, -0.5, -2, -0.5, 1.5, 3.5, 4.5, 4]` | `40` | `125%` |
| `custom` (自定义) | User-edited bands / bass / width | — | — |

### 2.6 Pure Float32 Stereo DSP Engine (`plugins/equalizer/web/dsp.js`)

Zero external dependencies; runs synchronously in `< 0.25ms` per `1920`-frame (`40ms`) stereo block:

1. **Audio EQ Cookbook Biquads (Direct Form II Transposed)**:
   - Each filter keeps `{ b0, b1, b2, a1, a2, z1L, z2L, z1R, z2R, active }` (10 peaking bands with `Q = 1.4`, `f0 = min(freq, sampleRate * 0.45)`, plus 1 low-shelf at `85 Hz`, `S = 1.0`, `gainDb = (bassBoost / 100) * 9`).
   - **Coefficient Caching**: Recomputes coefficients ONLY when `sampleRate` changes or `|nextGain - currentGain| > 1e-4`.
   - **Per-Band Skip**: Any band with `|gainDb| < 1e-4` sets `active = false` and is skipped in the inner loop (zero unnecessary MACs).
   - **Transposed Direct Form II per sample** (numerically stable in Float32, eliminates intermediate quantization noise):
     ```js
     const y = b0 * x + z1
     z1 = b1 * x - a1 * y + z2
     z2 = b2 * x - a2 * y
     ```
2. **M/S Stereo Width (`w = stereoWidth / 100`)**:
   - Skipped entirely when `Math.abs(w - 1) < 1e-4` (exact identity).
   - Otherwise:
     ```js
     const mid = 0.5 * (l + r)
     const side = 0.5 * (l - r) * w
     l = mid + side
     r = mid - side
     ```
3. **Smooth Soft-Clipping Safety Limiter**:
   - Knee `K = 0.89125` (`-1 dBFS`), headroom `H = 1 - K = 0.10875`.
   - When `Math.abs(x) <= K`: untouched (`x`).
   - When `Math.abs(x) > K`: `Math.sign(x) * (K + H * Math.tanh((Math.abs(x) - K) / H))` — `C1` continuous slope at the knee, strictly bounded within `(-1, 1)` even with `+12 dB` bands + `+9 dB` bass boost stacked.
4. **True Bit-Exact Bypass**:
   - When `enabled === 0` OR (`allBandsFlat && bassBoost < 1e-4 && |stereoWidth - 100| < 1e-4`):
     - If previously bypassed, returns `[input]` directly (`maxAbsError === 0`, zero allocation, zero processing!).
     - If transitioning *into* bypass on a contiguous stream, runs a 64-sample (`1.33ms`) linear crossfade from wet to dry, then resets filter states and enters zero-cost bypass on subsequent blocks.
5. **Click-Free Parameter Ramp & Seek Discontinuity Reset**:
   - Tracks `nextExpectedFrame = Math.round(input.timestamp * input.sampleRate) + input.frames`.
   - On seek/restart discontinuity (`nextExpectedFrame === null || Math.abs(startFrame - nextExpectedFrame) > 2 || sampleRate !== lastSampleRate`):
     - Resets ALL 11 filter delay registers (`z1L = z2L = z1R = z2R = 0`) and snaps parameters immediately to target — zero stale ringing or pops across seeks!
   - On contiguous block where coefficients or stereo width changed:
     - Runs a `64`-sample (`min(64, frames)`) linear crossfade between the previous parameter output (snapshot of prior filter states) and the newly computed coefficients so slider drags produce **zero zipper clicks**!

### 2.7 Plugin Settings Storage (`call()` in `plugins/equalizer/web/index.js`)

Mirrors `plugins/separation/web/index.js` using plugin-isolated `context.storage`:
- `plugin.settings.get`: returns stored `{ preset, bands, bassBoost, stereoWidth, limiter }` merged with defaults (`flat`).
- `plugin.settings.set`: validates & clamps incoming fields, persists to `context.storage.put('configuration', next)`, returns normalized settings.
- `dispose()`: clean no-op promise (zero lingering workers/timers).

### 2.8 Editorial Plugin Panel (`plugins/equalizer/panel.html` + `web/panel.js`)

Matches `docs/v2/ui-reference.png` (`08`) and `plugins/separation/panel.html` flat monochrome hairline editorial styling:
- **Zero `box-sizing` declarations** (shared reset injected via `__PLUGIN_UI_STYLES__` in `build-panel.mjs`).
- Uses `@miaomusic/ui` custom elements exclusively:
  - **Playback Mode (`mode === 'playback'`)**:
    - Top row: `.ui-setting-row` with label `均衡器与声场` + `<m-switch id="enabled">`.
    - Preset selector: `<m-segmented id="presets">` (`原声 / 人声 / 现场 / 流行 / 摇滚 / 重低音 / 电音`, switches to unselected when user drags a custom slider).
    - Macro controls: `<m-slider id="bass">` (`低音增强 0–100%`) + `<m-slider id="width">` (`声场宽度 0–200%`), each with `tabular-nums` `<output>`.
    - 10-band fine tuning inside `<m-accordion label="10 段均衡微调" open>`: compact 10-row hairline grid (`31Hz .. 16kHz`, `-12 .. +12 dB`, `0.5 dB` step, `tabular-nums` dB readout) + `重置为原声` `.ui-button`.
    - Live updates commit via `player.setNodes` (debounced `80ms`, coalesced exactly like `plugins/separation/web/panel.js`) AND save user defaults via `plugin.settings.set` (debounced `300ms`) so reopening the plugin remembers the user's preferred curve!
  - **Settings Mode (`mode === 'settings'`)**:
    - Default preset selector (`<m-select id="default-preset">`), safety limiter switch (`<m-switch id="limiter">`), and `恢复默认参数` `.ui-button`.

---

## 3. Build & Verification Tooling (`tool/plugin-pipeline/`)

### 3.1 `tool/plugin-pipeline/build-web-plugins.mjs`
Extend cleanly without breaking existing `org.miaobb.separation` workflows:
- Add `buildEqualizer()` helper:
  1. Reads `plugins/equalizer/plugin.json`.
  2. Bundles `plugins/equalizer/web/index.js` via `esbuild` (`format: 'esm'`, `platform: 'browser'`, `target: 'chrome121'`, `minify: true`) → `index.mjs`.
  3. Builds `plugins/equalizer/panel.html` + `plugins/equalizer/web/panel.js` via `buildPluginPanel(...)` → `panel.html`.
  4. Packs `target/plugins/web/org.miaobb.equalizer-1.0.0-web.mbplugin` with SHA-256 hashes in `manifest.json` (`< 0.5s` total build time!).
- Add CLI selector:
  - `--only=equalizer`: builds ONLY `org.miaobb.equalizer-1.0.0-web.mbplugin` (no ONNX model or Rust WASM needed!).
  - `--only=separation`: builds ONLY `org.miaobb.separation` + examples.
  - Default (no `--only`): builds `org.miaobb.equalizer` first, then builds `org.miaobb.separation` + examples (keeping existing `--models=...` check for separation).

### 3.2 `tool/plugin-pipeline/check-equalizer.mjs` (Automated DSP + Multi-Plugin DAG Test)
Standalone fast Node verification script (`node tool/plugin-pipeline/check-equalizer.mjs`) asserting:
1. **Bit-exact bypass**: `enabled=0` and `flat` (`0 dB`, `bass=0`, `width=100`) produce `maxAbsError === 0`.
2. **10-band Peaking Frequency Response**: `+6 dB` at `1000 Hz` amplifies a `1 kHz` sine by `+6.0 ± 0.3 dB` while leaving `100 Hz` within `±0.5 dB`.
3. **Low-Shelf Bass Boost**: `bassBoost=100` boosts a `60 Hz` sine by `+8.0 .. +9.5 dB` while leaving `4 kHz` within `±0.3 dB`.
4. **M/S Stereo Width**: `width=0` collapses stereo difference to `|L - R| < 1e-6` (mono); `width=100` is bit-exact; `width=200` doubles side RMS.
5. **Soft Limiter**: `+12 dB` bands + `+9 dB` bass on a `0.9` amplitude sine stays strictly inside `[-1.0, +1.0]` with `0` NaN/Infinity; `0.5` amplitude flat signal is untouched.
6. **Seek Discontinuity Reset**: Impulse at `t = 0s` followed by silent block at `t = 10.0s` outputs exact `0.0` (zero stale filter ringing).
7. **Multi-Plugin DAG Composition**: Compiling `[equalizer(300), separation(200)]` (intentionally reversed input order!) via `compilePlans()` produces exact execution order `separation -> equalizer`, and running `WebGraph.audioWindow()` executes the `277440`-frame separation stub **once** while updating equalizer parameters live across `1920`-frame tail deliveries with **zero re-runs of separation**.
8. **Archive Integrity**: Verifies `target/plugins/web/org.miaobb.equalizer-1.0.0-web.mbplugin` unpacks cleanly, validates every SHA-256 hash in `manifest.json`, and confirms `panel.html` contains zero `box-sizing` overrides outside the shared reset.

---

## 4. 100% Disjoint File Ownership — Parallel Track A vs Track B

Track A (Plugin Extraction + `org.miaobb.equalizer`) and Track B (Editorial UI/UX Overhaul + Sprint 3 Subtitles / SleepTimer / Bookmarks / Pure Audio Focus) operate with **ZERO overlapping files**:

| Track | Engineer Scope | Exclusive File Ownership |
| :--- | :--- | :--- |
| **Track A1** | New Equalizer Plugin & Tooling *(100% independent — runs fully in parallel!)* | `plugins/equalizer/**` *(new)*, `tool/plugin-pipeline/build-web-plugins.mjs`, `tool/plugin-pipeline/check-equalizer.mjs` *(new)* |
| **Track A2** | Core Playback, Contracts, Rust & Services Extraction | **Delete**: `apps/web/src/playback/AudioEffectsChain.ts`, `apps/web/src/playback/__tests__/audioEffects.spec.ts`, `apps/web/src/components/player/EqPanel.vue`, `apps/web/src/components/player/__tests__/EqPanel.spec.ts`<br>**Edit**: `packages/contracts/src/player.ts`, `packages/contracts/src/app-methods.ts`, `native/host/src/host.rs`, `native/host/tests/wave1_rpc.rs`, `apps/web/src/playback/WebPipeline.ts`, `apps/web/src/playback/__tests__/webPipeline.spec.ts`, `apps/web/test-support/mockWebPipeline.ts`, `apps/web/test-support/MockNativeTransport.ts`, `apps/web/src/types/app.ts`, `apps/web/src/stores/settings.ts`, `apps/web/src/stores/__tests__/settings.spec.ts`, `apps/web/src/services/NativeServices.ts`, `apps/web/src/services/__tests__/NativeServices.spec.ts`, `apps/web/src/app/bootstrap/useAppBootstrap.ts` |
| **Track B** | Editorial UI/UX Overhaul + Sprint 3 Subtitles / SleepTimer / Bookmarks / Pure Audio Focus + UI Cleanup of EQ bindings | `packages/ui/src/**`, `apps/web/src/App.vue`, `apps/web/src/components/app-shell/**`, `apps/web/src/components/media/MediaPlayer.vue`, `apps/web/src/components/media/MiniPlayerBar.vue`, `apps/web/src/components/player/AudioFocusStage.vue`, `apps/web/src/components/player/LoopPanel.vue`, `apps/web/src/components/player/SleepTimerPanel.vue`, `apps/web/src/components/player/Subtitle*.vue`, `apps/web/src/components/player/CommandPalette.vue`, `apps/web/src/pages/player/components/PlayerView.vue`, `apps/web/src/pages/player/hooks/useWebPlayerPage.ts`, `apps/web/src/pages/player/hooks/__tests__/useWebPlayerPage.spec.ts`, `apps/web/src/pages/__tests__/playerUi.spec.ts`, `apps/web/src/pages/__tests__/videoDetailIntegration.spec.ts`, `apps/web/src/pages/{home,search,history,favorites,video-detail,space,settings}/**` |

### Synchronization & Final Verification Gate
1. **Track A1** and **Track B** run in full parallel immediately; **Track A2** runs cleanly alongside Track A1 (both drop `audioEffects` / `EqPanel` / `setSpectrumEnabled` consistently on their respective sides of the contract seam).
2. Run full merge gate on `kubuntu`:
   - `node tool/plugin-pipeline/build-web-plugins.mjs --only=equalizer`
   - `node tool/plugin-pipeline/check-equalizer.mjs`
   - `cargo test --workspace`
   - `npm --prefix apps/web run check:architecture && npm --prefix apps/web run check:ui-rules && npm --prefix apps/web run lint && npm --prefix apps/web test && npm --prefix apps/web run build`
3. Update Sprint 5 blueprint note: `PracticeStudioPanel` (if adopted in Sprint 5) will compose **installed audio plugins** (`插件` tab listing both `人声分离` and `均衡器与声场` via the universal plugin slot) rather than a hardcoded `EQ` tab!
