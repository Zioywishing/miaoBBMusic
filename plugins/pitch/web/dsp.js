export const DEFAULT_SETTINGS = Object.freeze({
  semitones: 0,
  cents: 0,
  leveling: false,
  targetLufs: -16,
  limiter: true,
})

export const TARGET_LUFS_OPTIONS = Object.freeze([
  { value: -14, label: '-14 LUFS（响亮）' },
  { value: -16, label: '-16 LUFS（标准）' },
  { value: -18, label: '-18 LUFS（柔和）' },
])

const WINDOW_SIZE = 2048
const HALF_WINDOW = 1024
const MAX_LAG = 256
const LOOKAHEAD = 2368 // >= 0.5 * 2048 * 2^(12.5/12) + 256 + 2
const RING_SIZE = 16384
const RING_MASK = RING_SIZE - 1
const OLA_SIZE = 16384
const OLA_MASK = OLA_SIZE - 1

const CROSSFADE_MAX = 64
const EPS = 1e-4

// Loudness leveler constants
const HPF_FREQ = 80
const HPF_Q = Math.SQRT1_2
const GATE_RMS = 0.004 // -48 dBFS
const GATE_POWER = GATE_RMS * GATE_RMS
const TAU_RMS = 0.28
const TAU_ATTACK = 0.14
const TAU_RELEASE = 0.45
const MIN_LEVEL_GAIN = Math.pow(10, -14 / 20) // -14 dB
const MAX_LEVEL_GAIN = Math.pow(10, 14 / 20) // +14 dB

// -1 dBFS C1-continuous soft limiter
const LIMITER_KNEE = 0.8912509381337456 // 10^(-1/20)
const LIMITER_HEADROOM = 1 - LIMITER_KNEE

function clamp(value, min, max, fallback) {
  const n = Number(value)
  if (!Number.isFinite(n)) return fallback
  return Math.max(min, Math.min(max, n))
}

function roundStep(value, step) {
  return Math.round(value / step) * step
}

export function normalizeSettings(input = {}, base = DEFAULT_SETTINGS) {
  const safeBase = base && typeof base === 'object' ? base : DEFAULT_SETTINGS
  const src = input && typeof input === 'object' ? input : {}

  const semitones = Math.round(clamp(src.semitones, -12, 12, safeBase.semitones ?? 0))
  const cents = Math.round(
    roundStep(clamp(src.cents, -50, 50, safeBase.cents ?? 0), 5),
  )
  const leveling = src.leveling !== undefined
    ? Boolean(src.leveling)
    : Boolean(safeBase.leveling ?? DEFAULT_SETTINGS.leveling)
  const targetLufs = Math.round(clamp(src.targetLufs, -20, -12, safeBase.targetLufs ?? DEFAULT_SETTINGS.targetLufs))
  const limiter = src.limiter !== undefined
    ? Boolean(src.limiter)
    : Boolean(safeBase.limiter ?? DEFAULT_SETTINGS.limiter)

  return {
    semitones,
    cents,
    leveling,
    targetLufs,
    limiter,
  }
}

/**
 * Numeric parameter slot layout (Record<number, number>):
 *   0: semitones (-12..+12)
 *   1: cents (-50..+50)
 *   2: leveling enabled (0 | 1)
 *   3: target loudness LUFS (-20..-12)
 *   4: active gate (1 active, 0 bypass)
 *   5: safety soft limiter (1 on, 0 off)
 */
export function settingsToParameters(settings, enabled = true) {
  const normalized = normalizeSettings(settings)
  return {
    0: normalized.semitones,
    1: normalized.cents,
    2: normalized.leveling ? 1 : 0,
    3: normalized.targetLufs,
    4: enabled ? 1 : 0,
    5: normalized.limiter ? 1 : 0,
  }
}

export function parametersToSettings(parameters = {}, base = DEFAULT_SETTINGS) {
  if (!parameters || typeof parameters !== 'object') return normalizeSettings(base)
  return normalizeSettings(
    {
      semitones: parameters[0] !== undefined ? Number(parameters[0]) : undefined,
      cents: parameters[1] !== undefined ? Number(parameters[1]) : undefined,
      leveling: parameters[2] !== undefined ? Number(parameters[2]) >= 0.5 : undefined,
      targetLufs: parameters[3] !== undefined ? Number(parameters[3]) : undefined,
      limiter: parameters[5] !== undefined ? Number(parameters[5]) >= 0.5 : undefined,
    },
    base,
  )
}

