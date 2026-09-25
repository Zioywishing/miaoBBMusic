import type { MediaResourceSnapshot, TrackSnapshot } from '@contracts/generated/miaobb/v2/playback'
import type { PlaybackResourcePort } from '@/playback/ports'
import { SegmentedPlayback, type PlaybackObservation, type SegmentTrack, type TrackKind } from '@/playback/SegmentedPlayback'
import type { AudioResourcePort } from '@/playback/ports'
import { readyToStart } from '@/playback/coverage'

export interface PlaybackEngine {
  open(tracks: Record<TrackKind, SegmentTrack>, duration: number): Promise<number>
  append(kind: TrackKind, bytes: ArrayBuffer, generation: number): Promise<void>
  trimBehind(seconds: number): Promise<void>
  seek(seconds: number): Promise<void>
  play(): Promise<void>
  pause(): void
  finish(generation: number): Promise<void>
  dispose(): void
}

/** Owns a resource lease and one video timeline. Task scheduling is deliberately absent. */
export class ResourcePlaybackController {
  private readonly engine: PlaybackEngine
  private resource?: PlaybackResourcePort
  private audioResource?: AudioResourcePort
  private switchSequence = 0
  private abort = new AbortController()
  private timer?: ReturnType<typeof setTimeout>
  private playAttempt = 0
  private playPending = false
  private intent = 0
  private generation = 0
  private engineGeneration = 0
  private desired: 'playing' | 'paused' = 'paused'
  private state: PlaybackObservation['state'] = 'idle'
  private error?: string
  private target = 0
  private positioned = false
  private opened = false
  private finished = false
  private clockSample?: { position: number; at: number }
  private stallRebuilds = 0
  private recovering = false
  private disposed = false
  private fingerprints?: Record<TrackKind, string>
  private appended = { video: new Set<number>(), audio: new Set<number>() }
  private tail = { video: 0, audio: 0 }

  constructor(private readonly media: HTMLVideoElement, private readonly observe: (value: PlaybackObservation) => void = () => {}, engine?: PlaybackEngine) {
    this.engine = engine ?? new SegmentedPlayback(media)
    media.addEventListener('ended', this.ended)
    media.addEventListener('error', this.mediaError)
  }

  snapshot(): PlaybackObservation {
    return { generation: this.generation, desired: this.desired, state: this.state, position: this.positioned ? this.media.currentTime : this.target, error: this.error }
  }

  /** Ownership transfers to the controller, including cleanup of late/replaced work. */
  async load(resource: PlaybackResourcePort, position = 0): Promise<void> {
    if (this.disposed) { await resource.release(); throw new Error('PLAYER_DISPOSED') }
    if (!Number.isFinite(position) || position < 0) { await resource.release(); throw new Error('INVALID_SEEK') }
    const previous = this.resource
    const previousAudio = this.audioResource
    this.audioResource = undefined
    this.switchSequence++
    this.reset(position)
    this.resource = resource
    this.desired = 'paused'
    this.state = 'loading'
    this.emit()
    if (previousAudio) void previousAudio.release().catch(() => undefined)
    if (previous && previous !== resource) void previous.release().catch(() => undefined)
    await this.tick(this.generation)
  }

  /** Quality changes keep the previous resource until the candidate covers the live position. */
  async switchResource(candidate: PlaybackResourcePort): Promise<void> {
    const sequence = ++this.switchSequence, generation = this.generation
    const previous = this.resource, previousAudio = this.audioResource
    let installed = false
    try {
      if (!previous || this.disposed) throw new Error('PLAYER_NOT_READY')
      const deadline = performance.now() + 30000
      while (true) {
        const snapshot = await candidate.get()
        this.current(generation)
        if (sequence !== this.switchSequence) throw new DOMException('Switch superseded', 'AbortError')
        this.validate(snapshot)
        const position = this.state === 'ended' ? 0 : this.snapshot().position
        if (snapshot.video!.timelineReady && snapshot.original!.timelineReady &&
            snapshot.video!.initUrl && snapshot.original!.initUrl &&
            readyToStart(snapshot.video!, snapshot.original!, position, snapshot.timeline!.durationMicros / 1e6)) break
        if (performance.now() >= deadline) throw new Error('MEDIA_TARGET_NOT_READY')
        await new Promise(resolve => setTimeout(resolve, 200))
      }
      const position = this.state === 'ended' ? 0 : this.snapshot().position
      this.resource = candidate; this.audioResource = undefined; installed = true
      this.reset(position); const committed = this.generation
      this.state = 'buffering'; this.emit()
      await this.tick(committed); this.current(committed)
      if (this.snapshot().state === 'error' || !this.positioned) {
        const failure = this.error ?? 'MEDIA_SWITCH_FAILED'
        this.resource = previous; this.audioResource = previousAudio
        this.reset(position); this.desired = 'paused'
        await this.tick(this.generation)
        throw new Error(failure)
      }
    } finally {
      if (this.resource !== candidate) await candidate.release()
      if (installed && previous && this.resource !== previous) await previous.release()
      if (installed && previousAudio && this.audioResource !== previousAudio) await previousAudio.release()
    }
  }

