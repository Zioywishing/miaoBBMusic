import { afterEach, describe, expect, it, vi } from 'vitest'
import { LiveStreamPlayer, parseHlsMediaPlaylist } from '@/playback/LiveStreamPlayer'
import { WebPipeline } from '@/playback/WebPipeline'

class FakeTimeRanges {
  readonly #ranges: Array<[number, number]>
  constructor(ranges: Array<[number, number]>) {
    this.#ranges = ranges
  }
  get length(): number {
    return this.#ranges.length
  }
  start(index: number): number {
    return this.#ranges[index]![0]
  }
  end(index: number): number {
    return this.#ranges[index]![1]
  }
}

class FakeSourceBuffer extends EventTarget {
  mode: AppendMode = 'segments'
  updating = false
  appended: number[] = []
  removed: Array<[number, number]> = []
  ranges: Array<[number, number]> = []

  get buffered(): TimeRanges {
    return new FakeTimeRanges(this.ranges) as unknown as TimeRanges
  }

  appendBuffer(data: BufferSource) {
    this.updating = true
    const len = data instanceof ArrayBuffer ? data.byteLength : data.byteLength
    this.appended.push(len)
    queueMicrotask(() => {
      this.updating = false
      this.dispatchEvent(new Event('updateend'))
    })
  }

  remove(start: number, end: number) {
    this.updating = true
    this.removed.push([start, end])
    queueMicrotask(() => {
      this.updating = false
      this.dispatchEvent(new Event('updateend'))
    })
  }

  abort = vi.fn()
}

class FakeMediaSource extends EventTarget {
  static isTypeSupported = vi.fn(() => true)
  readyState: ReadyState = 'closed'
  sourceBuffers: FakeSourceBuffer[] = []
  endOfStream = vi.fn(() => {
    this.readyState = 'ended'
  })

  addSourceBuffer = vi.fn((_mime: string) => {
    const sb = new FakeSourceBuffer()
    this.sourceBuffers.push(sb)
    return sb as unknown as SourceBuffer
  })

  open() {
    this.readyState = 'open'
    this.dispatchEvent(new Event('sourceopen'))
  }
}

describe('parseHlsMediaPlaylist', () => {
  it('parses EXT-X-MAP, target duration, media sequence, relative segment URIs, and ENDLIST', () => {
    const m3u8 = [
      '#EXTM3U',
      '#EXT-X-VERSION:7',
      '#EXT-X-TARGETDURATION:3',
      '#EXT-X-MEDIA-SEQUENCE:42',
      '#EXT-X-MAP:URI="/live-hls/tok/seg/init.m4s"',
      '#EXTINF:2.0,',
      'seg/100.m4s',
      '#EXTINF:2.0,',
      'seg/101.m4s',
      '#EXT-X-ENDLIST',
    ].join('\n')

    const parsed = parseHlsMediaPlaylist(m3u8, 'http://127.0.0.1:9000/live-hls/tok/playlist.m3u8')
    expect(parsed.isMaster).toBe(false)
    expect(parsed.targetDurationSec).toBe(3)
    expect(parsed.mediaSequence).toBe(42)
    expect(parsed.initUri).toBe('http://127.0.0.1:9000/live-hls/tok/seg/init.m4s')
    expect(parsed.segments).toEqual([
      { uri: 'http://127.0.0.1:9000/live-hls/tok/seg/100.m4s', durationSec: 2 },
      { uri: 'http://127.0.0.1:9000/live-hls/tok/seg/101.m4s', durationSec: 2 },
    ])
    expect(parsed.ended).toBe(true)
  })

  it('extracts first variant URL from master playlist', () => {
    const master = [
      '#EXTM3U',
      '#EXT-X-STREAM-INF:BANDWIDTH=3000000',
      'sub/index.m3u8',
    ].join('\n')
    const parsed = parseHlsMediaPlaylist(master, 'http://127.0.0.1:9000/live-hls/tok/master.m3u8')
    expect(parsed.isMaster).toBe(true)
    expect(parsed.variantUrl).toBe('http://127.0.0.1:9000/live-hls/tok/sub/index.m3u8')
  })
})

