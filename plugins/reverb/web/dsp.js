export const PARAM_ENABLED = 0
export const PARAM_WET = 1
export const PARAM_ROOM_SIZE = 2
export const PARAM_DAMPING = 3
export const PARAM_PRE_DELAY = 4
export const PARAM_WIDTH = 5
export const PARAM_LIMITER = 6
export const PARAM_PRESET = 7

export const PRESET_ORDER = ['bypass', 'studio', 'livehouse', 'hall', 'ktv']

export const REVERB_PRESETS = [
  { id: 'bypass', label: '直通', wet: 0, roomSize: 0.5, damping: 0.5, preDelayMs: 0, width: 85 },
  { id: 'studio', label: '录音棚', wet: 18, roomSize: 0.42, damping: 0.62, preDelayMs: 8, width: 85 },
  { id: 'livehouse', label: 'Livehouse', wet: 30, roomSize: 0.64, damping: 0.45, preDelayMs: 18, width: 85 },
  { id: 'hall', label: '音乐厅', wet: 42, roomSize: 0.82, damping: 0.35, preDelayMs: 32, width: 95 },
  { id: 'ktv', label: 'KTV 练唱', wet: 36, roomSize: 0.72, damping: 0.48, preDelayMs: 24, width: 85 },
]

export const PRESETS = Object.fromEntries(
  REVERB_PRESETS.map(({ id, wet, roomSize, damping, preDelayMs, width }) => [
    id,
    { wet, roomSize, damping, preDelayMs, width },
  ]),
)

const PRESET_TO_INDEX = {
  bypass: 0,
  studio: 1,
  livehouse: 2,
  hall: 3,
  ktv: 4,
  custom: 5,
}

const INDEX_TO_PRESET = ['bypass', 'studio', 'livehouse', 'hall', 'ktv', 'custom']

export const DEFAULT_SETTINGS = {
  enabled: true,
  preset: 'studio',
  wet: 18,
  roomSize: 0.42,
  damping: 0.62,
  preDelayMs: 8,
  width: 85,
  limiter: true,
}

const COMB_44100 = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617]
const ALLPASS_44100 = [556, 441, 341, 225]
const SPREAD_44100 = 23

const FIXED_GAIN = 0.022
const WET_GAIN_SCALE = 2.8
const ALLPASS_FEEDBACK = 0.5
const MAX_PRE_DELAY_MS = 60
const CROSSFADE_FRAMES = 64
const DENORMAL_THRESHOLD = 1e-18
const LIMIT_KNEE = Math.pow(10, -1 / 20) // -1 dBFS (~0.89125)
const LIMIT_HEADROOM = 1 - LIMIT_KNEE

function clamp(value, min, max, fallback) {
  const n = Number(value)
  if (!Number.isFinite(n)) return fallback
  return Math.max(min, Math.min(max, n))
}

function round2(value) {
  return Math.round(value * 100) / 100
}

export function detectPreset(values) {
  for (const id of PRESET_ORDER) {
    const p = PRESETS[id]
    if (
      Math.abs(values.wet - p.wet) < 1e-6 &&
      Math.abs(values.roomSize - p.roomSize) < 1e-6 &&
      Math.abs(values.damping - p.damping) < 1e-6 &&
      Math.abs(values.preDelayMs - p.preDelayMs) < 1e-6 &&
      Math.abs(values.width - p.width) < 1e-6
    ) {
      return id
    }
  }
  return 'custom'
}

