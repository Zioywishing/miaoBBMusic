# MiaoMusic Night Dynamics & Headphone Crossfeed Plugin (`org.miaobb.dynamics`)

Zero-model, zero-allocation real-time acoustic dynamics & headphone comfort universal Web Audio plugin (`manifestVersion: 2`, `WebNode` ABI v1, `blockFrames: 4096`, `order: { stage: 325 }`).

## Signal Chain

Automatically composed inside the 5-plugin MiaoMusic master audio DAG via `planner.ts`:

```text
org.miaobb.separation (200) -> org.miaobb.pitch (250) -> org.miaobb.equalizer (300) -> org.miaobb.dynamics (325) -> org.miaobb.reverb (350)
```

## Features

- **Stereo-Linked Soft-Knee Night Mode DRC**: `8 ms` attack / `180 ms` release, `6 dB` soft knee, automatic makeup gain, stereo-linked detection preserving exact L/R imaging.
- **Canonical Bauer BS2B Headphone Crossfeed**: `250 µs` interaural time delay (ITD) ring buffer + `700 Hz` 1st-order head-shadow LPF + `-4.5 dB` crossfeed depth with exact DC/mono unity loudness normalization.
- **3 kHz Vocal Clarity Presence Bell**: Cached Audio EQ Cookbook peaking biquad (`Q = 0.9`, `0..+4.0 dB`, Direct Form II Transposed, denormal-free).
- **C1 Soft Safety Limiter**: Optional `-1 dBFS` knee limiter preventing harsh digital clipping.
- **4 Curated Presets**: `bypass` (`直通`), `night` (`深夜听歌`), `headphone` (`耳机护耳`), `clarity` (`清晰人声`) plus `custom`.
- Exact zero-copy passthrough (`out === input`) when disabled / `bypass` / all intensities zero, 64-frame click-free wet↔dry crossfade, and automatic state flush on seek discontinuities.

## Build & Verify

```bash
node tool/plugin-pipeline/build-web-plugins.mjs --only=dynamics
node tool/plugin-pipeline/check-dynamics-plugin.mjs
```
