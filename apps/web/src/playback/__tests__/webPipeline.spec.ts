import { afterEach, describe, expect, it, vi } from 'vitest'
import { AUDIO_EFFECT_PRESETS } from '@/playback/AudioEffectsChain'
import { WebPipeline } from '@/playback/WebPipeline'
import { mockWebPipeline } from '@test/mockWebPipeline'

interface FakeNode {
  kind: string
  connections: FakeNode[]
  connect: (target: FakeNode) => FakeNode
  disconnect: () => void
  [key: string]: unknown
}

function installWebMediaMocks() {
  const createdWorkers: FakeWorker[] = []
  const createdContexts: FakeAudioContext[] = []
  const createdWorklets: FakeAudioWorkletNode[] = []

  const makeParam = (initial = 0) => ({
    value: initial,
    cancelAndHoldAtTime: vi.fn(),
    setTargetAtTime: vi.fn(function (this: { value: number }, target: number) {
      this.value = target
    }),
  })

  const makeNode = (kind: string, extra: Record<string, unknown> = {}): FakeNode => {
    const node: FakeNode = {
      kind,
      connections: [],
      connect(target: FakeNode) {
        node.connections.push(target)
        return target
      },
      disconnect: vi.fn(),
      ...extra,
    }
    return node
  }

  class FakeWorker {
    onmessage: ((event: { data: any }) => void) | null = null
    onerror: ((event: any) => void) | null = null
    posted: any[] = []
    constructor() {
      createdWorkers.push(this)
    }
    postMessage(message: any) {
      this.posted.push(message)
      if (message.type === 'prepare') {
        queueMicrotask(() => {
          this.onmessage?.({ data: { type: 'result', id: message.id, value: { nodes: message.nodes ?? [], resolvedGraph: { nodes: [], edges: [] } } } })
        })
      } else if (['open', 'stop', 'parameters', 'activate', 'unload'].includes(message.type)) {
        queueMicrotask(() => {
          this.onmessage?.({ data: { type: 'result', id: message.id, value: { ok: true } } })
        })
      }
    }
    terminate = vi.fn()
  }

  class FakeAudioContext {
    sampleRate = 48000
    currentTime = 2.0
    state: AudioContextState = 'running'
    baseLatency = 0.005
    outputLatency = 0.005
    destination = makeNode('destination')
    gains: FakeNode[] = []
    analysers: FakeNode[] = []
    audioWorklet = {
      addModule: vi.fn(async () => undefined),
    }
    constructor() {
      createdContexts.push(this)
    }
    resume = vi.fn(async () => undefined)
    getOutputTimestamp = vi.fn(() => ({ contextTime: this.currentTime, performanceTime: performance.now() }))
    createGain = vi.fn(() => {
      const node = makeNode('gain', { gain: makeParam(1) })
      this.gains.push(node)
      return node
    })
    createBiquadFilter = vi.fn(() =>
      makeNode('biquad', { type: 'peaking', frequency: makeParam(350), Q: makeParam(1), gain: makeParam(0) }),
    )
    createChannelSplitter = vi.fn(() => makeNode('splitter'))
    createChannelMerger = vi.fn(() => makeNode('merger'))
    createConvolver = vi.fn(() => makeNode('convolver', { buffer: null, normalize: true }))
    createDynamicsCompressor = vi.fn(() =>
      makeNode('compressor', {
        threshold: makeParam(-24),
        knee: makeParam(30),
        ratio: makeParam(12),
        attack: makeParam(0.003),
        release: makeParam(0.25),
      }),
    )
    createBuffer = vi.fn((channels: number, length: number) => {
      const data = Array.from({ length: channels }, () => new Float32Array(length))
      return {
        numberOfChannels: channels,
        length,
        getChannelData(index: number) {
          return data[index]
        },
      }
    })
    createAnalyser = vi.fn(() => {
      const analyser = makeNode('analyser', {
        fftSize: 8,
        getFloatTimeDomainData: vi.fn((arr: Float32Array) => {
          arr.fill(0.5)
        }),
      })
      this.analysers.push(analyser)
      return analyser
    })
  }

  class FakeAudioWorkletNode {
    connections: FakeNode[] = []
    portMessages: any[] = []
    port = {
      onmessage: null as ((event: { data: any }) => void) | null,
      postMessage: vi.fn((msg: any) => {
        this.portMessages.push(msg)
      }),
    }
    constructor() {
      createdWorklets.push(this)
    }
    connect(target: FakeNode) {
      this.connections.push(target)
      return target
    }
    disconnect = vi.fn()
  }

  vi.stubGlobal('Worker', FakeWorker as unknown as typeof Worker)
  vi.stubGlobal('AudioContext', FakeAudioContext as unknown as typeof AudioContext)
  vi.stubGlobal('AudioWorkletNode', FakeAudioWorkletNode as unknown as typeof AudioWorkletNode)

  return { createdWorkers, createdContexts, createdWorklets }
}

