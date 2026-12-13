export const PARAM_ENABLED = 0
export const PARAM_COMPRESSION = 1
export const PARAM_CROSSFEED = 2
export const PARAM_VOCAL_CLARITY = 3
export const PARAM_LIMITER = 4
export const PARAM_PRESET = 5

export const PRESET_ORDER = ['bypass', 'night', 'headphone', 'clarity']

export const DYNAMICS_PRESETS = [
  { id: 'bypass', label: '直通', compression: 0, crossfeed: 0, vocalClarity: 0 },
  { id: 'night', label: '深夜听歌', compression: 70, crossfeed: 35, vocalClarity: 20 },
  { id: 'headphone', label: '耳机护耳', compression: 20, crossfeed: 80, vocalClarity: 10 },
  { id: 'clarity', label: '清晰人声', compression: 45, crossfeed: 20, vocalClarity: 75 },
]

export const PRESETS = Object.fromEntries(
  DYNAMICS_PRESETS.map(({ id, compression, crossfeed, vocalClarity }) => [
    id,
    { compression, crossfeed, vocalClarity },
  ]),
)

const PRESET_TO_INDEX = {
  bypass: 0,
  night: 1,
  headphone: 2,
  clarity: 3,
  custom: 4,
}

const INDEX_TO_PRESET = ['bypass', 'night', 'headphone', 'clarity', 'custom']

export const DEFAULT_SETTINGS = {
  enabled: true,
  preset: 'night',
  compression: 70,
  crossfeed: 35,
  vocalClarity: 20,
  limiter: true,
}

const ITD_RING_LEN = 64 // power of 2; covers 250us up to 192 kHz (48 samples)
const ITD_RING_MASK = ITD_RING_LEN - 1
const ITD_SECONDS = 0.00025 // 250 us interaural time delay
const BS2B_FC_HZ = 700
const BS2B_MAX_FEED = Math.pow(10, -4.5 / 20) // -4.5 dB canonical BS2B crossfeed
const CLARITY_FREQ_HZ = 3000
const CLARITY_Q = 0.9
const CLARITY_MAX_DB = 4.0
const DRC_ATTACK_S = 0.008
const DRC_RELEASE_S = 0.18
const DRC_KNEE_DB = 6.0
const DRC_HALF_KNEE_DB = DRC_KNEE_DB * 0.5
const CROSSFADE_FRAMES = 64
const DENORMAL_THRESHOLD = 1e-18
const LIMIT_KNEE = Math.pow(10, -1 / 20) // -1 dBFS (~0.89125)
const LIMIT_HEADROOM = 1 - LIMIT_KNEE
const LN_TO_DB = 20 / Math.LN10
const DB_TO_LN = Math.LN10 / 20

function clamp(value, min, max, fallback) {
  const n = Number(value)
  if (!Number.isFinite(n)) return fallback
  return Math.max(min, Math.min(max, n))
}

export function detectPreset(values) {
  for (const id of PRESET_ORDER) {
    const p = PRESETS[id]
    if (
      Math.abs(values.compression - p.compression) < 1e-6 &&
      Math.abs(values.crossfeed - p.crossfeed) < 1e-6 &&
      Math.abs(values.vocalClarity - p.vocalClarity) < 1e-6
    ) {
      return id
    }
  }
  return 'custom'
}

export function normalizeSettings(patch = {}, base = DEFAULT_SETTINGS) {
  const baseClarity = base?.vocalClarity !== undefined ? base.vocalClarity : base?.clarity
  const safeBase = {
    enabled: base?.enabled !== false,
    preset: typeof base?.preset === 'string' && base.preset in PRESET_TO_INDEX ? base.preset : DEFAULT_SETTINGS.preset,
    compression: Math.round(clamp(base?.compression, 0, 100, DEFAULT_SETTINGS.compression)),
    crossfeed: Math.round(clamp(base?.crossfeed, 0, 100, DEFAULT_SETTINGS.crossfeed)),
    vocalClarity: Math.round(clamp(baseClarity, 0, 100, DEFAULT_SETTINGS.vocalClarity)),
    limiter: base?.limiter !== false,
  }

  const input = patch && typeof patch === 'object' ? patch : {}
  const enabled = input.enabled !== undefined ? Boolean(input.enabled) : safeBase.enabled
  const limiter = input.limiter !== undefined ? Boolean(input.limiter) : safeBase.limiter

  const hasPreset = typeof input.preset === 'string' && input.preset in PRESETS
  const presetSeed = hasPreset ? PRESETS[input.preset] : safeBase

  const rawClarity = input.vocalClarity !== undefined ? input.vocalClarity : input.clarity

  const compression = Math.round(
    clamp(input.compression !== undefined ? input.compression : presetSeed.compression, 0, 100, presetSeed.compression),
  )
  const crossfeed = Math.round(
    clamp(input.crossfeed !== undefined ? input.crossfeed : presetSeed.crossfeed, 0, 100, presetSeed.crossfeed),
  )
  const vocalClarity = Math.round(
    clamp(rawClarity !== undefined ? rawClarity : presetSeed.vocalClarity, 0, 100, presetSeed.vocalClarity),
  )

  const preset = detectPreset({ compression, crossfeed, vocalClarity })

  return {
    enabled,
    preset,
    compression,
    crossfeed,
    vocalClarity,
    limiter,
  }
}

