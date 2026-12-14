import type { LiveStreamKind } from '@/types/live'

export type LiveStreamPlayerState = 'idle' | 'loading' | 'playing' | 'buffering' | 'ended' | 'error'

export type LiveStreamErrorCode =
  | 'LIVE_FORMAT_UNSUPPORTED'
  | 'LIVE_STREAM_HTTP_ERROR'
  | 'LIVE_BUFFER_ERROR'
  | 'LIVE_PLAYBACK_TIMEOUT'
  | 'LIVE_STREAM_INVALID'

export interface LiveStreamLoadOptions {
  streamKind?: LiveStreamKind
  codec?: string
}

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
  onError?: (message: string, code?: LiveStreamErrorCode) => void
  fetchImpl?: typeof fetch
  mediaSourceCtor?: typeof MediaSource
  preferMse?: boolean
  nativeStartupTimeoutMs?: number
}

const FMP4_AVC_MIME_CANDIDATES = [
  'video/mp4; codecs="avc1.64002a,mp4a.40.2"',
  'video/mp4; codecs="avc1.640028,mp4a.40.2"',
  'video/mp4; codecs="avc1.4d401f,mp4a.40.2"',
  'video/mp4; codecs="avc1.42E01E,mp4a.40.2"',
  'video/mp4',
] as const

const FMP4_HEVC_MIME_CANDIDATES = [
  'video/mp4; codecs="hvc1.1.6.L120.90,mp4a.40.2"',
  'video/mp4; codecs="hev1.1.6.L120.90,mp4a.40.2"',
  'video/mp4; codecs="hvc1.1.6.L93.B0,mp4a.40.2"',
  'video/mp4; codecs="hev1.1.6.L93.B0,mp4a.40.2"',
] as const

const LIVE_ERROR_MESSAGES: Record<LiveStreamErrorCode, string> = {
  LIVE_FORMAT_UNSUPPORTED: '当前线路格式暂不兼容，正在切换其他线路',
  LIVE_STREAM_HTTP_ERROR: '直播流暂时中断，请尝试切换线路或刷新',
  LIVE_BUFFER_ERROR: '直播流暂时中断，请尝试切换线路或刷新',
  LIVE_PLAYBACK_TIMEOUT: '直播流连接超时，请刷新或切换线路',
  LIVE_STREAM_INVALID: '直播流地址无效',
}

const MAX_SEEN_SEGMENTS = 256
const BUFFER_BEHIND_MAX_SEC = 30
const LIVE_DRIFT_CATCHUP_SEC = 8
const LIVE_EDGE_TARGET_OFFSET_SEC = 2
const MAX_CONSECUTIVE_ERRORS = 4
const DEFAULT_NATIVE_STARTUP_TIMEOUT_MS = 10_000

class LiveStreamInternalError extends Error {
  readonly code: LiveStreamErrorCode
  constructor(code: LiveStreamErrorCode) {
    super(code)
    this.code = code
  }
}

export function canPlayNativeHls(video?: HTMLVideoElement | null): boolean {
  let probe: HTMLVideoElement | null = video ?? null
  if (!probe && typeof document !== 'undefined') {
    try {
      probe = document.createElement('video')
    } catch {
      probe = null
    }
  }
  if (!probe || typeof probe.canPlayType !== 'function') return false
  try {
    return probe.canPlayType('application/vnd.apple.mpegurl') !== ''
  } catch {
    return false
  }
}

export function resolveMseFmp4Mime(
  codec?: string,
  mediaSourceCtor?: typeof MediaSource,
): string | null {
  const MSCtor =
    mediaSourceCtor ?? (typeof MediaSource !== 'undefined' ? MediaSource : undefined)
  if (!MSCtor || typeof URL === 'undefined' || typeof URL.createObjectURL !== 'function') {
    return null
  }
  const normalizedCodec = (codec ?? '').trim().toLowerCase()
  const isHevc = normalizedCodec.includes('hevc') || normalizedCodec.includes('h265') || normalizedCodec.includes('hvc')
  const candidates = isHevc ? FMP4_HEVC_MIME_CANDIDATES : FMP4_AVC_MIME_CANDIDATES
  for (const candidate of candidates) {
    try {
      if (typeof MSCtor.isTypeSupported !== 'function' || MSCtor.isTypeSupported(candidate)) {
        return candidate
      }
    } catch {
      // Ignore MIME probe errors and test next candidate
    }
  }
  return null
}

