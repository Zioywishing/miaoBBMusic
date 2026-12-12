import { describe, expect, it, vi } from 'vitest'
import {
  AUDIO_EFFECT_PRESETS,
  AudioEffectsChain,
  DEFAULT_AUDIO_EFFECTS,
  EQ_FREQUENCIES,
  computeStereoWidthMatrix,
  isNeutralAudioEffects,
  normalizeAudioEffects,
  type NamedAudioEffectsPreset,
} from '@/playback/AudioEffectsChain'

interface MockParam {
  value: number
  calls: Array<{ target: number; startTime: number; timeConstant: number }>
  setTargetAtTime?: (target: number, startTime: number, timeConstant: number) => void
  cancelAndHoldAtTime?: (cancelTime: number) => void
}

interface MockConnection {
  target: MockNode
  output?: number
  input?: number
}

interface MockNode {
  kind: string
  connections: MockConnection[]
  disconnectCalls: number
  connect: (target: MockNode, output?: number, input?: number) => MockNode
  disconnect: () => void
  [key: string]: unknown
}

function createMockAudioContext(options: { sampleRate?: number; withAutomation?: boolean } = {}) {
  const withAutomation = options.withAutomation ?? true
  const nodes: MockNode[] = []
  const gains: Array<MockNode & { gain: MockParam }> = []
  const filters: Array<MockNode & { type: BiquadFilterType; frequency: MockParam; Q: MockParam; gain: MockParam }> = []
  const splitters: MockNode[] = []
  const mergers: MockNode[] = []
  const convolvers: Array<MockNode & { buffer: AudioBuffer | null; normalize: boolean }> = []
  const compressors: Array<
    MockNode & {
      threshold: MockParam
      knee: MockParam
      ratio: MockParam
      attack: MockParam
      release: MockParam
    }
  > = []

  const makeParam = (initial = 0): MockParam => {
    const param: MockParam = {
      value: initial,
      calls: [],
    }
    if (withAutomation) {
      param.cancelAndHoldAtTime = vi.fn()
      param.setTargetAtTime = vi.fn((target: number, startTime: number, timeConstant: number) => {
        param.calls.push({ target, startTime, timeConstant })
        param.value = target
      })
    }
    return param
  }

  const makeNode = <T extends Record<string, unknown>>(kind: string, extra: T): MockNode & T => {
    const node: MockNode = {
      kind,
      connections: [],
      disconnectCalls: 0,
      connect(target: MockNode, output?: number, input?: number) {
        node.connections.push({ target, output, input })
        return target
      },
      disconnect() {
        node.disconnectCalls += 1
        node.connections.length = 0
      },
      ...extra,
    }
    nodes.push(node)
    return node as MockNode & T
  }

  const buffers: Array<{ numberOfChannels: number; length: number; sampleRate: number; channels: Float32Array[] }> = []

  const context = {
    sampleRate: options.sampleRate ?? 48000,
    currentTime: 1.25,
    createGain: vi.fn(() => {
      const node = makeNode('gain', { gain: makeParam(1) })
      gains.push(node)
      return node
    }),
    createBiquadFilter: vi.fn(() => {
      const node = makeNode('biquad', {
        type: 'peaking' as BiquadFilterType,
        frequency: makeParam(350),
        Q: makeParam(1),
        gain: makeParam(0),
      })
      filters.push(node)
      return node
    }),
    createChannelSplitter: vi.fn((numberOfOutputs = 2) => {
      const node = makeNode('splitter', { numberOfOutputs })
      splitters.push(node)
      return node
    }),
    createChannelMerger: vi.fn((numberOfInputs = 2) => {
      const node = makeNode('merger', { numberOfInputs })
      mergers.push(node)
      return node
    }),
    createConvolver: vi.fn(() => {
      const node = makeNode('convolver', { buffer: null as AudioBuffer | null, normalize: true })
      convolvers.push(node)
      return node
    }),
    createDynamicsCompressor: vi.fn(() => {
      const node = makeNode('compressor', {
        threshold: makeParam(-24),
        knee: makeParam(30),
        ratio: makeParam(12),
        attack: makeParam(0.003),
        release: makeParam(0.25),
      })
      compressors.push(node)
      return node
    }),
    createBuffer: vi.fn((numberOfChannels: number, length: number, sampleRate: number) => {
      const channels = Array.from({ length: numberOfChannels }, () => new Float32Array(length))
      const buf = {
        numberOfChannels,
        length,
        sampleRate,
        channels,
        getChannelData(index: number) {
          return channels[index]
        },
      }
      buffers.push(buf)
      return buf
    }),
  }

  return {
    context: context as unknown as AudioContext,
    rawContext: context,
    nodes,
    gains,
    filters,
    splitters,
    mergers,
    convolvers,
    compressors,
    buffers,
  }
}

