/** Media bytes are supplied by a port: no task, Host, network or page dependency. */
export type TrackKind = 'video' | 'audio'
export interface SegmentTrack {
  mime: string
  init: ArrayBuffer
  timestampOffset?: number
}
export interface PlaybackObservation {
  generation: number
  desired: 'playing' | 'paused'
  state: 'idle' | 'loading' | 'playing' | 'paused' | 'buffering' | 'ended' | 'error'
  position: number
  error?: string
}

/** One owner per element; callers must discard manifests for other content identities. */
export class SegmentedPlayback {
  private source: MediaSource | null = null
  private url: string | null = null
  private buffers = new Map<TrackKind, SourceBuffer>()
  private queue: Promise<unknown> = Promise.resolve()
  private lifetime = new AbortController()
  private listeners = new AbortController()
  private desired: 'playing' | 'paused' = 'paused'
  private generation = 0
  private intentSequence = 0
  private seekSequence = 0
  private state: PlaybackObservation['state'] = 'idle'
  private error: string | undefined
  private disposed = false

  constructor(private readonly media: HTMLVideoElement, private readonly observe: (value: PlaybackObservation) => void = () => {}) {
    for (const event of ['playing', 'pause', 'waiting', 'ended', 'error', 'timeupdate'] as const) {
      media.addEventListener(event, () => {
        if (!this.source) return
        if (event === 'playing') {
          if (this.desired === 'paused') { media.pause(); return }
          this.state = 'playing'
        }
        if (event === 'pause' && this.state !== 'loading' && this.state !== 'error') this.state = this.desired === 'paused' ? 'paused' : 'buffering'
        if (event === 'waiting') this.state = this.desired === 'playing' ? 'buffering' : 'paused'
        if (event === 'ended') { this.desired = 'paused'; this.state = 'ended' }
        if (event === 'error') { this.state = 'error'; this.error = `MEDIA_ERROR_${media.error?.code ?? 0}` }
        this.emit()
      }, { signal: this.listeners.signal })
    }
  }

  snapshot(): PlaybackObservation {
    return { generation: this.generation, desired: this.desired, state: this.state, position: this.media.currentTime, error: this.error }
  }

  /** Loading never means playing. Rebuilding for a track switch is explicitly paused. */
  async open(tracks: Record<TrackKind, SegmentTrack>, duration: number): Promise<number> {
    if (this.disposed) throw new Error('PLAYER_DISPOSED')
    if (!Number.isFinite(duration) || duration <= 0) throw new Error('INVALID_DURATION')
    for (const track of Object.values(tracks)) {
      if (!MediaSource.isTypeSupported(track.mime)) throw new Error(`MEDIA_UNSUPPORTED: ${track.mime}`)
      if (!Number.isFinite(track.timestampOffset ?? 0)) throw new Error('INVALID_TIMESTAMP_OFFSET')
    }
    this.reset()
    const generation = this.generation
    this.state = 'loading'
    this.error = undefined
    this.emit()
    const source = new MediaSource()
    this.source = source
    this.url = URL.createObjectURL(source)
    const opened = this.event(source, 'sourceopen', this.lifetime.signal)
    this.media.src = this.url
    try {
      await opened
      this.assertCurrent(generation)
      source.duration = duration
      for (const kind of ['video', 'audio'] as const) {
        const buffer = source.addSourceBuffer(tracks[kind].mime)
        buffer.timestampOffset = tracks[kind].timestampOffset ?? 0
        this.buffers.set(kind, buffer)
      }
      await this.append('video', tracks.video.init, generation)
      await this.append('audio', tracks.audio.init, generation)
      this.state = 'paused'
      this.emit()
      return generation
    } catch (error) {
      if (generation === this.generation) this.fail(error)
      throw error
    }
  }

  append(kind: TrackKind, bytes: ArrayBuffer, generation: number): Promise<void> {
    return this.enqueue(async () => {
      this.assertCurrent(generation)
      const buffer = this.buffers.get(kind)
      if (!buffer) throw new Error('TRACK_NOT_READY')
      await this.update(buffer, () => buffer.appendBuffer(bytes), this.lifetime.signal)
      this.assertCurrent(generation)
    }, generation)
  }

  /** Explicit, awaited eviction; never removes the currently playing neighborhood. */
  trimBehind(keepSeconds = 10): Promise<void> {
    if (!Number.isFinite(keepSeconds) || keepSeconds < 1) return Promise.reject(new Error('INVALID_RETENTION'))
    const generation = this.generation
    return this.enqueue(async () => {
      this.assertCurrent(generation)
      const end = this.media.currentTime - keepSeconds
      if (end <= 0) return
      // MSE remove() reopens an ended source. Restore EOS after bounded eviction
      // so the final unequal audio/video tails can drain and emit ended.
      const wasEnded = this.source?.readyState === 'ended'
      for (const buffer of this.buffers.values()) {
        // Coded-frame removal can advance to the next random access point.
        // Repeating the same empty removal still reopens EOS and resets demuxer
        // reads in Chromium, even though there are no more bytes to evict.
        if (!buffer.buffered.length || buffer.buffered.start(0) >= end) continue
        await this.update(buffer, () => buffer.remove(0, end), this.lifetime.signal)
      }
      this.assertCurrent(generation)
      if (wasEnded && this.source?.readyState === 'open') this.source.endOfStream()
    }, generation)
  }