  play(): void {
    if (this.disposed || !this.resource || this.state === 'error') throw new Error('PLAYER_NOT_READY')
    this.intent++
    const replay = this.state === 'ended'
    if (replay) { this.switchSequence++; this.reset(0); this.state = 'loading' }
    this.desired = 'playing'
    this.emit()
    if (replay) void this.tick(this.generation)
  }

  pause(): void {
    this.intent++
    this.desired = 'paused'
    this.clockSample = undefined
    this.playAttempt++; this.playPending = false
    this.engine.pause()
    if (this.state !== 'error') this.state = 'paused'
    this.emit()
  }

  async seek(position: number): Promise<void> {
    if (!this.resource || !Number.isFinite(position) || position < 0 || (Number.isFinite(this.media.duration) && position >= this.media.duration)) throw new Error('INVALID_SEEK')
    this.switchSequence++
    this.reset(position)
    this.state = 'buffering'
    this.emit()
    await this.tick(this.generation)
  }

  /** Preflight keeps the old track playing. Commit rebuilds the same single video.
   * Ownership transfers even on failure; a failed commit restores the previous track paused.
   */
  async switchAudio(candidate?: AudioResourcePort): Promise<void> {
    const sequence = ++this.switchSequence
    if (candidate === this.audioResource) return
    const generation = this.generation
    const base = this.resource
    let installed = false
    const previous = this.audioResource
    try {
      if (!base || this.disposed) throw new Error('PLAYER_NOT_READY')
      const snapshot = await base.get()
      const raw = candidate ? await candidate.get() : snapshot.original!
      this.current(generation)
      if (sequence !== this.switchSequence) throw new DOMException('Switch superseded', 'AbortError')
      const audio = candidate ? this.mapAudio(raw, snapshot) : raw
      this.validate({ ...snapshot, original: audio })
      // At EOS there is no remaining coverage. Select the next replay's track
      // at zero while preserving the ended player's paused intent.
      const position = this.state === 'ended' ? 0 : this.positioned ? this.media.currentTime : this.target
      if (!audio.initUrl || !readyToStart(snapshot.video!, audio, position, snapshot.timeline!.durationMicros / 1e6)) throw new Error('AUDIO_TARGET_NOT_READY')
      this.audioResource = candidate
      installed = true
      this.reset(position)
      const committedGeneration = this.generation
      this.state = 'buffering'
      this.emit()
      await this.tick(committedGeneration)
      this.current(committedGeneration)
      if (this.snapshot().state === 'error' || !this.positioned) {
        const failure = this.error ?? 'AUDIO_SWITCH_FAILED'
        this.audioResource = previous
        this.reset(position)
        this.desired = 'paused'
        await this.tick(this.generation)
        await candidate?.release()
        throw new Error(failure)
      }
    } catch (error) {
      if (!installed) await candidate?.release()
      throw error
    } finally {
      if (installed && previous && previous !== this.audioResource) await previous.release()
    }
  }

  private mapAudio(track: TrackSnapshot, snapshot: MediaResourceSnapshot): TrackSnapshot {
    const shift = Math.round(snapshot.timeline!.audioStartMicros * track.timescale / 1e6)
    return { ...track, timestampOffsetTicks: track.timestampOffsetTicks + shift,
      coverage: track.coverage.map(range => ({ startTicks: range.startTicks + shift, endTicks: range.endTicks + shift })) }
  }

  async dispose(): Promise<void> {
    if (this.disposed) return
    this.disposed = true
    this.switchSequence++
    this.reset(0)
    this.engine.dispose()
    this.media.removeEventListener('ended', this.ended)
    this.media.removeEventListener('error', this.mediaError)
    const resource = this.resource
    this.resource = undefined
    this.desired = 'paused'
    this.state = 'idle'
    this.emit()
    const audio = this.audioResource
    this.audioResource = undefined
    await Promise.all([resource?.release(), audio?.release()])
  }

