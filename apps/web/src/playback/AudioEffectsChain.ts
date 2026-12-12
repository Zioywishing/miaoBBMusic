import type { AudioEffectsConfig, AudioEffectsPreset } from '@contracts/player'

export type { AudioEffectsConfig, AudioEffectsPreset }

export type NamedAudioEffectsPreset = Exclude<AudioEffectsPreset, 'custom'>

export interface AudioEffectsPresetDefinition {
  readonly bands: readonly [number, number, number, number, number, number, number, number, number, number]
  readonly bassBoost: number
  readonly stereoWidth: number
  readonly reverb: number
}

export const EQ_FREQUENCIES = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000] as const

export const AUDIO_EFFECT_PRESETS: Readonly<Record<NamedAudioEffectsPreset, AudioEffectsPresetDefinition>> = {
  flat: {
    bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    bassBoost: 0,
    stereoWidth: 100,
    reverb: 0,
  },
  vocal: {
    bands: [-2, -1.5, -1, 0.5, 2, 3.5, 4, 3, 1.5, 0.5],
    bassBoost: 0,
    stereoWidth: 100,
    reverb: 8,
  },
  live: {
    bands: [2.5, 2, 1, 0, -0.5, 0.5, 2, 3, 3.5, 2.5],
    bassBoost: 15,
    stereoWidth: 130,
    reverb: 28,
  },
  pop: {
    bands: [1.5, 2.5, 2, 0.5, -0.5, 0.5, 2, 3, 2.5, 1.5],
    bassBoost: 15,
    stereoWidth: 110,
    reverb: 5,
  },
  rock: {
    bands: [3.5, 3, 1.5, -1, -1.5, 0.5, 2.5, 3.5, 3.5, 2.5],
    bassBoost: 20,
    stereoWidth: 115,
    reverb: 10,
  },
  bass: {
    bands: [6, 5.5, 4, 2, 0, -0.5, 0, 0.5, 1, 0.5],
    bassBoost: 55,
    stereoWidth: 100,
    reverb: 0,
  },
  edm: {
    bands: [5, 4.5, 2.5, -0.5, -2, -0.5, 1.5, 3.5, 4.5, 4],
    bassBoost: 40,
    stereoWidth: 125,
    reverb: 12,
  },
}

export const DEFAULT_AUDIO_EFFECTS: Readonly<AudioEffectsConfig> = Object.freeze({
  enabled: false,
  preset: 'flat',
  bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  bassBoost: 0,
  stereoWidth: 100,
  reverb: 0,
})

const EQ_MIN_DB = -12
const EQ_MAX_DB = 12
const EQ_PEAKING_Q = 1.4
const BASS_BOOST_FREQUENCY_HZ = 85
const BASS_BOOST_MAX_DB = 9
const REVERB_DURATION_SECONDS = 1.1
const REVERB_PRE_DELAY_SECONDS = 0.012
const REVERB_FADE_IN_SECONDS = 0.008
const REVERB_WET_MAX = 0.45
const REVERB_DRY_ATTENUATION = 0.22
const RAMP_TIME_SECONDS = 0.015
const TAIL_SILENCE_RAMP_SECONDS = 0.004
const NEUTRAL_EPSILON = 1e-4

interface CachedStereoIr {
  readonly left: Float32Array
  readonly right: Float32Array
}

const impulseResponseCache = new Map<number, CachedStereoIr>()

function normalizeZero(value: number): number {
  return Object.is(value, -0) || value === 0 ? 0 : value
}

function clampNumber(value: unknown, min: number, max: number, fallback: number): number {
  if (typeof value !== 'number' || !Number.isFinite(value)) return normalizeZero(fallback)
  return normalizeZero(Math.min(max, Math.max(min, value)))
}

function isNamedPreset(value: unknown): value is NamedAudioEffectsPreset {
  return typeof value === 'string' && Object.prototype.hasOwnProperty.call(AUDIO_EFFECT_PRESETS, value)
}

function normalizeBands(raw: unknown, fallback: readonly number[]): number[] {
  const input = Array.isArray(raw) ? raw : undefined
  return EQ_FREQUENCIES.map((_, index) => {
    const fallbackValue = clampNumber(fallback[index], EQ_MIN_DB, EQ_MAX_DB, 0)
    return input ? clampNumber(input[index], EQ_MIN_DB, EQ_MAX_DB, fallbackValue) : fallbackValue
  })
}