function softLimit(x) {
  if (!Number.isFinite(x)) return 0
  const ax = Math.abs(x)
  if (ax <= LIMITER_KNEE) return x
  const limited = LIMITER_KNEE + LIMITER_HEADROOM * Math.tanh((ax - LIMITER_KNEE) / LIMITER_HEADROOM)
  return x < 0 ? -limited : limited
}

function createHannWindow(size) {
  const win = new Float32Array(size)
  const scale = (2 * Math.PI) / size
  for (let i = 0; i < size; i++) {
    win[i] = 0.5 - 0.5 * Math.cos(scale * i)
  }
  return win
}

// Precomputed 50% COLA Hann window (hann[i] + hann[i + 1024] === 1.0)
const HANN = createHannWindow(WINDOW_SIZE)

function hermite(y0, y1, y2, y3, t) {
  const c0 = y1
  const c1 = 0.5 * (y2 - y0)
  const c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3
  const c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2)
  return ((c3 * t + c2) * t + c1) * t + c0
}

function readRingSafe(ring, index, writePos) {
  if (index < 0 || index >= writePos) return 0
  return ring[index & RING_MASK]
}

function readRingHermite(ring, pos, writePos) {
  const i1 = Math.floor(pos)
  const frac = pos - i1
  if (i1 >= 1 && i1 + 2 < writePos) {
    const y0 = ring[(i1 - 1) & RING_MASK]
    const y1 = ring[i1 & RING_MASK]
    const y2 = ring[(i1 + 1) & RING_MASK]
    const y3 = ring[(i1 + 2) & RING_MASK]
    return hermite(y0, y1, y2, y3, frac)
  }
  const y0 = readRingSafe(ring, i1 - 1, writePos)
  const y1 = readRingSafe(ring, i1, writePos)
  const y2 = readRingSafe(ring, i1 + 1, writePos)
  const y3 = readRingSafe(ring, i1 + 2, writePos)
  return hermite(y0, y1, y2, y3, frac)
}

function readRingLinear(ring, pos, writePos) {
  const i0 = Math.floor(pos)
  const frac = pos - i0
  if (i0 >= 0 && i0 + 1 < writePos) {
    const a = ring[i0 & RING_MASK]
    const b = ring[(i0 + 1) & RING_MASK]
    return a + (b - a) * frac
  }
  const a = readRingSafe(ring, i0, writePos)
  const b = readRingSafe(ring, i0 + 1, writePos)
  return a + (b - a) * frac
}

function computeHpfCoeffs(sampleRate) {
  const f0 = Math.min(HPF_FREQ, sampleRate * 0.45)
  const w0 = (2 * Math.PI * f0) / sampleRate
  const cosW0 = Math.cos(w0)
  const sinW0 = Math.sin(w0)
  const alpha = sinW0 / (2 * HPF_Q)
  const a0 = 1 + alpha
  const invA0 = 1 / a0
  return {
    b0: ((1 + cosW0) * 0.5) * invA0,
    b1: -(1 + cosW0) * invA0,
    b2: ((1 + cosW0) * 0.5) * invA0,
    a1: (-2 * cosW0) * invA0,
    a2: (1 - alpha) * invA0,
  }
}