describe('AudioEffectsChain normalization and presets', () => {
  it('defines 10 standard EQ frequencies and 7 valid named presets', () => {
    expect(EQ_FREQUENCIES).toEqual([31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000])
    const presetNames: NamedAudioEffectsPreset[] = ['flat', 'vocal', 'live', 'pop', 'rock', 'bass', 'edm']
    for (const name of presetNames) {
      const preset = AUDIO_EFFECT_PRESETS[name]
      expect(preset.bands).toHaveLength(10)
      for (const gain of preset.bands) {
        expect(gain).toBeGreaterThanOrEqual(-12)
        expect(gain).toBeLessThanOrEqual(12)
      }
      expect(preset.bassBoost).toBeGreaterThanOrEqual(0)
      expect(preset.bassBoost).toBeLessThanOrEqual(100)
      expect(preset.stereoWidth).toBeGreaterThanOrEqual(0)
      expect(preset.stereoWidth).toBeLessThanOrEqual(200)
      expect(preset.reverb).toBeGreaterThanOrEqual(0)
      expect(preset.reverb).toBeLessThanOrEqual(100)
    }
    expect(isNeutralAudioEffects(DEFAULT_AUDIO_EFFECTS)).toBe(true)
  })

  it('clamps out-of-range bands, bassBoost, stereoWidth, and reverb safely', () => {
    const normalized = normalizeAudioEffects({
      enabled: true,
      bands: [25, -30, Number.NaN, Number.POSITIVE_INFINITY, -0, 3.5, 4, 5, 6, 7, 99, -99],
      bassBoost: 180,
      stereoWidth: 350,
      reverb: -20,
    })

    expect(normalized.enabled).toBe(true)
    expect(normalized.preset).toBe('custom')
    expect(normalized.bands).toEqual([12, -12, 0, 0, 0, 3.5, 4, 5, 6, 7])
    expect(Object.is(normalized.bands[4], -0)).toBe(false)
    expect(normalized.bassBoost).toBe(100)
    expect(normalized.stereoWidth).toBe(200)
    expect(normalized.reverb).toBe(0)

    const lower = normalizeAudioEffects({
      bands: [-99, 14],
      bassBoost: -50,
      stereoWidth: -10,
      reverb: 250,
    })
    expect(lower.bands).toEqual([-12, 12, 0, 0, 0, 0, 0, 0, 0, 0])
    expect(lower.bassBoost).toBe(0)
    expect(lower.stereoWidth).toBe(0)
    expect(lower.reverb).toBe(100)
  })

  it('handles preset selection, custom divergence, and enabled toggling cleanly', () => {
    const vocal = normalizeAudioEffects({ preset: 'vocal' })
    expect(vocal).toEqual({
      enabled: false,
      preset: 'vocal',
      bands: [...AUDIO_EFFECT_PRESETS.vocal.bands],
      bassBoost: AUDIO_EFFECT_PRESETS.vocal.bassBoost,
      stereoWidth: AUDIO_EFFECT_PRESETS.vocal.stereoWidth,
      reverb: AUDIO_EFFECT_PRESETS.vocal.reverb,
    })

    // Enabling preserves the active preset
    const vocalEnabled = normalizeAudioEffects({ enabled: true }, vocal)
    expect(vocalEnabled.enabled).toBe(true)
    expect(vocalEnabled.preset).toBe('vocal')
    expect(vocalEnabled.bands).toEqual([...AUDIO_EFFECT_PRESETS.vocal.bands])

    // Editing a band switches preset to custom
    const editedBands = [...vocalEnabled.bands]
    editedBands[0] = 6
    const customFromBand = normalizeAudioEffects({ bands: editedBands }, vocalEnabled)
    expect(customFromBand.preset).toBe('custom')
    expect(customFromBand.bands[0]).toBe(6)

    // Editing reverb or stereoWidth away from preset switches to custom
    expect(normalizeAudioEffects({ reverb: 45 }, vocalEnabled).preset).toBe('custom')
    expect(normalizeAudioEffects({ stereoWidth: 160 }, vocalEnabled).preset).toBe('custom')
    expect(normalizeAudioEffects({ bassBoost: 30 }, vocalEnabled).preset).toBe('custom')

    // Re-selecting a named preset restores its full curve while keeping enabled
    const live = normalizeAudioEffects({ preset: 'live' }, customFromBand)
    expect(live).toEqual({
      enabled: true,
      preset: 'live',
      bands: [...AUDIO_EFFECT_PRESETS.live.bands],
      bassBoost: AUDIO_EFFECT_PRESETS.live.bassBoost,
      stereoWidth: AUDIO_EFFECT_PRESETS.live.stereoWidth,
      reverb: AUDIO_EFFECT_PRESETS.live.reverb,
    })

    // Passing a named preset plus a diverging band resolves to custom
    const overridden = normalizeAudioEffects({ preset: 'rock', bands: [10, 0, 0, 0, 0, 0, 0, 0, 0, 0] }, live)
    expect(overridden.preset).toBe('custom')
    expect(overridden.bassBoost).toBe(AUDIO_EFFECT_PRESETS.rock.bassBoost)

    // Explicit custom preset preserves current values
    const explicitCustom = normalizeAudioEffects({ preset: 'custom' }, live)
    expect(explicitCustom.preset).toBe('custom')
    expect(explicitCustom.bands).toEqual(live.bands)

    // Returning clones never mutates defaults or inputs
    explicitCustom.bands[0] = -12
    expect(live.bands[0]).toBe(AUDIO_EFFECT_PRESETS.live.bands[0])
    expect(DEFAULT_AUDIO_EFFECTS.bands[0]).toBe(0)
  })

  it('computes continuous M/S stereo width matrix with zero gain jump at 100%', () => {
    expect(computeStereoWidthMatrix(0)).toEqual({ sideGain: 0, same: 0.5, cross: 0.5 })
    expect(computeStereoWidthMatrix(100)).toEqual({ sideGain: 1, same: 1, cross: 0 })
    expect(computeStereoWidthMatrix(200)).toEqual({ sideGain: 1.8, same: 1.4, cross: -0.4 })
    // Unity gain for mono signals (L === R => (same + cross) * L === L)
    for (const width of [0, 25, 50, 100, 140, 200]) {
      const m = computeStereoWidthMatrix(width)
      expect(m.same + m.cross).toBeCloseTo(1, 6)
    }
  })
})

