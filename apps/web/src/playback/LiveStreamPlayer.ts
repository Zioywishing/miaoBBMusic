export type LiveStreamPlayerState = 'idle' | 'loading' | 'playing' | 'buffering' | 'ended' | 'error'

export interface HlsMediaSegment {
  uri: string
  durationSec: number
}

export interface ParsedHlsPlaylist {
  isMaster: boolean
  variantUrl: string | null
  initUri: string | null
  targetDurationSec: number
  mediaSequence: number
  segments: HlsMediaSegment[]
  ended: boolean
}

export interface LiveStreamPlayerOptions {
  video: HTMLVideoElement
  onStateChange?: (state: LiveStreamPlayerState) => void
  onError?: (message: string) => void
  fetchImpl?: typeof fetch
  mediaSourceCtor?: typeof MediaSource
  preferMse?: boolean
}

const FMP4_MIME_CANDIDATES = [
  'video/mp4; codecs="avc1.640028,mp4a.40.2"',
  'video/mp4; codecs="avc1.4d401f,mp4a.40.2"',
  'video/mp4; codecs="avc1.42E01E,mp4a.40.2"',
  'video/mp4',
] as const

const MAX_SEEN_SEGMENTS = 256
const BUFFER_BEHIND_MAX_SEC = 30
const LIVE_DRIFT_CATCHUP_SEC = 8
const LIVE_EDGE_TARGET_OFFSET_SEC = 2
const MAX_CONSECUTIVE_ERRORS = 4

function resolveUri(raw: string, baseUrl: string): string {
  try {
    return new URL(raw, baseUrl).href
  } catch {
    return raw
  }
}

export function parseHlsMediaPlaylist(text: string, baseUrl: string): ParsedHlsPlaylist {
  const lines = text.split(/\r?\n/).map((line) => line.trim()).filter(Boolean)
  let isMaster = false
  let variantUrl: string | null = null
  let initUri: string | null = null
  let targetDurationSec = 2
  let mediaSequence = 0
  let ended = false
  let pendingDuration = 2
  let expectVariant = false
  const segments: HlsMediaSegment[] = []

  for (const line of lines) {
    if (line.startsWith('#')) {
      if (line.startsWith('#EXT-X-STREAM-INF:')) {
        isMaster = true
        expectVariant = true
      } else if (line.startsWith('#EXT-X-TARGETDURATION:')) {
        const parsed = Number.parseFloat(line.slice('#EXT-X-TARGETDURATION:'.length))
        if (Number.isFinite(parsed) && parsed > 0) targetDurationSec = parsed
      } else if (line.startsWith('#EXT-X-MEDIA-SEQUENCE:')) {
        const parsed = Number.parseInt(line.slice('#EXT-X-MEDIA-SEQUENCE:'.length), 10)
        if (Number.isFinite(parsed) && parsed >= 0) mediaSequence = parsed
      } else if (line.startsWith('#EXT-X-MAP:')) {
        const match = /URI=(?:"([^"]+)"|([^,\s]+))/i.exec(line)
        const rawUri = match?.[1] ?? match?.[2] ?? ''
        if (rawUri) initUri = resolveUri(rawUri, baseUrl)
      } else if (line.startsWith('#EXTINF:')) {
        const rawDur = line.slice('#EXTINF:'.length).split(',')[0] ?? ''
        const parsed = Number.parseFloat(rawDur)
        pendingDuration = Number.isFinite(parsed) && parsed > 0 ? parsed : targetDurationSec
      } else if (line === '#EXT-X-ENDLIST') {
        ended = true
      }
      continue
    }

    if (expectVariant) {
      if (!variantUrl) variantUrl = resolveUri(line, baseUrl)
      expectVariant = false
      continue
    }

    segments.push({
      uri: resolveUri(line, baseUrl),
      durationSec: pendingDuration,
    })
    pendingDuration = targetDurationSec
  }

  return {
    isMaster,
    variantUrl,
    initUri,
    targetDurationSec,
    mediaSequence,
    segments,
    ended,
  }
}

export class LiveStreamPlayer {
  readonly #video: HTMLVideoElement
  readonly #onStateChange?: (state: LiveStreamPlayerState) => void
  readonly #onError?: (message: string) => void
  readonly #fetchImpl: typeof fetch
  readonly #mediaSourceCtor?: typeof MediaSource
  readonly #preferMse: boolean