export function normalizeSettings(patch = {}, base = DEFAULT_SETTINGS) {
  const safeBase = {
    enabled: base?.enabled !== false,
    preset: typeof base?.preset === 'string' && base.preset in PRESET_TO_INDEX ? base.preset : DEFAULT_SETTINGS.preset,
    wet: Math.round(clamp(base?.wet, 0, 80, DEFAULT_SETTINGS.wet)),
    roomSize: round2(clamp(base?.roomSize, 0.2, 0.92, DEFAULT_SETTINGS.roomSize)),
    damping: round2(clamp(base?.damping, 0.1, 0.85, DEFAULT_SETTINGS.damping)),
    preDelayMs: Math.round(clamp(base?.preDelayMs, 0, MAX_PRE_DELAY_MS, DEFAULT_SETTINGS.preDelayMs)),
    width: Math.round(clamp(base?.width, 0, 100, DEFAULT_SETTINGS.width)),
    limiter: base?.limiter !== false,
  }

  const input = patch && typeof patch === 'object' ? patch : {}
  const enabled = input.enabled !== undefined ? Boolean(input.enabled) : safeBase.enabled
  const limiter = input.limiter !== undefined ? Boolean(input.limiter) : safeBase.limiter

  const hasPreset = typeof input.preset === 'string' && input.preset in PRESETS
  const presetSeed = hasPreset ? PRESETS[input.preset] : safeBase

  const wet = Math.round(clamp(input.wet !== undefined ? input.wet : presetSeed.wet, 0, 80, presetSeed.wet))
  const roomSize = round2(clamp(input.roomSize !== undefined ? input.roomSize : presetSeed.roomSize, 0.2, 0.92, presetSeed.roomSize))
  const damping = round2(clamp(input.damping !== undefined ? input.damping : presetSeed.damping, 0.1, 0.85, presetSeed.damping))
  const preDelayMs = Math.round(
    clamp(input.preDelayMs !== undefined ? input.preDelayMs : presetSeed.preDelayMs, 0, MAX_PRE_DELAY_MS, presetSeed.preDelayMs),
  )
  const width = Math.round(clamp(input.width !== undefined ? input.width : presetSeed.width, 0, 100, presetSeed.width))

  const acoustic = { wet, roomSize, damping, preDelayMs, width }
  const preset = input.preset === 'custom' ? detectPreset(acoustic) : detectPreset(acoustic)

  return {
    enabled,
    preset,
    wet,
    roomSize,
    damping,
    preDelayMs,
    width,
    limiter,
  }
}

export function settingsToParameters(settings, active) {
  const s = normalizeSettings(settings, DEFAULT_SETTINGS)
  const isEnabled = active !== undefined ? Boolean(active) : s.enabled
  return {
    [PARAM_ENABLED]: isEnabled ? 1 : 0,
    [PARAM_WET]: s.wet,
    [PARAM_ROOM_SIZE]: s.roomSize,
    [PARAM_DAMPING]: s.damping,
    [PARAM_PRE_DELAY]: s.preDelayMs,
    [PARAM_WIDTH]: s.width,
    [PARAM_LIMITER]: s.limiter ? 1 : 0,
    [PARAM_PRESET]: PRESET_TO_INDEX[s.preset] ?? PRESET_TO_INDEX.custom,
  }
}

export function parametersToSettings(parameters = {}, fallback = DEFAULT_SETTINGS) {
  const base = normalizeSettings(fallback, DEFAULT_SETTINGS)
  const p = parameters && typeof parameters === 'object' ? parameters : {}
  const presetIndex = p[PARAM_PRESET] !== undefined ? Math.round(Number(p[PARAM_PRESET])) : null
  const presetFromIndex = presetIndex !== null && presetIndex >= 0 && presetIndex < INDEX_TO_PRESET.length
    ? INDEX_TO_PRESET[presetIndex]
    : undefined

  return normalizeSettings(
    {
      enabled: p[PARAM_ENABLED] !== undefined ? Number(p[PARAM_ENABLED]) >= 0.5 : base.enabled,
      preset: presetFromIndex,
      wet: p[PARAM_WET] !== undefined ? Number(p[PARAM_WET]) : base.wet,
      roomSize: p[PARAM_ROOM_SIZE] !== undefined ? Number(p[PARAM_ROOM_SIZE]) : base.roomSize,
      damping: p[PARAM_DAMPING] !== undefined ? Number(p[PARAM_DAMPING]) : base.damping,
      preDelayMs: p[PARAM_PRE_DELAY] !== undefined ? Number(p[PARAM_PRE_DELAY]) : base.preDelayMs,
      width: p[PARAM_WIDTH] !== undefined ? Number(p[PARAM_WIDTH]) : base.width,
      limiter: p[PARAM_LIMITER] !== undefined ? Number(p[PARAM_LIMITER]) >= 0.5 : base.limiter,
    },
    base,
  )
}

function softLimit(x) {
  const a = x < 0 ? -x : x
  if (a <= LIMIT_KNEE) return x
  const y = LIMIT_KNEE + LIMIT_HEADROOM * Math.tanh((a - LIMIT_KNEE) / LIMIT_HEADROOM)
  return x < 0 ? -y : y
}

