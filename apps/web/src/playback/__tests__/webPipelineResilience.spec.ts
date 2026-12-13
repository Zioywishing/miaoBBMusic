import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  HEALTHY_PLAY_RESET_MS,
  REFRESH_WINDOW_MS,
  WebPipeline,
  isRecoverableStreamError,
} from '@/playback/WebPipeline'

interface FakeNode {
  kind: string
  connect: (target: FakeNode) => FakeNode
  disconnect: () => void
}

function installResilienceMocks() {
  const createdWorkers: FakeWorker[] = []
  const createdWorklets: FakeAudioWorkletNode[] = []
  const createdContexts: FakeAudioContext[] = []
  let nextOpenError: string | null = null

  const makeNode = (kind: string): FakeNode => {
    const node: FakeNode = {
      kind,
      connect(target: FakeNode) {
        return target
      },
      disconnect: vi.fn(),
    }
    return node
  }

  class FakeWorker {
    onmessage: ((event: { data: any }) => void) | null = null
    onerror: ((event: any) => void) | null = null
    posted: any[] = []
    terminated = false
    constructor() {
      createdWorkers.push(this)
    }
    postMessage(message: any) {
      this.posted.push(message)
      if (message.type === 'prepare') {
        queueMicrotask(() => {
          this.onmessage?.({
            data: {
              type: 'result',
              id: message.id,
              value: { nodes: message.nodes ?? [], resolvedGraph: { nodes: [], edges: [] } },
            },
          })
        })
      } else if (message.type === 'open') {
        const err = nextOpenError
        nextOpenError = null
        queueMicrotask(() => {
          if (err) {
            this.onmessage?.({ data: { type: 'result', id: message.id, error: err } })
          } else {
            this.onmessage?.({ data: { type: 'result', id: message.id, value: { ok: true } } })
          }
        })
      } else if (['stop', 'parameters', 'activate', 'unload'].includes(message.type)) {
        queueMicrotask(() => {
          this.onmessage?.({ data: { type: 'result', id: message.id, value: { ok: true } } })
        })
      }
    }
    terminate = vi.fn(() => {
      this.terminated = true
    })
  }

  class FakeAudioContext {
    sampleRate = 48000
    currentTime = 2.0
    state: AudioContextState = 'running'
    baseLatency = 0.005
    outputLatency = 0.005
    destination = makeNode('destination')
    audioWorklet = {
      addModule: vi.fn(async () => undefined),
    }
    constructor() {
      createdContexts.push(this)
    }
    resume = vi.fn(async () => undefined)
    getOutputTimestamp = vi.fn(() => ({ contextTime: this.currentTime, performanceTime: performance.now() }))
    createAnalyser = vi.fn(() => makeNode('analyser'))
  }

  class FakeAudioWorkletNode {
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
      return target
    }
    disconnect = vi.fn()
  }

  vi.stubGlobal('Worker', FakeWorker as unknown as typeof Worker)
  vi.stubGlobal('AudioContext', FakeAudioContext as unknown as typeof AudioContext)
  vi.stubGlobal('AudioWorkletNode', FakeAudioWorkletNode as unknown as typeof AudioWorkletNode)
  vi.stubGlobal('requestAnimationFrame', vi.fn(() => 1))
  vi.stubGlobal('cancelAnimationFrame', vi.fn())

  return {
    createdWorkers,
    createdWorklets,
    createdContexts,
    setNextOpenError(err: string | null) {
      nextOpenError = err
    },
  }
}

function makeSource(
  sourceId: string,
  {
    videoQuality = 80,
    audioQuality = 30280,
    durationMs = 180_000,
  }: { videoQuality?: number; audioQuality?: number; durationMs?: number } = {},
) {
  return {
    sourceId,
    videoUrl: `https://cdn.example.invalid/${sourceId}/v.m4s`,
    audioUrl: `https://cdn.example.invalid/${sourceId}/a.m4s`,
    durationMs,
    contentIdentity: { videoId: 'BV1resilience', sourceId },
    selection: {
      videoQuality,
      audioQuality,
      videoQualities: [videoQuality],
      audioQualities: [audioQuality],
    },
    streamInfo: {
      videoQuality,
      videoCodec: 'avc1.640028',
      videoCodecLabel: 'H.264',
      videoWidth: videoQuality >= 116 ? 1920 : 1280,
      videoHeight: videoQuality >= 116 ? 1080 : 720,
      fps: videoQuality >= 116 ? 60 : 30,
      videoBitrateKbps: videoQuality >= 116 ? 5000 : 2200,
      audioQuality,
      audioCodec: audioQuality === 30251 ? 'fLaC' : 'mp4a.40.2',
      audioCodecLabel: audioQuality === 30251 ? 'FLAC' : 'AAC',
      audioBitrateKbps: audioQuality === 30251 ? 1500 : 192,
    },
  }
}