  #state: LiveStreamPlayerState = 'idle'
  #disposed = false
  #generation = 0
  #playlistUrl = ''
  #abort: AbortController | null = null
  #pollTimer: ReturnType<typeof setTimeout> | null = null
  #mediaSource: MediaSource | null = null
  #sourceBuffer: SourceBuffer | null = null
  #objectUrl: string | null = null
  #seenSegments = new Set<string>()
  #lastInitUri: string | null = null
  #userPaused = false
  #consecutiveErrors = 0
  #nativeCleanup: (() => void) | null = null

  constructor(options: LiveStreamPlayerOptions) {
    this.#video = options.video
    this.#onStateChange = options.onStateChange
    this.#onError = options.onError
    this.#fetchImpl = options.fetchImpl ?? ((input, init) => fetch(input, init))
    this.#mediaSourceCtor = options.mediaSourceCtor ?? (typeof MediaSource !== 'undefined' ? MediaSource : undefined)
    this.#preferMse = Boolean(options.preferMse)
  }

  get state(): LiveStreamPlayerState {
    return this.#state
  }

  get hasActiveTimer(): boolean {
    return this.#pollTimer !== null
  }

  #setState(next: LiveStreamPlayerState) {
    if (this.#state === next) return
    this.#state = next
    this.#onStateChange?.(next)
  }

  #clearPollTimer() {
    if (this.#pollTimer !== null) {
      clearTimeout(this.#pollTimer)
      this.#pollTimer = null
    }
  }

  #resetStream() {
    this.#generation += 1
    this.#clearPollTimer()
    if (this.#abort) {
      this.#abort.abort()
      this.#abort = null
    }
    if (this.#nativeCleanup) {
      this.#nativeCleanup()
      this.#nativeCleanup = null
    }
    if (this.#sourceBuffer) {
      try {
        if (this.#mediaSource?.readyState === 'open') {
          this.#sourceBuffer.abort()
        }
      } catch {
        // Ignore abort race during teardown
      }
      this.#sourceBuffer = null
    }
    if (this.#mediaSource) {
      try {
        if (this.#mediaSource.readyState === 'open') {
          this.#mediaSource.endOfStream()
        }
      } catch {
        // Ignore teardown endOfStream errors
      }
      this.#mediaSource = null
    }
    try {
      this.#video.pause()
    } catch {
      // Ignore pause errors on detached elements
    }
    try {
      this.#video.removeAttribute('src')
      if (typeof this.#video.load === 'function') {
        this.#video.load()
      }
    } catch {
      // Ignore jsdom / detached video load quirks
    }
    if (this.#objectUrl) {
      try {
        URL.revokeObjectURL(this.#objectUrl)
      } catch {
        // Ignore revoke errors
      }
      this.#objectUrl = null
    }
    this.#seenSegments.clear()
    this.#lastInitUri = null
    this.#consecutiveErrors = 0
  }