describe('AudioEffectsChain WebAudio node graph', () => {
  it('constructs the full EQ, bass boost, M/S stereo width, studio reverb, and safety limiter graph', () => {
    const mock = createMockAudioContext({ sampleRate: 48000 })
    const chain = new AudioEffectsChain(mock.context)

    // 10 EQ filters + 1 dedicated 85Hz bass boost filter
    expect(mock.filters).toHaveLength(11)
    expect(mock.filters[0].type).toBe('lowshelf')
    expect(mock.filters[0].frequency.value).toBe(31)
    for (let i = 1; i <= 8; i++) {
      expect(mock.filters[i].type).toBe('peaking')
      expect(mock.filters[i].frequency.value).toBe(EQ_FREQUENCIES[i])
      expect(mock.filters[i].Q.value).toBe(1.4)
    }
    expect(mock.filters[9].type).toBe('highshelf')
    expect(mock.filters[9].frequency.value).toBe(16000)

    const bassBoostFilter = mock.filters[10]
    expect(bassBoostFilter.type).toBe('lowshelf')
    expect(bassBoostFilter.frequency.value).toBe(85)

    // Splitter, merger, convolver, limiter
    expect(mock.splitters).toHaveLength(1)
    expect(mock.mergers).toHaveLength(1)
    expect(mock.convolvers).toHaveLength(1)
    expect(mock.compressors).toHaveLength(1)

    const limiter = mock.compressors[0]
    expect(limiter.threshold.value).toBe(-2)
    expect(limiter.knee.value).toBe(6)
    expect(limiter.ratio.value).toBe(6)
    expect(limiter.attack.value).toBe(0.003)
    expect(limiter.release.value).toBe(0.12)

    // Studio impulse response: 1.1s stereo decorrelated decaying buffer
    expect(mock.buffers).toHaveLength(1)
    const ir = mock.buffers[0]
    expect(ir.numberOfChannels).toBe(2)
    expect(ir.length).toBe(Math.round(48000 * 1.1))
    const left = ir.channels[0]
    const right = ir.channels[1]
    let diffCount = 0
    let earlyEnergy = 0
    let lateEnergy = 0
    const splitPoint = Math.floor(ir.length * 0.25)
    for (let i = 0; i < ir.length; i++) {
      if (Math.abs(left[i] - right[i]) > 1e-6) diffCount++
      const e = left[i] * left[i] + right[i] * right[i]
      if (i < splitPoint) earlyEnergy += e
      else lateEnergy += e
    }
    expect(diffCount).toBeGreaterThan(ir.length * 0.9)
    expect(earlyEnergy).toBeGreaterThan(lateEnergy)
    expect(Math.abs(left[ir.length - 1])).toBeLessThan(1e-3)

    // Default state starts in true bypass
    expect(chain.isBypassed).toBe(true)
    const bypassGain = mock.gains[2]
    const processedGain = mock.gains[3]
    expect(bypassGain.gain.value).toBe(1)
    expect(processedGain.gain.value).toBe(0)

    chain.dispose()
  })

  it('applies parameters smoothly, supports true bypass on disabled or flat, and scales M/S & bass boost accurately', () => {
    const mock = createMockAudioContext({ sampleRate: 48000 })
    const chain = new AudioEffectsChain(mock.context)

    const bypassGain = mock.gains[2]
    const processedGain = mock.gains[3]
    const gainLL = mock.gains[4]
    const gainRL = mock.gains[5]
    const gainLR = mock.gains[6]
    const gainRR = mock.gains[7]
    const dryGain = mock.gains[8]
    const wetGain = mock.gains[9]
    const bassFilter = mock.filters[10]

    // Enabled with neutral flat remains true-bypassed so peakRms is transparent
    chain.apply({ enabled: true, preset: 'flat' })
    expect(chain.isBypassed).toBe(true)
    expect(bypassGain.gain.value).toBe(1)
    expect(processedGain.gain.value).toBe(0)

    // Enable with bass + wide stereo + reverb
    const applied = chain.apply({
      enabled: true,
      bands: [6, 4, 2, 0, -1, 1, 2, 3, 4, 5],
      bassBoost: 100,
      stereoWidth: 200,
      reverb: 50,
    })
    expect(applied.preset).toBe('custom')
    expect(chain.isBypassed).toBe(false)
    expect(bypassGain.gain.value).toBe(0)
    expect(processedGain.gain.value).toBe(1)
    expect(mock.filters[0].gain.value).toBe(6)
    expect(mock.filters[9].gain.value).toBe(5)
    expect(mock.filters[0].gain.calls.at(-1)?.timeConstant).toBe(0.015)
    expect(bassFilter.gain.value).toBeCloseTo(9, 6)
    expect(gainLL.gain.value).toBeCloseTo(1.4, 6)
    expect(gainRR.gain.value).toBeCloseTo(1.4, 6)
    expect(gainRL.gain.value).toBeCloseTo(-0.4, 6)
    expect(gainLR.gain.value).toBeCloseTo(-0.4, 6)
    expect(wetGain.gain.value).toBeGreaterThan(0)
    expect(dryGain.gain.value).toBeLessThan(1)

    // Mono stereo width
    chain.apply({ stereoWidth: 0 })
    expect(gainLL.gain.value).toBeCloseTo(0.5, 6)
    expect(gainRL.gain.value).toBeCloseTo(0.5, 6)
    expect(gainLR.gain.value).toBeCloseTo(0.5, 6)
    expect(gainRR.gain.value).toBeCloseTo(0.5, 6)

    // Normal 100% stereo width has exact identity matrix
    chain.apply({ stereoWidth: 100 })
    expect(gainLL.gain.value).toBe(1)
    expect(gainRL.gain.value).toBe(0)
    expect(gainLR.gain.value).toBe(0)
    expect(gainRR.gain.value).toBe(1)

    // Disabling returns cleanly to true bypass with 0dB filters and 0 wet
    chain.apply({ enabled: false })
    expect(chain.isBypassed).toBe(true)
    expect(bypassGain.gain.value).toBe(1)
    expect(processedGain.gain.value).toBe(0)
    expect(mock.filters[0].gain.value).toBe(0)
    expect(bassFilter.gain.value).toBe(0)
    expect(wetGain.gain.value).toBe(0)
    expect(dryGain.gain.value).toBe(1)
  })

  it('silences reverb tails immediately on pause/seek and restores on resume', () => {
    const mock = createMockAudioContext()
    const chain = new AudioEffectsChain(mock.context, { enabled: true, preset: 'live' })
    const wetGain = mock.gains[9]

    expect(chain.isActive).toBe(true)
    expect(wetGain.gain.value).toBeGreaterThan(0)

    chain.silenceTails()
    expect(chain.isActive).toBe(false)
    expect(wetGain.gain.value).toBe(0)
    expect(wetGain.gain.calls.at(-1)?.timeConstant).toBeLessThan(0.01)

    // Updating reverb while silenced keeps wet gain at 0 until playback resumes
    chain.apply({ reverb: 80 })
    expect(wetGain.gain.value).toBe(0)

    // Resuming playback restores configured wet mix smoothly
    chain.setActive(true)
    expect(chain.isActive).toBe(true)
    expect(wetGain.gain.value).toBeCloseTo(0.8 * 0.45, 6)

    chain.setActive(false)
    expect(chain.isActive).toBe(false)
    expect(wetGain.gain.value).toBe(0)
  })

  it('falls back to direct AudioParam.value assignment when setTargetAtTime is absent', () => {
    const mock = createMockAudioContext({ withAutomation: false })
    const chain = new AudioEffectsChain(mock.context)
    chain.apply({ enabled: true, preset: 'bass' })

    expect(chain.isBypassed).toBe(false)
    expect(mock.filters[0].gain.value).toBe(AUDIO_EFFECT_PRESETS.bass.bands[0])
    expect(mock.filters[10].gain.value).toBeCloseTo((AUDIO_EFFECT_PRESETS.bass.bassBoost / 100) * 9, 6)

    chain.silenceTails()
    expect(mock.gains[9].gain.value).toBe(0)
  })

  it('disconnects all nodes cleanly on dispose and safely ignores subsequent calls', () => {
    const mock = createMockAudioContext()
    const chain = new AudioEffectsChain(mock.context, { enabled: true, preset: 'edm' })
    const totalNodes = mock.nodes.length
    expect(totalNodes).toBeGreaterThanOrEqual(20)

    chain.dispose()
    for (const node of mock.nodes) {
      expect(node.disconnectCalls).toBe(1)
    }
    expect(mock.convolvers[0].buffer).toBeNull()

    // Idempotent dispose and safe post-dispose calls
    chain.dispose()
    expect(mock.nodes[0].disconnectCalls).toBe(1)
    expect(() => chain.silenceTails()).not.toThrow()
    expect(() => chain.setActive(true)).not.toThrow()
    expect(() => chain.apply({ enabled: false })).not.toThrow()
  })
})