describe('WebPipeline Sprint 9 CDN Auto-Healing & Resilience', () => {
  const disposables: WebPipeline[] = []

  afterEach(() => {
    while (disposables.length > 0) {
      disposables.pop()?.dispose()
    }
    vi.unstubAllGlobals()
    vi.restoreAllMocks()
  })

  it('classifies recoverable CDN/network errors vs non-recoverable media/graph errors accurately', () => {
    expect(isRecoverableStreamError('MEDIA_HTTP_STATUS:403')).toBe(true)
    expect(isRecoverableStreamError('HTTP 410 Gone')).toBe(true)
    expect(isRecoverableStreamError('MEDIA_HTTP_STATUS:502')).toBe(true)
    expect(isRecoverableStreamError('MEDIA_HTTP_STATUS:503')).toBe(true)
    expect(isRecoverableStreamError('MEDIA_HTTP_STATUS:504')).toBe(true)
    expect(isRecoverableStreamError('TypeError: Failed to fetch')).toBe(true)
    expect(isRecoverableStreamError('NetworkError when attempting to fetch resource')).toBe(true)
    expect(isRecoverableStreamError('Load failed')).toBe(true)
    expect(isRecoverableStreamError('ERR_INTERNET_DISCONNECTED')).toBe(true)
    expect(isRecoverableStreamError('MEDIA_NETWORK_TIMEOUT')).toBe(true)

    expect(isRecoverableStreamError('MEDIA_HTTP_STATUS:404')).toBe(false)
    expect(isRecoverableStreamError('HTTP 404 Not Found')).toBe(false)
    expect(isRecoverableStreamError('HDR_DISPLAY_UNSUPPORTED')).toBe(false)
    expect(isRecoverableStreamError('AUDIO_TRACK_MISSING')).toBe(false)
    expect(isRecoverableStreamError('UNSUPPORTED_AUDIO_LAYOUT_CHANGE')).toBe(false)
    expect(isRecoverableStreamError('MEDIA_WORKER_FAILED:crash')).toBe(false)
    expect(isRecoverableStreamError('GRAPH_REVISION_CONFLICT')).toBe(false)
    expect(isRecoverableStreamError('INVALID_POSITION')).toBe(false)
    expect(isRecoverableStreamError('')).toBe(false)
  })

  it('enforces rolling 60s refresh budget (<= 2), suppresses error state during in-flight refresh, and fails on 3rd burst failure', async () => {
    const mocks = installResilienceMocks()
    let nowMs = 100_000
    let resolveCount = 0
    let pendingResolve: ((value: unknown) => void) | null = null
    const released: string[] = []

    const host = {
      request: vi.fn(async (method: string, payload?: Record<string, unknown>) => {
        if (method === 'plugins.list') return { items: [] }
        if (method === 'media.resolve') {
          resolveCount++
          if (resolveCount === 2) {
            return new Promise((resolve) => {
              pendingResolve = resolve
            })
          }
          return makeSource(`src-${resolveCount}`)
        }
        if (method === 'media.release') {
          released.push(String(payload?.sourceId ?? ''))
          return { released: true }
        }
        return {}
      }),
    }

    const pipeline = new WebPipeline(host, { now: () => nowMs })
    disposables.push(pipeline)
    const opened = await pipeline.request('player.open', {
      videoId: 'v1',
      partId: 'p1',
      quality: 80,
      autoplay: true,
    })
    expect(opened.reconnectCount).toBe(0)
    const worker = mocks.createdWorkers[0]!

    // 1st 403 failure: stays in buffering with ZERO error flash while media.resolve is in-flight!
    worker.onmessage?.({ data: { type: 'failure', epoch: opened.epoch, error: 'MEDIA_HTTP_STATUS:403' } })
    const duringRefresh = pipeline.snapshot()
    expect(duringRefresh.state).toBe('buffering')
    expect(duringRefresh.error).toBeNull()
    expect(duringRefresh.waitReason).toBe('正在重新连接')

    // Complete 1st refresh
    pendingResolve!(makeSource('src-2'))
    await vi.waitFor(() => expect(pipeline.snapshot().reconnectCount).toBe(1))
    expect(released).toContain('src-1')
    expect(pipeline.snapshot().state).not.toBe('error')

    // 2nd 403 failure 10s later (within 60s window): still within budget (2/2)
    nowMs += 10_000
    const epoch2 = pipeline.snapshot().epoch
    worker.onmessage?.({ data: { type: 'failure', epoch: epoch2, error: 'MEDIA_HTTP_STATUS:410' } })
    await vi.waitFor(() => expect(pipeline.snapshot().reconnectCount).toBe(2))
    expect(released).toContain('src-2')

    // 3rd 403 failure 10s later (still within 60s window): budget exhausted -> clean error state!
    nowMs += 10_000
    const epoch3 = pipeline.snapshot().epoch
    worker.onmessage?.({ data: { type: 'failure', epoch: epoch3, error: 'MEDIA_HTTP_STATUS:403' } })
    expect(pipeline.snapshot().state).toBe('error')
    expect(pipeline.snapshot().error).toBe('MEDIA_HTTP_STATUS:403')
    expect(resolveCount).toBe(3) // 1 initial + 2 refreshes, no 3rd refresh loop
  })

  it('resets rolling refresh budget after 30s of continuous healthy playback for multi-cycle overnight pause healing', async () => {
    const mocks = installResilienceMocks()
    let nowMs = 500_000
    let resolveCount = 0

    const host = {
      request: vi.fn(async (method: string) => {
        if (method === 'plugins.list') return { items: [] }
        if (method === 'media.resolve') {
          resolveCount++
          return makeSource(`overnight-${resolveCount}`)
        }
        return {}
      }),
    }

    const pipeline = new WebPipeline(host, { now: () => nowMs })
    disposables.push(pipeline)
    await pipeline.request('player.open', { videoId: 'v-night', partId: 'p1', quality: 80, autoplay: true })
    const worker = mocks.createdWorkers[0]!
    const worklet = mocks.createdWorklets[0]!

    for (let cycle = 1; cycle <= 4; cycle++) {
      // Simulate CDN 403 expiry
      const ep = pipeline.snapshot().epoch
      worker.onmessage?.({ data: { type: 'failure', epoch: ep, error: 'MEDIA_HTTP_STATUS:403' } })
      await vi.waitFor(() => expect(pipeline.snapshot().reconnectCount).toBe(cycle))

      // Simulate >= 30s of continuous healthy playback resetting rolling budget
      const activeEpoch = pipeline.snapshot().epoch
      worklet.port.onmessage?.({
        data: { type: 'position', epoch: activeEpoch, state: 'playing', position: cycle * 15, contextTime: 2.0 },
      })
      nowMs += HEALTHY_PLAY_RESET_MS + 1_000
      worklet.port.onmessage?.({
        data: { type: 'position', epoch: activeEpoch, state: 'playing', position: cycle * 15 + 31, contextTime: 33.0 },
      })
    }

    expect(pipeline.snapshot().reconnectCount).toBe(4)
    expect(pipeline.snapshot().state).not.toBe('error')
    expect(resolveCount).toBe(5)
  })

  it('accepts adaptive quality/bitrate drift during refresh without throwing SOURCE_SELECTION_CHANGED', async () => {
    const mocks = installResilienceMocks()
    let resolveCount = 0
    const released: string[] = []

    const host = {
      request: vi.fn(async (method: string, payload?: Record<string, unknown>) => {
        if (method === 'plugins.list') return { items: [] }
        if (method === 'media.resolve') {
          resolveCount++
          return resolveCount === 1
            ? makeSource('src-hq', { videoQuality: 116, audioQuality: 30251 })
            : makeSource('src-drift', { videoQuality: 80, audioQuality: 30280 })
        }
        if (method === 'media.release') {
          released.push(String(payload?.sourceId ?? ''))
          return { released: true }
        }
        return {}
      }),
    }

    const pipeline = new WebPipeline(host)
    disposables.push(pipeline)
    const opened = await pipeline.request('player.open', {
      videoId: 'v-drift',
      partId: 'p1',
      quality: 116,
      audioQuality: 30251,
      autoplay: true,
    })
    expect(opened.streamInfo?.videoQuality).toBe(116)
    expect(opened.streamInfo?.audioQuality).toBe(30251)

    const worker = mocks.createdWorkers[0]!
    worker.onmessage?.({ data: { type: 'failure', epoch: opened.epoch, error: 'MEDIA_HTTP_STATUS:403' } })

    await vi.waitFor(() => expect(pipeline.snapshot().reconnectCount).toBe(1))
    const snap = pipeline.snapshot()
    expect(snap.state).not.toBe('error')
    expect(snap.error).toBeNull()
    expect(snap.streamInfo?.videoQuality).toBe(80)
    expect(snap.streamInfo?.audioQuality).toBe(30280)
    expect(released).toContain('src-hq')
  })

  it('recovers automatically once on window online without error flash and supports manual play retry', async () => {
    const mocks = installResilienceMocks()
    let nowMs = 200_000
    let resolveCount = 0
    let offline = false
    let pendingOnlineResolve: ((value: unknown) => void) | null = null

    const host = {
      request: vi.fn(async (method: string) => {
        if (method === 'plugins.list') return { items: [] }
        if (method === 'media.resolve') {
          resolveCount++
          if (offline) throw Error('TypeError: Failed to fetch')
          if (resolveCount === 3) {
            return new Promise((resolve) => {
              pendingOnlineResolve = resolve
            })
          }
          return makeSource(`net-${resolveCount}`)
        }
        return {}
      }),
    }

    const pipeline = new WebPipeline(host, { now: () => nowMs })
    disposables.push(pipeline)
    const opened = await pipeline.request('player.open', {
      videoId: 'v-net',
      partId: 'p1',
      quality: 80,
      autoplay: true,
    })
    const worker = mocks.createdWorkers[0]!

    // Device goes offline: refresh attempt fails -> pipeline enters recoverable error state
    offline = true
    worker.onmessage?.({ data: { type: 'failure', epoch: opened.epoch, error: 'ERR_INTERNET_DISCONNECTED' } })
    await vi.waitFor(() => expect(pipeline.snapshot().state).toBe('error'))

    // Network comes back online -> single auto-recovery suppresses error state immediately!
    offline = false
    window.dispatchEvent(new Event('online'))
    const recoveringSnap = pipeline.snapshot()
    expect(recoveringSnap.state).toBe('buffering')
    expect(recoveringSnap.error).toBeNull()
    expect(recoveringSnap.waitReason).toBe('正在重新连接')

    await vi.waitFor(() => expect(pendingOnlineResolve).not.toBeNull())
    pendingOnlineResolve!(makeSource('net-3'))
    await vi.waitFor(() => expect(pipeline.snapshot().reconnectCount).toBe(1))
    expect(pipeline.snapshot().state).not.toBe('error')

    // Exhaust rolling window again while offline -> 2nd online event is blocked (single auto-attempt per outage)
    nowMs += REFRESH_WINDOW_MS + 1_000
    offline = true
    const ep2 = pipeline.snapshot().epoch
    worker.onmessage?.({ data: { type: 'failure', epoch: ep2, error: 'NetworkError' } })
    await vi.waitFor(() => expect(pipeline.snapshot().state).toBe('error'))

    const countBeforeSecondOnline = resolveCount
    offline = false
    window.dispatchEvent(new Event('online'))
    await Promise.resolve()
    expect(resolveCount).toBe(countBeforeSecondOnline)

    // Manual player.play retry on recoverable error succeeds cleanly!
    const resumed = await pipeline.request('player.play', {})
    expect(resumed.state).not.toBe('error')
    expect(resumed.reconnectCount).toBe(2)
  })

  it('fails non-recoverable errors (404, HDR_DISPLAY_UNSUPPORTED) immediately without retry loops', async () => {
    const mocks = installResilienceMocks()
    let resolveCount = 0
    const host = {
      request: vi.fn(async (method: string) => {
        if (method === 'plugins.list') return { items: [] }
        if (method === 'media.resolve') {
          resolveCount++
          return makeSource(`src-${resolveCount}`)
        }
        return {}
      }),
    }

    const pipeline = new WebPipeline(host)
    disposables.push(pipeline)
    const opened = await pipeline.request('player.open', {
      videoId: 'v-404',
      partId: 'p1',
      quality: 80,
      autoplay: true,
    })
    const worker = mocks.createdWorkers[0]!

    worker.onmessage?.({ data: { type: 'failure', epoch: opened.epoch, error: 'MEDIA_HTTP_STATUS:404' } })
    expect(pipeline.snapshot().state).toBe('error')
    expect(pipeline.snapshot().error).toBe('MEDIA_HTTP_STATUS:404')
    expect(resolveCount).toBe(1)

    // Online event and manual play must NOT retry a non-recoverable 404 error
    window.dispatchEvent(new Event('online'))
    await Promise.resolve()
    expect(resolveCount).toBe(1)
    await expect(pipeline.request('player.play', {})).rejects.toThrow('MEDIA_HTTP_STATUS:404')
  })

  it('recovers cleanly inside restart() catch when initial worker open hits 403 after long pause', async () => {
    const mocks = installResilienceMocks()
    let resolveCount = 0
    const host = {
      request: vi.fn(async (method: string) => {
        if (method === 'plugins.list') return { items: [] }
        if (method === 'media.resolve') {
          resolveCount++
          return makeSource(`seek-${resolveCount}`, { videoQuality: resolveCount === 1 ? 80 : 64 })
        }
        return {}
      }),
    }

    const pipeline = new WebPipeline(host)
    disposables.push(pipeline)
    await pipeline.request('player.open', { videoId: 'v-seek', partId: 'p1', quality: 80, autoplay: true })

    // Next seek open hits expired CDN 403 -> auto-refreshes with quality drift and succeeds!
    mocks.setNextOpenError('MEDIA_HTTP_STATUS:403')
    const afterSeek = await pipeline.request('player.seek', { positionMs: 42_000 })
    expect(afterSeek.state).not.toBe('error')
    expect(afterSeek.reconnectCount).toBe(1)
    expect(afterSeek.streamInfo?.videoQuality).toBe(64)
    expect(resolveCount).toBe(2)
  })

  it('returns to error state and preserves lastRecoverableFailure when manual retry fails while still offline, then recovers on window online', async () => {
    const mocks = installResilienceMocks()
    let offline = false
    let resolveCount = 0

    const host = {
      request: vi.fn(async (method: string) => {
        if (method === 'plugins.list') return { items: [] }
        if (method === 'media.resolve') {
          resolveCount++
          if (offline) throw Error('TypeError: Failed to fetch')
          return makeSource(`offline-retry-${resolveCount}`)
        }
        return {}
      }),
    }

    const pipeline = new WebPipeline(host)
    disposables.push(pipeline)
    const opened = await pipeline.request('player.open', {
      videoId: 'v-offline-retry',
      partId: 'p1',
      quality: 80,
      autoplay: true,
    })
    const worker = mocks.createdWorkers[0]!

    // Drop offline -> initial refresh fails -> recoverable error state
    offline = true
    worker.onmessage?.({ data: { type: 'failure', epoch: opened.epoch, error: 'ERR_INTERNET_DISCONNECTED' } })
    await vi.waitFor(() => expect(pipeline.snapshot().state).toBe('error'))

    // User clicks manual Retry while STILL offline -> must NOT stick in buffering!
    await expect(pipeline.request('player.play', {})).rejects.toThrow('Failed to fetch')
    const afterFailedRetry = pipeline.snapshot()
    expect(afterFailedRetry.state).toBe('error')
    expect(afterFailedRetry.error).toContain('Failed to fetch')

    // Device reconnects -> window online recovers seamlessly because lastRecoverableFailure was preserved!
    offline = false
    window.dispatchEvent(new Event('online'))
    await vi.waitFor(() => expect(pipeline.snapshot().reconnectCount).toBe(1))
    expect(pipeline.snapshot().state).not.toBe('error')
    expect(pipeline.snapshot().error).toBeNull()
  })

  it('UXO #5: removes window online and document visibilitychange listeners cleanly in dispose() across 50 instances', async () => {
    installResilienceMocks()
    const addWinSpy = vi.spyOn(window, 'addEventListener')
    const removeWinSpy = vi.spyOn(window, 'removeEventListener')
    const addDocSpy = vi.spyOn(document, 'addEventListener')
    const removeDocSpy = vi.spyOn(document, 'removeEventListener')

    const hostRequest = vi.fn(async () => ({ items: [] }))
    for (let i = 0; i < 50; i++) {
      const p = new WebPipeline({ request: hostRequest })
      p.dispose()
    }

    const addedOnline = addWinSpy.mock.calls.filter(([evt]) => evt === 'online').length
    const removedOnline = removeWinSpy.mock.calls.filter(([evt]) => evt === 'online').length
    const addedVis = addDocSpy.mock.calls.filter(([evt]) => evt === 'visibilitychange').length
    const removedVis = removeDocSpy.mock.calls.filter(([evt]) => evt === 'visibilitychange').length

    expect(addedOnline).toBe(50)
    expect(removedOnline).toBe(50)
    expect(addedVis).toBe(50)
    expect(removedVis).toBe(50)
  })
})