function allocateState(sampleRate) {
  const sr = clamp(sampleRate, 8000, 192000, 48000)
  const scale = sr / 44100

  const combBufL = new Array(8)
  const combBufR = new Array(8)
  const combLenL = new Int32Array(8)
  const combLenR = new Int32Array(8)
  for (let k = 0; k < 8; k++) {
    const lenL = Math.max(16, Math.round(COMB_44100[k] * scale))
    const lenR = Math.max(16, Math.round((COMB_44100[k] + SPREAD_44100) * scale))
    combLenL[k] = lenL
    combLenR[k] = lenR
    combBufL[k] = new Float32Array(lenL)
    combBufR[k] = new Float32Array(lenR)
  }

  const apBufL = new Array(4)
  const apBufR = new Array(4)
  const apLenL = new Int32Array(4)
  const apLenR = new Int32Array(4)
  for (let k = 0; k < 4; k++) {
    const lenL = Math.max(16, Math.round(ALLPASS_44100[k] * scale))
    const lenR = Math.max(16, Math.round((ALLPASS_44100[k] + SPREAD_44100) * scale))
    apLenL[k] = lenL
    apLenR[k] = lenR
    apBufL[k] = new Float32Array(lenL)
    apBufR[k] = new Float32Array(lenR)
  }

  const preLen = Math.ceil((MAX_PRE_DELAY_MS / 1000) * sr) + 4
  return {
    sampleRate: sr,
    combBufL,
    combBufR,
    combLenL,
    combLenR,
    combIdxL: new Int32Array(8),
    combIdxR: new Int32Array(8),
    combStoreL: new Float32Array(8),
    combStoreR: new Float32Array(8),
    apBufL,
    apBufR,
    apLenL,
    apLenR,
    apIdxL: new Int32Array(4),
    apIdxR: new Int32Array(4),
    preBufL: new Float32Array(preLen),
    preBufR: new Float32Array(preLen),
    preLen,
    preWriteIdx: 0,
  }
}

function clearState(st) {
  for (let k = 0; k < 8; k++) {
    st.combBufL[k].fill(0)
    st.combBufR[k].fill(0)
  }
  for (let k = 0; k < 4; k++) {
    st.apBufL[k].fill(0)
    st.apBufR[k].fill(0)
  }
  st.combIdxL.fill(0)
  st.combIdxR.fill(0)
  st.combStoreL.fill(0)
  st.combStoreR.fill(0)
  st.apIdxL.fill(0)
  st.apIdxR.fill(0)
  st.preBufL.fill(0)
  st.preBufR.fill(0)
  st.preWriteIdx = 0
}