function matchesPreset(
  preset: NamedAudioEffectsPreset,
  bands: readonly number[],
  bassBoost: number,
  stereoWidth: number,
  reverb: number,
): boolean {
  const def = AUDIO_EFFECT_PRESETS[preset]
  if (
    Math.abs(bassBoost - def.bassBoost) > NEUTRAL_EPSILON ||
    Math.abs(stereoWidth - def.stereoWidth) > NEUTRAL_EPSILON ||
    Math.abs(reverb - def.reverb) > NEUTRAL_EPSILON
  ) {
    return false
  }
  return def.bands.every((gain, index) => Math.abs((bands[index] ?? 0) - gain) <= NEUTRAL_EPSILON)
}

export function isNeutralAudioEffects(config: AudioEffectsConfig): boolean {
  return (
    config.bands.every((gain) => Math.abs(gain) <= NEUTRAL_EPSILON) &&
    config.bassBoost <= NEUTRAL_EPSILON &&
    Math.abs(config.stereoWidth - 100) <= NEUTRAL_EPSILON &&
    config.reverb <= NEUTRAL_EPSILON
  )
}

export function computeStereoWidthMatrix(stereoWidth: number): { same: number; cross: number; sideGain: number } {
  const clamped = clampNumber(stereoWidth, 0, 200, 100)
  const sideGain = clamped <= 100 ? clamped / 100 : 1 + ((clamped - 100) / 100) * 0.8
  return {
    sideGain: normalizeZero(sideGain),
    same: normalizeZero((1 + sideGain) / 2),
    cross: normalizeZero((1 - sideGain) / 2),
  }
}

function normalizeBase(base?: Partial<AudioEffectsConfig> | null): AudioEffectsConfig {
  const source = base ?? DEFAULT_AUDIO_EFFECTS
  const bands = normalizeBands(source.bands, DEFAULT_AUDIO_EFFECTS.bands)
  const bassBoost = clampNumber(source.bassBoost, 0, 100, DEFAULT_AUDIO_EFFECTS.bassBoost)
  const stereoWidth = clampNumber(source.stereoWidth, 0, 200, DEFAULT_AUDIO_EFFECTS.stereoWidth)
  const reverb = clampNumber(source.reverb, 0, 100, DEFAULT_AUDIO_EFFECTS.reverb)
  const enabled = typeof source.enabled === 'boolean' ? source.enabled : DEFAULT_AUDIO_EFFECTS.enabled
  let preset: AudioEffectsPreset
  if (isNamedPreset(source.preset)) {
    preset = matchesPreset(source.preset, bands, bassBoost, stereoWidth, reverb) ? source.preset : 'custom'
  } else if (source.preset === 'custom') {
    preset = 'custom'
  } else {
    preset = matchesPreset('flat', bands, bassBoost, stereoWidth, reverb) ? 'flat' : 'custom'
  }
  return { enabled, preset, bands, bassBoost, stereoWidth, reverb }
}

export function normalizeAudioEffects(
  patch?: Partial<AudioEffectsConfig> | null,
  base: AudioEffectsConfig = DEFAULT_AUDIO_EFFECTS,
): AudioEffectsConfig {
  const current = normalizeBase(base)
  if (!patch || typeof patch !== 'object') {
    return {
      ...current,
      bands: [...current.bands],
    }
  }

  const enabled = typeof patch.enabled === 'boolean' ? patch.enabled : current.enabled
  const namedPatchPreset = isNamedPreset(patch.preset) ? patch.preset : undefined
  const seed = namedPatchPreset ? AUDIO_EFFECT_PRESETS[namedPatchPreset] : current

  const bands = patch.bands !== undefined ? normalizeBands(patch.bands, seed.bands) : [...seed.bands]
  const bassBoost = patch.bassBoost !== undefined ? clampNumber(patch.bassBoost, 0, 100, seed.bassBoost) : seed.bassBoost
  const stereoWidth = patch.stereoWidth !== undefined ? clampNumber(patch.stereoWidth, 0, 200, seed.stereoWidth) : seed.stereoWidth
  const reverb = patch.reverb !== undefined ? clampNumber(patch.reverb, 0, 100, seed.reverb) : seed.reverb

  let preset: AudioEffectsPreset
  if (namedPatchPreset) {
    preset = matchesPreset(namedPatchPreset, bands, bassBoost, stereoWidth, reverb) ? namedPatchPreset : 'custom'
  } else if (patch.preset === 'custom') {
    preset = 'custom'
  } else if (isNamedPreset(current.preset)) {
    preset = matchesPreset(current.preset, bands, bassBoost, stereoWidth, reverb) ? current.preset : 'custom'
  } else {
    preset = 'custom'
  }

  return {
    enabled,
    preset,
    bands,
    bassBoost,
    stereoWidth,
    reverb,
  }
}