  async load(playlistUrl: string): Promise<void> {
    if (this.#disposed) return
    this.#resetStream()
    this.#userPaused = false
    this.#playlistUrl = playlistUrl.trim()
    if (!this.#playlistUrl) {
      this.#setState('error')
      this.#onError?.('直播流地址无效')
      return
    }
    this.#setState('loading')

    const canPlayNativeHls =
      !this.#preferMse
      && typeof this.#video.canPlayType === 'function'
      && this.#video.canPlayType('application/vnd.apple.mpegurl') !== ''

    if (canPlayNativeHls) {
      this.#startNativeHls(this.#playlistUrl)
      return
    }

    await this.#startMse(this.#playlistUrl, this.#generation)
  }

  async reload(): Promise<void> {
    if (this.#disposed || !this.#playlistUrl) return
    await this.load(this.#playlistUrl)
  }

  pause(): void {
    this.#userPaused = true
    try {
      this.#video.pause()
    } catch {
      // Ignore pause errors
    }
  }

  async play(): Promise<void> {
    this.#userPaused = false
    try {
      await this.#video.play()
      if (!this.#disposed) this.#setState('playing')
    } catch {
      // Autoplay restriction handled quietly
    }
  }

  destroy(): void {
    if (this.#disposed) return
    this.#disposed = true
    this.#resetStream()
    this.#setState('idle')
  }

  #startNativeHls(url: string) {
    const onPlaying = () => {
      if (!this.#disposed) this.#setState('playing')
    }
    const onWaiting = () => {
      if (!this.#disposed) this.#setState('buffering')
    }
    const onEnded = () => {
      if (!this.#disposed) this.#setState('ended')
    }
    const onError = () => {
      if (this.#disposed) return
      this.#setState('error')
      this.#onError?.('直播流播放失败，请尝试刷新流')
    }

    this.#video.addEventListener('playing', onPlaying)
    this.#video.addEventListener('waiting', onWaiting)
    this.#video.addEventListener('ended', onEnded)
    this.#video.addEventListener('error', onError)
    this.#nativeCleanup = () => {
      this.#video.removeEventListener('playing', onPlaying)
      this.#video.removeEventListener('waiting', onWaiting)
      this.#video.removeEventListener('ended', onEnded)
      this.#video.removeEventListener('error', onError)
    }

    this.#video.src = url
    void this.#video.play().catch(() => {})
  }

  async #startMse(url: string, gen: number): Promise<void> {
    const MSCtor = this.#mediaSourceCtor
    if (!MSCtor || typeof URL === 'undefined' || typeof URL.createObjectURL !== 'function') {
      this.#setState('error')
      this.#onError?.('当前浏览器不支持直播流 MSE 解码')
      return
    }

    const mime = FMP4_MIME_CANDIDATES.find((candidate) => {
      try {
        return typeof MSCtor.isTypeSupported === 'function' ? MSCtor.isTypeSupported(candidate) : true
      } catch {
        return false
      }
    })
    if (!mime) {
      this.#setState('error')
      this.#onError?.('当前浏览器不支持 fMP4 直播封装格式')
      return
    }

    const abort = new AbortController()
    this.#abort = abort
    const ms = new MSCtor()
    this.#mediaSource = ms
    const objectUrl = URL.createObjectURL(ms)
    this.#objectUrl = objectUrl

    const opened = new Promise<void>((resolve, reject) => {
      const onOpen = () => {
        cleanup()
        resolve()
      }
      const onAbort = () => {
        cleanup()
        reject(new Error('ABORTED'))
      }
      const cleanup = () => {
        ms.removeEventListener('sourceopen', onOpen)
        abort.signal.removeEventListener('abort', onAbort)
      }
      if (ms.readyState === 'open') {
        resolve()
        return
      }
      ms.addEventListener('sourceopen', onOpen, { once: true })
      abort.signal.addEventListener('abort', onAbort, { once: true })
    })

    this.#video.src = objectUrl

    try {
      await opened
    } catch {
      return
    }

    if (this.#disposed || gen !== this.#generation || abort.signal.aborted) return

    try {
      const sb = ms.addSourceBuffer(mime)
      try {
        sb.mode = 'segments'
      } catch {
        // Some implementations keep mode read-only
      }
      this.#sourceBuffer = sb
    } catch (error) {
      this.#setState('error')
      this.#onError?.(`初始化直播缓冲区失败：${String(error)}`)
      return
    }

    void this.#pollOnce(url, gen, abort.signal)
  }

  async #waitSourceBufferIdle(sb: SourceBuffer, signal: AbortSignal): Promise<void> {
    if (!sb.updating) return
    await new Promise<void>((resolve, reject) => {
      const onEnd = () => {
        cleanup()
        resolve()
      }
      const onError = () => {
        cleanup()
        reject(new Error('SOURCE_BUFFER_ERROR'))
      }
      const onAbort = () => {
        cleanup()
        reject(new Error('ABORTED'))
      }
      const cleanup = () => {
        sb.removeEventListener('updateend', onEnd)
        sb.removeEventListener('error', onError)
        signal.removeEventListener('abort', onAbort)
      }
      sb.addEventListener('updateend', onEnd, { once: true })
      sb.addEventListener('error', onError, { once: true })
      signal.addEventListener('abort', onAbort, { once: true })
    })
  }

  async #appendBytes(sb: SourceBuffer, bytes: ArrayBuffer, signal: AbortSignal): Promise<void> {
    if (signal.aborted || this.#disposed) return
    await this.#waitSourceBufferIdle(sb, signal)
    if (signal.aborted || this.#disposed) return
    sb.appendBuffer(bytes)
    await this.#waitSourceBufferIdle(sb, signal)
  }

  async #trimBufferBehind(sb: SourceBuffer, signal: AbortSignal): Promise<void> {
    if (signal.aborted || this.#disposed) return
    const buffered = sb.buffered
    if (!buffered || buffered.length === 0) return
    const current = this.#video.currentTime
    if (!Number.isFinite(current) || current <= BUFFER_BEHIND_MAX_SEC) return
    const start = buffered.start(0)
    const trimEnd = current - BUFFER_BEHIND_MAX_SEC
    if (trimEnd - start <= 2) return
    await this.#waitSourceBufferIdle(sb, signal)
    if (signal.aborted || this.#disposed) return
    try {
      sb.remove(start, trimEnd)
      await this.#waitSourceBufferIdle(sb, signal)
    } catch {
      // Non-fatal trim race
    }
  }

  #catchUpLiveEdge(sb: SourceBuffer) {
    if (this.#userPaused || this.#video.paused) return
    const buffered = sb.buffered
    if (!buffered || buffered.length === 0) return
    const liveEdge = buffered.end(buffered.length - 1)
    const start = buffered.start(0)
    const current = this.#video.currentTime
    if (Number.isFinite(liveEdge) && liveEdge - current > LIVE_DRIFT_CATCHUP_SEC) {
      this.#video.currentTime = Math.max(start, liveEdge - LIVE_EDGE_TARGET_OFFSET_SEC)
    }
  }

  #rememberSegment(uri: string) {
    this.#seenSegments.add(uri)
    if (this.#seenSegments.size > MAX_SEEN_SEGMENTS) {
      const oldest = this.#seenSegments.values().next().value
      if (oldest !== undefined) this.#seenSegments.delete(oldest)
    }
  }

  async #pollOnce(url: string, gen: number, signal: AbortSignal): Promise<void> {
    if (this.#disposed || gen !== this.#generation || signal.aborted) return
    const sb = this.#sourceBuffer
    const ms = this.#mediaSource
    if (!sb || !ms || ms.readyState !== 'open') return

    let activeUrl = url
    let nextDelayMs = 1_500

    try {
      const res = await this.#fetchImpl(activeUrl, { signal, cache: 'no-store' })
      if (!res.ok) throw new Error(`HLS_PLAYLIST_HTTP_${res.status}`)
      const text = await res.text()
      if (this.#disposed || gen !== this.#generation || signal.aborted) return

      const playlist = parseHlsMediaPlaylist(text, activeUrl)
      if (playlist.isMaster && playlist.variantUrl) {
        activeUrl = playlist.variantUrl
        this.#playlistUrl = activeUrl
        void this.#pollOnce(activeUrl, gen, signal)
        return
      }

      nextDelayMs = Math.max(500, Math.min(4_000, Math.round((playlist.targetDurationSec * 1000) / 2)))

      if (playlist.initUri && playlist.initUri !== this.#lastInitUri) {
        const initRes = await this.#fetchImpl(playlist.initUri, { signal })
        if (!initRes.ok) throw new Error(`HLS_INIT_HTTP_${initRes.status}`)
        const initBytes = await initRes.arrayBuffer()
        if (this.#disposed || gen !== this.#generation || signal.aborted) return
        await this.#appendBytes(sb, initBytes, signal)
        this.#lastInitUri = playlist.initUri
      }

      let appendedAny = false
      for (const seg of playlist.segments) {
        if (this.#disposed || gen !== this.#generation || signal.aborted) return
        if (this.#seenSegments.has(seg.uri)) continue
        const segRes = await this.#fetchImpl(seg.uri, { signal })
        if (!segRes.ok) throw new Error(`HLS_SEG_HTTP_${segRes.status}`)
        const segBytes = await segRes.arrayBuffer()
        if (this.#disposed || gen !== this.#generation || signal.aborted) return
        await this.#appendBytes(sb, segBytes, signal)
        this.#rememberSegment(seg.uri)
        appendedAny = true
      }

      if (appendedAny) {
        await this.#trimBufferBehind(sb, signal)
        this.#catchUpLiveEdge(sb)
        if (!this.#userPaused && this.#video.paused) {
          void this.#video.play().catch(() => {})
        }
        if (!this.#disposed && gen === this.#generation) {
          this.#setState('playing')
        }
      }

      this.#consecutiveErrors = 0

      if (playlist.ended) {
        if (ms.readyState === 'open') {
          await this.#waitSourceBufferIdle(sb, signal)
          try {
            ms.endOfStream()
          } catch {
            // Ignore endOfStream race
          }
        }
        this.#setState('ended')
        return
      }
    } catch (error) {
      if (this.#disposed || gen !== this.#generation || signal.aborted) return
      this.#consecutiveErrors += 1
      if (this.#consecutiveErrors >= MAX_CONSECUTIVE_ERRORS) {
        this.#setState('error')
        this.#onError?.(`直播流中断：${error instanceof Error ? error.message : String(error)}`)
        return
      }
      this.#setState('buffering')
      nextDelayMs = Math.min(4_000, 700 * 2 ** (this.#consecutiveErrors - 1))
    }

    if (this.#disposed || gen !== this.#generation || signal.aborted) return
    this.#clearPollTimer()
    this.#pollTimer = setTimeout(() => {
      this.#pollTimer = null
      void this.#pollOnce(activeUrl, gen, signal)
    }, nextDelayMs)
  }
}