export function createReverbProcessor(initialDefaults = DEFAULT_SETTINGS) {
  const defaults = normalizeSettings(initialDefaults, DEFAULT_SETTINGS)
  let st = allocateState(48000)
  let nextExpectedFrame = null
  let wasWet = false
  let prevWasDry = false
  let lastDryGain = 1
  let lastWet1 = 0
  let lastWet2 = 0
  let lastFeedback = 0.56
  let lastDamp1 = 0.52
  let lastPreDelaySamples = 0
  let lastLimiter = defaults.limiter

  function reset() {
    clearState(st)
    nextExpectedFrame = null
    wasWet = false
    prevWasDry = false
  }

  function ensureSampleRate(sampleRate) {
    const sr = clamp(sampleRate, 8000, 192000, 48000)
    if (sr !== st.sampleRate) {
      st = allocateState(sr)
      nextExpectedFrame = null
      wasWet = false
      prevWasDry = false
    }
  }

  function runCoreBlock(
    src,
    dst,
    frames,
    channels,
    feedback,
    damp1,
    preDelaySamples,
    prevPreDelaySamples,
    dryGain,
    wet1,
    wet2,
    useLimiter,
    fadeMode, // 0 = steady, 1 = dry->wet entry fade, 2 = wet->dry exit fade
    fadeFrames,
  ) {
    const damp2 = 1 - damp1
    const preBufL = st.preBufL
    const preBufR = st.preBufR
    const preLen = st.preLen
    let preW = st.preWriteIdx
    const preDelayChanged = preDelaySamples !== prevPreDelaySamples && fadeFrames > 0

    // Hoist comb buffers, lengths, indices, and filter stores into local registers for peak V8 speed
    const cL0 = st.combBufL[0], cL1 = st.combBufL[1], cL2 = st.combBufL[2], cL3 = st.combBufL[3]
    const cL4 = st.combBufL[4], cL5 = st.combBufL[5], cL6 = st.combBufL[6], cL7 = st.combBufL[7]
    const cR0 = st.combBufR[0], cR1 = st.combBufR[1], cR2 = st.combBufR[2], cR3 = st.combBufR[3]
    const cR4 = st.combBufR[4], cR5 = st.combBufR[5], cR6 = st.combBufR[6], cR7 = st.combBufR[7]

    const cLenL0 = st.combLenL[0], cLenL1 = st.combLenL[1], cLenL2 = st.combLenL[2], cLenL3 = st.combLenL[3]
    const cLenL4 = st.combLenL[4], cLenL5 = st.combLenL[5], cLenL6 = st.combLenL[6], cLenL7 = st.combLenL[7]
    const cLenR0 = st.combLenR[0], cLenR1 = st.combLenR[1], cLenR2 = st.combLenR[2], cLenR3 = st.combLenR[3]
    const cLenR4 = st.combLenR[4], cLenR5 = st.combLenR[5], cLenR6 = st.combLenR[6], cLenR7 = st.combLenR[7]

    let iL0 = st.combIdxL[0], iL1 = st.combIdxL[1], iL2 = st.combIdxL[2], iL3 = st.combIdxL[3]
    let iL4 = st.combIdxL[4], iL5 = st.combIdxL[5], iL6 = st.combIdxL[6], iL7 = st.combIdxL[7]
    let iR0 = st.combIdxR[0], iR1 = st.combIdxR[1], iR2 = st.combIdxR[2], iR3 = st.combIdxR[3]
    let iR4 = st.combIdxR[4], iR5 = st.combIdxR[5], iR6 = st.combIdxR[6], iR7 = st.combIdxR[7]

    let sL0 = st.combStoreL[0], sL1 = st.combStoreL[1], sL2 = st.combStoreL[2], sL3 = st.combStoreL[3]
    let sL4 = st.combStoreL[4], sL5 = st.combStoreL[5], sL6 = st.combStoreL[6], sL7 = st.combStoreL[7]
    let sR0 = st.combStoreR[0], sR1 = st.combStoreR[1], sR2 = st.combStoreR[2], sR3 = st.combStoreR[3]
    let sR4 = st.combStoreR[4], sR5 = st.combStoreR[5], sR6 = st.combStoreR[6], sR7 = st.combStoreR[7]

    const aL0 = st.apBufL[0], aL1 = st.apBufL[1], aL2 = st.apBufL[2], aL3 = st.apBufL[3]
    const aR0 = st.apBufR[0], aR1 = st.apBufR[1], aR2 = st.apBufR[2], aR3 = st.apBufR[3]

    const aLenL0 = st.apLenL[0], aLenL1 = st.apLenL[1], aLenL2 = st.apLenL[2], aLenL3 = st.apLenL[3]
    const aLenR0 = st.apLenR[0], aLenR1 = st.apLenR[1], aLenR2 = st.apLenR[2], aLenR3 = st.apLenR[3]

    let aiL0 = st.apIdxL[0], aiL1 = st.apIdxL[1], aiL2 = st.apIdxL[2], aiL3 = st.apIdxL[3]
    let aiR0 = st.apIdxR[0], aiR1 = st.apIdxR[1], aiR2 = st.apIdxR[2], aiR3 = st.apIdxR[3]

    const invFade = fadeFrames > 0 ? 1 / fadeFrames : 1

    for (let n = 0; n < frames; n++) {
      let inL
      let inR
      if (channels === 2) {
        const idx2 = n << 1
        inL = src[idx2]
        inR = src[idx2 + 1]
      } else {
        inL = src[n]
        inR = inL
      }

      if (fadeMode === 2 && n >= fadeFrames) {
        if (channels === 2) {
          const idx2 = n << 1
          dst[idx2] = inL
          dst[idx2 + 1] = inR
        } else {
          dst[n] = inL
        }
        continue
      }

      const feedL = (inL * 0.75 + inR * 0.25) * FIXED_GAIN
      const feedR = (inR * 0.75 + inL * 0.25) * FIXED_GAIN
      preBufL[preW] = feedL
      preBufR[preW] = feedR

      let rNew = preW - preDelaySamples
      if (rNew < 0) rNew += preLen
      let preOutL = preBufL[rNew]
      let preOutR = preBufR[rNew]

      if (preDelayChanged && n < fadeFrames) {
        let rOld = preW - prevPreDelaySamples
        if (rOld < 0) rOld += preLen
        const alpha = n * invFade
        preOutL = preBufL[rOld] * (1 - alpha) + preOutL * alpha
        preOutR = preBufR[rOld] * (1 - alpha) + preOutR * alpha
      }

      preW++
      if (preW === preLen) preW = 0

      // 8 parallel damped combs (Left)
      let d
      let w
      let sumL = 0

      d = cL0[iL0]; sumL += d; sL0 = d * damp2 + sL0 * damp1; if (sL0 > -DENORMAL_THRESHOLD && sL0 < DENORMAL_THRESHOLD) sL0 = 0
      w = preOutL + sL0 * feedback; cL0[iL0] = (w > -DENORMAL_THRESHOLD && w < DENORMAL_THRESHOLD) ? 0 : w; if (++iL0 === cLenL0) iL0 = 0

      d = cL1[iL1]; sumL += d; sL1 = d * damp2 + sL1 * damp1; if (sL1 > -DENORMAL_THRESHOLD && sL1 < DENORMAL_THRESHOLD) sL1 = 0
      w = preOutL + sL1 * feedback; cL1[iL1] = (w > -DENORMAL_THRESHOLD && w < DENORMAL_THRESHOLD) ? 0 : w; if (++iL1 === cLenL1) iL1 = 0

      d = cL2[iL2]; sumL += d; sL2 = d * damp2 + sL2 * damp1; if (sL2 > -DENORMAL_THRESHOLD && sL2 < DENORMAL_THRESHOLD) sL2 = 0
      w = preOutL + sL2 * feedback; cL2[iL2] = (w > -DENORMAL_THRESHOLD && w < DENORMAL_THRESHOLD) ? 0 : w; if (++iL2 === cLenL2) iL2 = 0

      d = cL3[iL3]; sumL += d; sL3 = d * damp2 + sL3 * damp1; if (sL3 > -DENORMAL_THRESHOLD && sL3 < DENORMAL_THRESHOLD) sL3 = 0
      w = preOutL + sL3 * feedback; cL3[iL3] = (w > -DENORMAL_THRESHOLD && w < DENORMAL_THRESHOLD) ? 0 : w; if (++iL3 === cLenL3) iL3 = 0

      d = cL4[iL4]; sumL += d; sL4 = d * damp2 + sL4 * damp1; if (sL4 > -DENORMAL_THRESHOLD && sL4 < DENORMAL_THRESHOLD) sL4 = 0
      w = preOutL + sL4 * feedback; cL4[iL4] = (w > -DENORMAL_THRESHOLD && w < DENORMAL_THRESHOLD) ? 0 : w; if (++iL4 === cLenL4) iL4 = 0

      d = cL5[iL5]; sumL += d; sL5 = d * damp2 + sL5 * damp1; if (sL5 > -DENORMAL_THRESHOLD && sL5 < DENORMAL_THRESHOLD) sL5 = 0
      w = preOutL + sL5 * feedback; cL5[iL5] = (w > -DENORMAL_THRESHOLD && w < DENORMAL_THRESHOLD) ? 0 : w; if (++iL5 === cLenL5) iL5 = 0

      d = cL6[iL6]; sumL += d; sL6 = d * damp2 + sL6 * damp1; if (sL6 > -DENORMAL_THRESHOLD && sL6 < DENORMAL_THRESHOLD) sL6 = 0
      w = preOutL + sL6 * feedback; cL6[iL6] = (w > -DENORMAL_THRESHOLD && w < DENORMAL_THRESHOLD) ? 0 : w; if (++iL6 === cLenL6) iL6 = 0

      d = cL7[iL7]; sumL += d; sL7 = d * damp2 + sL7 * damp1; if (sL7 > -DENORMAL_THRESHOLD && sL7 < DENORMAL_THRESHOLD) sL7 = 0
      w = preOutL + sL7 * feedback; cL7[iL7] = (w > -DENORMAL_THRESHOLD && w < DENORMAL_THRESHOLD) ? 0 : w; if (++iL7 === cLenL7) iL7 = 0

      // 8 parallel damped combs (Right)
      let sumR = 0

      d = cR0[iR0]; sumR += d; sR0 = d * damp2 + sR0 * damp1; if (sR0 > -DENORMAL_THRESHOLD && sR0 < DENORMAL_THRESHOLD) sR0 = 0
      w = preOutR + sR0 * feedback; cR0[iR0] = (w > -DENORMAL_THRESHOLD && w < DENORMAL_THRESHOLD) ? 0 : w; if (++iR0 === cLenR0) iR0 = 0

      d = cR1[iR1]; sumR += d; sR1 = d * damp2 + sR1 * damp1; if (sR1 > -DENORMAL_THRESHOLD && sR1 < DENORMAL_THRESHOLD) sR1 = 0
      w = preOutR + sR1 * feedback; cR1[iR1] = (w > -DENORMAL_THRESHOLD && w < DENORMAL_THRESHOLD) ? 0 : w; if (++iR1 === cLenR1) iR1 = 0

      d = cR2[iR2]; sumR += d; sR2 = d * damp2 + sR2 * damp1; if (sR2 > -DENORMAL_THRESHOLD && sR2 < DENORMAL_THRESHOLD) sR2 = 0
      w = preOutR + sR2 * feedback; cR2[iR2] = (w > -DENORMAL_THRESHOLD && w < DENORMAL_THRESHOLD) ? 0 : w; if (++iR2 === cLenR2) iR2 = 0

      d = cR3[iR3]; sumR += d; sR3 = d * damp2 + sR3 * damp1; if (sR3 > -DENORMAL_THRESHOLD && sR3 < DENORMAL_THRESHOLD) sR3 = 0
      w = preOutR + sR3 * feedback; cR3[iR3] = (w > -DENORMAL_THRESHOLD && w < DENORMAL_THRESHOLD) ? 0 : w; if (++iR3 === cLenR3) iR3 = 0

      d = cR4[iR4]; sumR += d; sR4 = d * damp2 + sR4 * damp1; if (sR4 > -DENORMAL_THRESHOLD && sR4 < DENORMAL_THRESHOLD) sR4 = 0
      w = preOutR + sR4 * feedback; cR4[iR4] = (w > -DENORMAL_THRESHOLD && w < DENORMAL_THRESHOLD) ? 0 : w; if (++iR4 === cLenR4) iR4 = 0

      d = cR5[iR5]; sumR += d; sR5 = d * damp2 + sR5 * damp1; if (sR5 > -DENORMAL_THRESHOLD && sR5 < DENORMAL_THRESHOLD) sR5 = 0
      w = preOutR + sR5 * feedback; cR5[iR5] = (w > -DENORMAL_THRESHOLD && w < DENORMAL_THRESHOLD) ? 0 : w; if (++iR5 === cLenR5) iR5 = 0

      d = cR6[iR6]; sumR += d; sR6 = d * damp2 + sR6 * damp1; if (sR6 > -DENORMAL_THRESHOLD && sR6 < DENORMAL_THRESHOLD) sR6 = 0
      w = preOutR + sR6 * feedback; cR6[iR6] = (w > -DENORMAL_THRESHOLD && w < DENORMAL_THRESHOLD) ? 0 : w; if (++iR6 === cLenR6) iR6 = 0

      d = cR7[iR7]; sumR += d; sR7 = d * damp2 + sR7 * damp1; if (sR7 > -DENORMAL_THRESHOLD && sR7 < DENORMAL_THRESHOLD) sR7 = 0
      w = preOutR + sR7 * feedback; cR7[iR7] = (w > -DENORMAL_THRESHOLD && w < DENORMAL_THRESHOLD) ? 0 : w; if (++iR7 === cLenR7) iR7 = 0

      // 4 series unity-gain Schroeder allpass filters (Left): v = x + g*bufOut, y = bufOut - g*v
      let accL = sumL
      let apOut
      let apV

      apOut = aL0[aiL0]; apV = accL + apOut * ALLPASS_FEEDBACK
      aL0[aiL0] = (apV > -DENORMAL_THRESHOLD && apV < DENORMAL_THRESHOLD) ? 0 : apV
      if (++aiL0 === aLenL0) aiL0 = 0
      accL = apOut - apV * ALLPASS_FEEDBACK

      apOut = aL1[aiL1]; apV = accL + apOut * ALLPASS_FEEDBACK
      aL1[aiL1] = (apV > -DENORMAL_THRESHOLD && apV < DENORMAL_THRESHOLD) ? 0 : apV
      if (++aiL1 === aLenL1) aiL1 = 0
      accL = apOut - apV * ALLPASS_FEEDBACK

      apOut = aL2[aiL2]; apV = accL + apOut * ALLPASS_FEEDBACK
      aL2[aiL2] = (apV > -DENORMAL_THRESHOLD && apV < DENORMAL_THRESHOLD) ? 0 : apV
      if (++aiL2 === aLenL2) aiL2 = 0
      accL = apOut - apV * ALLPASS_FEEDBACK

      apOut = aL3[aiL3]; apV = accL + apOut * ALLPASS_FEEDBACK
      aL3[aiL3] = (apV > -DENORMAL_THRESHOLD && apV < DENORMAL_THRESHOLD) ? 0 : apV
      if (++aiL3 === aLenL3) aiL3 = 0
      accL = apOut - apV * ALLPASS_FEEDBACK

      // 4 series unity-gain Schroeder allpass filters (Right)
      let accR = sumR

      apOut = aR0[aiR0]; apV = accR + apOut * ALLPASS_FEEDBACK
      aR0[aiR0] = (apV > -DENORMAL_THRESHOLD && apV < DENORMAL_THRESHOLD) ? 0 : apV
      if (++aiR0 === aLenR0) aiR0 = 0
      accR = apOut - apV * ALLPASS_FEEDBACK

      apOut = aR1[aiR1]; apV = accR + apOut * ALLPASS_FEEDBACK
      aR1[aiR1] = (apV > -DENORMAL_THRESHOLD && apV < DENORMAL_THRESHOLD) ? 0 : apV
      if (++aiR1 === aLenR1) aiR1 = 0
      accR = apOut - apV * ALLPASS_FEEDBACK

      apOut = aR2[aiR2]; apV = accR + apOut * ALLPASS_FEEDBACK
      aR2[aiR2] = (apV > -DENORMAL_THRESHOLD && apV < DENORMAL_THRESHOLD) ? 0 : apV
      if (++aiR2 === aLenR2) aiR2 = 0
      accR = apOut - apV * ALLPASS_FEEDBACK

      apOut = aR3[aiR3]; apV = accR + apOut * ALLPASS_FEEDBACK
      aR3[aiR3] = (apV > -DENORMAL_THRESHOLD && apV < DENORMAL_THRESHOLD) ? 0 : apV
      if (++aiR3 === aLenR3) aiR3 = 0
      accR = apOut - apV * ALLPASS_FEEDBACK

      let outL = inL * dryGain + accL * wet1 + accR * wet2
      let outR = inR * dryGain + accR * wet1 + accL * wet2
      if (useLimiter) {
        outL = softLimit(outL)
        outR = softLimit(outR)
      }

      if (fadeMode === 1 && n < fadeFrames) {
        const t = n * invFade
        outL = inL * (1 - t) + outL * t
        outR = inR * (1 - t) + outR * t
      } else if (fadeMode === 2 && n < fadeFrames) {
        const t = n * invFade
        outL = outL * (1 - t) + inL * t
        outR = outR * (1 - t) + inR * t
      }

      if (channels === 2) {
        const idx2 = n << 1
        dst[idx2] = outL
        dst[idx2 + 1] = outR
      } else {
        dst[n] = (outL + outR) * 0.5
      }
    }

    st.preWriteIdx = preW
    st.combIdxL[0] = iL0; st.combIdxL[1] = iL1; st.combIdxL[2] = iL2; st.combIdxL[3] = iL3
    st.combIdxL[4] = iL4; st.combIdxL[5] = iL5; st.combIdxL[6] = iL6; st.combIdxL[7] = iL7
    st.combIdxR[0] = iR0; st.combIdxR[1] = iR1; st.combIdxR[2] = iR2; st.combIdxR[3] = iR3
    st.combIdxR[4] = iR4; st.combIdxR[5] = iR5; st.combIdxR[6] = iR6; st.combIdxR[7] = iR7
    st.combStoreL[0] = sL0; st.combStoreL[1] = sL1; st.combStoreL[2] = sL2; st.combStoreL[3] = sL3
    st.combStoreL[4] = sL4; st.combStoreL[5] = sL5; st.combStoreL[6] = sL6; st.combStoreL[7] = sL7
    st.combStoreR[0] = sR0; st.combStoreR[1] = sR1; st.combStoreR[2] = sR2; st.combStoreR[3] = sR3
    st.combStoreR[4] = sR4; st.combStoreR[5] = sR5; st.combStoreR[6] = sR6; st.combStoreR[7] = sR7
    st.apIdxL[0] = aiL0; st.apIdxL[1] = aiL1; st.apIdxL[2] = aiL2; st.apIdxL[3] = aiL3
    st.apIdxR[0] = aiR0; st.apIdxR[1] = aiR1; st.apIdxR[2] = aiR2; st.apIdxR[3] = aiR3
  }

  function process(input, parameters = {}) {
    const sampleRate = input.sampleRate || 48000
    const channels = input.channels || 2
    const frames = input.frames ?? (input.data.length / channels)
    ensureSampleRate(sampleRate)

    const startFrame = Number.isFinite(input.timestamp) ? Math.round(input.timestamp * st.sampleRate) : null
    const isContiguous =
      startFrame !== null &&
      nextExpectedFrame !== null &&
      Math.abs(startFrame - nextExpectedFrame) <= 2

    if (startFrame !== null && nextExpectedFrame !== null && !isContiguous) {
      reset()
    }

    const active = parametersToSettings(parameters, defaults)
    const shouldBypass = !active.enabled || active.preset === 'bypass' || active.wet <= 0.001

    if (shouldBypass) {
      if (wasWet && isContiguous && frames > 0) {
        const dst = new Float32Array(input.data.length)
        const fadeFrames = Math.min(CROSSFADE_FRAMES, frames)
        runCoreBlock(
          input.data,
          dst,
          frames,
          channels,
          lastFeedback,
          lastDamp1,
          lastPreDelaySamples,
          lastPreDelaySamples,
          lastDryGain,
          lastWet1,
          lastWet2,
          lastLimiter,
          2,
          fadeFrames,
        )
        clearState(st)
        wasWet = false
        prevWasDry = true
        nextExpectedFrame = startFrame !== null ? startFrame + frames : null
        return [{ ...input, data: dst }]
      }
      if (wasWet) {
        clearState(st)
      }
      wasWet = false
      prevWasDry = true
      nextExpectedFrame = startFrame !== null ? startFrame + frames : null
      return [input]
    }

    const wetNorm = clamp(active.wet, 0, 80, 0) / 100
    const dryGain = Math.cos(wetNorm * Math.PI * 0.5)
    const wetGain = Math.sin(wetNorm * Math.PI * 0.5) * WET_GAIN_SCALE
    const widthNorm = clamp(active.width, 0, 100, 85) / 100
    const wet1 = wetGain * (1 + widthNorm) * 0.5
    const wet2 = wetGain * (1 - widthNorm) * 0.5
    const feedback = Math.min(0.95, 0.28 + active.roomSize * 0.67)
    const damp1 = active.damping * 0.85
    const preDelaySamples = Math.min(
      st.preLen - 2,
      Math.max(0, Math.round((active.preDelayMs * st.sampleRate) / 1000)),
    )

    const enteringFromDry = !wasWet && prevWasDry && isContiguous
    const fadeFrames = Math.min(CROSSFADE_FRAMES, frames)
    const prevPreDelay = wasWet && isContiguous ? lastPreDelaySamples : preDelaySamples

    const dst = new Float32Array(input.data.length)
    runCoreBlock(
      input.data,
      dst,
      frames,
      channels,
      feedback,
      damp1,
      preDelaySamples,
      prevPreDelay,
      dryGain,
      wet1,
      wet2,
      active.limiter,
      enteringFromDry ? 1 : 0,
      fadeFrames,
    )

    wasWet = true
    prevWasDry = false
    lastDryGain = dryGain
    lastWet1 = wet1
    lastWet2 = wet2
    lastFeedback = feedback
    lastDamp1 = damp1
    lastPreDelaySamples = preDelaySamples
    lastLimiter = active.limiter
    nextExpectedFrame = startFrame !== null ? startFrame + frames : null
    return [{ ...input, data: dst }]
  }

  return { process, reset }
}
