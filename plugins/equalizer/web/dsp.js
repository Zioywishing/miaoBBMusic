/**
 * Pure zero-dependency Float32 stereo DSP kernel for org.miaobb.equalizer.
 *
 * Parameter slot contract (Record<string, number>):
 *   0..9 : 10-band peaking EQ gain in dB [-12, +12] at [31, 62, 125, 250, 500, 1k, 2k, 4k, 8k, 16k] Hz (Q = 1.4)
 *   10   : Bass boost 0..100 (85 Hz low-shelf, S = 1.0, 0..+9 dB)
 *   11   : M/S stereo width 0..200 (100 = exact identity, 0 = mono, 200 = 2x side)
 *   12   : Active gate (1 = active, 0 = bit-exact bypass)
 *   13   : Safety soft limiter (1 = enabled, 0 = disabled)
 */

export const EQ_FREQUENCIES = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000]
export const EQ_LABELS = ['31 Hz', '62 Hz', '125 Hz', '250 Hz', '500 Hz', '1 kHz', '2 kHz', '4 kHz', '8 kHz', '16 kHz']

export const PRESET_ORDER = ['flat', 'vocal', 'live', 'pop', 'rock', 'bass', 'edm']

export const PRESETS = {
  flat: {
    id: 'flat',
    label: '原声',
    bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    bassBoost: 0,
    stereoWidth: 100,
  },
  vocal: {
    id: 'vocal',
    label: '人声',
    bands: [-2, -1.5, -1, 0.5, 2, 3.5, 4, 3, 1.5, 0.5],
    bassBoost: 0,
    stereoWidth: 100,
  },
  live: {
    id: 'live',
    label: '现场',
    bands: [2.5, 2, 1, 0, -0.5, 0.5, 2, 3, 3.5, 2.5],
    bassBoost: 15,
    stereoWidth: 130,
  },
  pop: {
    id: 'pop',
    label: '流行',
    bands: [1.5, 2.5, 2, 0.5, -0.5, 0.5, 2, 3, 2.5, 1.5],
    bassBoost: 15,
    stereoWidth: 110,
  },
  rock: {
    id: 'rock',
    label: '摇滚',
    bands: [3.5, 3, 1.5, -1, -1.5, 0.5, 2.5, 3.5, 3.5, 2.5],
    bassBoost: 20,
    stereoWidth: 115,
  },
  bass: {
    id: 'bass',
    label: '重低音',
    bands: [6, 5.5, 4, 2, 0, -0.5, 0, 0.5, 1, 0.5],
    bassBoost: 55,
    stereoWidth: 100,
  },
  edm: {
    id: 'edm',
    label: '电音',
    bands: [5, 4.5, 2.5, -0.5, -2, -0.5, 1.5, 3.5, 4.5, 4],
    bassBoost: 40,
    stereoWidth: 125,
  },
  custom: {
    id: 'custom',
    label: '自定义',
    bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    bassBoost: 0,
    stereoWidth: 100,
  },
}

export const DEFAULT_SETTINGS = {
  preset: 'flat',
  bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  bassBoost: 0,
  stereoWidth: 100,
  limiter: true,
}

const EPS = 1e-4
const PEAKING_Q = 1.4
const BASS_FREQ = 85
const BASS_MAX_DB = 9
const CROSSFADE_MAX = 64
const LIMITER_KNEE = 0.89125 // -1 dBFS
const LIMITER_HEADROOM = 1 - LIMITER_KNEE // 0.10875

function clamp(value, min, max, fallback) {
  const n = Number(value)
  if (!Number.isFinite(n)) return fallback
  return Math.max(min, Math.min(max, n))
}

export function detectPreset(bands, bassBoost, stereoWidth) {
  for (const key of PRESET_ORDER) {
    const preset = PRESETS[key]
    if (
      Math.abs(bassBoost - preset.bassBoost) < 1e-3 &&
      Math.abs(stereoWidth - preset.stereoWidth) < 1e-3 &&
      preset.bands.every((gain, idx) => Math.abs((bands[idx] ?? 0) - gain) < 1e-3)
    ) {
      return key
    }
  }
  return 'custom'
}