  private readonly ended = () => { this.desired = 'paused'; this.state = 'ended'; this.emit() }
  private readonly mediaError = () => this.fail(new Error(`MEDIA_ERROR_${this.media.error?.code ?? 0}`))

  private reset(position: number, preserveRecovery = false): void {
    this.clockSample = undefined
    if (!preserveRecovery) this.stallRebuilds = 0
    this.intent++
    this.generation++
    this.abort.abort()
    this.abort = new AbortController()
    clearTimeout(this.timer)
    this.playAttempt++; this.playPending = false
    this.engine.pause()
    this.target = position
    this.positioned = false
    this.opened = false
    this.finished = false
    this.recovering = false
    this.error = undefined
    this.fingerprints = undefined
    this.appended = { video: new Set(), audio: new Set() }
    this.tail = { video: position, audio: position }
  }

  private current(generation: number): void {
    if (generation !== this.generation || this.disposed) throw new DOMException('Playback superseded', 'AbortError')
  }

  private async tick(generation: number): Promise<void> {
    const resource = this.resource
    if (!resource) return
    const signal = this.abort.signal
    const audioResource = this.audioResource
    try {
      const originalSnapshot = await resource.get()
      const snapshot = audioResource ? { ...originalSnapshot, original: this.mapAudio(await audioResource.get(), originalSnapshot) } : originalSnapshot
      this.current(generation)
      this.validate(snapshot)
      const video = snapshot.video!, audio = snapshot.original!
      const duration = snapshot.timeline!.durationMicros / 1e6
      if (this.target >= duration) throw new Error('INVALID_SEEK')
      if (!video.timelineReady || !audio.timelineReady || !video.initUrl || !audio.initUrl) return
      const tracks = { video, audio }
      const fingerprint = (track: TrackSnapshot) => JSON.stringify([track.generation, track.mime, track.timescale, track.timestampOffsetTicks, track.initSha256])
      if (!this.opened) {
        // A real source can begin its audio after its video. Preserve the common timeline.
        const commonStart = Math.max(video.coverage[0]?.startTicks / video.timescale || 0, audio.coverage[0]?.startTicks / audio.timescale || 0)
        this.target = Math.max(this.target, commonStart)
        const init = await Promise.all([resource.read(video.initUrl, video.initSha256!, signal), (audioResource ?? resource).read(audio.initUrl, audio.initSha256!, signal)])
        this.current(generation)
        this.engineGeneration = await this.engine.open({ video: { mime: video.mime, init: init[0]!, timestampOffset: video.timestampOffsetTicks / video.timescale }, audio: { mime: audio.mime, init: init[1]!, timestampOffset: audio.timestampOffsetTicks / audio.timescale } }, duration)
        this.current(generation)
        this.fingerprints = { video: fingerprint(video), audio: fingerprint(audio) }
        this.opened = true
      }
      const position = this.positioned ? this.media.currentTime : this.target
      await this.engine.trimBehind(10)
      this.current(generation)
      for (const kind of ['video', 'audio'] as const) {
        const track = tracks[kind]
        if (this.fingerprints![kind] !== fingerprint(track)) throw new Error('MEDIA_GENERATION_CHANGED')
        for (const fragment of track.fragments) {
          const start = (fragment.startTicks + track.timestampOffsetTicks) / track.timescale
          const end = start + fragment.durationTicks / track.timescale
          if (this.appended[kind].has(fragment.sequence) || end <= this.target || start >= position + 30) continue
          const bytes = await (kind === 'audio' ? audioResource ?? resource : resource).read(fragment.url, fragment.sha256, signal)
          this.current(generation)
          await this.engine.append(kind, bytes, this.engineGeneration)
          this.current(generation)
          this.appended[kind].add(fragment.sequence)
          this.tail[kind] = Math.max(this.tail[kind], end)
        }
      }
      const ready = readyToStart(video, audio, position, duration, this.recovering)
      if (!this.positioned && ready) {
        await this.engine.seek(this.target)
        this.current(generation)
        this.positioned = true
      }
      // EOS and future appends must never wait for HTMLMediaElement.play():
      // the browser can need either to resolve that promise after underflow.
      if (!this.finished && video.finalized && audio.finalized && this.tail.video >= duration - 0.05 && this.tail.audio >= duration - 0.05) {
        await this.engine.finish(this.engineGeneration)
        this.current(generation)
        this.finished = true
      }
      const buffered = this.bufferedAhead(position)
      // After EOS, let the final short tail drain to the browser's ended event.
      // The low-water pause would otherwise strand the final <250 ms forever.
      const draining = this.finished && buffered > 0 && position + buffered >= duration - 0.05
      if (this.desired === 'playing') {
        if (!this.positioned || (buffered < 0.25 && !draining && duration - position > 0.1)) {
          this.playAttempt++; this.playPending = false
          this.engine.pause()
          this.state = 'buffering'
          this.recovering = this.positioned
        } else if (!this.recovering || ready || draining) {
          if (this.media.paused && !this.playPending) this.requestPlay(generation)
          this.state = !this.media.paused && this.media.readyState >= 3 ? 'playing' : 'buffering'
          this.recovering = false
        }
      } else if (this.state !== 'ended') this.state = 'paused'
      // readyState and paused describe decoder readiness/intent, not output.
      // A platform pipeline can remain HAVE_ENOUGH_DATA while its clock is stuck.
      if (this.desired === 'playing' && this.positioned && buffered >= 0.25 && !this.media.seeking) {
        const now = performance.now()
        if (!this.clockSample || Math.abs(position - this.clockSample.position) >= 0.025) this.clockSample = { position, at: now }
        else if (now - this.clockSample.at >= 5000) {
          if (this.stallRebuilds >= 1) throw new Error('MEDIA_CLOCK_STALLED')
          this.stallRebuilds++
          // Keep both leases and the selected audio; rebuilding never owns or
          // cancels a separation task. A second failure requires explicit retry.
          this.reset(position, true)
          this.state = 'buffering'
          this.emit()
          void this.tick(this.generation)
          return
        } else if (now - this.clockSample.at >= 1000) this.state = 'buffering'
      } else this.clockSample = undefined
      this.emit()
    } catch (error) {
      if (generation === this.generation && !this.disposed) this.fail(error)
    } finally {
      if (generation === this.generation && !this.disposed && this.state !== 'error') this.timer = setTimeout(() => void this.tick(generation), 250)
    }
  }