  async play(): Promise<void> {
    if (!this.source || this.disposed) throw new Error('PLAYER_NOT_READY')
    const generation = this.generation
    const intentSequence = ++this.intentSequence
    this.desired = 'playing'
    this.emit()
    try {
      await this.media.play()
      this.assertCurrent(generation)
      if (this.snapshot().desired === 'paused') this.media.pause()
    } catch (error) {
      if (generation === this.generation && intentSequence === this.intentSequence && this.desired === 'playing') {
        this.desired = 'paused'
        this.fail(error)
      }
      throw error
    }
  }

  pause(): void {
    this.intentSequence += 1
    this.desired = 'paused'
    this.media.pause()
    if (this.state !== 'error') this.state = 'paused'
    this.emit()
  }

  async seek(seconds: number): Promise<void> {
    if (!Number.isFinite(seconds) || seconds < 0 || seconds >= this.media.duration) throw new Error('INVALID_SEEK')
    if (!this.contains(this.media.buffered, seconds)) throw new Error('TARGET_NOT_BUFFERED')
    if (Math.abs(this.media.currentTime - seconds) < 0.001 && !this.media.seeking) return
    const generation = this.generation
    const seekSequence = ++this.seekSequence
    const ready = this.event(this.media, 'seeked', this.lifetime.signal)
    this.media.currentTime = seconds
    await ready
    this.assertCurrent(generation)
    if (seekSequence !== this.seekSequence) throw new DOMException('Seek superseded', 'AbortError')
  }

  finish(generation: number): Promise<void> {
    return this.enqueue(async () => {
      this.assertCurrent(generation)
      if (this.source?.readyState !== 'open') throw new Error('SOURCE_NOT_OPEN')
      this.source.endOfStream()
    }, generation)
  }

  dispose(): void {
    this.reset()
    this.listeners.abort()
    this.disposed = true
    this.state = 'idle'
    this.emit()
  }

  private reset(): void {
    this.generation += 1
    this.intentSequence += 1
    this.seekSequence += 1
    this.lifetime.abort()
    this.lifetime = new AbortController()
    this.desired = 'paused'
    this.source = null
    this.media.pause()
    this.media.removeAttribute('src')
    this.media.load()
    if (this.url) URL.revokeObjectURL(this.url)
    this.url = null
    this.buffers.clear()
    this.queue = Promise.resolve()
  }

  private assertCurrent(generation: number): void {
    if (generation !== this.generation || this.disposed) throw new DOMException('Stale playback generation', 'AbortError')
  }

  private enqueue(operation: () => Promise<void>, generation: number): Promise<void> {
    const result = this.queue.then(operation)
    this.queue = result.catch(() => undefined)
    return result.catch((error) => {
      if (generation === this.generation && error?.name !== 'AbortError') this.fail(error)
      throw error
    })
  }

  private fail(error: unknown): void {
    this.state = 'error'
    this.error = error instanceof Error ? error.message : String(error)
    this.media.pause()
    this.emit()
  }

  private emit(): void { this.observe(this.snapshot()) }
  private contains(ranges: TimeRanges, seconds: number): boolean {
    for (let i = 0; i < ranges.length; i++) if (ranges.start(i) <= seconds && seconds < ranges.end(i)) return true
    return false
  }

  private event(target: EventTarget, name: string, signal: AbortSignal): Promise<void> {
    return new Promise((resolve, reject) => {
      const cleanup = () => { clearTimeout(timeout); target.removeEventListener(name, done); target.removeEventListener('error', failed); signal.removeEventListener('abort', aborted) }
      const done = () => { cleanup(); resolve() }
      const failed = () => { cleanup(); reject(new Error(`MEDIA_EVENT_FAILED: ${name}`)) }
      const aborted = () => { cleanup(); reject(new DOMException('Playback replaced', 'AbortError')) }
      const timeout = setTimeout(() => { cleanup(); reject(new Error(`MEDIA_EVENT_TIMEOUT: ${name}`)) }, 15_000)
      target.addEventListener(name, done, { once: true })
      target.addEventListener('error', failed, { once: true })
      signal.addEventListener('abort', aborted, { once: true })
      if (signal.aborted) aborted()
    })
  }

  private update(buffer: SourceBuffer, operation: () => void, signal: AbortSignal): Promise<void> {
    // Register before mutation, but abort the waiter if the synchronous mutation fails.
    const controller = new AbortController()
    const abort = () => controller.abort()
    signal.addEventListener('abort', abort, { once: true })
    if (signal.aborted) controller.abort()
    const completed = this.event(buffer, 'updateend', controller.signal)
    try { operation() } catch (error) {
      controller.abort()
      void completed.catch(() => undefined)
      signal.removeEventListener('abort', abort)
      return Promise.reject(error)
    }
    return completed.finally(() => signal.removeEventListener('abort', abort))
  }
}