export function normalizeSettings(input = {}, base = DEFAULT_SETTINGS) {
  const safeBase = {
    preset: typeof base?.preset === 'string' && PRESETS[base.preset] ? base.preset : 'flat',
    bands: Array.isArray(base?.bands) && base.bands.length === 10
      ? base.bands.map((v) => clamp(v, -12, 12, 0))
      : [...DEFAULT_SETTINGS.bands],
    bassBoost: clamp(base?.bassBoost, 0, 100, 0),
    stereoWidth: clamp(base?.stereoWidth, 0, 200, 100),
    limiter: base?.limiter !== false,
  }

  const patch = input && typeof input === 'object' ? input : {}
  const requestedPreset = typeof patch.preset === 'string' && PRESETS[patch.preset] ? patch.preset : null
  const hasExplicitCurves =
    Array.isArray(patch.bands) ||
    patch.bassBoost !== undefined ||
    patch.stereoWidth !== undefined

  let bands = [...safeBase.bands]
  let bassBoost = safeBase.bassBoost
  let stereoWidth = safeBase.stereoWidth

  if (requestedPreset && requestedPreset !== 'custom' && !hasExplicitCurves) {
    const preset = PRESETS[requestedPreset]
    bands = [...preset.bands]
    bassBoost = preset.bassBoost
    stereoWidth = preset.stereoWidth
  } else {
    if (Array.isArray(patch.bands)) {
      bands = EQ_FREQUENCIES.map((_, i) => clamp(patch.bands[i], -12, 12, bands[i]))
    }
    if (patch.bassBoost !== undefined) {
      bassBoost = clamp(patch.bassBoost, 0, 100, bassBoost)
    }
    if (patch.stereoWidth !== undefined) {
      stereoWidth = clamp(patch.stereoWidth, 0, 200, stereoWidth)
    }
  }

  const limiter = patch.limiter !== undefined ? Boolean(patch.limiter) : safeBase.limiter
  const preset = detectPreset(bands, bassBoost, stereoWidth)

  return { preset, bands, bassBoost, stereoWidth, limiter }
}

export function settingsToParameters(settings, active = true) {
  const norm = normalizeSettings(settings)
  const params = {}
  for (let i = 0; i < 10; i++) params[i] = norm.bands[i]
  params[10] = norm.bassBoost
  params[11] = norm.stereoWidth
  params[12] = active ? 1 : 0
  params[13] = norm.limiter ? 1 : 0
  return params
}

export function parametersToSettings(parameters = {}, fallback = DEFAULT_SETTINGS) {
  const base = normalizeSettings(fallback)
  const bands = EQ_FREQUENCIES.map((_, i) =>
    parameters[i] !== undefined ? clamp(parameters[i], -12, 12, base.bands[i]) : base.bands[i],
  )
  const bassBoost = parameters[10] !== undefined ? clamp(parameters[10], 0, 100, base.bassBoost) : base.bassBoost
  const stereoWidth = parameters[11] !== undefined ? clamp(parameters[11], 0, 200, base.stereoWidth) : base.stereoWidth
  const limiter = parameters[13] !== undefined ? Number(parameters[13]) >= 0.5 : base.limiter
  return {
    preset: detectPreset(bands, bassBoost, stereoWidth),
    bands,
    bassBoost,
    stereoWidth,
    limiter,
  }
}

function createBiquad(freq, type) {
  return {
    freq,
    type,
    active: false,
    gainDb: 0,
    sampleRate: 0,
    b0: 1,
    b1: 0,
    b2: 0,
    a1: 0,
    a2: 0,
    z1L: 0,
    z2L: 0,
    z1R: 0,
    z2R: 0,
  }
}

function cloneBiquad(filter) {
  return {
    freq: filter.freq,
    type: filter.type,
    active: filter.active,
    gainDb: filter.gainDb,
    sampleRate: filter.sampleRate,
    b0: filter.b0,
    b1: filter.b1,
    b2: filter.b2,
    a1: filter.a1,
    a2: filter.a2,
    z1L: filter.z1L,
    z2L: filter.z2L,
    z1R: filter.z1R,
    z2R: filter.z2R,
  }
}