  private requestPlay(generation: number): void {
    const attempt = ++this.playAttempt, intent = this.intent
    this.playPending = true
    void Promise.resolve().then(() => {
      if (generation !== this.generation || attempt !== this.playAttempt || this.desired !== 'playing') return
      return this.engine.play()
    }).catch(error => {
      if (!this.disposed && generation === this.generation && attempt === this.playAttempt && intent === this.intent && this.desired === 'playing') this.fail(error)
    }).finally(() => {
      if (attempt === this.playAttempt) this.playPending = false
    })
  }

  private bufferedAhead(position: number): number {
    for (let i = 0; i < this.media.buffered.length; i++) if (this.media.buffered.start(i) <= position + 0.001 && this.media.buffered.end(i) > position) return this.media.buffered.end(i) - position
    return 0
  }

  private validate(snapshot: MediaResourceSnapshot): void {
    if (snapshot.error || snapshot.video?.error || snapshot.original?.error) throw new Error(snapshot.error || snapshot.video?.error || snapshot.original?.error || 'MEDIA_FAILED')
    if (!snapshot.timeline || !Number.isSafeInteger(snapshot.timeline.durationMicros) || snapshot.timeline.durationMicros <= 0 || !snapshot.video || !snapshot.original) throw new Error('INVALID_MEDIA_SNAPSHOT')
    for (const track of [snapshot.video, snapshot.original]) {
      if (!track.initUrl && !track.initSha256 && track.fragments.length === 0 && track.timescale === 0) continue
      if (!Number.isSafeInteger(track.timescale) || track.timescale <= 0 || !Number.isSafeInteger(track.timestampOffsetTicks)) throw new Error('INVALID_TRACK_TIMELINE')
      let sequence = -1
      for (const fragment of track.fragments) {
        if (!Number.isSafeInteger(fragment.sequence) || fragment.sequence <= sequence || !Number.isSafeInteger(fragment.startTicks) || !Number.isSafeInteger(fragment.durationTicks) || fragment.durationTicks <= 0) throw new Error('INVALID_FRAGMENT_TIMELINE')
        sequence = fragment.sequence
      }
    }
  }

  private fail(error: unknown): void {
    clearTimeout(this.timer)
    this.abort.abort()
    this.playAttempt++; this.playPending = false
    this.engine.pause()
    this.desired = 'paused'
    this.state = 'error'
    this.error = error instanceof Error ? error.message : String(error)
    this.emit()
  }

  private emit(): void { this.observe(this.snapshot()) }
}