export function isMseFmp4Supported(
  codec?: string,
  mediaSourceCtor?: typeof MediaSource,
): boolean {
  return resolveMseFmp4Mime(codec, mediaSourceCtor) !== null
}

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
        const match = /URI=(?:"([^"]+)"|'([^']+)'|([^,\s]+))/i.exec(line)
        const rawUri = match?.[1] ?? match?.[2] ?? match?.[3] ?? ''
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
  readonly #onError?: (message: string, code?: LiveStreamErrorCode) => void
  readonly #fetchImpl: typeof fetch
  readonly #mediaSourceCtor?: typeof MediaSource
  readonly #preferMse: boolean
  readonly #nativeStartupTimeoutMs: number

  #state: LiveStreamPlayerState = 'idle'
  #disposed = false
  #generation = 0
  #playlistUrl = ''
  #loadOptions: LiveStreamLoadOptions = { streamKind: 'hls-fmp4' }
  #mediaSource: MediaSource | null = null
  #sourceBuffer: SourceBuffer | null = null
  #objectUrl: string | null = null
  #abort: AbortController | null = null
  #pollTimer: ReturnType<typeof setTimeout> | null = null
  #nativeTimeoutTimer: ReturnType<typeof setTimeout> | null = null
  #nativeCleanup: (() => void) | null = null
  #seenSegments = new Set<string>()
  #lastInitUri: string | null = null
  #consecutiveErrors = 0
  #userPaused = false
  #hasPlayedFirstFrame = false
  #triedNativeFallback = false

  constructor(options: LiveStreamPlayerOptions) {
    this.#video = options.video
    this.#onStateChange = options.onStateChange
    this.#onError = options.onError
    this.#fetchImpl = options.fetchImpl ?? globalThis.fetch.bind(globalThis)
    this.#mediaSourceCtor =
      options.mediaSourceCtor ?? (typeof MediaSource !== 'undefined' ? MediaSource : undefined)
    this.#preferMse = Boolean(options.preferMse)
    this.#nativeStartupTimeoutMs = Math.max(
      500,
      options.nativeStartupTimeoutMs ?? DEFAULT_NATIVE_STARTUP_TIMEOUT_MS,
    )
  }

  get state(): LiveStreamPlayerState {
    return this.#state
  }

  get hasActiveTimer(): boolean {
    return this.#pollTimer !== null || this.#nativeTimeoutTimer !== null
  }

  #setState(next: LiveStreamPlayerState) {
    if (this.#state === next) return
    this.#state = next
    this.#onStateChange?.(next)
  }

  #fail(code: LiveStreamErrorCode) {
    if (this.#disposed) return
    this.#clearPollTimer()
    this.#clearNativeTimeout()
    this.#setState('error')
    this.#onError?.(LIVE_ERROR_MESSAGES[code], code)
  }

  #clearPollTimer() {
    if (this.#pollTimer !== null) {
      clearTimeout(this.#pollTimer)
      this.#pollTimer = null
    }
  }

  #clearNativeTimeout() {
    if (this.#nativeTimeoutTimer !== null) {
      clearTimeout(this.#nativeTimeoutTimer)
      this.#nativeTimeoutTimer = null
    }
  }

  #resetStream() {
    this.#generation += 1
    this.#clearPollTimer()
    this.#clearNativeTimeout()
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
    this.#hasPlayedFirstFrame = false
  }

  async open(playlistUrl: string, options: LiveStreamLoadOptions = {}): Promise<void> {
    await this.load(playlistUrl, options)
  }

  async load(playlistUrl: string, options: LiveStreamLoadOptions = {}): Promise<void> {
    if (this.#disposed) return
    this.#resetStream()
    this.#userPaused = false
    this.#triedNativeFallback = false
    this.#playlistUrl = playlistUrl.trim()
    const streamKind: LiveStreamKind = options.streamKind ?? 'hls-fmp4'
    const codec = options.codec?.trim() || undefined
    this.#loadOptions = { streamKind, codec }

    if (!this.#playlistUrl) {
      this.#fail('LIVE_STREAM_INVALID')
      return
    }
    this.#setState('loading')

    const gen = this.#generation

    // FLV cannot be decoded directly by HTML5 <video> or MP4 MSE
    if (streamKind === 'flv') {
      this.#fail('LIVE_FORMAT_UNSUPPORTED')
      return
    }

    // HLS-TS: ONLY use native HLS (<video>) when supported; NEVER feed TS into MP4 SourceBuffer
    if (streamKind === 'hls-ts') {
      if (!this.#preferMse && canPlayNativeHls(this.#video)) {
        this.#startNativeHls(this.#playlistUrl, gen)
        return
      }
      this.#fail('LIVE_FORMAT_UNSUPPORTED')
      return
    }

    // HLS-fMP4 (default): ALWAYS prefer MSE fMP4 when MediaSource supports it (bypasses Android WebView native HLS false-positive trap!)
    const mime = resolveMseFmp4Mime(codec, this.#mediaSourceCtor)
    if (mime) {
      await this.#startMse(this.#playlistUrl, gen, mime)
      return
    }

    if (!this.#preferMse && canPlayNativeHls(this.#video)) {
      this.#startNativeHls(this.#playlistUrl, gen)
      return
    }

    this.#fail('LIVE_FORMAT_UNSUPPORTED')
  }

  async reload(): Promise<void> {
    if (this.#disposed || !this.#playlistUrl) return
    await this.load(this.#playlistUrl, this.#loadOptions)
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

  #tryNativeFallbackBeforeFirstFrame(url: string, gen: number): boolean {
    if (
      this.#disposed
      || gen !== this.#generation
      || this.#hasPlayedFirstFrame
      || this.#triedNativeFallback
      || this.#preferMse
      || this.#loadOptions.streamKind !== 'hls-fmp4'
      || !canPlayNativeHls(this.#video)
    ) {
      return false
    }
    this.#triedNativeFallback = true
    this.#resetStream()
    this.#setState('loading')
    this.#startNativeHls(url, this.#generation)
    return true
  }

  #startNativeHls(url: string, gen: number) {
    const markStarted = () => {
      if (this.#disposed || gen !== this.#generation) return
      this.#hasPlayedFirstFrame = true
      this.#clearNativeTimeout()
    }
    const onPlaying = () => {
      markStarted()
      if (!this.#disposed && gen === this.#generation) this.#setState('playing')
    }
    const onCanPlay = () => {
      markStarted()
    }
    const onLoadedData = () => {
      markStarted()
    }
    const onWaiting = () => {
      if (!this.#disposed && gen === this.#generation) this.#setState('buffering')
    }
    const onEnded = () => {
      this.#clearNativeTimeout()
      if (!this.#disposed && gen === this.#generation) this.#setState('ended')
    }
    const onError = () => {
      if (this.#disposed || gen !== this.#generation) return
      this.#clearNativeTimeout()
      this.#fail('LIVE_STREAM_HTTP_ERROR')
    }

    this.#video.addEventListener('playing', onPlaying)
    this.#video.addEventListener('canplay', onCanPlay)
    this.#video.addEventListener('loadeddata', onLoadedData)
    this.#video.addEventListener('waiting', onWaiting)
    this.#video.addEventListener('ended', onEnded)
    this.#video.addEventListener('error', onError)
    this.#nativeCleanup = () => {
      this.#video.removeEventListener('playing', onPlaying)
      this.#video.removeEventListener('canplay', onCanPlay)
      this.#video.removeEventListener('loadeddata', onLoadedData)
      this.#video.removeEventListener('waiting', onWaiting)
      this.#video.removeEventListener('ended', onEnded)
      this.#video.removeEventListener('error', onError)
    }

    this.#clearNativeTimeout()
    this.#nativeTimeoutTimer = setTimeout(() => {
      this.#nativeTimeoutTimer = null
      if (this.#disposed || gen !== this.#generation || this.#hasPlayedFirstFrame) return
      this.#resetStream()
      this.#fail('LIVE_PLAYBACK_TIMEOUT')
    }, this.#nativeStartupTimeoutMs)

    this.#video.src = url
    void this.#video.play().catch(() => {})
  }

  async #startMse(url: string, gen: number, mime: string): Promise<void> {
    const MSCtor = this.#mediaSourceCtor
    if (!MSCtor || typeof URL === 'undefined' || typeof URL.createObjectURL !== 'function') {
      this.#fail('LIVE_FORMAT_UNSUPPORTED')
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

    const markMseStarted = () => {
      if (this.#disposed || gen !== this.#generation) return
      this.#hasPlayedFirstFrame = true
      this.#clearNativeTimeout()
    }
    const onMsePlaying = () => {
      markMseStarted()
      if (!this.#disposed && gen === this.#generation) this.#setState('playing')
    }
    const onMseCanPlay = () => {
      markMseStarted()
      if (!this.#disposed && gen === this.#generation && !this.#userPaused) {
        this.#setState('playing')
      }
    }
    const onMseLoadedData = () => {
      markMseStarted()
      if (!this.#disposed && gen === this.#generation && !this.#userPaused) {
        this.#setState('playing')
      }
    }
    const onMseWaiting = () => {
      if (!this.#disposed && gen === this.#generation && this.#hasPlayedFirstFrame) {
        this.#setState('buffering')
      }
    }
    const onMseVideoError = () => {
      if (this.#disposed || gen !== this.#generation) return
      this.#resetStream()
      this.#fail('LIVE_BUFFER_ERROR')
    }

    this.#video.addEventListener('playing', onMsePlaying)
    this.#video.addEventListener('canplay', onMseCanPlay)
    this.#video.addEventListener('loadeddata', onMseLoadedData)
    this.#video.addEventListener('waiting', onMseWaiting)
    this.#video.addEventListener('error', onMseVideoError)
    this.#nativeCleanup = () => {
      this.#video.removeEventListener('playing', onMsePlaying)
      this.#video.removeEventListener('canplay', onMseCanPlay)
      this.#video.removeEventListener('loadeddata', onMseLoadedData)
      this.#video.removeEventListener('waiting', onMseWaiting)
      this.#video.removeEventListener('error', onMseVideoError)
    }

    this.#clearNativeTimeout()
    this.#nativeTimeoutTimer = setTimeout(() => {
      this.#nativeTimeoutTimer = null
      if (this.#disposed || gen !== this.#generation || this.#hasPlayedFirstFrame) return
      this.#resetStream()
      this.#fail('LIVE_PLAYBACK_TIMEOUT')
    }, this.#nativeStartupTimeoutMs)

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
    } catch {
      if (this.#tryNativeFallbackBeforeFirstFrame(url, gen)) return
      this.#fail('LIVE_BUFFER_ERROR')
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
        reject(new LiveStreamInternalError('LIVE_BUFFER_ERROR'))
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
    try {
      sb.appendBuffer(bytes)
    } catch {
      throw new LiveStreamInternalError('LIVE_BUFFER_ERROR')
    }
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
      if (!res.ok) throw new LiveStreamInternalError('LIVE_STREAM_HTTP_ERROR')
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
        if (!initRes.ok) throw new LiveStreamInternalError('LIVE_STREAM_HTTP_ERROR')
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
        if (!segRes.ok) throw new LiveStreamInternalError('LIVE_STREAM_HTTP_ERROR')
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
          if (this.#video.error) {
            this.#resetStream()
            this.#fail('LIVE_BUFFER_ERROR')
            return
          }
          if (this.#video.readyState >= 2) {
            this.#hasPlayedFirstFrame = true
            this.#clearNativeTimeout()
            if (!this.#userPaused) this.#setState('playing')
          }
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
    } catch (caught) {
      if (this.#disposed || gen !== this.#generation || signal.aborted) return
      const errCode: LiveStreamErrorCode =
        caught instanceof LiveStreamInternalError ? caught.code : 'LIVE_STREAM_HTTP_ERROR'
      // Buffer decode failure before first frame -> immediate single fallback or structured failure (no pointless 4x retry)
      if (errCode === 'LIVE_BUFFER_ERROR' && !this.#hasPlayedFirstFrame) {
        if (this.#tryNativeFallbackBeforeFirstFrame(url, gen)) return
        this.#fail('LIVE_BUFFER_ERROR')
        return
      }
      this.#consecutiveErrors += 1
      if (this.#consecutiveErrors >= MAX_CONSECUTIVE_ERRORS) {
        if (this.#tryNativeFallbackBeforeFirstFrame(url, gen)) return
        this.#fail(errCode)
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