function updateBiquad(filter, sampleRate, gainDb) {
  if (filter.sampleRate === sampleRate && Math.abs(filter.gainDb - gainDb) <= EPS) {
    return false
  }
  filter.sampleRate = sampleRate
  filter.gainDb = gainDb

  if (Math.abs(gainDb) < EPS) {
    filter.active = false
    filter.b0 = 1
    filter.b1 = 0
    filter.b2 = 0
    filter.a1 = 0
    filter.a2 = 0
    return true
  }

  const f0 = Math.min(filter.freq, sampleRate * 0.45)
  const A = Math.pow(10, gainDb / 40)
  const w0 = (2 * Math.PI * f0) / sampleRate
  const cosW0 = Math.cos(w0)
  const sinW0 = Math.sin(w0)

  let b0, b1, b2, a0, a1, a2
  if (filter.type === 'lowshelf') {
    // Audio EQ Cookbook Low-Shelf with slope S = 1.0
    const alpha = (sinW0 * 0.5) * Math.SQRT2
    const twoSqrtAAlpha = 2 * Math.sqrt(A) * alpha
    const aPlus1 = A + 1
    const aMinus1 = A - 1
    b0 = A * (aPlus1 - aMinus1 * cosW0 + twoSqrtAAlpha)
    b1 = 2 * A * (aMinus1 - aPlus1 * cosW0)
    b2 = A * (aPlus1 - aMinus1 * cosW0 - twoSqrtAAlpha)
    a0 = aPlus1 + aMinus1 * cosW0 + twoSqrtAAlpha
    a1 = -2 * (aMinus1 + aPlus1 * cosW0)
    a2 = aPlus1 + aMinus1 * cosW0 - twoSqrtAAlpha
  } else {
    // Audio EQ Cookbook Peaking EQ with Q = 1.4
    const alpha = sinW0 / (2 * PEAKING_Q)
    b0 = 1 + alpha * A
    b1 = -2 * cosW0
    b2 = 1 - alpha * A
    a0 = 1 + alpha / A
    a1 = -2 * cosW0
    a2 = 1 - alpha / A
  }

  const invA0 = 1 / a0
  filter.b0 = b0 * invA0
  filter.b1 = b1 * invA0
  filter.b2 = b2 * invA0
  filter.a1 = a1 * invA0
  filter.a2 = a2 * invA0
  filter.active = true
  return true
}

function softLimit(x) {
  if (!Number.isFinite(x)) return 0
  const ax = Math.abs(x)
  if (ax <= LIMITER_KNEE) return x
  const limited = LIMITER_KNEE + LIMITER_HEADROOM * Math.tanh((ax - LIMITER_KNEE) / LIMITER_HEADROOM)
  return x < 0 ? -limited : limited
}

function processStereoBlock(inputData, outputData, frames, filters, widthRatio, limiterEnabled, activeFilters) {
  activeFilters.length = 0
  for (let i = 0; i < filters.length; i++) {
    if (filters[i].active) activeFilters.push(filters[i])
  }
  const activeCount = activeFilters.length
  const applyWidth = Math.abs(widthRatio - 1) >= EPS

  for (let i = 0; i < frames; i++) {
    const idx = i * 2
    let l = inputData[idx]
    let r = inputData[idx + 1]

    for (let f = 0; f < activeCount; f++) {
      const flt = activeFilters[f]
      const { b0, b1, b2, a1, a2 } = flt

      const yL = b0 * l + flt.z1L
      flt.z1L = b1 * l - a1 * yL + flt.z2L
      flt.z2L = b2 * l - a2 * yL
      l = yL

      const yR = b0 * r + flt.z1R
      flt.z1R = b1 * r - a1 * yR + flt.z2R
      flt.z2R = b2 * r - a2 * yR
      r = yR
    }

    if (applyWidth) {
      const mid = 0.5 * (l + r)
      const side = 0.5 * (l - r) * widthRatio
      l = mid + side
      r = mid - side
    }

    if (limiterEnabled) {
      l = softLimit(l)
      r = softLimit(r)
    }

    outputData[idx] = l
    outputData[idx + 1] = r
  }
}

