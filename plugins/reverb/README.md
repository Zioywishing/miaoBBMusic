# MiaoMusic Spatial Reverb Plugin (`org.miaobb.reverb`)

Zero-model, zero-allocation real-time stereo Freeverb/Schroeder spatial reverb universal Web Audio plugin (`manifestVersion: 2`, `WebNode` ABI v1, `blockFrames: 4096`, `order: { stage: 350 }`).

## Signal Chain

Automatically composed downstream of existing MiaoMusic Web Audio plugins via `planner.ts`:

```text
org.miaobb.separation (200) -> org.miaobb.pitch (250) -> org.miaobb.equalizer (300) -> org.miaobb.reverb (350)
```

## Features

- Sample-rate-scaled stereo Freeverb/Schroeder network (8 parallel damped comb filters + 4 series unity-gain Schroeder allpass filters per channel, stereo spread, `0–60 ms` stereo pre-delay ring buffer).
- 5 curated acoustic presets (`bypass`, `studio`, `livehouse`, `hall`, `ktv`) plus seamless `custom` mode.
- Canonical parameter schema: `{ enabled, preset, wet, roomSize, damping, preDelayMs, width, limiter }`.
- Denormal-safe, BIBO-stable (`feedback <= 0.95`), equal-power wet/dry blend, variable stereo width (`0–100%`), optional `C1`-smooth `-1 dBFS` soft safety limiter.
- Exact zero-copy passthrough bypass (`out === input`) when disabled / `bypass` / `wet <= 0.001` with 64-frame click-free wet↔dry crossfade, and automatic delay-line flush on seek discontinuities.

## Build & Verify

```bash
node tool/plugin-pipeline/build-web-plugins.mjs --only=reverb
node tool/plugin-pipeline/check-reverb-plugin.mjs
```