function nextNoiseSample(state: { seed: number }): number {
  let x = state.seed | 0
  x ^= x << 13
  x ^= x >>> 17
  x ^= x << 5
  state.seed = x | 0
  return ((x >>> 0) / 0x7fffffff) - 1
}

function getOrBuildStudioIr(sampleRate: number): CachedStereoIr {
  const rate = Math.max(8000, Math.round(Number.isFinite(sampleRate) && sampleRate > 0 ? sampleRate : 48000))
  const cached = impulseResponseCache.get(rate)
  if (cached) return cached

  const length = Math.max(1, Math.round(rate * REVERB_DURATION_SECONDS))
  const preDelaySamples = Math.min(length - 1, Math.round(rate * REVERB_PRE_DELAY_SECONDS))
  const fadeInSamples = Math.max(1, Math.round(rate * REVERB_FADE_IN_SECONDS))
  const left = new Float32Array(length)
  const right = new Float32Array(length)

  const leftPrng = { seed: 0x517cc1b7 }
  const rightPrng = { seed: 0x9e3779b9 }
  let leftLp = 0
  let rightLp = 0
  let energySum = 0

  const decayLength = Math.max(1, length - preDelaySamples)
  for (let i = preDelaySamples; i < length; i++) {
    const offset = i - preDelaySamples
    const progress = offset / decayLength
    const attack = offset < fadeInSamples ? offset / fadeInSamples : 1
    const envelope = attack * Math.pow(1 - progress, 2.5) * Math.exp(-3.4 * progress)
    // Gentle progressive HF air absorption for warm studio room decay
    const dampingAlpha = 0.42 - 0.24 * progress

    const rawL = nextNoiseSample(leftPrng)
    const rawR = nextNoiseSample(rightPrng)
    leftLp += dampingAlpha * (rawL - leftLp)
    rightLp += dampingAlpha * (rawR - rightLp)

    const sampleL = leftLp * envelope
    const sampleR = rightLp * envelope
    left[i] = sampleL
    right[i] = sampleR
    energySum += sampleL * sampleL + sampleR * sampleR
  }

  const rms = Math.sqrt(energySum / (length * 2))
  if (rms > 1e-8) {
    const scale = 0.22 / rms
    for (let i = preDelaySamples; i < length; i++) {
      left[i] *= scale
      right[i] *= scale
    }
  }

  const built: CachedStereoIr = { left, right }
  impulseResponseCache.set(rate, built)
  return built
}

function createStudioReverbBuffer(context: AudioContext): AudioBuffer {
  const sampleRate = Number.isFinite(context.sampleRate) && context.sampleRate > 0 ? context.sampleRate : 48000
  const ir = getOrBuildStudioIr(sampleRate)
  const buffer = context.createBuffer(2, ir.left.length, sampleRate)
  buffer.getChannelData(0).set(ir.left)
  buffer.getChannelData(1).set(ir.right)
  return buffer
}

function setParamSmooth(
  param: AudioParam | undefined,
  value: number,
  now: number,
  timeConstant = RAMP_TIME_SECONDS,
  immediate = false,
): void {
  if (!param) return
  if (!immediate && typeof param.setTargetAtTime === 'function') {
    if (typeof param.cancelAndHoldAtTime === 'function') {
      try {
        param.cancelAndHoldAtTime(now)
      } catch {
        // Ignore if unsupported by runtime or mock
      }
    }
    param.setTargetAtTime(value, now, timeConstant)
  } else {
    param.value = value
  }
}

export class AudioEffectsChain {
  readonly input: GainNode
  readonly output: GainNode

  private readonly context: AudioContext
  private readonly bypassGain: GainNode
  private readonly processedGain: GainNode
  private readonly eqFilters: BiquadFilterNode[]
  private readonly bassBoostFilter: BiquadFilterNode
  private readonly splitter: ChannelSplitterNode
  private readonly gainLL: GainNode
  private readonly gainRL: GainNode
  private readonly gainLR: GainNode
  private readonly gainRR: GainNode
  private readonly merger: ChannelMergerNode
  private readonly dryGain: GainNode
  private readonly convolver: ConvolverNode
  private readonly wetGain: GainNode
  private readonly limiter: DynamicsCompressorNode

  private currentConfig: AudioEffectsConfig
  private active = true
  private disposed = false