describe('LiveStreamPlayer (Zero-Dep MSE & Native HLS)', () => {
  const originalCreateObjectURL = URL.createObjectURL
  const originalRevokeObjectURL = URL.revokeObjectURL

  afterEach(() => {
    vi.useRealTimers()
    URL.createObjectURL = originalCreateObjectURL
    URL.revokeObjectURL = originalRevokeObjectURL
  })

  it('appends init + unseen segments, trims >30s history, catches up >8s drift, and tears down cleanly on destroy()', async () => {
    vi.useFakeTimers()
    const createdMs: FakeMediaSource[] = []
    class TrackedMediaSource extends FakeMediaSource {
      constructor() {
        super()
        createdMs.push(this)
      }
    }

    const revoked: string[] = []
    URL.createObjectURL = vi.fn(() => 'blob:mock-live-ms')
    URL.revokeObjectURL = vi.fn((url: string) => {
      revoked.push(url)
    })

    const playlistV1 = [
      '#EXTM3U',
      '#EXT-X-TARGETDURATION:2',
      '#EXT-X-MAP:URI="seg/init"',
      '#EXTINF:2.0,',
      'seg/1',
      '#EXTINF:2.0,',
      'seg/2',
    ].join('\n')

    const playlistV2 = [
      '#EXTM3U',
      '#EXT-X-TARGETDURATION:2',
      '#EXT-X-MAP:URI="seg/init"',
      '#EXTINF:2.0,',
      'seg/2',
      '#EXTINF:2.0,',
      'seg/3',
    ].join('\n')

    let playlistCalls = 0
    const fetchedUrls: string[] = []
    const fetchMock = vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input)
      fetchedUrls.push(url)
      if (url.endsWith('playlist.m3u8')) {
        playlistCalls += 1
        const body = playlistCalls === 1 ? playlistV1 : playlistV2
        return new Response(body, { status: 200 })
      }
      if (url.endsWith('seg/init')) return new Response(new Uint8Array(64), { status: 200 })
      return new Response(new Uint8Array(128), { status: 200 })
    })

    const video = document.createElement('video')
    Object.defineProperty(video, 'canPlayType', { value: vi.fn(() => ''), configurable: true })
    Object.defineProperty(video, 'readyState', { value: 4, configurable: true })
    Object.defineProperty(video, 'play', { value: vi.fn(async () => undefined), configurable: true })
    Object.defineProperty(video, 'pause', { value: vi.fn(), configurable: true })
    Object.defineProperty(video, 'load', { value: vi.fn(), configurable: true })

    const states: string[] = []
    const player = new LiveStreamPlayer({
      video,
      fetchImpl: fetchMock as unknown as typeof fetch,
      mediaSourceCtor: TrackedMediaSource as unknown as typeof MediaSource,
      onStateChange: (s) => states.push(s),
    })

    const loadPromise = player.load('http://127.0.0.1:9000/live-hls/tok/playlist.m3u8')
    expect(createdMs).toHaveLength(1)
    createdMs[0]!.open()
    await loadPromise
    await vi.advanceTimersByTimeAsync(10)

    const sb = createdMs[0]!.sourceBuffers[0]!
    // init (64) + seg/1 (128) + seg/2 (128)
    expect(sb.appended).toEqual([64, 128, 128])
    expect(states).toContain('playing')
    expect(player.hasActiveTimer).toBe(true)

    // Simulate buffered range [0, 60] while currentTime = 45 (>30s behind & >8s drift)
    sb.ranges = [[0, 60]]
    Object.defineProperty(video, 'paused', { value: false, configurable: true })
    video.currentTime = 45

    // Advance to next poll (1000ms) -> only seg/3 is new; seg/2 is skipped
    await vi.advanceTimersByTimeAsync(1_100)
    expect(sb.appended).toEqual([64, 128, 128, 128])
    expect(sb.removed).toEqual([[0, 15]])
    expect(video.currentTime).toBe(58) // liveEdge 60 - 2

    // Destroy tears down poll timer, objectUrl, and MediaSource cleanly
    player.destroy()
    expect(player.hasActiveTimer).toBe(false)
    expect(player.state).toBe('idle')
    expect(revoked).toContain('blob:mock-live-ms')
    expect(createdMs[0]!.endOfStream).toHaveBeenCalled()

    const countBefore = fetchMock.mock.calls.length
    await vi.advanceTimersByTimeAsync(10_000)
    expect(fetchMock.mock.calls.length).toBe(countBefore)
  })

  it('uses native HLS fast path when video.canPlayType supports application/vnd.apple.mpegurl', async () => {
    const video = document.createElement('video')
    Object.defineProperty(video, 'canPlayType', { value: vi.fn(() => 'maybe'), configurable: true })
    const playSpy = vi.fn(async () => undefined)
    Object.defineProperty(video, 'play', { value: playSpy, configurable: true })
    Object.defineProperty(video, 'pause', { value: vi.fn(), configurable: true })
    Object.defineProperty(video, 'load', { value: vi.fn(), configurable: true })

    const player = new LiveStreamPlayer({ video })
    await player.load('http://127.0.0.1:9000/live-hls/tok/playlist.m3u8')
    expect(video.src).toContain('/live-hls/tok/playlist.m3u8')
    expect(playSpy).toHaveBeenCalledTimes(1)
    player.destroy()
  })

  it('forces MSE fMP4 for hls-fmp4 even when Android WebView reports canPlayType(mpegurl) === maybe, and probes HEVC MIME for hevc codec', async () => {
    const probedMimes: string[] = []
    const createdMs: FakeMediaSource[] = []
    class AndroidFakeMediaSource extends FakeMediaSource {
      static override isTypeSupported = vi.fn((mime?: string) => {
        if (mime) probedMimes.push(mime)
        return true
      })
      constructor() {
        super()
        createdMs.push(this)
      }
    }
    URL.createObjectURL = vi.fn(() => 'blob:android-mse-fmp4')
    URL.revokeObjectURL = vi.fn()

    const video = document.createElement('video')
    // Simulate Android WebView false-positive canPlayType('application/vnd.apple.mpegurl') === 'maybe'
    Object.defineProperty(video, 'canPlayType', { value: vi.fn(() => 'maybe'), configurable: true })
    Object.defineProperty(video, 'play', { value: vi.fn(async () => undefined), configurable: true })
    Object.defineProperty(video, 'pause', { value: vi.fn(), configurable: true })
    Object.defineProperty(video, 'load', { value: vi.fn(), configurable: true })

    const fetchMock = vi.fn(async () => new Response('#EXTM3U\n#EXT-X-TARGETDURATION:2\n', { status: 200 }))
    const player = new LiveStreamPlayer({
      video,
      fetchImpl: fetchMock as unknown as typeof fetch,
      mediaSourceCtor: AndroidFakeMediaSource as unknown as typeof MediaSource,
    })

    const loadP = player.open('http://127.0.0.1:9000/live-hls/tok/playlist.m3u8', {
      streamKind: 'hls-fmp4',
      codec: 'hevc',
    })
    expect(createdMs).toHaveLength(1)
    expect(video.src).toBe('blob:android-mse-fmp4')
    expect(probedMimes[0]).toMatch(/hvc1|hev1/i)
    createdMs[0]!.open()
    await loadP
    player.destroy()
  })

  it('enforces 10s startup timeout on native hls-ts (cleared on playing) and emits LIVE_FORMAT_UNSUPPORTED on non-native desktop or flv', async () => {
    vi.useFakeTimers()

    // 1. Desktop Chromium (canPlayType === '') on hls-ts -> immediate LIVE_FORMAT_UNSUPPORTED (never feeds TS to MP4 MSE!)
    const desktopVideo = document.createElement('video')
    Object.defineProperty(desktopVideo, 'canPlayType', { value: vi.fn(() => ''), configurable: true })
    Object.defineProperty(desktopVideo, 'play', { value: vi.fn(async () => undefined), configurable: true })
    Object.defineProperty(desktopVideo, 'pause', { value: vi.fn(), configurable: true })
    Object.defineProperty(desktopVideo, 'load', { value: vi.fn(), configurable: true })

    const desktopErrors: Array<{ message: string; code?: string }> = []
    const desktopPlayer = new LiveStreamPlayer({
      video: desktopVideo,
      mediaSourceCtor: FakeMediaSource as unknown as typeof MediaSource,
      onError: (message, code) => desktopErrors.push({ message, code }),
    })
    await desktopPlayer.load('http://127.0.0.1:9000/live-hls/ts/playlist.m3u8', { streamKind: 'hls-ts' })
    expect(desktopErrors).toHaveLength(1)
    expect(desktopErrors[0]!.code).toBe('LIVE_FORMAT_UNSUPPORTED')
    expect(desktopErrors[0]!.message).not.toMatch(/HLS_|MSE|fmp4|ts/i)

    // FLV also emits LIVE_FORMAT_UNSUPPORTED immediately
    await desktopPlayer.load('http://127.0.0.1:9000/live-flv/stream.flv', { streamKind: 'flv' })
    expect(desktopErrors[1]!.code).toBe('LIVE_FORMAT_UNSUPPORTED')
    desktopPlayer.destroy()

    // 2. Native hls-ts -> 10s timeout emits LIVE_PLAYBACK_TIMEOUT and cleans up timer
    const nativeVideo = document.createElement('video')
    Object.defineProperty(nativeVideo, 'canPlayType', { value: vi.fn(() => 'maybe'), configurable: true })
    Object.defineProperty(nativeVideo, 'play', { value: vi.fn(async () => undefined), configurable: true })
    Object.defineProperty(nativeVideo, 'pause', { value: vi.fn(), configurable: true })
    Object.defineProperty(nativeVideo, 'load', { value: vi.fn(), configurable: true })

    const nativeErrors: Array<{ message: string; code?: string }> = []
    const nativePlayer = new LiveStreamPlayer({
      video: nativeVideo,
      onError: (message, code) => nativeErrors.push({ message, code }),
    })
    await nativePlayer.load('http://127.0.0.1:9000/live-hls/ts/playlist.m3u8', { streamKind: 'hls-ts' })
    expect(nativePlayer.hasActiveTimer).toBe(true)
    await vi.advanceTimersByTimeAsync(9_999)
    expect(nativeErrors).toHaveLength(0)
    await vi.advanceTimersByTimeAsync(2)
    expect(nativeErrors).toHaveLength(1)
    expect(nativeErrors[0]!.code).toBe('LIVE_PLAYBACK_TIMEOUT')
    expect(nativePlayer.hasActiveTimer).toBe(false)

    // Receiving 'playing' before 10s clears timeout cleanly
    await nativePlayer.load('http://127.0.0.1:9000/live-hls/ts/playlist.m3u8', { streamKind: 'hls-ts' })
    nativeVideo.dispatchEvent(new Event('playing'))
    expect(nativePlayer.hasActiveTimer).toBe(false)
    await vi.advanceTimersByTimeAsync(15_000)
    expect(nativeErrors).toHaveLength(1)
    nativePlayer.destroy()
  })

  it('emits clean Chinese LIVE_STREAM_HTTP_ERROR without leaking raw HLS_PLAYLIST_HTTP_ tokens', async () => {
    vi.useFakeTimers()
    URL.createObjectURL = vi.fn(() => 'blob:err-ms')
    URL.revokeObjectURL = vi.fn()
    const createdMs: FakeMediaSource[] = []
    class ErrFakeMs extends FakeMediaSource {
      constructor() {
        super()
        createdMs.push(this)
      }
    }
    const video = document.createElement('video')
    Object.defineProperty(video, 'canPlayType', { value: vi.fn(() => ''), configurable: true })
    Object.defineProperty(video, 'play', { value: vi.fn(async () => undefined), configurable: true })
    Object.defineProperty(video, 'pause', { value: vi.fn(), configurable: true })
    Object.defineProperty(video, 'load', { value: vi.fn(), configurable: true })

    const errors: Array<{ message: string; code?: string }> = []
    const player = new LiveStreamPlayer({
      video,
      fetchImpl: vi.fn(async () => new Response('Not Found', { status: 404 })) as unknown as typeof fetch,
      mediaSourceCtor: ErrFakeMs as unknown as typeof MediaSource,
      onError: (message, code) => errors.push({ message, code }),
    })

    const loadP = player.load('http://127.0.0.1:9000/live-hls/tok/playlist.m3u8', { streamKind: 'hls-fmp4' })
    createdMs[0]!.open()
    await loadP
    await vi.advanceTimersByTimeAsync(20_000)

    expect(errors).toHaveLength(1)
    expect(errors[0]!.code).toBe('LIVE_STREAM_HTTP_ERROR')
    expect(errors[0]!.message).not.toMatch(/HLS_PLAYLIST_HTTP_|HTTP_|Error:/i)
    player.destroy()
  })

  it('never fakes playing when MSE appends undecodable segments (readyState === 0) and fires LIVE_PLAYBACK_TIMEOUT or LIVE_BUFFER_ERROR on video decode failure (S20-UX1-02)', async () => {
    vi.useFakeTimers()
    URL.createObjectURL = vi.fn(() => 'blob:corrupt-mse')
    URL.revokeObjectURL = vi.fn()
    const createdMs: FakeMediaSource[] = []
    class CorruptFakeMs extends FakeMediaSource {
      constructor() {
        super()
        createdMs.push(this)
      }
    }
    const playlist = [
      '#EXTM3U',
      '#EXT-X-TARGETDURATION:2',
      '#EXT-X-MAP:URI="seg/init.m4s"',
      '#EXTINF:2.0,',
      'seg/bad1.m4s',
    ].join('\n')
    const fetchMock = vi.fn(async (input: RequestInfo | URL) => {
      if (String(input).endsWith('playlist.m3u8')) return new Response(playlist, { status: 200 })
      return new Response(new Uint8Array([0xde, 0xad, 0xbe, 0xef]), { status: 200 })
    })

    // Case A: silent drop (readyState remains 0) -> never reports playing, fails on startup watchdog timeout
    const videoA = document.createElement('video')
    Object.defineProperty(videoA, 'canPlayType', { value: vi.fn(() => ''), configurable: true })
    Object.defineProperty(videoA, 'readyState', { value: 0, configurable: true })
    Object.defineProperty(videoA, 'play', { value: vi.fn(async () => undefined), configurable: true })
    Object.defineProperty(videoA, 'pause', { value: vi.fn(), configurable: true })
    Object.defineProperty(videoA, 'load', { value: vi.fn(), configurable: true })

    const statesA: string[] = []
    const errorsA: Array<{ message: string; code?: string }> = []
    const playerA = new LiveStreamPlayer({
      video: videoA,
      fetchImpl: fetchMock as unknown as typeof fetch,
      mediaSourceCtor: CorruptFakeMs as unknown as typeof MediaSource,
      nativeStartupTimeoutMs: 6_000,
      onStateChange: (st) => statesA.push(st),
      onError: (message, code) => errorsA.push({ message, code }),
    })

    const loadA = playerA.load('http://127.0.0.1:9000/live-hls/bad/playlist.m3u8', { streamKind: 'hls-fmp4' })
    createdMs[0]!.open()
    await loadA
    await vi.advanceTimersByTimeAsync(2_000)
    expect(statesA).not.toContain('playing')
    expect(errorsA).toHaveLength(0)

    await vi.advanceTimersByTimeAsync(4_500)
    expect(errorsA).toHaveLength(1)
    expect(errorsA[0]!.code).toBe('LIVE_PLAYBACK_TIMEOUT')
    expect(playerA.hasActiveTimer).toBe(false)
    playerA.destroy()

    // Case B: <video> error event during MSE decode -> immediate LIVE_BUFFER_ERROR & clean timer teardown
    const videoB = document.createElement('video')
    Object.defineProperty(videoB, 'canPlayType', { value: vi.fn(() => ''), configurable: true })
    Object.defineProperty(videoB, 'readyState', { value: 0, configurable: true })
    Object.defineProperty(videoB, 'play', { value: vi.fn(async () => undefined), configurable: true })
    Object.defineProperty(videoB, 'pause', { value: vi.fn(), configurable: true })
    Object.defineProperty(videoB, 'load', { value: vi.fn(), configurable: true })

    const errorsB: Array<{ message: string; code?: string }> = []
    const playerB = new LiveStreamPlayer({
      video: videoB,
      fetchImpl: fetchMock as unknown as typeof fetch,
      mediaSourceCtor: CorruptFakeMs as unknown as typeof MediaSource,
      onError: (message, code) => errorsB.push({ message, code }),
    })
    const loadB = playerB.load('http://127.0.0.1:9000/live-hls/bad2/playlist.m3u8', { streamKind: 'hls-fmp4' })
    createdMs[1]!.open()
    await loadB
    videoB.dispatchEvent(new Event('error'))
    expect(errorsB).toHaveLength(1)
    expect(errorsB[0]!.code).toBe('LIVE_BUFFER_ERROR')
    expect(playerB.hasActiveTimer).toBe(false)
    playerB.destroy()
  })
})

