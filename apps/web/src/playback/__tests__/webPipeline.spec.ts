import { afterEach, describe, expect, it, vi } from 'vitest'
import { FLAC_STREAMINFO_48K_STEREO, WebPipeline } from '@/playback/WebPipeline'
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
      disconnect: vi.fn((target?: FakeNode) => {
        if (target) node.connections = node.connections.filter((entry) => entry !== target)
        else node.connections = []
      }),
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
        smoothingTimeConstant: 0.8,
        minDecibels: -100,
        maxDecibels: -30,
        getFloatTimeDomainData: vi.fn((arr: Float32Array) => {
          arr.fill(0.5)
        }),
        getByteFrequencyData: vi.fn((arr: Uint8Array) => {
          for (let i = 0; i < arr.length; i++) arr[i] = (i * 3) & 0xff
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

describe('WebPipeline pure playback core, visibility, and ended guard', () => {
  it('routes AudioWorkletNode directly to destination and attaches diagnostics analyser cleanly', async () => {
    const mocks = installWebMediaMocks()
    const host = createHostStub()
    const pipeline = new WebPipeline(host)

    await pipeline.request('player.open', { videoId: 'v1', partId: 'p1', quality: 80 })
    expect(mocks.createdContexts).toHaveLength(1)
    expect(mocks.createdWorklets).toHaveLength(1)

    const ctx = mocks.createdContexts[0]!
    const worklet = mocks.createdWorklets[0]!
    expect(worklet.connections).toContain(ctx.destination)
    expect(ctx.analysers).toHaveLength(0)

    await pipeline.request('player.diagnostics', { enabled: true })
    expect(ctx.analysers).toHaveLength(1)
    expect(worklet.connections).toContain(ctx.analysers[0])
    const metrics = await pipeline.request('player.metrics', {})
    expect(metrics.audioRms).toBeCloseTo(0.5, 5)
  })

  it('activates player.changed only once when transitioning to ended across repeated snapshot polls', async () => {
    const mocks = installWebMediaMocks()
    const host = createHostStub()
    const pipeline = new WebPipeline(host)
    const activateSpy = vi.spyOn(pipeline, 'activate').mockResolvedValue(undefined)

    const opened = await pipeline.request('player.open', { videoId: 'v1', partId: 'p1', quality: 80 })
    activateSpy.mockClear()

    const ctx = mocks.createdContexts[0]
    const worklet = mocks.createdWorklets[0]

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
    const controlAfterFirst = worklet.portMessages.filter((m) => m.type === 'control').length
    expect(controlAfterFirst).toBe(controlBefore + 1)

    // Subsequent snapshot polls while ended must NOT re-trigger activate or sendControl
    expect(pipeline.snapshot().state).toBe('ended')
    expect(pipeline.snapshot().state).toBe('ended')
    expect(pipeline.snapshot().state).toBe('ended')
    expect(activateSpy).toHaveBeenCalledTimes(1)
    expect(worklet.portMessages.filter((m) => m.type === 'control').length).toBe(controlAfterFirst)
  })

  it('pauses and resumes video via player.visibility with 0ms audio dropout, no epoch bump, and videoCatchingUp horizon guard', async () => {
    const mocks = installWebMediaMocks()
    const host = createHostStub()
    const pipeline = new WebPipeline(host)

    const opened = await pipeline.request('player.open', { videoId: 'v1', partId: 'p1', quality: 80 })
    const worker = mocks.createdWorkers[0]!
    const worklet = mocks.createdWorklets[0]!
    const ctx = mocks.createdContexts[0]!
    const initialEpoch = opened.epoch
    const openMsg = worker.posted.find((m) => m.type === 'open')
    expect(openMsg.visible).toBe(true)
    const initialVideoGen = openMsg.videoGeneration

    const makeFrame = (duration = 33333) => ({
      duration,
      displayWidth: 1280,
      displayHeight: 720,
      colorSpace: { transfer: 'bt709' },
      close: vi.fn(),
    })

    // Queue 2 video frames while visible and advance audio clock to 12.5s
    const frame1 = makeFrame()
    const frame2 = makeFrame()
    worker.onmessage?.({ data: { type: 'video', epoch: initialEpoch, id: 101, videoGeneration: initialVideoGen, timestamp: 12.5, frame: frame1 } })
    worker.onmessage?.({ data: { type: 'video', epoch: initialEpoch, id: 102, videoGeneration: initialVideoGen, timestamp: 12.533, frame: frame2 } })
    ctx.currentTime = 5.0
    worklet.port.onmessage?.({
      data: {
        type: 'position',
        epoch: initialEpoch,
        state: 'playing',
        startPosition: 12.5,
        position: 12.6,
        contextTime: 5.0,
        produced: 4800,
        sampleRate: 48000,
        rate: 1,
      },
    })

    const openCallsBefore = worker.posted.filter((m) => m.type === 'open').length
    const resolveCallsBefore = host.calls.filter((c) => c.method === 'media.resolve').length

    // 1. Transition visibility -> false: closes queued frames, returns credits, sends video-pause, sets horizon = Infinity
    const hiddenSnap = await pipeline.request('player.visibility', { visible: false })
    expect(hiddenSnap.epoch).toBe(initialEpoch)
    expect(frame1.close).toHaveBeenCalledTimes(1)
    expect(frame2.close).toHaveBeenCalledTimes(1)
    expect(worker.posted).toContainEqual({ type: 'credit', id: 101, epoch: initialEpoch })
    expect(worker.posted).toContainEqual({ type: 'credit', id: 102, epoch: initialEpoch })
    expect(worker.posted).toContainEqual({ type: 'video-pause', epoch: initialEpoch })

    const controlAfterHide = worklet.portMessages.filter((m) => m.type === 'control').at(-1)
    expect(controlAfterHide.horizon).toBe(Infinity)
    expect(controlAfterHide.playing).toBe(true)

    // In-flight stray VideoFrame arriving while hidden is immediately closed & credited
    const strayFrame = makeFrame()
    worker.onmessage?.({ data: { type: 'video', epoch: initialEpoch, id: 103, videoGeneration: initialVideoGen, timestamp: 12.566, frame: strayFrame } })
    expect(strayFrame.close).toHaveBeenCalledTimes(1)
    expect(worker.posted).toContainEqual({ type: 'credit', id: 103, epoch: initialEpoch })

    // Audio advances smoothly to 25.0s while in background
    ctx.currentTime = 17.5
    worklet.port.onmessage?.({
      data: {
        type: 'position',
        epoch: initialEpoch,
        state: 'playing',
        startPosition: 25.0,
        position: 25.1,
        contextTime: 17.5,
        produced: 4800,
        sampleRate: 48000,
        rate: 1,
      },
    })
    expect(pipeline.snapshot().positionMs).toBeCloseTo(25_000, -1)

    // 2. Transition visibility -> true: sends video-resume (NO open/restart/seek, NO epoch bump), keeps horizon = Infinity while catching up
    const shownSnap = await pipeline.request('player.visibility', { visible: true })
    expect(shownSnap.epoch).toBe(initialEpoch)
    expect(worker.posted.filter((m) => m.type === 'open')).toHaveLength(openCallsBefore)
    expect(host.calls.filter((c) => c.method === 'media.resolve')).toHaveLength(resolveCallsBefore)

    const resumeMsg = worker.posted.filter((m) => m.type === 'video-resume').at(-1)
    expect(resumeMsg).toBeDefined()
    expect(resumeMsg.epoch).toBe(initialEpoch)
    expect(resumeMsg.position).toBeCloseTo(25.0, 1)

    const controlCatchingUp = worklet.portMessages.filter((m) => m.type === 'control').at(-1)
    expect(controlCatchingUp.horizon).toBe(Infinity)

    // Stale frame from old videoGeneration is rejected and closed without exiting videoCatchingUp
    const staleGenFrame = makeFrame()
    worker.onmessage?.({ data: { type: 'video', epoch: initialEpoch, id: 104, videoGeneration: initialVideoGen, timestamp: 25.0, frame: staleGenFrame } })
    expect(staleGenFrame.close).toHaveBeenCalledTimes(1)
    expect(worklet.portMessages.filter((m) => m.type === 'control').at(-1).horizon).toBe(Infinity)

    // Behind-clock frame from new generation keeps horizon = Infinity so audio never stutters
    const behindFrame = makeFrame()
    worker.onmessage?.({ data: { type: 'video', epoch: initialEpoch, id: 105, videoGeneration: resumeMsg.videoGeneration, timestamp: 24.5, frame: behindFrame } })
    expect(worklet.portMessages.filter((m) => m.type === 'control').at(-1).horizon).toBe(Infinity)

    // Caught-up frame exits videoCatchingUp and restores finite video horizon sync
    const caughtUpFrame = makeFrame()
    worker.onmessage?.({ data: { type: 'video', epoch: initialEpoch, id: 106, videoGeneration: resumeMsg.videoGeneration, timestamp: 25.02, frame: caughtUpFrame } })
    const controlSynced = worklet.portMessages.filter((m) => m.type === 'control').at(-1)
    expect(Number.isFinite(controlSynced.horizon)).toBe(true)
    expect(controlSynced.horizon).toBeGreaterThanOrEqual(25.0)
  })

  it('handles rapid visibility toggling, document.visibilitychange composition, and background open without leaked frames or deadlocks', async () => {
    const mocks = installWebMediaMocks()
    const host = createHostStub()
    const pipeline = new WebPipeline(host)

    // Open while stage is already hidden (simulates background Auto-Next)
    await pipeline.request('player.visibility', { visible: false })
    const opened = await pipeline.request('player.open', { videoId: 'v2', partId: 'p1', quality: 80 })
    const worker = mocks.createdWorkers[0]!
    const worklet = mocks.createdWorklets[0]!
    expect(worker.posted.find((m) => m.type === 'open').visible).toBe(false)
    expect(worklet.portMessages.filter((m) => m.type === 'control').at(-1).horizon).toBe(Infinity)

    // Browser tab visibilitychange while stageVisible === false MUST NOT emit video-resume
    const resumeCountBefore = worker.posted.filter((m) => m.type === 'video-resume').length
    Object.defineProperty(document, 'hidden', { configurable: true, get: () => true })
    document.dispatchEvent(new Event('visibilitychange'))
    Object.defineProperty(document, 'hidden', { configurable: true, get: () => false })
    document.dispatchEvent(new Event('visibilitychange'))
    expect(worker.posted.filter((m) => m.type === 'video-resume')).toHaveLength(resumeCountBefore)

    // Rapid true -> frame -> false -> true -> false toggling closes every frame with zero epoch bump
    const closedFrames: ReturnType<typeof vi.fn>[] = []
    for (let cycle = 0; cycle < 3; cycle++) {
      await pipeline.request('player.visibility', { visible: true })
      const resume = worker.posted.filter((m) => m.type === 'video-resume').at(-1)
      const close = vi.fn()
      closedFrames.push(close)
      worker.onmessage?.({
        data: {
          type: 'video',
          epoch: opened.epoch,
          id: 200 + cycle,
          videoGeneration: resume.videoGeneration,
          timestamp: cycle + 1,
          frame: { duration: 33333, displayWidth: 640, displayHeight: 360, colorSpace: { transfer: 'bt709' }, close },
        },
      })
      await pipeline.request('player.visibility', { visible: false })
    }

    for (const close of closedFrames) {
      expect(close).toHaveBeenCalledTimes(1)
    }
    expect(pipeline.snapshot().epoch).toBe(opened.epoch)
    expect(worker.posted.filter((m) => m.type === 'open')).toHaveLength(1)
  })

  it('tracks visibility state locally in mockWebPipeline without hitting native transport', async () => {
    const transportRequest = vi.fn(async () => ({ ok: true }))
    const mockPipe = mockWebPipeline({ request: transportRequest, subscribe: () => () => {} } as any)

    const hidden = await mockPipe.request('player.visibility', { visible: false })
    expect(hidden.diagnostics?.visible).toBe(false)
    const shown = await mockPipe.request('player.visibility', { visible: true })
    expect(shown.diagnostics?.visible).toBe(true)
    expect(transportRequest).not.toHaveBeenCalled()
  })

  it('uses singleFrame video-resume without restart() when returning visible while paused, then resumes full decode on play', async () => {
    const mocks = installWebMediaMocks()
    const host = createHostStub()
    const pipeline = new WebPipeline(host)

    const opened = await pipeline.request('player.open', {
      videoId: 'v-paused',
      partId: 'p1',
      quality: 80,
      autoplay: false,
      positionMs: 12_000,
    })
    const worker = mocks.createdWorkers[0]!
    const worklet = mocks.createdWorklets[0]!
    const initialEpoch = opened.epoch
    expect(pipeline.snapshot().state).toBe('paused')

    // Hide while paused (e.g. background/AudioFocus)
    await pipeline.request('player.visibility', { visible: false })
    const resumeBeforeShow = worker.posted.filter((m) => m.type === 'video-resume').length

    // Return visible while still paused & canvas has no fresh frame -> singleFrame: true, 0 epoch bump, stays paused
    await pipeline.request('player.visibility', { visible: true })
    const resumesAfterShow = worker.posted.filter((m) => m.type === 'video-resume')
    expect(resumesAfterShow).toHaveLength(resumeBeforeShow + 1)
    expect(resumesAfterShow.at(-1)).toMatchObject({
      type: 'video-resume',
      epoch: initialEpoch,
      singleFrame: true,
    })
    expect(resumesAfterShow.at(-1).position).toBeCloseTo(12, 1)
    expect(pipeline.snapshot().epoch).toBe(initialEpoch)
    expect(pipeline.snapshot().state).toBe('paused')
    expect(worker.posted.filter((m) => m.type === 'open')).toHaveLength(1)

    // Press play -> hands off cleanly to full continuous video-resume (no singleFrame) without restart()
    await pipeline.request('player.play')
    const resumesAfterPlay = worker.posted.filter((m) => m.type === 'video-resume')
    expect(resumesAfterPlay).toHaveLength(resumeBeforeShow + 2)
    expect(resumesAfterPlay.at(-1).singleFrame).toBeUndefined()
    expect(resumesAfterPlay.at(-1).epoch).toBe(initialEpoch)
    expect(pipeline.snapshot().epoch).toBe(initialEpoch)
    expect(worklet.portMessages.filter((m) => m.type === 'control').at(-1).horizon).toBe(Infinity)
    expect(worker.posted.filter((m) => m.type === 'open')).toHaveLength(1)
  })

  it('skips even singleFrame decode on paused visibility return when lastDrawn frame is already fresh within 0.15s', async () => {
    const mocks = installWebMediaMocks()
    const host = createHostStub()
    const pipeline = new WebPipeline(host)

    const rafCallbacks: FrameRequestCallback[] = []
    vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => {
      rafCallbacks.push(cb)
      return rafCallbacks.length
    })
    vi.stubGlobal('cancelAnimationFrame', vi.fn())

    const drawImage = vi.fn()
    const canvas = {
      width: 0,
      height: 0,
      getContext: () => ({ drawImage }),
    } as unknown as HTMLCanvasElement
    pipeline.attach(canvas)

    const opened = await pipeline.request('player.open', {
      videoId: 'v-fresh',
      partId: 'p1',
      quality: 80,
      autoplay: false,
      positionMs: 5_000,
    })
    const worker = mocks.createdWorkers[0]!
    const openMsg = worker.posted.find((m) => m.type === 'open')

    // Deliver and draw frame at 5.0s so lastDrawn = 5.0
    const closeFrame = vi.fn()
    worker.onmessage?.({
      data: {
        type: 'video',
        epoch: opened.epoch,
        id: 501,
        videoGeneration: openMsg.videoGeneration,
        timestamp: 5.0,
        frame: {
          duration: 33333,
          displayWidth: 1280,
          displayHeight: 720,
          colorSpace: { transfer: 'bt709' },
          close: closeFrame,
        },
      },
    })
    while (rafCallbacks.length) rafCallbacks.shift()!(16)
    expect(drawImage).toHaveBeenCalledTimes(1)

    // Hide & show while paused at 5.0s -> frameFresh === true -> ZERO video-resume posted!
    await pipeline.request('player.visibility', { visible: false })
    const resumesBefore = worker.posted.filter((m) => m.type === 'video-resume').length
    await pipeline.request('player.visibility', { visible: true })
    expect(worker.posted.filter((m) => m.type === 'video-resume')).toHaveLength(resumesBefore)
    expect(pipeline.snapshot().state).toBe('paused')

    // Play -> resumes full video decode cleanly
    await pipeline.request('player.play')
    const resumesAfterPlay = worker.posted.filter((m) => m.type === 'video-resume')
    expect(resumesAfterPlay).toHaveLength(resumesBefore + 1)
    expect(resumesAfterPlay.at(-1).singleFrame).toBeUndefined()
  })

  it('memoizes AudioDecoder FLAC capability probe, passes allowFlac to media.resolve, and surfaces streamInfo on snapshot', async () => {
    installWebMediaMocks()
    const isConfigSupported = vi.fn().mockResolvedValue({ supported: true })
    vi.stubGlobal('AudioDecoder', { isConfigSupported })

    const resolvedPayloads: Record<string, unknown>[] = []
    const host = {
      request: vi.fn(async (method: string, payload?: Record<string, unknown>) => {
        if (method === 'media.resolve') {
          resolvedPayloads.push(payload ?? {})
          return {
            sourceId: `src-${resolvedPayloads.length}`,
            videoUrl: 'https://example.invalid/v.m4s',
            audioUrl: 'https://example.invalid/a.m4s',
            durationMs: 120_000,
            contentIdentity: { videoId: payload?.videoId },
            selection: { videoQuality: 80, audioQuality: 30251, videoQualities: [80], audioQualities: [30280, 30251] },
            streamInfo: {
              videoQuality: 80,
              videoCodec: 'avc1.640028',
              videoCodecLabel: 'H.264',
              videoWidth: 1920,
              videoHeight: 1080,
              fps: 60,
              videoBitrateKbps: 4200,
              audioQuality: 30251,
              audioCodec: 'fLaC',
              audioCodecLabel: 'FLAC',
              audioBitrateKbps: 1500,
            },
          }
        }
        if (method === 'media.release') return { released: true }
        return {}
      }),
    }

    const pipeline = new WebPipeline(host)
    const opened1 = await pipeline.request('player.open', { videoId: 'v1', partId: 'p1', quality: 80, autoplay: false })
    await pipeline.request('player.open', { videoId: 'v2', partId: 'p1', quality: 80, autoplay: false })

    // Memoized: AudioDecoder.isConfigSupported probed ONLY once across multiple opens
    expect(isConfigSupported).toHaveBeenCalledTimes(1)
    expect(isConfigSupported).toHaveBeenCalledWith({ codec: 'flac', sampleRate: 48000, numberOfChannels: 2, description: FLAC_STREAMINFO_48K_STEREO })
    expect(resolvedPayloads[0]?.allowFlac).toBe(true)
    expect(resolvedPayloads[1]?.allowFlac).toBe(true)
    expect(opened1.streamInfo).toMatchObject({
      videoCodecLabel: 'H.264',
      audioCodecLabel: 'FLAC',
      audioQuality: 30251,
    })
  })

  it('auto-retries once to 30280 AAC with flac-to-aac fallback reason when a 30251 FLAC stream fails before first audio frame', async () => {
    const mocks = installWebMediaMocks()
    vi.stubGlobal('AudioDecoder', {
      isConfigSupported: vi.fn().mockResolvedValue({ supported: true }),
    })

    const released: string[] = []
    const resolveCalls: Record<string, unknown>[] = []
    const host = {
      request: vi.fn(async (method: string, payload?: Record<string, unknown>) => {
        if (method === 'media.resolve') {
          resolveCalls.push(payload ?? {})
          const isFallback = payload?.allowFlac === false
          return {
            sourceId: isFallback ? 'src-aac' : 'src-flac',
            videoUrl: 'https://example.invalid/v.m4s',
            audioUrl: isFallback ? 'https://example.invalid/aac.m4s' : 'https://example.invalid/flac.m4s',
            durationMs: 120_000,
            contentIdentity: { videoId: 'v-flac' },
            selection: {
              videoQuality: 80,
              audioQuality: isFallback ? 30280 : 30251,
              videoQualities: [80],
              audioQualities: isFallback ? [30280] : [30280, 30251],
            },
            streamInfo: {
              videoQuality: 80,
              videoCodec: 'avc1.640028',
              videoCodecLabel: 'H.264',
              videoWidth: 1920,
              videoHeight: 1080,
              fps: 60,
              videoBitrateKbps: 4000,
              audioQuality: isFallback ? 30280 : 30251,
              audioCodec: isFallback ? 'mp4a.40.2' : 'fLaC',
              audioCodecLabel: isFallback ? 'AAC' : 'FLAC',
              audioBitrateKbps: isFallback ? 192 : 1500,
            },
          }
        }
        if (method === 'media.release') {
          released.push(String(payload?.sourceId ?? ''))
          return { released: true }
        }
        return {}
      }),
    }

    const pipeline = new WebPipeline(host)
    const opened = await pipeline.request('player.open', {
      videoId: 'v-flac',
      partId: 'p1',
      quality: 80,
      audioQuality: 30251,
      autoplay: true,
    })
    const worker = mocks.createdWorkers[0]!

    // Worker reports FLAC decode error before any audio frames were submitted
    worker.onmessage?.({
      data: {
        type: 'failure',
        epoch: opened.epoch,
        error: 'UNSUPPORTED_AUDIO_LAYOUT_CHANGE: flac decoder error',
      },
    })

    await vi.waitFor(() => expect(resolveCalls).toHaveLength(2))
    expect(resolveCalls[1]).toMatchObject({ allowFlac: false, audioQuality: 30280 })
    await vi.waitFor(() => expect(released).toContain('src-flac'))
    const snap = pipeline.snapshot()
    expect(snap.state).not.toBe('error')
    expect(snap.streamInfo?.audioQuality).toBe(30280)
    expect(snap.streamInfo?.audioFallbackReason).toBe('flac-to-aac')
  })

  it('passes valid 42-byte fLaC STREAMINFO description to AudioDecoder.isConfigSupported', async () => {
    installWebMediaMocks()
    const isConfigSupported = vi.fn(async (cfg: AudioDecoderConfig) => ({
      supported: cfg.codec === 'flac' && cfg.description instanceof Uint8Array && cfg.description.byteLength === 42,
      config: cfg,
    }))
    vi.stubGlobal('AudioDecoder', { isConfigSupported })

    const resolvePayloads: Array<Record<string, unknown>> = []
    const host = {
      request: vi.fn(async (method: string, payload?: Record<string, unknown>) => {
        if (method === 'plugins.list') return { items: [] }
        if (method === 'media.resolve') {
          resolvePayloads.push(payload ?? {})
          return {
            sourceId: 'src-flac-ok',
            videoUrl: 'https://example.invalid/v.m4s',
            audioUrl: 'https://example.invalid/flac.m4s',
            durationMs: 120_000,
            contentIdentity: { videoId: 'v-flac-desc' },
            selection: { videoQuality: 80, audioQuality: 30251, videoQualities: [80], audioQualities: [30251] },
          }
        }
        return {}
      }),
    }

    const pipeline = new WebPipeline(host)
    await pipeline.request('player.open', { videoId: 'v-flac-desc', partId: 'p1', quality: 80, autoplay: false })

    expect(isConfigSupported).toHaveBeenCalledTimes(1)
    const arg = isConfigSupported.mock.calls[0]?.[0]
    expect(arg?.codec).toBe('flac')
    expect(arg?.description).toBe(FLAC_STREAMINFO_48K_STEREO)
    expect(FLAC_STREAMINFO_48K_STEREO.byteLength).toBe(42)
    expect(Array.from(FLAC_STREAMINFO_48K_STEREO.slice(0, 4))).toEqual([0x66, 0x4c, 0x61, 0x43])
    expect(resolvePayloads[0]?.allowFlac).toBe(true)
    pipeline.dispose()
  })

  it('auto-falls back once with allowHevc: false when an HEVC stream fails VideoDecoder before first rendered frame', async () => {
    const mocks = installWebMediaMocks()
    const resolveCalls: Array<Record<string, unknown>> = []
    const released: string[] = []
    const host = {
      request: vi.fn(async (method: string, payload?: Record<string, unknown>) => {
        if (method === 'plugins.list') return { items: [] }
        if (method === 'media.resolve') {
          resolveCalls.push(payload ?? {})
          const isFallback = payload?.allowHevc === false
          return {
            sourceId: isFallback ? 'src-avc' : 'src-hevc',
            videoUrl: isFallback ? 'https://example.invalid/avc.m4s' : 'https://example.invalid/hevc.m4s',
            audioUrl: 'https://example.invalid/a.m4s',
            durationMs: 120_000,
            contentIdentity: { videoId: 'v-hevc' },
            selection: { videoQuality: 80, audioQuality: 30280, videoQualities: [80], audioQualities: [30280] },
            streamInfo: {
              videoQuality: 80,
              videoCodec: isFallback ? 'avc1.640028' : 'hev1.1.6.L120.90',
              videoCodecLabel: isFallback ? 'H.264' : 'HEVC',
              videoWidth: 1920,
              videoHeight: 1080,
              fps: 60,
              videoBitrateKbps: 4000,
              audioQuality: 30280,
              audioCodec: 'mp4a.40.2',
              audioCodecLabel: 'AAC',
              audioBitrateKbps: 192,
            },
          }
        }
        if (method === 'media.release') {
          released.push(String(payload?.sourceId ?? ''))
          return { released: true }
        }
        return {}
      }),
    }

    const pipeline = new WebPipeline(host)
    const opened = await pipeline.request('player.open', { videoId: 'v-hevc', partId: 'p1', quality: 80, autoplay: true })
    const worker = mocks.createdWorkers[0]!

    worker.onmessage?.({
      data: {
        type: 'failure',
        epoch: opened.epoch,
        error: 'VideoDecoder error: Unsupported configuration for hev1.1.6.L120.90',
      },
    })

    await vi.waitFor(() => expect(resolveCalls).toHaveLength(2))
    expect(resolveCalls[1]).toMatchObject({ allowHevc: false })
    await vi.waitFor(() => expect(released).toContain('src-hevc'))
    const snap = pipeline.snapshot()
    expect(snap.state).not.toBe('error')
    expect(snap.streamInfo?.videoCodec).toBe('avc1.640028')
    pipeline.dispose()
  })
})