export function createPitchProcessor(initialDefaults = DEFAULT_SETTINGS) {
  const defaults = normalizeSettings(initialDefaults)

  // Pre-allocated zero-GC DSP scratch buffers
  const ringL = new Float32Array(RING_SIZE)
  const ringR = new Float32Array(RING_SIZE)
  const ringMono = new Float32Array(RING_SIZE)
  const olaL = new Float32Array(OLA_SIZE)
  const olaR = new Float32Array(OLA_SIZE)
  const prevRefMono = new Float32Array(HALF_WINDOW)
  const fadeScratch = new Float32Array(CROSSFADE_MAX * 2)

  // WSOLA state
  let writePos = 0
  let nextNomInput = 0
  let olaWritePos = 0
  let olaReadPos = -(LOOKAHEAD + HALF_WINDOW)
  let hasPrevRef = false

  // Loudness leveler + 80Hz HPF sidechain state
  let hpfB0 = 1
  let hpfB1 = 0
  let hpfB2 = 0
  let hpfA1 = 0
  let hpfA2 = 0
  let hpfZ1L = 0
  let hpfZ2L = 0
  let hpfZ1R = 0
  let hpfZ2R = 0
  let alphaRms = 0
  let alphaAttack = 0
  let alphaRelease = 0
  let hasEnergySeed = false
  let emaPower = 0.025
  let currentGain = 1

  // Stream tracking state
  let lastSampleRate = 0
  let nextExpectedFrame = null
  let wasBypassed = true
  let wasPitchActive = false

  function updateSampleRateConstants(sampleRate) {
    const coeffs = computeHpfCoeffs(sampleRate)
    hpfB0 = coeffs.b0
    hpfB1 = coeffs.b1
    hpfB2 = coeffs.b2
    hpfA1 = coeffs.a1
    hpfA2 = coeffs.a2
    alphaRms = 1 - Math.exp(-1 / (TAU_RMS * sampleRate))
    alphaAttack = 1 - Math.exp(-1 / (TAU_ATTACK * sampleRate))
    alphaRelease = 1 - Math.exp(-1 / (TAU_RELEASE * sampleRate))
  }

  function resetWsola() {
    ringL.fill(0)
    ringR.fill(0)
    ringMono.fill(0)
    olaL.fill(0)
    olaR.fill(0)
    prevRefMono.fill(0)
    writePos = 0
    nextNomInput = 0
    olaWritePos = 0
    olaReadPos = -(LOOKAHEAD + HALF_WINDOW)
    hasPrevRef = false
  }

  function resetLoudness(targetLufs = defaults.targetLufs) {
    hpfZ1L = 0
    hpfZ2L = 0
    hpfZ1R = 0
    hpfZ2R = 0
    const targetRms = Math.pow(10, targetLufs / 20)
    emaPower = targetRms * targetRms
    hasEnergySeed = false
    currentGain = 1
  }

  function resetAll(targetLufs = defaults.targetLufs) {
    resetWsola()
    resetLoudness(targetLufs)
    nextExpectedFrame = null
    wasBypassed = true
    wasPitchActive = false
  }

  function findOptimalLag(nomStart, ratio) {
    if (!hasPrevRef) return 0

    // Check reference energy (64 evenly-spaced taps across 1024 samples)
    let refEnergy = 0
    for (let j = 0; j < HALF_WINDOW; j += 16) {
      const rv = prevRefMono[j]
      refEnergy += rv * rv
    }
    if (refEnergy < 1e-9) return 0

    let bestCoarseLag = 0
    let bestCoarseScore = -Infinity

    // Coarse search: [-MAX_LAG, +MAX_LAG] step 4 (129 candidates x 64 taps)
    for (let lag = -MAX_LAG; lag <= MAX_LAG; lag += 4) {
      const start = nomStart + lag
      let dot = 0
      let candEnergy = 0
      for (let j = 0; j < HALF_WINDOW; j += 16) {
        const c = readRingLinear(ringMono, start + j * ratio, writePos)
        dot += prevRefMono[j] * c
        candEnergy += c * c
      }
      const score = dot / Math.sqrt(candEnergy + 1e-12)
      if (score > bestCoarseScore) {
        bestCoarseScore = score
        bestCoarseLag = lag
      }
    }

    // Fine search: [bestCoarseLag - 3, bestCoarseLag + 3] step 1
    let bestLag = bestCoarseLag
    let bestScore = bestCoarseScore
    const fineMin = Math.max(-MAX_LAG, bestCoarseLag - 3)
    const fineMax = Math.min(MAX_LAG, bestCoarseLag + 3)
    for (let lag = fineMin; lag <= fineMax; lag++) {
      if (lag === bestCoarseLag) continue
      const start = nomStart + lag
      let dot = 0
      let candEnergy = 0
      for (let j = 0; j < HALF_WINDOW; j += 16) {
        const c = readRingLinear(ringMono, start + j * ratio, writePos)
        dot += prevRefMono[j] * c
        candEnergy += c * c
      }
      const score = dot / Math.sqrt(candEnergy + 1e-12)
      if (score > bestScore) {
        bestScore = score
        bestLag = lag
      }
    }

    return bestLag
  }

  function synthesizeGrain(ratio) {
    const halfSpan = 0.5 * WINDOW_SIZE * ratio
    const nomStart = nextNomInput - halfSpan
    const lag = findOptimalLag(nomStart, ratio)
    const start = nomStart + lag
    const baseOla = olaWritePos

    for (let k = 0; k < WINDOW_SIZE; k++) {
      const pos = start + k * ratio
      const sL = readRingHermite(ringL, pos, writePos)
      const sR = readRingHermite(ringR, pos, writePos)
      if (k >= HALF_WINDOW) {
        prevRefMono[k - HALF_WINDOW] = 0.5 * (sL + sR)
      }
      const w = HANN[k]
      const outIdx = (baseOla + k) & OLA_MASK
      olaL[outIdx] += sL * w
      olaR[outIdx] += sR * w
    }

    hasPrevRef = true
    nextNomInput += HALF_WINDOW
    olaWritePos += HALF_WINDOW
  }

  function processWsolaStereo(inputData, outputData, frames, ratio) {
    for (let i = 0; i < frames; i++) {
      const idx = i * 2
      const inL = inputData[idx]
      const inR = inputData[idx + 1]
      const rIdx = writePos & RING_MASK
      ringL[rIdx] = inL
      ringR[rIdx] = inR
      ringMono[rIdx] = 0.5 * (inL + inR)
      writePos++

      while (writePos >= nextNomInput + LOOKAHEAD) {
        synthesizeGrain(ratio)
      }

      if (olaReadPos >= 0) {
        const oIdx = olaReadPos & OLA_MASK
        outputData[idx] = olaL[oIdx]
        outputData[idx + 1] = olaR[oIdx]
        olaL[oIdx] = 0
        olaR[oIdx] = 0
      } else {
        outputData[idx] = 0
        outputData[idx + 1] = 0
      }
      olaReadPos++
    }
  }

  function processLoudnessAndLimiter(srcData, dstData, frames, levelingEnabled, targetRms, limiterEnabled) {
    for (let i = 0; i < frames; i++) {
      const idx = i * 2
      let l = srcData[idx]
      let r = srcData[idx + 1]

      if (levelingEnabled) {
        // 80 Hz Butterworth high-pass measurement sidechain (Direct Form II Transposed)
        const hl = hpfB0 * l + hpfZ1L
        hpfZ1L = hpfB1 * l - hpfA1 * hl + hpfZ2L
        hpfZ2L = hpfB2 * l - hpfA2 * hl

        const hr = hpfB0 * r + hpfZ1R
        hpfZ1R = hpfB1 * r - hpfA1 * hr + hpfZ2R
        hpfZ2R = hpfB2 * r - hpfA2 * hr

        const instPower = 0.5 * (hl * hl + hr * hr)
        if (instPower >= GATE_POWER || (hasEnergySeed && emaPower >= GATE_POWER)) {
          if (!hasEnergySeed) {
            emaPower = instPower
            hasEnergySeed = true
          } else {
            emaPower += alphaRms * (instPower - emaPower)
          }
          if (emaPower >= GATE_POWER) {
            const rms = Math.sqrt(emaPower)
            const rawDesired = targetRms / Math.max(rms, 1e-6)
            const desiredGain = Math.max(MIN_LEVEL_GAIN, Math.min(MAX_LEVEL_GAIN, rawDesired))
            const coeff = desiredGain < currentGain ? alphaAttack : alphaRelease
            currentGain += coeff * (desiredGain - currentGain)
          }
        }

        l *= currentGain
        r *= currentGain
      }

      if (limiterEnabled) {
        l = softLimit(l)
        r = softLimit(r)
      }

      dstData[idx] = l
      dstData[idx + 1] = r
    }
  }

  return {
    reset() {
      resetAll(defaults.targetLufs)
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

      if (lastSampleRate !== sampleRate) {
        updateSampleRateConstants(sampleRate)
      }
      lastSampleRate = sampleRate
      nextExpectedFrame = startFrame + frames

      const semitones = parameters[0] !== undefined
        ? Math.round(clamp(parameters[0], -12, 12, defaults.semitones))
        : defaults.semitones
      const cents = parameters[1] !== undefined
        ? Math.round(clamp(parameters[1], -50, 50, defaults.cents))
        : defaults.cents
      const levelingEnabled = parameters[2] !== undefined
        ? Number(parameters[2]) >= 0.5
        : defaults.leveling
      const targetLufs = parameters[3] !== undefined
        ? clamp(parameters[3], -20, -12, defaults.targetLufs)
        : defaults.targetLufs
      const enabled = parameters[4] !== undefined
        ? Number(parameters[4]) >= 0.5
        : true
      const limiterEnabled = parameters[5] !== undefined
        ? Number(parameters[5]) >= 0.5
        : defaults.limiter

      const totalSemitones = semitones + cents / 100
      const pitchActive = enabled && Math.abs(totalSemitones) >= EPS
      const pitchRatio = pitchActive ? Math.pow(2, totalSemitones / 12) : 1
      const targetRms = Math.pow(10, targetLufs / 20)

      if (frames === 0) {
        if (discontinuous) resetAll(targetLufs)
        wasBypassed = !enabled
        wasPitchActive = pitchActive
        return [input]
      }

      // Determine whether this block is a pure bit-exact passthrough
      let pureBypass = !enabled
      if (!pureBypass && !pitchActive && !levelingEnabled) {
        if (!limiterEnabled) {
          pureBypass = true
        } else {
          // Soft limiter is exact identity for |x| <= LIMITER_KNEE (-1 dBFS)
          let peak = 0
          for (let i = 0; i < inputData.length; i++) {
            const a = Math.abs(inputData[i])
            if (a > peak) peak = a
          }
          if (peak <= LIMITER_KNEE) {
            pureBypass = true
          }
        }
      }

      if (pureBypass) {
        if (wasBypassed || discontinuous) {
          resetAll(targetLufs)
          return [input]
        }

        // Contiguous wet -> dry click-free crossfade, then enter zero-cost bypass
        const fadeFrames = Math.min(CROSSFADE_MAX, frames)
        const out = new Float32Array(inputData)
        if (wasPitchActive) {
          processWsolaStereo(inputData, fadeScratch, fadeFrames, 1)
          processLoudnessAndLimiter(fadeScratch, fadeScratch, fadeFrames, false, targetRms, limiterEnabled)
        } else {
          processLoudnessAndLimiter(inputData, fadeScratch, fadeFrames, false, targetRms, limiterEnabled)
        }
        for (let i = 0; i < fadeFrames; i++) {
          const alpha = (i + 1) / fadeFrames
          const idx = i * 2
          out[idx] = fadeScratch[idx] * (1 - alpha) + inputData[idx] * alpha
          out[idx + 1] = fadeScratch[idx + 1] * (1 - alpha) + inputData[idx + 1] * alpha
        }
        resetWsola()
        resetLoudness(targetLufs)
        wasBypassed = true
        wasPitchActive = false
        return [{ ...input, data: out }]
      }

      if (discontinuous) {
        resetWsola()
        resetLoudness(targetLufs)
      } else if (!pitchActive && wasPitchActive) {
        resetWsola()
      } else if (pitchActive && !wasPitchActive) {
        resetWsola()
      }

      const out = new Float32Array(frames * 2)

      if (pitchActive) {
        processWsolaStereo(inputData, out, frames, pitchRatio)
        if (levelingEnabled || limiterEnabled) {
          processLoudnessAndLimiter(out, out, frames, levelingEnabled, targetRms, limiterEnabled)
        }
      } else {
        processLoudnessAndLimiter(inputData, out, frames, levelingEnabled, targetRms, limiterEnabled)
      }

      // Click-free crossfade when transitioning dry -> wet on a contiguous stream
      if (!discontinuous && wasBypassed) {
        const fadeFrames = Math.min(CROSSFADE_MAX, frames)
        for (let i = 0; i < fadeFrames; i++) {
          const alpha = (i + 1) / fadeFrames
          const idx = i * 2
          out[idx] = inputData[idx] * (1 - alpha) + out[idx] * alpha
          out[idx + 1] = inputData[idx + 1] * (1 - alpha) + out[idx + 1] * alpha
        }
      }

      wasBypassed = false
      wasPitchActive = pitchActive
      return [{ ...input, data: out }]
    },
  }
}