  constructor(context: AudioContext, initialConfig?: Partial<AudioEffectsConfig>) {
    this.context = context
    this.currentConfig = normalizeAudioEffects(initialConfig, DEFAULT_AUDIO_EFFECTS)

    this.input = context.createGain()
    this.output = context.createGain()
    this.bypassGain = context.createGain()
    this.processedGain = context.createGain()

    // 10-band graphic EQ: 31Hz lowshelf, 62..8000Hz peaking (Q=1.4), 16000Hz highshelf
    this.eqFilters = EQ_FREQUENCIES.map((frequency, index) => {
      const filter = context.createBiquadFilter()
      if (index === 0) {
        filter.type = 'lowshelf'
      } else if (index === EQ_FREQUENCIES.length - 1) {
        filter.type = 'highshelf'
      } else {
        filter.type = 'peaking'
        filter.Q.value = EQ_PEAKING_Q
      }
      filter.frequency.value = frequency
      filter.gain.value = 0
      return filter
    })

    // Dedicated Bass Boost low-shelf @ 85 Hz (0..+9 dB)
    this.bassBoostFilter = context.createBiquadFilter()
    this.bassBoostFilter.type = 'lowshelf'
    this.bassBoostFilter.frequency.value = BASS_BOOST_FREQUENCY_HZ
    this.bassBoostFilter.gain.value = 0

    // M/S Stereo Width 2x2 matrix: L' = ((1+w)/2)L + ((1-w)/2)R, R' = ((1-w)/2)L + ((1+w)/2)R
    this.splitter = context.createChannelSplitter(2)
    this.gainLL = context.createGain()
    this.gainRL = context.createGain()
    this.gainLR = context.createGain()
    this.gainRR = context.createGain()
    this.merger = context.createChannelMerger(2)

    // Synthetic studio reverb (1.1s stereo decorrelated impulse response)
    this.dryGain = context.createGain()
    this.convolver = context.createConvolver()
    if ('normalize' in this.convolver) {
      this.convolver.normalize = false
    }
    this.convolver.buffer = createStudioReverbBuffer(context)
    this.wetGain = context.createGain()

    // Soft safety limiter so +12 dB EQ / bass boost never clips harshly
    this.limiter = context.createDynamicsCompressor()
    this.limiter.threshold.value = -2
    this.limiter.knee.value = 6
    this.limiter.ratio.value = 6
    this.limiter.attack.value = 0.003
    this.limiter.release.value = 0.12

    // Wire bypass path: input -> bypassGain -> output
    this.input.connect(this.bypassGain)
    this.bypassGain.connect(this.output)

    // Wire processed path: input -> EQ[0..9] -> bassBoost -> M/S matrix -> dry/reverb -> limiter -> processedGain -> output
    this.input.connect(this.eqFilters[0])
    for (let i = 0; i < this.eqFilters.length - 1; i++) {
      this.eqFilters[i].connect(this.eqFilters[i + 1])
    }
    this.eqFilters[this.eqFilters.length - 1].connect(this.bassBoostFilter)
    this.bassBoostFilter.connect(this.splitter)

    this.splitter.connect(this.gainLL, 0)
    this.splitter.connect(this.gainRL, 1)
    this.splitter.connect(this.gainLR, 0)
    this.splitter.connect(this.gainRR, 1)

    this.gainLL.connect(this.merger, 0, 0)
    this.gainRL.connect(this.merger, 0, 0)
    this.gainLR.connect(this.merger, 0, 1)
    this.gainRR.connect(this.merger, 0, 1)

    this.merger.connect(this.dryGain)
    this.dryGain.connect(this.limiter)

    this.merger.connect(this.convolver)
    this.convolver.connect(this.wetGain)
    this.wetGain.connect(this.limiter)

    this.limiter.connect(this.processedGain)
    this.processedGain.connect(this.output)

    // Synchronously initialize AudioParam values for glitch-free first audio frame
    this.syncParameters(true)
  }

  get config(): AudioEffectsConfig {
    return {
      ...this.currentConfig,
      bands: [...this.currentConfig.bands],
    }
  }

  get isBypassed(): boolean {
    return !this.currentConfig.enabled || isNeutralAudioEffects(this.currentConfig)
  }

  get isActive(): boolean {
    return this.active
  }

  apply(patch: Partial<AudioEffectsConfig>): AudioEffectsConfig {
    this.currentConfig = normalizeAudioEffects(patch, this.currentConfig)
    if (!this.disposed) {
      this.syncParameters(false)
    }
    return this.config
  }