describe('WebPipeline Sprint 13 offline audioOnly & captureFramePng()', () => {
  it('returns null from captureFramePng() when no frame rendered or when source is audioOnly, and returns PNG Blob when frame exists', async () => {
    const transport = {
      request: vi.fn(async () => ({})),
      subscribe: vi.fn(() => () => undefined),
    }
    const pipeline = new WebPipeline(transport as never)

    // No canvas attached -> null
    expect(await pipeline.captureFramePng()).toBeNull()

    const canvas = document.createElement('canvas')
    canvas.width = 1280
    canvas.height = 720
    const fakePng = new Blob([new Uint8Array([137, 80, 78, 71])], { type: 'image/png' })
    canvas.toBlob = vi.fn((cb: BlobCallback) => cb(fakePng))
    pipeline.attach(canvas)

    // Still 0 rendered frames -> null
    expect(await pipeline.captureFramePng()).toBeNull()

    // Simulate rendered video frame
    ;(pipeline as any).value.renderedFrames = 1
    const captured = await pipeline.captureFramePng()
    expect(captured).toBe(fakePng)

    // Offline audio-only source exposes offline & audioOnly on snapshot and blocks captureFramePng()
    ;(pipeline as any).source = {
      sourceId: 'offline-1',
      videoUrl: '',
      audioUrl: 'http://127.0.0.1:9000/media/audio.m4s',
      offline: true,
      audioOnly: true,
    }
    expect(pipeline.isOffline).toBe(true)
    expect(pipeline.isAudioOnly).toBe(true)
    const snap = pipeline.snapshot()
    expect(snap.offline).toBe(true)
    expect(snap.audioOnly).toBe(true)
    expect(snap.streamInfo?.offline).toBe(true)
    expect(snap.streamInfo?.audioOnly).toBe(true)
    expect(await pipeline.captureFramePng()).toBeNull()

    pipeline.dispose()
  })
})