export function settingsToParameters(settings, active) {
  const s = normalizeSettings(settings, DEFAULT_SETTINGS)
  const isEnabled = active !== undefined ? Boolean(active) : s.enabled
  return {
    [PARAM_ENABLED]: isEnabled ? 1 : 0,
    [PARAM_COMPRESSION]: s.compression,
    [PARAM_CROSSFEED]: s.crossfeed,
    [PARAM_VOCAL_CLARITY]: s.vocalClarity,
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
      compression: p[PARAM_COMPRESSION] !== undefined ? Number(p[PARAM_COMPRESSION]) : base.compression,
      crossfeed: p[PARAM_CROSSFEED] !== undefined ? Number(p[PARAM_CROSSFEED]) : base.crossfeed,
      vocalClarity: p[PARAM_VOCAL_CLARITY] !== undefined ? Number(p[PARAM_VOCAL_CLARITY]) : base.vocalClarity,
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

function computeClarityBiquad(vocalClarity, sampleRate) {
  const gainDb = (clamp(vocalClarity, 0, 100, 0) / 100) * CLARITY_MAX_DB
  if (gainDb <= 1e-4) {
    return { b0: 1, b1: 0, b2: 0, a1: 0, a2: 0 }
  }
  const f0 = Math.min(CLARITY_FREQ_HZ, sampleRate * 0.45)
  const A = Math.pow(10, gainDb / 40)
  const w0 = (2 * Math.PI * f0) / sampleRate
  const cosW0 = Math.cos(w0)
  const sinW0 = Math.sin(w0)
  const alpha = sinW0 / (2 * CLARITY_Q)
  const a0 = 1 + alpha / A
  return {
    b0: (1 + alpha * A) / a0,
    b1: (-2 * cosW0) / a0,
    b2: (1 - alpha * A) / a0,
    a1: (-2 * cosW0) / a0,
    a2: (1 - alpha / A) / a0,
  }
}

export function createDynamicsProcessor(initialDefaults = DEFAULT_SETTINGS) {
  const defaults = normalizeSettings(initialDefaults, DEFAULT_SETTINGS)
  let sampleRate = 48000
  let alphaAtk = Math.exp(-1 / (DRC_ATTACK_S * sampleRate))
  let alphaRel = Math.exp(-1 / (DRC_RELEASE_S * sampleRate))
  let itdSamples = Math.max(1, Math.min(ITD_RING_LEN - 2, Math.round(ITD_SECONDS * sampleRate)))
  let lpCoeff = 1 - Math.exp((-2 * Math.PI * BS2B_FC_HZ) / sampleRate)

  const itdBufL = new Float32Array(ITD_RING_LEN)
  const itdBufR = new Float32Array(ITD_RING_LEN)
  let itdWriteIdx = 0

  let env = 0
  let lpL = 0
  let lpR = 0
  let z1L = 0
  let z2L = 0
  let z1R = 0
  let z2R = 0

  let cachedClarityVal = -1
  let cachedClaritySr = 0
  let b0 = 1, b1 = 0, b2 = 0, a1 = 0, a2 = 0

  let nextExpectedFrame = null
  let wasWet = false
  let prevWasDry = false
  let lastSettings = defaults

  function clearInternalState() {
    itdBufL.fill(0)
    itdBufR.fill(0)
    itdWriteIdx = 0
    env = 0
    lpL = 0
    lpR = 0
    z1L = 0
    z2L = 0
    z1R = 0
    z2R = 0
  }

  function reset() {
    clearInternalState()
    nextExpectedFrame = null
    wasWet = false
    prevWasDry = false
  }

  function ensureSampleRate(srRaw) {
    const sr = clamp(srRaw, 8000, 192000, 48000)
    if (sr !== sampleRate) {
      sampleRate = sr
      alphaAtk = Math.exp(-1 / (DRC_ATTACK_S * sampleRate))
      alphaRel = Math.exp(-1 / (DRC_RELEASE_S * sampleRate))
      itdSamples = Math.max(1, Math.min(ITD_RING_LEN - 2, Math.round(ITD_SECONDS * sampleRate)))
      lpCoeff = 1 - Math.exp((-2 * Math.PI * BS2B_FC_HZ) / sampleRate)
      cachedClaritySr = 0
      reset()
    }
  }

  function ensureClarityCoeffs(vocalClarity) {
    if (vocalClarity !== cachedClarityVal || sampleRate !== cachedClaritySr) {
      const c = computeClarityBiquad(vocalClarity, sampleRate)
      b0 = c.b0
      b1 = c.b1
      b2 = c.b2
      a1 = c.a1
      a2 = c.a2
      cachedClarityVal = vocalClarity
      cachedClaritySr = sampleRate
    }
  }

  function runCoreBlock(src, dst, frames, channels, settings, fadeMode, fadeFrames) {
    const useDrc = settings.compression > 0
    const useCrossfeed = settings.crossfeed > 0 && channels === 2
    const useClarity = settings.vocalClarity > 0
    const useLimiter = settings.limiter !== false

    let threshold = -10
    let invRatioMinus1 = 0
    let kneeFactor = 0
    let makeupDb = 0
    let makeupLin = 1
    if (useDrc) {
      const c = settings.compression / 100
      threshold = -10 - 18 * c
      const ratio = 1 + 4.5 * c
      invRatioMinus1 = 1 / ratio - 1
      kneeFactor = invRatioMinus1 / (2 * DRC_KNEE_DB)
      makeupDb = Math.min(10, -threshold * (1 - 1 / ratio) * 0.42)
      makeupLin = Math.exp(makeupDb * DB_TO_LN)
    }

    const feedGain = useCrossfeed ? (settings.crossfeed / 100) * BS2B_MAX_FEED : 0
    const xfNorm = useCrossfeed ? 1 / (1 + feedGain) : 1

    if (useClarity) {
      ensureClarityCoeffs(settings.vocalClarity)
    }

    const atk = alphaAtk
    const rel = alphaRel
    const lpC = lpCoeff
    const itdD = itdSamples
    const cb0 = b0, cb1 = b1, cb2 = b2, ca1 = a1, ca2 = a2

    let rEnv = env
    let rItdW = itdWriteIdx
    let rLpL = lpL
    let rLpR = lpR
    let rZ1L = z1L
    let rZ2L = z2L
    let rZ1R = z1R
    let rZ2R = z2R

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

      let l = inL
      let r = inR

      // Stage 1: Stereo-Linked Soft-Knee Night Mode DRC
      if (useDrc) {
        const absL = l < 0 ? -l : l
        const absR = r < 0 ? -r : r
        const det = absL > absR ? absL : absR
        rEnv = det > rEnv ? det + atk * (rEnv - det) : det + rel * (rEnv - det)
        if (rEnv < DENORMAL_THRESHOLD) rEnv = 0

        const xDb = Math.log(rEnv + 1e-12) * LN_TO_DB
        const delta = xDb - threshold
        let gain
        if (delta <= -DRC_HALF_KNEE_DB) {
          gain = makeupLin
        } else {
          let grDb
          if (delta < DRC_HALF_KNEE_DB) {
            const u = delta + DRC_HALF_KNEE_DB
            grDb = kneeFactor * u * u
          } else {
            grDb = invRatioMinus1 * delta
          }
          gain = Math.exp((grDb + makeupDb) * DB_TO_LN)
        }
        l *= gain
        r *= gain
      }

      // Stage 2: Canonical Bauer BS2B Headphone Crossfeed (250us ITD + 700Hz LPF + -4.5dB + unity norm)
      if (useCrossfeed) {
        itdBufL[rItdW] = l
        itdBufR[rItdW] = r
        const rIdx = (rItdW - itdD) & ITD_RING_MASK
        const delL = itdBufL[rIdx]
        const delR = itdBufR[rIdx]
        rItdW = (rItdW + 1) & ITD_RING_MASK

        rLpL += lpC * (delL - rLpL)
        if (rLpL > -DENORMAL_THRESHOLD && rLpL < DENORMAL_THRESHOLD) rLpL = 0
        rLpR += lpC * (delR - rLpR)
        if (rLpR > -DENORMAL_THRESHOLD && rLpR < DENORMAL_THRESHOLD) rLpR = 0

        const nextL = (l + rLpR * feedGain) * xfNorm
        const nextR = (r + rLpL * feedGain) * xfNorm
        l = nextL
        r = nextR
      }

      // Stage 3: 3 kHz Vocal Clarity Presence Bell (DF-II Transposed)
      if (useClarity) {
        const yL = cb0 * l + rZ1L
        let nz1L = cb1 * l - ca1 * yL + rZ2L
        let nz2L = cb2 * l - ca2 * yL
        if (nz1L > -DENORMAL_THRESHOLD && nz1L < DENORMAL_THRESHOLD) nz1L = 0
        if (nz2L > -DENORMAL_THRESHOLD && nz2L < DENORMAL_THRESHOLD) nz2L = 0
        rZ1L = nz1L
        rZ2L = nz2L
        l = yL

        const yR = cb0 * r + rZ1R
        let nz1R = cb1 * r - ca1 * yR + rZ2R
        let nz2R = cb2 * r - ca2 * yR
        if (nz1R > -DENORMAL_THRESHOLD && nz1R < DENORMAL_THRESHOLD) nz1R = 0
        if (nz2R > -DENORMAL_THRESHOLD && nz2R < DENORMAL_THRESHOLD) nz2R = 0
        rZ1R = nz1R
        rZ2R = nz2R
        r = yR
      }

      // Stage 4: C1 Soft Safety Limiter (-1 dBFS knee)
      if (useLimiter) {
        l = softLimit(l)
        r = softLimit(r)
      }

      if (fadeMode === 1 && n < fadeFrames) {
        const t = n * invFade
        l = inL * (1 - t) + l * t
        r = inR * (1 - t) + r * t
      } else if (fadeMode === 2 && n < fadeFrames) {
        const t = n * invFade
        l = l * (1 - t) + inL * t
        r = r * (1 - t) + inR * t
      }

      if (channels === 2) {
        const idx2 = n << 1
        dst[idx2] = l
        dst[idx2 + 1] = r
      } else {
        dst[n] = l
      }
    }

    env = rEnv
    itdWriteIdx = rItdW
    lpL = rLpL
    lpR = rLpR
    z1L = rZ1L
    z2L = rZ2L
    z1R = rZ1R
    z2R = rZ2R
  }

  function process(input, parameters = {}) {
    const sr = input.sampleRate || 48000
    const channels = input.channels || 2
    const frames = input.frames ?? (input.data.length / channels)
    ensureSampleRate(sr)

    const startFrame = Number.isFinite(input.timestamp) ? Math.round(input.timestamp * sampleRate) : null
    const isContiguous =
      startFrame !== null &&
      nextExpectedFrame !== null &&
      Math.abs(startFrame - nextExpectedFrame) <= 2

    if (startFrame !== null && nextExpectedFrame !== null && !isContiguous) {
      reset()
    }

    const active = parametersToSettings(parameters, defaults)
    const shouldBypass =
      !active.enabled ||
      active.preset === 'bypass' ||
      (active.compression <= 0 && active.crossfeed <= 0 && active.vocalClarity <= 0)

    if (shouldBypass) {
      if (wasWet && isContiguous && frames > 0) {
        const dst = new Float32Array(input.data.length)
        const fadeFrames = Math.min(CROSSFADE_FRAMES, frames)
        runCoreBlock(input.data, dst, frames, channels, lastSettings, 2, fadeFrames)
        clearInternalState()
        wasWet = false
        prevWasDry = true
        nextExpectedFrame = startFrame !== null ? startFrame + frames : null
        return [{ ...input, data: dst }]
      }
      if (wasWet) {
        clearInternalState()
      }
      wasWet = false
      prevWasDry = true
      nextExpectedFrame = startFrame !== null ? startFrame + frames : null
      return [input]
    }

    const enteringFromDry = !wasWet && prevWasDry && isContiguous
    const fadeFrames = Math.min(CROSSFADE_FRAMES, frames)
    const dst = new Float32Array(input.data.length)
    runCoreBlock(input.data, dst, frames, channels, active, enteringFromDry ? 1 : 0, fadeFrames)

    wasWet = true
    prevWasDry = false
    lastSettings = active
    nextExpectedFrame = startFrame !== null ? startFrame + frames : null
    return [{ ...input, data: dst }]
  }

  return { process, reset }
}