function createHostStub() {
  let sourceSeq = 0
  const calls: Array<{ method: string; payload: any }> = []
  const request = vi.fn(async (method: string, payload?: any) => {
    calls.push({ method, payload })
    if (method === 'media.resolve') {
      sourceSeq += 1
      return {
        sourceId: `src-${sourceSeq}`,
        videoUrl: 'https://example.invalid/v.m4s',
        audioUrl: 'https://example.invalid/a.m4s',
        durationMs: 120_000,
        contentIdentity: { videoId: payload?.videoId, partId: payload?.partId },
        selection: { videoQuality: 80, audioQuality: 30280, videoQualities: [80], audioQualities: [30280] },
      }
    }
    if (method === 'media.release') return { released: true }
    if (method === 'plugins.list') return { items: [] }
    return {}
  })
  return { request, calls }
}

afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

describe('WebPipeline audioEffects integration and ended guard', () => {
  it('applies player.audioEffects without restarting epoch, persists across opens/seeks, and connects analyser post-effects', async () => {
    const mocks = installWebMediaMocks()
    const host = createHostStub()
    const pipeline = new WebPipeline(host)

    // Configure audio effects before audio initialization
    const preOpen = await pipeline.request('player.audioEffects', { enabled: true, preset: 'live' })
    expect(preOpen).toEqual({
      enabled: true,
      preset: 'live',
      bands: [...AUDIO_EFFECT_PRESETS.live.bands],
      bassBoost: AUDIO_EFFECT_PRESETS.live.bassBoost,
      stereoWidth: AUDIO_EFFECT_PRESETS.live.stereoWidth,
      reverb: AUDIO_EFFECT_PRESETS.live.reverb,
    })

    // Open video: worklet -> effectsChain.input -> effectsChain.output -> destination
    const opened = await pipeline.request('player.open', { videoId: 'v1', partId: 'p1', quality: 80 })
    expect(mocks.createdContexts).toHaveLength(1)
    expect(mocks.createdWorklets).toHaveLength(1)

    const ctx = mocks.createdContexts[0]
    const worklet = mocks.createdWorklets[0]
    const chainInput = ctx.gains[0]
    const chainOutput = ctx.gains[1]
    const wetGain = ctx.gains[9]
    expect(worklet.connections).toContain(chainInput)
    expect(chainOutput.connections).toContain(ctx.destination)

    // Enabling diagnostics connects analyser to effectsChain.output so audioRms reflects presented audio
    await pipeline.request('player.diagnostics', { enabled: true })
    expect(ctx.analysers).toHaveLength(1)
    expect(chainOutput.connections).toContain(ctx.analysers[0])
    const metrics = await pipeline.request('player.metrics', {})
    expect(metrics.audioRms).toBeCloseTo(0.5, 5)

    // Changing effects mid-playback does NOT bump epoch
    const epochBefore = opened.epoch
    const updated = await pipeline.request('player.audioEffects', { preset: 'rock' })
    expect(updated.preset).toBe('rock')
    expect(updated.enabled).toBe(true)
    expect(pipeline.snapshot().epoch).toBe(epochBefore)

    // Seek silences reverb tails, then worklet 'playing' restores active wet level while preserving effects config
    worklet.port.onmessage?.({
      data: {
        type: 'position',
        epoch: epochBefore,
        state: 'playing',
        startPosition: 0,
        position: 1,
        contextTime: 2.0,
        produced: 4800,
        sampleRate: 48000,
        rate: 1,
      },
    })
    expect((wetGain.gain as { value: number }).value).toBeGreaterThan(0)

    await pipeline.request('player.seek', { positionMs: 30_000 })
    expect((wetGain.gain as { value: number }).value).toBe(0)

    const newEpoch = pipeline.snapshot().epoch
    expect(newEpoch).toBe(epochBefore + 1)
    worklet.port.onmessage?.({
      data: {
        type: 'position',
        epoch: newEpoch,
        state: 'playing',
        startPosition: 30,
        position: 30.1,
        contextTime: 2.1,
        produced: 4800,
        sampleRate: 48000,
        rate: 1,
      },
    })
    expect((wetGain.gain as { value: number }).value).toBeGreaterThan(0)

    // Pause silences reverb tails; play restores active wet level
    await pipeline.request('player.pause', {})
    expect((wetGain.gain as { value: number }).value).toBe(0)
    await pipeline.request('player.play', {})
    expect((wetGain.gain as { value: number }).value).toBeGreaterThan(0)

    // Stop silences tails; opening a second video preserves the configured effects
    await pipeline.request('player.stop', {})
    expect((wetGain.gain as { value: number }).value).toBe(0)
    await pipeline.request('player.open', { videoId: 'v2', partId: 'p1', quality: 80 })
    const queried = await pipeline.request('player.audioEffects', {})
    expect(queried.preset).toBe('rock')
    expect(queried.enabled).toBe(true)
  })

  it('activates player.changed only once when transitioning to ended across repeated snapshot polls', async () => {
    const mocks = installWebMediaMocks()
    const host = createHostStub()
    const pipeline = new WebPipeline(host)
    const activateSpy = vi.spyOn(pipeline, 'activate').mockResolvedValue(undefined)

    await pipeline.request('player.audioEffects', { enabled: true, preset: 'live' })
    const opened = await pipeline.request('player.open', { videoId: 'v1', partId: 'p1', quality: 80 })
    activateSpy.mockClear()

    const ctx = mocks.createdContexts[0]
    const worklet = mocks.createdWorklets[0]
    const wetGain = ctx.gains[9]

    // First playing, then ended reported by worklet timeline
    worklet.port.onmessage?.({
      data: {
        type: 'position',
        epoch: opened.epoch,
        state: 'playing',
        startPosition: 119,
        position: 119.5,
        contextTime: 2.0,
        produced: 24000,
        sampleRate: 48000,
        rate: 1,
      },
    })
    expect((wetGain.gain as { value: number }).value).toBeGreaterThan(0)

    ctx.currentTime = 3.0
    worklet.port.onmessage?.({
      data: {
        type: 'position',
        epoch: opened.epoch,
        state: 'ended',
        startPosition: 120,
        position: 120,
        contextTime: 3.0,
        produced: 0,
        sampleRate: 48000,
        rate: 1,
      },
    })

    const controlBefore = worklet.portMessages.filter((m) => m.type === 'control').length

    // First snapshot transitions to ended -> triggers activate once, sends control once, silences reverb tails
    const first = pipeline.snapshot()
    expect(first.state).toBe('ended')
    expect(activateSpy).toHaveBeenCalledTimes(1)
    expect(activateSpy).toHaveBeenCalledWith('player.changed')
    expect((wetGain.gain as { value: number }).value).toBe(0)
    const controlAfterFirst = worklet.portMessages.filter((m) => m.type === 'control').length
    expect(controlAfterFirst).toBe(controlBefore + 1)

    // Subsequent snapshot polls while ended must NOT re-trigger activate or sendControl
    expect(pipeline.snapshot().state).toBe('ended')
    expect(pipeline.snapshot().state).toBe('ended')
    expect(pipeline.snapshot().state).toBe('ended')
    expect(activateSpy).toHaveBeenCalledTimes(1)
    expect(worklet.portMessages.filter((m) => m.type === 'control').length).toBe(controlAfterFirst)
  })

  it('supports player.audioEffects in mockWebPipeline without delegating to native transport', async () => {
    const transportRequest = vi.fn(async () => ({ ok: true }))
    const mockPipe = mockWebPipeline({ request: transportRequest, subscribe: () => () => {} } as any)

    const initial = await mockPipe.request('player.audioEffects', {})
    expect(initial.enabled).toBe(false)
    expect(initial.preset).toBe('flat')

    const updated = await mockPipe.request('player.audioEffects', { enabled: true, preset: 'vocal' })
    expect(updated.enabled).toBe(true)
    expect(updated.preset).toBe('vocal')
    expect(updated.bands).toEqual([...AUDIO_EFFECT_PRESETS.vocal.bands])
    expect(transportRequest).not.toHaveBeenCalled()
  })
})