export function createEqualizerProcessor(initialDefaults = DEFAULT_SETTINGS) {
  const defaults = normalizeSettings(initialDefaults)
  // 10 peaking filters + 1 low-shelf bass boost filter at 85 Hz
  const filters = [
    ...EQ_FREQUENCIES.map((freq) => createBiquad(freq, 'peaking')),
    createBiquad(BASS_FREQ, 'lowshelf'),
  ]
  const fadeScratch = new Float32Array(CROSSFADE_MAX * 2)
  const bandGains = new Float32Array(10)
  const activeFilters = []

  let lastSampleRate = 0
  let nextExpectedFrame = null
  let wasBypassed = true
  let currentWidthRatio = 1
  let currentLimiter = defaults.limiter

  function resetStates() {
    for (let i = 0; i < filters.length; i++) {
      const f = filters[i]
      f.z1L = 0
      f.z2L = 0
      f.z1R = 0
      f.z2R = 0
    }
  }

  function applyTargets(sampleRate, bandGains, bassDb, widthRatio, limiterEnabled) {
    let changed = false
    for (let i = 0; i < 10; i++) {
      if (updateBiquad(filters[i], sampleRate, bandGains[i])) changed = true
    }
    if (updateBiquad(filters[10], sampleRate, bassDb)) changed = true
    if (Math.abs(currentWidthRatio - widthRatio) > EPS) {
      currentWidthRatio = widthRatio
      changed = true
    }
    if (currentLimiter !== limiterEnabled) {
      currentLimiter = limiterEnabled
      changed = true
    }
    return changed
  }

  function targetsDiffer(sampleRate, bandGains, bassDb, widthRatio, limiterEnabled) {
    for (let i = 0; i < 10; i++) {
      if (filters[i].sampleRate !== sampleRate || Math.abs(filters[i].gainDb - bandGains[i]) > EPS) return true
    }
    if (filters[10].sampleRate !== sampleRate || Math.abs(filters[10].gainDb - bassDb) > EPS) return true
    if (Math.abs(currentWidthRatio - widthRatio) > EPS) return true
    if (currentLimiter !== limiterEnabled) return true
    return false
  }

  return {
    reset() {
      resetStates()
      nextExpectedFrame = null
      wasBypassed = true
    },

    process(input, parameters = {}) {
      const { data: inputData, frames, sampleRate, channels, timestamp } = input
      if (channels !== 2 || inputData.length !== frames * 2) {
        throw Error('INVALID_STEREO_AUDIO')
      }

      const startFrame = Math.round(timestamp * sampleRate)
      const discontinuous =
        nextExpectedFrame === null ||
        lastSampleRate !== sampleRate ||
        Math.abs(startFrame - nextExpectedFrame) > 2

      lastSampleRate = sampleRate
      nextExpectedFrame = startFrame + frames

      const enabled = parameters[12] !== undefined ? Number(parameters[12]) >= 0.5 : true
      const limiterEnabled = parameters[13] !== undefined ? Number(parameters[13]) >= 0.5 : defaults.limiter
      const bassBoost = parameters[10] !== undefined ? clamp(parameters[10], 0, 100, defaults.bassBoost) : defaults.bassBoost
      const stereoWidth = parameters[11] !== undefined ? clamp(parameters[11], 0, 200, defaults.stereoWidth) : defaults.stereoWidth
      const widthRatio = stereoWidth / 100

      let allBandsFlat = true
      for (let i = 0; i < 10; i++) {
        const g = parameters[i] !== undefined ? clamp(parameters[i], -12, 12, defaults.bands[i]) : defaults.bands[i]
        bandGains[i] = g
        if (Math.abs(g) >= EPS) allBandsFlat = false
      }
      const bassDb = (bassBoost / 100) * BASS_MAX_DB

      const isBypassed = !enabled || (allBandsFlat && bassBoost < EPS && Math.abs(stereoWidth - 100) < EPS)

      if (frames === 0) {
        if (discontinuous) resetStates()
        wasBypassed = isBypassed
        return [input]
      }

      // Case 1: Bypassed (disabled or completely neutral/flat)
      if (isBypassed) {
        if (wasBypassed || discontinuous) {
          resetStates()
          applyTargets(sampleRate, bandGains, bassDb, widthRatio, limiterEnabled)
          wasBypassed = true
          return [input]
        }

        // Contiguous wet -> dry click-free crossfade, then enter zero-cost bypass
        const fadeFrames = Math.min(CROSSFADE_MAX, frames)
        const outData = new Float32Array(inputData)
        processStereoBlock(inputData, fadeScratch, fadeFrames, filters, currentWidthRatio, currentLimiter, activeFilters)
        for (let i = 0; i < fadeFrames; i++) {
          const t = (i + 1) / (fadeFrames + 1)
          const inv = 1 - t
          const idx = i * 2
          outData[idx] = fadeScratch[idx] * inv + inputData[idx] * t
          outData[idx + 1] = fadeScratch[idx + 1] * inv + inputData[idx + 1] * t
        }
        resetStates()
        applyTargets(sampleRate, bandGains, bassDb, widthRatio, limiterEnabled)
        wasBypassed = true
        return [{ ...input, data: outData }]
      }

      const outData = new Float32Array(inputData.length)

      // Case 2: Discontinuity (first block, seek, or sampleRate change) -> reset filter registers cleanly
      if (discontinuous) {
        resetStates()
        applyTargets(sampleRate, bandGains, bassDb, widthRatio, limiterEnabled)
        processStereoBlock(inputData, outData, frames, filters, currentWidthRatio, currentLimiter, activeFilters)
        wasBypassed = false
        return [{ ...input, data: outData }]
      }

      // Case 3: Contiguous transition dry -> wet -> crossfade dry to wet over 64 samples
      if (wasBypassed) {
        resetStates()
        applyTargets(sampleRate, bandGains, bassDb, widthRatio, limiterEnabled)
        processStereoBlock(inputData, outData, frames, filters, currentWidthRatio, currentLimiter, activeFilters)
        const fadeFrames = Math.min(CROSSFADE_MAX, frames)
        for (let i = 0; i < fadeFrames; i++) {
          const t = (i + 1) / (fadeFrames + 1)
          const inv = 1 - t
          const idx = i * 2
          outData[idx] = inputData[idx] * inv + outData[idx] * t
          outData[idx + 1] = inputData[idx + 1] * inv + outData[idx + 1] * t
        }
        wasBypassed = false
        return [{ ...input, data: outData }]
      }

      // Case 4: Contiguous active -> active with parameter change -> 64-sample old-wet to new-wet crossfade
      if (targetsDiffer(sampleRate, bandGains, bassDb, widthRatio, limiterEnabled)) {
        const fadeFrames = Math.min(CROSSFADE_MAX, frames)
        const oldFilters = filters.map(cloneBiquad)
        const oldWidth = currentWidthRatio
        const oldLimiter = currentLimiter
        processStereoBlock(inputData, fadeScratch, fadeFrames, oldFilters, oldWidth, oldLimiter, activeFilters)

        applyTargets(sampleRate, bandGains, bassDb, widthRatio, limiterEnabled)
        processStereoBlock(inputData, outData, frames, filters, currentWidthRatio, currentLimiter, activeFilters)

        for (let i = 0; i < fadeFrames; i++) {
          const t = (i + 1) / (fadeFrames + 1)
          const inv = 1 - t
          const idx = i * 2
          outData[idx] = fadeScratch[idx] * inv + outData[idx] * t
          outData[idx + 1] = fadeScratch[idx + 1] * inv + outData[idx + 1] * t
        }
        return [{ ...input, data: outData }]
      }

      // Case 5: Steady-state contiguous processing (zero coefficient recomputation, zero crossfade overhead)
      processStereoBlock(inputData, outData, frames, filters, currentWidthRatio, currentLimiter, activeFilters)
      return [{ ...input, data: outData }]
    },
  }
}