  setActive(playing: boolean): void {
    if (this.disposed) return
    if (!playing) {
      this.silenceTails()
      return
    }
    if (this.active) return
    this.active = true
    const now = this.currentTime()
    const targetWet = this.isBypassed ? 0 : (this.currentConfig.reverb / 100) * REVERB_WET_MAX
    setParamSmooth(this.wetGain.gain, targetWet, now, RAMP_TIME_SECONDS, false)
  }

  silenceTails(): void {
    this.active = false
    if (this.disposed) return
    const now = this.currentTime()
    setParamSmooth(this.wetGain.gain, 0, now, TAIL_SILENCE_RAMP_SECONDS, false)
  }

  dispose(): void {
    if (this.disposed) return
    this.disposed = true
    this.active = false

    const nodes: AudioNode[] = [
      this.input,
      this.output,
      this.bypassGain,
      this.processedGain,
      ...this.eqFilters,
      this.bassBoostFilter,
      this.splitter,
      this.gainLL,
      this.gainRL,
      this.gainLR,
      this.gainRR,
      this.merger,
      this.dryGain,
      this.convolver,
      this.wetGain,
      this.limiter,
    ]
    for (const node of nodes) {
      try {
        node.disconnect()
      } catch {
        // Ignore already-disconnected nodes
      }
    }
    try {
      this.convolver.buffer = null
    } catch {
      // Ignore readonly buffer in mocks
    }
  }

  private currentTime(): number {
    return Number.isFinite(this.context.currentTime) ? this.context.currentTime : 0
  }

  private syncParameters(immediate: boolean): void {
    const now = this.currentTime()
    const bypassed = this.isBypassed

    setParamSmooth(this.bypassGain.gain, bypassed ? 1 : 0, now, RAMP_TIME_SECONDS, immediate)
    setParamSmooth(this.processedGain.gain, bypassed ? 0 : 1, now, RAMP_TIME_SECONDS, immediate)

    if (bypassed) {
      for (const filter of this.eqFilters) {
        setParamSmooth(filter.gain, 0, now, RAMP_TIME_SECONDS, immediate)
      }
      setParamSmooth(this.bassBoostFilter.gain, 0, now, RAMP_TIME_SECONDS, immediate)
      setParamSmooth(this.gainLL.gain, 1, now, RAMP_TIME_SECONDS, immediate)
      setParamSmooth(this.gainRR.gain, 1, now, RAMP_TIME_SECONDS, immediate)
      setParamSmooth(this.gainLR.gain, 0, now, RAMP_TIME_SECONDS, immediate)
      setParamSmooth(this.gainRL.gain, 0, now, RAMP_TIME_SECONDS, immediate)
      setParamSmooth(this.dryGain.gain, 1, now, RAMP_TIME_SECONDS, immediate)
      setParamSmooth(this.wetGain.gain, 0, now, RAMP_TIME_SECONDS, immediate)
      return
    }

    for (let i = 0; i < this.eqFilters.length; i++) {
      setParamSmooth(this.eqFilters[i].gain, this.currentConfig.bands[i] ?? 0, now, RAMP_TIME_SECONDS, immediate)
    }

    const bassGainDb = (this.currentConfig.bassBoost / 100) * BASS_BOOST_MAX_DB
    setParamSmooth(this.bassBoostFilter.gain, bassGainDb, now, RAMP_TIME_SECONDS, immediate)

    const matrix = computeStereoWidthMatrix(this.currentConfig.stereoWidth)
    setParamSmooth(this.gainLL.gain, matrix.same, now, RAMP_TIME_SECONDS, immediate)
    setParamSmooth(this.gainRR.gain, matrix.same, now, RAMP_TIME_SECONDS, immediate)
    setParamSmooth(this.gainRL.gain, matrix.cross, now, RAMP_TIME_SECONDS, immediate)
    setParamSmooth(this.gainLR.gain, matrix.cross, now, RAMP_TIME_SECONDS, immediate)

    const reverbRatio = this.currentConfig.reverb / 100
    const dryLevel = 1 - reverbRatio * REVERB_DRY_ATTENUATION
    const wetLevel = this.active ? reverbRatio * REVERB_WET_MAX : 0
    setParamSmooth(this.dryGain.gain, dryLevel, now, RAMP_TIME_SECONDS, immediate)
    setParamSmooth(this.wetGain.gain, wetLevel, now, RAMP_TIME_SECONDS, immediate)
  }
}
